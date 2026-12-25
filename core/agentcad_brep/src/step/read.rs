//! STEP の記録 → 立体。
//!
//! ほかのソフトの立体には、このカーネルには無い線がある。1 周する面の継ぎ目や、円筒を半分ずつに分ける線がそうで、どれも
//! 「両側が同じ曲面」の線になっている。まずそれを消し、残った線だけを両側の曲面から解き直す。
//!
//! ```text
//!  ╭──B──╮                              ╭──B──╮
//!  │  ┆  │  継ぎ目の行きと帰りをたどると   │     │   輪は A と B の 2 つになる
//!  ╰──A──╯  → 相棒の次へ飛び移る          ╰──A──╯
//! ```
//!
//! 1. 面・エッジ・頂点を集める（[`Raw`]）
//! 2. 丸みの面を、触れている壁から引き直す（[`super::roll`]）
//! 3. 両側が同じ曲面のエッジを消し、面をまとめる
//! 4. 通り抜けるだけになった頂点を消し、エッジをつなぐ（[`Strand`]）
//! 5. 頂点とエッジを、曲面に乗せ直す（[`super::mend`]）

use std::collections::HashMap;

use super::forms::{Aligned, Forms, Shape};
use super::mend::{self, Guide};
use super::p21::Record;
use super::roll::Ball;
use crate::error::{Error, Result};
use crate::geom::meet::{same, Near};
use crate::geom::{Curve, Surface};
use crate::math::*;
use crate::topo::{Body, Coedge, Draft, EdgeId, FaceId, VertexId};

pub struct Solid {
    pub body: Body,
    /// ファイルの面の番号ごとの、立体の面
    pub faces: Vec<(u64, FaceId)>,
}

/// これより近い頂点は、同じ点とみなす。
const SAME: f64 = 1e-5;

/// 輪がエッジを使う 1 回分: (エッジ, 正の向きか)。
type Use = (usize, bool);

/// `S` は曲面。集め終わるまでは [`Shape`]、丸みを引き直したあとは [`Surface`]。
struct RawFace<S> {
    entity: u64,
    surface: S,
    /// 立体の外が、曲面の法線と逆か（引き直す前は、ファイルの曲面の法線と逆か）
    flipped: bool,
    loops: Vec<Vec<Use>>,
}

struct RawEdge {
    guide: Guide,
    ends: [usize; 2],
}

/// ファイルに書いてあるとおりの立体。
struct Raw<S> {
    points: Vec<P3>,
    edges: Vec<RawEdge>,
    faces: Vec<RawFace<S>>,
}

/// 1 本につながるエッジの列。
struct Strand {
    uses: Vec<Use>,
}

fn odd(what: &str) -> Error {
    Error::File(format!("STEP: {what}"))
}

/// `MANIFOLD_SOLID_BREP` か `BREP_WITH_VOIDS`。
pub fn solid(forms: &Forms, id: u64) -> Result<Solid> {
    let raw = Raw::of(forms, id)?.rolled()?;
    let mut bounds = Bounds::EMPTY;
    let paths = raw.edges.iter().flat_map(|e| e.guide.path());
    paths
        .chain(raw.points.iter().copied())
        .for_each(|p| bounds.include(p));
    if raw.points.is_empty() {
        // 縁の無い球やトーラスだけの立体
        for b in raw.faces.iter().filter_map(|f| f.surface.bounds()) {
            bounds = bounds.join(&b);
        }
    }
    let near = Near {
        center: scale(add(bounds.lo, bounds.hi), 0.5),
        reach: distance(bounds.lo, bounds.hi).max(TOLERANCE),
    };
    raw.solved(near)
}

/// 読んでいる途中の、番号の対応。
struct Reading<'a> {
    forms: &'a Forms<'a>,
    raw: Raw<Shape>,
    points: HashMap<u64, usize>,
    /// エッジの番号 → エッジと、同じ向きか。`None` は長さの無いエッジ
    edges: HashMap<u64, Option<Use>>,
}

