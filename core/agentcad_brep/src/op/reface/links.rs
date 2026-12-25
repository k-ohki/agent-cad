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
//! 両隣が出会ったあとも残る縁（触れる線）が 2 本なら、その 2 本を 1 本にまとめる。ほかの縁は 1 点に縮む。
//! 角の球のように触れる線が無い面は、まるごと 1 点に縮む。
//!
//! 無くなる面は 2 通りある。曲面そのものがつぶれる面（丸み）では、触れる線は、残る面へなめらかに続く縁。曲面は残っても、
//! 動かすと縁の長さが無くなる面（小さな面取り）では、長さの残る縁。

use super::Surfaces;
use crate::error::{Error, Result};
use crate::math::*;
use crate::query::fold::fold;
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

/// 無くなる面を決めるもの。
pub struct Fading<'a> {
    pub surfaces: &'a Surfaces,
    /// 面ごとの、曲面が残っていても無くすか
    pub spent_faces: &'a [bool],
    /// 長さの無くなった縁
    pub spent_edges: &'a [bool],
    /// 呼ぶ側が、無くなると確かめた面
    pub known: &'a [FaceId],
}

impl Fading<'_> {
    fn is_gone(&self, f: usize) -> bool {
        self.surfaces[f].is_none() || self.spent_faces[f]
    }

    /// 無くなる面の、一緒に縮めるまとまり。縁を使い切った面が続いて並べば（短い辺が続く所）、まとめて 1 本に縮む。
    fn runs(&self, body: &Body, sides: &[[FaceId; 2]]) -> Vec<Vec<FaceId>> {
        let mut runs: Vec<Vec<FaceId>> = Vec::new();
        for f in (0..body.faces().len()).filter(|&f| self.is_gone(f)) {
            let own = FaceId(f as u32);
            let touches = |run: &Vec<FaceId>| {
                let mut around = body.faces()[f].loops.iter().flatten();
                around.any(|c| self.is_inside(run, own, c.edge, sides))
            };
            let (near, mut apart): (Vec<_>, Vec<_>) = runs.into_iter().partition(touches);
            apart.push(near.into_iter().flatten().chain([own]).collect());
            runs = apart;
        }
        runs
    }

    /// 面 `own` の縁が、まとまりの中のほかの面へ、長さを残したまま続くか。
    fn is_inside(&self, run: &[FaceId], own: FaceId, edge: EdgeId, sides: &[[FaceId; 2]]) -> bool {
        let [a, b] = sides[edge.index()];
        let other = if a == own { b } else { a };
        let is_spent = |f: FaceId| self.spent_faces[f.index()];
        other != own
            && run.contains(&other)
            && is_spent(own)
            && is_spent(other)
            && !self.spent_edges[edge.index()]
    }

    /// 縁を使い切った面が、本当に隠れたか。両隣の出会う所が、出っ張った面ではその面より内側、へこんだ面では外側にあるはず。
    /// そうでなければ、立体が裏返るほど動かしている。`place` は、頂点の行き先。
    pub fn is_hidden(&self, body: &Body, place: impl Fn(VertexId) -> Option<P3>) -> bool {
        let sides = body.sides();
        let is_found = |&f: &usize| self.spent_faces[f] && !self.known.contains(&FaceId(f as u32));
        (0..self.surfaces.len()).filter(is_found).all(|f| {
            let face = &body.faces()[f];
            let Some(surface) = &self.surfaces[f] else {
                return true;
            };
            let around = || face.loops.iter().flatten();
            // 隠した両隣との縁（触れる線。無ければ、まわりの全部）
            let is_whole = around().all(|c| self.spent_edges[c.edge.index()]);
            let bends: Vec<f64> = around()
                .filter(|c| is_whole || !self.spent_edges[c.edge.index()])
                .map(|c| fold(body, c.edge, sides[c.edge.index()]).bend)
                .collect();
            let is_convex = bends.iter().all(|&b| b > 0.0);
            let outward = if face.flipped { -1.0 } else { 1.0 };
            let beyond = |p: P3| surface.height(p) * outward * if is_convex { 1.0 } else { -1.0 };
            (is_convex || bends.iter().all(|&b| b < 0.0))
                && around()
                    .filter_map(|&c| place(body.ends(c)[0]))
                    .all(|p| beyond(p) < JOINT)
        })
    }
}

pub struct Links {
    /// 頂点ごとの、まとまった先の頂点
    vertices: Vec<usize>,
    edges: Vec<Fate>,
}

impl Links {
    pub fn new(body: &Body, fading: &Fading) -> Result<Links> {
        let mut links = Links {
            vertices: (0..body.vertices().len()).collect(),
            edges: vec![Fate::Kept; body.edges().len()],
        };
        let sides = body.sides();
        for run in fading.runs(body, &sides) {
            let is_contact = |&(own, c): &(FaceId, &Coedge)| {
                let [a, b] = sides[c.edge.index()];
                let other = if a == own { b } else { a };
                let p = body.edge(c.edge).point(0.5);
                let normal = |f: FaceId| body.faces()[f.index()].surface.normal(p);
                let is_left = match fading.spent_faces[own.index()] {
                    true => !fading.spent_edges[c.edge.index()],
                    false => norm(cross(normal(own), normal(other))) < 1e-6,
                };
                is_left && !fading.is_gone(other.index())
            };
            let around = |&f: &FaceId| {
                let all = body.faces()[f.index()].loops.iter().flatten();
                all.map(move |c| (f, c))
            };
            // まとまりの中の縁は、どの残る面からも使われない
            let is_outer = |&(own, c): &(FaceId, &Coedge)| !fading.is_inside(&run, own, c.edge, &sides);
            let (contacts, rest): (Vec<_>, Vec<_>) =
                run.iter().flat_map(around).filter(is_outer).partition(is_contact);
            for (_, c) in rest {
                links.edges[c.edge.index()] = Fate::Gone;
                let [a, b] = body.edge(c.edge).ends;
                links.join(a, b);
            }
            match contacts[..] {
                [] => {}
                [(_, a), (_, b)] => {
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
