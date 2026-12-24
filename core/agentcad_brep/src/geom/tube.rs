//! 平面のなめらかな曲線に沿って、円を動かした面（スプラインの縁の丸み）。u は曲線に沿った長さ、v は管のまわりの角度。
//!
//! 直線に沿えば円筒、円に沿えばトーラスになる。それらには専用の式があるので、ここへ来るのはスプラインだけ。
//!
//! 丸みに使うのは管のまわりの一部だけなので、縦に 1 周する曲面としては扱わない。角度は使う所の真ん中から測り、
//! 値の跳ぶ所を反対側へ追いやっておく。円の断面のスイープでは、まわり全部を使う（[`Tube::is_whole`]）。

use std::f64::consts::TAU;

use super::bspline::Grid;
use super::curve::{on_curve, valley, wrap};
use super::fit;
use super::{Chain, Crossings, Curve, Form, Spline, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// 曲線は frame の xy 平面の上。法線は、円の中心から外へ。
#[derive(Clone, Debug, PartialEq)]
pub struct Tube {
    pub frame: Frame,
    /// 円の中心の通り道
    pub chain: Chain,
    pub radius: f64,
    /// 使う所の真ん中の向き。通り道の右を 0、frame の z を π/2 とした角度
    pub middle: f64,
    /// 管のまわり全部を使うか
    pub is_whole: bool,
}

/// 点のそばの、通り道と円の様子。
struct Place {
    /// 通り道に沿った長さと、そこのベジェの位置
    s: f64,
    x: f64,
    /// 円の中心
    center: P3,
    /// 通り道の右
    right: P3,
    /// 円の断面での、中心から点まで (右へ, 上へ)
    across: P2,
}

impl Tube {
    fn place(&self, p: P3) -> Place {
        let [x, y, z] = self.frame.local(p);
        let spot = self.chain.nearest([x, y]);
        let right = [spot.along[1], -spot.along[0]];
        Place {
            s: spot.s,
            x: spot.x,
            center: self.frame.point(spot.at, 0.0),
            right: self.lifted(right),
            across: [dot2(sub2([x, y], spot.at), right), z],
        }
    }

    fn lifted(&self, [x, y]: P2) -> P3 {
        add(scale(self.frame.x, x), scale(self.frame.y, y))
    }

    /// u が 1 増えたときの、通り道の長さ。
    fn pace(&self) -> f64 {
        match self.chain.is_closed() {
            true => self.chain.length() / TAU,
            false => 1.0,
        }
    }

    /// 通り道の x の所の、断面の円。
    fn ring(&self, x: f64) -> Curve {
        let [a, b] = self.chain.tangent(x);
        let center = self.frame.point(self.chain.point(x), 0.0);
        Curve::circle(
            &Frame::new(center, self.lifted([b, -a]), self.frame.z),
            self.radius,
        )
    }

    /// 通り道の平面から `h` の高さで切った線。平面が上か下で触れるときは、通り道をそのまま移した線になる。
    pub fn slice(&self, h: f64) -> Result<Vec<Curve>> {
        let lifted = |chain: Chain| {
            let plane = self.frame.moved_to(along(self.frame.origin, self.frame.z, h));
            Curve::Spline(Box::new(Spline { plane, chain }))
        };
        if h.abs() > self.radius + TOLERANCE {
            return Ok(vec![]);
        }
        if h.abs() > self.radius - TOLERANCE {
            return Ok(vec![lifted(self.chain.clone())]);
        }
        let half = (self.radius * self.radius - h * h).sqrt();
        let pair = self.chain.beside([-half, half]);
        let pair = pair.ok_or(Error::Unsupported("通り道の曲がり方より太い管を切る形"))?;
        Ok(pair.map(lifted).to_vec())
    }

    /// 管のまわりの角度が v の所の、通り道に沿った線。曲がり方より太い管では `None`。
    pub fn rail(&self, v: f64) -> Option<Curve> {
        let (sin, cos) = (self.middle + v).sin_cos();
        let [chain] = self.chain.beside([self.radius * cos])?;
        let up = along(self.frame.origin, self.frame.z, self.radius * sin);
        let plane = self.frame.moved_to(up);
        Some(Curve::Spline(Box::new(Spline { plane, chain })))
    }

    /// 同じ面の B スプライン。s は通り道に沿い、t は管のまわりの角度（`around` の始めから終わりまで）。
    pub fn grid(&self, around: [f64; 2]) -> Result<Grid> {
        let r = self.radius;
        let corner = |[x, t]: P2, [inside, _]: P2| {
            let (sin, cos) = (self.middle + t).sin_cos();
            let [a, b] = self.chain.tangent(inside);
            let (right, d) = (self.lifted([b, -a]), self.lifted(self.chain.velocity(inside)));
            // 通り道が左へ曲がると、右側の点ほど長く進む
            let bend = r * self.chain.curvature(inside);
            let center = self.frame.point(self.chain.point(x), r * sin);
            [
                along(center, right, r * cos),
                scale(d, 1.0 + bend * cos),
                along(scale(right, -r * sin), self.frame.z, r * cos),
                scale(d, -bend * sin),
            ]
        };
        fit::grid(
            self.chain.starts().to_vec(),
            vec![around[0], (around[0] + around[1]) / 2.0, around[1]],
            corner,
            |_, p| self.height(p),
        )
    }

    /// 直線の上で、高さが 0 になる所。
    ///
    /// 高さは、点が動いた長さより大きくは変わらない。両端の高さの和が区間より長ければ、その間に零点は無い。
    fn on_line(&self, origin: P3, direction: P3) -> Vec<f64> {
        let height = |t: f64| self.height(along(origin, direction, t));
        let Some(bounds) = self.bounds() else {
            return vec![];
        };
        let (center, reach) = (
            scale(add(bounds.lo, bounds.hi), 0.5),
            distance(bounds.lo, bounds.hi) / 2.0,
        );
        let foot = dot(sub(center, origin), direction);
        if distance(along(origin, direction, foot), center) > reach {
            return vec![];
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
            if width > 0.05 * self.radius {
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
        out
    }
}

impl Form for Tube {
    fn height(&self, p: P3) -> f64 {
        norm2(self.place(p).across) - self.radius
    }

    fn normal(&self, p: P3) -> P3 {
        self.near(p).1
    }

    fn near(&self, p: P3) -> (f64, P3) {
        let at = self.place(p);
        let far = norm2(at.across);
        let [out, up] = at.across.map(|v| v / far);
        (far - self.radius, along(scale(at.right, out), self.frame.z, up))
    }

    fn piece(&self, p: P3) -> usize {
        let [x, y, _] = self.frame.local(p);
        self.chain.number([x, y])
    }

    fn rightward(&self, p: P3) -> P3 {
        cross(self.frame.z, self.place(p).right)
    }

    fn uv(&self, p: P3) -> P2 {
        let Place { s, across, .. } = self.place(p);
        [s / self.pace(), wrap(across[1].atan2(across[0]) - self.middle)]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let spot = self.chain.at_length(u * self.pace());
        let (sin, cos) = (self.middle + v).sin_cos();
        let right = [spot.along[1], -spot.along[0]];
        self.frame
            .point(along2(spot.at, right, self.radius * cos), self.radius * sin)
    }

    fn period(&self) -> Option<f64> {
        self.chain.is_closed().then_some(TAU)
    }

    fn lap(&self) -> Option<f64> {
        self.is_whole.then_some(TAU)
    }

    fn is_above(&self, p: P3, q: P3) -> bool {
        // 円を含む平面は、管のほかの所も通る
        let gap = (self.place(p).s - self.place(q).s).abs();
        let gap = match self.chain.is_closed() {
            true => gap.min(self.chain.length() - gap),
            false => gap,
        };
        gap < 1e-4 * self.chain.length()
    }

    /// 曲がった所では内と外で長さが違うが、通り道での長さで代表させる。
    fn around(&self, _: f64) -> f64 {
        self.pace()
    }

    /// 通り道のベジェの境目では、曲がり方が跳ぶ。
    fn creases(&self) -> [Vec<f64>; 2] {
        // ベジェの幅は、それぞれの長さにしてある
        let us = self.chain.starts().iter().map(|&x| x / self.pace());
        [us.collect(), vec![]]
    }

    fn turning(&self, p: P3, d: P3) -> f64 {
        let at = self.place(p);
        let stretch = 1.0 + at.across[0] * self.chain.curvature(at.x);
        dot(d, cross(self.frame.z, at.right)) / (stretch * self.pace())
    }

    fn climb(&self) -> f64 {
        self.radius
    }

    fn widest(&self, chord: f64, _: f64) -> f64 {
        let bend = self.chain.tightest();
        bend * widest_step(bend + self.radius, chord / 2.0) / self.pace()
    }

    fn tallest(&self, chord: f64) -> f64 {
        widest_step(self.radius, chord / 2.0)
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        match curve {
            &Curve::Line { origin, direction } => Crossings::At(self.on_line(origin, direction)),
            _ => on_curve(self, curve),
        }
    }

    /// 円の上の点は 中心 + 半径·(右 cos θ + 上 sin θ)。通り道の曲がり方が κ なら、そこでは 1 + 半径·κ cos θ 倍の長さを進む。
    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let r = self.radius;
        let spot = self.chain.at_length(u * self.pace());
        let at = self.place(self.frame.point(spot.at, 0.0));
        let to = sub(at.center, from);
        let (a, b) = (dot(to, at.right), dot(to, self.frame.z));
        let k = r * self.chain.curvature(at.x);
        // (a cos θ + b sin θ + r)(1 + k cos θ) の、θ についての積分
        let sum = |t: f64| {
            let (s, c) = t.sin_cos();
            a * s - b * c + r * t + k * (a * (t + s * c) / 2.0 + b * s * s / 2.0 + r * s)
        };
        (sum(self.middle + v) - sum(self.middle)) * r * self.pace()
    }

    /// 1 周分は πr²·(2 + κa)（a は、中心から右へ測った `from` までの離れの逆）。向き T の変わり方は κ なので、通り道に沿って足すと
    /// 部分積分で積分が消える。
    fn laps(&self, from: P3, u: f64) -> f64 {
        let s = u * self.pace();
        let ahead = |s: f64| {
            let spot = self.chain.at_length(s);
            dot(sub(self.frame.point(spot.at, 0.0), from), self.lifted(spot.along))
        };
        TAU / 2.0 * self.radius.powi(2) * (3.0 * s - ahead(s) + ahead(0.0))
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        let [x, y, _] = self.frame.local(center);
        let rings = self.chain.stops_near([x, y], reach).into_iter();
        // 使う所のまわりの、通り道に沿った線
        let step = if self.is_whole { TAU / 7.0 } else { 0.35 };
        let angles: [f64; 7] = std::array::from_fn(|k| self.middle + step * (k as f64 - 3.0));
        let rails = self.chain.beside(angles.map(|t| self.radius * t.cos()));
        let rails = rails.into_iter().flatten().zip(angles).map(|(chain, t)| {
            let up = along(self.frame.origin, self.frame.z, self.radius * t.sin());
            let plane = self.frame.moved_to(up);
            Curve::Spline(Box::new(Spline { plane, chain }))
        });
        rings.map(|x| self.ring(x)).chain(rails).collect()
    }

    fn bounds(&self) -> Option<Bounds> {
        let (lo, hi) = self.chain.bounds();
        let mut out = Bounds::EMPTY;
        for x in [lo[0], hi[0]] {
            for y in [lo[1], hi[1]] {
                let p = self.frame.point([x, y], 0.0);
                out.include(p.map(|v| v - self.radius));
                out.include(p.map(|v| v + self.radius));
            }
        }
        Some(out)
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let radius = self.radius + by;
        Ok((radius > TOLERANCE).then_some(Surface::Tube(Tube {
            radius,
            ..self.clone()
        })))
    }

    fn describe(&self) -> String {
        format!("tube {} x {}", tidy(self.chain.length()), tidy(self.radius))
    }
}