impl Raw<Shape> {
    fn of(forms: &Forms, id: u64) -> Result<Raw<Shape>> {
        let mut at = Reading {
            forms,
            raw: Raw {
                points: vec![],
                edges: vec![],
                faces: vec![],
            },
            points: HashMap::new(),
            edges: HashMap::new(),
        };
        let r = forms.file.record(id)?;
        at.shell(r.id(1)?, false)?;
        if r.kind == "BREP_WITH_VOIDS" {
            for id in r.ids(2)? {
                at.shell(id, false)?;
            }
        }
        at.raw.pair_up();
        Ok(at.raw)
    }

    /// 丸みの面を、触れている壁から引き直す。丸みに乗る丸みもあるので、壁の分かったものから順に決める。壁の見つからないものは、
    /// 書いてあるとおりの B スプラインにする。
    fn rolled(self) -> Result<Raw<Surface>> {
        let sides = self.sides()?;
        let mut known: Vec<Option<Aligned>> = Vec::with_capacity(self.faces.len());
        let mut balls: Vec<(usize, Ball)> = Vec::new();
        let mut frames = Vec::with_capacity(self.faces.len());
        for (i, f) in self.faces.into_iter().enumerate() {
            known.push(match f.surface {
                Shape::Known(own) => Some(own),
                Shape::Rolled(ball) => {
                    balls.push((i, ball));
                    None
                }
            });
            frames.push((f.entity, f.flipped, f.loops));
        }
        let settled = |i: usize, ball: &Ball, known: &[Option<Aligned>]| {
            let uses = || frames[i].2.iter().flatten();
            let beside = uses().filter_map(|&(edge, forward)| {
                let (wall, _) = known[sides[edge][usize::from(forward)]].as_ref()?;
                Some((wall, self.edges[edge].guide.path()))
            });
            let rim: Vec<P3> = uses().flat_map(|u| self.edges[u.0].guide.path()).collect();
            ball.between(&beside.collect::<Vec<_>>(), &rim)
        };
        loop {
            let before = balls.len();
            balls.retain(|(i, ball)| {
                known[*i] = settled(*i, ball, &known);
                known[*i].is_none()
            });
            if balls.len() == before {
                break;
            }
        }
        for (i, ball) in balls {
            known[i] = Some(ball.plain()?);
        }
        let faces = frames.into_iter().zip(known.into_iter().flatten());
        Ok(Raw {
            points: self.points,
            edges: self.edges,
            faces: faces
                .map(|((entity, flipped, loops), (surface, aligned))| RawFace {
                    entity,
                    surface,
                    flipped: flipped == aligned,
                    loops,
                })
                .collect(),
        })
    }
}

