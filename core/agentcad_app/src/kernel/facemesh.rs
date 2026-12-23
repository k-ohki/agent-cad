//! 面の三角形メッシュと、そこから分かること（平面の当てはめ・面どうしの隣接）。

use std::collections::{BTreeMap, HashMap};

use crate::geom::{add, along, bounds, cross, distance, dot, norm, scale, sub, Plane, P3};

/// 1 枚の面のメッシュ。三角形は外向きに反時計回り。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceMesh {
    pub pos: Vec<P3>,
    pub tri: Vec<[usize; 3]>,
}

impl FaceMesh {
    pub fn corners(&self) -> impl Iterator<Item = [P3; 3]> + '_ {
        self.tri.iter().map(|t| t.map(|i| self.pos[i]))
    }

    /// 三角形ごとの、長さが面積の外向き法線。
    fn area_vectors(&self) -> impl Iterator<Item = P3> + '_ {
        self.corners()
            .map(|[a, b, c]| scale(cross(sub(b, a), sub(c, a)), 0.5))
    }

    pub fn centroid(&self) -> P3 {
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        for ([a, b, c], n) in self.corners().zip(self.area_vectors()) {
            let area = norm(n);
            total += area;
            sum = along(sum, add(add(a, b), c), area / 3.0);
        }
        match total > 0.0 {
            true => scale(sum, 1.0 / total),
            false => scale(
                self.pos.iter().fold([0.0; 3], |s, &p| add(s, p)),
                1.0 / self.pos.len().max(1) as f64,
            ),
        }
    }

    /// 面の内部の点（面積の大きい三角形の重心。最大 7 個）。
    pub fn samples(&self) -> Vec<P3> {
        let mut found: Vec<(f64, P3)> = self
            .corners()
            .zip(self.area_vectors())
            .map(|([a, b, c], n)| (norm(n), scale(add(add(a, b), c), 1.0 / 3.0)))
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().take(7).map(|(_, p)| p).collect()
    }

    /// この面が立体の体積に占める分（閉じた立体の全部の面で足すと体積になる）。
    pub fn volume_part(&self) -> f64 {
        self.corners().map(|[a, b, c]| dot(a, cross(b, c))).sum::<f64>() / 6.0
    }

    /// 頂点がすべて 1 つの平面の上（誤差 `tol` 以内）なら、その平面。法線は外向き。
    pub fn plane(&self, tol: f64) -> Option<Plane> {
        let normal = self.area_vectors().fold([0.0; 3], add);
        let length = norm(normal);
        if length.is_nan() || length <= 0.0 {
            return None;
        }
        let (n, c) = (scale(normal, 1.0 / length), self.centroid());
        let flat = self.pos.iter().all(|&p| dot(sub(p, c), n).abs() <= tol);
        flat.then(|| Plane::on_face(c, n))
    }

    /// 点から面までの最短距離。
    fn distance_to(&self, p: P3) -> f64 {
        self.corners()
            .map(|t| distance_to_triangle(p, t))
            .fold(f64::INFINITY, f64::min)
    }

    /// 面の縁の線分（1 枚の三角形だけが使う辺）。
    fn boundary(&self) -> Vec<[P3; 2]> {
        let edges = || self.tri.iter().flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]);
        let mut used: HashMap<(usize, usize), u32> = HashMap::new();
        edges().for_each(|(a, b)| *used.entry((a.min(b), a.max(b))).or_default() += 1);
        edges()
            .filter(|&(a, b)| used[&(a.min(b), a.max(b))] == 1)
            .map(|(a, b)| [self.pos[a], self.pos[b]])
            .collect()
    }
}

/// 全部の面を囲む箱の対角の長さ。
pub fn diagonal(faces: &[FaceMesh]) -> f64 {
    let (lo, hi) = bounds(faces.iter().flat_map(|f| f.pos.iter().copied()));
    if lo[0] > hi[0] {
        0.0
    } else {
        distance(lo, hi)
    }
}

