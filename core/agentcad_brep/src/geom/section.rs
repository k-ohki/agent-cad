//! 平面の断面。線分・円弧・スプラインの閉じた輪と、その検査。

use std::f64::consts::TAU;

use super::Chain;
use crate::error::{Error, Result};
use crate::math::*;

/// 断面の要素。向きを持つ（t = 0 が始点、1 が終点）。
#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Line {
        start: P2,
        end: P2,
    },
    /// `start` の角度から `sweep` だけ進む（正 = 反時計回り。±2π なら円）
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Spline(Chain),
}

use Segment::{Arc, Line, Spline};

impl Segment {
    pub fn point(&self, t: f64) -> P2 {
        match *self {
            Line { start: a, end: b } => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
            Arc {
                center: [x, y],
                radius,
                start,
                sweep,
            } => {
                let (sin, cos) = (start + sweep * t).sin_cos();
                [x + radius * cos, y + radius * sin]
            }
            Spline(ref c) => c.point(c.span() * t),
        }
    }

    /// t0 から t1 までの部分。
    pub fn part(&self, t0: f64, t1: f64) -> Segment {
        match *self {
            Line { .. } => Line {
                start: self.point(t0),
                end: self.point(t1),
            },
            Arc {
                center,
                radius,
                start,
                sweep,
            } => Arc {
                center,
                radius,
                start: start + sweep * t0,
                sweep: sweep * (t1 - t0),
            },
            Spline(ref c) => Spline(c.part(c.span() * t0, c.span() * t1)),
        }
    }

    /// 別の座標に移したもの。
    pub fn seen(&self, by: &View) -> Segment {
        match *self {
            Line { start, end } => Line {
                start: by.point(start),
                end: by.point(end),
            },
            Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let (sin, cos) = start.sin_cos();
                let [x, y] = [0, 1].map(|k| by.x[k] * cos + by.y[k] * sin);
                Arc {
                    center: by.point(center),
                    radius,
                    start: y.atan2(x),
                    // 裏から見ると、回る向きが逆になる
                    sweep: if by.is_mirrored() { -sweep } else { sweep },
                }
            }
            Spline(ref c) => Spline(c.seen(by)),
        }
    }

    /// 1 つで輪になる要素（円か、なめらかに閉じたスプライン）か。
    pub fn is_ring(&self) -> bool {
        match self {
            Line { .. } => false,
            Arc { sweep, .. } => sweep.abs() >= TAU - 1e-12,
            Spline(c) => c.is_closed(),
        }
    }

    pub fn length(&self) -> f64 {
        match *self {
            Line { start, end } => distance2(start, end),
            Arc { radius, sweep, .. } => radius * sweep.abs(),
            Spline(ref c) => c.length(),
        }
    }

    /// 始まりから、長さの割合 `part` だけ進んだ所の t。
    pub fn share(&self, part: f64) -> f64 {
        match self {
            Line { .. } | Arc { .. } => part,
            Spline(c) => c.at_length(part * c.length()).x / c.span(),
        }
    }

    /// 進む向き。
    pub fn tangent(&self, t: f64) -> P2 {
        match *self {
            Line { start, end } => sub2(end, start).map(|v| v / distance2(start, end)),
            Arc { start, sweep, .. } => {
                let (sin, cos) = (start + sweep * t).sin_cos();
                [-sin * sweep.signum(), cos * sweep.signum()]
            }
            Spline(ref c) => c.tangent(c.span() * t),
        }
    }

    /// 進む向きの曲がり方（左へ曲がるなら正）。
    fn curvature(&self, t: f64) -> f64 {
        match *self {
            Line { .. } => 0.0,
            Arc { radius, sweep, .. } => sweep.signum() / radius,
            Spline(ref c) => c.curvature(c.span() * t),
        }
    }

    /// 囲む箱 (最小, 最大)。円弧は円全体で見積もる。
    fn reach(&self) -> (P2, P2) {
        match *self {
            Line { start: a, end: b } => ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]),
            Arc {
                center: [x, y],
                radius: r,
                ..
            } => ([x - r, y - r], [x + r, y + r]),
            Spline(ref c) => c.bounds(),
        }
    }

    /// いちばん近い点の t（延長は含まない）。
    fn closest(&self, p: P2) -> f64 {
        match *self {
            Line { start, end } => {
                let (d, v) = (sub2(end, start), sub2(p, start));
                ((d[0] * v[0] + d[1] * v[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0)
            }
            Arc {
                center, start, sweep, ..
            } => {
                let v = sub2(p, center);
                let ahead = ((v[1].atan2(v[0]) - start) * sweep.signum()).rem_euclid(TAU) / sweep.abs();
                match ahead <= 1.0 {
                    true => ahead,
                    false if distance2(p, self.point(0.0)) < distance2(p, self.point(1.0)) => 0.0,
                    false => 1.0,
                }
            }
            Spline(ref c) => c.parameter(p) / c.span(),
        }
    }

    fn distance_to(&self, p: P2) -> f64 {
        distance2(p, self.point(self.closest(p)))
    }
}

/// 平面の図を、別の座標（向き・位置、裏表）で見る見方。x・y は、元の軸の新しい座標での向き（互いに直角な単位ベクトル）。
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: P2,
    pub x: P2,
    pub y: P2,
}

