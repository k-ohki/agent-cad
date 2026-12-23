//! 平面の曲線（線分・円弧・円・スプライン）。スケッチの編集・断面・経路で共通に使う。
//!
//! 向きを持つ。パラメータ t は始点 0 → 終点 1（範囲の外は、線は延長、円弧は同じ円の続き、
//! スプラインは端の点）。

use std::f64::consts::TAU;
use std::sync::Arc as Shared;

use agentcad_core::bezier;
pub use agentcad_core::bezier::P2;

pub fn distance(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line {
        start: P2,
        end: P2,
    },
    /// `start_angle` から `sweep`（rad。正 = 反時計回り、±2π = 円）だけ進む。
    Arc {
        center: P2,
        radius: f64,
        start_angle: f64,
        sweep: f64,
    },
    /// なめらかにつながった 3 次ベジェの制御点（[`bezier`]）。
    Spline(Shared<[P2]>),
}

use Curve::{Arc, Line, Spline};

/// 角度を 0 以上 2π 未満にする。
fn turn(angle: f64) -> f64 {
    let a = angle.rem_euclid(TAU);
    if a >= TAU {
        0.0
    } else {
        a
    }
}

impl Curve {
    pub fn line(start: P2, end: P2) -> Curve {
        Line { start, end }
    }

    pub fn circle(center: P2, radius: f64) -> Curve {
        Arc {
            center,
            radius,
            start_angle: 0.0,
            sweep: TAU,
        }
    }

    /// 中心・始点・終点を通る円弧（半径は始点までの距離）。始点と終点が同じなら円。
    pub fn arc_through(center: P2, start: P2, end: P2, clockwise: bool) -> Curve {
        let angle = |p: P2| (p[1] - center[1]).atan2(p[0] - center[0]);
        let (a, b) = (angle(start), angle(end));
        let full = |s: f64| if s == 0.0 { TAU } else { s };
        Arc {
            center,
            radius: distance(center, start),
            start_angle: a,
            sweep: if clockwise {
                -full(turn(a - b))
            } else {
                full(turn(b - a))
            },
        }
    }

    /// 1 周する円か、始点に戻るスプラインか。
    pub fn closed(&self) -> bool {
        match self {
            Line { .. } => false,
            Arc { sweep, .. } => sweep.abs() >= TAU,
            Spline(points) => distance(points[0], points[points.len() - 1]) < 1e-12,
        }
    }

    pub fn start(&self) -> P2 {
        match self {
            &Line { start, .. } => start,
            &Arc { .. } => self.point_at(0.0),
            Spline(points) => points[0],
        }
    }

    pub fn end(&self) -> P2 {
        match self {
            &Line { end, .. } => end,
            &Arc { .. } => self.point_at(1.0),
            Spline(points) => points[points.len() - 1],
        }
    }

    pub fn length(&self) -> f64 {
        match self {
            &Line { start, end } => distance(start, end),
            &Arc { radius, sweep, .. } => radius * sweep.abs(),
            Spline(points) => bezier::length(points),
        }
    }

    pub fn reversed(&self) -> Curve {
        match self {
            &Line { start, end } => Line {
                start: end,
                end: start,
            },
            &Arc {
                center,
                radius,
                start_angle,
                sweep,
            } => Arc {
                center,
                radius,
                start_angle: start_angle + sweep,
                sweep: -sweep,
            },
            Spline(points) => Spline(points.iter().rev().copied().collect()),
        }
    }

