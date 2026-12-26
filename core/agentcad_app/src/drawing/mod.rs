//! 2 次元図面（D60）。
//!
//! - [`view`] … 投影図の計算（隠線・エッジの形・寸法のスナップ先・中心線）
//! - [`section`] … 断面図の切り口（D92）
//! - [`document`] … 図面の CAD データ（用紙・ビュー・寸法）
//! - [`draft`] … 用紙に直接描く線（2 次元 CAD としての作図。D115）、[`region`] … ハッチングの領域
//! - [`render`] … 描く要素の一覧。画面・PDF・DXF が同じものを使うので、見た目がそろう
//! - [`pdf`]・[`dxf`] … 書き出し

pub mod document;
pub mod draft;
pub mod dxf;
pub mod pdf;
mod region;
pub mod render;
pub mod section;
#[cfg(test)]
mod tests;
pub mod view;

pub use document::Drawing;

use crate::curves2::P2;

fn plus(a: P2, b: P2, s: f64) -> P2 {
    [a[0] + b[0] * s, a[1] + b[1] * s]
}

fn minus(a: P2, b: P2) -> P2 {
    plus(a, b, -1.0)
}

fn times(a: P2, s: f64) -> P2 {
    a.map(|v| v * s)
}

fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length2(a: P2) -> f64 {
    dot2(a, a).sqrt()
}

/// 左へ 90° 回した向き。
fn left_of(a: P2) -> P2 {
    [-a[1], a[0]]
}

/// 小数 `digits` 桁までの、余分な 0 を付けない数。
fn short(v: f64, digits: usize) -> String {
    let text = format!("{v:.digits$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}
