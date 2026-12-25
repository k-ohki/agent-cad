//! 1 周する面を、継ぎ目で切り開く。
//!
//! このカーネルでは、1 周する面に継ぎ目が無い。円筒・円すい・球・トーラスなら、そのまま渡してもどのソフトも分かってくれるが、
//! スプラインの面では、継ぎ目が無いと面のどちら側かを取り違えるソフトがある。そこで、書く前に 2 つのことをする。
//!
//! 1. 継ぎ目を、穴に掛からない所に決める
//! 2. スプラインの面では、縁から向かいの縁（か極）まで継ぎ目を入れ、2 つの輪を 1 つにつなぐ
//!
//! ```text
//!  ╭───B───╮        ╭───B───╮
//!  │       │   →    │   ┆   │     A を 1 周 → 継ぎ目を上へ → B を 1 周 → 継ぎ目を下へ
//!  ╰───A───╯        ╰───A───╯
//! ```

use crate::geom::Surface;
use crate::math::*;
use crate::query::locate::{Patch, Place};
use crate::query::unroll::near;
use crate::topo::{Body, Coedge, Draft, Edge, EdgeId, Face, FaceId, VertexId};

/// 切り開いた立体。
pub struct Opened {
    /// 継ぎ目のエッジは、同じ面が行きと帰りの 2 回使う
    pub draft: Draft,
    /// 面ごとの、継ぎ目の位置（1 周する向きの u か v）
    pub starts: Vec<f64>,
}

/// 縁を継ぎ目が横切る所。
#[derive(Clone, Copy)]
enum Crossing {
    Vertex(VertexId),
    /// エッジの途中（曲線のパラメータと、その点）
    Middle(EdgeId, f64, P3),
}

/// 作りかけの、分けたエッジ。
struct Bench {
    draft: Draft,
    /// エッジごとの、分ける所
    stops: Vec<Vec<(f64, VertexId)>>,
}

impl Bench {
    /// 横切る所を頂点にする。
    fn vertex(&mut self, at: Crossing) -> VertexId {
        let (edge, t, p) = match at {
            Crossing::Vertex(v) => return v,
            Crossing::Middle(edge, t, p) => (edge, t, p),
        };
        let own = &mut self.stops[edge.index()];
        // 隣の面が、同じ所で分けているかもしれない
        if let Some(known) = own.iter().find(|k| is_close(self.draft.vertices[k.1.index()], p)) {
            return known.1;
        }
        let vertex = self.draft.vertex(p);
        own.push((t, vertex));
        vertex
    }
}

fn is_close(p: P3, q: P3) -> bool {
    distance(p, q) < 10.0 * TOLERANCE
}