    pub fn point_at(&self, t: f64) -> P2 {
        match self {
            &Line { start: a, end: b } => [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])],
            &Arc {
                center,
                radius,
                start_angle,
                sweep,
            } => {
                let (sin, cos) = (start_angle + t * sweep).sin_cos();
                [center[0] + radius * cos, center[1] + radius * sin]
            }
            Spline(points) => bezier::point_at(points, t),
        }
    }

    /// 進行方向の単位ベクトル。
    pub fn tangent_at(&self, t: f64) -> P2 {
        match self {
            &Line { start, end } => {
                let length = distance(start, end);
                [(end[0] - start[0]) / length, (end[1] - start[1]) / length]
            }
            &Arc {
                start_angle, sweep, ..
            } => {
                let ((sin, cos), s) = ((start_angle + t * sweep).sin_cos(), sweep.signum());
                [-s * sin, s * cos]
            }
            Spline(points) => bezier::tangent_at(points, t),
        }
    }

    /// p にいちばん近い位置。線は延長も含む。円弧の外の点は、近いほうの端から測る（始点の手前は負、終点の先は
    /// 1 より大きい）。円は 0〜1。
    pub fn parameter(&self, p: P2) -> f64 {
        match self {
            &Line { start, end } => {
                let d = [end[0] - start[0], end[1] - start[1]];
                ((p[0] - start[0]) * d[0] + (p[1] - start[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])
            }
            &Arc {
                center,
                start_angle,
                sweep,
                ..
            } => {
                let around = TAU / sweep.abs();
                let angle = (p[1] - center[1]).atan2(p[0] - center[0]) - start_angle;
                let t = turn(sweep.signum() * angle) / sweep.abs();
                if t > 1.0 + (around - 1.0) / 2.0 {
                    t - around
                } else {
                    t
                }
            }
            Spline(points) => bezier::closest(points, p),
        }
    }

    /// 折れ線の点（両端を含む）。円弧は 1 周を `per_turn` 本の線分にする細かさ。
    pub fn sample(&self, per_turn: usize) -> Vec<P2> {
        match self {
            &Line { start, end } => vec![start, end],
            &Arc { sweep, .. } => {
                let n = (per_turn as f64 * sweep.abs() / TAU).round_ties_even().max(2.0) as usize;
                (0..=n).map(|i| self.point_at(i as f64 / n as f64)).collect()
            }
            Spline(points) => bezier::sample(points, (per_turn / 8).max(2)),
        }
    }

    /// 曲線の上（延長は含まない）までの距離。
    pub fn distance_to(&self, p: P2) -> f64 {
        let t = match self {
            &Line { start, end } if start == end => 0.0,
            _ => self.parameter(p).clamp(0.0, 1.0),
        };
        distance(p, self.point_at(t))
    }

    /// 無限に延ばした直線・円とみなした交点。
    pub fn intersections(&self, other: &Curve) -> Vec<P2> {
        match (self, other) {
            (&Line { start: a, end: b }, &Line { start: c, end: d }) => {
                let den = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
                if den.abs() < 1e-12 {
                    return Vec::new();
                }
                vec![self.point_at(((c[0] - a[0]) * (d[1] - c[1]) - (c[1] - a[1]) * (d[0] - c[0])) / den)]
            }
            (Line { .. }, &Arc { center, radius, .. }) => self.crossings_with_circle(center, radius),
            (&Arc { center, radius, .. }, Line { .. }) => other.crossings_with_circle(center, radius),
            (
                &Arc {
                    center: a,
                    radius: ra,
                    ..
                },
                &Arc {
                    center: b,
                    radius: rb,
                    ..
                },
            ) => circles_cross(a, ra, b, rb),
            (Spline(points), base) | (base, Spline(points)) => base.crossings_with_spline(points),
        }
    }

    /// 無限に延ばした直線・円と、スプラインとの交点。スプラインどうしは折れ線の線分ごとに調べる。
    fn crossings_with_spline(&self, points: &[P2]) -> Vec<P2> {
        const STEPS: usize = 24;
        if let Spline(own) = self {
            let chords = bezier::sample(own, STEPS);
            let within = |c: &Curve, p: &P2| (-1e-9..=1.0 + 1e-9).contains(&c.parameter(*p));
            let each = chords
                .windows(2)
                .filter(|w| distance(w[0], w[1]) > 0.0)
                .flat_map(|w| {
                    let chord = Curve::line(w[0], w[1]);
                    let hits = chord.crossings_with_spline(points);
                    hits.into_iter().filter(|p| within(&chord, p)).collect::<Vec<_>>()
                });
            return each.collect();
        }
        // 直線・円のどちら側にあるか
        let side = |p: P2| match self {
            &Arc { center, radius, .. } => distance(p, center) - radius,
            _ => {
                let (a, b) = (self.start(), self.end());
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            }
        };
        let n = bezier::count(points) * STEPS;
        let at = |i: usize| i as f64 / n as f64;
        let mut found = Vec::new();
        for i in 0..n {
            let (mut lo, mut hi) = (at(i), at(i + 1));
            let (a, b) = (
                side(bezier::point_at(points, lo)),
                side(bezier::point_at(points, hi)),
            );
            if a == 0.0 || a * b >= 0.0 {
                // ちょうど載っている分け目は、次の区間の始まりとして 1 回だけ数える
                if a == 0.0 {
                    found.push(bezier::point_at(points, lo));
                }
                continue;
            }
            for _ in 0..60 {
                let middle = (lo + hi) / 2.0;
                if a * side(bezier::point_at(points, middle)) > 0.0 {
                    lo = middle;
                } else {
                    hi = middle;
                }
            }
            found.push(bezier::point_at(points, (lo + hi) / 2.0));
        }
        found
    }

    /// 直線（線分の延長も含む）と円の交点。
    fn crossings_with_circle(&self, center: P2, radius: f64) -> Vec<P2> {
        let (s, e) = (self.start(), self.end());
        let (d, f) = ([e[0] - s[0], e[1] - s[1]], [s[0] - center[0], s[1] - center[1]]);
        let a = d[0] * d[0] + d[1] * d[1];
        let b = 2.0 * (f[0] * d[0] + f[1] * d[1]);
        let c = f[0] * f[0] + f[1] * f[1] - radius * radius;
        let disc = b * b - 4.0 * a * c;
        if disc < -1e-12 * a * radius * radius {
            return Vec::new();
        }
        let root = disc.max(0.0).sqrt();
        if root <= 1e-9 * a {
            return vec![self.point_at(-b / (2.0 * a))]; // 接する
        }
        vec![
            self.point_at((-b - root) / (2.0 * a)),
            self.point_at((-b + root) / (2.0 * a)),
        ]
    }
}