impl View {
    pub fn point(&self, [u, v]: P2) -> P2 {
        [0, 1].map(|k| self.origin[k] + self.x[k] * u + self.y[k] * v)
    }

    pub fn is_mirrored(&self) -> bool {
        cross2(self.x, self.y) < 0.0
    }

    /// 輪を移す。裏から見ても材料が左に来るように、向きを直す。2 つ目の値は、要素ごとの元の番号。
    pub fn outline(&self, outline: &Loop) -> (Loop, Vec<usize>) {
        let moved: Loop = outline.iter().map(|s| s.seen(self)).collect();
        let n = outline.len();
        match self.is_mirrored() {
            true => (reversed(&moved), (0..n).rev().collect()),
            false => (moved, (0..n).collect()),
        }
    }
}

/// 2 つの要素がいちばん近づく所の候補: 端点、延長どうしの交点、円の中心から相手へ下ろした足。
/// 最短距離は必ずこのどれかで起きる。
fn encounters(a: &Segment, b: &Segment) -> Vec<P2> {
    let mut at = vec![a.point(0.0), a.point(1.0), b.point(0.0), b.point(1.0)];
    match (a, b) {
        (&Line { start: p, end: q }, &Line { start: r, end: s }) => {
            let (d, e) = (sub2(q, p), sub2(s, r));
            let turn = cross2(d, e);
            if turn.abs() > 1e-12 * distance2(p, q) * distance2(r, s) {
                let t = cross2(sub2(r, p), e) / turn;
                at.push([p[0] + t * d[0], p[1] + t * d[1]]);
            }
        }
        (&Line { start, end }, &Arc { center, radius, .. })
        | (&Arc { center, radius, .. }, &Line { start, end }) => {
            let length = distance2(start, end);
            let d = sub2(end, start).map(|v| v / length);
            let v = sub2(center, start);
            let t = v[0] * d[0] + v[1] * d[1];
            let half = (radius * radius - cross2(d, v).powi(2)).max(0.0).sqrt();
            at.extend([t - half, t, t + half].map(|t| [start[0] + t * d[0], start[1] + t * d[1]]));
        }
        (
            &Arc {
                center: c, radius: r, ..
            },
            &Arc {
                center: e, radius: s, ..
            },
        ) => {
            let d = distance2(c, e);
            if d > TOLERANCE {
                let u = sub2(e, c).map(|v| v / d);
                let x = (d * d + r * r - s * s) / (2.0 * d);
                let y = (r * r - x * x).max(0.0).sqrt();
                let on = |x: f64, y: f64| [c[0] + x * u[0] - y * u[1], c[1] + x * u[1] + y * u[0]];
                at.extend([on(x, y), on(x, -y), on(r, 0.0), on(-r, 0.0)]);
            } // 同じ中心なら、端点を見れば足りる
        }
        (Spline(c), &Line { start, end }) | (&Line { start, end }, Spline(c)) => {
            let d = sub2(end, start).map(|v| v / distance2(start, end));
            let n = [d[1], -d[0]];
            at.extend(c.on_line(n, dot2(n, start)).into_iter().map(|x| c.point(x)));
        }
        (
            Spline(c),
            &Arc {
                center, radius: r, ..
            },
        )
        | (
            &Arc {
                center, radius: r, ..
            },
            Spline(c),
        ) => {
            let on = c.on_conic([[1.0 / r, 0.0], [0.0, 1.0 / r]], center.map(|v| -v / r), r);
            at.extend(on.into_iter().map(|x| c.point(x)));
        }
        (Spline(c), Spline(d)) => {
            // 重なって続くときは空のまま: 端が相手の上にあるので、端点を見れば足りる
            let found = c.meets(d).unwrap_or_default().into_iter();
            at.extend(found.map(|(x, _)| c.point(x)));
        }
    }
    at
}