impl Reading<'_> {
    fn shell(&mut self, id: u64, flip: bool) -> Result<()> {
        let r = self.forms.file.record(id)?;
        match r.kind.as_str() {
            "ORIENTED_CLOSED_SHELL" => self.shell(r.id(2)?, flip == r.flag(3)),
            _ => r.ids(1)?.into_iter().try_for_each(|face| self.face(face, flip)),
        }
    }

    fn face(&mut self, id: u64, flip: bool) -> Result<()> {
        let r = self.forms.file.record(id)?;
        if r.kind == "ORIENTED_FACE" {
            return self.face(r.id(2)?, flip == r.flag(3));
        }
        let mut loops = Vec::new();
        for bound in r.ids(1)? {
            let b = self.forms.file.record(bound)?;
            let ring = self.forms.file.record(b.id(1)?)?;
            let mut uses = self.ring(ring)?;
            // 面を裏返せば、輪の回る向きも逆になる
            if b.flag(2) == flip {
                uses.reverse();
                uses.iter_mut().for_each(|u| u.1 = !u.1);
            }
            if !uses.is_empty() {
                loops.push(uses);
            }
        }
        let rim: Vec<P3> = loops
            .iter()
            .flatten()
            .flat_map(|u: &Use| self.raw.edges[u.0].guide.path())
            .collect();
        let surface = self.forms.surface(r.id(2)?, &rim)?;
        let flipped = r.flag(3) == flip;
        self.raw.faces.push(RawFace {
            entity: id,
            surface,
            flipped,
            loops,
        });
        Ok(())
    }

    fn ring(&mut self, r: &Record) -> Result<Vec<Use>> {
        match r.kind.as_str() {
            "EDGE_LOOP" => {
                let mut uses = Vec::new();
                for id in r.ids(1)? {
                    let turn = self.forms.file.record(id)?;
                    if let Some((edge, forward)) = self.edge(turn.id(3)?)? {
                        uses.push((edge, forward == turn.flag(4)));
                    }
                }
                Ok(uses)
            }
            // 縁の無い面の、形ばかりの輪
            "VERTEX_LOOP" => Ok(vec![]),
            "POLY_LOOP" => {
                let ids = r.ids(1)?;
                let mut uses = Vec::new();
                for (i, &a) in ids.iter().enumerate() {
                    let ends = [a, ids[(i + 1) % ids.len()]];
                    let [a, b] = [self.corner(ends[0])?, self.corner(ends[1])?];
                    let (p, q) = (self.raw.points[a], self.raw.points[b]);
                    if a != b {
                        let curve = Curve::Line {
                            origin: p,
                            direction: unit(sub(q, p)),
                        };
                        uses.push(self.added(Guide::new(curve, [p, q], false, true), [a, b]));
                    }
                }
                Ok(uses)
            }
            kind => Err(odd(&format!("{kind} の輪は読めません"))),
        }
    }

    /// 点の番号の頂点。同じ所にもう頂点があれば、それ。
    fn corner(&mut self, id: u64) -> Result<usize> {
        if let Some(&known) = self.points.get(&id) {
            return Ok(known);
        }
        let p = self.forms.point(id)?;
        let points = &mut self.raw.points;
        let at = points
            .iter()
            .position(|&q| distance(p, q) < SAME)
            .unwrap_or_else(|| {
                points.push(p);
                points.len() - 1
            });
        self.points.insert(id, at);
        Ok(at)
    }

    fn edge(&mut self, id: u64) -> Result<Option<Use>> {
        if let Some(&known) = self.edges.get(&id) {
            return Ok(known);
        }
        let r = self.forms.file.record(id)?;
        let vertex = |i: usize| self.forms.file.record(r.id(i)?)?.id(1);
        let ids = [vertex(1)?, vertex(2)?];
        let ends = [self.corner(ids[0])?, self.corner(ids[1])?];
        let at = ends.map(|v| self.raw.points[v]);
        let curve = self.forms.curve(r.id(3)?)?;
        let is_closed = ends[0] == ends[1];
        let found = if is_closed && matches!(curve, Curve::Line { .. }) {
            None
        } else {
            let guide = Guide::new(curve, at, is_closed, r.flag(4));
            let long: f64 = guide.path().windows(2).map(|w| distance(w[0], w[1])).sum();
            (long > SAME).then(|| self.added(guide, ends))
        };
        self.edges.insert(id, found);
        Ok(found)
    }

    fn added(&mut self, guide: Guide, ends: [usize; 2]) -> Use {
        self.raw.edges.push(RawEdge { guide, ends });
        (self.raw.edges.len() - 1, true)
    }
}

/// 同じ組の代表。
fn root(group: &mut [usize], mut i: usize) -> usize {
    while group[i] != i {
        group[i] = group[group[i]];
        i = group[i];
    }
    i
}

