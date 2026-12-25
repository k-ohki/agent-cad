//! 体積。メッシュにせず、面の縁だけから求める。
//!
//! 発散定理: 体積 = ⅓ Σ ∬ (p − from)·n dA。曲面の上では、縦の線に沿って先に足した量 H(u, v)（[`Form::below`]）を使うと、
//! グリーンの定理で縁の積分 −∮ H du になる。輪は「外から見て内側が左」なので、裏返しの面（穴の壁）でも符号の場合分けが要らない。
//!
//! 縁の積分だけでは分からないことが 1 つある。球から小さな円を切り取った「残り」と「切り取ったほう」は、縁が同じ円になる。
//! 違いは曲面まるごと 1 枚分なので、面が上の極を含むか（トーラスでは、縁から求めた面積が負にならないか）で見分けて足す。
//!
//! [`Form::below`]: crate::geom::Form::below

use std::f64::consts::TAU;

use super::locate::{fans, poles, rings, Patch, Place, Span};
use super::unroll::near;
use crate::geom::{Curve, Surface};
use crate::math::*;
use crate::topo::{Body, Coedge, Face, FaceId};

pub fn volume(body: &Body) -> f64 {
    let exact = |s: &Vec<FaceId>| shell_volume(body, s, true);
    body.shells().iter().map(exact).sum()
}

/// 殻の囲む体積（裏返しなら負）。`exact` でなければ、曲面の式の切り替わりを気にせずに足す。
/// 表と裏・大きさの順を知るだけなら、それで足りて、ロフトの面でずっと速い。
pub fn shell_volume(body: &Body, shell: &[FaceId], exact: bool) -> f64 {
    let Some(&first) = shell.first() else { return 0.0 };
    // 原点から遠い形で桁落ちしないよう、殻の上の点から測る
    let from = body.point_on(first);
    let flux = |f: &FaceId| {
        let face = &body.faces()[f.index()];
        match face.surface.lap() {
            _ if face.surface.sums_sideways() => sideways_flux(body, face, from, exact),
            Some(lap) => winding_flux(body, face, from, lap),
            None => flux(body, *f, from, exact),
        }
    };
    shell.iter().map(flux).sum::<f64>() / 3.0
}

fn flux(body: &Body, id: FaceId, from: P3, exact: bool) -> f64 {
    let face = &body.faces()[id.index()];
    let surface = &face.surface;
    let poles = poles(surface);
    let along_edge = |e: Span, forward: bool| {
        let at = |t: f64| {
            let (p, dp) = e.curve.passing(t);
            let uv = surface.uv(p);
            -surface.below(from, uv) * surface.turning(p, dp)
        };
        // 上の極のそばを通る縁では、u が急に進む
        let around = match surface.poles()[1] {
            Some(_) => {
                // 縁の値ではなく H の大きさと比べる。縦の線に近い縁は値がほぼ 0 で、丸めの雑音を追いかけてしまう
                let size = |k: u32| surface.below(from, surface.uv(e.point(f64::from(k) / 8.0))).abs();
                let top = surface.poles()[1].map_or(0.0, |v| surface.below(from, [0.0, v]).abs());
                let slack = 1e-12 * (0..=8).map(size).fold(top, f64::max);
                careful_integral(&e.curve.pieces(e.range), &at, slack)
            }
            None => measured(surface, e.curve, e.range, exact, at),
        };
        if forward {
            around
        } else {
            -around
        }
    };
    let along_edges = |c: &Coedge| {
        let parts = body.span(c.edge).between_poles(&poles).into_iter();
        parts.map(|e| along_edge(e, c.forward)).sum::<f64>()
    };
    let rim: f64 = face.loops.iter().flatten().map(along_edges).sum();
    rim + if face.flipped { -1.0 } else { 1.0 } * around_top(body, id, from)
}

