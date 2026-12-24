//! ロフトの面を、先に混ぜておいた式。
//!
//! 面は `Σ wᵢ(z)·Cᵢ(x)`。割合も断面の曲線も区間ごとに 3 次式なので、断面をまたぐ区間と、曲線に沿った列とで分けた目の中では、
//! 面そのものが (s, t) の双 3 次式 1 つになる。1 点を調べる手間が、断面の数によらなくなる。

use super::across::{through_four, Across, Level};
use crate::math::*;

/// 係数。[s のべき][t のべき]
type Patch = [[P2; 4]; 4];

#[derive(Debug)]
pub struct Weave {
    /// 列の境目の x（0〜1）
    joints: Vec<f64>,
    /// 区間ごとに、列の順
    patches: Vec<Patch>,
}

/// ある高さの切り口の 1 点: 位置と、x についての 1 階・2 階の微分。続けて、位置と 1 階の微分の、z についての変わり方。
pub type Jets = [P2; 5];

impl Weave {
    /// `curves` は断面ごとの曲線、`joints` は、どれかの曲線の式が切り替わる x（両端も含む）。
    pub fn new(across: &Across, curves: &[impl Fn(f64) -> P2], mut joints: Vec<f64>) -> Weave {
        joints.sort_by(f64::total_cmp);
        joints.dedup_by(|b, a| *b - *a < 1e-12);
        // [断面][列] の、t についての係数
        let cubic = |curve: &dyn Fn(f64) -> P2, w: &[f64]| -> [P2; 4] {
            let at = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(|t| curve(w[0] + (w[1] - w[0]) * t));
            let [u, v] = [0, 1].map(|k| through_four(at.map(|p| p[k])));
            std::array::from_fn(|j| [u[j], v[j]])
        };
        let rows: Vec<Vec<[P2; 4]>> = curves
            .iter()
            .map(|c| joints.windows(2).map(|w| cubic(c, w)).collect())
            .collect();
        let mut patches = Vec::new();
        for weights in across.weights() {
            for column in 0..joints.len() - 1 {
                let mut patch = [[[0.0; 2]; 4]; 4];
                for (weight, row) in weights.iter().zip(&rows) {
                    for (line, w) in patch.iter_mut().zip(weight) {
                        for (sum, c) in line.iter_mut().zip(row[column]) {
                            *sum = along2(*sum, c, *w);
                        }
                    }
                }
                patches.push(patch);
            }
        }
        Weave { joints, patches }
    }

    pub fn jets(&self, x: f64, level: &Level) -> Jets {
        let columns = self.joints.len() - 1;
        let k = self.joints.partition_point(|&a| a <= x).clamp(1, columns) - 1;
        let width = self.joints[k + 1] - self.joints[k];
        let t = (x - self.joints[k]) / width;
        let patch = &self.patches[level.span * columns + k];
        let s = level.s;
        // s について先にまとめると、t の 3 次式が残る
        let mut at: [P2; 4] = [[0.0; 2]; 4];
        let mut rise = at;
        for j in 0..4 {
            for i in 0..2 {
                let [a, b, c, d] = [0, 1, 2, 3].map(|power| patch[power][j][i]);
                rise[j][i] = (b + s * (2.0 * c + s * 3.0 * d)) / level.rise;
                at[j][i] = a + s * (b + s * (c + s * d)) + rise[j][i] * level.over;
            }
        }
        let value = |c: &[P2; 4]| [0, 1].map(|i| c[0][i] + t * (c[1][i] + t * (c[2][i] + t * c[3][i])));
        let slope = |c: &[P2; 4]| [0, 1].map(|i| (c[1][i] + t * (2.0 * c[2][i] + t * 3.0 * c[3][i])) / width);
        let bend = [0, 1].map(|i| (2.0 * at[2][i] + t * 6.0 * at[3][i]) / (width * width));
        [value(&at), slope(&at), bend, value(&rise), slope(&rise)]
    }
}
