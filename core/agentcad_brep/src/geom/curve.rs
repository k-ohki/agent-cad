//! 曲線: 直線と、1 周する曲線（楕円・鞍形・留め継ぎ）。1 周する曲線のパラメータは、どれも 0〜2π の角度。
//!
//! 楕円は `center + x cos t + y sin t`。円筒を平面で切った形がちょうどこれになる。円は半径のそろった楕円。

use std::f64::consts::{PI, TAU};

use super::extruded::Extruded;
use super::saddle::Saddle;
use super::{Crossings, Form, Free, Iso, Mitre, Plane, Rail, Spline, Surface, Traced};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// `origin + t · direction`（direction は単位ベクトル。t は長さ）
    Line { origin: P3, direction: P3 },
    /// x・y は互いに直角な半軸
    Ellipse { center: P3, x: P3, y: P3 },
    /// 太さの違う円筒の交線
    Saddle(Box<Saddle>),
    /// 平面の上のなめらかな曲線
    Spline(Box<Spline>),
    /// 掃引の経路の角にできる縁
    Mitre(Box<Mitre>),
    /// 2 つの曲面の、式の無い交線
    Traced(Box<Traced>),
    /// 管に沿った線（丸みが壁に触れる線）
    Rail(Box<Rail>),
    /// ロフトの側面の、切り口か、断面の角をつなぐ縁
    Iso(Box<Iso>),
    /// ほかのソフトから来た、空間の B スプライン
    Free(Box<Free>),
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
            Curve::Spline(s) => s.point(t),
            Curve::Traced(s) => s.point(t),
            Curve::Iso(s) => s.point(t),
            Curve::Rail(s) => s.passing(t).0,
            Curve::Free(s) => s.passing(t).0,
        }
    }

    /// t についての微分。
    /// 位置と速さを一度に。交線では、解くのが 1 回で済む。
    pub fn passing(&self, t: f64) -> (P3, P3) {
        match self {
            Curve::Traced(s) => s.passing(t),
            Curve::Rail(s) => s.passing(t),
            Curve::Free(s) => s.passing(t),
            _ => (self.point(t), self.velocity(t)),
        }
    }

    pub fn velocity(&self, t: f64) -> P3 {
        match self {
            Line { direction, .. } => *direction,
            Ellipse { x, y, .. } => add(scale(*x, -t.sin()), scale(*y, t.cos())),
            Curve::Saddle(s) => s.velocity(t),
            Curve::Mitre(s) => s.velocity(t),
            Curve::Spline(s) => s.velocity(t),
            Curve::Traced(s) => s.velocity(t),
            Curve::Iso(s) => s.velocity(t),
            Curve::Rail(s) => s.passing(t).1,
            Curve::Free(s) => s.passing(t).1,
        }
    }

    /// 1 周すると元に戻るか（周期は 2π）。
    pub fn is_periodic(&self) -> bool {
        match self {
            Line { .. } => false,
            Curve::Traced(s) => s.is_closed(),
            Curve::Iso(s) => s.is_closed(),
            Curve::Rail(s) => s.is_closed(),
            Curve::Free(s) => s.is_closed(),
            Curve::Spline(s) => s.chain.is_closed(),
            _ => true,
        }
    }

    /// 1 点から出て同じ点へ戻るが、そこが角になっている線か（パラメータは 0〜2π）。
    pub fn returns(&self) -> bool {
        matches!(self, Curve::Traced(s) if s.returns())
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
            Curve::Spline(s) => s.parameter(p),
            Curve::Traced(s) => s.parameter(p),
            Curve::Iso(s) => s.parameter(p),
            Curve::Rail(s) => s.parameter(p),
            Curve::Free(s) => s.parameter(p),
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
            Curve::Spline(s) => s.turns(n),
            Curve::Traced(s) => {
                // 節をまたぐと速さが跳ぶので、向きだけで見る
                let known = s.headings().iter().map(|&d| dot(d, n)).collect();
                roots_through(&s.nodes(), known, s.is_closed(), |t| dot(unit(s.velocity(t)), n))
            }
            Curve::Iso(s) if s.is_steady(n) => vec![],
            Curve::Saddle(_) | Curve::Mitre(_) | Curve::Iso(_) | Curve::Rail(_) | Curve::Free(_) => {
                self.roots(|t| dot(self.velocity(t), n))
            }
        }
    }

    /// 点を通り n に直角な平面の、片側に離れているか。目印の点だけで見るので、離れていても `false` のことがある。
    pub fn is_beside(&self, on: P3, n: P3) -> bool {
        let clear = |points: &mut dyn Iterator<Item = P3>, margin: f64| {
            let (lo, hi) = points
                .map(|p| dot(sub(p, on), n))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                });
            lo > margin || hi < -margin
        };
        match self {
            Curve::Traced(s) => clear(&mut s.knots().iter().copied(), s.sag() + TOLERANCE),
            // ベジェは、制御点を囲む凸多角形の中にある
            Curve::Spline(s) => clear(
                &mut s.chain.points().iter().map(|&p| s.plane.point(p, 0.0)),
                TOLERANCE,
            ),
            Curve::Free(s) => clear(&mut s.hull(), TOLERANCE),
            _ => false,
        }
    }

    /// 折れ線にするときの細かさを決める半径（パラメータの 2 階微分のいちばん大きい所）。直線は 0。
    pub fn radius(&self) -> f64 {
        match self {
            Line { .. } => 0.0,
            Ellipse { x, y, .. } => norm(*x).max(norm(*y)),
            Curve::Saddle(_)
            | Curve::Mitre(_)
            | Curve::Traced(_)
            | Curve::Spline(_)
            | Curve::Iso(_)
            | Curve::Rail(_)
            | Curve::Free(_) => {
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
            Curve::Spline(s) => s.stops(),
            Curve::Iso(s) => s.stops(),
            Curve::Rail(s) => s.stops(),
            Curve::Free(s) => s.stops(),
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
                let at = s.nodes();
                let value = at.iter().map(|&t| f(t)).collect();
                roots_through(&at, value, s.is_closed(), f)
            }
            Curve::Spline(s) => {
                let at = open_or_around(s.stops(), s.chain.is_closed());
                let value = at.iter().map(|&t| f(t)).collect();
                roots_through(&at, value, s.chain.is_closed(), f)
            }
            Curve::Iso(s) => {
                let at = open_or_around(s.stops(), s.is_closed());
                let value = at.iter().map(|&t| f(t)).collect();
                roots_through(&at, value, s.is_closed(), f)
            }
            Curve::Rail(s) => {
                let at = open_or_around(s.stops(), s.is_closed());
                let value = at.iter().map(|&t| f(t)).collect();
                roots_through(&at, value, s.is_closed(), f)
            }
            Curve::Free(s) => {
                let at = open_or_around(s.stops(), s.is_closed());
                let value = at.iter().map(|&t| f(t)).collect();
                roots_through(&at, value, s.is_closed(), f)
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
            (Curve::Free(a), Curve::Free(b)) => {
                let on = |a: &Curve, b: &Curve| {
                    (0..=8).all(|k| {
                        let p = a.point(TAU * f64::from(k) / 8.0);
                        distance(b.point(b.parameter(p)), p) < TOLERANCE
                    })
                };
                a.is_closed() == b.is_closed() && (on(self, other) || on(other, self))
            }
            (Curve::Spline(a), Curve::Spline(b)) => {
                let on = |a: &Curve, b: &Curve| {
                    (0..=8).all(|k| {
                        let p = a.point(TAU * f64::from(k) / 8.0);
                        distance(b.point(b.parameter(p)), p) < TOLERANCE
                    })
                };
                a.chain.is_closed() == b.chain.is_closed() && (on(self, other) || on(other, self))
            }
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
        // 1 つの曲面の上の線 `own` では、曲面を通る点か、相手も同じ曲面の上なら、線からの外れ（`aside`）が 0 の点が候補
        let on_face = |own: &Curve, face: &dyn Form, aside: &dyn Fn(P3) -> f64, other: &Curve| {
            let at = match (face.crossings(other), other) {
                (Crossings::At(at), _) => at,
                // 直線には果てが無く、零点を探す範囲が決まらない。直線を含んで面に立つ平面で、線のほうを切る
                (Crossings::Within, Line { origin, direction }) => {
                    return cut(own, *origin, unit(cross(*direction, face.normal(*origin))));
                }
                (Crossings::Within, _) => other.roots(|t| aside(other.point(t))),
            };
            at.into_iter().map(|t| other.point(t)).collect()
        };
        let mut at: Vec<P3> = match (self, other) {
            (Curve::Free(s), other) | (other, Curve::Free(s)) => close_to(s, other),
            (Curve::Traced(s), other) | (other, Curve::Traced(s)) => through(s.surfaces(), other),
            (Curve::Mitre(s), other) | (other, Curve::Mitre(s)) => through(s.surfaces(), other),
            (own @ Curve::Iso(s), other) | (other, own @ Curve::Iso(s)) => {
                on_face(own, s.surface(), &|p| s.aside(p), other)
            }
            (own @ Curve::Rail(s), other) | (other, own @ Curve::Rail(s)) => {
                on_face(own, &*s.surface(), &|p| s.aside(p), other)
            }
            (Curve::Spline(a), Curve::Spline(b)) => a.meets(b),
            (Curve::Spline(s), other @ Line { origin, direction })
            | (other @ Line { origin, direction }, Curve::Spline(s)) => {
                // 線を含み、スプラインの平面に立てた平面で切る。線がその平面に直角なら、線のほうを切る
                let side = cross(*direction, s.plane.z);
                match norm(side) > 1e-6 {
                    true => s.on_plane(*origin, unit(side)).unwrap_or_default(),
                    false => vec![s.parameter(
                        cut(other, s.plane.origin, s.plane.z)
                            .first()
                            .copied()
                            .unwrap_or(*origin),
                    )],
                }
                .into_iter()
                .map(|t| s.point(t))
                .collect()
            }
            (Curve::Spline(s), other @ Ellipse { center, x, y })
            | (other @ Ellipse { center, x, y }, Curve::Spline(s)) => {
                let n = unit(cross(*x, *y));
                match s.on_plane(*center, n) {
                    Some(at) => at.into_iter().map(|t| s.point(t)).collect(),
                    None => {
                        // 同じ平面の上: スプラインを立てた面で楕円を切る
                        let wall = Extruded {
                            frame: s.plane,
                            chain: s.chain.clone(),
                        };
                        match wall.crossings(other) {
                            Crossings::At(at) => at.into_iter().map(|t| other.point(t)).collect(),
                            Crossings::Within => vec![],
                        }
                    }
                }
            }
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
            Curve::Spline(s) => s.describe(),
            Curve::Traced(s) => s.describe(),
            Curve::Iso(s) => s.describe(),
            Curve::Rail(s) => s.describe(),
            Curve::Free(s) => s.describe(),
        }
    }
}

/// 自由な曲線が、ほかの曲線にいちばん近づく点。どちらも平面にも曲面にも結び付いていないので、離れが小さくなる所を直接探す。
fn close_to(s: &Free, other: &Curve) -> Vec<P3> {
    let point = |t: f64| s.passing(t).0;
    let away = |t: f64| distance(other.point(other.parameter(point(t))), point(t));
    let at = s.stops();
    let gaps: Vec<f64> = at.iter().map(|&t| away(t)).collect();
    let mut out = Vec::new();
    for i in 1..at.len() {
        // 離れは、動いた長さより大きくは変わらない
        let step = 1.2 * distance(point(at[i - 1]), point(at[i]));
        if gaps[i - 1] + gaps[i] > step + TOLERANCE {
            continue;
        }
        let (mut lo, mut hi) = (at[i - 1], at[i]);
        for _ in 0..80 {
            let (a, b) = (lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618);
            if away(a) < away(b) {
                hi = b
            } else {
                lo = a
            }
        }
        out.push(point((lo + hi) / 2.0));
    }
    out
}

/// 1 周する曲線では、終わりは始まりと同じなので除く。
fn open_or_around(mut stops: Vec<f64>, around: bool) -> Vec<f64> {
    if around {
        stops.pop();
    }
    stops
}

/// 1 周する曲線が曲面を通る所。高さの符号の変わり目から求めるので、曲面の種類を問わない。
pub fn on_curve(surface: &dyn Form, curve: &Curve) -> Crossings {
    let height = |t: f64| surface.height(curve.point(t));
    match (0..9).all(|k| height(f64::from(k) * 0.7 + 0.1).abs() < TOLERANCE) {
        true => Crossings::Within,
        false => {
            let mut at = curve.roots(height);
            // 曲がりくねった面では、遠い所で高さの符号が急に入れ替わることがある
            at.retain(|&t| height(t).abs() < TOLERANCE);
            Crossings::At(at)
        }
    }
}

/// 直線が、箱に収まる曲面を通る所。零点を分けるときの細かさは `finest` まで。
///
/// 高さは、点が動いた長さより大きくは変わらない。両端の高さの和が区間より長ければ、その間に零点は無い。
pub fn on_line(surface: &dyn Form, finest: f64, origin: P3, direction: P3) -> Crossings {
    let height = |t: f64| surface.height(along(origin, direction, t));
    let Some(bounds) = surface.bounds() else {
        return Crossings::At(vec![]);
    };
    let (center, reach) = (
        scale(add(bounds.lo, bounds.hi), 0.5),
        distance(bounds.lo, bounds.hi) / 2.0,
    );
    let foot = dot(sub(center, origin), direction);
    if distance(along(origin, direction, foot), center) > reach {
        return Crossings::At(vec![]);
    }
    let (from, to) = (foot - reach, foot + reach);
    let mut out = Vec::new();
    let mut left = vec![((from, height(from)), (to, height(to)))];
    while let Some((a, b)) = left.pop() {
        let width = b.0 - a.0;
        let is_same_side = (a.1 > 0.0) == (b.1 > 0.0);
        if is_same_side && a.1.abs() + b.1.abs() > width + TOLERANCE {
            continue;
        }
        if width > finest {
            let t = (a.0 + b.0) / 2.0;
            let middle = (t, height(t));
            left.extend([(middle, b), (a, middle)]);
        } else if is_same_side {
            out.extend(valley(&height, a.0, b.0, a.1 > 0.0));
        } else {
            out.push(bisect(height, a.0, b.0, b.1 > 0.0));
        }
    }
    out.retain(|&t| height(t).abs() < TOLERANCE);
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < TOLERANCE * 1e-2);
    Crossings::At(out)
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
    let value = at.iter().map(|&t| f(t)).collect();
    roots_through(&at, value, true, f).into_iter().map(wrap).collect()
}

