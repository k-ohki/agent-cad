//! 図面の隠線処理: 表示メッシュを平行投影し、線を見える所と隠れた所に分ける。
//!
//! 入力はメッシュと線分だけなので、取り込んだメッシュや簡易カーネルの図面も描ける（D82）。

use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
type P3 = [f64; 3];

/// 描く線の候補（ビューの座標: 右・上・手前）。`edge` は元のエッジの番号、輪郭線は -1。
struct Line {
    a: P3,
    b: P3,
    edge: i64,
}

/// 切り分けた後の線分。
pub struct Piece {
    pub a: P2,
    pub b: P2,
    pub hidden: bool,
    pub edge: i64,
}

/// 隠線処理の結果。
pub struct Visibility {
    /// 描く線。重なった線は 1 本だけ残す。
    pub pieces: Vec<Piece>,
    /// 一部でも隠れているエッジ。隠れた所がほかの線と重なって `pieces` に残らないこともあるので、別に持つ。
    pub obscured: HashSet<i64>,
}

/// `edges` は描くエッジの線分（両端の座標。継ぎ目は除いておく）、`owner` はそのエッジの番号。
/// `axes` は右・上・手前の単位ベクトル、`size` はモデルの大きさ（許容差の基準）。
pub fn visible_lines(
    positions: &[P3],
    triangles: &[[usize; 3]],
    faces: &[i64],
    edges: &[[f64; 6]],
    owner: &[i64],
    axes: [P3; 3],
    size: f64,
) -> Visibility {
    let view = |p: P3| axes.map(|axis| dot(p, axis));
    let edges = edges
        .iter()
        .zip(owner)
        .map(|(&[a, b, c, d, e, f], &edge)| ([a, b, c], [d, e, f], edge));
    let outline = silhouette(positions, triangles, faces.iter().copied(), axes[2], size);
    let lines: Vec<Line> = edges
        .chain(outline.into_iter().map(|(a, b)| (a, b, -1)))
        .map(|(a, b, edge)| Line {
            a: view(a),
            b: view(b),
            edge,
        })
        .filter(|l| l.length() > 1e-7 * size) // 視線に平行な線は点になる
        .collect();

    let projected: Vec<P3> = positions.iter().map(|&p| view(p)).collect();
    let corners: Vec<[P3; 3]> = triangles.iter().map(|t| t.map(|i| projected[i])).collect();
    let occluders = Occluders::new(&corners, 1e-4 * size);
    let mut pieces = Vec::new();
    for line in &lines {
        line.split(&occluders, size, &mut pieces);
    }
    let obscured = pieces.iter().filter(|p| p.hidden && p.edge >= 0).map(|p| p.edge);
    Visibility {
        obscured: obscured.collect(),
        pieces: without_overlaps(pieces, size),
    }
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn distance(a: P2, b: P2) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

/// 輪郭線を認める、頂点のまわりの面の向きと視線の傾き（cos）の上限。本物の輪郭では面がほぼ視線に沿う（粗いメッシュの余裕を見る）。
const OUTLINE_TILT: f64 = 0.6;
/// 輪郭線の両側の三角形の、法線どうしの cos の下限（これより折り返したものはメッシュの乱れ）と、なめらかに続くと見る値。
const OUTLINE_FOLD: f64 = -0.2;
const OUTLINE_SMOOTH: f64 = 0.5;

/// 輪郭線: 同じ面の中で隣り合う三角形の、手前向きと向こう向きの境目の辺。
/// メッシュに混じる裏返った細い三角形の縁は除く（両側の法線が逆向きか、まわりの面の平均の向きが視線に沿わない）。
fn silhouette(
    positions: &[P3],
    triangles: &[[usize; 3]],
    faces: impl Iterator<Item = i64>,
    toward: P3,
    size: f64,
) -> Vec<(P3, P3)> {
    // 同じ位置の頂点を 1 つの番号にする
    let mut ids: HashMap<[i64; 3], usize> = HashMap::with_capacity(positions.len());
    let vertex: Vec<usize> = positions
        .iter()
        .map(|p| {
            let next = ids.len();
            *ids.entry(p.map(|v| (v / (1e-6 * size)).round_ties_even() as i64))
                .or_insert(next)
        })
        .collect();
    let mut open: HashMap<(usize, usize, i64), (bool, P3)> = HashMap::new(); // 相手がまだ来ていない辺 → 手前向きか、法線
    let bend = |m: P3, n: P3| dot(m, n) / (dot(m, m) * dot(n, n)).sqrt().max(1e-300);
    let mut around: HashMap<(usize, i64), P3> = HashMap::new(); // (頂点, 面) → まわりの三角形の法線の和
    let mut out = Vec::new();
    for (t, face) in triangles.iter().zip(faces) {
        let [a, b, c] = t.map(|i| positions[i]);
        let normal = cross(sub(b, a), sub(c, a));
        let front = dot(normal, toward) > 1e-9 * dot(normal, normal).sqrt().max(1e-300);
        for k in 0..3 {
            let sum = around.entry((vertex[t[k]], face)).or_default();
            *sum = [sum[0] + normal[0], sum[1] + normal[1], sum[2] + normal[2]];
            let (i, j) = (t[k], t[(k + 1) % 3]);
            let key = (vertex[i].min(vertex[j]), vertex[i].max(vertex[j]), face);
            match open.remove(&key) {
                None => {
                    open.insert(key, (front, normal));
                }
                Some((other, n)) if other != front && bend(normal, n) > OUTLINE_FOLD => {
                    out.push((i, j, face, bend(normal, n)))
                }
                Some(_) => {}
            }
        }
    }
    let along = |i: usize, face: i64| {
        let n = around[&(vertex[i], face)];
        dot(n, toward).abs() <= OUTLINE_TILT * dot(n, n).sqrt()
    };
    // 円錐の頂点では平均の向きが軸になるので、なめらかに続く所は片方の端が視線に沿えばよい
    out.into_iter()
        .filter(|&(i, j, face, bend)| match (along(i, face), along(j, face)) {
            (true, true) => true,
            (false, false) => false,
            _ => bend > OUTLINE_SMOOTH,
        })
        .map(|(i, j, ..)| (positions[i], positions[j]))
        .collect()
}

/// 視線に平行でない三角形。奥行きは大きいほど手前。
struct Triangle {
    corners: [P3; 3],
    det: f64,
}

impl Triangle {
    /// 点 `p`（奥行き `p[2]`）を `eps` より手前で覆うか。縁の上の点も覆う。
    fn covers(&self, p: P3, eps: f64) -> bool {
        let [a, b, c] = self.corners;
        let w1 = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / self.det;
        let w2 = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / self.det;
        let w0 = 1.0 - w1 - w2;
        w0.min(w1).min(w2) > -1e-9 && w0 * a[2] + w1 * b[2] + w2 * c[2] > p[2] + eps
    }

    /// 点 `p` を通り `across` に垂直な線の、どちらの側に広がっているか（`across` の向きの側、逆の側）。
    fn sides(&self, p: P3, across: P2, tol: f64) -> [bool; 2] {
        let offsets = self
            .corners
            .map(|q| (q[0] - p[0]) * across[0] + (q[1] - p[1]) * across[1]);
        [
            offsets.iter().any(|&d| d > tol),
            offsets.iter().any(|&d| d < -tol),
        ]
    }
}

/// 三角形を 2D の格子に入れておき、点が手前の三角形に隠れるかを調べる。
struct Occluders {
    triangles: Vec<Triangle>,
    cells: Vec<Vec<u32>>,
    low: P2,
    step: P2,
    eps: f64,
}

impl Occluders {
    const CELLS: i64 = 48;

    fn new(corners: &[[P3; 3]], eps: f64) -> Self {
        let (mut low, mut high, mut largest) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2], 0.0_f64);
        for p in corners.iter().flatten() {
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
                largest = largest.max(p[k].abs());
            }
        }
        let flat = 1e-12 * largest.powi(2).max(1.0);
        let step = std::array::from_fn(|k| ((high[k] - low[k]) / Self::CELLS as f64).max(1e-12));
        let mut out = Occluders {
            triangles: Vec::with_capacity(corners.len()),
            cells: vec![Vec::new(); (Self::CELLS * Self::CELLS) as usize],
            low,
            step,
            eps,
        };
        for &corners in corners {
            let [a, b, c] = corners;
            let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if det.abs() <= flat {
                continue; // 視線に平行な三角形は隠さない
            }
            let index = out.triangles.len() as u32;
            let range = |k: usize| {
                let cell = |v: f64| out.cell(k, v).clamp(0, Self::CELLS - 1);
                cell(a[k].min(b[k]).min(c[k]))..=cell(a[k].max(b[k]).max(c[k]))
            };
            let (xs, ys) = (range(0), range(1));
            for x in xs {
                for y in ys.clone() {
                    out.cells[(x * Self::CELLS + y) as usize].push(index);
                }
            }
            out.triangles.push(Triangle { corners, det });
        }
        out
    }

    fn cell(&self, k: usize, v: f64) -> i64 {
        ((v - self.low[k]) / self.step[k]) as i64
    }

    /// `across` に垂直な線の上の点 `p` が隠れているか。線の両側が、手前の三角形に覆われているときに隠れる。
    /// 三角形の境目の真下の線は両側を別の三角形が覆うので隠れ、手前の面の輪郭の真下の線は片側しか覆われないので見える。
    fn hides(&self, p: P3, across: P2) -> bool {
        let (x, y) = (self.cell(0, p[0]), self.cell(1, p[1]));
        let inside = 0..Self::CELLS;
        if !inside.contains(&x) || !inside.contains(&y) {
            return false;
        }
        let mut covered = [false; 2];
        for &t in &self.cells[(x * Self::CELLS + y) as usize] {
            let triangle = &self.triangles[t as usize];
            if triangle.covers(p, self.eps) {
                let [left, right] = triangle.sides(p, across, 1e-6 * self.eps);
                covered = [covered[0] || left, covered[1] || right];
                if covered == [true; 2] {
                    return true;
                }
            }
        }
        false
    }
}