impl<S> Raw<S> {
    /// 面ごとに別のエッジを書くソフトがある。1 回しか使われていないエッジを、同じ線どうしでまとめる。
    ///
    /// 2 回使われているエッジには触らない。立体が線で自分に触れている所では、同じ線の上に別のエッジが 2 本あって正しい。
    fn pair_up(&mut self) {
        let mut used = vec![0; self.edges.len()];
        let uses = self.faces.iter().flat_map(|f| f.loops.iter().flatten());
        uses.for_each(|u| used[u.0] += 1);
        let lone: Vec<usize> = (0..used.len()).filter(|&i| used[i] == 1).collect();
        let is_same = |a: &Guide, b: &Guide| {
            let near = |&s: &f64| distance(a.point(s), b.point(s)) < 1e-3;
            [0.25, 0.5].iter().all(near)
        };
        let mut place: Vec<Use> = (0..used.len()).map(|i| (i, true)).collect();
        for (k, &i) in lone.iter().enumerate() {
            let own = &self.edges[i];
            let partner = lone[..k].iter().find_map(|&j| {
                let other = &self.edges[j];
                if used[j] != 1 {
                    None
                } else if other.ends == own.ends && is_same(&other.guide, &own.guide) {
                    Some((j, true))
                } else if other.ends == [own.ends[1], own.ends[0]]
                    && is_same(&other.guide, &own.guide.reversed())
                {
                    Some((j, false))
                } else {
                    None
                }
            });
            if let Some((j, forward)) = partner {
                place[i] = (j, forward);
                used[j] = 2;
                used[i] = 0;
            }
        }
        // 使われなくなったエッジを詰める
        let mut number = vec![0; used.len()];
        let mut count = 0;
        for (n, used) in number.iter_mut().zip(&used) {
            *n = count;
            count += usize::from(*used > 0);
        }
        for u in self.faces.iter_mut().flat_map(|f| f.loops.iter_mut().flatten()) {
            let (edge, forward) = place[u.0];
            *u = (number[edge], u.1 == forward);
        }
        let mut used = used.into_iter();
        self.edges.retain(|_| used.next().is_some_and(|n| n > 0));
    }

    /// エッジごとの、使う面 [正の向き, 逆の向き]。
    fn sides(&self) -> Result<Vec<[usize; 2]>> {
        let mut sides = vec![[usize::MAX; 2]; self.edges.len()];
        for (i, face) in self.faces.iter().enumerate() {
            for &(edge, forward) in face.loops.iter().flatten() {
                let side = &mut sides[edge][usize::from(!forward)];
                if *side != usize::MAX {
                    return Err(odd(
                        "面の向きがそろっていないか、1 本のエッジを 3 枚以上の面が使っています",
                    ));
                }
                *side = i;
            }
        }
        if sides.iter().flatten().any(|&f| f == usize::MAX) {
            return Err(odd("閉じていない立体です"));
        }
        Ok(sides)
    }
}

