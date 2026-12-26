//! 取り込んだ三角形メッシュ（STL・3MF・OBJ）を、面に分けて形状にする（D71）。
//!
//! メッシュには「面」の区切りが無いので、三角形の向きから面を作る:
//! 1. 頂点を溶接し、辺を共有する三角形どうしをつなぐ（3 枚以上が共有する辺・開いた縁ではつながない）
//! 2. 同一平面（法線の差 < [`PLANE_DEG`]）でつながった三角形を「平面の候補」にまとめる
//! 3. 候補のうち、なめらかに（法線の差 < [`SMOOTH_DEG`]）つながる隣の候補が無いか、その隣より十分大きい（[`LARGER`] 倍以上）
//!    ものを「平面の面」とする。円筒・球のメッシュの帯や四角は、同じくらいの大きさの帯・四角になめらかにつながるので
//!    平面の面にしない。平面とフィレットのように接する場合は、平面のほうがずっと大きいので平面の面になる
//! 4. 平面の面でない三角形どうしは、法線の差が [`SMOOTH_DEG`] 未満ならつなぐ（曲面を 1 つの面にまとめる）
//!
//! 面ごとに円筒（軸・半径。同心・正接の合致に使う）を当てはめる。エッジは異なる面の三角形が共有する辺の連なり。
//! できた形は表示・計測・面の上のスケッチ・合致・図面に使えるが、形を変える演算はできない。

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};

use base64::prelude::{Engine, BASE64_STANDARD};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::facemesh::{chains, cut_out, FaceMesh, Groups, TopoEdge};
use super::{Cylinder, Tolerance};
use crate::error::{fail, Error, Result};
use crate::geom::{add, along, bounds, cross, distance, dot, eigen, norm, scale, sub, unit, Mat3, P3};

const PLANE_DEG: f64 = 0.5;
const SMOOTH_DEG: f64 = 30.0;
/// なめらかにつながる隣の候補の面積の何倍以上なら平面の面にするか。
const LARGER: f64 = 4.0;
/// 全体の面積に対してこれ未満の候補は平面の面にしない（スキャンしたメッシュの細かい三角形）。
const TINY: f64 = 1e-4;

/// 取り込んだメッシュ（頂点は溶接してある）。
#[derive(Clone, Debug, PartialEq)]
pub struct Triangles {
    pub pos: Vec<P3>,
    pub tri: Vec<[usize; 3]>,
}

// ---------------------------------------------------------------- 保存用の文字列

const MAGIC: &[u8; 4] = b"AGM1";

/// zlib で縮めて base64 にする（フィーチャーの定義に入れる）。
pub fn pack(bytes: &[u8]) -> Result<String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
    let packed = encoder.write_all(bytes).and_then(|_| encoder.finish());
    let packed = packed.map_err(|e| Error(format!("データを縮められません: {e}")))?;
    Ok(BASE64_STANDARD.encode(packed))
}

pub fn unpack(text: &str) -> Result<Vec<u8>> {
    let broken = |e: &dyn std::fmt::Display| Error(format!("データが壊れています: {e}"));
    let packed = BASE64_STANDARD.decode(text).map_err(|e| broken(&e))?;
    let mut bytes = Vec::new();
    ZlibDecoder::new(&packed[..])
        .read_to_end(&mut bytes)
        .map_err(|e| broken(&e))?;
    Ok(bytes)
}

impl Triangles {
    /// 頂点（float32）と三角形（uint32）の文字列。
    pub fn encode(&self) -> Result<String> {
        let mut raw = MAGIC.to_vec();
        for n in [self.pos.len(), self.tri.len()] {
            raw.extend((n as u32).to_le_bytes());
        }
        raw.extend(self.pos.iter().flatten().flat_map(|&v| (v as f32).to_le_bytes()));
        raw.extend(self.tri.iter().flatten().flat_map(|&i| (i as u32).to_le_bytes()));
        pack(&raw)
    }