impl Line {
    fn length(&self) -> f64 {
        distance([self.a[0], self.a[1]], [self.b[0], self.b[1]])
    }

    fn at(&self, t: f64) -> P3 {
        std::array::from_fn(|k| self.a[k] + (self.b[k] - self.a[k]) * t)
    }

    /// 投影した線に垂直な単位ベクトル。点になる線は先に除いてあるので、長さは 0 にならない。
    fn across(&self) -> P2 {
        let length = self.length();
        [(self.a[1] - self.b[1]) / length, (self.b[0] - self.a[0]) / length]
    }

    /// 見える所と隠れた所に切り分ける。標本を取り、見え方の変わり目を二分法で詰める。
    fn split(&self, occluders: &Occluders, size: f64, out: &mut Vec<Piece>) {
        let samples = (self.length() / (size / 200.0)).ceil().clamp(1.0, 64.0) as usize;
        let across = self.across();
        let hides = |t: f64| occluders.hides(self.at(t), across);
        let sample = |i: usize| (i as f64 + 0.5) / samples as f64;
        let mut push = |from: f64, to: f64, hidden: bool| {
            let ([ax, ay, _], [bx, by, _]) = (self.at(from), self.at(to));
            out.push(Piece {
                a: [ax, ay],
                b: [bx, by],
                hidden,
                edge: self.edge,
            });
        };
        let (mut start, mut hidden) = (0.0, hides(sample(0)));
        for i in 1..samples {
            if hides(sample(i)) == hidden {
                continue;
            }
            let (mut before, mut after) = (sample(i - 1), sample(i));
            for _ in 0..7 {
                let middle = (before + after) / 2.0;
                if hides(middle) == hidden {
                    before = middle;
                } else {
                    after = middle;
                }
            }
            let cut = (before + after) / 2.0;
            push(start, cut, hidden);
            (start, hidden) = (cut, !hidden);
        }
        push(start, 1.0, hidden);
    }
}

