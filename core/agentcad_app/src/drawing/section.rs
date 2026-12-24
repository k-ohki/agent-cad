//! 断面図の計算（D92）: 表示メッシュを平面で切り、切り口（輪郭・ふた・ハッチング）を作る。
//!
//! カーネルのブーリアンは使わない（アセンブリでも速く、取り込んだメッシュでも同じに動く）。
//! 1. 平面より手前（見る人の側）の三角形・エッジを取り除き、またぐものは切る。切った所の線分が切り口の輪郭
//! 2. 切り口は部品ごとに偶奇で中と外を決める。横に細い台形に分けた「ふた」をメッシュに足すと、切り口の奥の線は
//!    隠線処理が隠す
//! 3. ハッチングは、斜めの平行線を同じ偶奇の規則で切る。部品ごとに向き・間隔を変える
//!
//! 座標はビューの座標（右・上・手前）。切る平面は、手前の向きの位置で決める。

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::curves2::P2;
use crate::display::DisplayMesh;
use crate::geom::{add, along, distance, dot, scale, sub, P3};
use crate::kernel::facemesh::Groups;

use super::view::{extent, Frame};

/// 投影するもの: 三角形と、エッジの線分。
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub positions: Vec<P3>,
    pub triangles: Vec<[usize; 3]>,
    /// 三角形ごとの面の番号。
    pub faces: Vec<i64>,
    pub edges: Vec<[P3; 2]>,
    /// 線分ごとのエッジの番号。
    pub owner: Vec<i64>,
}

impl Scene {
    pub fn of(mesh: &DisplayMesh) -> Scene {
        Scene {
            positions: mesh.positions.clone(),
            triangles: mesh.indices.iter().map(|t| t.map(|i| i as usize)).collect(),
            faces: mesh.face_of_triangle.iter().map(|&f| i64::from(f)).collect(),
            edges: mesh.edges.clone(),
            owner: mesh.edge_of_segment.iter().map(|&e| i64::from(e)).collect(),
        }
    }

    fn push(&mut self, triangle: [usize; 3], face: i64) {
        self.triangles.push(triangle);
        self.faces.push(face);
    }
}

/// 切り方。
#[derive(Clone, Debug, PartialEq)]
pub struct CutPlane {
    /// 切る位置（手前の向きの座標）。手前を取り除く。
    pub at: f64,
    /// 切らずに描く部品の名前（平面をまたぐ立体は切らずに全部、平面より手前だけにある立体は取り除く）。
    pub uncut: Vec<String>,
    /// ハッチングの間隔（0 で描かない）。
    pub pitch: f64,
}

pub struct Cut {
    /// 平面の奥だけ（ふた付き）。
    pub scene: Scene,
    /// 切り口の輪郭とハッチング（ワールド座標）。
    pub outline: Vec<[P3; 2]>,
    pub hatch: Vec<[P3; 2]>,
    /// 全部取り除かれたエッジ・途中で切れたエッジの番号。
    pub gone: BTreeSet<i64>,
    pub trimmed: BTreeSet<i64>,
}

/// 面の扱い（切らない部品の面だけが `Whole` か `Removed`）。
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Cut,
    Whole,
    Removed,
}