    pub fn decode(text: &str) -> Result<Triangles> {
        let raw = unpack(text)?;
        let words: &[[u8; 4]] = raw.as_chunks().0;
        let count = |i: usize| words.get(i).map(|w| u32::from_le_bytes(*w) as usize);
        let (Some(n), Some(m), true) = (count(1), count(2), raw.starts_with(MAGIC)) else {
            fail!("メッシュのデータが壊れています");
        };
        if words.len() != 3 + 3 * (n + m) {
            fail!("メッシュのデータが壊れています");
        }
        let (pos, tri) = words[3..].split_at(3 * n);
        let pos = pos.as_chunks::<3>().0.iter();
        let tri = tri.as_chunks::<3>().0.iter();
        let mesh = Triangles {
            pos: pos
                .map(|p| [0, 1, 2].map(|k| f32::from_le_bytes(p[k]) as f64))
                .collect(),
            tri: tri
                .map(|t| [0, 1, 2].map(|k| u32::from_le_bytes(t[k]) as usize))
                .collect(),
        };
        if mesh.tri.iter().flatten().any(|&i| i >= n) {
            fail!("メッシュのデータが壊れています");
        }
        Ok(mesh)
    }

    pub fn volume(&self) -> f64 {
        let part = |t: &[usize; 3]| {
            let [a, b, c] = t.map(|i| self.pos[i]);
            dot(a, cross(b, c))
        };
        self.tri.iter().map(part).sum::<f64>().abs() / 6.0
    }

    pub fn size(&self) -> f64 {
        let (lo, hi) = bounds(self.pos.iter().copied());
        if self.pos.is_empty() {
            0.0
        } else {
            distance(lo, hi)
        }
    }

    /// 頂点を溶接（モデルの大きさの 1e-7 で丸めて同じ点をまとめる）し、潰れた三角形を除く。
    pub fn cleaned(&self) -> Result<Triangles> {
        if self.tri.is_empty() {
            fail!("三角形がありません");
        }
        let size = Some(self.size()).filter(|&s| s > 0.0).unwrap_or(1.0);
        let key = |p: &P3| p.map(|v| (v / (size * 1e-7)).round_ties_even() as i64);
        let mut firsts: BTreeMap<[i64; 3], usize> = BTreeMap::new();
        for (i, p) in self.pos.iter().enumerate() {
            firsts.entry(key(p)).or_insert(i);
        }
        let number: HashMap<[i64; 3], usize> = firsts.keys().enumerate().map(|(n, k)| (*k, n)).collect();
        let pos: Vec<P3> = firsts.values().map(|&i| self.pos[i]).collect();
        let has_area = |t: &[usize; 3]| {
            let [a, b, c] = t.map(|i| pos[i]);
            t[0] != t[1]
                && t[1] != t[2]
                && t[2] != t[0]
                && 0.5 * norm(cross(sub(b, a), sub(c, a))) > (size * 1e-9).powi(2)
        };
        let tri: Vec<[usize; 3]> = self
            .tri
            .iter()
            .map(|t| t.map(|i| number[&key(&self.pos[i])]))
            .filter(has_area)
            .collect();
        if tri.is_empty() {
            fail!("面積のある三角形がありません");
        }
        let FaceMesh { pos, tri } = cut_out(&pos, &tri);
        Ok(Triangles { pos, tri })
    }
}

// ---------------------------------------------------------------- 面に分ける

/// 2 枚の三角形が共有する辺: (三角形, 三角形, 頂点, 頂点)。
type Shared = (usize, usize, usize, usize);

/// 辺を共有する三角形の組。ちょうど 2 枚が共有する辺だけ。
fn shared_edges(tri: &[[usize; 3]]) -> Vec<Shared> {
    let mut users: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (i, &[a, b, c]) in tri.iter().enumerate() {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            users.entry((p.min(q), p.max(q))).or_default().push(i);
        }
    }
    let pairs = users.into_iter().filter_map(|((a, b), t)| match t[..] {
        [t1, t2] => Some((t1, t2, a, b)),
        _ => None,
    });
    pairs.collect()
}

