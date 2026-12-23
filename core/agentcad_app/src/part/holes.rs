//! 穴ウィザードの規格寸法（D57）。メートル並目ねじ（JIS / ISO）。
//!
//! - キリ穴（ボルトを通す穴）: JIS B 1001 / ISO 273 の 2 級（中）
//! - ねじ下穴: 並目のタップ下穴（JIS B 1004 の目安）
//! - ザグリ: 六角穴付きボルト（JIS B 1176）用のザグリ径・深さの目安
//! - 皿穴: 皿小ねじ（90°）の皿の径の目安（ISO 15065）
//!
//! 値は一般的な設計の目安。使う規格・メーカーの値に合わせて、穴を作った後に寸法を直せる（直すとサイズは「カスタム」になる）。

use serde::{Deserialize, Serialize};

use crate::curves2::P2;
use crate::error::{fail, Result};
use crate::kernel::profile::{Loop, Segment};

struct Metric {
    size: &'static str,
    thread: f64,
    tap: f64,
    clearance: f64,
    cbore: (f64, f64),
    csink: f64,
}

const fn metric(
    size: &'static str,
    thread: f64,
    tap: f64,
    clearance: f64,
    cbore: (f64, f64),
    csink: f64,
) -> Metric {
    Metric {
        size,
        thread,
        tap,
        clearance,
        cbore,
        csink,
    }
}

/// サイズ, ねじ径, 下穴径, キリ穴径, (ザグリ径, ザグリ深さ), 皿の径
const METRIC: [Metric; 11] = [
    metric("M2", 2.0, 1.6, 2.4, (4.3, 2.3), 4.4),
    metric("M2.5", 2.5, 2.05, 2.9, (5.5, 2.8), 5.5),
    metric("M3", 3.0, 2.5, 3.4, (6.5, 3.3), 6.3),
    metric("M4", 4.0, 3.3, 4.5, (8.0, 4.4), 9.4),
    metric("M5", 5.0, 4.2, 5.5, (9.5, 5.4), 10.4),
    metric("M6", 6.0, 5.0, 6.6, (11.0, 6.5), 12.6),
    metric("M8", 8.0, 6.8, 9.0, (14.0, 8.6), 17.3),
    metric("M10", 10.0, 8.5, 11.0, (17.5, 10.8), 20.0),
    metric("M12", 12.0, 10.2, 13.5, (20.0, 13.0), 24.0),
    metric("M16", 16.0, 14.0, 17.5, (26.0, 17.5), 31.0),
    metric("M20", 20.0, 17.5, 22.0, (32.0, 21.5), 40.0),
];

pub const CUSTOM: &str = "custom";

/// 選べるサイズ（値, 画面の名前）。
pub const SIZES: [(&str, &str); METRIC.len() + 1] = {
    let mut out = [(CUSTOM, "カスタム"); METRIC.len() + 1];
    let mut i = 0;
    while i < METRIC.len() {
        out[i] = (METRIC[i].size, METRIC[i].size);
        i += 1;
    }
    out
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoleKind {
    Cbore,
    Csink,
    Clearance,
    Tap,
    Simple,
}

/// 穴の種類（一般的な 3D CAD の穴タイプ）。
pub const KINDS: [(&str, &str); 5] = [
    ("cbore", "ザグリ穴"),
    ("csink", "皿穴"),
    ("clearance", "キリ穴"),
    ("tap", "ねじ穴（下穴）"),
    ("simple", "ドリル穴"),
];

/// 種類とサイズから、穴の寸法（直径・ザグリ・皿）。サイズがカスタムなら空。
pub fn standard_dims(kind: HoleKind, size: &str) -> Vec<(&'static str, f64)> {
    let Some(m) = METRIC.iter().find(|m| m.size == size) else {
        return vec![];
    };
    let diameter = match kind {
        HoleKind::Tap => m.tap,
        HoleKind::Simple => m.thread,
        _ => m.clearance,
    };
    let mut out = vec![("diameter", diameter)];
    match kind {
        HoleKind::Cbore => out.extend([("cbore_diameter", m.cbore.0), ("cbore_depth", m.cbore.1)]),
        HoleKind::Csink => out.push(("csink_diameter", m.csink)),
        _ => {}
    }
    out
}

/// 穴の断面の寸法。
pub struct Section {
    pub kind: HoleKind,
    pub radius: f64,
    pub depth: f64,
    pub through: bool,
    pub tip_angle: f64,
    pub cbore_radius: f64,
    pub cbore_depth: f64,
    pub csink_radius: f64,
    pub csink_angle: f64,
    /// 面より手前に出す長さ（面と同じ所にカットの面ができないように）。
    pub above: f64,
}

impl Section {
    /// 回転させる断面: (r, s) の輪（s = 穴の奥へ向かう深さ、r = 軸からの距離）。辺の名前が、できる面の名前になる。
    pub fn outline(&self) -> Result<Loop> {
        let slope = |degrees: f64| (degrees.to_radians() / 2.0).tan();
        let &Section {
            radius: r,
            depth,
            above,
            ..
        } = self;
        // (この点から次の点への辺の名前, 点)
        let mut points: Vec<(&str, P2)> = vec![("top", [0.0, -above])];
        match self.kind {
            HoleKind::Cbore => points.extend([
                ("cbore_wall", [self.cbore_radius, -above]),
                ("cbore_floor", [self.cbore_radius, self.cbore_depth]),
                ("wall", [r, self.cbore_depth]),
            ]),
            HoleKind::Csink => {
                let slope = slope(self.csink_angle);
                let cone = (self.csink_radius - r) / slope; // 皿の円錐の深さ
                if cone >= depth && !self.through {
                    fail!("皿が穴の深さより深くなります（深さを大きくしてください）");
                }
                points.extend([
                    ("csink", [self.csink_radius + above * slope, -above]),
                    ("wall", [r, cone]),
                ]);
            }
            _ => points.push(("wall", [r, -above])),
        }
        if self.through || self.tip_angle >= 180.0 - 1e-9 {
            points.extend([("floor", [r, depth]), ("axis", [0.0, depth])]);
        } else {
            let tip = depth + r / slope(self.tip_angle);
            points.extend([("tip", [r, depth]), ("axis", [0.0, tip])]);
        }
        let next = points.iter().cycle().skip(1);
        Ok(points
            .iter()
            .zip(next)
            .map(|(&(tag, a), &(_, b))| Segment::line(tag, a, b))
            .collect())
    }
}
