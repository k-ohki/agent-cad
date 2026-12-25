//! STEP（ISO 10303）の読み書き。ほかの CAD と、曲面のまま形をやりとりする。
//!
//! | 層 | ファイル | 役目 |
//! |---|---|---|
//! | 部品 | [`product`]・[`parts`] | 名前・置き方・色を書く・読む |
//! | 形 | [`write`] | 立体 → 記録 |
//! | | [`open`] | 書く前に、1 周する面に継ぎ目を入れる |
//! | | [`read`] | 記録 → 立体。継ぎ目や、同じ曲面を分ける線を消す |
//! | | [`mend`] | 読んだ線と点を、両側の曲面に乗せ直す |
//! | | [`forms`] | 記録 → 曲面と曲線 |
//! | | [`roll`] | B スプラインで書かれた丸みを、両側の壁から引き直す |
//! | 文字 | [`p21`] | 記録 ⇔ 文字 |
//!
//! ファイルの単位は mm で書く。読むときは、ファイルの単位から直す。

mod forms;
mod mend;
mod open;
pub mod p21;
mod parts;
mod product;
mod read;
mod roll;
mod write;

use crate::error::Result;
use crate::topo::{Body, FaceId};

pub type Rgb = [f64; 3];
/// 部品の座標から、置いた先の座標への移し方（4x4。最後の列が位置）。
pub type Pose = [[f64; 4]; 4];

const IDENTITY: Pose = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// 書く部品 1 つ。
pub struct Part<'a> {
    pub name: String,
    pub body: &'a Body,
    pub color: Option<Rgb>,
    /// 部品の色と違う面だけ
    pub face_colors: Vec<(FaceId, Rgb)>,
}

/// 読んだ部品 1 つ。
pub struct Found {
    pub name: String,
    pub body: Body,
    pub color: Option<Rgb>,
    /// 部品の色と違う面だけ
    pub face_colors: Vec<(FaceId, Rgb)>,
    /// 置かれている所（少なくとも 1 つ）
    pub placements: Vec<Pose>,
}

/// ファイルの中身を読む。2 つ目の値は、読めなかった立体の理由。
pub fn read(text: &str) -> Result<(Vec<Found>, Vec<String>)> {
    parts::read(&p21::File::parse(text)?)
}

/// ファイルの中身を作る。`placed` は (部品の番号, 姿勢, 名前)。空なら最初の部品だけのファイル。
pub fn write(name: &str, parts: &[Part<'_>], placed: &[(usize, Pose, String)]) -> Result<String> {
    product::write(name, parts, placed)
}
