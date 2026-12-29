//! 写真に合わせて形を作るための計算（D181）。本体（`agentcad_app`）には依存しない。
//!
//! - [`Flat`] … 1 枚の写真と 1 つの平面の対応。正面から撮った写真は 2 点、斜めの写真は 4 点以上で決まる
//! - [`solve`] … 同じ点を写した写真から、カメラと点の位置を求める
//! - [`Camera`]・[`locate`] … 写真の画素と、モデルの座標の行き来
//!
//! 写真の座標は画素（左上が原点、右が +x、下が +y）、モデルの座標は本体と同じ（右手系）。

mod camera;
mod fit;
mod flat;
mod solve;

pub use camera::{locate, Camera};
pub use flat::{Flat, Pair};
pub use solve::{solve, Mark, Photo, Placed, Solved};

pub type P2 = [f64; 2];
pub type P3 = [f64; 3];

/// 求められなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// 点の数が足りない。
    Count,
    /// 同じ点が 2 つある。
    Same,
    /// 向き・大きさ・位置を決める座標が足りない。
    Known,
    /// 合う答えが見つからない。
    Shape,
}

pub type Result<T> = std::result::Result<T, Error>;
