//! 段 1: 無くなる面を縮めたあとの、つながり。
//!
//! ```text
//!     面 A                     面 A
//!  ──────────  触れる線
//!   丸み（無くなる）    →    ──────────  1 本になる
//!  ──────────  触れる線
//!     面 B                     面 B
//! ```
//!
//! 残る面に、なめらかに触れている縁（触れる線）が 2 本なら、その 2 本を 1 本にまとめる。ほかの縁は 1 点に縮む。
//! 角の球のように触れる線が無い面は、まるごと 1 点に縮む。

use super::Surfaces;
use crate::error::{Error, Result};
use crate::math::*;
use crate::topo::{Body, Coedge, EdgeId, FaceId, VertexId};

/// 縮めたあとの、エッジの行き先。
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Kept,
    /// 1 点に縮む
    Gone,
    /// ほかのエッジにまとまる。`same` は向きが同じか
    Joined {
        into: EdgeId,
        same: bool,
    },
}

pub struct Links {
    /// 頂点ごとの、まとまった先の頂点
    vertices: Vec<usize>,
    edges: Vec<Fate>,
}

impl Links {
    pub fn new(body: &Body, surfaces: &Surfaces) -> Result<Links> {
        let mut links = Links {
            vertices: (0..body.vertices().len()).collect(),
            edges: vec![Fate::Kept; body.edges().len()],
        };
        let sides = body.sides();
        for (i, face) in body.faces().iter().enumerate() {
            if surfaces[i].is_some() {
                continue;
            }
            let own = FaceId(i as u32);
            let is_contact = |c: &&Coedge| {
                let [a, b] = sides[c.edge.index()];
                let other = if a == own { b } else { a };
                let p = body.edge(c.edge).point(0.5);
                let next = &body.faces()[other.index()].surface;
                surfaces[other.index()].is_some()
                    && norm(cross(face.surface.normal(p), next.normal(p))) < 1e-6
            };
            let (contacts, rest): (Vec<&Coedge>, Vec<&Coedge>) =
                face.loops.iter().flatten().partition(is_contact);
            for c in rest {
                links.edges[c.edge.index()] = Fate::Gone;
                let [a, b] = body.edge(c.edge).ends;
                links.join(a, b);
            }
            match contacts[..] {
                [] => {}
                [a, b] => {
                    links.edges[b.edge.index()] = Fate::Joined {
                        into: a.edge,
                        same: a.forward != b.forward,
                    };
                    // 面のまわりを回ると、2 本は逆の向きに進む
                    let ([p, q], [r, s]) = (body.ends(*a), body.ends(*b));
                    links.join(p, s);
                    links.join(q, r);
                }
                _ => return Err(Error::Unsupported("面が無くなるほど大きな動かし方")),
            }
        }
        Ok(links)
    }

    fn join(&mut self, a: VertexId, b: VertexId) {
        let (a, b) = (self.vertices[a.index()], self.vertices[b.index()]);
        let whole = self.vertices.iter_mut();
        whole.filter(|v| **v == b).for_each(|v| *v = a);
    }

    pub fn vertex(&self, v: VertexId) -> usize {
        self.vertices[v.index()]
    }

    /// ほかの頂点とまとまっていないか。
    pub fn is_alone(&self, v: usize) -> bool {
        self.vertices.iter().filter(|&&w| w == v).count() == 1
    }

    /// まとまった頂点の真ん中。
    pub fn middle(&self, body: &Body, v: usize) -> P3 {
        let own: Vec<P3> = (0..self.vertices.len())
            .filter(|&w| self.vertices[w] == v)
            .map(|w| body.vertices()[w])
            .collect();
        scale(
            own.iter().fold([0.0; 3], |sum, &p| add(sum, p)),
            1.0 / own.len() as f64,
        )
    }

    /// ほかのエッジが、このエッジにまとまったか。
    pub fn is_joined(&self, e: EdgeId) -> bool {
        let into_this = |f: &Fate| matches!(f, Fate::Joined { into, .. } if *into == e);
        self.edges.iter().any(into_this)
    }

    /// 縮めたあとの輪。
    pub fn left(&self, around: &[Coedge]) -> Vec<Coedge> {
        let turned = |c: &Coedge| match self.edges[c.edge.index()] {
            Fate::Kept => Some(*c),
            Fate::Gone => None,
            Fate::Joined { into, same } => Some(Coedge {
                edge: into,
                forward: c.forward == same,
            }),
        };
        around.iter().filter_map(turned).collect()
    }
}