/// 点から線分までの距離。
pub fn distance_to_segment(p: P3, [a, b]: [P3; 2]) -> f64 {
    let d = sub(b, a);
    let t = (dot(sub(p, a), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
    distance(p, along(a, d, t))
}

fn distance_to_triangle(p: P3, corners: [P3; 3]) -> f64 {
    let [a, b, c] = corners;
    let n = cross(sub(b, a), sub(c, a));
    let size = norm(n);
    let sides = [[a, b], [b, c], [c, a]];
    let above = size > 2e-15
        && sides
            .iter()
            .all(|[s, e]| dot(sub(p, *s), cross(n, sub(*e, *s))) >= 0.0);
    match above {
        true => dot(sub(p, a), n).abs() / size,
        false => sides
            .iter()
            .map(|&s| distance_to_segment(p, s))
            .fold(f64::INFINITY, f64::min),
    }
}

/// まとまりを作る（union-find）。代表は番号のいちばん小さいもの。
pub struct Groups(Vec<usize>);

impl Groups {
    pub fn new(count: usize) -> Self {
        Groups((0..count).collect())
    }

    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }

    /// `tol` 以内にある点どうしをまとめる。
    pub fn of_near(points: &[P3], tol: f64) -> Groups {
        let cell = tol.max(1e-300) * (1.0 + 1e-9);
        let key = |p: P3| p.map(|v| (v / cell).floor() as i64);
        let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::with_capacity(points.len());
        let mut groups = Groups::new(points.len());
        for (i, &p) in points.iter().enumerate() {
            let k = key(p);
            for n in 0..27 {
                let near = [k[0] + n % 3 - 1, k[1] + n / 3 % 3 - 1, k[2] + n / 9 - 1];
                for &j in grid.get(&near).into_iter().flatten() {
                    if distance(p, points[j]) <= tol {
                        groups.join(i, j);
                    }
                }
            }
            grid.entry(k).or_default().push(i);
        }
        groups
    }
}

/// 三角形と、その頂点だけを取り出す（頂点の順は元のまま）。
pub fn cut_out(pos: &[P3], tri: &[[usize; 3]]) -> FaceMesh {
    let mut used: Vec<usize> = tri.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    FaceMesh {
        pos: used.iter().map(|&i| pos[i]).collect(),
        tri: tri
            .iter()
            .map(|t| t.map(|i| used.partition_point(|&u| u < i)))
            .collect(),
    }
}

/// 近い頂点をまとめ、潰れた三角形と使われない頂点を除く。
pub fn welded(face: &FaceMesh, tol: f64) -> FaceMesh {
    let mut groups = Groups::of_near(&face.pos, tol);
    let tri: Vec<[usize; 3]> = face
        .tri
        .iter()
        .map(|t| t.map(|i| groups.root(i)))
        .filter(|[a, b, c]| a != b && b != c && c != a)
        .collect();
    cut_out(&face.pos, &tri)
}

/// 2 枚の面の間のエッジ。
#[derive(Clone, Debug)]
pub struct TopoEdge {
    pub faces: (usize, usize),
    pub segments: Vec<[P3; 2]>,
    /// エッジの上の代表点。
    pub mid: P3,
    /// カーネルの側のエッジの番号（カーネルがエッジを返すとき）。
    pub source: Vec<usize>,
}

impl TopoEdge {
    pub fn between(faces: (usize, usize), segments: Vec<[P3; 2]>) -> TopoEdge {
        TopoEdge {
            faces,
            mid: middle_point(&segments),
            segments,
            source: Vec::new(),
        }
    }
}

/// 線分の中点のうち、全体の真ん中にいちばん近いもの（必ず線の上にある）。
fn middle_point(segments: &[[P3; 2]]) -> P3 {
    let mids: Vec<P3> = segments.iter().map(|&[a, b]| scale(add(a, b), 0.5)).collect();
    let center = scale(
        mids.iter().fold([0.0; 3], |s, &p| add(s, p)),
        1.0 / mids.len().max(1) as f64,
    );
    let nearest = mids
        .iter()
        .min_by(|a, b| distance(**a, center).total_cmp(&distance(**b, center)));
    nearest.copied().unwrap_or(center)
}

/// 線分を、端点のつながりで分ける。
pub fn chains(segments: Vec<[P3; 2]>, tol: f64) -> Vec<Vec<[P3; 2]>> {
    let ends: Vec<P3> = segments.iter().flatten().copied().collect();
    let mut near = Groups::of_near(&ends, tol);
    let mut linked = Groups::new(segments.len());
    for end in 0..ends.len() {
        let root = near.root(end);
        linked.join(end / 2, root / 2);
    }
    let mut parts: BTreeMap<usize, Vec<[P3; 2]>> = BTreeMap::new();
    for (i, s) in segments.into_iter().enumerate() {
        parts.entry(linked.root(i)).or_default().push(s);
    }
    parts.into_values().collect()
}

/// 面のメッシュだけからエッジを求める（カーネルがエッジを返さないとき）。
/// 面の縁の線分のうち、別の面に載っているものを、同じ 2 面の間でつながる限り 1 本にする。
pub fn adjacency(faces: &[FaceMesh], tol: f64) -> Vec<TopoEdge> {
    let longest = (0.02 * diagonal(faces)).max(4.0 * tol);
    let boxes: Vec<(P3, P3)> = faces.iter().map(|f| bounds(f.pos.iter().copied())).collect();
    let near_box = |p: P3, b: usize| {
        let (lo, hi) = boxes[b];
        (0..3).all(|k| p[k] >= lo[k] - tol && p[k] <= hi[k] + tol)
    };
    let mut out = Vec::new();
    for (a, face) in faces.iter().enumerate() {
        let mut with: BTreeMap<usize, Vec<[P3; 2]>> = BTreeMap::new();
        for [p, q] in face.boundary() {
            // 長い線分は分ける。隣の面のメッシュと頂点がそろっていない（T 字の継ぎ目）ときも、中点で判定できるように
            let n = (distance(p, q) / longest).ceil().clamp(1.0, 1000.0) as usize;
            let at = |i: usize| along(p, sub(q, p), i as f64 / n as f64);
            for piece in (0..n).map(|i| [at(i), at(i + 1)]) {
                let mid = scale(add(piece[0], piece[1]), 0.5);
                let mut nearest = (tol, None);
                for (b, other) in faces
                    .iter()
                    .enumerate()
                    .filter(|&(b, _)| b != a && near_box(mid, b))
                {
                    let d = other.distance_to(mid);
                    if d < nearest.0 {
                        nearest = (d, Some(b));
                    }
                }
                // 番号の小さい面の側から 1 回だけ作る
                if let Some(b) = nearest.1.filter(|&b| b > a) {
                    with.entry(b).or_default().push(piece);
                }
            }
        }
        for (b, segments) in with {
            let edges = chains(segments, tol).into_iter();
            out.extend(edges.map(|c| TopoEdge::between((a, b), c)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(z: f64) -> FaceMesh {
        FaceMesh {
            pos: vec![[0.0, 0.0, z], [4.0, 0.0, z], [4.0, 2.0, z], [0.0, 2.0, z]],
            tri: vec![[0, 1, 2], [0, 2, 3]],
        }
    }

    #[test]
    fn a_flat_face_has_a_plane_through_the_projected_origin() {
        let plane = square(3.0).plane(1e-9).unwrap();
        assert_eq!(
            (plane.origin, plane.normal, plane.x_dir),
            ([0.0, 0.0, 3.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
        );
        let mut bent = square(0.0);
        bent.pos[2][2] = 0.1;
        assert_eq!(bent.plane(1e-3), None);
    }

    #[test]
    fn welding_joins_near_points_and_drops_slivers() {
        let mut f = square(0.0);
        f.pos.push([4.0, 1e-12, 0.0]);
        f.tri.push([1, 4, 2]);
        assert_eq!(welded(&f, 1e-9), square(0.0));
    }

    #[test]
    fn faces_that_touch_share_one_edge() {
        let floor = square(0.0);
        let wall = FaceMesh {
            pos: vec![
                [-1.0, 0.0, 0.0],
                [6.0, 0.0, 0.0],
                [6.0, 0.0, 5.0],
                [-1.0, 0.0, 5.0],
            ],
            tri: vec![[0, 1, 2], [0, 2, 3]],
        };
        let edges = adjacency(&[floor, wall], 1e-3);
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].faces, (0, 1));
        assert!(
            (edges[0]
                .segments
                .iter()
                .map(|[a, b]| distance(*a, *b))
                .sum::<f64>()
                - 4.0)
                .abs()
                < 1e-9
        );
    }

    #[test]
    fn separate_pieces_are_separate_edges() {
        let line = |x: f64| [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0]];
        assert_eq!(chains(vec![line(0.0), line(5.0), line(1.0)], 1e-6).len(), 2);
    }
}
