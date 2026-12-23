//! 円筒。u は軸のまわりの角度、v は軸に沿った高さ。

use std::f64::consts::TAU;

use super::curve::roots_around;
use super::{Crossings, Curve, Form};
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

    fn stretch(&self) -> f64 {
        self.radius
    }

    fn widest(&self, chord: f64) -> f64 {
        widest_step(self.radius, chord)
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
            _ => {
                let height = |t: f64| self.height(curve.point(t));
                if (0..9).all(|k| height(f64::from(k) * 0.7).abs() < TOLERANCE) {
                    return Crossings::Within;
                }
                Crossings::At(roots_around(height))
            }
        }
    }

    /// (p − from)·n は u だけの関数 g(u) なので、∬ g du dv = −∮ v g du。
    fn flux(&self, from: P3, p: P3, dp: P3) -> f64 {
        let n = self.normal(p);
        let g = dot(sub(self.frame.origin, from), n) + self.radius;
        let v = dot(sub(p, self.frame.origin), self.frame.z);
        // du · 半径 = 横に進んだ長さ
        -v * g * dot(dp, cross(self.frame.z, n))
    }

    fn describe(&self) -> String {
        format!("cylinder r={}", tidy(self.radius))
    }
}