/// 並べた所 `at`（そこでの値が `value`）の間にある零点。`around` なら、最後の次は 1 周した最初。
fn roots_through(at: &[f64], value: Vec<f64>, around: bool, f: impl Fn(f64) -> f64) -> Vec<f64> {
    let n = at.len();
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
pub fn valley(f: &impl Fn(f64) -> f64, from: f64, to: f64, positive: bool) -> Vec<f64> {
    let height = |t: f64| if positive { f(t) } else { -f(t) };
    let (mut lo, mut hi) = (from, to);
    let mut ends = (height(lo), height(hi));
    while hi - lo > 1e-7 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        let (at_a, at_b) = (height(a), height(b));
        // 絶対値で比べると、0 を越えているときに谷の底ではなく零点の片方へ寄ってしまう
        let (bottom, low) = if at_a < at_b { (a, at_a) } else { (b, at_b) };
        if low < -TOLERANCE {
            return vec![
                bisect(f, from, bottom, !positive),
                bisect(f, bottom, to, positive),
            ];
        }
        if ends.0.max(ends.1) - low < 0.5 * low {
            return vec![]; // 底は、今の高低の差より深くはならない
        }
        if at_a < at_b {
            (hi, ends.1) = (b, at_b);
        } else {
            (lo, ends.0) = (a, at_a);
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
