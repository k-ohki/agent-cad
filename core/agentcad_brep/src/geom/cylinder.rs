//! 円筒。u は軸のまわりの角度、v は軸に沿った高さ。

use std::f64::consts::{PI, TAU};

use super::curve::wrap;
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
            Curve::Ellipse { .. } => {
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

/// 1 周する関数の零点。円と円筒では多くて 4 つなので、64 に分けて符号の変わる所と、0 に触れる谷を探す。
fn roots_around(f: impl Fn(f64) -> f64) -> Vec<f64> {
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
            out.push(bisect(&f, at(i), at(i + 1)));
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
            let bottom = (lo + hi) / 2.0;
            if (f(bottom) > 0.0) != (here > 0.0) {
                out.push(bisect(&f, at(i) - TAU / PIECES as f64, bottom));
                out.push(bisect(&f, bottom, at(i + 1)));
            } else if f(bottom).abs() < TOLERANCE {
                out.push(bottom);
            }
        }
    }
    out.into_iter().map(wrap).collect()
}
