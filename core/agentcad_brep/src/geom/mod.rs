//! 幾何: 曲線と曲面。どちらも果てのない形で、「どこからどこまで使うか」は位相（[`crate::topo`]）が決める。
//!
//! 曲面の種類ごとの公式は、種類ごとの 1 ファイルに全部置き、外には関数の表 [`Form`] だけを見せる。
//! ファイルシステムが `file_operations` を埋めるのと同じ形で、使う側は種類を見分けない。
//!
//! 曲面を足すとき: ファイルを 1 つ作って [`Form`] を実装し、[`Surface`] に足し、[`meet`] の表に組を足す。

mod across;
mod beside;
mod blocks;
pub mod bspline;
mod canal;
mod chain;
mod coaxial;
mod cone;
mod curve;
mod cylinder;
mod extruded;
pub mod fit;
mod foot;
mod free;
mod iso;
mod lofted;
pub mod meet;
pub mod mitre;
pub mod nurbs;
mod pierce;
mod plane;
mod polynomial;
mod rail;
mod revolved;
mod saddle;
pub mod section;
mod sphere;
mod spline;
pub mod strand;
mod torus;
mod traced;
mod track;
mod tube;
mod weave;

pub use across::Across;
pub use canal::Canal;
pub use chain::Chain;
pub use cone::Cone;
pub(crate) use curve::wrap;
pub use curve::Curve;
pub use cylinder::Cylinder;
pub use extruded::Extruded;
pub use free::Free;
pub use iso::Iso;
pub use lofted::Lofted;
pub use mitre::Mitre;
pub use nurbs::Nurbs;
pub use plane::Plane;
pub use rail::Rail;
pub use revolved::Revolved;
pub use saddle::Saddle;
pub use sphere::Sphere;
pub use spline::Spline;
pub use torus::Torus;
pub use traced::Traced;
pub use track::Track;
pub use tube::Tube;

