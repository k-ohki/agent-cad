//! 3D スケッチの線に沿って、アルミフレームや角パイプを組む。本体を知らない、独立した計算（D170）。
//!
//! - [`wire`] … 3D スケッチ: 空間の点と線。軸に沿う・線の上にある、という決まりと寸法で形が決まる
//! - [`section`] … 材の断面（標準のもの）
//! - [`layout`] … 線に断面を当てはめ、接続部での通し方・切り口を決める
//! - [`solid`] … 平面で囲んだ、へこみの無い立体（材の外形）
//! - [`bracket`] … 角の内側に付ける L 形の金具
//! - [`list`] … 切断リスト

pub mod bracket;
pub mod layout;
pub mod list;
pub mod section;
pub mod solid;
pub mod wire;

use serde::{Deserialize, Serialize};

pub type P3 = [f64; 3];
pub type Result<T> = std::result::Result<T, String>;

/// 同じ位置とみなす距離（mm）。
pub const SAME: f64 = 1e-6;
/// 平行とみなす、単位ベクトルの内積。
pub(crate) const PARALLEL: f64 = 1.0 - 1e-9;

/// 世界の軸。Y が上。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn of(name: &str) -> Option<Axis> {
        Axis::ALL.into_iter().find(|a| ["x", "y", "z"][a.index()] == name)
    }
}

pub(crate) fn add(a: P3, b: P3) -> P3 {
    [0, 1, 2].map(|k| a[k] + b[k])
}

pub(crate) fn sub(a: P3, b: P3) -> P3 {
    [0, 1, 2].map(|k| a[k] - b[k])
}

pub(crate) fn scale(a: P3, s: f64) -> P3 {
    a.map(|v| v * s)
}

pub(crate) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn unit(a: P3) -> P3 {
    scale(a, 1.0 / norm(a))
}