pub fn cut(mesh: &DisplayMesh, frame: Frame, plane: &CutPlane) -> Cut {
    let toward = frame.toward();
    let size = extent(&mesh.positions);
    let height: Vec<f64> = mesh
        .positions
        .iter()
        .map(|&p| dot(p, toward) - plane.at)
        .collect();
    let component = |face: usize| mesh.component_of_face.get(face).map_or(0, |&c| c as usize);
    let spared: Vec<bool> = mesh.components.iter().map(|c| plane.uncut.contains(c)).collect();
    let is_spared = |face: usize| spared.get(component(face)) == Some(&true);
    let fates = fates(mesh, &height, size, is_spared);

    let mut out = Scene {
        positions: mesh.positions.clone(),
        ..Scene::default()
    };
    let mut loops: BTreeMap<usize, Vec<[P2; 2]>> = BTreeMap::new(); // 部品 → 切り口の輪郭
    let mut outline = Vec::new();
    // 平面をまたぐ三角形。面の並びは、手前に 1 頂点あるもの・2 頂点あるものの順
    let (mut quads, mut second, mut tips) = (Vec::new(), Vec::new(), Vec::new());
    let mut cuts = [Vec::new(), Vec::new()];
    for (t, &face) in mesh.indices.iter().zip(&mesh.face_of_triangle) {
        let (t, face) = (t.map(|i| i as usize), face as usize);
        let above = t.map(|i| fates[face] != Fate::Whole && height[i] > 0.0);
        let count = above.iter().filter(|&&a| a).count();
        match count {
            0 => out.push(t, face as i64),
            1 | 2 => {
                // 1 つだけ反対の側にある頂点 a から
                let alone = above.iter().position(|&a| a == (count == 1)).unwrap_or(0);
                let [a, b, d] = [0, 1, 2].map(|k| t[(alone + k) % 3]);
                let [ab, ad] = [b, d].map(|q| crossing(&mesh.positions, &height, a, q));
                let i = out.positions.len();
                out.positions.extend([ab, ad]);
                if count == 1 {
                    // 残るのは四角形 b, d, ad, ab
                    quads.push(([i, b, d], face as i64));
                    second.push(([i, d, i + 1], face as i64));
                } else {
                    tips.push(([a, i, i + 1], face as i64));
                }
                cuts[count - 1].push(([ab, ad], component(face)));
            }
            _ => {}
        }
    }
    for (t, face) in quads.into_iter().chain(second).chain(tips) {
        out.push(t, face);
    }
    for (s, part) in cuts.into_iter().flatten() {
        if distance(s[0], s[1]) > 1e-9 * size {
            outline.push(s);
            loops.entry(part).or_default().push(s.map(|p| frame.flat(p)));
        }
    }

    // 切り口: ふたとハッチング
    let world = |[x, y]: P2| {
        let flat = add(scale(frame.right, x), scale(frame.up, y));
        along(flat, toward, plane.at)
    };
    let mut hatch = Vec::new();
    for (order, loops) in loops.values().enumerate() {
        let cap = trapezoids(loops, size);
        let (first, face) = (out.positions.len(), (mesh.face_names.len() + order) as i64);
        out.positions.extend(cap.iter().flatten().map(|&p| world(p)));
        for halves in [[0, 1, 2], [0, 2, 3]] {
            for k in 0..cap.len() {
                out.push(halves.map(|i| first + 4 * k + i), face);
            }
        }
        if plane.pitch > 0.0 {
            let step = plane.pitch * [1.0, 1.0, 1.5, 1.5, 0.7, 0.7][order % 6];
            let angle = if order % 2 == 0 { 45.0 } else { 135.0 };
            hatch.extend(hatch_lines(loops, angle, step).into_iter().map(|s| s.map(world)));
        }
    }

    // エッジ
    let tol = 1e-9 * size; // 平面に乗ったエッジは残す
    let mut trimmed = BTreeSet::new();
    for (&s, &edge) in mesh.edges.iter().zip(&mesh.edge_of_segment) {
        let of = mesh
            .edge_faces
            .get(edge as usize)
            .map(|f| f[0].max(f[1]) as usize);
        let t = match of.and_then(|f| fates.get(f)).unwrap_or(&Fate::Cut) {
            Fate::Cut => s.map(|p| dot(p, toward) - plane.at),
            Fate::Whole => [-1.0; 2],
            Fate::Removed => [1.0; 2],
        };
        let edge = i64::from(edge);
        if t.iter().any(|&t| t > tol) {
            trimmed.insert(edge);
        }
        if t.iter().all(|&t| t > tol) {
            continue;
        }
        let mut kept = s;
        for i in 0..2 {
            if t[i] > tol {
                let w = t[i] / (t[i] - t[1 - i].min(0.0));
                kept[i] = along(kept[i], sub(kept[1 - i], kept[i]), w);
            }
        }
        out.edges.push(kept);
        out.owner.push(edge);
    }
    let left: BTreeSet<i64> = out.owner.iter().copied().collect();
    Cut {
        scene: out,
        outline,
        hatch,
        gone: trimmed.difference(&left).copied().collect(),
        trimmed: trimmed.intersection(&left).copied().collect(),
    }
}