use crate::error::{Error, Result};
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

    /// 高さと法線を一度に。どちらも同じ最短点から決まる曲面では、探すのが 1 回で済む。
    fn near(&self, p: P3) -> (f64, P3) {
        (self.height(p), self.normal(p))
    }

    /// 点 p が速さ `d` で動くときの、法線の変わり方。p は曲面から離れていてもよい（離れた分だけずらした面での値になる）。
    ///
    /// 式の無い曲面では、進む向きの前後の法線の差から求める。
    fn swinging(&self, p: P3, d: P3) -> P3 {
        const STEP: f64 = 2e-3;
        let speed = norm(d);
        if speed == 0.0 {
            return [0.0; 3];
        }
        let apart = |k: f64| {
            let at = |k: f64| self.normal(along(p, d, k * STEP / speed));
            sub(at(k), at(-k))
        };
        scale(sub(scale(apart(1.0), 8.0), apart(2.0)), speed / (12.0 * STEP))
    }

    /// 点のある区画の番号。区画の境目では、曲がり方が急に変わる（スプラインの、ベジェのつなぎ目。終わりの先のまっすぐ延ばした所も
    /// 別の区画で、`TOLERANCE` より先へ出たら数える。終わりにちょうど乗る縁で、丸めの分だけ行き来しないように）。
    fn piece(&self, _: P3) -> usize {
        0
    }

    /// 終わりのある曲面で、点が終わりから先へ出た長さ。先は形だけ延ばしてあり、離れると形が崩れるので、交線はそこまでで止める。
    fn overrun(&self, _: P3) -> f64 {
        0.0
    }

    /// u が増える向きの単位ベクトル。点を通る縦の線は、これに直角な平面の上にある。
    fn rightward(&self, p: P3) -> P3;

    fn uv(&self, p: P3) -> P2;

    fn point(&self, uv: P2) -> P3;

    /// 横に 1 周すると元に戻る曲面なら、u の 1 周分。
    fn period(&self) -> Option<f64>;

    /// p の縦の線を含み、`rightward(p)` に直角な平面の上の点 q が、同じ縦の線の上にあるか。
    fn is_above(&self, p: P3, q: P3) -> bool {
        // 1 周する曲面では、軸の向こう側の縦の線も同じ平面に乗る
        self.period().is_none() || dot(self.rightward(q), self.rightward(p)) > 0.0
    }

    /// 縦にも 1 周する曲面（トーラス）なら、v の 1 周分。
    fn lap(&self) -> Option<f64> {
        None
    }

    /// 縦の線が全部集まる点（球の極、円すいの頂点）の v。[下の端, 上の端]
    fn poles(&self) -> [Option<f64>; 2] {
        [None, None]
    }

    /// 高さ v で、u が 1 増えたときに進む長さ。
    fn around(&self, v: f64) -> f64;

    /// v が 1 増えたときに進む長さ。
    fn climb(&self) -> f64 {
        1.0
    }

    /// `fineness` に収めるとき、高さ v で、三角形の辺が u の向きにまたいでよい幅。
    fn widest(&self, fineness: Fineness, v: f64) -> f64;

    /// 同じく v の向き。
    fn tallest(&self, _fineness: Fineness) -> f64 {
        f64::INFINITY
    }

    /// 曲線がこの曲面を通る所。
    fn crossings(&self, curve: &Curve) -> Crossings;

    /// 縦の線に沿って、測り始め（下の極か v = 0）から v まで、(p − from)·n dA を足したもの（u の幅 1 あたり）。
    fn below(&self, from: P3, uv: P2) -> f64;

    /// `below` を、縦の線ではなく横の線（v が一定の線）に沿って、測り始めの u から足すか。このときは v の幅 1 あたりの量になる。
    ///
    /// 横に終わりがあって縦に 1 周する曲面でも、測り始めが 1 つに決まる。
    fn sums_sideways(&self) -> bool {
        false
    }

    /// 曲面の式が切り替わる所の、u の並びと v の並び。そこでは高い階の微分が跳ぶので、積分の区間を分ける。
    fn creases(&self) -> [Vec<f64>; 2] {
        [vec![], vec![]]
    }

    /// 曲面の上の点 p が速さ `d` で動くときの、v の増え方。
    fn climbing(&self, p: P3, d: P3) -> f64 {
        dot(d, cross(self.normal(p), self.rightward(p))) / self.climb()
    }

    /// 曲面の上の点 p が速さ `d` で動くときの、u の増え方。
    fn turning(&self, p: P3, d: P3) -> f64 {
        let across = dot(d, self.rightward(p));
        // 極を通る縁は、縦の線に沿っている
        match across.abs() < 1e-9 * norm(d) {
            true => 0.0,
            false => across / self.around(self.uv(p)[1]),
        }
    }

    /// 縦にも 1 周する曲面で、縦の 1 周分（`below` の増え方）を u で積分したもの。
    fn laps(&self, _from: P3, _u: f64) -> f64 {
        0.0
    }

    /// 曲面の上に張った網の線（箱 (`center`, `reach`) を通るもの）。ほかの曲面との交わりを探す種になる。
    fn net(&self, center: P3, reach: f64) -> Vec<Curve>;

    /// 曲面が縁の箱からふくらんで出るときの、曲面まるごとの箱。
    fn bounds(&self) -> Option<Bounds> {
        None
    }

    /// 法線の側へ `by` だけ離れた曲面。1 点や線につぶれて無くなるなら `None`。
    fn shifted(&self, by: f64) -> Result<Option<Surface>>;

    /// 中立面 `neutral` と交わる線のまわりに倒した曲面。中立面からその法線の向きに 1 進むごとに、法線の側へ `rate` だけ離れていく
    /// （もとの傾きによらない）。`reach` は、使う所の中立面からの高さの範囲。
    fn tilted(&self, _neutral: &Frame, _rate: f64, _reach: (f64, f64)) -> Result<Surface> {
        Err(Error::Unsupported("この種類の面の抜き勾配"))
    }

    /// 種類と寸法（人が読む用）。
    fn describe(&self) -> String;
}

