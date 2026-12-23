//! パート: フィーチャーツリーと再生成。
//!
//! - [`feature`] … フィーチャーの定義（保存する内容）と、種類ごとに決めること
//! - [`features`] … 種類ごとの実装
//! - [`context`] … 再生成のときに見えるもの（直前のボディ・前のフィーチャーの結果）と、参照の解決・ボディの合成
//! - [`document`] … 差分の再生成
//! - [`holes`] … 穴の規格、[`appearance`]: 色
//!
//! フィーチャーを足すとき: `features/` に構造体を書いて [`feature::Behavior`] を実装し、[`feature::Kind`] に足す。

pub mod appearance;
pub mod context;
pub mod document;
pub mod feature;
pub mod features;
pub mod holes;

pub use context::{Body, Context, Data, Output, SketchData};
pub use document::{PartDocument, Status};
pub use feature::{Behavior, DirRef, Feature, Info, Kind, Op, OptionKind, PlaneRef};
