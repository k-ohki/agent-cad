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

use super::locate::{Patch, Place};
use super::unroll::near;
use crate::geom::Surface;
use crate::math::*;
use crate::topo::{Body, Coedge, Face, FaceId};

pub fn volume(body: &Body) -> f64 {
    body.shells().iter().map(|s| shell_volume(body, s)).sum()
}

pub fn shell_volume(body: &Body, shell: &[FaceId]) -> f64 {
    let Some(&first) = shell.first() else { return 0.0 };
    // 原点から遠い形で桁落ちしないよう、殻の上の点から測る
    let from = body.point_on(first);
    let flux = |f: &FaceId| {
        let face = &body.faces()[f.index()];
        match face.surface.lap() {
            Some(lap) => winding_flux(body, face, from, lap),
            None => flux(body, *f, from),
        }
    };
    shell.iter().map(flux).sum::<f64>() / 3.0
}

/// 点 p を速度 dp で通るときの、u の進み方。
fn turning(surface: &Surface, p: P3, dp: P3, v: f64) -> f64 {
    let across = dot(dp, surface.rightward(p));
    // 極を通る縁は、縦の線に沿っている
    match across.abs() < 1e-9 * norm(dp) {
        true => 0.0,
        false => across / surface.around(v),
    }
}

fn flux(body: &Body, id: FaceId, from: P3) -> f64 {
    let face = &body.faces()[id.index()];
    let surface = &face.surface;
    let along_edge = |c: &Coedge| {
        let e = body.edge(c.edge);
        let at = |t: f64| {
            let p = e.curve.point(t);
            let uv = surface.uv(p);
            -surface.below(from, uv) * turning(surface, p, e.curve.velocity(t), uv[1])
        };
        // 上の極のそばを通る縁では、u が急に進む
        let around = match surface.poles()[1] {
            Some(_) => careful_integral(&e.curve.pieces(e.range), &at),
            None => integral(&e.curve.pieces(e.range), at),
        };
        if c.forward {
            around
        } else {
            -around
        }
    };
    let rim: f64 = face.loops.iter().flatten().map(along_edge).sum();
    rim + if face.flipped { -1.0 } else { 1.0 } * around_top(body, id, from)
}

/// 上の極のまわりの分。図の上では、極は 1 本の線に引き伸ばされていて、そこも縁の一部になる。
fn around_top(body: &Body, id: FaceId, from: P3) -> f64 {
    let face = &body.faces()[id.index()];
    let surface = &face.surface;
    let Some(top) = surface.poles()[1] else { return 0.0 };
    let pole = surface.point([0.0, top]);
    let across = |range: (f64, f64)| {
        let step = |k: u32| range.0 + (range.1 - range.0) * f64::from(k) / 8.0;
        let pieces: Vec<(f64, f64)> = (0..8).map(|k| (step(k), step(k + 1))).collect();
        integral(&pieces, |u| surface.below(from, [u, top]))
    };
    match Patch::new(body, id).locate(pole) {
        Place::In => return across((0.0, TAU)),
        Place::Out => return 0.0,
        Place::On => {}
    }
    // 縁が極を通る: 入ってきた縦の線から、出ていく縦の線まで
    let mut out = 0.0;
    for l in &face.loops {
        for (i, &c) in l.iter().enumerate() {
            let (inward, outward) = (body.run(c), body.run(l[(i + 1) % l.len()]));
            if distance(inward.ends[1], pole) < TOLERANCE {
                let (a, b) = (
                    surface.uv(inward.point(0.9))[0],
                    surface.uv(outward.point(0.1))[0],
                );
                // 外から見て左が面。裏返しの面では、曲面の法線の側から見ると右になる
                let (from, to) = if face.flipped { (a, b) } else { (b, a) };
                let width = (to - from).rem_euclid(TAU);
                out += across((from, from + if width < 1e-9 { TAU } else { width }));
            }
        }
    }
    out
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
    let winds = |t: &Vec<Vec<P2>>| match (t.first().and_then(|e| e.first()), t.last().and_then(|e| e.last()))
    {
        (Some(a), Some(b)) => (a[0] - b[0]).abs() > 1.0,
        _ => false,
    };
    // 横に 1 周する輪があれば v を、無ければ u をつないだ値で足す（つないだ値は、1 周すると元に戻らないため）
    let sideways = tables.iter().any(winds);
    let (mut area, mut total) = (0.0, 0.0);
    for (l, tables) in face.loops.iter().zip(&tables) {
        for (c, table) in l.iter().zip(tables) {
            let e = body.edge(c.edge);
            let at = |t: f64| {
                let s = (t - e.range.0) / (e.range.1 - e.range.0);
                let s = if c.forward { s } else { 1.0 - s };
                let p = e.curve.point(t);
                let [u, v] = surface.uv(p);
                let close = table[(s * PIECES as f64).round() as usize];
                let (u, v) = (near(u, close[0], surface.period()), near(v, close[1], Some(lap)));
                let dp = e.curve.velocity(t);
                let du = turning(surface, p, dp, v);
                let up = cross(surface.normal(p), surface.rightward(p));
                (u, v, du, dot(dp, up) / surface.climb())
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
                    -v * du
                } else {
                    u * dv
                }
            });
            total += sum(&|t| {
                let (u, v, du, dv) = at(t);
                let below = surface.below(from, [u, v]);
                if sideways {
                    -below * du
                } else {
                    let grows = surface.below(from, [u, v + lap]) - below;
                    -(below - grows * v / lap) * du + surface.laps(from, u) / lap * dv
                }
            });
        }
    }
    let sign = if face.flipped { -1.0 } else { 1.0 };
    let missing = 1.0 - (sign * area / (TAU * lap)).ceil();
    total + sign * missing * (surface.laps(from, TAU) - surface.laps(from, 0.0))
}

/// ガウスの求積法（8 点）で、区間ごとに足す。直線の上の多項式にはそのまま正確で、曲線も区切りごとなら計算機の丸めまで合う。
fn integral(pieces: &[(f64, f64)], f: impl Fn(f64) -> f64) -> f64 {
    pieces.iter().map(|&piece| gauss(piece, &f)).sum()
}

fn gauss((from, to): (f64, f64), f: &impl Fn(f64) -> f64) -> f64 {
    const NODES: [(f64, f64); 4] = [
        (0.183_434_642_495_649_8, 0.362_683_783_378_362),
        (0.525_532_409_916_329, 0.313_706_645_877_887_3),
        (0.796_666_477_413_626_7, 0.222_381_034_453_374_48),
        (0.960_289_856_497_536_3, 0.101_228_536_290_376_26),
    ];
    let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0);
    let pair = |&(x, w): &(f64, f64)| w * (f(middle - half * x) + f(middle + half * x));
    NODES.iter().map(pair).sum::<f64>() * half
}

/// 半分ずつに分けても値が変わらなくなるまで、細かくしていく。
fn careful_integral(pieces: &[(f64, f64)], f: &impl Fn(f64) -> f64) -> f64 {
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
    let first: Vec<_> = pieces.iter().map(|&r| (r, gauss(r, f))).collect();
    let slack = 1e-13 * first.iter().map(|p| p.1.abs()).sum::<f64>();
    first
        .iter()
        .map(|&(r, whole)| refine(f, r, whole, slack, DEPTH))
        .sum()
}
