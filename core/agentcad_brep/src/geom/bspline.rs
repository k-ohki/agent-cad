//! B スプラインの曲線と曲面の式。STEP で受け渡す自由な形は、みなこの形になる。
//!
//! 重みつき（円弧も正確に書ける）を特別扱いしないように、点は (w·x, w·y, w·z, w) の 4 つ組で持つ。重みの無い形は w = 1。

use std::f64::consts::FRAC_PI_2;

use crate::error::{Error, Result};
use crate::math::*;

/// 重みを掛けた点と、重み。
pub type P4 = [f64; 4];

/// これより高い次数は扱わない。
const MOST: usize = 11;

/// 節の列。同じ値が重なる所では、つながり方がゆるくなる。
#[derive(Clone, Debug, PartialEq)]
pub struct Knots {
    pub degree: usize,
    pub at: Vec<f64>,
}

/// ある所で 0 でない基底の値と、1 階・2 階の微分。
type Basis = [[f64; MOST + 1]; 3];

impl Knots {
    /// `count` は点の数。
    pub fn new(degree: usize, at: Vec<f64>, count: usize) -> Result<Knots> {
        let is_sound = (1..=MOST).contains(&degree)
            && count > degree
            && at.len() == count + degree + 1
            && at.windows(2).all(|w| w[0] <= w[1])
            && at[degree] < at[count];
        match is_sound {
            true => Ok(Knots { degree, at }),
            false => Err(Error::Unsupported("この次数か節の並びの B スプライン")),
        }
    }

    /// 式の成り立つ範囲。
    pub fn ends(&self) -> (f64, f64) {
        (self.at[self.degree], self.at[self.at.len() - 1 - self.degree])
    }

    /// 幅のある区間の番号（節の列での、左の端の位置）。
    pub fn spans(&self) -> impl Iterator<Item = usize> + '_ {
        (self.degree..self.at.len() - 1 - self.degree).filter(|&i| self.at[i] < self.at[i + 1])
    }

    /// 区間の境目。両端も入る。
    pub fn stops(&self) -> Vec<f64> {
        self.spans().map(|i| self.at[i]).chain([self.ends().1]).collect()
    }

    /// x の入る区間の番号。
    pub fn span(&self, x: f64) -> usize {
        let last = self.at.len() - 1 - self.degree;
        let i = self.at[..last].partition_point(|&k| k <= x).max(self.degree + 1) - 1;
        // 終わりの端では、幅のある最後の区間
        (self.degree..=i)
            .rev()
            .find(|&i| self.at[i] < self.at[i + 1])
            .unwrap_or(i)
    }

    fn basis(&self, span: usize, x: f64) -> Basis {
        let (p, at) = (self.degree, &self.at);
        let mut out = [[0.0; MOST + 1]; 3];
        // 1 つ低い次数の値から、値か微分を組み立てる
        let gap = |i: usize, d: usize| at[i + d] - at[i];
        let differ = |low: &[f64; MOST + 1], d: usize| {
            let mut out = [0.0; MOST + 1];
            for k in 0..=d {
                let i = span + k - d;
                let left = if k > 0 { low[k - 1] / gap(i, d) } else { 0.0 };
                let right = if k < d { low[k] / gap(i + 1, d) } else { 0.0 };
                out[k] = d as f64 * (left - right);
            }
            out
        };
        let mut n = [0.0; MOST + 1];
        n[0] = 1.0;
        let mut slope = [0.0; MOST + 1];
        for d in 1..=p {
            if d == p {
                out[2] = differ(&slope, d);
                out[1] = differ(&n, d);
            } else {
                slope = differ(&n, d);
            }
            let mut next = [0.0; MOST + 1];
            for k in 0..=d {
                let i = span + k - d;
                let left = if k > 0 {
                    (x - at[i]) * n[k - 1] / gap(i, d)
                } else {
                    0.0
                };
                let right = if k < d {
                    (at[i + d + 1] - x) * n[k] / gap(i + 1, d)
                } else {
                    0.0
                };
                next[k] = left + right;
            }
            n = next;
        }
        if p == 1 {
            out[2] = [0.0; MOST + 1];
        }
        out[0] = n;
        out
    }
}

