//! テープを送ったときの様子: 巻き径、プーリーの回転、テープの上の目印（D169）。
//!
//! テープは滑らず、伸びない。リールの間の長さは、巻き径につれてわずかに変わるが、その分は巻いた長さに数えない。

use std::f64::consts::PI;

use crate::strip::Strip;
use crate::vec3::V3;
use crate::{lay, Stop, Tape};

/// 目印の間隔（mm）。
const PITCH: f64 = 50.0;

/// 通り道の 1 か所の回転。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// 軸のまわりに回った角度（ラジアン）。
    pub angle: f64,
    /// 1 mm 送るごとに回る角度（ラジアン）。リールでは、巻き径につれて変わる。
    pub pace: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub tape: Tape,
    pub turns: Vec<Turn>,
    /// テープに付けた目印の線（幅いっぱい。表と裏）。テープといっしょに進む。
    pub marks: Vec<[V3; 2]>,
    /// 両端のリールに巻いてある長さ。
    pub wound: [f64; 2],
}

/// 送れる長さの範囲。初めのリールが空になるまでと、逆に送って終わりのリールが空になるまで。
pub fn range(stops: &[Stop]) -> [f64; 2] {
    let wound = |s: Option<&Stop>| s.map_or(0.0, |s| s.wound);
    [0.0 - wound(stops.last()), wound(stops.first())]
}

/// 半径 `core` の芯に `length` だけ巻いた渦巻きの、芯のまわりの角度。
fn coiled(core: f64, thickness: f64, length: f64) -> f64 {
    let outer = (core * core + length * thickness / PI).sqrt();
    2.0 * PI * (outer - core) / thickness
}

/// 初めのリールから終わりのリールへ `by`（mm。負なら逆）だけ送った様子。範囲の外は断る。
pub fn run(stops: &[Stop], width: f64, thickness: f64, by: f64) -> Result<Run, String> {
    let [least, most] = range(stops);
    if !(by.is_finite() && least - 1e-6 <= by && by <= most + 1e-6) {
        return Err(format!(
            "送れる長さは {least:.0}〜{most:.0} mm です（リールに巻いた長さまで）"
        ));
    }
    let mut now = stops.to_vec();
    let last = now.len().saturating_sub(1);
    if last > 0 {
        now[0].wound = (stops[0].wound - by).max(0.0);
        now[last].wound = (stops[last].wound + by).max(0.0);
    }
    let (tape, strip) = lay(&now, width, thickness)?;
    let turn = |i: usize| {
        let (s, passed) = (&stops[i], &tape.stops[i]);
        let along = s.side * passed.lean.to_radians().cos();
        let coil = |s: &Stop| coiled(s.pulley.radius, thickness, s.wound);
        // 渦巻きでは、巻いた断面積 = 長さ × 厚さ を微分すると、外側の半径で回る
        let radius = match i == 0 || i == last {
            true => passed.radius,
            false => passed.radius - thickness / 2.0,
        };
        let angle = match i {
            0 => coil(s) - coil(&now[0]),
            _ if i == last => coil(&now[last]) - coil(s),
            _ => by / radius,
        };
        Turn {
            angle: along * angle,
            pace: along / radius,
        }
    };
    Ok(Run {
        turns: (0..=last).map(turn).collect(),
        marks: marks(&strip, by),
        wound: [now[0].wound, now[last].wound],
        tape,
    })
}

fn marks(strip: &Strip, by: f64) -> Vec<[V3; 2]> {
    let (first, end) = (strip.exit() + by.rem_euclid(PITCH), strip.length());
    let count = ((end - first) / PITCH).floor().max(-1.0) as i64 + 1;
    (0..count)
        .flat_map(|k| strip.line_across(first + k as f64 * PITCH))
        .collect()
}