/// 三角形ごとの面の番号（三角形の並び順で最初に現れた順）。`smooth` なら、なめらかにつながる所は平らでも 1 つの面にする。
fn segment(mesh: &Triangles, shared: &[Shared], smooth: bool) -> Vec<usize> {
    let normals: Vec<P3> = mesh
        .tri
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.pos[i]);
            cross(sub(b, a), sub(c, a))
        })
        .collect();
    let area: Vec<f64> = normals.iter().map(|&n| 0.5 * norm(n)).collect();
    let cos = |&(a, b, ..): &Shared| dot(normals[a], normals[b]) / (4.0 * area[a] * area[b]).max(1e-300);
    let is_flat = |s: &Shared| cos(s) > PLANE_DEG.to_radians().cos();
    let is_smooth = |s: &Shared| cos(s) > SMOOTH_DEG.to_radians().cos();

    let mut flat = Groups::new(mesh.tri.len());
    shared
        .iter()
        .filter(|s| is_flat(s))
        .for_each(|s| flat.join(s.0, s.1));
    let region: Vec<usize> = (0..mesh.tri.len()).map(|i| flat.root(i)).collect();
    // 平面の候補ごとの面積と、なめらかにつながる隣の候補の最大の面積
    let mut size = vec![0.0; region.len()];
    region.iter().zip(&area).for_each(|(&r, a)| size[r] += a);
    let mut beside = vec![0.0; region.len()];
    for s in shared.iter().filter(|s| is_smooth(s)) {
        let (a, b) = (region[s.0], region[s.1]);
        if a != b {
            beside[a] = f64::max(beside[a], size[b]);
            beside[b] = f64::max(beside[b], size[a]);
        }
    }
    let total: f64 = area.iter().sum();
    let is_curved = |t: usize| {
        let r = region[t];
        smooth || size[r] < TINY * total || size[r] < LARGER * beside[r]
    };
    // 平面の面でない三角形どうしを、なめらかにつながっていればまとめる
    let mut faces = flat;
    for s in shared
        .iter()
        .filter(|s| is_smooth(s) && is_curved(s.0) && is_curved(s.1))
    {
        faces.join(s.0, s.1);
    }
    let mut numbers = HashMap::new();
    (0..region.len())
        .map(|i| {
            let next = numbers.len();
            *numbers.entry(faces.root(i)).or_insert(next)
        })
        .collect()
}

/// 曲面が円筒ならその軸と半径。法線がすべて 1 つの向きに垂直で、断面が円なら円筒。
fn cylinder(face: &FaceMesh, size: f64) -> Option<Cylinder> {
    if face.tri.len() < 4 {
        return None;
    }
    let (mut spread, mut total): (Mat3, f64) = ([[0.0; 3]; 3], 0.0);
    for [a, b, c] in face.corners() {
        let n = cross(sub(b, a), sub(c, a));
        let twice = norm(n).max(1e-300);
        total += twice;
        for (row, k) in spread.iter_mut().zip(n) {
            *row = along(*row, n, k / twice);
        }
    }
    let [(smallest, axis), (middle, _), _] = eigen(spread.map(|row| scale(row, 1.0 / total)));
    if smallest > 1e-3 || middle < 1e-2 {
        return None; // 法線が軸に垂直でない / 平面に近い
    }
    // 向きは決まらないので、いちばん大きい成分を正にそろえる
    let largest = axis
        .into_iter()
        .fold(0.0, |m: f64, v| if v.abs() > m.abs() + 1e-9 { v } else { m });
    let axis = scale(axis, largest.signum());
    let across = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = unit(cross(axis, across));
    let y = cross(axis, x);
    // 円の当てはめ: |p − c|² = r² を最小二乗で解く（重心からの座標で）
    let count = face.pos.len() as f64;
    let mean = scale(face.pos.iter().fold([0.0; 3], |s, &p| add(s, p)), 1.0 / count);
    let flat: Vec<[f64; 2]> = face
        .pos
        .iter()
        .map(|&p| [dot(sub(p, mean), x), dot(sub(p, mean), y)])
        .collect();
    let (mut xx, mut xy, mut yy, mut xr, mut yr, mut rr) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &[u, v] in &flat {
        let q = u * u + v * v;
        (xx, xy, yy) = (xx + u * u, xy + u * v, yy + v * v);
        (xr, yr, rr) = (xr + u * q, yr + v * q, rr + q);
    }
    let det = xx * yy - xy * xy;
    if det <= 1e-14 * (xx + yy).powi(2) {
        return None;
    }
    let c = [
        (xr * yy - yr * xy) / (2.0 * det),
        (yr * xx - xr * xy) / (2.0 * det),
    ];
    let radius = (rr / count + c[0] * c[0] + c[1] * c[1]).sqrt();
    let off = |p: &[f64; 2]| ((p[0] - c[0]).hypot(p[1] - c[1]) - radius).abs();
    if flat.iter().any(|p| off(p) > 1e-3 * radius + 1e-6 * size) {
        return None;
    }
    Some(Cylinder {
        point: along(along(mean, x, c[0]), y, c[1]),
        direction: axis,
        radius,
    })
}

