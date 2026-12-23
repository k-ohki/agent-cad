//! AgentCAD の自前の形状カーネル（BRep = 境界表現）。設計と計画は `docs/KERNEL.md`、読み物は `docs/kernel-book/`。
//!
//! 下の層は上の層を知らない。下から順に読める。
//!
//! | 層 | モジュール | 役目 |
//! |---|---|---|
//! | 4 | [`extrude`] | 形を作る演算。純粋な関数で、結果の面の由来も返す |
//! | 3 | [`mesh`]・[`mass`] | できた形への問い合わせ（形を変えない） |
//! | 2 | [`body`]・[`check`] | 位相。面・エッジ・頂点のつながりと、その検査 |
//! | 1 | [`geom`]・[`section`]・[`triangulate`] | 幾何。曲線と曲面、平面の図形 |
//! | 0 | [`math`]・[`error`] | ベクトルと許容誤差、エラー |
//!
//! 例外は 1 つだけ: [`check`] は、裏返しの立体を見つけるために [`mass`] を使う。
//!
//! 守っていること:
//! - [`body::Body`] は作ったら変わらない。作る道は [`body::Draft::finish`] だけで、必ず [`check`] を通る
//! - できないことは [`error::Error::Unsupported`] で断る。黙って違う形を返さない
//! - 曲線・曲面の種類を見分けるのは [`geom`] の中と、種類ごとの公式を持つ所（[`mesh`]・[`mass`]）だけ

pub mod body;
pub mod check;
pub mod error;
pub mod extrude;
pub mod geom;
pub mod mass;
pub mod math;
pub mod mesh;
pub mod section;
pub mod triangulate;
