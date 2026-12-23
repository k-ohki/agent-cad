//! 曲線: 直線と楕円（円は半径のそろった楕円）。
//!
//! 楕円は `center + x cos t + y sin t`。円筒を平面で切った形がちょうどこれになる。

use std::f64::consts::{PI, TAU};

use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// `origin + t · direction`（direction は単位ベクトル。t は長さ）
    Line { origin: P3, direction: P3 },
    /// x・y は互いに直角な半軸
    Ellipse { center: P3, x: P3, y: P3 },
}

use Curve::{Ellipse, Line};

impl Curve {
    /// frame の xy 平面の円（t は x 軸からの角度）。
    pub fn circle(frame: &Frame, radius: f64) -> Curve {
        Ellipse {
            center: frame.origin,
            x: scale(frame.x, radius),
            y: scale(frame.y, radius),
        }
    }

    pub fn point(&self, t: f64) -> P3 {
        match self {
            Line { origin, direction } => along(*origin, *direction, t),
            Ellipse { center, x, y } => along(along(*center, *x, t.cos()), *y, t.sin()),
        }
    }

    /// t についての微分。
    pub fn velocity(&self, t: f64) -> P3 {
        match self {
            Line { direction, .. } => *direction,
            Ellipse { x, y, .. } => add(scale(*x, -t.sin()), scale(*y, t.cos())),
        }
    }

    /// 1 周すると元に戻るか（周期は 2π）。
    pub fn is_periodic(&self) -> bool {
        matches!(self, Ellipse { .. })
    }

    /// 曲線の上（ごく近く）の点のパラメータ。楕円では −π〜π。
    pub fn parameter(&self, p: P3) -> f64 {
        match self {
            Line { origin, direction } => dot(sub(p, *origin), *direction),
            Ellipse { center, x, y } => {
                let d = sub(p, *center);
                (dot(d, *y) / dot(*y, *y)).atan2(dot(d, *x) / dot(*x, *x))
            }
        }
    }

    /// `n · (点 − p)` が増減の向きを変える所（楕円では 2 つ、直線には無い）。
    pub fn turns(&self, n: P3) -> Option<f64> {
        match self {
            Line { .. } => None,
            Ellipse { x, y, .. } => Some(dot(n, *y).atan2(dot(n, *x))),
        }
    }

    /// いちばんきつく曲がる円の半径の目安（折れ線の細かさを決める）。直線は 0。
    pub fn radius(&self) -> f64 {
        match self {
            Line { .. } => 0.0,
            Ellipse { x, y, .. } => norm(*x).max(norm(*y)),
        }
    }

    /// 同じ曲線（向き・始まりは問わない）か。
    pub fn same(&self, other: &Curve) -> bool {
        // 楕円は 5 点、直線は 2 点で決まる。大きさの分だけ離れた点で確かめる
        let near = |p: P3| distance(p, self.point(self.parameter(p))) < TOLERANCE;
        match (self, other) {
            (Line { .. }, Line { origin, direction }) => {
                near(*origin) && near(along(*origin, *direction, 1e3))
            }
            (Ellipse { .. }, Ellipse { .. }) => (0..5).all(|k| near(other.point(f64::from(k)))),
            _ => false,
        }
    }

    /// t に 1 周分を足し引きして、範囲（減る向きでもよい）の始まりから進んだ量にする。
    pub fn ahead(&self, range: (f64, f64), t: f64) -> f64 {
        let forward = (t - range.0) * (range.1 - range.0).signum();
        match self {
            Line { .. } => forward,
            Ellipse { .. } => forward.rem_euclid(TAU),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Line { .. } => "line".into(),
            Ellipse { x, y, .. } if (norm(*x) - norm(*y)).abs() < TOLERANCE => {
                format!("circle r={}", tidy(norm(*x)))
            }
            Ellipse { x, y, .. } => format!("ellipse {} x {}", tidy(norm(*x)), tidy(norm(*y))),
        }
    }
}

/// `a cos t + b sin t = c` の解。接するときは 1 つ。`slack` は左辺の値の許す誤差。
pub fn solve_wave(a: f64, b: f64, c: f64, slack: f64) -> Vec<f64> {
    let (top, middle) = (a.hypot(b), b.atan2(a));
    if c.abs() > top + slack {
        return vec![];
    }
    if top - c.abs() <= slack {
        return vec![wrap(if c >= 0.0 { middle } else { middle + PI })];
    }
    let half = (c / top).acos();
    vec![wrap(middle - half), wrap(middle + half)]
}

/// 角度を −π 以上 π 未満にする。
pub fn wrap(t: f64) -> f64 {
    (t + PI).rem_euclid(TAU) - PI
}
