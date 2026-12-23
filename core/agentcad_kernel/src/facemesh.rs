//! 面ごとの三角形メッシュ。

use crate::faces::DisjointSets;
use crate::vec3::{add, cross, norm, scale, sub, P3};

/// 1 枚の面のメッシュ。三角形は外向きに反時計回り。
pub struct FaceMesh {
    pub pos: Vec<P3>,
    pub tri: Vec<[usize; 3]>,
}

impl FaceMesh {
    /// 立体のメッシュから、面 `face`（三角形 `tri`）の分を取り出す。`tol` より近い頂点をまとめ、潰れた三角形と
    /// 使われない頂点を除く。頂点の順は元のメッシュと同じ。
    pub fn cut_out(positions: &[P3], tri: &[[usize; 3]], tol: f64) -> FaceMesh {
        let used = sorted(tri.iter().flatten().copied());
        let pos: Vec<P3> = used.iter().map(|&i| positions[i]).collect();
        let mut clusters = near_points(&pos, tol);
        let local = |i: usize| used.binary_search(&i).unwrap_or(0); // used は tri の頂点すべてを含む
        let tri: Vec<[usize; 3]> = tri
            .iter()
            .map(|t| t.map(|i| clusters.root(local(i))))
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect();
        let kept = sorted(tri.iter().flatten().copied());
        FaceMesh {
            pos: kept.iter().map(|&i| pos[i]).collect(),
            tri: tri
                .iter()
                .map(|t| t.map(|i| kept.binary_search(&i).unwrap_or(0)))
                .collect(),
        }
    }

    /// 面の内部の点（面積の大きい三角形の重心。最大 7 個）。
    pub fn samples(&self) -> Vec<P3> {
        let mut triangles: Vec<(f64, P3)> = self
            .tri
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.pos[i]);
                let area = norm(cross(sub(b, a), sub(c, a)));
                (area, scale(add(add(a, b), c), 1.0 / 3.0))
            })
            .collect();
        triangles.sort_by(|a, b| b.0.total_cmp(&a.0));
        triangles.iter().take(7).map(|t| t.1).collect()
    }
}

fn sorted(items: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut out: Vec<usize> = items.collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// `tol` 以内の点どうしをつないだまとまり。代表はいちばん番号の小さい点。
fn near_points(points: &[P3], tol: f64) -> DisjointSets {
    // 近い点は、どの向きに測っても近い。座標軸に沿った向きだと同じ値の点が並ぶので、斜めの向きに並べる
    let slant = |p: P3| 0.531 * p[0] + 0.619 * p[1] + 0.578 * p[2];
    let mut order: Vec<(f64, usize)> = points.iter().enumerate().map(|(i, &p)| (slant(p), i)).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut sets = DisjointSets::new(points.len());
    for (k, &(height, i)) in order.iter().enumerate() {
        for &(_, j) in order[k + 1..]
            .iter()
            .take_while(|next| next.0 - height <= 2.0 * tol)
        {
            if norm(sub(points[i], points[j])) <= tol {
                sets.join(i, j);
            }
        }
    }
    sets
}
