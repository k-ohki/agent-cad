//! 円すい。u は軸のまわりの角度、v は頂点からの、軸に沿った高さ（正の側だけが曲面）。

use std::f64::consts::TAU;

use super::curve::{on_curve, polished};
use super::polynomial::roots;
use super::{fan, leaning, swing, upright, Crossings, Curve, Form, Surface};
use crate::error::Result;
use crate::math::*;

/// 頂点は frame の原点、z の向きに広がる。法線は軸から外へ。
#[derive(Clone, Debug, PartialEq)]
pub struct Cone {
    pub frame: Frame,
    /// 高さ 1 あたりの半径の増え方
    pub slope: f64,
}

impl Cone {
    fn slant(&self) -> f64 {
        self.slope.hypot(1.0)
    }

    /// 軸から外へ向かう単位ベクトル。頂点では、どこでもよいので x の向き。
    fn radial(&self, p: P3) -> P3 {
        let [x, y, _] = self.frame.local(p);
        match x.hypot(y) {
            r if r < TOLERANCE * 1e-3 => self.frame.x,
            r => add(scale(self.frame.x, x / r), scale(self.frame.y, y / r)),
        }
    }
}

impl Form for Cone {
    fn height(&self, p: P3) -> f64 {
        let [x, y, z] = self.frame.local(p);
        (x.hypot(y) - self.slope * z) / self.slant()
    }

    fn normal(&self, p: P3) -> P3 {
        scale(
            along(self.radial(p), self.frame.z, -self.slope),
            1.0 / self.slant(),
        )
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        let flat = |v: P3| along(v, self.frame.z, -dot(v, self.frame.z));
        let out = swing(flat(sub(p, self.frame.origin)), flat(d));
        scale(out, 1.0 / self.slant())
    }

    fn rightward(&self, p: P3) -> P3 {
        cross(self.frame.z, self.radial(p))
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, y, z] = self.frame.local(p);
        [y.atan2(x), z]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let r = self.slope * v;
        self.frame.point([r * u.cos(), r * u.sin()], v)
    }

    fn period(&self) -> Option<f64> {
        Some(TAU)
    }

    fn poles(&self) -> [Option<f64>; 2] {
        [Some(0.0), None]
    }

    fn around(&self, v: f64) -> f64 {
        self.slope * v
    }

    fn widest(&self, fineness: Fineness, v: f64) -> f64 {
        widest_step((self.slope * v).max(TOLERANCE) * self.slant(), fineness)
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        let Curve::Line { origin, direction } = curve else {
            return on_curve(self, curve);
        };
        // x² + y² = (slope z)²
        let ([x, y, z], k) = (self.frame.local(*origin), self.slope);
        let [dx, dy, dz] = [self.frame.x, self.frame.y, self.frame.z].map(|e| dot(*direction, e));
        let c = [
            x * x + y * y - (k * z).powi(2),
            2.0 * (x * dx + y * dy - k * k * z * dz),
            dx * dx + dy * dy - (k * dz).powi(2),
        ];
        if (0..3).all(|i| self.height(curve.point(f64::from(i) * 7.0 + 3.0 - z * dz)).abs() < TOLERANCE) {
            return Crossings::Within;
        }
        // 頂点を通る直線は、頂点でだけ交わる。式では重なった根になり、丸めの誤差で、頂点の両脇の 2 点に分かれる
        let apex = -(x * dx + y * dy + z * dz);
        if distance(curve.point(apex), self.frame.origin) < TOLERANCE {
            return Crossings::At(vec![apex]);
        }
        let height = |t: f64| self.height(curve.point(t));
        let far = 1e3 + 10.0 * (norm([x, y, z]) + 1.0) / c[2].abs().max(1e-6);
        let found = roots(&c, far, &|t| height(t).abs() < TOLERANCE);
        let mut found = polished(found, height);
        // 式は、頂点の向こう側の円すいでも成り立つ。そちらは曲面ではない
        found.retain(|&t| height(t).abs() < TOLERANCE);
        Crossings::At(found)
    }

    /// ∫ k v (d·e − k d·Z) dv（d は from から頂点へ）
    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let d = sub(self.frame.origin, from);
        let out = dot(d, self.frame.x) * u.cos() + dot(d, self.frame.y) * u.sin();
        self.slope * v * v / 2.0 * (out - self.slope * dot(d, self.frame.z))
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 48;
        let middle = dot(sub(center, self.frame.origin), self.frame.z);
        let [x, y, _] = self.frame.local(center);
        let upright = fan([x, y], reach, LINES).map(|u| Curve::Line {
            origin: self.frame.origin,
            direction: unit(sub(self.point([u, 1.0]), self.frame.origin)),
        });
        let level = (0..=LINES)
            .map(|k| middle + reach * (2.0 * k as f64 / LINES as f64 - 1.0))
            .filter(|&v| self.slope * v > TOLERANCE)
            .map(|v| {
                Curve::circle(
                    &self.frame.moved_to(along(self.frame.origin, self.frame.z, v)),
                    self.slope * v,
                )
            });
        upright.chain(level).collect()
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let apex = along(self.frame.origin, self.frame.z, -by * self.slant() / self.slope);
        Ok(Some(Surface::Cone(Cone {
            frame: self.frame.moved_to(apex),
            slope: self.slope,
        })))
    }

    fn tilted(&self, neutral: &Frame, rate: f64, _: (f64, f64)) -> Result<Surface> {
        let axis = upright(&self.frame, neutral)?;
        let height = self.frame.local(axis.origin)[2];
        leaning(&axis, self.slope * height, rate)
    }

    fn describe(&self) -> String {
        format!("cone {}°", tidy(self.slope.atan().to_degrees()))
    }
}
