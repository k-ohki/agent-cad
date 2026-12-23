//! スケッチの要素（点・線・円・円弧・スプライン・楕円・文字）。点以外は、点を ID で参照する。

use serde::{Deserialize, Serialize};

use crate::curves2::P2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Entity {
    Point {
        x: f64,
        y: f64,
        #[serde(default)]
        fixed: bool,
        #[serde(default)]
        construction: bool,
    },
    Line {
        p1: String,
        p2: String,
        #[serde(default)]
        construction: bool,
    },
    Circle {
        center: String,
        radius: f64,
        #[serde(default)]
        construction: bool,
    },
    /// 中心・始点・終点（反時計回り）と半径の変数。始点・終点が円の上にあることは、いつも拘束する。
    Arc {
        center: String,
        start: String,
        end: String,
        #[serde(default)]
        radius: f64,
        #[serde(default)]
        construction: bool,
    },
    /// 点を順に通るなめらかな曲線（D104）。
    Spline {
        points: Vec<String>,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        construction: bool,
    },
    /// 中心と、2 つの軸の端。軸が直交することは、いつも拘束する。
    Ellipse {
        center: String,
        major: String,
        minor: String,
        #[serde(default)]
        construction: bool,
    },
    /// 文字の輪郭（D105）。`at` は 1 行目の下端の、そろえる位置。
    Text {
        at: String,
        #[serde(flatten)]
        lettering: Lettering,
        #[serde(default)]
        construction: bool,
    },
}

/// 文字の内容と見た目。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lettering {
    pub text: String,
    pub font: String,
    /// 大文字の高さ。
    pub height: f64,
    /// 度、反時計回り。
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub align: Align,
    /// 高さ 1・角度 0 の輪郭（閉じた輪ごとの、線 = 2 点、曲線 = ベジェの制御点）。作ったときのフォントの形を持ち、
    /// そのフォントの無い PC でも同じ形になる。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<Vec<Vec<P2>>>,
}

/// 図面に描くときの線の種類（D115）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    /// 外形線（太い実線）
    #[default]
    Visible,
    /// 細線
    Thin,
    /// かくれ線（破線）
    Hidden,
    /// 中心線（一点鎖線）
    Center,
    /// 想像線（二点鎖線）
    Phantom,
}

/// 文字を、基準の点に対してどうそろえるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

use Entity::{Arc, Circle, Ellipse, Line, Point, Spline, Text};

impl Entity {
    pub fn type_name(&self) -> &'static str {
        match self {
            Point { .. } => "point",
            Line { .. } => "line",
            Circle { .. } => "circle",
            Arc { .. } => "arc",
            Spline { .. } => "spline",
            Ellipse { .. } => "ellipse",
            Text { .. } => "text",
        }
    }

    pub fn is_point(&self) -> bool {
        matches!(self, Point { .. })
    }

    pub fn is_line(&self) -> bool {
        matches!(self, Line { .. })
    }

    /// 円か円弧か。
    pub fn is_round(&self) -> bool {
        matches!(self, Circle { .. } | Arc { .. })
    }

    /// スプライン・楕円・文字か（線・円の計算が前提の編集は、これらにはできない）。
    pub fn is_free(&self) -> bool {
        matches!(self, Spline { .. } | Ellipse { .. } | Text { .. })
    }

    /// 参照している点の ID。
    pub fn points(&self) -> Vec<&str> {
        match self {
            Point { .. } => vec![],
            Line { p1, p2, .. } => vec![p1, p2],
            Circle { center, .. } => vec![center],
            Arc {
                center, start, end, ..
            } => vec![center, start, end],
            Spline { points, .. } => points.iter().map(String::as_str).collect(),
            Ellipse {
                center, major, minor, ..
            } => vec![center, major, minor],
            Text { at, .. } => vec![at],
        }
    }

    /// ほかの要素とつながる端の点の ID（始点, 終点）。
    pub fn ends(&self) -> Option<[&str; 2]> {
        match self {
            Line { p1, p2, .. } => Some([p1, p2]),
            Arc { start, end, .. } => Some([start, end]),
            Spline {
                points,
                closed: false,
                ..
            } => Some([points.first()?, points.last()?]),
            _ => None,
        }
    }

    pub fn has_end(&self, point: &str) -> bool {
        self.ends().is_some_and(|ends| ends.contains(&point))
    }

    /// 端（0 = 始点、1 = 終点）の点を取り替える。
    pub(super) fn set_end(&mut self, which: usize, point: String) {
        match (self, which) {
            (Line { p1: end, .. } | Arc { start: end, .. }, 0) => *end = point,
            (Line { p2: end, .. } | Arc { end, .. }, _) => *end = point,
            _ => {}
        }
    }

    pub fn center(&self) -> Option<&str> {
        match self {
            Circle { center, .. } | Arc { center, .. } | Ellipse { center, .. } => Some(center),
            _ => None,
        }
    }

    pub fn radius(&self) -> Option<f64> {
        match self {
            Circle { radius, .. } | Arc { radius, .. } => Some(*radius),
            _ => None,
        }
    }

    pub(super) fn set_radius(&mut self, value: f64) {
        if let Circle { radius, .. } | Arc { radius, .. } = self {
            *radius = value;
        }
    }

    pub fn construction(&self) -> bool {
        match self {
            Point { construction, .. }
            | Line { construction, .. }
            | Circle { construction, .. }
            | Arc { construction, .. }
            | Spline { construction, .. }
            | Ellipse { construction, .. }
            | Text { construction, .. } => *construction,
        }
    }

    pub fn set_construction(&mut self, value: bool) {
        match self {
            Point { construction, .. }
            | Line { construction, .. }
            | Circle { construction, .. }
            | Arc { construction, .. }
            | Spline { construction, .. }
            | Ellipse { construction, .. }
            | Text { construction, .. } => *construction = value,
        }
    }
}
