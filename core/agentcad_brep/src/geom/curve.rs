//! 曲線: 直線と、1 周する曲線（楕円・鞍形・留め継ぎ）。1 周する曲線のパラメータは、どれも 0〜2π の角度。
//!
//! 楕円は `center + x cos t + y sin t`。円筒を平面で切った形がちょうどこれになる。円は半径のそろった楕円。

use std::f64::consts::{PI, TAU};

use super::saddle::Saddle;
use super::{Crossings, Form, Mitre, Plane, Surface, Traced};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// `origin + t · direction`（direction は単位ベクトル。t は長さ）
    Line { origin: P3, direction: P3 },
    /// x・y は互いに直角な半軸
    Ellipse { center: P3, x: P3, y: P3 },
    /// 太さの違う円筒の交線
    Saddle(Box<Saddle>),
    /// 掃引の経路の角にできる縁
    Mitre(Box<Mitre>),
    /// 2 つの曲面の、式の無い交線
    Traced(Box<Traced>),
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
            Curve::Mitre(s) => s.point(t),
            Curve::Traced(s) => s.point(t),
        }
    }

    /// t についての微分。
    pub fn velocity(&self, t: f64) -> P3 {
        match self {
            Line { direction, .. } => *direction,
            Ellipse { x, y, .. } => add(scale(*x, -t.sin()), scale(*y, t.cos())),
            Curve::Saddle(s) => s.velocity(t),
            Curve::Mitre(s) => s.velocity(t),
            Curve::Traced(s) => s.velocity(t),
        }
    }

    /// 1 周すると元に戻るか（周期は 2π）。
    pub fn is_periodic(&self) -> bool {
        match self {
            Line { .. } => false,
            Curve::Traced(s) => s.is_closed(),
            _ => true,
        }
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
            Curve::Mitre(s) => s.parameter(p),
            Curve::Traced(s) => s.parameter(p),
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
            Curve::Saddle(_) | Curve::Mitre(_) | Curve::Traced(_) => self.roots(|t| dot(self.velocity(t), n)),
        }
    }

    /// 折れ線にするときの細かさを決める半径（パラメータの 2 階微分のいちばん大きい所）。直線は 0。
    pub fn radius(&self) -> f64 {
        match self {
            Line { .. } => 0.0,
            Ellipse { x, y, .. } => norm(*x).max(norm(*y)),
            Curve::Saddle(_) | Curve::Mitre(_) | Curve::Traced(_) => {
                // 節の所では速さがわずかに変わるので、節をまたがない所で測る
                let stops = self.stops();
                let bend = |w: &[f64]| {
                    let (a, b) = (w[0] * 0.9 + w[1] * 0.1, w[0] * 0.1 + w[1] * 0.9);
                    norm(sub(self.velocity(b), self.velocity(a))) / (b - a)
                };
                stops.windows(2).map(bend).fold(0.0, f64::max)
            }
        }
    }

    /// 0〜2π を、値や曲がり方が急に変わらない区間に分けた区切り（零点を探す・積分するときの刻み）。直線では空。
    pub fn stops(&self) -> Vec<f64> {
        let even = |n: u32| (0..=n).map(|k| TAU * f64::from(k) / f64::from(n)).collect();
        match self {
            Line { .. } => vec![],
            Ellipse { .. } => even(8),
            Curve::Saddle(_) | Curve::Mitre(_) => even(48),
            Curve::Traced(s) => s.stops().collect(),
        }
    }

    /// 範囲を、[`Curve::stops`] の区切りで分けたもの（進む順）。
    pub fn pieces(&self, range: (f64, f64)) -> Vec<(f64, f64)> {
        let (sign, length) = ((range.1 - range.0).signum(), (range.1 - range.0).abs());
        let stops = self.stops().into_iter().map(|t| self.ahead(range, t));
        let mut at: Vec<f64> = stops.filter(|&a| a > 1e-12 && a < length - 1e-12).collect();
        at.extend([0.0, length]);
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| *a - *b < 1e-12);
        let t = |a: f64| range.0 + sign * a;
        at.windows(2).map(|w| (t(w[0]), t(w[1]))).collect()
    }

    /// 曲線の上の値が 0 になる所。
    pub fn roots(&self, f: impl Fn(f64) -> f64) -> Vec<f64> {
        match self {
            Curve::Traced(s) => {
                // 節の間隔は曲がり方に合わせてあるが、相手の細かさは知らないので、もう 2 つずつに分ける
                let stops: Vec<f64> = s.stops().collect();
                let mut at: Vec<f64> = stops
                    .windows(2)
                    .flat_map(|w| [w[0], (w[0] + w[1]) / 2.0])
                    .collect();
                if !s.is_closed() {
                    at.push(TAU);
                }
                roots_through(&at, s.is_closed(), f)
            }
            _ => roots_around(f),
        }
    }

    /// 線の端になっている点（2 つの曲面が接する所で終わる交線だけにある）。
    pub fn pinches(&self) -> Vec<P3> {
        match self {
            Curve::Traced(s) => s.pinches().collect(),
            _ => vec![],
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
            (Curve::Traced(s), Curve::Traced(o)) if !s.is_closed() || !o.is_closed() => {
                // 箱で切られた線は、端がそろわない。同じ曲面の交線で、真ん中どうしが重なればよい
                let own = |c: &Traced, t: &Traced| c.surfaces().iter().all(|a| t.surfaces().contains(a));
                own(s, o)
                    && (near(other.point(TAU / 2.0)) || {
                        let p = self.point(TAU / 2.0);
                        distance(p, other.point(other.parameter(p))) < TOLERANCE
                    })
            }
            _ => (0..5).all(|k| near(other.point(f64::from(k)))),
        }
    }

    /// t に 1 周分を足し引きして、範囲（減る向きでもよい）の始まりから進んだ量にする。
    pub fn ahead(&self, range: (f64, f64), t: f64) -> f64 {
        let forward = (t - range.0) * (range.1 - range.0).signum();
        match self.is_periodic() {
            false => forward,
            true => forward.rem_euclid(TAU),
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
        // 2 つの曲面の上にある曲線では、相手が曲面を通る点だけが候補
        let through = |surfaces: &[Surface; 2], other: &Curve| {
            let at = surfaces.iter().find_map(|c| match c.crossings(other) {
                Crossings::At(at) => Some(at),
                Crossings::Within => None,
            });
            at.unwrap_or_default()
                .into_iter()
                .map(|t| other.point(t))
                .collect()
        };
        let mut at: Vec<P3> = match (self, other) {
            (Curve::Traced(s), other) | (other, Curve::Traced(s)) => through(s.surfaces(), other),
            (Curve::Mitre(s), other) | (other, Curve::Mitre(s)) => through(s.surfaces(), other),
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
            Curve::Mitre(s) => s.describe(),
            Curve::Traced(s) => s.describe(),
        }
    }
}