/// 取り込んだメッシュを面に分けたもの。
pub struct MeshBody {
    pub mesh: Triangles,
    pub faces: Vec<FaceMesh>,
    pub edges: Vec<TopoEdge>,
    pub cylinders: HashMap<usize, Cylinder>,
    pub tol: Tolerance,
}

pub fn mesh_body(mesh: &Triangles, smooth: bool) -> Result<MeshBody> {
    let mesh = mesh.cleaned()?;
    let size = mesh.size().max(1e-9);
    let shared = shared_edges(&mesh.tri);
    let face_of = segment(&mesh, &shared, smooth);
    let mut triangles = vec![Vec::new(); face_of.iter().max().map_or(0, |m| m + 1)];
    for (&t, &f) in mesh.tri.iter().zip(&face_of) {
        triangles[f].push(t);
    }
    let faces: Vec<FaceMesh> = triangles.iter().map(|t| cut_out(&mesh.pos, t)).collect();
    let round = faces.iter().enumerate();
    let cylinders = round.filter_map(|(i, f)| Some((i, cylinder(f, size)?))).collect();
    let tol = Tolerance {
        curved: 1e-4 * size,
        flat: 1e-5 * size,
    };
    let mut between: BTreeMap<(usize, usize), Vec<[P3; 2]>> = BTreeMap::new();
    for &(t1, t2, a, b) in &shared {
        let (f, g) = (face_of[t1], face_of[t2]);
        if f != g {
            let segment = [mesh.pos[a], mesh.pos[b]];
            between.entry((f.min(g), f.max(g))).or_default().push(segment);
        }
    }
    let edges = between.into_iter().flat_map(|(faces, segments)| {
        let parts = chains(segments, tol.curved).into_iter();
        parts.map(move |c| TopoEdge::between(faces, c))
    });
    Ok(MeshBody {
        edges: edges.collect(),
        mesh,
        faces,
        cylinders,
        tol,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// 半径 5・高さ 10 の円柱を n 角柱にしたメッシュ（三角形ごとに頂点を持つ。STL と同じ）。
    fn cylinder_mesh(n: usize) -> Triangles {
        let at = |i: usize, z: f64| {
            let (s, c) = (TAU * (i % n) as f64 / n as f64).sin_cos();
            [5.0 * c, 5.0 * s, z]
        };
        let mut pos: Vec<P3> = Vec::new();
        for i in 0..n {
            let (a, b, c, d) = (at(i, 0.0), at(i + 1, 0.0), at(i + 1, 10.0), at(i, 10.0));
            pos.extend([a, b, c, a, c, d, [0.0, 0.0, 0.0], b, a, [0.0, 0.0, 10.0], d, c]);
        }
        let tri = (0..pos.len() / 3)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        Triangles { pos, tri }
    }

    #[test]
    fn a_cylinder_becomes_a_side_and_two_caps() {
        let body = mesh_body(&cylinder_mesh(48), false).unwrap();
        assert_eq!(
            (body.faces.len(), body.edges.len(), body.cylinders.len()),
            (3, 2, 1)
        );
        let c = body.cylinders.values().next().unwrap();
        assert!((c.radius - 5.0).abs() < 1e-9 && (c.direction[2] - 1.0).abs() < 1e-9);
        let polygon = 0.5 * 48.0 * 25.0 * (TAU / 48.0).sin();
        assert!((body.mesh.volume() - polygon * 10.0).abs() < 1e-6);
    }

    #[test]
    fn a_coarse_prism_keeps_its_flat_sides() {
        assert_eq!(mesh_body(&cylinder_mesh(6), false).unwrap().faces.len(), 8);
    }

    #[test]
    fn stored_text_round_trips_and_broken_text_is_refused() {
        let mesh = cylinder_mesh(8);
        let text = mesh.encode().unwrap();
        let again = Triangles::decode(&text).unwrap();
        assert_eq!(again.tri, mesh.tri);
        assert!(again
            .pos
            .iter()
            .zip(&mesh.pos)
            .all(|(a, b)| distance(*a, *b) < 1e-5));
        for bad in ["", "AAAA", &text[..text.len() / 2], &pack(b"AGM1....").unwrap()] {
            assert!(Triangles::decode(bad).is_err());
        }
    }
}