fn add_to(sum: &mut P4, p: &P4, by: f64) {
    (0..4).for_each(|k| sum[k] += p[k] * by);
}

fn place([x, y, z, _]: P4) -> P3 {
    [x, y, z]
}

/// 空間の曲線。
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub knots: Knots,
    pub points: Vec<P4>,
}

impl Strip {
    pub fn is_weighted(&self) -> bool {
        is_weighted(&self.points)
    }

    /// 重みを掛けたままの点。
    pub fn raw(&self, x: f64) -> P4 {
        let span = self.knots.span(x);
        let basis = self.knots.basis(span, x);
        let mut sum = [0.0; 4];
        let own = &self.points[span - self.knots.degree..=span];
        own.iter().zip(basis[0]).for_each(|(p, w)| add_to(&mut sum, p, w));
        sum
    }

    /// 位置と、1 階・2 階の微分。
    pub fn at(&self, x: f64) -> [P3; 3] {
        self.on(self.knots.span(x), x)
    }

    /// 区間 `span` の式で見たもの（境目では、どちらの側から見るかで微分が変わる）。
    fn on(&self, span: usize, x: f64) -> [P3; 3] {
        let basis = self.knots.basis(span, x);
        let own = &self.points[span - self.knots.degree..=span];
        let [a, b, c] = basis.map(|row| {
            let mut sum = [0.0; 4];
            own.iter().zip(row).for_each(|(p, w)| add_to(&mut sum, p, w));
            sum
        });
        let w = a[3];
        let at = scale(place(a), 1.0 / w);
        let slope = scale(along(place(b), at, -b[3]), 1.0 / w);
        let bend = along(along(place(c), slope, -2.0 * b[3]), at, -c[3]);
        [at, slope, scale(bend, 1.0 / w)]
    }

    /// 3 次以下で重みが無ければ、区間ごとの 3 次ベジェの制御点（3n+1 個）。形は変わらない。
    pub fn cubics(&self) -> Option<Vec<P3>> {
        if self.knots.degree > 3 || self.is_weighted() {
            return None;
        }
        let mut out = vec![self.at(self.knots.ends().0)[0]];
        for i in self.knots.spans() {
            let (a, b) = (self.knots.at[i], self.knots.at[i + 1]);
            let ([_, d, _], [q, e, _]) = (self.on(i, a), self.on(i, b));
            let third = (b - a) / 3.0;
            let p = out[out.len() - 1];
            out.extend([along(p, d, third), along(q, e, -third), q]);
        }
        Some(out)
    }

    /// 3 次ベジェの列から。`starts` はそれぞれの始まり（最後に終わり）。
    pub fn of_cubics(points: &[P3], starts: &[f64]) -> Strip {
        let points = points.iter().map(|&[x, y, z]| [x, y, z, 1.0]).collect();
        let (points, at) = slimmed(points, 1, starts);
        Strip {
            knots: Knots { degree: 3, at },
            points,
        }
    }
}

/// 曲面の 1 点: 位置と、1 階の微分 [s, t]、2 階の微分 [ss, tt, st]。
#[derive(Clone, Copy, Debug)]
pub struct Jet {
    pub at: P3,
    pub slopes: [P3; 2],
    pub bends: [P3; 3],
}

/// 曲面。点は s の向きに 1 行ずつ、行の中は t の順。
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub knots: [Knots; 2],
    pub points: Vec<P4>,
}

/// 角での、曲面の値と微分: [値, s, t, st]。
pub type Corner = [P3; 4];

/// 円: 中心と、そこから円周への直角な 2 本の軸。
pub type Ring = [P3; 3];

