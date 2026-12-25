//! トーラス。u は軸のまわりの角度、v は管のまわりの角度（どちらも 1 周する）。
//!
//! 円弧を回すと、いつもこれになる。円弧の中心が軸に近く（管のほうが太く）、輪の穴がふさがる形も同じ式で扱う。
//! そのときは曲面が軸の上の 2 点（極）で閉じるので、縦には 1 周しない。

use std::f64::consts::TAU;

use super::curve::{on_curve, polished};
use super::polynomial::roots;
use super::{fan, swing, Crossings, Curve, Form, Surface};
use crate::error::Result;
use crate::math::*;

/// 軸は frame の z。法線は管の中心から外へ。
#[derive(Clone, Debug, PartialEq)]
pub struct Torus {
    pub frame: Frame,
    /// 軸から管の中心まで（負なら、中心は軸の向こう側）
    pub major: f64,
    pub minor: f64,
}

impl Torus {
    /// 軸を含む平面（`out` は軸から外への向き）での切り口の片側。パラメータは v。
    pub fn meridian(&self, out: P3) -> Curve {
        let center = along(self.frame.origin, out, self.major);
        Curve::circle(&Frame::new(center, out, self.frame.z), self.minor)
    }

    fn radial(&self, p: P3) -> P3 {
        let [x, y, _] = self.frame.local(p);
        match x.hypot(y) {
            r if r < TOLERANCE * 1e-3 => self.frame.x,
            r => add(scale(self.frame.x, x / r), scale(self.frame.y, y / r)),
        }
    }

    /// 軸を含む平面で切った、管の中心からの (外へ, 上へ)。
    fn across(&self, p: P3) -> P2 {
        let [x, y, z] = self.frame.local(p);
        [x.hypot(y) - self.major, z]
    }

    /// 下の極の v。輪の穴があいていれば 0（体積の測り始め）。
    fn bottom(&self) -> f64 {
        self.poles()[0].unwrap_or(0.0)
    }

    /// `below` の、測り始めを決める前の式。
    fn antiderivative(&self, a: f64, b: f64, v: f64) -> f64 {
        let (big, r, (s, c)) = (self.major, self.minor, v.sin_cos());
        let lever = (a + big) * r;
        big * lever * s + big * r * r * v - big * r * b * c
            + r * lever * (v + s * c) / 2.0
            + r.powi(3) * s
            + r * r * b * s * s / 2.0
    }
}

impl Form for Torus {
    fn height(&self, p: P3) -> f64 {
        let [out, up] = self.across(p);
        out.hypot(up) - self.minor
    }

    fn normal(&self, p: P3) -> P3 {
        let [out, up] = self.across(p);
        let r = out.hypot(up);
        along(scale(self.radial(p), out / r), self.frame.z, up / r)
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        let flat = |v: P3| along(v, self.frame.z, -dot(v, self.frame.z));
        let from = sub(p, self.frame.origin);
        // 管の中心も、軸のまわりに動く
        let off = along(from, self.radial(p), -self.major);
        swing(off, along(d, swing(flat(from), flat(d)), -self.major))
    }

    fn rightward(&self, p: P3) -> P3 {
        cross(self.frame.z, self.radial(p))
    }

    fn uv(&self, p: P3) -> P2 {
        let ([x, y, _], [out, up]) = (self.frame.local(p), self.across(p));
        [y.atan2(x), up.atan2(out)]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let r = self.around(v);
        self.frame.point([r * u.cos(), r * u.sin()], self.minor * v.sin())
    }

    fn period(&self) -> Option<f64> {
        Some(TAU)
    }

    fn lap(&self) -> Option<f64> {
        (self.major >= self.minor).then_some(TAU)
    }

    fn poles(&self) -> [Option<f64>; 2] {
        match self.major < self.minor {
            true => {
                let v = (-self.major / self.minor).acos();
                [Some(-v), Some(v)]
            }
            false => [None, None],
        }
    }

    fn around(&self, v: f64) -> f64 {
        self.major + self.minor * v.cos()
    }

