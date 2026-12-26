//! 位相: 頂点・エッジ・面のつながり。
//!
//! ```text
//! Body ─ Shell ─ Face ─ Loop ─ Coedge ─ Edge ─ Vertex
//!                 │                      │       │
//!              Surface                 Curve    点      ← 幾何
//! ```
//!
//! 面は輪で縁取られ、輪はエッジを向きつきで使う（[`Coedge`]）。閉じた立体では、どのエッジもちょうど 2 回、
//! 逆向きに使われる。この 1 つの決まりが、面のつながりのほとんどすべてを表す。

pub mod check;

use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::geom::{Curve, Surface};
use crate::math::*;
use crate::query::locate::{enclosed, Patch, Place, Span};
use crate::query::mass;

/// 番号の型。面の番号でエッジを引くような取り違えを、コンパイラに見つけさせる。
macro_rules! id {
    ($($(#[$doc:meta])* $name:ident),*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u32);
        impl $name {
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    )*};
}
id!(
    /// 頂点の番号
    VertexId,
    /// エッジの番号
    EdgeId,
    /// 面の番号
    FaceId
);

/// 曲線を `range.0` から `range.1` まで進む線（減る向きでもよい）。両端が同じ頂点なら閉じた線（円）。
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub curve: Curve,
    pub range: (f64, f64),
    pub ends: [VertexId; 2],
}

impl Edge {
    /// s は始点 0 → 終点 1。
    pub fn point(&self, s: f64) -> P3 {
        self.curve.point(self.range.0 + (self.range.1 - self.range.0) * s)
    }
}

/// 輪がエッジを使う 1 回分。`forward` でなければ逆にたどる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coedge {
    pub edge: EdgeId,
    pub forward: bool,
}

/// 曲面のうち、輪で囲まれた部分。
///
/// 輪は、外から見て材料のある側（面の内側）を左に見て進む。平面の面では先頭の輪が外形。円筒を一周する面には
/// 外形も継ぎ目も無く、上下の 2 つの輪で縁取る。まるごとの球やトーラスには、輪が無い。
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub surface: Surface,
    /// 立体の外向きが、曲面の法線と逆か（穴の壁など）
    pub flipped: bool,
    pub loops: Vec<Vec<Coedge>>,
}

/// 閉じた立体。作ったあとは変わらない。
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    vertices: Vec<P3>,
    edges: Vec<Edge>,
    faces: Vec<Face>,
    shells: Vec<Vec<FaceId>>,
}

impl Body {
    pub fn vertices(&self) -> &[P3] {
        &self.vertices
    }

    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    pub fn faces(&self) -> &[Face] {
        &self.faces
    }

    /// つながった面の組。
    pub fn shells(&self) -> &[Vec<FaceId>] {
        &self.shells
    }

    pub fn vertex(&self, id: VertexId) -> P3 {
        self.vertices[id.index()]
    }

    pub fn edge(&self, id: EdgeId) -> &Edge {
        &self.edges[id.index()]
    }