/// 面ごとの扱い。切らない部品は、立体（頂点の位置でつながったまとまり）ごとに、全部が平面より手前にあれば取り除く。
fn fates(mesh: &DisplayMesh, height: &[f64], size: f64, is_spared: impl Fn(usize) -> bool) -> Vec<Fate> {
    let mut fates = vec![Fate::Cut; mesh.face_names.len()];
    let exempt: Vec<([u32; 3], usize)> = mesh
        .indices
        .iter()
        .zip(&mesh.face_of_triangle)
        .map(|(&t, &f)| (t, f as usize))
        .filter(|&(_, f)| is_spared(f))
        .collect();
    // 部品どうしは、頂点が重なっていても別の立体
    let mut numbers: HashMap<(u32, [i64; 3]), usize> = HashMap::new();
    let mut number = |part: u32, i: u32| {
        let grid = mesh.positions[i as usize].map(|v| (v / (1e-6 * size)).round_ties_even() as i64);
        let next = numbers.len();
        *numbers.entry((part, grid)).or_insert(next)
    };
    let corners: Vec<[usize; 3]> = exempt
        .iter()
        .map(|&(t, f)| {
            let part = mesh.component_of_face.get(f).copied().unwrap_or(0);
            t.map(|i| number(part, i))
        })
        .collect();
    let mut solids = Groups::new(numbers.len());
    for &[a, b, c] in &corners {
        solids.join(a, b);
        solids.join(b, c);
    }
    let mut nearest = vec![f64::INFINITY; numbers.len()];
    for ((t, _), v) in exempt.iter().zip(&corners) {
        let solid = &mut nearest[solids.root(v[0])];
        *solid = t.iter().fold(*solid, |low, &i| low.min(height[i as usize]));
    }
    for (&(_, face), v) in exempt.iter().zip(&corners) {
        let in_front = nearest[solids.root(v[0])] > -1e-6 * size;
        fates[face] = if in_front { Fate::Removed } else { Fate::Whole };
    }
    fates
}

/// 辺 a–b が平面を横切る点。両隣の三角形で同じ点になるように、番号でなく位置の順で計算する。
fn crossing(positions: &[P3], height: &[f64], a: usize, b: usize) -> P3 {
    let (a, b) = if positions[a] > positions[b] {
        (b, a)
    } else {
        (a, b)
    };
    let (p, q) = (positions[a], positions[b]);
    along(p, sub(q, p), height[a] / (height[a] - height[b]))
}

/// 高さ `v`（小さい順）の水平線が輪郭の中を通る区間: (v の番号, 入る線分の番号, 出る線分の番号)。偶奇の規則。
fn spans(loops: &[[P2; 2]], v: &[f64]) -> Vec<(usize, usize, usize)> {
    let mut rows: Vec<Vec<(f64, usize)>> = vec![Vec::new(); v.len()];
    for (i, &[a, b]) in loops.iter().enumerate() {
        let (low, high) = (a[1].min(b[1]), a[1].max(b[1]));
        // low < v <= high
        let (first, last) = (
            v.partition_point(|&v| v <= low),
            v.partition_point(|&v| v <= high),
        );
        for row in first..last {
            rows[row].push((at_height([a, b], v[row]), i));
        }
    }
    let mut out = Vec::new();
    for (row, hits) in rows.iter_mut().enumerate() {
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(hits.as_chunks().0.iter().map(|[from, to]| (row, from.1, to.1)));
    }
    out
}

