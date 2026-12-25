//! 式の違う形を、B スプラインで写し取る（STEP で渡すとき）。写しと元の離れは [`SLACK`] まで。
//!
//! どちらも、区切りでの位置と微分をそのまま写した 3 次式を並べる。離れが大きい区間だけを半分に割るので、もともと 3 次式の形は、
//! 割らずにそのまま写る。円を動かした面だけは、円の向きを写さず、重みつきの式でちょうど書く（[`rings`]）。

use super::bspline::{Corner, Grid, Ring, Strip};
use super::Curve;
use crate::error::{Error, Result};
use crate::math::*;

/// 写しと元の離れの上限。カーネルの「同じ点」より細かくして、読み戻したときに同じ形とみなせるようにする。
const SLACK: f64 = 0.1 * TOLERANCE;

/// 区切り `at` での、`other` の側から見た値。式が切り替わる所や向きの折れる所もあるので、少し内側の 2 点から区切りまで延ばす
/// （1 点で済ませると、離れた分だけ曲がって、写しが区切りで折れる）。
fn from_inside(at: f64, other: f64, f: impl Fn(f64) -> P3) -> P3 {
    let [near, far] = asides(at, other).map(f);
    sub(scale(near, 2.0), far)
}

/// 区切り `at` のすぐ内側の 2 点。
fn asides(at: f64, other: f64) -> [f64; 2] {
    [1e-7, 2e-7].map(|by| at + by * (other - at))
}

/// 曲線の `range` の部分。写しは `range.0` から `range.1` へ進む。
pub fn strip(curve: &Curve, range: (f64, f64)) -> Result<Strip> {
    const DEPTH: u32 = 14;
    let sign = (range.1 - range.0).signum();
    // 節の所で速さの大きさが跳ぶ曲線もあるので、向きだけを使い、弦の長さで進む
    let node = |t: f64, other: f64| {
        let d = from_inside(t, other, |t| curve.passing(t).1);
        (curve.point(t), scale(d, sign / norm(d)))
    };
    let mut points = vec![curve.point(range.0)];
    let mut starts = vec![0.0];
    for (from, to) in curve.pieces(range) {
        let mut left = vec![(from, to, 0)];
        while let Some((a, b, depth)) = left.pop() {
            let ((p, d), (q, e)) = (node(a, b), node(b, a));
            let third = distance(p, q) / 3.0;
            let (c1, c2) = (along(p, d, third), along(q, e, -third));
            let off = |s: f64| {
                let r = 1.0 - s;
                let ends = add(scale(p, r * r * r), scale(q, s * s * s));
                let on = add(ends, add(scale(c1, 3.0 * r * r * s), scale(c2, 3.0 * r * s * s)));
                distance(curve.point(curve.parameter(on)), on)
            };
            if [0.25, 0.5, 0.75].into_iter().any(|s| off(s) > SLACK) {
                if depth == DEPTH {
                    return Err(Error::Unsupported("B スプラインに直せないほど鋭く曲がる線"));
                }
                let middle = (a + b) / 2.0;
                left.extend([(middle, b, depth + 1), (a, middle, depth + 1)]);
                continue;
            }
            points.extend([c1, c2, q]);
            starts.push(starts[starts.len() - 1] + 3.0 * third);
        }
    }
    Ok(Strip::of_cubics(&points, &starts))
}

/// 動く点の通り道。`on(t)` は、t での位置と速さ。写しは、同じ t で同じ所にある。
pub fn trace(stops: &[f64], on: impl Fn(f64) -> (P3, P3)) -> Result<Strip> {
    const DEPTH: u32 = 14;
    let first = stops[0];
    let (mut points, mut starts) = (vec![on(first).0], vec![first]);
    for w in stops.windows(2) {
        let mut left = vec![(w[0], w[1], 0)];
        while let Some((a, b, depth)) = left.pop() {
            let inside = |t: f64, other: f64| (on(t).0, from_inside(t, other, |t| on(t).1));
            let ((p, v), (q, w)) = (inside(a, b), inside(b, a));
            let third = (b - a) / 3.0;
            let (c, d) = (along(p, v, third), along(q, w, -third));
            let off = |s: f64| {
                let r = 1.0 - s;
                let ends = add(scale(p, r * r * r), scale(q, s * s * s));
                let made = add(ends, add(scale(c, 3.0 * r * r * s), scale(d, 3.0 * r * s * s)));
                distance(made, on(a + (b - a) * s).0)
            };
            if [0.25, 0.5, 0.75].into_iter().any(|s| off(s) > SLACK) {
                if depth == DEPTH {
                    return Err(Error::Unsupported("B スプラインに直せないほど鋭く曲がる線"));
                }
                let middle = (a + b) / 2.0;
                left.extend([(middle, b, depth + 1), (a, middle, depth + 1)]);
                continue;
            }
            points.extend([c, d, q]);
            starts.push(b);
        }
    }
    Ok(Strip::of_cubics(&points, &starts))
}