pub fn open(body: &Body) -> Opened {
    let mut bench = Bench {
        draft: Draft {
            vertices: body.vertices().to_vec(),
            ..Draft::default()
        },
        stops: vec![vec![]; body.edges().len()],
    };
    let mut starts = Vec::with_capacity(body.faces().len());
    let mut slits = Vec::with_capacity(body.faces().len());
    for (i, face) in body.faces().iter().enumerate() {
        let shape = &face.surface;
        let around = match shape.period() {
            Some(lap) => Some((0, lap)),
            None => shape.lap().map(|lap| (1, lap)),
        };
        let (mut start, mut found) = (0.0, None);
        if let Some((k, lap)) = around {
            let rims = Rims::of(body, face, k, lap);
            let quiet = rims.quiet();
            start = quiet.first().copied().unwrap_or(0.0);
            // 縁を 1 回だけ横切る所に入れる
            let at = |&s: &f64| Some((s, slit(body, FaceId(i as u32), &rims, s, &mut bench)?));
            if let Some((s, slit)) = quiet.iter().find_map(at) {
                (start, found) = (s, Some(slit));
            }
        }
        starts.push(start);
        slits.push(found);
    }
    let Bench { mut draft, mut stops } = bench;

    let mut pieces: Vec<Vec<EdgeId>> = Vec::with_capacity(stops.len());
    for (e, own) in body.edges().iter().zip(&mut stops) {
        let ahead = |t: f64| (t - e.range.0) * (e.range.1 - e.range.0).signum();
        own.sort_by(|a, b| ahead(a.0).total_cmp(&ahead(b.0)));
        let mut from = (e.range.0, e.ends[0]);
        let mut parts = Vec::with_capacity(own.len() + 1);
        for &to in own.iter().chain([&(e.range.1, e.ends[1])]) {
            parts.push(draft.edge(e.curve.clone(), (from.0, to.0), [from.1, to.1]));
            from = to;
        }
        pieces.push(parts);
    }
    for (face, slit) in body.faces().iter().zip(slits) {
        // 分けたエッジに置き換える
        let mut loops: Vec<Vec<Coedge>> = Vec::with_capacity(face.loops.len());
        for l in &face.loops {
            let parts = l.iter().flat_map(|c| {
                let own = pieces[c.edge.index()].iter();
                let turned = |&edge: &EdgeId| Coedge {
                    edge,
                    forward: c.forward,
                };
                match c.forward {
                    true => own.map(turned).collect::<Vec<_>>(),
                    false => own.rev().map(turned).collect(),
                }
            });
            loops.push(parts.collect());
        }
        if let Some(Slit { seam, rims }) = slit {
            // 番号の大きいほうから抜く
            let begins = |l: &Vec<Coedge>, at: VertexId| {
                l.iter()
                    .position(|c| draft.edges[c.edge.index()].ends[usize::from(!c.forward)] == at)
            };
            let mut taken: Vec<Vec<Coedge>> = Vec::new();
            for &(ring, at) in rims.iter().rev() {
                let mut l = loops.remove(ring);
                if let Some(first) = begins(&l, at) {
                    l.rotate_left(first);
                }
                taken.insert(0, l);
            }
            let edge = draft.edge(seam.curve, seam.range, seam.ends);
            let mut whole = taken.first().cloned().unwrap_or_default();
            whole.push(Coedge { edge, forward: true });
            whole.extend(taken.into_iter().nth(1).unwrap_or_default());
            whole.push(Coedge { edge, forward: false });
            loops.insert(0, whole);
        }
        draft.face(face.surface.clone(), face.flipped, loops);
    }
    Opened { draft, starts }
}

/// 1 周する向きで見た、面の縁。
struct Rims<'a> {
    body: &'a Body,
    face: &'a Face,
    /// 1 周する向き（0 = u、1 = v）と、その 1 周分
    k: usize,
    lap: f64,
    /// 1 周する輪の番号
    around: Vec<usize>,
    /// 1 周しない輪の広がり
    holes: Vec<P2>,
}

impl<'a> Rims<'a> {
    fn of(body: &'a Body, face: &'a Face, k: usize, lap: f64) -> Rims<'a> {
        const PIECES: u32 = 24;
        let mut out = Rims {
            body,
            face,
            k,
            lap,
            around: vec![],
            holes: vec![],
        };
        for (i, l) in face.loops.iter().enumerate() {
            let first = out.at(body.run(l[0]).point(0.0));
            let (mut at, mut lo, mut hi) = (first, first, first);
            for (&c, piece) in l.iter().flat_map(|c| (1..=PIECES).map(move |p| (c, p))) {
                let on = out.at(body.run(c).point(f64::from(piece) / f64::from(PIECES)));
                at = near(on, at, Some(lap));
                (lo, hi) = (lo.min(at), hi.max(at));
            }
            match (at - first).abs() > lap / 2.0 {
                true => out.around.push(i),
                false => out.holes.push([lo, hi]),
            }
        }
        out
    }

    fn at(&self, p: P3) -> f64 {
        self.face.surface.uv(p)[self.k]
    }

    /// 継ぎ目を置く位置の候補（よい順）。穴に掛からない所だけ。1 周する縁の頂点なら、縁を余計に分けずに済む。
    fn quiet(&self) -> Vec<f64> {
        let clear = |v: f64| {
            let gap = |&[lo, hi]: &P2| {
                let over = (v - lo).rem_euclid(self.lap);
                match over < hi - lo {
                    true => 0.0,
                    false => (over - (hi - lo)).min(self.lap - over),
                }
            };
            self.holes.iter().map(gap).fold(self.lap, f64::min)
        };
        let coedges = self.around.iter().flat_map(|&i| &self.face.loops[i]);
        let corners = coedges.map(|&c| self.at(self.body.run(c).point(0.0)));
        let mut even: Vec<f64> = (0..64).map(|i| self.lap * f64::from(i) / 64.0).collect();
        even.sort_by(|&a, &b| clear(b).total_cmp(&clear(a)));
        corners
            .chain(even)
            .filter(|&v| clear(v) > 1e-3 * self.lap)
            .collect()
    }

    /// 1 周する輪 `ring` が、位置 `start` の線を横切る所。1 回だけでなければ `None`。
    fn crossing(&self, ring: usize, start: f64) -> Option<Crossing> {
        const PIECES: u32 = 24;
        let vertex = |v: VertexId| self.body.vertex(v);
        let off = |p: P3| near(self.at(p), start, Some(self.lap)) - start;
        let mut corners: Vec<VertexId> = Vec::new();
        let mut middles: Vec<Crossing> = Vec::new();
        for &c in &self.face.loops[ring] {
            let e = self.body.edge(c.edge);
            corners.extend(e.ends.into_iter().filter(|&v| off(vertex(v)).abs() < 1e-7));
            let on = |s: f64| off(e.point(s));
            for piece in 0..PIECES {
                let [from, to] = [piece, piece + 1].map(|p| f64::from(p) / f64::from(PIECES));
                let (before, after) = (on(from), on(to));
                // 反対側で値が跳ぶ所は、横切りではない
                if (before > 0.0) == (after > 0.0) || (before - after).abs() > self.lap / 2.0 {
                    continue;
                }
                let s = bisect(on, from, to, after > 0.0);
                let p = e.point(s);
                match e.ends.into_iter().find(|&v| is_close(vertex(v), p)) {
                    Some(v) => corners.push(v),
                    None => middles.push(Crossing::Middle(
                        c.edge,
                        e.range.0 + (e.range.1 - e.range.0) * s,
                        p,
                    )),
                }
            }
        }
        corners.sort_unstable();
        corners.dedup();
        match (&corners[..], &middles[..]) {
            ([v], []) => Some(Crossing::Vertex(*v)),
            ([], [middle]) => Some(*middle),
            _ => None,
        }
    }
}