/// 残した見える線分。格子に入れ、ほかの線分が（区切り方が違っても）その上に重なるかを調べる。
struct Cover {
    tol: f64,
    step: f64,
    cells: HashMap<[i64; 2], Vec<(P2, P2)>>,
}

impl Cover {
    fn cell(&self, p: P2) -> [i64; 2] {
        p.map(|v| (v / self.step).floor() as i64)
    }

    fn add(&mut self, p: P2, q: P2) {
        let low = self.cell(std::array::from_fn(|k| p[k].min(q[k]) - self.tol));
        let high = self.cell(std::array::from_fn(|k| p[k].max(q[k]) + self.tol));
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                self.cells.entry([x, y]).or_default().push((p, q));
            }
        }
    }

    /// 点 `x` が線分 `a`–`b` の上にあるか。
    fn on(&self, x: P2, a: P2, b: P2) -> bool {
        let d = [b[0] - a[0], b[1] - a[1]];
        let dd = d[0] * d[0] + d[1] * d[1];
        let t = if dd == 0.0 {
            0.0
        } else {
            (((x[0] - a[0]) * d[0] + (x[1] - a[1]) * d[1]) / dd).clamp(0.0, 1.0)
        };
        distance([a[0] + t * d[0], a[1] + t * d[1]], x) <= self.tol
    }

    /// 線分の中点と両端が、どれか 1 本の線分の上にあるか。
    fn covers(&self, p: P2, q: P2) -> bool {
        let middle = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        self.cells.get(&self.cell(middle)).is_some_and(|near| {
            near.iter()
                .any(|&(a, b)| self.on(middle, a, b) && self.on(p, a, b) && self.on(q, a, b))
        })
    }
}

