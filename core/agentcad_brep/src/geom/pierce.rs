//! 直線が、網を張った曲面（[`super::Lofted`]・[`super::Nurbs`]）を貫く所。
//!
//! 線の向きから見ると、線は原点の 1 点、面は平面への写像になる。原点に来る (s, t) を探す。網の目を、面が原点に掛からないと
//! 言えるまで割っていき、割った目ごとにニュートン法で仕上げる。目の中で写像が 1 対 1 と言えれば、見つけた 1 つで終わる。
//! だから、線が面をかすめて近い 2 点を通るときも、両方が見つかる。
//!
//! 線が面に沿って走ると、解は点ではなく線に並ぶ。連立方程式の片方が消えるので、確かなほうの式だけで近い解へ寄せてから、
//! 前後も面の上にあるかを見る。

use super::bspline::Jet;
use crate::math::*;

/// 曲面の側から渡すもの。
pub struct Net<'a> {
    /// 網の線の s と t（増える順）
    pub lines: [&'a [f64]; 2],
    /// s ごとの、網の点
    pub points: &'a [Vec<P3>],
    /// 網の目の中で、面が網の点の囲む形から出る長さの上限
    pub bulge: f64,
    pub jet: &'a dyn Fn(P2) -> Jet,
    pub height: &'a dyn Fn(P3) -> f64,
}

/// (s, t) の四角。角は [s の小さい側・大きい側][t の小さい側・大きい側] の、線の向きから見た位置。
struct Cell {
    from: P2,
    size: P2,
    corners: [[P2; 2]; 2],
    bulge: f64,
}

/// 目を割る回数の上限。面と線の近さが、許容誤差よりずっと細かい所まで分かる。
const DEPTH: u32 = 12;

/// 線が面を貫くとみなす、残りの長さ。
const CLOSE: f64 = 1e-3 * TOLERANCE;

impl Net<'_> {
    /// 直線が通る (s, t)。面に沿って走る所があれば `None`。
    pub fn pierced(&self, origin: P3, direction: P3) -> Option<Vec<P2>> {
        let e = sideways(direction);
        let axes = [e, cross(direction, e)];
        let flat = |p: P3| axes.map(|a| dot(sub(p, origin), a));
        let rows: Vec<Vec<P2>> = self
            .points
            .iter()
            .map(|row| row.iter().map(|&p| flat(p)).collect())
            .collect();
        let [ss, ts] = self.lines;
        let mut out: Vec<P2> = Vec::new();
        for (i, w) in rows.windows(2).enumerate() {
            for j in 0..ts.len() - 1 {
                let whole = Cell {
                    from: [ss[i], ts[j]],
                    size: [ss[i + 1] - ss[i], ts[j + 1] - ts[j]],
                    corners: [[w[0][j], w[0][j + 1]], [w[1][j], w[1][j + 1]]],
                    bulge: self.bulge,
                };
                // 許容誤差の中で面に沿う線も、見つけられるように
                if whole.misses(TOLERANCE) {
                    continue;
                }
                let size = whole.size;
                let mut left = vec![(whole, 0)];
                while let Some((cell, depth)) = left.pop() {
                    let found = self.home_in(&cell, &flat, axes);
                    if found.is_some_and(|(at, _)| self.runs_along(origin, direction, at, size)) {
                        return None;
                    }
                    if let Some((at, _)) = found.filter(|f| f.1 < CLOSE) {
                        let p = (self.jet)(at).at;
                        if !out.iter().any(|&q| distance((self.jet)(q).at, p) < TOLERANCE) {
                            out.push(at);
                        }
                        if cell.is_one_to_one() {
                            continue;
                        }
                    }
                    if depth < DEPTH {
                        let parts = cell.quarters(|at| flat((self.jet)(at).at));
                        left.extend(
                            parts
                                .into_iter()
                                .filter(|c| !c.misses(0.0))
                                .map(|c| (c, depth + 1)),
                        );
                    }
                }
            }
        }
        Some(out)
    }

    /// 目の真ん中から、原点に来る (s, t) へ寄せる。答えは (s, t) と、原点までの残り。許容誤差の中まで近づく所が目の中に無ければ `None`。
    fn home_in(&self, cell: &Cell, flat: &dyn Fn(P3) -> P2, axes: [P3; 2]) -> Option<(P2, f64)> {
        // 1 つの目の中のことなので、遠くへ出たら戻らない
        const REACH: f64 = 2.0;
        let mut at = [0.5; 2];
        let place = |at: P2| [0, 1].map(|k| cell.from[k] + at[k] * cell.size[k]);
        for _ in 0..30 {
            let jet = (self.jet)(place(at));
            let slopes = [0, 1].map(|k| axes.map(|a| dot(jet.slopes[k], a) * cell.size[k]));
            let off = flat(jet.at);
            let step = step(off, slopes);
            at = [0, 1].map(|k| at[k] + step[k]);
            if at.iter().any(|v| (v - 0.5).abs() > REACH) {
                return None;
            }
            if norm2(step) < 1e-9 {
                break;
            }
        }
        let is_inside = at.iter().all(|v| (-0.01..=1.01).contains(v));
        let rest = norm2(flat((self.jet)(place(at)).at));
        (is_inside && rest < TOLERANCE).then(|| (place(at), rest))
    }

    /// 直線が、面の上の点 `at` の前後、網の目 1 つ分ほどの間、面に乗っているか。
    fn runs_along(&self, origin: P3, direction: P3, at: P2, size: P2) -> bool {
        let jet = (self.jet)(at);
        let normal = unit(cross(jet.slopes[0], jet.slopes[1]));
        if dot(normal, direction).abs() > 1e-3 {
            return false;
        }
        let middle = dot(sub(jet.at, origin), direction);
        let length = norm(jet.slopes[0]) * size[0] + norm(jet.slopes[1]) * size[1];
        [-0.3, -0.1, 0.2]
            .iter()
            .all(|w| (self.height)(along(origin, direction, middle + w * length)).abs() < TOLERANCE)
    }
}

