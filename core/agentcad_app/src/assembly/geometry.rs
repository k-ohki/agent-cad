//! 合致に使う形: 平面・軸・点。

use crate::error::{fail, Result};
use crate::geom::{add, cross, norm, scale, standard_plane, unit, P3};
use crate::part::Body;
use crate::quat::{self, Quat};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geometry {
    Plane {
        origin: P3,
        normal: P3,
    },
    Axis {
        origin: P3,
        direction: P3,
        /// 円筒面なら半径（正接の合致に使う）。
        radius: Option<f64>,
    },
    Point(P3),
}

use Geometry::{Axis, Plane, Point};

impl Geometry {
    pub fn origin(&self) -> P3 {
        match *self {
            Plane { origin, .. } | Axis { origin, .. } | Point(origin) => origin,
        }
    }

    /// 法線・軸の向き。
    pub fn direction(&self) -> Option<P3> {
        match *self {
            Plane { normal: d, .. } | Axis { direction: d, .. } => Some(d),
            Point(_) => None,
        }
    }

    pub fn radius(&self) -> Option<f64> {
        match *self {
            Axis { radius, .. } => radius,
            _ => None,
        }
    }

    pub(super) fn label(&self) -> &'static str {
        match self {
            Plane { .. } => "平面",
            Axis { .. } => "軸",
            Point(_) => "点",
        }
    }

    /// 部品の座標からワールドの座標へ。
    pub fn placed(&self, position: P3, rotation: Quat) -> Geometry {
        let at = |p: P3| add(position, quat::rotate(rotation, p));
        let turned = |d: P3| quat::rotate(rotation, unit(d));
        match *self {
            Point(p) => Point(at(p)),
            Plane { origin, normal } => Plane {
                origin: at(origin),
                normal: turned(normal),
            },
            Axis {
                origin,
                direction,
                radius,
            } => Axis {
                origin: at(origin),
                direction: turned(direction),
                radius,
            },
        }
    }
}

/// 向きに垂直な、互いに直交する 2 つの単位ベクトル。
pub(super) fn perpendicular(direction: P3) -> (P3, P3) {
    let n = unit(direction);
    let other = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(n, other));
    (u, cross(n, u))
}

/// 長さ 0 ならそのまま。
pub(super) fn unit_or_zero(v: P3) -> P3 {
    let length = norm(v);
    scale(v, 1.0 / if length == 0.0 { 1.0 } else { length })
}

/// どの CAD データにもある形。"Origin" → 原点。"Front" / "Top" / "Right" → 標準の平面。
pub(super) fn of_document(name: &str) -> Option<Geometry> {
    if name == "Origin" {
        return Some(Point([0.0; 3]));
    }
    standard_plane(name).map(|plane| Plane {
        origin: plane.origin,
        normal: plane.normal,
    })
}

/// パートの中の形を名前で引く。面の永続名 → 平面か円筒の軸。
pub(super) fn find(body: Option<&Body>, name: &str) -> Result<Geometry> {
    if let Some(own) = of_document(name) {
        return Ok(own);
    }
    let Some(body) = body else {
        fail!("面 {name} が見つかりません（ボディがありません）");
    };
    let faces = body.names.find_faces(name)?.items;
    if let Some(c) = body.cylinder_of(&faces, name)? {
        return Ok(Axis {
            origin: c.point,
            direction: c.direction,
            radius: Some(c.radius),
        });
    }
    match body.plane_of(&faces, name)? {
        Some(plane) => Ok(Plane {
            origin: plane.origin,
            normal: plane.normal,
        }),
        None => fail!("面 {name} は合致に使えない形状です"),
    }
}