struct Slit {
    seam: Edge,
    /// 継ぎ目の着く輪と、そこの頂点
    rims: Vec<(usize, VertexId)>,
}

/// 面に入れる継ぎ目。そのままで伝わる面では `None`。
fn slit(body: &Body, id: FaceId, rims: &Rims, start: f64, bench: &mut Bench) -> Option<Slit> {
    let shape = &body.faces()[id.index()].surface;
    // 継ぎ目は、曲面の縦の線（ロフトでは、断面をまたぐ線）
    let radial = |f: &Frame| {
        let (sin, cos) = start.sin_cos();
        add(scale(f.x, cos), scale(f.y, sin))
    };
    let curve = match shape {
        Surface::Extruded(s) => s.upright(s.chain.at_length(start * shape.around(0.0)).x),
        Surface::Revolved(s) if !s.chain.is_closed() => s.meridian(radial(&s.frame)),
        Surface::Torus(s) if s.major <= s.minor => s.meridian(radial(&s.frame)),
        Surface::Tube(s) if s.is_whole && !s.chain.is_closed() => s.rail(start)?,
        Surface::Tube(s) if !s.is_whole => s.section(start),
        Surface::Canal(s) => s.section(start),
        Surface::Lofted(s) => s.rail(s.place(shape.point([s.ends()[0], start]))[0]).0,
        _ => return None,
    };
    let patch = Patch::new(body, id);
    let poles = shape.poles().into_iter().flatten().map(|v| shape.point([0.0, v]));
    let mut poles: Vec<P3> = poles.filter(|&p| patch.locate(p) == Place::In).collect();
    let found: Vec<(usize, Crossing)> = rims
        .around
        .iter()
        .map(|&ring| Some((ring, rims.crossing(ring, start)?)))
        .collect::<Option<_>>()?;
    if found.len() + poles.len() != 2 {
        return None;
    }
    let mut ends: Vec<(Option<usize>, VertexId)> = found
        .into_iter()
        .map(|(ring, at)| (Some(ring), bench.vertex(at)))
        .collect();
    ends.extend(poles.drain(..).map(|p| (None, bench.draft.vertex(p))));
    let (a, b) = (ends[0].1, ends[1].1);
    let range = [a, b].map(|v| curve.parameter(bench.draft.vertices[v.index()]));
    Some(Slit {
        seam: Edge {
            curve,
            range: (range[0], range[1]),
            ends: [a, b],
        },
        rims: ends
            .into_iter()
            .filter_map(|(ring, v)| Some((ring?, v)))
            .collect(),
    })
}
