//! B スプラインの面を、法線の向きに同じ長さだけ離した面。
//!
//! 離した面は B スプラインにならない（法線の長さをそろえる平方根が入る）ので、同じ (s, t) のまま写し取る（[`fit`]）。
//!
//! 離した面は、もとの面の端の先で隣の面と出会うことがある。そこで、もとの面をまっすぐ延ばしてから離す。
//!
//! ```text
//!     ╲      ╱   もとの面（上に開いた器の壁）
//!    ┊ ╲    ╱ ┊
//!     ╲ ╲  ╱ ╱   外へ離した壁は、もとの底より下まで無いと、下がった底に届かない
//!    ──╲────╱──
//! ```

use super::bspline::{Grid, Jet};
use super::fit;
use crate::error::{Error, Result};
use crate::math::*;

const FOLDED: Error = Error::Unsupported("曲がり方より大きくずらした B スプラインの面");

/// 法線（S_s × S_t）の向きに `by` だけ離した面。`closed` は、t の向きに 1 周しているか。
pub fn beside(grid: &Grid, closed: bool, by: f64) -> Result<Grid> {
    /// 先まで作っておく長さ（`by` の何倍か）。細くなっていく先など、延ばした所だけが折り返すなら、短くする
    const MARGINS: [f64; 5] = [4.0, 2.0, 1.0, 0.5, 0.25];
    if folds(grid, by) {
        return Err(FOLDED);
    }
    for margin in MARGINS {
        let whole = lengthened(grid, closed, margin * by.abs())?;
        if whole.points.iter().all(|p| p[3] > 0.0) && !folds(&whole, by) {
            return copied(&whole, by);
        }
    }
    Err(FOLDED)
}

/// 端のある向きを、両側へ少なくとも `length` だけ延ばしたもの。
fn lengthened(grid: &Grid, closed: bool, length: f64) -> Result<Grid> {
    let along_s = |grid: &Grid| {
        let (from, to) = grid.knots[0].ends();
        let across = fit::finely(&grid.knots[1].stops(), 4);
        let speeds = |s: f64| across.iter().map(move |&t| norm(grid.at(s, t).slopes[0]));
        let over = |s: f64| {
            let (slowest, fastest) =
                speeds(s).fold((f64::INFINITY, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
            (slowest > 1e-6 * fastest).then(|| length / slowest)
        };
        // 1 点につぶれた縁には、法線が無い
        let collapsed = Error::Unsupported("1 点につぶれた縁のある B スプラインの面のシェル");
        let (Some(before), Some(after)) = (over(from), over(to)) else {
            return Err(collapsed);
        };
        let longer = grid.lengthened([before, after]);
        longer.ok_or(Error::Unsupported("端の点を通らない B スプラインの面のシェル"))
    };
    let taller = along_s(grid)?;
    match closed {
        true => Ok(taller),
        false => Ok(along_s(&taller.turned())?.turned()),
    }
}

/// 曲がりの中心を越えて、裏返る所があるか。
fn folds(grid: &Grid, by: f64) -> bool {
    let [ss, ts] = [0, 1].map(|k| fit::finely(&grid.knots[k].stops(), 4));
    let is_folded = |s: f64, t: f64| {
        let spot = Spot::of(&grid.at(s, t), by);
        let [ds, dt] = spot.slopes;
        dot(cross(ds, dt), spot.normal) <= 1e-3 * norm(ds) * norm(dt)
    };
    ss.iter().any(|&s| ts.iter().any(|&t| is_folded(s, t)))
}

fn copied(grid: &Grid, by: f64) -> Result<Grid> {
    let spot = |[s, t]: P2| Spot::of(&grid.at(s, t), by);
    let corner = |at: P2, inside: P2| {
        let here = spot(inside);
        // ねじれには 3 階の微分が要るので、目の内側へわずかに進んだ所との差で求める
        let step = 1e3 * (inside[1] - at[1]);
        let next = spot([inside[0], inside[1] + step]);
        let twist = scale(sub(next.slopes[0], here.slopes[0]), 1.0 / step);
        [spot(at).at, here.slopes[0], here.slopes[1], twist]
    };
    let off = |at: P2, p: P3| {
        let here = spot(at);
        dot(sub(p, here.at), here.normal)
    };
    fit::grid(grid.knots[0].stops(), grid.knots[1].stops(), corner, off)
}

/// 離した面の 1 点。
struct Spot {
    at: P3,
    /// もとの面の法線。離した面でも変わらない
    normal: P3,
    slopes: [P3; 2],
}

impl Spot {
    fn of(jet: &Jet, by: f64) -> Spot {
        let ([ds, dt], [ss, tt, st]) = (jet.slopes, jet.bends);
        let n = cross(ds, dt);
        let size = norm(n).max(1e-300);
        let normal = scale(n, 1.0 / size);
        // 長さをそろえた法線の変わり方は、法線に直角な分だけ
        let turning = |d: P3| scale(along(d, normal, -dot(d, normal)), by / size);
        Spot {
            at: along(jet.at, normal, by),
            normal,
            slopes: [
                add(ds, turning(add(cross(ss, dt), cross(ds, st)))),
                add(dt, turning(add(cross(st, dt), cross(ds, tt)))),
            ],
        }
    }
}
