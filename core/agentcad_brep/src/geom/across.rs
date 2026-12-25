//! ロフトの断面を混ぜる割合。高さ z での切り口は、断面の曲線を割合 wᵢ(z) で足したものになる。
//!
//! 割合は、全部の断面を通る 3 次の B スプライン（断面が 3 つなら 2 次、2 つなら直線）から決まる。どの断面の高さでも、その断面の
//! 割合だけが 1 で、ほかは 0。割合の合計は、いつも 1。

use crate::math::*;

/// 3 次式の係数（低いほうから）。
pub type Cubic = [f64; 4];

fn value([a, b, c, d]: Cubic, s: f64) -> f64 {
    a + s * (b + s * (c + s * d))
}

fn slope([_, b, c, d]: Cubic, s: f64) -> f64 {
    b + s * (2.0 * c + s * 3.0 * d)
}

fn bend([_, _, c, d]: Cubic, s: f64) -> f64 {
    2.0 * c + s * 6.0 * d
}

/// 節で分けた区間ごとに、割合と高さを、区間の中の位置 s（0〜1）の 3 次式で持つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Across {
    /// 区間の境目の高さ
    levels: Vec<f64>,
    /// [区間][断面]
    weights: Vec<Vec<Cubic>>,
    heights: Vec<Cubic>,
}

/// 高さ z のある所: 区間の番号と、その中の位置。
#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub span: usize,
    pub s: f64,
    /// s が 1 増えたときの、高さの増え方と、その変わり方
    pub rise: f64,
    pub bend: f64,
    /// 端の先へ出た長さ（中では 0）
    pub over: f64,
}

/// ある高さでの、断面ごとの割合と、その高さについての 1 階・2 階の微分。
pub type Shares = Vec<(f64, f64, f64)>;

impl Level {
    /// s についての 1 階・2 階の微分を、高さについての微分に直したもの。端の先は、まっすぐ続く。
    pub fn by_height(&self, slope: f64, bend: f64) -> (f64, f64) {
        let pace = slope / self.rise;
        match self.over == 0.0 {
            true => (pace, (bend - pace * self.bend) / (self.rise * self.rise)),
            false => (pace, 0.0),
        }
    }
}

impl Across {
    /// `heights` は断面の高さ（増える順）、`steps` は隣の断面までの道のり。
    ///
    /// 道のりで決めると、広がり方の急な所でも行き過ぎないが、高さが途中で戻ることがある。戻るときは、高さの差で決める。
    pub fn new(heights: &[f64], steps: &[f64]) -> Across {
        let gaps: Vec<f64> = heights.windows(2).map(|w| w[1] - w[0]).collect();
        let by_steps = Across::through(heights, steps);
        match by_steps.is_rising() {
            true => by_steps,
            false => Across::through(heights, &gaps),
        }
    }

    fn through(heights: &[f64], steps: &[f64]) -> Across {
        let n = heights.len();
        let degree = (n - 1).min(3);
        let whole: f64 = steps.iter().sum();
        let mut at = vec![0.0];
        steps.iter().for_each(|s| at.push(at[at.len() - 1] + s / whole));
        at[n - 1] = 1.0;
        // 節は、続く断面の位置の平均に置く
        let mut knots = vec![0.0; degree + 1];
        knots.extend((1..n - degree).map(|j| at[j..j + degree].iter().sum::<f64>() / degree as f64));
        knots.extend(vec![1.0; degree + 1]);
        let span_of = |t: f64| knots[degree..n].partition_point(|&k| k <= t).max(1) + degree - 1;
        let rows = at
            .iter()
            .map(|&t| basis(&knots, degree, span_of(t), t, n))
            .collect();
        let shares = inverse(rows);
        let mut out = Across {
            levels: vec![heights[0]],
            weights: vec![],
            heights: vec![],
        };
        for span in degree..n {
            let (from, to) = (knots[span], knots[span + 1]);
            let on = |s: f64| basis(&knots, degree, span, from + (to - from) * s, n);
            let samples = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(on);
            let weight = |i: usize| {
                let mixed = |b: &Vec<f64>| (0..n).map(|j| b[j] * shares[j][i]).sum::<f64>();
                through_four([0, 1, 2, 3].map(|k| mixed(&samples[k])))
            };
            let weights: Vec<Cubic> = (0..n).map(weight).collect();
            let height: Cubic =
                std::array::from_fn(|k| weights.iter().zip(heights).map(|(w, h)| w[k] * h).sum());
            out.levels.push(value(height, 1.0));
            out.weights.push(weights);
            out.heights.push(height);
        }
        out.levels[n - degree] = heights[n - 1];
        out
    }

