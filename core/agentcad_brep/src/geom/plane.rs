//! 平面。u・v は frame の x・y。

use super::curve::{roots_around, solve_wave};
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

    fn stretch(&self) -> f64 {
        1.0
    }

    fn widest(&self, _: f64) -> f64 {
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
            Curve::Saddle(_) => Crossings::At(roots_around(|t| self.height(curve.point(t)))),
        }
    }

    /// (p − from)·n は一定なので、面積の縁の積分 ½∮(x dy − y dx) に掛けるだけ。
    fn flux(&self, from: P3, p: P3, dp: P3) -> f64 {
        let d = sub(p, self.0.origin);
        let swept = dot(d, self.0.x) * dot(dp, self.0.y) - dot(d, self.0.y) * dot(dp, self.0.x);
        -self.height(from) * swept / 2.0
    }

    fn describe(&self) -> String {
        "plane".into()
    }
}
