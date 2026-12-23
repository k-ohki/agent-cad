//! 幾何: 曲線と曲面。どちらも果てのない形で、「どこからどこまで使うか」は位相（[`crate::topo`]）が決める。
//!
//! 曲面の種類ごとの公式は、種類ごとの 1 ファイルに全部置き、外には関数の表 [`Form`] だけを見せる。
//! ファイルシステムが `file_operations` を埋めるのと同じ形で、使う側は種類を見分けない。
//!
//! 曲面を足すとき: ファイルを 1 つ作って [`Form`] を実装し、[`Surface`] に足し、[`meet`] の表に組を足す。

mod curve;
mod cylinder;
pub mod meet;
mod plane;
mod saddle;
pub mod section;

pub use curve::Curve;
pub use cylinder::Cylinder;
pub use plane::Plane;
pub use saddle::Saddle;

use crate::math::*;

/// 曲線が曲面を通る所。
#[derive(Clone, Debug, PartialEq)]
pub enum Crossings {
    /// 曲線が丸ごと曲面の上にある
    Within,
    /// 曲線のパラメータ（接する所は 1 つ。1 周する曲線では −π〜π）
    At(Vec<f64>),
}

/// 曲面の種類が答えること。
///
/// 曲面の上の点は (u, v) でも指せる。法線の側から見て、u は右、v は上。u が一定の線を「縦の線」と呼ぶ。
pub trait Form {
    /// 曲面から点までの、符号つきの距離（法線の側が正）。
    fn height(&self, p: P3) -> f64;

    /// 曲面の上の点での単位法線。
    fn normal(&self, p: P3) -> P3;

    /// u が増える向きの単位ベクトル。点を通る縦の線は、これに直角な平面の上にある。
    fn rightward(&self, p: P3) -> P3;

    fn uv(&self, p: P3) -> P2;

    fn point(&self, uv: P2) -> P3;

    /// 1 周すると元に戻る曲面なら、u の 1 周分。
    fn period(&self) -> Option<f64>;

    /// u が 1 増えたときに進む長さ。
    fn stretch(&self) -> f64;

    /// 弦の離れを `chord` 以下にするとき、三角形の辺が u の向きにまたいでよい幅。
    fn widest(&self, chord: f64) -> f64;

    /// 曲線がこの曲面を通る所。
    fn crossings(&self, curve: &Curve) -> Crossings;

    /// 発散定理の面積分 ∬ (p − from)·n dA を縁の積分に直したときの、点 p・速度 dp での値。
    fn flux(&self, from: P3, p: P3, dp: P3) -> f64;

    /// 種類と寸法（人が読む用）。
    fn describe(&self) -> String;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    Plane(Plane),
    Cylinder(Cylinder),
}

impl std::ops::Deref for Surface {
    type Target = dyn Form;

    fn deref(&self) -> &Self::Target {
        match self {
            Surface::Plane(s) => s,
            Surface::Cylinder(s) => s,
        }
    }
}