impl Raw<Surface> {
    fn solved(self, near: Near) -> Result<Solid> {
        let sides = self.sides()?;
        // 両側が同じ曲面のエッジを消し、面をまとめる
        let mut group: Vec<usize> = (0..self.faces.len()).collect();
        let mut gone = vec![false; self.edges.len()];
        for (gone, &[a, b]) in gone.iter_mut().zip(&sides) {
            let (f, g) = (&self.faces[a], &self.faces[b]);
            if a == b {
                let s = &f.surface;
                if s.period().is_none() && s.lap().is_none() && !matches!(s, Surface::Plane(_)) {
                    return Err(Error::Unsupported("縫い目が角になっている面"));
                }
                *gone = true;
            } else if same(&f.surface, &g.surface, near) == Some(f.flipped == g.flipped) {
                *gone = true;
                let (a, b) = (root(&mut group, a), root(&mut group, b));
                group[a.max(b)] = a.min(b);
            }
        }
        let group: Vec<usize> = (0..group.len()).map(|i| root(&mut group, i)).collect();
        let loops = self.loops_without(&gone, &group);

        let surface = |face: usize| &self.faces[group[face]].surface;
        let between = |edge: usize| sides[edge].map(surface);
        let strands = self.strands(
            &gone,
            |a, b| {
                let own = |e: usize| sides[e].map(|f| group[f]);
                let ([p, q], other) = (own(a), own(b));
                other == [p, q] || other == [q, p]
            },
            &between,
            near,
        );

        // 残った頂点と、そこに集まる曲面
        let mut around: Vec<Vec<usize>> = vec![vec![]; self.points.len()];
        let ends_of = |s: &Strand| {
            let (first, last) = (s.uses[0], s.uses[s.uses.len() - 1]);
            [self.ends(first)[0], self.ends(last)[1]]
        };
        for s in &strands {
            for v in ends_of(s) {
                around[v].extend(sides[s.uses[0].0].map(|f| group[f]));
            }
        }
        let mut draft = Draft::default();
        let mut corner: Vec<Option<VertexId>> = vec![None; self.points.len()];
        for (v, faces) in around.iter_mut().enumerate().filter(|a| !a.1.is_empty()) {
            faces.sort_unstable();
            faces.dedup();
            let surfaces: Vec<&Surface> = faces.iter().map(|&f| surface(f)).collect();
            corner[v] = Some(draft.vertex(mend::settled(&surfaces, self.points[v])?));
        }
        // エッジ → (つないだ後のエッジ, 列の中での位置, 同じ向きか)
        let mut place: HashMap<usize, (EdgeId, usize, bool)> = HashMap::new();
        for s in &strands {
            let guides: Vec<Guide> = s.uses.iter().map(|&u| self.guide(u)).collect();
            let ends = ends_of(s).map(|v| corner[v].unwrap_or(VertexId(0)));
            let at = ends.map(|v| draft.vertices[v.index()]);
            let (curve, range) = mend::edge(between(s.uses[0].0), &guides, at, near)?;
            let made = draft.edge(curve, range, ends);
            for (k, &(edge, forward)) in s.uses.iter().enumerate() {
                place.insert(edge, (made, k, forward));
            }
        }
        // つないだエッジの、先頭のものだけを残す
        let heads: Vec<usize> = strands.iter().map(|s| s.uses.len() - 1).collect();
        let joined = |&(edge, forward): &Use| {
            let &(made, k, along) = place.get(&edge)?;
            let forward = forward == along;
            let head = if forward { 0 } else { heads[made.index()] };
            (k == head).then_some(Coedge { edge: made, forward })
        };
        let mut made = vec![FaceId(0); self.faces.len()];
        for (i, own) in loops.into_iter().enumerate().filter(|l| group[l.0] == l.0) {
            let mut own: Vec<Vec<Coedge>> = own
                .iter()
                .map(|l| l.iter().filter_map(joined).collect())
                .collect();
            let face = &self.faces[i];
            if let Surface::Plane(plane) = &face.surface {
                outer_first(&mut own, &draft, &plane.0);
            }
            made[i] = draft.face(face.surface.clone(), face.flipped, own);
        }
        let faces = self
            .faces
            .iter()
            .zip(&group)
            .map(|(f, &g)| (f.entity, made[g]))
            .collect();
        Ok(Solid {
            body: draft.finish()?,
            faces,
        })
    }

    /// 進む向きでの、始点と終点。
    fn ends(&self, (edge, forward): Use) -> [usize; 2] {
        let [a, b] = self.edges[edge].ends;
        if forward {
            [a, b]
        } else {
            [b, a]
        }
    }

    fn guide(&self, (edge, forward): Use) -> Guide {
        let own = &self.edges[edge].guide;
        if forward {
            own.clone()
        } else {
            own.reversed()
        }
    }

