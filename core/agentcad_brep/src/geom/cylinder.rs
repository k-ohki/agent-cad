//! 円筒。u は軸のまわりの角度、v は軸に沿った高さ。

use std::f64::consts::TAU;

use super::curve::on_curve;
use super::{fan, leaning, swing, upright, Crossings, Curve, Form, Surface};
use crate::error::Result;
use crate::math::*;

/// 軸は frame の z。法線は軸から外へ。
#[derive(Clone, Debug, PartialEq)]
pub struct Cylinder {
    pub frame: Frame,
    pub radius: f64,
}

impl Cylinder {
    /// 軸の成分を除いたベクトル。
    fn flat(&self, d: P3) -> P3 {
        along(d, self.frame.z, -dot(d, self.frame.z))
    }
}

impl Form for Cylinder {
    fn height(&self, p: P3) -> f64 {
        norm(self.flat(sub(p, self.frame.origin))) - self.radius
    }

    fn normal(&self, p: P3) -> P3 {
        unit(self.flat(sub(p, self.frame.origin)))
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        swing(self.flat(sub(p, self.frame.origin)), self.flat(d))
    }

    fn rightward(&self, p: P3) -> P3 {
        cross(self.frame.z, self.normal(p))
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, y, z] = self.frame.local(p);
        [y.atan2(x), z]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        self.frame
            .point([self.radius * u.cos(), self.radius * u.sin()], v)
    }

    fn period(&self) -> Option<f64> {
        Some(TAU)
    }

    fn around(&self, _: f64) -> f64 {
        self.radius
    }

    fn widest(&self, fineness: Fineness, _: f64) -> f64 {
        widest_step(self.radius, fineness)
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        match curve {
            // 軸の向きから見ると、直線と円の交わり
            Curve::Line { origin, direction } => {
                let (d, v) = (self.flat(sub(*origin, self.frame.origin)), self.flat(*direction));
                let speed = norm(v);
                if speed < PARALLEL {
                    return match (norm(d) - self.radius).abs() < TOLERANCE {
                        true => Crossings::Within,
                        false => Crossings::At(vec![]),
                    };
                }
                let foot = -dot(d, v) / (speed * speed);
                let away = norm(along(d, v, foot));
                Crossings::At(if away > self.radius + TOLERANCE {
                    vec![]
                } else if away > self.radius - TOLERANCE {
                    vec![foot]
                } else {
                    let half = (self.radius.powi(2) - away * away).sqrt() / speed;
                    vec![foot - half, foot + half]
                })
            }
            _ => on_curve(self, curve),
        }
    }

    /// (p − from)·n は u だけで決まる。
    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let d = sub(self.frame.origin, from);
        let out = dot(d, self.frame.x) * u.cos() + dot(d, self.frame.y) * u.sin();
        self.radius * v * (out + self.radius)
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 48;
        let middle = dot(sub(center, self.frame.origin), self.frame.z);
        let [x, y, _] = self.frame.local(center);
        let upright = fan([x, y], reach, LINES).map(|u| Curve::Line {
            origin: self.point([u, middle]),
            direction: self.frame.z,
        });
        let level = (0..=LINES).map(|k| {
            let v = middle + reach * (2.0 * k as f64 / LINES as f64 - 1.0);
            Curve::circle(
                &self.frame.moved_to(along(self.frame.origin, self.frame.z, v)),
                self.radius,
            )
        });
        upright.chain(level).collect()
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let (frame, radius) = (self.frame, self.radius + by);
        Ok((radius > TOLERANCE).then_some(Surface::Cylinder(Cylinder { frame, radius })))
    }

    fn tilted(&self, neutral: &Frame, rate: f64, _: (f64, f64)) -> Result<Surface> {
        leaning(&upright(&self.frame, neutral)?, self.radius, rate)
    }

    fn describe(&self) -> String {
        format!("cylinder r={}", tidy(self.radius))
    }
}
