//! 合致の種類と、解くときに使う残差（式は `agentcad_core::kinds`）。

use serde::{Deserialize, Serialize};

use super::geometry::Geometry;
use crate::error::{fail, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MateKind {
    Coincident,
    Parallel,
    Perpendicular,
    Distance,
    Angle,
    Concentric,
    Tangent,
    Lock,
}

use MateKind::{Angle, Coincident, Concentric, Distance, Lock, Parallel, Perpendicular, Tangent};

impl MateKind {
    pub const ALL: [MateKind; 8] = [
        Coincident,
        Parallel,
        Perpendicular,
        Distance,
        Angle,
        Concentric,
        Tangent,
        Lock,
    ];

    /// 保存・API での名前と、画面の名前。
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Coincident => ("coincident", "一致"),
            Parallel => ("parallel", "平行"),
            Perpendicular => ("perpendicular", "直角"),
            Distance => ("distance", "距離"),
            Angle => ("angle", "角度"),
            Concentric => ("concentric", "同心"),
            Tangent => ("tangent", "正接"),
            Lock => ("lock", "ロック"),
        }
    }

    pub fn name(self) -> &'static str {
        self.names().0
    }

    pub fn label(self) -> &'static str {
        self.names().1
    }

    pub fn by_name(name: &str) -> Result<MateKind> {
        match MateKind::ALL.into_iter().find(|k| k.name() == name) {
            Some(kind) => Ok(kind),
            None => fail!("未知の合致: {name}"),
        }
    }
}

/// 部品の形への参照 [部品, 面などの名前]。
pub type Ref = (String, String);

fn yes() -> bool {
    true
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mate {
    #[serde(rename = "type")]
    pub kind: MateKind,
    pub refs: [Ref; 2],
    /// 距離 / 角度（度）
    #[serde(default)]
    pub value: Option<f64>,
    /// 法線・軸の向き: true = 同じ向き、false = 逆向き
    #[serde(default = "yes")]
    pub aligned: bool,
    /// 距離をどちら側に取るか（作ったときの配置から決める）
    #[serde(default = "one")]
    pub sign: f64,
    #[serde(default)]
    pub suppressed: bool,
    /// 式（あれば、解く前に value を上書きする）
    #[serde(default)]
    pub expr: Option<String>,
    /// ロックの相対姿勢
    #[serde(default)]
    pub data: Option<Vec<f64>>,
}

impl Mate {
    pub fn new(kind: MateKind, a: Ref, b: Ref, value: Option<f64>) -> Mate {
        Mate {
            kind,
            refs: [a, b],
            value,
            aligned: true,
            sign: 1.0,
            suppressed: false,
            expr: None,
            data: None,
        }
    }

    /// 部品 `id` に付いているか。
    pub fn touches(&self, id: &str) -> bool {
        self.refs.iter().any(|(comp, _)| comp == id)
    }
}

/// 解くときの残差の種類。形は (平面, ほか) / (軸, 点) の順に並べ替えて渡す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Residual {
    Parallel,
    Perpendicular,
    Angle,
    Concentric,
    PlanePlane,
    PlanePoint,
    PlaneAxis,
    AxisPoint,
    PointPoint,
    PointDistance,
    AxisPointDistance,
    AxisAxisDistance,
}

impl Residual {
    pub fn name(self) -> &'static str {
        match self {
            Residual::Parallel => "mate.parallel",
            Residual::Perpendicular => "mate.perpendicular",
            Residual::Angle => "mate.angle",
            Residual::Concentric => "mate.concentric",
            Residual::PlanePlane => "mate.plane_plane",
            Residual::PlanePoint => "mate.plane_point",
            Residual::PlaneAxis => "mate.plane_axis",
            Residual::AxisPoint => "mate.axis_point",
            Residual::PointPoint => "mate.point_point",
            Residual::PointDistance => "mate.dist_pp",
            Residual::AxisPointDistance => "mate.axis_point_dist",
            Residual::AxisAxisDistance => "mate.axis_axis_dist",
        }
    }

    /// 平面のどちら側かを `sign` で持つか。
    pub fn is_signed(self) -> bool {
        matches!(
            self,
            Residual::PlanePlane | Residual::PlanePoint | Residual::PlaneAxis
        )
    }

    /// 向き（`aligned`）を守らせるか。面どうし（突き合わせ / 同じ向き）だけが物理的に意味を持つ。
    /// 軸には向きがないので、同心・平行では問わない。
    pub fn is_oriented(self) -> bool {
        self == Residual::PlanePlane
    }

    /// 今の向きの余弦が `cos` のとき、合致が求める余弦。向きを決めない種類は None。
    pub fn wanted_cos(self, m: &Mate, cos: f64) -> Option<f64> {
        match self {
            Residual::PlanePlane => Some(if m.aligned { 1.0 } else { -1.0 }),
            Residual::Parallel | Residual::Concentric | Residual::AxisAxisDistance => {
                Some(if cos >= 0.0 { 1.0 } else { -1.0 })
            }
            Residual::Perpendicular | Residual::PlaneAxis => Some(0.0),
            Residual::Angle => Some(m.value.unwrap_or(0.0).to_radians().cos()),
            _ => None,
        }
    }

    fn of(kind: MateKind, a: &Geometry, b: &Geometry) -> Option<Residual> {
        use Geometry::{Axis, Plane, Point};
        Some(match (kind, a, b) {
            (Coincident | Distance, Plane { .. }, Plane { .. }) => Residual::PlanePlane,
            (Coincident | Distance, Plane { .. }, Point(_)) => Residual::PlanePoint,
            // 正接（平面と円筒）は、軸が平面に平行で、距離 = 半径
            (Coincident | Distance | Tangent, Plane { .. }, Axis { .. }) => Residual::PlaneAxis,
            (Coincident, Point(_), Point(_)) => Residual::PointPoint,
            (Distance, Point(_), Point(_)) => Residual::PointDistance,
            (Coincident, Axis { .. }, Point(_)) => Residual::AxisPoint,
            (Distance, Axis { .. }, Point(_)) => Residual::AxisPointDistance,
            (Coincident | Concentric, Axis { .. }, Axis { .. }) => Residual::Concentric,
            (Distance, Axis { .. }, Axis { .. }) => Residual::AxisAxisDistance,
            (_, Point(_), _) | (_, _, Point(_)) => return None,
            (Parallel, ..) => Residual::Parallel,
            (Perpendicular, ..) => Residual::Perpendicular,
            (Angle, ..) => Residual::Angle,
            _ => return None,
        })
    }

    /// 残差と、a・b を入れ替えるか。
    pub fn plan(kind: MateKind, a: &Geometry, b: &Geometry) -> Result<(Residual, bool)> {
        if let Some(r) = Residual::of(kind, a, b) {
            return Ok((r, false));
        }
        match Residual::of(kind, b, a) {
            Some(r) => Ok((r, true)),
            None => fail!("合致 {} は {}-{} に使えません", kind.name(), a.label(), b.label()),
        }
    }
}
