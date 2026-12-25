//! 球。u は経度、v は緯度（どちらも角度）。
//!
//! 極では経度が決まらない。球はどの向きから見ても同じなので、極の向きは、面の縁がまず通らない半端な向きに決めておく。

use std::f64::consts::{FRAC_PI_2, TAU};

use super::curve::{on_curve, solve_wave};
use super::{fan, swing, Crossings, Curve, Form, Surface};
use crate::error::Result;
use crate::math::*;

/// 法線は中心から外へ。
#[derive(Clone, Debug, PartialEq)]
pub struct Sphere {
    frame: Frame,
    pub radius: f64,
}

impl Sphere {
    pub fn new(center: P3, radius: f64) -> Sphere {
        let z = unit([0.361_803, 0.523_607, 0.771_113]);
        let x = sideways(z);
        Sphere {
            frame: Frame::new(center, x, cross(z, x)),
            radius,
        }
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn center(&self) -> P3 {
        self.frame.origin
    }
}

impl Form for Sphere {
    fn height(&self, p: P3) -> f64 {
        distance(p, self.center()) - self.radius
    }

    fn normal(&self, p: P3) -> P3 {
        unit(sub(p, self.center()))
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        swing(sub(p, self.center()), d)
    }

    fn rightward(&self, p: P3) -> P3 {
        let u = self.uv(p)[0];
        add(scale(self.frame.x, -u.sin()), scale(self.frame.y, u.cos()))
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, y, z] = self.frame.local(p);
        [y.atan2(x), z.atan2(x.hypot(y))]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let (r, z) = (self.radius * v.cos(), self.radius * v.sin());
        self.frame.point([r * u.cos(), r * u.sin()], z)
    }

    fn period(&self) -> Option<f64> {
        Some(TAU)
    }

    fn poles(&self) -> [Option<f64>; 2] {
        [Some(-FRAC_PI_2), Some(FRAC_PI_2)]
    }

    fn around(&self, v: f64) -> f64 {
        self.radius * v.cos()
    }

    fn widest(&self, fineness: Fineness, v: f64) -> f64 {
        // 緯度の円は極に近いほど小さいので、その分だけ広くまたげる
        widest_step(self.radius, fineness.half()) / v.cos().max(1e-6)
    }

    fn tallest(&self, fineness: Fineness) -> f64 {
        widest_step(self.radius, fineness.half())
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        match curve {
            Curve::Line { origin, direction } => {
                let d = sub(*origin, self.center());
                let foot = -dot(d, *direction);
                let away = norm(along(d, *direction, foot));
                Crossings::At(if away > self.radius + TOLERANCE {
                    vec![]
                } else if away > self.radius - TOLERANCE {
                    vec![foot]
                } else {
                    let half = (self.radius.powi(2) - away * away).sqrt();
                    vec![foot - half, foot + half]
                })
            }
            // 円なら |c + x cos t + y sin t|² は 1 つの波になる
            Curve::Ellipse { center, x, y } if (norm(*x) - norm(*y)).abs() < TOLERANCE * 1e-3 => {
                let (d, r) = (sub(*center, self.center()), norm(*x));
                let level = self.radius.powi(2) - dot(d, d) - r * r;
                let (a, b) = (2.0 * dot(d, *x), 2.0 * dot(d, *y));
                if a.hypot(b) + level.abs() < 2.0 * self.radius * TOLERANCE {
                    return Crossings::Within;
                }
                Crossings::At(solve_wave(a, b, level, 2.0 * self.radius * TOLERANCE * 1e-3))
            }
            _ => on_curve(self, curve),
        }
    }

    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let (d, r) = (sub(self.center(), from), self.radius);
        let out = dot(d, self.frame.x) * u.cos() + dot(d, self.frame.y) * u.sin();
        let (sin, cos) = v.sin_cos();
        r * r * out * ((v + FRAC_PI_2) / 2.0 + sin * cos / 2.0)
            - r * r * dot(d, self.frame.z) * cos * cos / 2.0
            + r.powi(3) * (sin + 1.0)
    }

    fn climb(&self) -> f64 {
        self.radius
    }

    fn bounds(&self) -> Option<Bounds> {
        let mut out = Bounds::EMPTY;
        [-self.radius, self.radius]
            .iter()
            .for_each(|r| out.include(self.center().map(|c| c + r)));
        Some(out)
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 32;
        let [x, y, z] = self.frame.local(center);
        let f = &self.frame;
        let upright = fan([x, y], reach, LINES).map(|u| {
            let (sin, cos) = u.sin_cos();
            let out = add(scale(f.x, cos), scale(f.y, sin));
            Curve::circle(&Frame::new(f.origin, out, f.z), self.radius)
        });
        let level = fan([x.hypot(y), z], reach, 2 * LINES)
            .filter(|v| v.cos() > 1e-9)
            .map(|v| {
                let at = f.moved_to(along(f.origin, f.z, self.radius * v.sin()));
                Curve::circle(&at, self.radius * v.cos())
            });
        upright.chain(level).collect()
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let radius = self.radius + by;
        Ok((radius > TOLERANCE).then(|| Surface::Sphere(Sphere::new(self.center(), radius))))
    }

    fn describe(&self) -> String {
        format!("sphere r={}", tidy(self.radius))
    }
}