/// 円を動かした面の、角度 `around` の間。`on(at, inside)` は、`at` での円と、その変わり方（`inside` の側から見る）。`off` は、写しの点の、
/// 本当の曲面からの離れ。
///
/// 写すのは円の動き方だけで、円はちょうど円のまま残る（[`Grid::of_rings`]）。
pub fn rings(
    stops: &[f64],
    around: P2,
    on: impl Fn(f64, f64) -> [Ring; 2],
    off: impl Fn(P3) -> f64,
) -> Result<Grid> {
    const DEPTH: u32 = 14;
    /// 離れを見る、円のまわりの所（`around` の始めから終わりまでを 0〜1 として）
    const LOOKS: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
    let spokes = LOOKS.map(|v| (around[0] + (around[1] - around[0]) * v).sin_cos());
    // 端と、そこから内側へ 3 分の 1 進んだ所の、円の制御点
    let node = |at: f64, other: f64| -> [Ring; 2] {
        let third = (other - at) / 3.0;
        let [ring, _] = on(at, at);
        let [near, far] = asides(at, other).map(|inside| on(at, inside)[1]);
        let control = |k: usize| along(ring[k], sub(scale(near[k], 2.0), far[k]), third);
        [ring, std::array::from_fn(control)]
    };
    let (mut out, mut starts) = (vec![on(stops[0], stops[0])[0]], vec![stops[0]]);
    for w in stops.windows(2) {
        let mut left = vec![(w[0], w[1], 0)];
        while let Some((a, b, depth)) = left.pop() {
            let ([p, c], [q, d]) = (node(a, b), node(b, a));
            let is_off = |s: f64| {
                let r = 1.0 - s;
                let shares = [r * r * r, 3.0 * r * r * s, 3.0 * r * s * s, s * s * s];
                let mixed = |k: usize| {
                    let each = [p, c, d, q].into_iter().zip(shares);
                    each.fold([0.0; 3], |sum, (ring, w)| along(sum, ring[k], w))
                };
                let [center, x, y] = [0, 1, 2].map(mixed);
                spokes
                    .into_iter()
                    .any(|(sin, cos)| off(along(along(center, x, cos), y, sin)).abs() > SLACK)
            };
            if [0.25, 0.5, 0.75].into_iter().any(is_off) {
                if depth == DEPTH {
                    return Err(Error::Unsupported("B スプラインに直せないほど鋭く曲がる面"));
                }
                let middle = (a + b) / 2.0;
                left.extend([(middle, b, depth + 1), (a, middle, depth + 1)]);
                continue;
            }
            out.extend([c, d, q]);
            starts.push(b);
        }
    }
    Ok(Grid::of_rings(&out, &starts, around))
}

/// 曲面。`corner(at, inside)` は、(s, t) = `at` での値と微分を、`inside` の側から見て答える。`off` は、(s, t) の写しの点の、本当の曲面からの離れ。
pub fn grid(
    mut ss: Vec<f64>,
    mut ts: Vec<f64>,
    corner: impl Fn(P2, P2) -> Corner,
    off: impl Fn(P2, P3) -> f64,
) -> Result<Grid> {
    const ROUNDS: usize = 12;
    let middles = |at: &[f64]| at.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect::<Vec<_>>();
    for _ in 0..ROUNDS {
        let made = Grid::patched(&ss, &ts, |i, j, [a, b]| {
            let (at, away) = ([ss[i + a], ts[j + b]], [ss[i + 1 - a], ts[j + 1 - b]]);
            let [s, t] = [0, 1].map(|k| asides(at[k], away[k]));
            let [near, far] = [0, 1].map(|k| corner(at, [s[k], t[k]]));
            std::array::from_fn(|k| sub(scale(near[k], 2.0), far[k]))
        });
        // 片方の向きの区切りの上で、もう片方の向きの離れだけを見る
        let bad = |s: f64, t: f64| off([s, t], made.at(s, t).at).abs() > SLACK;
        let (between_s, between_t) = (middles(&ss), middles(&ts));
        let is_wide_s = |&s: &f64| ts.iter().any(|&t| bad(s, t));
        let is_wide_t = |&t: &f64| ss.iter().any(|&s| bad(s, t));
        let mut more_s: Vec<f64> = between_s.iter().copied().filter(is_wide_s).collect();
        let mut more_t: Vec<f64> = between_t.iter().copied().filter(is_wide_t).collect();
        if more_s.is_empty() && more_t.is_empty() {
            // 縁では合っていても、目の中では離れていることがある（ねじれの変わり方が大きい所）
            more_s.extend(
                between_s
                    .iter()
                    .filter(|&&s| between_t.iter().any(|&t| bad(s, t))),
            );
            more_t.extend(
                between_t
                    .iter()
                    .filter(|&&t| between_s.iter().any(|&s| bad(s, t))),
            );
        }
        if more_s.is_empty() && more_t.is_empty() {
            return Ok(made);
        }
        for (at, more) in [(&mut ss, more_s), (&mut ts, more_t)] {
            at.extend(more);
            at.sort_by(f64::total_cmp);
        }
    }
    Err(Error::Unsupported("B スプラインに直せないほど鋭く曲がる面"))
}

/// 区切りを、それぞれ `parts` に分けたもの。
pub fn finely(stops: &[f64], parts: usize) -> Vec<f64> {
    let inner = stops
        .windows(2)
        .flat_map(|w| (0..parts).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / parts as f64));
    inner.chain(stops.last().copied()).collect()
}
