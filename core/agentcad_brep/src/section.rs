//! 平面の断面。線分と円弧の閉じた輪と、輪が互いに離れているかの検査。

use std::f64::consts::{PI, TAU};

use crate::error::{Error, Result};
use crate::math::*;

/// 断面の要素。向きを持つ（t = 0 が始点、1 が終点）。
#[derive(Clone, Copy, Debug, PartialEq)]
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
}

use Segment::{Arc, Line};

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
        }
    }

    pub fn is_circle(&self) -> bool {
        matches!(self, Arc { sweep, .. } if sweep.abs() >= TAU - 1e-12)
    }

    fn length(&self) -> f64 {
        match *self {
            Line { start, end } => distance2(start, end),
            Arc { radius, sweep, .. } => radius * sweep.abs(),
        }
    }

    /// 進む向きの曲がり方（左へ曲がるなら正）。
    fn curvature(&self) -> f64 {
        match *self {
            Line { .. } => 0.0,
            Arc { radius, sweep, .. } => sweep.signum() / radius,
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
        }
    }

    fn distance_to(&self, p: P2) -> f64 {
        distance2(p, self.point(self.closest(p)))
    }
}

/// 2 つの要素がいちばん近づく所の候補: 端点、延長どうしの交点、円の中心から相手へ下ろした足。
/// 最短距離は必ずこのどれかで起きる。
fn encounters(a: &Segment, b: &Segment) -> Vec<P2> {
    let mut at = vec![a.point(0.0), a.point(1.0), b.point(0.0), b.point(1.0)];
    match (*a, *b) {
        (Line { start: p, end: q }, Line { start: r, end: s }) => {
            let (d, e) = (sub2(q, p), sub2(s, r));
            let turn = cross2(d, e);
            if turn.abs() > 1e-12 * distance2(p, q) * distance2(r, s) {
                let t = cross2(sub2(r, p), e) / turn;
                at.push([p[0] + t * d[0], p[1] + t * d[1]]);
            }
        }
        (Line { start, end }, Arc { center, radius, .. })
        | (Arc { center, radius, .. }, Line { start, end }) => {
            let length = distance2(start, end);
            let d = sub2(end, start).map(|v| v / length);
            let v = sub2(center, start);
            let t = v[0] * d[0] + v[1] * d[1];
            let half = (radius * radius - cross2(d, v).powi(2)).max(0.0).sqrt();
            at.extend([t - half, t, t + half].map(|t| [start[0] + t * d[0], start[1] + t * d[1]]));
        }
        (
            Arc {
                center: c, radius: r, ..
            },
            Arc {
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
        }
    };
    outline.iter().map(part).sum()
}

/// 領域が押し出せる形か。輪は閉じ、自分ともほかの輪とも触れ合わず、向きがそろっていること。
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
    let loops: Vec<&Loop> = regions.iter().flat_map(Region::loops).collect();
    for (i, a) in loops.iter().enumerate() {
        for b in &loops[i + 1..] {
            if a.iter().any(|s| b.iter().any(|t| !touching(s, t).is_empty())) {
                return Err(Error::Unsupported("重なる輪郭・接する輪郭"));
            }
        }
    }
    Ok(())
}

fn validate_loop(outline: &Loop) -> Result<()> {
    let n = outline.len();
    if n == 0 || outline.iter().any(|s| s.length() < TOLERANCE) {
        return Err(Error::Invalid("輪郭に長さが 0 の要素があります"));
    }
    if n == 1 {
        return match outline[0].is_circle() {
            true => Ok(()),
            false => Err(Error::Invalid("輪郭が閉じていません")),
        };
    }
    for (i, a) in outline.iter().enumerate() {
        if distance2(a.point(1.0), outline[(i + 1) % n].point(0.0)) > TOLERANCE {
            return Err(Error::Invalid("輪郭が閉じていません"));
        }
        for (j, b) in outline.iter().enumerate().skip(i + 1) {
            // 隣とは、共有する端点でだけ触れてよい
            let shared: Vec<P2> = [(j == i + 1, a.point(1.0)), ((j + 1) % n == i, a.point(0.0))]
                .into_iter()
                .filter_map(|(next, p)| next.then_some(p))
                .collect();
            // なめらかにつながる線と円弧は、つなぎ目の近くでも TOLERANCE より近い。その長さは曲がり方の差で決まる
            let bend = (a.curvature() - b.curvature()).abs();
            let blur = if bend > 0.0 {
                (8.0 * TOLERANCE / bend).sqrt()
            } else {
                0.0
            };
            let apart = |&p: &P2| shared.iter().all(|&q| distance2(p, q) > 10.0 * TOLERANCE + blur);
            if touching(a, b).iter().any(apart) {
                return Err(Error::Unsupported("自分と交わる輪郭"));
            }
        }
    }
    Ok(())
}

/// 円弧を、弦の離れが `chord` 以下になるように分ける数。1 つの弦が見込む角は 15° まで。
pub fn steps(radius: f64, sweep: f64, chord: f64) -> usize {
    let most = 2.0 * (1.0 - (chord / radius).min(1.0)).acos();
    (sweep.abs() / most.clamp(1e-3, PI / 12.0) - 1e-9).ceil().max(1.0) as usize
}
