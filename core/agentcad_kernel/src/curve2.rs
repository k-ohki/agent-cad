//! 平面の曲線（線分・円弧・スプライン）。向きを持ち、パラメータ t は始点 0 → 終点 1。

use std::f64::consts::TAU;
use std::sync::Arc as Shared;

use agentcad_core::bezier;
pub use agentcad_core::bezier::P2;

/// 向きつきの要素: 線分 `(ax, ay, bx, by)` か円弧 `(cx, cy, r, 開始角 rad, 角度 rad)`（角度が負なら時計回り、±2π なら円）、
/// なめらかにつながった 3 次ベジェの制御点（[`bezier`]。1 つの要素で、側面は 1 枚になる）。
#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Line(f64, f64, f64, f64),
    Arc(f64, f64, f64, f64, f64),
    Spline(Shared<[P2]>),
}

impl Segment {
    pub fn line(a: P2, b: P2) -> Segment {
        Segment::Line(a[0], a[1], b[0], b[1])
    }

    pub fn point_at(&self, t: f64) -> P2 {
        match self {
            &Segment::Line(ax, ay, bx, by) => [ax + t * (bx - ax), ay + t * (by - ay)],
            &Segment::Arc(cx, cy, r, start, sweep) => {
                let (sin, cos) = (start + t * sweep).sin_cos();
                [cx + r * cos, cy + r * sin]
            }
            Segment::Spline(points) => bezier::point_at(points, t),
        }
    }

    pub fn start(&self) -> P2 {
        match self {
            &Segment::Line(ax, ay, ..) => [ax, ay],
            Segment::Arc(..) => self.point_at(0.0),
            Segment::Spline(points) => points[0],
        }
    }

    pub fn end(&self) -> P2 {
        match self {
            &Segment::Line(.., bx, by) => [bx, by],
            Segment::Arc(..) => self.point_at(1.0),
            Segment::Spline(points) => points[points.len() - 1],
        }
    }

    /// 進行方向の単位ベクトル。
    pub fn tangent_at(&self, t: f64) -> P2 {
        match self {
            &Segment::Line(ax, ay, bx, by) => {
                let length = distance([ax, ay], [bx, by]);
                [(bx - ax) / length, (by - ay) / length]
            }
            &Segment::Arc(.., start, sweep) => {
                let (sin, cos) = (start + t * sweep).sin_cos();
                let sign = 1f64.copysign(sweep);
                [-sign * sin, sign * cos]
            }
            Segment::Spline(points) => bezier::tangent_at(points, t),
        }
    }

    /// `p` にいちばん近い位置 t（0〜1）。
    pub fn closest(&self, p: P2) -> f64 {
        let t = match self {
            &Segment::Line(ax, ay, bx, by) => {
                let (dx, dy) = (bx - ax, by - ay);
                ((p[0] - ax) * dx + (p[1] - ay) * dy) / (dx * dx + dy * dy).max(1e-300)
            }
            &Segment::Arc(cx, cy, _, start, sweep) => {
                let turn = TAU / sweep.abs();
                let angle = (p[1] - cy).atan2(p[0] - cx) - start;
                let t = (1f64.copysign(sweep) * angle).rem_euclid(TAU) / sweep.abs();
                // 円弧の外の点は、近いほうの端から測る
                if t > 1.0 + (turn - 1.0) / 2.0 {
                    t - turn
                } else {
                    t
                }
            }
            Segment::Spline(points) => bezier::closest(points, p),
        };
        t.clamp(0.0, 1.0)
    }

    pub fn distance_to(&self, p: P2) -> f64 {
        distance(p, self.point_at(self.closest(p)))
    }

    /// 折れ線の点（両端を含む）。1 周を 32 本の線分にする細かさ。
    pub fn sample(&self) -> Vec<P2> {
        let n = match self {
            Segment::Line(..) => 1,
            &Segment::Arc(.., sweep) => ((32.0 * sweep.abs() / TAU).round() as usize).max(2),
            Segment::Spline(points) => return bezier::sample(points, 8),
        };
        (0..=n).map(|i| self.point_at(i as f64 / n as f64)).collect()
    }
}

pub fn distance(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
