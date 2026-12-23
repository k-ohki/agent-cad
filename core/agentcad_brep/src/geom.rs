//! 曲線と曲面。どちらも果てのない形で、「どこからどこまで使うか」は位相（[`crate::body`]）が決める。
//!
//! 種類は列挙型にしている。新しい曲面を足すと、公式を書くべき所をコンパイラが全部教えてくれる。

use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// `origin + t · direction`（direction は単位ベクトル。t は長さ）
    Line { origin: P3, direction: P3 },
    /// frame の xy 平面の円（t は x 軸からの角度）
    Circle { frame: Frame, radius: f64 },
}

impl Curve {
    pub fn point(&self, t: f64) -> P3 {
        match self {
            Curve::Line { origin, direction } => along(*origin, *direction, t),
            Curve::Circle { frame, radius } => frame.point([radius * t.cos(), radius * t.sin()], 0.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// frame の xy 平面。法線は z
    Plane(Frame),
    /// frame の z 軸のまわりの円筒。法線は軸から外へ
    Cylinder { frame: Frame, radius: f64 },
}

impl Surface {
    /// 曲面から点までの、符号つきの距離（法線の側が正）。
    pub fn height(&self, p: P3) -> f64 {
        match self {
            Surface::Plane(frame) => frame.local(p)[2],
            Surface::Cylinder { frame, radius } => {
                let [x, y, _] = frame.local(p);
                x.hypot(y) - radius
            }
        }
    }

    /// 曲面の上の点での単位法線。
    pub fn normal(&self, p: P3) -> P3 {
        match self {
            Surface::Plane(frame) => frame.z,
            Surface::Cylinder { frame, .. } => {
                let [x, y, _] = frame.local(p);
                let r = x.hypot(y);
                add(scale(frame.x, x / r), scale(frame.y, y / r))
            }
        }
    }
}