    /// エッジを、縁の一部として。
    pub fn span(&self, id: EdgeId) -> Span<'_> {
        let e = self.edge(id);
        Span::new(&e.curve, e.range, e.ends.map(|v| self.vertex(v)))
    }

    /// 輪がエッジを使う向きにそろえた、縁の一部。
    pub fn run(&self, c: Coedge) -> Span<'_> {
        let own = self.span(c.edge);
        match c.forward {
            true => own,
            false => Span::new(own.curve, (own.range.1, own.range.0), [own.ends[1], own.ends[0]]),
        }
    }

    /// 大きさを見積もるための点: エッジの途中と、縁からふくらむ面の途中。
    pub fn outline(&self) -> Vec<P3> {
        let quarters = |e: &Edge| [0.0, 0.25, 0.5, 0.75, 1.0].map(|s| e.point(s));
        let mut out: Vec<P3> = self.edges.iter().flat_map(quarters).collect();
        for (i, face) in self.faces.iter().enumerate() {
            let Some(whole) = face.surface.bounds() else {
                continue;
            };
            // 箱の中心から、箱の面の真ん中へ向かう点を、面の上へ寄せる
            let patch = Patch::new(self, FaceId(i as u32));
            for (k, side) in [0, 1, 2].into_iter().flat_map(|k| [(k, whole.lo), (k, whole.hi)]) {
                let mut p = scale(add(whole.lo, whole.hi), 0.5);
                p[k] = side[k];
                let p = along(p, face.surface.normal(p), -face.surface.height(p));
                if patch.locate(p) != Place::Out {
                    out.push(p);
                }
            }
        }
        out
    }

    /// 面の上の点（どれか 1 つ）。
    pub fn point_on(&self, id: FaceId) -> P3 {
        let face = &self.faces[id.index()];
        match face.loops.first() {
            Some(l) => self.vertex(self.ends(l[0])[0]),
            None => face.surface.point([0.0, 0.0]),
        }
    }

    /// Coedge の進む向きでの、始点と終点。
    pub fn ends(&self, c: Coedge) -> [VertexId; 2] {
        let [a, b] = self.edge(c.edge).ends;
        if c.forward {
            [a, b]
        } else {
            [b, a]
        }
    }

    /// 離れた固まりごとに分ける。2 つ目の値は、面ごとの元の番号。中の空洞は、囲んでいる固まりに付ける。
    pub fn lumps(&self) -> Result<Vec<(Body, Vec<FaceId>)>> {
        let part = |shells: Vec<usize>| {
            let faces: Vec<FaceId> = shells
                .iter()
                .flat_map(|&s| self.shells[s].iter().copied())
                .collect();
            let own = faces.iter().map(|id| self.faces[id.index()].clone()).collect();
            Ok((self.draft_of(own).0.finish()?, faces))
        };
        check::nesting(self)
            .map_err(Error::Broken)?
            .into_iter()
            .map(part)
            .collect()
    }

    /// いくつかの立体を、合わせずに 1 つに集める。面は渡した順に並ぶ。どれも検査を通った立体で、互いに食い込んでいないこと
    /// （触れていてもよい。触れた所は、面が 2 枚重なったままになる）。
    pub fn gathered<'a>(bodies: impl IntoIterator<Item = &'a Body>) -> Body {
        let mut all = Draft::default();
        for body in bodies {
            let (vertices, edges) = (all.vertices.len() as u32, all.edges.len() as u32);
            all.vertices.extend(&body.vertices);
            all.edges.extend(body.edges.iter().cloned().map(|mut e| {
                e.ends = e.ends.map(|v| VertexId(v.0 + vertices));
                e
            }));
            all.faces.extend(body.faces.iter().cloned().map(|mut f| {
                f.loops.iter_mut().flatten().for_each(|c| c.edge.0 += edges);
                f
            }));
        }
        Body::unchecked(all)
    }

    /// この立体のエッジを使う面だけを集めた、作りかけの立体と、エッジごとの元のエッジ。
    pub fn draft_of(&self, faces: Vec<Face>) -> (Draft, Vec<EdgeId>) {
        let (mut draft, mut edges, mut vertices) = (Draft::default(), HashMap::new(), HashMap::new());
        let mut from = Vec::new();
        for mut face in faces {
            for c in face.loops.iter_mut().flatten() {
                c.edge = *edges.entry(c.edge).or_insert_with(|| {
                    from.push(c.edge);
                    let e = self.edge(c.edge);
                    let mut place = |v| *vertices.entry(v).or_insert_with(|| draft.vertex(self.vertex(v)));
                    let ends = e.ends.map(&mut place);
                    draft.edge(e.curve.clone(), e.range, ends)
                });
            }
            draft.faces.push(face);
        }
        (draft, from)
    }

    /// エッジごとの、両側の面。先が、エッジを正の向きに使う面。
    pub fn sides(&self) -> Vec<[FaceId; 2]> {
        let mut out = vec![[FaceId(u32::MAX); 2]; self.edges.len()];
        for (i, face) in self.faces.iter().enumerate() {
            for c in face.loops.iter().flatten() {
                out[c.edge.index()][usize::from(!c.forward)] = FaceId(i as u32);
            }
        }
        out
    }
}

/// 作りかけの立体。部品を足していき、[`Draft::finish`] で検査を通ったものだけが [`Body`] になる。
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub vertices: Vec<P3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
}

impl Draft {
    pub fn vertex(&mut self, p: P3) -> VertexId {
        self.vertices.push(p);
        VertexId(self.vertices.len() as u32 - 1)
    }

    pub fn edge(&mut self, curve: Curve, range: (f64, f64), ends: [VertexId; 2]) -> EdgeId {
        self.edges.push(Edge { curve, range, ends });
        EdgeId(self.edges.len() as u32 - 1)
    }

    pub fn face(&mut self, surface: Surface, flipped: bool, loops: Vec<Vec<Coedge>>) -> FaceId {
        self.faces.push(Face {
            surface,
            flipped,
            loops,
        });
        FaceId(self.faces.len() as u32 - 1)
    }

    /// 検査して立体にする。
    pub fn finish(self) -> Result<Body> {
        self.finish_after(|_| Ok(()))
    }

