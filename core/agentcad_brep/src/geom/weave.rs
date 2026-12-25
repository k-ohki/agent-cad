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

/// ある高さの切り口の 1 点。
#[derive(Clone, Copy, Debug, Default)]
pub struct Jets {
    pub at: P2,
    /// x についての 1 階・2 階の微分
    pub along: P2,
    pub bend: P2,
    /// 位置と `along` の、z についての変わり方
    pub rise: P2,
    pub twist: P2,
    /// `rise` と `twist` の、z についての変わり方
    pub lift: P2,
    pub curl: P2,
}

impl Weave {
    /// `curves` は断面ごとの曲線、`joints` は、どれかの曲線の式が切り替わる x（両端も含み、増える順）。
    pub fn new(across: &Across, curves: &[impl Fn(f64) -> P2], joints: Vec<f64>) -> Weave {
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
        let (mut rise, mut lift) = (at, at);
        for j in 0..4 {
            for i in 0..2 {
                let [a, b, c, d] = [0, 1, 2, 3].map(|power| patch[power][j][i]);
                let slope = b + s * (2.0 * c + s * 3.0 * d);
                (rise[j][i], lift[j][i]) = level.by_height(slope, 2.0 * c + s * 6.0 * d);
                at[j][i] = a + s * (b + s * (c + s * d)) + rise[j][i] * level.over;
            }
        }
        let value = |c: &[P2; 4]| [0, 1].map(|i| c[0][i] + t * (c[1][i] + t * (c[2][i] + t * c[3][i])));
        let slope = |c: &[P2; 4]| [0, 1].map(|i| (c[1][i] + t * (2.0 * c[2][i] + t * 3.0 * c[3][i])) / width);
        let bend = [0, 1].map(|i| (2.0 * at[2][i] + t * 6.0 * at[3][i]) / (width * width));
        Jets {
            at: value(&at),
            along: slope(&at),
            bend,
            rise: value(&rise),
            twist: slope(&rise),
            lift: value(&lift),
            curl: slope(&lift),
        }
    }
}