    fn widest(&self, fineness: Fineness, v: f64) -> f64 {
        // 輪の内側ほど円が小さい
        let (most, here) = (self.major + self.minor, self.around(v).max(TOLERANCE));
        widest_step(most, fineness.half()) * (most / here).sqrt()
    }

    fn tallest(&self, fineness: Fineness) -> f64 {
        widest_step(self.minor, fineness.half())
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        let Curve::Line { origin, direction } = curve else {
            return on_curve(self, curve);
        };
        // 中心にいちばん近い点から測る: (|p|² + R² − r²)² = 4R²(x² + y²)
        let foot = -dot(sub(*origin, self.frame.origin), *direction);
        let from = self.frame.local(along(*origin, *direction, foot));
        let [dx, dy, _] = [self.frame.x, self.frame.y, self.frame.z].map(|e| dot(*direction, e));
        let (big, k) = (
            self.major,
            dot(from, from) + self.major.powi(2) - self.minor.powi(2),
        );
        let four = 4.0 * big * big;
        let c = [
            k * k - four * (from[0].powi(2) + from[1].powi(2)),
            -2.0 * four * (from[0] * dx + from[1] * dy),
            2.0 * k - four * (dx * dx + dy * dy),
            0.0,
            1.0,
        ];
        let height = |t: f64| self.height(curve.point(t));
        let reach = 2.0 * (big.abs() + self.minor);
        let mut found = roots(&c, reach, &|t| height(t + foot).abs() < TOLERANCE);
        found.iter_mut().for_each(|t| *t += foot);
        // 軸の向こう側の枝は、曲面ではない
        found.retain(|&t| height(t).abs() < 1e-3 * self.minor);
        let mut found = polished(found, height);
        found.retain(|&t| height(t).abs() < TOLERANCE);
        Crossings::At(found)
    }

    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let d = sub(self.frame.origin, from);
        let a = dot(d, self.frame.x) * u.cos() + dot(d, self.frame.y) * u.sin();
        let b = dot(d, self.frame.z);
        self.antiderivative(a, b, v) - self.antiderivative(a, b, self.bottom())
    }

    fn laps(&self, from: P3, u: f64) -> f64 {
        let d = sub(self.frame.origin, from);
        let (x, y) = (dot(d, self.frame.x), dot(d, self.frame.y));
        let r = self.minor;
        std::f64::consts::PI * r * r * (3.0 * self.major * u + x * u.sin() - y * u.cos())
    }

    fn climb(&self) -> f64 {
        self.minor
    }

    fn bounds(&self) -> Option<Bounds> {
        // 向き e へは、管の中心の円が major·√(1 − (e·軸)²)、管が minor だけ出る
        let reach = |k: usize| {
            let lean = (1.0 - self.frame.z[k].powi(2)).max(0.0).sqrt();
            self.major.max(0.0) * lean + self.minor
        };
        let o = self.frame.origin;
        Some(Bounds {
            lo: [0, 1, 2].map(|k| o[k] - reach(k)),
            hi: [0, 1, 2].map(|k| o[k] + reach(k)),
        })
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 40;
        let f = &self.frame;
        let [x, y, _] = f.local(center);
        let upright = fan([x, y], reach, LINES).map(|u| {
            let out = add(scale(f.x, u.cos()), scale(f.y, u.sin()));
            Curve::circle(
                &Frame::new(along(f.origin, out, self.major), out, f.z),
                self.minor,
            )
        });
        let level = fan(self.across(center), reach, LINES).filter(|&v| self.around(v) > TOLERANCE);
        let level = level.map(|v| {
            let at = f.moved_to(along(f.origin, f.z, self.minor * v.sin()));
            Curve::circle(&at, self.around(v))
        });
        upright.chain(level).collect()
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let minor = self.minor + by;
        Ok((minor > TOLERANCE).then_some(Surface::Torus(Torus {
            minor,
            ..self.clone()
        })))
    }

    fn describe(&self) -> String {
        format!("torus {} x {}", tidy(self.major), tidy(self.minor))
    }
}