    /// 面が全部裏返しかもしれない形を、表に直して立体にする。2 つ目の値は、裏返しだったか。
    pub fn righted(mut self) -> Result<(Body, bool)> {
        check::references(&self).map_err(Error::Broken)?;
        let body = Body::unchecked(self.clone());
        let volume: f64 = (body.shells.iter().map(|s| mass::shell_volume(&body, s, false))).sum();
        let is_inverted = volume < 0.0;
        if is_inverted {
            for face in &mut self.faces {
                face.flipped = !face.flipped;
                for l in &mut face.loops {
                    l.reverse();
                    l.iter_mut().for_each(|c| c.forward = !c.forward);
                }
            }
        }
        Ok((self.finish()?, is_inverted))
    }

    /// 検査して立体にする。入力のせいで作れない形を、カーネルの間違いと取り違えないように、先に `refuse` で断る。
    pub fn finish_after(self, refuse: impl Fn(&Body) -> Result<()>) -> Result<Body> {
        // 番号が範囲の中にあることだけは、つながりをたどる前に確かめる
        check::references(&self).map_err(Error::Broken)?;
        let mut body = Body::unchecked(self);
        body.put_outlines_first();
        refuse(&body)?;
        match check::problems(&body).as_slice() {
            [] => Ok(body),
            found => Err(Error::Broken(found.join(" / "))),
        }
    }
}

impl Body {
    /// 平らな面の先頭の輪を、外形にする。作る側は、輪の順番を気にしなくてよい。
    fn put_outlines_first(&mut self) {
        for i in 0..self.faces.len() {
            let face = &self.faces[i];
            if face.loops.len() < 2 || !matches!(face.surface, Surface::Plane(_)) {
                continue;
            }
            let is_outline =
                |l: &Vec<Coedge>| enclosed(self, FaceId(i as u32), l).is_some_and(|area| area > 0.0);
            if let Some(k) = face.loops.iter().position(is_outline) {
                self.faces[i].loops[..=k].rotate_right(1);
            }
        }
    }
}

/// まだ検査していない立体。外へ出してよいのは [`Draft::finish`] を通ったものだけなので、このファイルの中だけで使う。
impl Body {
    fn unchecked(draft: Draft) -> Body {
        let shells = shells(&draft);
        let Draft {
            vertices,
            edges,
            faces,
        } = draft;
        Body {
            vertices,
            edges,
            faces,
            shells,
        }
    }
}

/// エッジを共有してつながった面の組。
fn shells(draft: &Draft) -> Vec<Vec<FaceId>> {
    let mut users = vec![Vec::new(); draft.edges.len()];
    let edges_of = |f: usize| draft.faces[f].loops.iter().flatten().map(|c| c.edge.index());
    for f in 0..draft.faces.len() {
        edges_of(f).for_each(|e| users[e].push(f));
    }
    let mut seen = vec![false; draft.faces.len()];
    let mut out = Vec::new();
    for seed in 0..draft.faces.len() {
        let (mut shell, mut stack) = (Vec::new(), vec![seed]);
        while let Some(f) = stack.pop() {
            if !std::mem::replace(&mut seen[f], true) {
                shell.push(FaceId(f as u32));
                stack.extend(edges_of(f).flat_map(|e| &users[e]));
            }
        }
        if !shell.is_empty() {
            shell.sort_unstable();
            out.push(shell);
        }
    }
    out
}

/// 中身を人が読める形で書く（`cargo run -p agentcad-brep --example tour`）。
impl std::fmt::Display for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let point = |p: P3| {
            let [x, y, z] = p.map(tidy);
            format!("({x}, {y}, {z})")
        };
        for (i, &p) in self.vertices.iter().enumerate() {
            writeln!(f, "vertex {i}  {}", point(p))?;
        }
        for (i, e) in self.edges.iter().enumerate() {
            let kind = e.curve.describe();
            writeln!(f, "edge {i}  {kind:<6}  v{} -> v{}", e.ends[0].0, e.ends[1].0)?;
        }
        for (i, face) in self.faces.iter().enumerate() {
            let kind = face.surface.describe();
            let sign = |c: &Coedge| format!("{}e{}", if c.forward { '+' } else { '-' }, c.edge.0);
            let loops = face.loops.iter().map(|l| {
                let steps: Vec<String> = l.iter().map(sign).collect();
                format!("[{}]", steps.join(" "))
            });
            let loops = loops.collect::<Vec<_>>().join(" ");
            let side = if face.flipped { " flipped" } else { "" };
            writeln!(f, "face {i}  {kind}{side}  {loops}")?;
        }
        Ok(())
    }
}