/// `off` を 0 に近づける、ニュートン法の 1 歩。`slopes` は (s, t) が目 1 つ分進んだときの動きで、答えも目の大きさを 1 とする。
///
/// 動きにくい向きへ目より遠くまで動くことになるときは、線が面に沿っているので、動きやすい向きだけを合わせる。
fn step(off: P2, [a, b]: [P2; 2]) -> P2 {
    // 動きの大きい向きと小さい向き（J·Jᵀ の固有ベクトル）
    let (p, q, r) = (
        a[0] * a[0] + b[0] * b[0],
        a[1] * a[1] + b[1] * b[1],
        a[0] * a[1] + b[0] * b[1],
    );
    let (sin, cos) = (0.5 * (2.0 * r).atan2(p - q)).sin_cos();
    let part = |u: P2| {
        let pull = [dot2(a, u), dot2(b, u)];
        let size = dot2(pull, pull);
        (size > 0.0).then(|| pull.map(|v| -v * dot2(off, u) / size))
    };
    let strong = part([cos, sin]).unwrap_or([0.0; 2]);
    let weak = part([-sin, cos]).filter(|&w| norm2(w) <= 1.0);
    along2(strong, weak.unwrap_or([0.0; 2]), 1.0)
}

impl Cell {
    /// 原点が、この目の面に掛かっていないと言えるか。
    fn misses(&self, slack: f64) -> bool {
        let reach = self.bulge + slack;
        let [[a, b], [c, d]] = self.corners;
        let all = [a, b, c, d];
        let is_apart = |axis: P2| {
            let own = all.map(|p| dot2(p, axis));
            let least = own.into_iter().fold(f64::INFINITY, f64::min);
            let most = own.into_iter().fold(f64::NEG_INFINITY, f64::max);
            least > reach || most < -reach
        };
        if is_apart([1.0, 0.0]) || is_apart([0.0, 1.0]) {
            return true;
        }
        // 横から見た目は細長い。その長い向きに直角にも比べる
        [[a, d], [b, c], [a, b], [a, c]].into_iter().any(|[p, q]| {
            let along = sub2(q, p);
            let size = norm2(along);
            size > 0.0 && is_apart([-along[1] / size, along[0] / size])
        })
    }

    /// 違う (s, t) が、線の向きから見て同じ所に来ることは無いと言えるか。
    fn is_one_to_one(&self) -> bool {
        let [[a, b], [c, d]] = self.corners;
        let up = sub2(along2(c, d, 1.0), along2(a, b, 1.0)).map(|v| v / 2.0);
        let side = sub2(along2(b, d, 1.0), along2(a, c, 1.0)).map(|v| v / 2.0);
        // 目の中で傾きの変わる量は、ふくらみの 8 倍まで（ふくらみは、2 階の微分の 1/8）。いちばん縮む向きの伸びが、それより
        // 大きければよい。その伸びは、面積の比を、全体の伸びで割った値より小さくはならない
        let area = cross2(up, side).abs();
        area > 8.0 * self.bulge * up.iter().chain(&side).map(|v| v * v).sum::<f64>().sqrt()
    }

    /// 4 つに割る。ふくらみは、大きさの 2 乗に比べて減る。
    fn quarters(&self, at: impl Fn(P2) -> P2) -> [Cell; 4] {
        let [[a, b], [c, d]] = self.corners;
        let half = self.size.map(|v| v / 2.0);
        let on = |s: f64, t: f64| at([self.from[0] + s * half[0], self.from[1] + t * half[1]]);
        let (ab, ac, m, bd, cd) = (
            on(0.0, 1.0),
            on(1.0, 0.0),
            on(1.0, 1.0),
            on(1.0, 2.0),
            on(2.0, 1.0),
        );
        let part = |s: f64, t: f64, corners: [[P2; 2]; 2]| Cell {
            from: [self.from[0] + s * half[0], self.from[1] + t * half[1]],
            size: half,
            corners,
            bulge: self.bulge / 4.0,
        };
        [
            part(0.0, 0.0, [[a, ab], [ac, m]]),
            part(0.0, 1.0, [[ab, b], [m, bd]]),
            part(1.0, 0.0, [[ac, m], [c, cd]]),
            part(1.0, 1.0, [[m, bd], [cd, d]]),
        ]
    }
}
