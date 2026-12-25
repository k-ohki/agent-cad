//! 平面。u・v は frame の x・y。

use super::curve::{on_curve, solve_wave};
use super::{Crossings, Curve, Form, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// 法線は frame の z。
#[derive(Clone, Debug, PartialEq)]
pub struct Plane(pub Frame);

impl Form for Plane {
    fn height(&self, p: P3) -> f64 {
        self.0.local(p)[2]
    }

    fn normal(&self, _: P3) -> P3 {
        self.0.z
    }

    fn swinging(&self, _: P3, _: P3) -> P3 {
        [0.0; 3]
    }

    fn rightward(&self, _: P3) -> P3 {
        self.0.x
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, y, _] = self.0.local(p);
        [x, y]
    }

    fn point(&self, uv: P2) -> P3 {
        self.0.point(uv, 0.0)
    }

    fn period(&self) -> Option<f64> {
        None
    }

    fn around(&self, _: f64) -> f64 {
        1.0
    }

    fn widest(&self, _: Fineness, _: f64) -> f64 {
        f64::INFINITY
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        let n = self.0.z;
        match curve {
            Curve::Line { origin, direction } => {
                let (height, slope) = (self.height(*origin), dot(*direction, n));
                if slope.abs() > PARALLEL {
                    Crossings::At(vec![-height / slope])
                } else if height.abs() < TOLERANCE {
                    Crossings::Within
                } else {
                    Crossings::At(vec![])
                }
            }
            Curve::Ellipse { center, x, y } => {
                let (a, b, height) = (dot(*x, n), dot(*y, n), self.height(*center));
                if a.hypot(b) + height.abs() < TOLERANCE {
                    Crossings::Within
                } else {
                    Crossings::At(solve_wave(a, b, -height, TOLERANCE * 1e-3))
                }
            }
            Curve::Spline(s) => s
                .on_plane(self.0.origin, n)
                .map_or(Crossings::Within, Crossings::At),
            _ => on_curve(self, curve),
        }
    }

    /// (p − from)·n は、どこでも同じ。
    fn below(&self, from: P3, [_, v]: P2) -> f64 {
        -self.height(from) * v
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: i32 = 24;
        let foot = along(center, self.0.z, -self.height(center));
        let line = |(d, e): (P3, P3)| {
            (-LINES..=LINES).map(move |k| Curve::Line {
                origin: along(foot, e, reach * f64::from(k) / f64::from(LINES)),
                direction: d,
            })
        };
        [(self.0.x, self.0.y), (self.0.y, self.0.x)]
            .into_iter()
            .flat_map(line)
            .collect()
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let moved = self.0.moved_to(along(self.0.origin, self.0.z, by));
        Ok(Some(Surface::Plane(Plane(moved))))
    }

    fn tilted(&self, neutral: &Frame, rate: f64, _: (f64, f64)) -> Result<Surface> {
        let (n, up) = (self.0.z, neutral.z);
        let flat = along(n, up, -dot(n, up));
        if norm(flat) < 1e-6 {
            return Err(Error::Invalid("中立面と平行な面には、抜き勾配を付けられません"));
        }
        let out = unit(flat);
        // 平面の中を、中立面までまっすぐ進む
        let climb = along(up, n, -dot(n, up));
        let height = neutral.local(self.0.origin)[2];
        let hinge = along(self.0.origin, climb, -height / dot(climb, up));
        let frame = Frame::new(hinge, cross(up, out), unit(along(up, out, rate)));
        Ok(Surface::Plane(Plane(frame)))
    }

    fn describe(&self) -> String {
        "plane".into()
    }
}