/// 単位円の弧の、重みつき 2 次式。写しではなく、ちょうど円になる。節は角度。
///
/// 点は (w·cos, w·sin, w)。90° より広い弧は、いくつかに分ける。
pub fn arc([from, to]: P2) -> (Vec<P3>, Knots) {
    let parts = ((to - from) / FRAC_PI_2 - 1e-9).ceil().max(1.0) as usize;
    let half = (to - from) / (2 * parts) as f64;
    let points = (0..=2 * parts).map(|i| {
        let (sin, cos) = (from + half * i as f64).sin_cos();
        // 角の点は円の外にある。重みは cos(半分の角度) なので、掛けると、ちょうど円の上の値になる
        [cos, sin, if i % 2 == 0 { 1.0 } else { half.cos() }]
    });
    let inner = (1..parts).flat_map(|k| [from + 2.0 * half * k as f64; 2]);
    let at = [from; 3].into_iter().chain(inner).chain([to; 3]).collect();
    (points.collect(), Knots { degree: 2, at })
}

impl Grid {
    pub fn is_weighted(&self) -> bool {
        is_weighted(&self.points)
    }

    /// 1 行の点の数。
    pub fn width(&self) -> usize {
        self.knots[1].at.len() - self.knots[1].degree - 1
    }

    pub fn at(&self, s: f64, t: f64) -> Jet {
        let spans = [self.knots[0].span(s), self.knots[1].span(t)];
        let (n, m) = (self.knots[0].basis(spans[0], s), self.knots[1].basis(spans[1], t));
        let (width, [p, q]) = (self.width(), [0, 1].map(|k| self.knots[k].degree));
        // 値, s, t, ss, tt, st
        const ORDERS: [(usize, usize); 6] = [(0, 0), (1, 0), (0, 1), (2, 0), (0, 2), (1, 1)];
        let mut sums = [[0.0; 4]; 6];
        (0..=p).for_each(|i| {
            let first = (spans[0] - p + i) * width + spans[1] - q;
            let mut row = [[0.0; 4]; 3];
            for (j, point) in self.points[first..=first + q].iter().enumerate() {
                (0..3).for_each(|k| add_to(&mut row[k], point, m[k][j]));
            }
            for (sum, (ds, dt)) in sums.iter_mut().zip(ORDERS) {
                add_to(sum, &row[dt], n[ds][i]);
            }
        });
        let [a, s, t, ss, tt, st] = sums;
        let over = 1.0 / a[3];
        let at = scale(place(a), over);
        let slope = |d: P4| scale(along(place(d), at, -d[3]), over);
        let [ds, dt] = [slope(s), slope(t)];
        let bend = |d: P4, a: (P3, f64), b: (P3, f64)| {
            let rest = along(along(along(place(d), at, -d[3]), a.0, -b.1), b.0, -a.1);
            scale(rest, over)
        };
        let (s, t) = ((ds, s[3]), (dt, t[3]));
        Jet {
            at,
            slopes: [ds, dt],
            bends: [bend(ss, s, s), bend(tt, t, t), bend(st, s, t)],
        }
    }

    /// s と t を入れ替えたもの。
    pub fn turned(&self) -> Grid {
        let width = self.width();
        let column = |j: usize| self.points.iter().skip(j).step_by(width).copied();
        Grid {
            knots: [self.knots[1].clone(), self.knots[0].clone()],
            points: (0..width).flat_map(column).collect(),
        }
    }

    /// s か t（`k` = 0 か 1）が `value` の線。もう片方の向きに進む。
    pub fn thread(&self, k: usize, value: f64) -> Strip {
        let width = self.width();
        let across = |i: usize| -> Vec<P4> {
            match k {
                0 => self.points.iter().skip(i).step_by(width).copied().collect(),
                _ => self.points[i * width..(i + 1) * width].to_vec(),
            }
        };
        let count = if k == 0 { width } else { self.points.len() / width };
        let point = |i: usize| {
            let own = Strip {
                knots: self.knots[k].clone(),
                points: across(i),
            };
            own.raw(value)
        };
        Strip {
            points: (0..count).map(point).collect(),
            knots: self.knots[1 - k].clone(),
        }
    }