fn circles_cross(a: P2, ra: f64, b: P2, rb: f64) -> Vec<P2> {
    let d = distance(a, b);
    if d < 1e-12 || d > ra + rb + 1e-9 || d < (ra - rb).abs() - 1e-9 {
        return Vec::new();
    }
    let x = (d * d + ra * ra - rb * rb) / (2.0 * d); // a から、共通弦までの距離
    let h = (ra * ra - x * x).max(0.0).sqrt(); // 弦の長さの半分
    let u = [(b[0] - a[0]) / d, (b[1] - a[1]) / d];
    let m = [a[0] + x * u[0], a[1] + x * u[1]];
    if h < 1e-9 {
        return vec![m]; // 接する
    }
    vec![
        [m[0] - h * u[1], m[1] + h * u[0]],
        [m[0] + h * u[1], m[1] - h * u[0]],
    ]
}

/// 3 点を通る円の中心。一直線に並んでいれば `None`。
pub fn circle_center(a: P2, b: P2, c: P2) -> Option<P2> {
    let (b, c) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let cross = 2.0 * (b[0] * c[1] - b[1] * c[0]);
    let (b2, c2) = (b[0] * b[0] + b[1] * b[1], c[0] * c[0] + c[1] * c[1]);
    (cross.abs() >= 1e-9 * b2.max(1.0)).then(|| {
        [
            a[0] + (c[1] * b2 - b[1] * c2) / cross,
            a[1] + (b[0] * c2 - c[0] * b2) / cross,
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn near(a: P2, b: P2) -> bool {
        distance(a, b) < 1e-9
    }

    #[test]
    fn arc_passes_its_ends_in_both_directions() {
        let (o, a, b) = ([1.0, 2.0], [3.0, 2.0], [1.0, 4.0]);
        for (clockwise, sweep) in [(false, PI / 2.0), (true, -1.5 * PI)] {
            let arc = Curve::arc_through(o, a, b, clockwise);
            assert!(near(arc.start(), a) && near(arc.end(), b));
            assert!((arc.length() - 2.0 * f64::abs(sweep)).abs() < 1e-9);
            assert!(near(arc.reversed().start(), b) && near(arc.reversed().end(), a));
        }
        assert!(Curve::arc_through(o, a, a, false).closed());
    }

    #[test]
    fn parameter_is_the_inverse_of_point_at() {
        let arc = Curve::arc_through([0.0, 0.0], [5.0, 0.0], [0.0, 5.0], false);
        let line = Curve::line([1.0, 1.0], [4.0, 5.0]);
        for t in [-0.2, 0.0, 0.3, 1.0, 1.2] {
            assert!((arc.parameter(arc.point_at(t)) - t).abs() < 1e-9);
            assert!((line.parameter(line.point_at(t)) - t).abs() < 1e-9);
        }
    }

    #[test]
    fn crossings() {
        let circle = Curve::circle([0.0, 0.0], 5.0);
        let across = Curve::line([-9.0, 3.0], [9.0, 3.0]);
        assert_eq!(across.intersections(&circle).len(), 2);
        assert_eq!(
            circle.intersections(&Curve::line([5.0, -1.0], [5.0, 1.0])).len(),
            1
        );
        assert!(circle
            .intersections(&Curve::line([6.0, 0.0], [6.0, 1.0]))
            .is_empty());
        let other = Curve::circle([6.0, 0.0], 5.0);
        let hits = circle.intersections(&other);
        assert!(hits.iter().all(|&p| near(p, [3.0, 4.0]) || near(p, [3.0, -4.0])) && hits.len() == 2);
        assert!(circle.intersections(&Curve::circle([1.0, 0.0], 1.0)).is_empty());
    }

    #[test]
    fn splines_cross_lines_and_circles() {
        let wave = Spline(
            bezier::through(
                &[[0.0, 0.0], [5.0, 3.0], [10.0, 0.0], [15.0, -3.0], [20.0, 0.0]],
                false,
            )
            .into(),
        );
        let across = Curve::line([-1.0, 1.0], [21.0, 1.0]);
        let hits = wave.intersections(&across);
        assert_eq!(hits.len(), 2);
        assert!(hits
            .iter()
            .all(|p| (p[1] - 1.0).abs() < 1e-9 && wave.distance_to(*p) < 1e-9));
        let circle = Curve::circle([5.0, 3.0], 1.0);
        assert_eq!(circle.intersections(&wave).len(), 2);
        let steep = Spline(bezier::through(&[[4.0, -5.0], [5.0, 0.0], [4.0, 8.0]], false).into());
        assert_eq!(steep.intersections(&wave).len(), 1);
        assert!(near(wave.reversed().start(), wave.end()));
    }

    #[test]
    fn distance_stops_at_the_ends() {
        let arc = Curve::arc_through([0.0, 0.0], [5.0, 0.0], [0.0, 5.0], false);
        assert!((arc.distance_to([5.0, -2.0]) - 2.0).abs() < 1e-9);
        assert!((Curve::line([0.0, 0.0], [4.0, 0.0]).distance_to([7.0, 4.0]) - 5.0).abs() < 1e-9);
        assert_eq!(Curve::line([1.0, 1.0], [1.0, 1.0]).distance_to([1.0, 3.0]), 2.0);
    }

    #[test]
    fn three_points_give_a_circle() {
        let c = circle_center([5.0, 0.0], [0.0, 5.0], [-5.0, 0.0]).unwrap();
        assert!(near(c, [0.0, 0.0]));
        assert_eq!(circle_center([0.0, 0.0], [1.0, 1.0], [2.0, 2.0]), None);
    }
}
