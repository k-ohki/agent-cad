//! 2 つの曲面の交わり。種類の組ごとの表。
//!
//! 交わりは、果てのない曲面どうしの、果てのない曲線で答える。面の中に入る部分を選ぶのは、使う側の仕事。

use super::{Curve, Cylinder, Form, Plane, Surface};
use crate::error::{Error, Result};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Meet {
    /// 同じ曲面。`aligned` は法線の向きも同じか
    Same { aligned: bool },
    /// 交線（無ければ空）
    Along(Vec<Curve>),
}

use Meet::{Along, Same};

pub fn meet(a: &Surface, b: &Surface) -> Result<Meet> {
    match (a, b) {
        (Surface::Plane(a), Surface::Plane(b)) => Ok(planes(a, b)),
        (Surface::Plane(a), Surface::Cylinder(b)) | (Surface::Cylinder(b), Surface::Plane(a)) => {
            Ok(Along(plane_and_cylinder(a, b)))
        }
        (Surface::Cylinder(a), Surface::Cylinder(b)) => cylinders(a, b),
    }
}

fn planes(Plane(a): &Plane, b: &Plane) -> Meet {
    let direction = cross(a.z, b.0.z);
    let sine = norm(direction);
    if sine < PARALLEL {
        return match b.height(a.origin).abs() < TOLERANCE {
            true => Same {
                aligned: dot(a.z, b.0.z) > 0.0,
            },
            false => Along(vec![]),
        };
    }
    // a の中を、b へまっすぐ近づく
    let direction = scale(direction, 1.0 / sine);
    let toward = cross(direction, a.z);
    let origin = along(a.origin, toward, -b.height(a.origin) / dot(toward, b.0.z));
    Along(vec![Curve::Line { origin, direction }])
}

fn plane_and_cylinder(plane: &Plane, cylinder: &Cylinder) -> Vec<Curve> {
    let (n, axis, r) = (plane.0.z, cylinder.frame.z, cylinder.radius);
    let (lean, height) = (dot(n, axis), plane.height(cylinder.frame.origin));
    if lean.abs() < PARALLEL {
        // 軸に平行な平面: 0〜2 本の直線
        let foot = along(cylinder.frame.origin, n, -height);
        let side = cross(axis, n);
        let line = |w: f64| Curve::Line {
            origin: along(foot, side, w),
            direction: axis,
        };
        return if height.abs() > r + TOLERANCE {
            vec![]
        } else if height.abs() > r - TOLERANCE {
            vec![line(0.0)]
        } else {
            let half = (r * r - height * height).sqrt();
            vec![line(-half), line(half)]
        };
    }
    let center = along(cylinder.frame.origin, axis, -height / lean);
    let across = cross(axis, n);
    let short = if norm(across) < PARALLEL {
        cylinder.frame.x // 軸に直角な平面: 円
    } else {
        unit(across)
    };
    vec![Curve::Ellipse {
        center,
        x: scale(short, r),
        y: scale(unit(cross(n, short)), r / lean.abs()),
    }]
}

fn cylinders(a: &Cylinder, b: &Cylinder) -> Result<Meet> {
    let between = sub(b.frame.origin, a.frame.origin);
    let turn = cross(a.frame.z, b.frame.z);
    if norm(turn) < PARALLEL {
        let across = along(between, a.frame.z, -dot(between, a.frame.z));
        let d = norm(across);
        if d < TOLERANCE {
            return Ok(match (a.radius - b.radius).abs() < TOLERANCE {
                true => Same { aligned: true },
                false => Along(vec![]),
            });
        }
        // 軸の向きから見ると、2 つの円の交わり
        let toward = scale(across, 1.0 / d);
        let x = (d * d + a.radius.powi(2) - b.radius.powi(2)) / (2.0 * d);
        let line = |y: f64| Curve::Line {
            origin: along(along(a.frame.origin, toward, x), cross(a.frame.z, toward), y),
            direction: a.frame.z,
        };
        let (gap, nested) = (d - a.radius - b.radius, (a.radius - b.radius).abs() - d);
        return Ok(Along(if gap.max(nested) > TOLERANCE {
            vec![]
        } else if gap.max(nested) > -TOLERANCE {
            vec![line(0.0)]
        } else {
            let y = (a.radius.powi(2) - x * x).sqrt();
            vec![line(-y), line(y)]
        }));
    }
    let gap = dot(between, unit(turn)).abs();
    if gap > a.radius + b.radius + TOLERANCE {
        return Ok(Along(vec![]));
    }
    if gap < TOLERANCE && (a.radius - b.radius).abs() < TOLERANCE {
        // 同じ太さで軸が交わる: 2 つの軸の中間の平面で切った、2 つの楕円
        let n = unit(turn);
        let s = dot(cross(between, b.frame.z), n) / norm(turn);
        let center = along(a.frame.origin, a.frame.z, s);
        let cut = |middle: P3| {
            let plane = Plane(Frame::new(center, n, unit(middle)));
            plane_and_cylinder(&plane, a)
        };
        let (p, q) = (a.frame.z, b.frame.z);
        return Ok(Along([cut(add(p, q)), cut(sub(p, q))].concat()));
    }
    Err(Error::Unsupported("太さの違う円筒が斜めに交わる形"))
}