/// 上の極のまわりの分。図の上では、極は 1 本の線に引き伸ばされていて、そこも縁の一部になる。
fn around_top(body: &Body, id: FaceId, from: P3) -> f64 {
    let face = &body.faces()[id.index()];
    let surface = &face.surface;
    let Some(top) = surface.poles()[1] else { return 0.0 };
    let across = |range: (f64, f64)| {
        let step = |k: u32| range.0 + (range.1 - range.0) * f64::from(k) / 8.0;
        let pieces: Vec<(f64, f64)> = (0..8).map(|k| (step(k), step(k + 1))).collect();
        integral(&pieces, |u| surface.below(from, [u, top]))
    };
    match Patch::new(body, id).locate(surface.point([0.0, top])) {
        Place::In => return across((0.0, TAU)),
        Place::Out => return 0.0,
        Place::On => {}
    }
    // 縁が極を通る: 入ってきた縦の線から、出ていく縦の線まで
    let rings = rings(body, face, &poles(surface));
    let mut out = 0.0;
    for (from, wide) in rings.iter().flat_map(|ring| fans(surface, ring, true)) {
        // 外から見て左が面。裏返しの面では、曲面の法線の側から見ると右、つまり扇形の残りになる
        out += match face.flipped {
            false => across((from, from + wide)),
            true if wide == TAU => across((0.0, TAU)),
            true => across((from + wide, from + TAU)),
        };
    }
    out
}

/// 横の線に沿って先に足す曲面。縁の積分は ∮ K dv になる。
fn sideways_flux(body: &Body, face: &Face, from: P3, exact: bool) -> f64 {
    let surface = &face.surface;
    let along_edge = |c: &Coedge| {
        let e = body.edge(c.edge);
        let at = |t: f64| {
            let (p, dp) = e.curve.passing(t);
            // 横の線に沿った縁では、何を掛けても 0。`below` は重いので求めない
            let climbing = surface.climbing(p, dp);
            match climbing.abs() * surface.climb() < 1e-12 * norm(dp) {
                true => 0.0,
                false => surface.below(from, surface.uv(p)) * climbing,
            }
        };
        let around = measured(surface, &e.curve, e.range, exact, at);
        if c.forward {
            around
        } else {
            -around
        }
    };
    face.loops.iter().flatten().map(along_edge).sum()
}

/// 縁に沿った積分。`exact` なら、曲面の側の式の切り替わりでも区間を分けて、丸めまで正確に測る。
fn measured(surface: &Surface, curve: &Curve, range: (f64, f64), exact: bool, f: impl Fn(f64) -> f64) -> f64 {
    let pieces = curve.pieces(range);
    match curve {
        _ if exact => {
            let smooth: Vec<_> = pieces.iter().flat_map(|&r| unbroken(surface, curve, r)).collect();
            integral(&smooth, f)
        }
        // もともと区間が細かく、1 点を求めるのも重い。表と裏を知るだけなら、区間ごとの点は少しでよい
        Curve::Traced(_) | Curve::Spline(_) | Curve::Rail(_) | Curve::Free(_) => {
            pieces.iter().map(|&r| rough_gauss(r, &f)).sum()
        }
        _ => integral(&pieces, f),
    }
}

/// 縁の区間を、曲面の式の切り替わる線（[`Form::creases`]）を横切る所で分ける。
///
/// [`Form::creases`]: crate::geom::Form::creases
fn unbroken(surface: &Surface, curve: &Curve, range: (f64, f64)) -> Vec<(f64, f64)> {
    if surface.creases().iter().all(Vec::is_empty) {
        return vec![range];
    }
    let uv = |t: f64| surface.uv(curve.point(t));
    let (a, b) = (uv(range.0), uv(range.1));
    let periods = [surface.period(), surface.lap()];
    let mut at = vec![0.0, 1.0];
    for (k, creases) in surface.creases().iter().enumerate() {
        let far = near(b[k], a[k], periods[k]);
        for &c in creases {
            // 1 周する向きでは、区間の始まりのそばに直した値で比べる
            let own = near(c, (a[k] + far) / 2.0, periods[k]);
            if (a[k] - own) * (far - own) < 0.0 {
                let side = |s: f64| near(uv(range.0 + (range.1 - range.0) * s)[k], own, periods[k]) - own;
                at.push(bisect(side, 0.0, 1.0, far > own));
            }
        }
    }
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| *a - *b < 1e-12);
    let t = |s: f64| range.0 + (range.1 - range.0) * s;
    at.windows(2).map(|w| (t(w[0]), t(w[1]))).collect()
}