/// 2 つの要素が触れ合う所（`TOLERANCE` より近づく所）。
fn touching(a: &Segment, b: &Segment) -> Vec<P2> {
    let ((a0, a1), (b0, b1)) = (a.reach(), b.reach());
    if (0..2).any(|k| a0[k] > b1[k] + TOLERANCE || b0[k] > a1[k] + TOLERANCE) {
        return vec![]; // ほとんどの組はここで済む
    }
    let mut at = encounters(a, b);
    at.retain(|&p| a.distance_to(p) < TOLERANCE && b.distance_to(p) < TOLERANCE);
    at
}

/// 閉じた輪。前の要素の終点が、次の要素の始点になる。
pub type Loop = Vec<Segment>;

/// 材料のある領域。外形は反時計回り、穴は時計回り（どちらも、進む向きの左が材料）。
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub outer: Loop,
    pub holes: Vec<Loop>,
}

impl Region {
    /// 穴の無い領域。
    pub fn plain(outer: Loop) -> Region {
        Region { outer, holes: vec![] }
    }

    pub fn loops(&self) -> impl Iterator<Item = &Loop> {
        std::iter::once(&self.outer).chain(&self.holes)
    }
}

/// 輪の面積（反時計回りなら正）。
pub fn area(outline: &Loop) -> f64 {
    let part = |s: &Segment| {
        let chord = cross2(s.point(0.0), s.point(1.0)) / 2.0;
        match *s {
            Line { .. } => chord,
            // 弦と円弧の間の弓形
            Arc { radius, sweep, .. } => chord + radius * radius * (sweep - sweep.sin()) / 2.0,
            Spline(ref c) => c.area(),
        }
    };
    outline.iter().map(part).sum()
}

/// 領域の輪が形になるか。輪が閉じ、向きがそろっていること。
pub fn validate(regions: &[Region]) -> Result<()> {
    if regions.is_empty() {
        return Err(Error::Invalid("断面がありません"));
    }
    for region in regions {
        for (i, outline) in region.loops().enumerate() {
            validate_loop(outline)?;
            if (area(outline) > 0.0) != (i == 0) {
                return Err(Error::Invalid("輪郭の向きが逆です"));
            }
        }
    }
    Ok(())
}

/// 輪が、互いにも自分とも触れ合っていないか。
pub fn is_simple(regions: &[Region]) -> bool {
    let loops: Vec<&Loop> = regions.iter().flat_map(Region::loops).collect();
    let touch = |a: &Loop, b: &Loop| a.iter().any(|s| b.iter().any(|t| !touching(s, t).is_empty()));
    let apart =
        |(i, a): (usize, &&Loop)| self_contacts(a).is_empty() && !loops[i + 1..].iter().any(|b| touch(a, b));
    loops.iter().enumerate().all(apart)
}

/// 逆回りの輪。
pub fn reversed(outline: &Loop) -> Loop {
    let back = |s: &Segment| match *s {
        Line { start, end } => Line {
            start: end,
            end: start,
        },
        Arc {
            center,
            radius,
            start,
            sweep,
        } => Arc {
            center,
            radius,
            start: start + sweep,
            sweep: -sweep,
        },
        Spline(ref c) => Spline(c.reversed()),
    };
    outline.iter().rev().map(back).collect()
}

