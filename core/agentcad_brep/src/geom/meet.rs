//! 2 つの曲面の交わり。種類の組ごとの表。
//!
//! 交わりは、果てのない曲面どうしの、果てのない曲線で答える。面の中に入る部分を選ぶのは、使う側の仕事。

use super::{Curve, Cylinder, Form, Plane, Saddle, Surface};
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

/// 交わりを使う範囲。平行かどうかは、この範囲の中で `TOLERANCE` より離れるかで決める。
/// 向きのごくわずかな違い（1e-9 rad など）を、遠くの交線と取り違えないため。
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub center: P3,
    pub reach: f64,
}

impl Near {
    fn is_parallel(&self, sine: f64) -> bool {
        sine < PARALLEL || sine * self.reach < TOLERANCE / 2.0
    }

    /// 軸の上の、範囲の中心にいちばん近い点。
    fn foot(&self, axis: &Frame) -> P3 {
        along(axis.origin, axis.z, dot(sub(self.center, axis.origin), axis.z))
    }
}

pub fn meet(a: &Surface, b: &Surface, near: Near) -> Result<Meet> {
    match (a, b) {
        (Surface::Plane(a), Surface::Plane(b)) => Ok(planes(a, b, near)),
        (Surface::Plane(a), Surface::Cylinder(b)) | (Surface::Cylinder(b), Surface::Plane(a)) => {
            Ok(Along(plane_and_cylinder(a, b, near)))
        }
        (Surface::Cylinder(a), Surface::Cylinder(b)) => cylinders(a, b, near),
    }
}

fn planes(a: &Plane, b: &Plane, near: Near) -> Meet {
    // a の上の、範囲の中心に近い点
    let from = along(near.center, a.0.z, -a.height(near.center));
    let Plane(a) = a;
    let direction = cross(a.z, b.0.z);
    let sine = norm(direction);
    if near.is_parallel(sine) {
        return match b.height(from).abs() < TOLERANCE {
            true => Same {
                aligned: dot(a.z, b.0.z) > 0.0,
            },
            false => Along(vec![]),
        };
    }
    // a の中を、b へまっすぐ近づく
    let direction = scale(direction, 1.0 / sine);
    let toward = cross(direction, a.z);
    let origin = along(from, toward, -b.height(from) / dot(toward, b.0.z));
    Along(vec![Curve::Line { origin, direction }])
}

fn plane_and_cylinder(plane: &Plane, cylinder: &Cylinder, near: Near) -> Vec<Curve> {
    let (n, axis, r) = (plane.0.z, cylinder.frame.z, cylinder.radius);
    let middle = near.foot(&cylinder.frame);
    let (lean, height) = (dot(n, axis), plane.height(middle));
    if near.is_parallel(lean.abs()) {
        // 軸に平行な平面: 0〜2 本の直線
        let foot = along(middle, n, -height);
        let side = unit(cross(axis, n));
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
    let center = along(middle, axis, -height / lean);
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

fn cylinders(a: &Cylinder, b: &Cylinder, near: Near) -> Result<Meet> {
    let from = near.foot(&a.frame);
    let between = sub(near.foot(&b.frame), from);
    let turn = cross(a.frame.z, b.frame.z);
    if near.is_parallel(norm(turn)) {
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
            origin: along(along(from, toward, x), cross(a.frame.z, toward), y),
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
        let center = along(from, a.frame.z, s);
        let cut = |middle: P3| {
            let plane = Plane(Frame::new(center, n, unit(middle)));
            plane_and_cylinder(&plane, a, near)
        };
        let (p, q) = (a.frame.z, b.frame.z);
        return Ok(Along([cut(add(p, q)), cut(sub(p, q))].concat()));
    }
    match Saddle::between(a, b) {
        Some(curves) => Ok(Along(curves.map(|s| Curve::Saddle(Box::new(s))).to_vec())),
        None => Err(Error::Unsupported("円筒が別の円筒の縁をかすめる形")),
    }
}