/// 縦にも 1 周する曲面。u・v を輪に沿ってつなぎ直しながら足す。
fn winding_flux(body: &Body, face: &Face, from: P3, lap: f64) -> f64 {
    const PIECES: usize = 48;
    let surface = &face.surface;
    // エッジごとの、つなぎ直した (u, v) の表
    let lifted = |l: &Vec<Coedge>| -> Vec<Vec<P2>> {
        let mut last: Option<P2> = None;
        let table = |c: &Coedge| {
            let e = body.edge(c.edge);
            let step = |i: usize| {
                let s = i as f64 / PIECES as f64;
                let raw = surface.uv(e.point(if c.forward { s } else { 1.0 - s }));
                let at = last.map_or(raw, |[u, v]| {
                    [near(raw[0], u, surface.period()), near(raw[1], v, Some(lap))]
                });
                last = Some(at);
                at
            };
            (0..=PIECES).map(step).collect()
        };
        l.iter().map(table).collect()
    };
    let tables: Vec<Vec<Vec<P2>>> = face.loops.iter().map(lifted).collect();
    // 輪が 1 周する間に進む (横, 縦)
    let gone = |t: &Vec<Vec<P2>>| match (t.first().and_then(|e| e.first()), t.last().and_then(|e| e.last())) {
        (Some(a), Some(b)) => sub2(*b, *a),
        _ => [0.0; 2],
    };
    // 横に 1 周する輪があれば v を、無ければ u をつないだ値で足す（つないだ値は、1 周すると元に戻らないため）
    let around = tables.iter().map(gone).find(|by| by[0].abs() > 1.0);
    let sideways = around.is_some();
    // 斜めに巻き付く輪では、測り始めの高さも同じ傾きで上げる。どこから 1 周しても、同じ値になる
    let lean = around.map_or(0.0, |[u, v]| (v / lap).round() * lap / u);
    let (mut area, mut total) = (0.0, 0.0);
    for (l, tables) in face.loops.iter().zip(&tables) {
        for (c, table) in l.iter().zip(tables) {
            let e = body.edge(c.edge);
            let at = |t: f64| {
                let s = (t - e.range.0) / (e.range.1 - e.range.0);
                let s = if c.forward { s } else { 1.0 - s };
                let (p, dp) = e.curve.passing(t);
                let [u, v] = surface.uv(p);
                let close = table[(s * PIECES as f64).round() as usize];
                let (u, v) = (near(u, close[0], surface.period()), near(v, close[1], Some(lap)));
                let du = surface.turning(p, dp);
                (u, v, du, surface.climbing(p, dp))
            };
            let sum = |f: &dyn Fn(f64) -> f64| {
                let whole = integral(&e.curve.pieces(e.range), f);
                if c.forward {
                    whole
                } else {
                    -whole
                }
            };
            area += sum(&|t| {
                let (u, v, du, dv) = at(t);
                if sideways {
                    (lean * u - v) * du
                } else {
                    u * dv
                }
            });
            total += sum(&|t| {
                let (u, v, du, dv) = at(t);
                let below = surface.below(from, [u, v]);
                if sideways {
                    let start = match lean == 0.0 {
                        true => 0.0,
                        false => surface.below(from, [u, lean * u]),
                    };
                    (start - below) * du
                } else {
                    let grows = surface.below(from, [u, v + lap]) - below;
                    -(below - grows * v / lap) * du + surface.laps(from, u) / lap * dv
                }
            });
        }
    }
    let sign = if face.flipped { -1.0 } else { 1.0 };
    if surface.period().is_none() {
        return total; // 横に閉じていなければ、輪が必ず全体を囲む
    }
    let missing = 1.0 - (sign * area / (TAU * lap)).ceil();
    total + sign * missing * (surface.laps(from, TAU) - surface.laps(from, 0.0))
}

/// ガウスの求積法（8 点）で、区間ごとに足す。直線の上の多項式にはそのまま正確で、曲線も区切りごとなら計算機の丸めまで合う。
fn integral(pieces: &[(f64, f64)], f: impl Fn(f64) -> f64) -> f64 {
    pieces.iter().map(|&piece| gauss(piece, &f)).sum()
}

/// 半分ずつに分けても値が `slack` しか変わらなくなるまで、細かくしていく。
fn careful_integral(pieces: &[(f64, f64)], f: &impl Fn(f64) -> f64, slack: f64) -> f64 {
    fn refine(f: &impl Fn(f64) -> f64, (from, to): (f64, f64), whole: f64, slack: f64, depth: u32) -> f64 {
        let middle = (from + to) / 2.0;
        let halves = [(from, middle), (middle, to)].map(|r| (r, gauss(r, f)));
        let sum = halves[0].1 + halves[1].1;
        if depth == 0 || (sum - whole).abs() <= slack {
            return sum;
        }
        let part = |&(r, part): &_| refine(f, r, part, slack, depth - 1);
        halves.iter().map(part).sum()
    }
    const DEPTH: u32 = 24;
    let careful = |&r: &(f64, f64)| refine(f, r, gauss(r, f), slack, DEPTH);
    pieces.iter().map(careful).sum()
}
