//! 表示用のメッシュ: 画面への送信、USD の写し、図面で使う。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::assembly::Component;
use crate::geom::{bounds, P3};
use crate::kernel::facemesh::{FaceMesh, TopoEdge};
use crate::kernel::Detail;
use crate::naming::TopoNames;
use crate::part::Body;

/// 次に作るメッシュの番号。
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default)]
pub struct DisplayMesh {
    /// 作るたびに変わる番号。画面は、番号が同じなら 1 つの形を使い回す（D163）。
    pub id: u64,
    pub positions: Vec<P3>,
    pub indices: Vec<[u32; 3]>,
    /// 三角形ごとの、面の番号。
    pub face_of_triangle: Vec<u32>,
    pub face_names: Vec<String>,
    /// エッジの線分。
    pub edges: Vec<[P3; 2]>,
    pub edge_of_segment: Vec<u32>,
    pub edge_names: Vec<String>,
    /// エッジの両側の面の番号。
    pub edge_faces: Vec<[u32; 2]>,
    /// アセンブリなら、部品の ID と、面ごとの部品の番号（断面図で、部品ごとに切り口を分ける。D92）。
    pub components: Vec<String>,
    pub component_of_face: Vec<u32>,
    /// 隙間の無い立体で、三角形が外を向いているか（取り込んだメッシュは分からないので false）。
    pub closed: bool,
    /// パートごとの名前: 頭に付く部品の ID（`<部品>/`。パートだけなら空）、エッジの番号の始まり、名前。
    names: Vec<(String, usize, Arc<TopoNames>)>,
}

impl DisplayMesh {
    pub fn of_body(body: &Body) -> DisplayMesh {
        DisplayMesh::made_of(body, body.shape.faces(), body.shape.edges())
    }

    /// 細かさを替えたもの。面・エッジの番号と名前は [`DisplayMesh::of_body`] と同じ。替えられない形は `None`。
    pub fn detailed(body: &Body, detail: Detail) -> Option<DisplayMesh> {
        let (faces, edges) = body.shape.detailed(detail)?;
        Some(DisplayMesh::made_of(body, &faces, &edges))
    }

    fn made_of(body: &Body, faces: &[FaceMesh], edges: &[TopoEdge]) -> DisplayMesh {
        let mut out = DisplayMesh {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            closed: body.shape.is_editable(),
            ..DisplayMesh::default()
        };
        for (i, face) in faces.iter().enumerate() {
            let first = out.positions.len();
            out.positions.extend(&face.pos);
            out.indices
                .extend(face.tri.iter().map(|t| t.map(|v| (v + first) as u32)));
            out.face_of_triangle.extend(face.tri.iter().map(|_| i as u32));
        }
        out.face_names = body.names.face_labels().to_vec();
        out.edge_names = body.names.edge_labels().to_vec();
        out.names.push((String::new(), 0, body.names.clone()));
        for (i, edge) in edges.iter().enumerate() {
            out.edges.extend(&edge.segments);
            out.edge_of_segment.extend(edge.segments.iter().map(|_| i as u32));
            out.edge_faces.push([edge.faces.0 as u32, edge.faces.1 as u32]);
        }
        out
    }

    /// 部品ごとのメッシュを、姿勢で置いて 1 つにまとめる（D72）。面・エッジの名前は `<部品の ID>/<パートでの名前>`
    /// （同じパートの部品どうしで区別できるように）。
    pub fn of_components<'a>(
        parts: impl IntoIterator<Item = (&'a Component, &'a DisplayMesh)>,
    ) -> DisplayMesh {
        let mut out = DisplayMesh {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            closed: true,
            ..DisplayMesh::default()
        };
        for (c, m) in parts {
            out.closed &= m.closed;
            let vertex = out.positions.len() as u32;
            let face = out.face_names.len() as u32;
            let edge = out.edge_names.len() as u32;
            let named = |name: &String| format!("{}/{name}", c.id);
            out.positions.extend(m.positions.iter().map(|&p| c.place(p)));
            out.indices
                .extend(m.indices.iter().map(|t| t.map(|v| v + vertex)));
            out.face_of_triangle
                .extend(m.face_of_triangle.iter().map(|f| f + face));
            out.face_names.extend(m.face_names.iter().map(named));
            out.edges.extend(m.edges.iter().map(|s| s.map(|p| c.place(p))));
            out.edge_of_segment
                .extend(m.edge_of_segment.iter().map(|e| e + edge));
            let parts = m.names.iter().cloned();
            out.names
                .extend(parts.map(|(p, first, n)| (named(&p), first + edge as usize, n)));
            out.edge_names.extend(m.edge_names.iter().map(named));
            out.edge_faces
                .extend(m.edge_faces.iter().map(|f| f.map(|i| i + face)));
            // サブアセンブリなら、中の部品ごとに分ける
            let part = out.components.len() as u32;
            if m.components.is_empty() {
                out.component_of_face.extend(m.face_names.iter().map(|_| part));
                out.components.push(c.id.clone());
            } else {
                out.component_of_face
                    .extend(m.component_of_face.iter().map(|i| i + part));
                out.components.extend(m.components.iter().map(named));
            }
        }
        out
    }

    /// 参照の指すエッジの番号。1 本に決まらなければ `None`。
    pub fn find_edge(&self, name: &str) -> Option<usize> {
        self.names.iter().find_map(|(prefix, first, names)| {
            let found = names.find_edges(name.strip_prefix(prefix.as_str())?).ok()?;
            match found.items[..] {
                [edge] => Some(first + edge),
                _ => None,
            }
        })
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// 外接箱 (最小, 最大)。空なら原点。
    pub fn bounds(&self) -> (P3, P3) {
        if self.positions.is_empty() {
            return ([0.0; 3], [0.0; 3]);
        }
        bounds(self.positions.iter().copied())
    }

    /// 三角形の頂点。
    pub fn triangles(&self) -> impl Iterator<Item = [P3; 3]> + '_ {
        self.indices.iter().map(|t| t.map(|i| self.positions[i as usize]))
    }
}