    /// 高さが戻らずに増え続けるか。
    fn is_rising(&self) -> bool {
        const PARTS: u32 = 16;
        let mean = (self.levels[self.levels.len() - 1] - self.levels[0]) / self.heights.len() as f64;
        self.heights
            .iter()
            .all(|&h| (0..=PARTS).all(|k| slope(h, f64::from(k) / f64::from(PARTS)) > 1e-3 * mean))
    }

    /// 区間の境目の高さ。両端は、最初と最後の断面。
    pub fn levels(&self) -> &[f64] {
        &self.levels
    }

    pub fn ends(&self) -> [f64; 2] {
        [self.levels[0], self.levels[self.levels.len() - 1]]
    }

    /// [区間][断面] の割合の 3 次式。
    pub fn weights(&self) -> &[Vec<Cubic>] {
        &self.weights
    }

    /// 高さ z での割合。
    pub fn at(&self, z: f64) -> Shares {
        self.shares(&self.level(z))
    }

    /// 区間の始まりを、どこでもなめらかに進む物差しで測ったもの（最後に終わり）。高さは、この物差しの 3 次式を折れずにつないだものになる。
    pub fn even_starts(&self) -> Vec<f64> {
        let mut out = vec![0.0, 1.0];
        for w in self.heights.windows(2) {
            let last = out[out.len() - 1] - out[out.len() - 2];
            out.push(out[out.len() - 1] + last * slope(w[1], 0.0) / slope(w[0], 1.0));
        }
        out
    }

    /// 区間の中の位置 s の所。
    pub fn within(&self, span: usize, s: f64) -> (f64, Level) {
        let height = self.heights[span];
        let rise = slope(height, s);
        (
            value(height, s),
            Level {
                span,
                s,
                rise,
                bend: bend(height, s),
                over: 0.0,
            },
        )
    }

    /// 端の先は、端での変わり方のまま続くものとする。
    pub fn shares(&self, level: &Level) -> Shares {
        let share = |&w: &Cubic| {
            let (pace, bend) = level.by_height(slope(w, level.s), bend(w, level.s));
            (value(w, level.s) + pace * level.over, pace, bend)
        };
        self.weights[level.span].iter().map(share).collect()
    }

    pub fn level(&self, z: f64) -> Level {
        let [low, high] = self.ends();
        let inner = z.clamp(low, high);
        let i = self
            .levels
            .partition_point(|&l| l <= inner)
            .clamp(1, self.heights.len())
            - 1;
        let height = self.heights[i];
        let (mut lo, mut hi) = (0.0, 1.0);
        let mut s = ((inner - self.levels[i]) / (self.levels[i + 1] - self.levels[i])).clamp(0.0, 1.0);
        for _ in 0..60 {
            let off = value(height, s) - inner;
            if off > 0.0 {
                hi = s;
            } else {
                lo = s;
            }
            let next = s - off / slope(height, s);
            let next = if (lo..=hi).contains(&next) {
                next
            } else {
                (lo + hi) / 2.0
            };
            let step = (next - s).abs();
            s = next;
            if step < 1e-15 {
                break;
            }
        }
        Level {
            span: i,
            s,
            rise: slope(height, s),
            bend: bend(height, s),
            over: z - inner,
        }
    }

    /// 最初の断面から高さ z まで `f` を積分する。`f` には、断面の番号から (割合, その変わり方) を引く関数と、(高さ, その変わり方) を
    /// 渡す（変わり方は、どれも積分の変数についての微分）。
    pub fn integral(&self, z: f64, f: impl Fn(&dyn Fn(usize) -> (f64, f64), (f64, f64)) -> f64) -> f64 {
        let mut total = 0.0;
        let last = self.heights.len() - 1;
        for (i, (weights, &height)) in self.weights.iter().zip(&self.heights).enumerate() {
            let (from, to) = (self.levels[i], self.levels[i + 1]);
            if z <= from && i > 0 {
                break;
            }
            let end = match () {
                // 端の先は、端での変わり方のまま続く
                () if i == last && z >= to => 1.0 + (z - to) / slope(height, 1.0),
                () if i == 0 && z <= from => (z - from) / slope(height, 0.0),
                () if z >= to => 1.0,
                () => bisect(|s| value(height, s) - z, 0.0, 1.0, true),
            };
            let both = |c: Cubic, s: f64| (value(c, s), slope(c, s));
            total += gauss((0.0, end), |s| f(&|k| both(weights[k], s), both(height, s)));
        }
        total
    }
}