/// 区切り `at`（増える順）で分けた区画の番号。`slack` より外へ出た先も、1 つの区画と数える。
fn span_of(at: &[f64], v: f64, slack: f64) -> usize {
    match at {
        [first, .., _] if v < first - slack => 0,
        [_, .., last] if v > last + slack => at.len(),
        _ => at.partition_point(|&a| a <= v).clamp(1, at.len().max(2) - 1),
    }
}

/// 向き `v` の点が `d` の速さで動くときの、単位ベクトル v/|v| の変わり方。
fn swing(v: P3, d: P3) -> P3 {
    let (far, out) = (norm(v), unit(v));
    scale(along(d, out, -dot(d, out)), 1.0 / far)
}

/// 中立面で半径 `radius`、中立面から 1 進むごとに半径が `rate` 増える、軸のまわりの面。`axis` は中立面の上の点と、その法線。
fn leaning(axis: &Frame, radius: f64, rate: f64) -> Result<Surface> {
    if radius < TOLERANCE {
        return Err(Error::Unsupported("中立面と交わらない円すいの抜き勾配"));
    }
    // 頂点から z の向きに広がる
    let z = scale(axis.z, rate.signum());
    let apex = along(axis.origin, axis.z, -radius / rate);
    Ok(Surface::Cone(Cone {
        frame: Frame::new(apex, axis.x, cross(z, axis.x)),
        slope: rate.abs(),
    }))
}

/// 中立面と軸が交わる点に、原点を移した軸。軸が中立面に直角でなければ断る。
fn upright(axis: &Frame, neutral: &Frame) -> Result<Frame> {
    if norm(cross(axis.z, neutral.z)) > 1e-9 {
        return Err(Error::Unsupported("引き抜く向きに軸がそろっていない面の抜き勾配"));
    }
    let foot = along(axis.origin, neutral.z, -neutral.local(axis.origin)[2]);
    Ok(Frame::new(foot, axis.x, cross(neutral.z, axis.x)))
}

/// 網の線を張る角度を `lines` 個。中心から見て箱の中心が `at`、箱の大きさが `reach` のとき、箱の見える向きだけに張る。
/// いつも 1 周に張ると、曲面に比べて小さな箱では、網の目から交線がこぼれる。
fn fan(at: P2, reach: f64, lines: usize) -> impl Iterator<Item = f64> {
    let far = norm2(at);
    let (from, step) = match reach < far {
        true => {
            let half = (reach / far).asin();
            (at[1].atan2(at[0]) - half, 2.0 * half / (lines - 1) as f64)
        }
        false => (0.0, std::f64::consts::TAU / lines as f64),
    };
    (0..lines).map(move |k| from + step * k as f64)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    Plane(Plane),
    Cylinder(Cylinder),
    Cone(Cone),
    Sphere(Sphere),
    Torus(Torus),
    Extruded(Extruded),
    Revolved(Revolved),
    Lofted(Lofted),
    Tube(Tube),
    Canal(Canal),
    /// ほかのソフトから来た、一般の B スプライン
    Nurbs(Nurbs),
}

macro_rules! kinds {
    ($($kind:ident),*) => {$(
        impl From<$kind> for Surface {
            fn from(s: $kind) -> Surface {
                Surface::$kind(s)
            }
        }
    )*};
}
kinds!(Plane, Cylinder, Cone, Sphere, Torus, Extruded, Revolved, Canal, Nurbs);

impl std::ops::Deref for Surface {
    type Target = dyn Form;

    fn deref(&self) -> &Self::Target {
        match self {
            Surface::Plane(s) => s,
            Surface::Cylinder(s) => s,
            Surface::Cone(s) => s,
            Surface::Sphere(s) => s,
            Surface::Torus(s) => s,
            Surface::Extruded(s) => s,
            Surface::Revolved(s) => s,
            Surface::Lofted(s) => s,
            Surface::Tube(s) => s,
            Surface::Canal(s) => s,
            Surface::Nurbs(s) => s,
        }
    }
}