/// 1 周する曲線が曲面を通る所。高さの符号の変わり目から求めるので、曲面の種類を問わない。
pub fn on_curve(surface: &dyn Form, curve: &Curve) -> Crossings {
    let height = |t: f64| surface.height(curve.point(t));
    match (0..9).all(|k| height(f64::from(k) * 0.7 + 0.1).abs() < TOLERANCE) {
        true => Crossings::Within,
        false => Crossings::At(curve.roots(height)),
    }
}

/// 桁落ちで少しずれた零点を、本当の関数で仕上げる。
pub fn polished(mut at: Vec<f64>, f: impl Fn(f64) -> f64) -> Vec<f64> {
    const H: f64 = 1e-6;
    for t in &mut at {
        for _ in 0..3 {
            let slope = (f(*t + H) - f(*t - H)) / (2.0 * H);
            // 接する所では傾きが 0 に近く、割ると飛んでいく
            if slope.abs() > 1e-3 {
                *t -= f(*t) / slope;
            }
        }
    }
    at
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
    let at: Vec<f64> = (0..PIECES)
        .map(|i| -PI + TAU * (i as f64 + 0.37) / PIECES as f64)
        .collect();
    roots_through(&at, true, f).into_iter().map(wrap).collect()
}

/// 並べた所の間にある零点。`around` なら、最後の次は 1 周した最初。
fn roots_through(at: &[f64], around: bool, f: impl Fn(f64) -> f64) -> Vec<f64> {
    let n = at.len();
    let value: Vec<f64> = at.iter().map(|&t| f(t)).collect();
    let next = |i: usize| if i + 1 < n { at[i + 1] } else { at[0] + TAU };
    let last = |i: usize| if i > 0 { at[i - 1] } else { at[n - 1] - TAU };
    let mut out: Vec<f64> = Vec::new();
    for i in 0..if around { n } else { n - 1 } {
        let (before, here, after) = (value[(i + n - 1) % n], value[i], value[(i + 1) % n]);
        if (here > 0.0) != (after > 0.0) {
            out.push(bisect(&f, at[i], next(i), after > 0.0));
        } else if (around || i > 0)
            && here.abs() <= before.abs()
            && here.abs() < after.abs()
            && (before > 0.0) == (here > 0.0)
        {
            out.extend(valley(&f, last(i), next(i), here > 0.0));
        }
    }
    if !around && n > 0 {
        // 端がちょうど 0 のことがある
        out.extend(
            [0, n - 1]
                .into_iter()
                .filter(|&i| value[i].abs() < TOLERANCE * 1e-3)
                .map(|i| at[i]),
        );
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    }
    out
}

/// 0 に近づいて離れる谷の、零点（0〜2 個）。
fn valley(f: &impl Fn(f64) -> f64, from: f64, to: f64, positive: bool) -> Vec<f64> {
    let (mut lo, mut hi) = (from, to);
    for _ in 0..80 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        // 絶対値で比べると、0 を越えているときに谷の底ではなく零点の片方へ寄ってしまう
        if (f(a) < f(b)) == positive {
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
    let bottom = match bend == 0.0 {
        true => near,
        false => near - H * (right - left) / (2.0 * bend),
    };
    // 接する所は、丸めで符号がどちらにも出る。1 つにまとめる
    if f(bottom).abs() < TOLERANCE * 1e-3 {
        vec![bottom]
    } else if (f(bottom) > 0.0) != positive {
        vec![
            bisect(f, from, bottom, !positive),
            bisect(f, bottom, to, positive),
        ]
    } else if f(bottom).abs() < TOLERANCE {
        vec![bottom]
    } else {
        vec![]
    }
}