/// 区間 `span` での、B スプラインの基底の値（全部で n 個）。
fn basis(knots: &[f64], degree: usize, span: usize, t: f64, n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n];
    out[span] = 1.0;
    for d in 1..=degree {
        for j in span - d..=span {
            // 次数の 1 つ低い、隣り合う 2 つの基底から作る（区間の外の基底は 0 のまま）
            let rising = match j > span - d {
                true => (t - knots[j]) / (knots[j + d] - knots[j]) * out[j],
                false => 0.0,
            };
            let falling = match j < span {
                true => (knots[j + d + 1] - t) / (knots[j + d + 1] - knots[j + 1]) * out[j + 1],
                false => 0.0,
            };
            out[j] = rising + falling;
        }
    }
    out
}

/// 0, 1/3, 2/3, 1 での値を通る 3 次式。
pub fn through_four([a, b, c, d]: [f64; 4]) -> Cubic {
    [
        a,
        -5.5 * a + 9.0 * b - 4.5 * c + d,
        9.0 * a - 22.5 * b + 18.0 * c - 4.5 * d,
        -4.5 * a + 13.5 * b - 13.5 * c + 4.5 * d,
    ]
}

/// 逆行列（枢軸を選ぶ掃き出し法）。
fn inverse(mut rows: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = rows.len();
    let unit = |i: usize| (0..n).map(move |j| f64::from(u8::from(i == j)));
    rows.iter_mut().enumerate().for_each(|(i, r)| r.extend(unit(i)));
    for k in 0..n {
        let most = (k..n).max_by(|&a, &b| rows[a][k].abs().total_cmp(&rows[b][k].abs()));
        rows.swap(k, most.unwrap_or(k));
        let pivot = rows[k][k];
        rows[k].iter_mut().for_each(|v| *v /= pivot);
        let own = rows[k].clone();
        for (i, row) in rows.iter_mut().enumerate().filter(|(i, _)| *i != k) {
            debug_assert!(i < n);
            let by = row[k];
            row.iter_mut().zip(&own).for_each(|(v, o)| *v -= by * o);
        }
    }
    rows.into_iter().map(|r| r[n..].to_vec()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// どの断面の高さでも、その断面だけの割合が 1。途中でも合計は 1 で、割合で混ぜた高さは元の高さに戻る。
    #[test]
    fn shares_pick_each_section_and_always_add_up() {
        for n in 2..9 {
            let heights: Vec<f64> = (0..n).map(|i| (i * i + i) as f64 * 0.7 - 3.0).collect();
            let steps: Vec<f64> = (1..n)
                .map(|i| 1.0 + (i as f64 * 1.7).sin().abs() * 2.0 + i as f64)
                .collect();
            let across = Across::new(&heights, &steps);
            for (i, &z) in heights.iter().enumerate() {
                for (j, (w, ..)) in across.at(z).into_iter().enumerate() {
                    assert!((w - f64::from(u8::from(i == j))).abs() < 1e-9, "{n} {i} {j} {w}");
                }
            }
            for k in 0..=50 {
                let [low, high] = across.ends();
                let z = low + (high - low) * f64::from(k) / 50.0;
                let shares = across.at(z);
                let sum = |f: &dyn Fn(usize) -> f64| (0..n).map(f).sum::<f64>();
                assert!((sum(&|i| shares[i].0) - 1.0).abs() < 1e-12);
                assert!((sum(&|i| shares[i].0 * heights[i]) - z).abs() < 1e-11);
                assert!((sum(&|i| shares[i].1 * heights[i]) - 1.0).abs() < 1e-9);
                // 高さの積分は、式で書ける
                let half = across.integral(z, |_, (h, dh)| h * dh);
                assert!(
                    (half - (z * z - low * low) / 2.0).abs() < 1e-9 * (1.0 + z * z),
                    "{n} {z}"
                );
            }
        }
    }
}