    /// s の両端の先へ、端での進み方のまま `over` だけまっすぐ延ばしたもの。元の範囲の形は変わらない。
    ///
    /// 節の列が端で重なっていない（端の点を通るとは限らない）面では `None`。
    pub fn lengthened(&self, over: P2) -> Option<Grid> {
        let (p, width) = (self.knots[0].degree, self.width());
        let at = &self.knots[0].at;
        let n = at.len();
        if at[0] != at[p] || at[n - 1] != at[n - 1 - p] {
            return None;
        }
        let rows: Vec<&[P4]> = self.points.chunks(width).collect();
        // 端の行から、隣の行の反対の向きへ、等しい間隔で `p` 行
        let beyond = |end: &[P4], next: &[P4], by: f64| -> Vec<Vec<P4>> {
            let row = |i: usize| {
                let w = by * i as f64;
                let ahead = |(a, b): (&P4, &P4)| std::array::from_fn(|k| a[k] + (a[k] - b[k]) * w);
                end.iter().zip(next).map(ahead).collect()
            };
            (1..=p).map(row).collect()
        };
        let last = rows.len() - 1;
        let before = beyond(rows[0], rows[1], over[0] / (at[p + 1] - at[0]));
        let after = beyond(rows[last], rows[last - 1], over[1] / (at[n - 1] - at[n - 2 - p]));
        let points = before.into_iter().rev().flatten();
        let points = points
            .chain(self.points.iter().copied())
            .chain(after.into_iter().flatten());
        // 元の端の節は、1 つ減らして中の節になる
        let knots = std::iter::repeat_n(at[0] - over[0], p + 1).chain(at[1..n - 1].iter().copied());
        let knots = knots.chain(std::iter::repeat_n(at[n - 1] + over[1], p + 1));
        Some(Grid {
            knots: [
                Knots {
                    degree: p,
                    at: knots.collect(),
                },
                self.knots[1].clone(),
            ],
            points: points.collect(),
        })
    }

    /// t の向きを逆にしたもの。
    pub fn mirrored(&self) -> Grid {
        let mut out = self.clone();
        let [_, t] = &mut out.knots;
        t.at = t.at.iter().rev().map(|v| -v).collect();
        let width = self.width();
        out.points.chunks_mut(width).for_each(<[P4]>::reverse);
        out
    }

    /// 円を動かした面の、角度 `around` の間。s は動く向き、t は円のまわりの角度。
    ///
    /// `rings` は、動く円の 3 次ベジェの列（3n+1 個）で、`starts` はそれぞれの始まり（最後に終わり）。円の式は中心と軸について 1 次なので、
    /// 重みつきの弧の点に中心と軸の制御点を入れれば、どの断面もちょうどその円になる。
    pub fn of_rings(rings: &[Ring], starts: &[f64], around: P2) -> Grid {
        let (ring, across) = arc(around);
        let point = |[center, x, y]: Ring, [cos, sin, w]: P3| {
            let [a, b, c] = along(along(scale(center, w), x, cos), y, sin);
            [a, b, c, w]
        };
        let points = rings
            .iter()
            .flat_map(|&r| ring.iter().map(move |&on| point(r, on)));
        let (points, at) = slimmed(points.collect(), ring.len(), starts);
        Grid {
            knots: [Knots { degree: 3, at }, across],
            points,
        }
    }

    /// 網の目ごとの双 3 次式をつないだもの。`corner(i, j, [a, b])` は、目 (i, j) の角 (a, b)（0 か 1）での値を、
    /// その目の側から見て答える。
    pub fn patched(ss: &[f64], ts: &[f64], corner: impl Fn(usize, usize, [usize; 2]) -> Corner) -> Grid {
        let (rows, columns) = (3 * (ss.len() - 1) + 1, 3 * (ts.len() - 1) + 1);
        let mut points = vec![[0.0; 4]; rows * columns];
        for i in 0..ss.len() - 1 {
            for j in 0..ts.len() - 1 {
                let third = [(ss[i + 1] - ss[i]) / 3.0, (ts[j + 1] - ts[j]) / 3.0];
                for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let [p, ds, dt, twist] = corner(i, j, [a, b]);
                    for (k, l) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        // 角から内側へ、3 分の 1 ずつ
                        let step = |side: usize, on: usize, d: usize| {
                            on as f64 * third[d] * if side == 0 { 1.0 } else { -1.0 }
                        };
                        let (x, y) = (step(a, k, 0), step(b, l, 1));
                        let [x, y, z] = along(along(along(p, ds, x), dt, y), twist, x * y);
                        let row = 3 * i + if a == 0 { k } else { 3 - k };
                        let column = 3 * j + if b == 0 { l } else { 3 - l };
                        points[row * columns + column] = [x, y, z, 1.0];
                    }
                }
            }
        }
        let (points, s) = slimmed(points, columns, ss);
        let sideways = Grid {
            knots: [
                Knots { degree: 3, at: s },
                Knots {
                    degree: 3,
                    at: vec![0.0; columns + 4],
                },
            ],
            points,
        };
        let mut out = sideways.turned();
        let across = out.width();
        (out.points, out.knots[0].at) = slimmed(out.points, across, ts);
        out.turned()
    }
}