    /// 消えたエッジを飛ばしてたどり直した、（まとめた）面ごとの輪。
    fn loops_without(&self, gone: &[bool], group: &[usize]) -> Vec<Vec<Vec<Use>>> {
        let mut next: HashMap<Use, Use> = HashMap::new();
        for l in self.faces.iter().flat_map(|f| &f.loops) {
            for (k, &u) in l.iter().enumerate() {
                next.insert(u, l[(k + 1) % l.len()]);
            }
        }
        let mut out = vec![vec![]; self.faces.len()];
        let mut seen: HashMap<Use, ()> = HashMap::new();
        for (i, face) in self.faces.iter().enumerate() {
            for &first in face.loops.iter().flatten() {
                if gone[first.0] || seen.contains_key(&first) {
                    continue;
                }
                let (mut ring, mut at) = (vec![], first);
                while seen.insert(at, ()).is_none() {
                    ring.push(at);
                    at = next[&at];
                    while gone[at.0] {
                        at = next[&(at.0, !at.1)];
                    }
                }
                out[group[i]].push(ring);
            }
        }
        out
    }

    /// 通り抜けるだけの頂点で、エッジをつなぐ。`beside` は、2 本の両側の面が同じか。
    fn strands<'a>(
        &self,
        gone: &[bool],
        beside: impl Fn(usize, usize) -> bool,
        between: &impl Fn(usize) -> [&'a Surface; 2],
        near: Near,
    ) -> Vec<Strand> {
        let mut around: Vec<Vec<Use>> = vec![vec![]; self.points.len()];
        for (i, e) in self.edges.iter().enumerate().filter(|e| !gone[e.0]) {
            // 頂点から出ていく向き
            around[e.ends[0]].push((i, true));
            around[e.ends[1]].push((i, false));
        }
        // 着いた頂点の先の、続きのエッジ
        let onward = |(edge, forward): Use| -> Option<Use> {
            let [_, v] = self.ends((edge, forward));
            let &[a, b] = &around[v][..] else { return None };
            let other = if a == (edge, !forward) { b } else { a };
            let (g, h) = (self.guide((edge, forward)), self.guide(other));
            let is_smooth = || dot(g.heading(1.0), h.heading(0.0)) > 1.0 - 1e-5;
            let goes_on = other.0 != edge
                && beside(edge, other.0)
                && is_smooth()
                && (g.curve.same(&h.curve) || {
                    let (walls, both) = (between(edge), [g, h]);
                    // 丸みと壁のように接している所でも、式で求まる 1 本の線の上なら、続いている
                    mend::is_crossing(walls, &both) || mend::is_one_line(walls, &both, near)
                });
            goes_on.then_some(other)
        };
        let mut taken = gone.to_vec();
        let mut out = Vec::new();
        for i in 0..self.edges.len() {
            if taken[i] {
                continue;
            }
            // 始まりまで戻る
            let mut first = (i, false);
            while let Some(u) = onward(first).filter(|u| u.0 != i) {
                first = u;
            }
            let mut at = (first.0, !first.1);
            let mut uses = vec![];
            while !std::mem::replace(&mut taken[at.0], true) {
                uses.push(at);
                match onward(at) {
                    Some(u) => at = u,
                    None => break,
                }
            }
            out.push(Strand { uses });
        }
        out
    }
}

/// 平面の面では、いちばん広い輪が外形。
fn outer_first(loops: &mut [Vec<Coedge>], draft: &Draft, plane: &Frame) {
    let area = |l: &Vec<Coedge>| {
        let points = l.iter().flat_map(|c| {
            let at = |k: i32| draft.edges[c.edge.index()].point(f64::from(k) / 16.0);
            let inner: Vec<P3> = match c.forward {
                true => (0..16).map(at).collect(),
                false => (1..=16).rev().map(at).collect(),
            };
            inner
        });
        let flat: Vec<P2> = points
            .map(|p| {
                let [x, y, _] = plane.local(p);
                [x, y]
            })
            .collect();
        let next = |i: usize| flat[(i + 1) % flat.len()];
        (0..flat.len())
            .map(|i| cross2(flat[i], next(i)))
            .sum::<f64>()
            .abs()
    };
    let widest = (0..loops.len()).max_by(|&a, &b| area(&loops[a]).total_cmp(&area(&loops[b])));
    if let Some(widest) = widest {
        loops.swap(0, widest);
    }
}