fn validate_loop(outline: &Loop) -> Result<()> {
    let n = outline.len();
    if n == 0 || outline.iter().any(|s| s.length() < TOLERANCE) {
        return Err(Error::Invalid("輪郭に長さが 0 の要素があります"));
    }
    let closed = match n {
        1 => outline[0].is_ring(),
        _ => (0..n).all(|i| distance2(outline[i].point(1.0), outline[(i + 1) % n].point(0.0)) <= TOLERANCE),
    };
    match closed {
        true => Ok(()),
        false => Err(Error::Invalid("輪郭が閉じていません")),
    }
}

/// 輪が自分と触れ合う所 (要素, その t)。隣とは、共有する端点でだけ触れてよい。
fn self_contacts(outline: &Loop) -> Vec<(usize, f64)> {
    let n = outline.len();
    let mut out = Vec::new();
    for (i, a) in outline.iter().enumerate() {
        if let Spline(c) = a {
            let own = c.own_crossings().unwrap_or_default().into_iter();
            out.extend(own.flat_map(|(x, y)| [(i, x / c.span()), (i, y / c.span())]));
        }
        for (j, b) in outline.iter().enumerate().skip(i + 1) {
            // 隣と共有する点と、そのまわりの、離れて見えなくてよい長さ
            let mut shared: Vec<(P2, f64)> = Vec::new();
            for (is_next, t, u) in [(j == i + 1, 1.0, 0.0), ((j + 1) % n == i, 0.0, 1.0)] {
                if is_next {
                    shared.push((a.point(t), blur((a, t), (b, u))));
                }
            }
            for p in touching(a, b) {
                if shared
                    .iter()
                    .all(|&(q, blur)| distance2(p, q) > 10.0 * TOLERANCE + blur)
                {
                    out.extend([(i, a.closest(p)), (j, b.closest(p))]);
                }
            }
        }
    }
    out
}

/// 続く 2 つの要素（a の `t` と b の `u` がつなぎ目）が、つなぎ目の近くで `TOLERANCE` より近いままでいる長さ。
fn blur((a, t): (&Segment, f64), (b, u): (&Segment, f64)) -> f64 {
    let fold = cross2(a.tangent(t), b.tangent(u)).abs();
    let bend = (a.curvature(t) - b.curvature(u)).abs();
    // 折れていれば角度で、なめらかなら曲がり方の差で離れていく
    let by_fold = 4.0 * TOLERANCE / fold.max(1e-300);
    let by_bend = (8.0 * TOLERANCE / bend.max(1e-300)).sqrt();
    let shorter = a.length().min(b.length());
    match (a, b) {
        // 曲がり方までそろうスプラインでは、もっと先まで近い
        (Spline(_), _) | (_, Spline(_)) => by_bend.min(0.05 * shorter).max(0.01 * shorter).min(by_fold),
        _ if bend == 0.0 => 0.0,
        _ => by_bend,
    }
}

/// 自分と触れ合わない輪に分けたもの。2 つ目の値は、要素ごとの元の番号。
///
/// 触れ合う点で要素を分け、たどりながら、前に通った点に戻るたびに、そこから先を 1 つの輪として切り離す。
pub fn untangled(outline: &Loop) -> Vec<(Loop, Vec<usize>)> {
    let contacts = self_contacts(outline);
    if contacts.is_empty() {
        return vec![(outline.clone(), (0..outline.len()).collect())];
    }
    let mut path: Vec<(Segment, usize)> = Vec::new();
    let mut out = Vec::new();
    for (i, s) in outline.iter().enumerate() {
        let mut stops: Vec<f64> = contacts.iter().filter(|c| c.0 == i).map(|c| c.1).collect();
        stops.extend([0.0, 1.0]);
        stops.sort_by(f64::total_cmp);
        // 1 本の中で交差する曲線は、同じ点を離れた 2 か所で通る
        stops.dedup_by(|b, a| *b - *a < 1e-3 && distance2(s.point(*a), s.point(*b)) < 2.0 * TOLERANCE);
        for w in stops.windows(2) {
            path.push((s.part(w[0], w[1]), i));
            let end = s.point(w[1]);
            let back = path
                .iter()
                .position(|(q, _)| distance2(q.point(0.0), end) < 2.0 * TOLERANCE);
            if let Some(from) = back {
                out.push(path.drain(from..).unzip());
            }
        }
    }
    out
}
