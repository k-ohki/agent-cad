//! AgentCAD の形状カーネル: solidcore（solidcore-ops）を包む薄い層。
//!
//! - [`profile`] … 断面・経路を solidcore の曲線にする
//! - [`curve2`] … 平面の線分・円弧・スプライン
//! - [`mitre`] … 角のある経路を滑らかな区間に分け、角の切り方を決める
//! - [`solid`] … 立体 [`Solid`]（不変）と、面の由来の追跡
//! - [`step`] … STEP の読み書き（[`trims`]: ファイルに無い、面の上でのエッジの曲線）
//! - [`faces`] … 同じ曲面で隣り合う面を 1 枚にまとめる（円柱の側面の半分ずつなど）
//! - [`view`] … 表示用のメッシュとエッジ
//! - [`facemesh`] … 面ごとのメッシュ
//! - [`origins`] … 押し出し・回転・スイープの面が、断面のどの要素から生まれたか
//!
//! 面とエッジの番号は、外とのやりとりではすべて「まとめた面・エッジ」の番号を使う（[`Solid`] の説明を参照）。

pub mod curve2;
pub mod error;
pub mod facemesh;
mod faces;
mod mitre;
pub mod origins;
pub mod profile;
pub mod solid;
pub mod step;
mod trims;
pub mod vec3;
pub mod view;

pub use solidcore_ops::boolean::BooleanOp;
