//! 表示用のメッシュとエッジ。

use solidcore_tess::MeshTolerance;

use crate::curve2::{Segment, P2};
use crate::error::{Context, Error, Result};
use crate::facemesh::FaceMesh;
use crate::origins::{self, Origin, Revolved, Section, Swept, Tolerance};
use crate::profile::Frame;
use crate::solid::Shape;
use crate::vec3::{add, norm, scale, sub, P3};

/// 面のまとまりの境のエッジ。記録のエッジ（円は半円 2 本など）を、つながる限り 1 本にしたもの。
pub struct Edge {
    pub points: Vec<P3>,
    /// 隣り合う 2 面の番号（昇順）。
    pub faces: (u32, u32),
    pub records: Vec<usize>,
}

/// 立体の表示用のメッシュ（ワールドの座標）。面ごとの頂点・三角形と、エッジの折れ線。
pub struct Mesh {
    pub faces: Vec<FaceMesh>,
    pub edges: Vec<Edge>,
}

impl Mesh {
    /// `chord` は弦誤差、`angle` は角度の許容値（rad）、`weld` は同じ点とみなす距離。
    pub fn new(shape: &Shape, origin: P3, chord: f64, angle: Option<f64>, weld: f64) -> Result<Mesh> {
        let tolerance = MeshTolerance { chord, angle };
        let (plan, _) =
            solidcore_tess::plan(&shape.record, &tolerance, shape.size()).context("tessellate")?;
        let (mesh, refused) = plan.evaluate();
        if !refused.is_empty() {
            let message = format!("tessellate: 分割できない面があります {refused:?}");
            return Err(Error::new(message));
        }
        let group = |face: u32| shape.groups.of_record[face as usize];
        let edges = mesh
            .edges
            .iter()
            .zip(&mesh.edge_faces)
            .enumerate()
            .filter_map(|(i, (line, faces))| {
                // 面のまとまりの中のエッジと継ぎ目（両側が同じ面）は、選べるエッジにしない
                let [a, b] = faces[..] else { return None };
                let (a, b) = (group(a), group(b));
                (a != b && line.len() >= 2).then(|| Edge {
                    points: line.iter().map(|p| add([p.x, p.y, p.z], origin)).collect(),
                    faces: (a.min(b), a.max(b)),
                    records: vec![i],
                })
            });
        let edges = join_edges(edges.collect(), 1e-7 * shape.size().max(1.0));

        let positions: Vec<P3> = mesh
            .positions
            .iter()
            .map(|p| add([p.x, p.y, p.z], origin))
            .collect();
        let mut triangles = vec![Vec::new(); shape.groups.count];
        for (tri, &face) in mesh.triangles.iter().zip(&mesh.tri_face) {
            triangles[group(face) as usize].push(tri.map(|i| i as usize));
        }
        let faces = triangles
            .iter()
            .map(|tri| FaceMesh::cut_out(&positions, tri, weld))
            .collect();
        Ok(Mesh { faces, edges })
    }
}

impl Mesh {
    /// 平面 `frame` の断面を法線の向きに `distance` だけ押し出した立体としての、面ごとの由来。
    pub fn extrude_origins(
        &self,
        frame: Frame,
        section: &Section,
        distance: f64,
        tol: Tolerance,
    ) -> Vec<Origin> {
        let origin = |face| origins::extrude(face, frame, distance, section, tol);
        self.faces.iter().map(origin).collect()
    }

    /// 平面ごとの断面を順に通る立体としての、面ごとの由来（[`origins::between`]）。
    pub fn between_origins(&self, levels: &[(Frame, Section)], tol: Tolerance) -> Vec<Origin> {
        let origin = |face| origins::between(face, levels, tol);
        self.faces.iter().map(origin).collect()
    }

    /// 断面の座標の 2 点を通る軸のまわりに `angle` rad 回した立体としての、面ごとの由来。
    pub fn revolve_origins(
        &self,
        frame: Frame,
        section: &Section,
        axis: [P2; 2],
        angle: f64,
        tol: Tolerance,
    ) -> Vec<Origin> {
        let revolved = Revolved::new(frame, section, axis, angle);
        self.faces.iter().map(|face| revolved.of(face, tol)).collect()
    }

    /// 経路の始点に置いた断面（平面 `frame`）を経路に沿って掃引した立体としての、面ごとの由来。
    pub fn sweep_origins(
        &self,
        frame: Frame,
        section: &Section,
        path_frame: Frame,
        path: &[Segment],
        tol: Tolerance,
    ) -> Vec<Origin> {
        let swept = Swept {
            frame,
            section,
            path_frame,
            path,
        };
        swept.origins(&self.faces, tol)
    }
}

/// 折れ線の線分の中点のうち、全体の真ん中にいちばん近いもの（必ず線の上にある）。
fn middle_point(points: &[P3]) -> P3 {
    let middles: Vec<P3> = points.windows(2).map(|w| scale(add(w[0], w[1]), 0.5)).collect();
    let count = middles.len() as f64;
    let center = middles
        .iter()
        .fold([0.0; 3], |sum, &p| add(sum, p))
        .map(|v| v / count);
    middles
        .iter()
        .copied()
        .min_by(|&a, &b| norm(sub(a, center)).total_cmp(&norm(sub(b, center))))
        .unwrap_or(center)
}

/// 同じ 2 面の間で端がつながるエッジを 1 本の折れ線にまとめる。
fn join_edges(edges: Vec<Edge>, tol: f64) -> Vec<Edge> {
    let mut joined: Vec<Edge> = Vec::new();
    let mut rest: Vec<Option<Edge>> = edges.into_iter().map(Some).collect();
    for i in 0..rest.len() {
        let Some(mut edge) = rest[i].take() else { continue };
        // 1 本つなぐたびに端が変わるので、つながるものが無くなるまで見直す
        while let Some(next) = rest[i + 1..].iter_mut().find_map(|slot| {
            let touches = slot.as_ref().is_some_and(|other| edge.touches(other, tol));
            touches.then(|| slot.take()).flatten()
        }) {
            edge.join(next, tol);
        }
        joined.push(edge);
    }
    joined
}

impl Edge {
    /// 線の上の代表点。
    pub fn middle(&self) -> P3 {
        middle_point(&self.points)
    }

    fn ends(&self) -> (P3, P3) {
        (self.points[0], self.points[self.points.len() - 1])
    }

    fn touches(&self, other: &Edge, tol: f64) -> bool {
        let ((a0, a1), (b0, b1)) = (self.ends(), other.ends());
        self.faces == other.faces
            && !near(a0, a1, tol) // 閉じたエッジにはつながない
            && [(a0, b0), (a0, b1), (a1, b0), (a1, b1)].iter().any(|&(p, q)| near(p, q, tol))
    }

    /// `touches` を満たす `other` をつなぐ。
    fn join(&mut self, mut other: Edge, tol: f64) {
        let ((head, tail), (start, end)) = (self.ends(), other.ends());
        if !(near(tail, start, tol) || near(tail, end, tol)) {
            self.points.reverse();
            debug_assert!(near(head, start, tol) || near(head, end, tol));
        }
        if !near(self.ends().1, start, tol) {
            other.points.reverse();
        }
        self.points.extend(other.points.drain(1..));
        self.records.append(&mut other.records);
    }
}

fn near(p: P3, q: P3, tol: f64) -> bool {
    (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>() < tol * tol
}
