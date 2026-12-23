//! 曲線: 直線と、1 周する曲線（楕円・鞍形）。1 周する曲線のパラメータは、どれも 0〜2π の角度。
//!
//! 楕円は `center + x cos t + y sin t`。円筒を平面で切った形がちょうどこれになる。円は半径のそろった楕円。

use std::f64::consts::{PI, TAU};

use super::saddle::Saddle;
use super::{Crossings, Form, Plane};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// `origin + t · direction`（direction は単位ベクトル。t は長さ）
    Line { origin: P3, direction: P3 },
    /// x・y は互いに直角な半軸
    Ellipse { center: P3, x: P3, y: P3 },
    /// 太さの違う円筒の交線
    Saddle(Box<Saddle>),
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
            Curve::Saddle(s) => s.point(t),
        }
    }

    /// t についての微分。
    pub fn velocity(&self, t: f64) -> P3 {
        match self {
            Line { direction, .. } => *direction,
            Ellipse { x, y, .. } => add(scale(*x, -t.sin()), scale(*y, t.cos())),
            Curve::Saddle(s) => s.velocity(t),
        }
    }

    /// 1 周すると元に戻るか（周期は 2π）。
    pub fn is_periodic(&self) -> bool {
        !matches!(self, Line { .. })
    }

    /// 曲線の上（ごく近く）の点のパラメータ。1 周する曲線では −π〜π。
    pub fn parameter(&self, p: P3) -> f64 {
        match self {
            Line { origin, direction } => dot(sub(p, *origin), *direction),
            Ellipse { center, x, y } => {
                let d = sub(p, *center);
                (dot(d, *y) / dot(*y, *y)).atan2(dot(d, *x) / dot(*x, *x))
            }
            Curve::Saddle(s) => s.parameter(p),
        }
    }

    /// n の向きに測って、進む・戻るが切り替わる所。
    pub fn turns(&self, n: P3) -> Vec<f64> {
        match self {
            Line { .. } => vec![],
            Ellipse { x, y, .. } => {
                let t = dot(n, *y).atan2(dot(n, *x));
                vec![t, t + PI]
            }
            Curve::Saddle(s) => roots_around(|t| dot(s.velocity(t), n)),
        }
    }

    /// 折れ線にするときの細かさを決める半径（パラメータの 2 階微分のいちばん大きい所）。直線は 0。
    pub fn radius(&self) -> f64 {
        match self {
            Line { .. } => 0.0,
            Ellipse { x, y, .. } => norm(*x).max(norm(*y)),
            Curve::Saddle(s) => {
                const PIECES: u32 = 64;
                let step = TAU / f64::from(PIECES);
                let bend = |k: u32| {
                    let t = f64::from(k) * step;
                    norm(sub(s.velocity(t + step / 2.0), s.velocity(t - step / 2.0))) / step
                };
                (0..PIECES).map(bend).fold(0.0, f64::max)
            }
        }
    }

    /// 積分するとき、1 度に進んでよい幅。
    pub fn smooth_step(&self) -> f64 {
        match self {
            Line { .. } => f64::INFINITY,
            Ellipse { .. } => PI / 4.0,
            Curve::Saddle(_) => PI / 24.0,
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
            (Line { .. }, _) | (_, Line { .. }) => false,
            _ => (0..5).all(|k| near(other.point(f64::from(k)))),
        }
    }

    /// t に 1 周分を足し引きして、範囲（減る向きでもよい）の始まりから進んだ量にする。
    pub fn ahead(&self, range: (f64, f64), t: f64) -> f64 {
        let forward = (t - range.0) * (range.1 - range.0).signum();
        match self {
            Line { .. } => forward,
            _ => forward.rem_euclid(TAU),
        }
    }

    /// ほかの曲線と出会う点の候補（重なる曲線では空）。ほんとうに両方の上にあるものだけを返す。
    pub fn meets(&self, other: &Curve) -> Vec<P3> {
        // 直線と楕円は平面の上にある。片方を含む平面で、もう片方を切る
        let cut = |curve: &Curve, on: P3, normal: P3| {
            let plane = Plane(Frame::new(on, sideways(normal), cross(normal, sideways(normal))));
            match plane.crossings(curve) {
                Crossings::At(at) => at.into_iter().map(|t| curve.point(t)).collect(),
                Crossings::Within => vec![],
            }
        };
        let mut at: Vec<P3> = match (self, other) {
            // 鞍形は 2 つの円筒の上にある。相手が円筒を通る点だけが候補
            (Curve::Saddle(s), other) | (other, Curve::Saddle(s)) => {
                let through = s.cylinders().into_iter().find_map(|c| match c.crossings(other) {
                    Crossings::At(at) => Some(at),
                    Crossings::Within => None,
                });
                let at = through.unwrap_or_default().into_iter();
                at.map(|t| other.point(t)).collect()
            }
            (Line { origin, direction: d }, Line { direction: e, .. }) => {
                let across = cross(*d, *e);
                match norm(across) < PARALLEL {
                    true => vec![],
                    false => cut(other, *origin, unit(cross(*d, across))),
                }
            }
            (line @ Line { origin, direction }, round @ Ellipse { center, x, y })
            | (round @ Ellipse { center, x, y }, line @ Line { origin, direction }) => {
                let n = unit(cross(*x, *y));
                let mut at = cut(line, *center, n);
                // 線が楕円の平面の上なら、線に沿って立てた平面で楕円を切る
                let side = cross(*direction, n);
                if norm(side) > 0.5 {
                    at.extend(cut(round, *origin, unit(side)));
                }
                at
            }
            (Ellipse { center, x, y }, Ellipse { x: z, y: w, .. }) => {
                let (n, m) = (unit(cross(*x, *y)), unit(cross(*z, *w)));
                let height = |t: f64| {
                    let d = sub(other.point(t), *center);
                    let (a, b) = (dot(d, *x) / dot(*x, *x), dot(d, *y) / dot(*y, *y));
                    (a.hypot(b) - 1.0) * norm(*x).min(norm(*y))
                };
                match norm(cross(n, m)) < 1e-6 {
                    true if self.same(other) => vec![],
                    true => roots_around(height).into_iter().map(|t| other.point(t)).collect(),
                    false => cut(other, *center, n),
                }
            }
        };
        let on = |curve: &Curve, p: P3| distance(curve.point(curve.parameter(p)), p) < TOLERANCE;
        at.retain(|&p| on(self, p) && on(other, p));
        at
    }

    pub fn describe(&self) -> String {
        match self {
            Line { .. } => "line".into(),
            Ellipse { x, y, .. } if (norm(*x) - norm(*y)).abs() < TOLERANCE => {
                format!("circle r={}", tidy(norm(*x)))
            }
            Ellipse { x, y, .. } => format!("ellipse {} x {}", tidy(norm(*x)), tidy(norm(*y))),
            Curve::Saddle(s) => s.describe(),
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

/// 1 周する関数の零点。円と円筒では多くて 4 つなので、64 に分けて符号の変わる所と、0 に触れる谷を探す。
pub fn roots_around(f: impl Fn(f64) -> f64) -> Vec<f64> {
    const PIECES: usize = 64;
    let at = |i: usize| -PI + TAU * (i as f64 + 0.37) / PIECES as f64;
    let value: Vec<f64> = (0..PIECES).map(|i| f(at(i))).collect();
    let mut out: Vec<f64> = Vec::new();
    for i in 0..PIECES {
        let (before, here, after) = (
            value[(i + PIECES - 1) % PIECES],
            value[i],
            value[(i + 1) % PIECES],
        );
        if (here > 0.0) != (after > 0.0) {
            out.push(bisect(&f, at(i), at(i + 1), after > 0.0));
        } else if here.abs() <= before.abs() && here.abs() < after.abs() && (before > 0.0) == (here > 0.0) {
            // 0 に近づいて離れる谷: いちばん近い所を絞り込む
            let (mut lo, mut hi) = (at(i) - TAU / PIECES as f64, at(i + 1));
            for _ in 0..80 {
                let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if f(a).abs() < f(b).abs() {
                    hi = b;
                } else {
                    lo = a;
                }
            }
            // 谷の底では値がほとんど変わらず、比べるだけでは 1e-8 rad までしか絞れない。左右の値の釣り合いで仕上げる
            const H: f64 = 1e-5;
            let near = (lo + hi) / 2.0;
            let (left, middle, right) = (f(near - H), f(near), f(near + H));
            let bend = left - 2.0 * middle + right;
            let bottom = if bend == 0.0 {
                near
            } else {
                near - H * (right - left) / (2.0 * bend)
            };
            // 接する所は、丸めで符号がどちらにも出る。1 つにまとめる
            if f(bottom).abs() < TOLERANCE * 1e-3 {
                out.push(bottom);
            } else if (f(bottom) > 0.0) != (here > 0.0) {
                out.push(bisect(&f, at(i) - TAU / PIECES as f64, bottom, here <= 0.0));
                out.push(bisect(&f, bottom, at(i + 1), here > 0.0));
            } else if f(bottom).abs() < TOLERANCE {
                out.push(bottom);
            }
        }
    }
    out.into_iter().map(wrap).collect()
}