fn at_height([a, b]: [P2; 2], v: f64) -> f64 {
    let dv = b[1] - a[1];
    let t = (v - a[1]) / if dv == 0.0 { 1.0 } else { dv };
    a[0] + (b[0] - a[0]) * t.clamp(0.0, 1.0)
}

/// 輪郭の中を、頂点の高さで区切った台形に分ける。
fn trapezoids(loops: &[[P2; 2]], size: f64) -> Vec<[P2; 4]> {
    let step = 1e-7 * size;
    let levels: BTreeSet<i64> = loops
        .iter()
        .flatten()
        .map(|p| (p[1] / step).round_ties_even() as i64)
        .collect();
    let v: Vec<f64> = levels.into_iter().map(|n| n as f64 * step).collect();
    let middles: Vec<f64> = v.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
    let corner = |i: usize, h: f64| [at_height(loops[i], h), h];
    spans(loops, &middles)
        .into_iter()
        .map(|(row, a, b)| {
            let (low, high) = (v[row], v[row + 1]);
            [corner(a, low), corner(b, low), corner(b, high), corner(a, high)]
        })
        .collect()
}

/// 輪郭の中の、傾き `angle`°・間隔 `pitch` の平行線。線の位置は原点から数えるので、離れた切り口でもそろう。
pub(super) fn hatch_lines(loops: &[[P2; 2]], angle: f64, pitch: f64) -> Vec<[P2; 2]> {
    let (sin, cos) = angle.to_radians().sin_cos();
    let turned: Vec<[P2; 2]> = loops
        .iter()
        .map(|s| s.map(|[x, y]| [x * cos + y * sin, y * cos - x * sin]))
        .collect();
    let heights = turned.iter().flatten().map(|p| p[1]);
    let (low, high) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), y| {
        (l.min(y), h.max(y))
    });
    let v: Vec<f64> = ((low / pitch).floor() as i64..=(high / pitch).ceil() as i64)
        .map(|n| (n as f64 + 0.5) * pitch)
        .collect();
    let end = |i: usize, y: f64| {
        let x = at_height(turned[i], y);
        [x * cos - y * sin, x * sin + y * cos]
    };
    let lines = spans(&turned, &v).into_iter();
    lines
        .map(|(row, a, b)| [end(a, v[row]), end(b, v[row])])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[P2; 2]> {
        let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        (0..4).map(|i| [c[i], c[(i + 1) % 4]]).collect()
    }

    fn area(t: &[P2; 4]) -> f64 {
        let part = |i: usize| t[i][0] * t[(i + 1) % 4][1] - t[(i + 1) % 4][0] * t[i][1];
        (0..4).map(part).sum::<f64>().abs() / 2.0
    }

    #[test]
    fn holes_are_left_out_of_the_cap() {
        let mut loops = rectangle(0.0, 0.0, 10.0, 8.0);
        loops.extend(rectangle(2.0, 2.0, 5.0, 6.0));
        let cap: f64 = trapezoids(&loops, 10.0).iter().map(area).sum();
        assert!((cap - 68.0).abs() < 1e-6, "{cap}");
    }

    #[test]
    fn hatching_covers_the_area_evenly() {
        let loops = rectangle(0.0, 0.0, 40.0, 30.0);
        for angle in [45.0, 135.0] {
            let lines = hatch_lines(&loops, angle, 0.5);
            let total: f64 = lines
                .iter()
                .map(|[a, b]| {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    assert!((dx.abs() - dy.abs()).abs() < 1e-9 && (dx * dy > 0.0) == (angle == 45.0));
                    dx.hypot(dy)
                })
                .sum();
            assert!((total * 0.5 / 1200.0 - 1.0).abs() < 0.02, "{total}");
        }
    }
}