/// 重なった線（見える線どうしの重複、見える線と同じ位置の隠線）を除く。並びは元のまま。
fn without_overlaps(pieces: Vec<Piece>, size: f64) -> Vec<Piece> {
    let tol = 1e-6 * size;
    // 見える線、長い線、番号の順。長さは tol で丸める（ぴったり重なる線のどちらを残すかが、丸め誤差で決まらないように）
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by_cached_key(|&i| {
        let p = &pieces[i];
        let length = (distance(p.a, p.b) / tol).round_ties_even() as i64;
        (p.hidden, -length, i)
    });
    let mut seen = HashSet::new();
    let mut cover = Cover {
        tol,
        step: (size / 100.0).max(1e-12),
        cells: HashMap::new(),
    };
    let mut keep = vec![false; pieces.len()];
    for i in order {
        let Piece {
            a: p, b: q, hidden, ..
        } = pieces[i];
        let grid = |p: P2| p.map(|v| (v / tol).round_ties_even() as i64);
        let ends = (grid(p).min(grid(q)), grid(p).max(grid(q)));
        if ends.0 == ends.1 || seen.contains(&ends) || cover.covers(p, q) {
            continue;
        }
        seen.insert(ends);
        keep[i] = true;
        if !hidden {
            cover.add(p, q);
        }
    }
    pieces
        .into_iter()
        .zip(keep)
        .filter_map(|(p, keep)| keep.then_some(p))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z_UP: [P3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    #[test]
    fn folded_slivers_are_not_outlines() {
        // 手前を向いた四角の中に、裏返った細い三角形が 1 枚
        let positions = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [5.0, 5.1, 0.01],
        ];
        let triangles = [[0, 1, 2], [0, 4, 2], [0, 4, 3], [4, 2, 3]];
        let pieces = visible_lines(&positions, &triangles, &[0; 4], &[], &[], Z_UP, 10.0).pieces;
        assert!(pieces.is_empty(), "{} 本の線", pieces.len());
    }

    /// 手前の四角（2 枚の三角形）。高さ 5。
    const LID: ([P3; 4], [[usize; 3]; 2]) = (
        [
            [0.0, 0.0, 5.0],
            [10.0, 0.0, 5.0],
            [10.0, 10.0, 5.0],
            [0.0, 10.0, 5.0],
        ],
        [[0, 1, 2], [0, 2, 3]],
    );

    #[test]
    fn a_line_under_a_mesh_seam_is_hidden() {
        // 三角形の境目（対角線）の真下を通る線と、少しずれた線
        let edges = [[2.0, 2.0, 0.0, 8.0, 8.0, 0.0], [2.0, 3.0, 0.0, 7.0, 8.0, 0.0]];
        let (positions, triangles) = LID;
        let seen = visible_lines(&positions, &triangles, &[0; 2], &edges, &[0, 1], Z_UP, 10.0);
        assert!(seen.pieces.iter().all(|p| p.hidden));
        assert_eq!(seen.obscured, HashSet::from([0, 1]));
    }

    #[test]
    fn a_line_under_the_outline_of_a_lid_is_visible() {
        // 四角の縁の真下を通る線。片側しか覆われていない
        let edges = [[0.0, 0.0, 0.0, 10.0, 0.0, 0.0], [10.0, 0.0, 0.0, 10.0, 10.0, 0.0]];
        let (positions, triangles) = LID;
        let seen = visible_lines(&positions, &triangles, &[0; 2], &edges, &[0, 1], Z_UP, 10.0);
        assert!(seen.pieces.iter().all(|p| !p.hidden));
        assert!(seen.obscured.is_empty());
    }

    #[test]
    fn a_hidden_part_under_another_line_still_counts() {
        // エッジ 0 は四角の下から外へ出る。隠れた所の真上に、見えるエッジ 1 が重なる
        let edges = [[2.0, 3.0, 0.0, 14.0, 3.0, 0.0], [0.0, 3.0, 5.0, 11.0, 3.0, 5.0]];
        let (positions, triangles) = LID;
        let seen = visible_lines(&positions, &triangles, &[0; 2], &edges, &[0, 1], Z_UP, 10.0);
        assert!(
            seen.pieces.iter().all(|p| !p.hidden),
            "隠れた所は、見える線に重なるので残らない"
        );
        assert_eq!(seen.obscured, HashSet::from([0]));
    }

    #[test]
    fn a_coarse_cylinder_keeps_both_outlines() {
        // 横に寝かせた 8 角の筒（側面は 1 つの面）
        let n = 8;
        let ring = |x: f64| {
            (0..n).map(move |k| {
                let a = (k as f64 + 0.3) * std::f64::consts::TAU / n as f64;
                [x, a.cos(), a.sin()]
            })
        };
        let positions: Vec<P3> = ring(0.0).chain(ring(5.0)).collect();
        let triangles: Vec<[usize; 3]> = (0..n)
            .flat_map(|k| {
                let j = (k + 1) % n;
                [[k, j, j + n], [k, j + n, k + n]]
            })
            .collect();
        let pieces = visible_lines(&positions, &triangles, &vec![0; 2 * n], &[], &[], Z_UP, 5.0).pieces;
        let long = pieces.iter().filter(|p| !p.hidden && distance(p.a, p.b) > 4.9);
        assert_eq!(long.count(), 2);
    }
}