fn is_weighted(points: &[P4]) -> bool {
    points
        .iter()
        .any(|p| (p[3] - points[0][3]).abs() > 1e-12 * points[0][3].abs())
}

/// 3 次式をつないだ列（`width` 点で 1 行）から、なくても形の変わらない、つなぎ目の行を除く。(点, 節の列)
///
/// なめらかにつながる所の節を 2 重で済ませると、受け取る側にも、なめらかなことが伝わる。
fn slimmed(points: Vec<P4>, width: usize, starts: &[f64]) -> (Vec<P4>, Vec<f64>) {
    let rows: Vec<&[P4]> = points.chunks(width).collect();
    let n = starts.len() - 1;
    let (mut out, mut at) = (rows[0].to_vec(), vec![starts[0]; 4]);
    for i in 1..=n {
        let row = 3 * i;
        rows[row - 2..row].iter().for_each(|r| out.extend_from_slice(r));
        if i == n {
            out.extend_from_slice(rows[row]);
            at.extend([starts[n]; 4]);
            break;
        }
        let (a, b) = (starts[i] - starts[i - 1], starts[i + 1] - starts[i]);
        let is_smooth = (0..width).all(|k| {
            let (before, here, after) = (rows[row - 1][k], rows[row][k], rows[row + 1][k]);
            (0..4).all(|c| ((before[c] * b + after[c] * a) / (a + b) - here[c]).abs() < 1e-3 * TOLERANCE)
        });
        if !is_smooth {
            out.extend_from_slice(rows[row]);
        }
        at.extend(std::iter::repeat_n(starts[i], if is_smooth { 2 } else { 3 }));
    }
    (out, at)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    /// 四半円を、重みつき 2 次式 1 つで。
    fn quarter() -> Strip {
        let w = 0.5f64.sqrt();
        let points = vec![[1.0, 0.0, 0.0, 1.0], [w, w, 0.0, w], [0.0, 1.0, 0.0, 1.0]];
        Strip {
            knots: Knots::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], 3).unwrap(),
            points,
        }
    }

    #[test]
    fn a_weighted_curve_is_a_true_arc_and_its_slopes_match_differences() {
        let arc = quarter();
        const H: f64 = 1e-5;
        for k in 1..10 {
            let x = f64::from(k) / 10.0;
            let [p, d, dd] = arc.at(x);
            assert!((norm(p) - 1.0).abs() < 1e-14 && dot(p, d).abs() < 1e-14);
            let ([a, ..], [b, ..]) = (arc.at(x - H), arc.at(x + H));
            assert!(distance(scale(sub(b, a), 0.5 / H), d) < 1e-8);
            let second = scale(sub(add(a, b), scale(p, 2.0)), 1.0 / (H * H));
            assert!(distance(second, dd) < 1e-4);
        }
    }

    #[test]
    fn grid_slopes_match_differences() {
        // 四半円を、曲がった線に沿って動かしながら広げる
        let arc = quarter();
        let rows = [[1.0, 0.0], [1.5, 1.0], [1.2, 2.0], [2.0, 4.0]];
        let points = rows.iter().flat_map(|&[r, z]| {
            arc.points
                .iter()
                .map(move |&[x, y, _, w]| [r * x, r * y, z * w, w])
                .collect::<Vec<_>>()
        });
        let s = Knots::new(2, vec![0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0], 4).unwrap();
        let grid = Grid {
            knots: [s, arc.knots.clone()],
            points: points.collect(),
        };
        const H: f64 = 1e-5;
        for grid in [grid.clone(), grid.turned(), grid.mirrored().mirrored()] {
            for (s, t) in [(0.2, 0.3), (0.7, 0.9)] {
                let j = grid.at(s, t);
                let d = |a: Jet, b: Jet, of: fn(Jet) -> P3| scale(sub(of(b), of(a)), 0.5 / H);
                let (s0, s1) = (grid.at(s - H, t), grid.at(s + H, t));
                let (t0, t1) = (grid.at(s, t - H), grid.at(s, t + H));
                let pairs = [
                    (j.slopes[0], d(s0, s1, |j| j.at)),
                    (j.slopes[1], d(t0, t1, |j| j.at)),
                    (j.bends[0], d(s0, s1, |j| j.slopes[0])),
                    (j.bends[1], d(t0, t1, |j| j.slopes[1])),
                    (j.bends[2], d(t0, t1, |j| j.slopes[0])),
                ];
                pairs
                    .into_iter()
                    .for_each(|(a, b)| assert!(distance(a, b) < 1e-7, "{a:?} {b:?}"));
            }
        }
    }

    #[test]
    fn arcs_of_any_width_are_true_circles() {
        for around in [[0.2, 0.5], [-1.4, 1.5], [0.0, TAU], [1.0, 6.0]] {
            let (points, knots) = arc(around);
            let count = points.len();
            let strip = Strip {
                knots: Knots::new(2, knots.at, count).unwrap(),
                points: points.into_iter().map(|[x, y, w]| [x, y, 0.0, w]).collect(),
            };
            for stop in strip.knots.stops() {
                assert!(distance(strip.at(stop)[0], [stop.cos(), stop.sin(), 0.0]) < 1e-14);
            }
            for k in 0..=20 {
                let t = around[0] + (around[1] - around[0]) * f64::from(k) / 20.0;
                assert!((norm(strip.at(t)[0]) - 1.0).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn smooth_joints_need_no_point_of_their_own() {
        // 1 本の 3 次式を 2 つに分けたもの → 節は 2 重で済む
        let f = |x: f64| [x, x * x, x * x * x];
        let d = |x: f64| [1.0, 2.0 * x, 3.0 * x * x];
        let starts = [0.0, 0.3, 1.0];
        let mut points = vec![f(0.0)];
        for w in starts.windows(2) {
            let third = (w[1] - w[0]) / 3.0;
            points.extend([
                along(f(w[0]), d(w[0]), third),
                along(f(w[1]), d(w[1]), -third),
                f(w[1]),
            ]);
        }
        let strip = Strip::of_cubics(&points, &starts);
        assert_eq!(strip.points.len(), 6);
        assert!((0..=20).all(|k| distance(strip.at(f64::from(k) / 20.0)[0], f(f64::from(k) / 20.0)) < 1e-14));
        assert!(strip
            .cubics()
            .unwrap()
            .iter()
            .zip(&points)
            .all(|(a, b)| distance(*a, *b) < 1e-14));

        let corner = |i: usize, j: usize, [a, b]: [usize; 2]| {
            let (s, t) = (starts[i + a], starts[j + b]);
            [
                [s, t, s * s * t],
                [1.0, 0.0, 2.0 * s * t],
                [0.0, 1.0, s * s],
                [0.0, 0.0, 2.0 * s],
            ]
        };
        let grid = Grid::patched(&starts, &starts, corner);
        assert_eq!((grid.points.len(), grid.width()), (36, 6));
        let j = grid.at(0.5, 0.8);
        assert!(distance(j.at, [0.5, 0.8, 0.2]) < 1e-14 && distance(j.slopes[0], [1.0, 0.0, 0.8]) < 1e-13);
    }
}
