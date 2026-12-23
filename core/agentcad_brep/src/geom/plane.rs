//! 平面。u・v は frame の x・y。

use super::curve::{on_curve, solve_wave};
use super::{Crossings, Curve, Form};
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

    fn widest(&self, _: f64, _: f64) -> f64 {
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

    fn describe(&self) -> String {
        "plane".into()
    }
}
