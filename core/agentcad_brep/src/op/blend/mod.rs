//! フィレットと面取り: 選んだエッジを、帯の面に置き換える。
//!
//! 帯の立体を作ってブーリアンで合わせるのではなく、縁を差し替えて直接組み立てる（スイープと同じ考え）。帯は両側の面に
//! なめらかに接するので、ブーリアンのいちばん苦手な形になるため。
//!
//! | 段 | ファイル | すること |
//! |---|---|---|
//! | 0 | [`order`] | 出っ張りとへこみが混ざる角があれば、丸める順番に組を分ける。1〜4 は組ごとに行う |
//! | 1 | [`band`] | エッジごとに、帯の曲面と、両側の面に触れる線を決める |
//! | 2 | [`corner`] | 頂点ごとに、線の行き先と、帯の端をつなぐ線を決める |
//! | 3 | このファイル | 面の輪を差し替えて立体にする |
//! | 4 | [`clear`] | 丸みが、ほかの縁にぶつかっていないかを確かめる |
//! | 5 | [`apart`] | ぶつかっていれば、選んでいない穴とボスを切り離して 0〜4 を行い、ブーリアンで合わせ直す |
//! | 6 | [`widen`] | 帯が壁を使い切るなら、先の面をどけて壁を広げてから 0〜5 を行い、先の面を戻す |
//!
//! ```text
//!        面 A                     面 A
//!   ────────────         ────────────  触れる線（contact）
//!        e         →      ( 帯 band )  ┃ 帯の端（seam）
//!   ────────────         ────────────  触れる線
//!        面 B                     面 B
//! ```

mod band;
mod clear;
mod corner;
mod order;
mod widen;

use std::collections::HashMap;

use band::{is_point, Band};

use crate::error::{Error, Result};
use crate::geom::Curve;
use crate::math::*;
use crate::op::apart;
use crate::op::boolean::{boolean, Operation};
use crate::op::reface::reface;
use crate::topo::{Body, Coedge, Draft, EdgeId, FaceId, VertexId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 半径 `size` の丸み
    Round,
    /// 両側の面を `size` ずつ削る平らな面取り
    Chamfer,
}

/// 線の端。`side` は、触れる線なら帯のどちら側か（0 = エッジを正の向きに使う面）、残すエッジなら 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct End {
    edge: EdgeId,
    side: usize,
    /// 0 = 始点、1 = 終点
    end: usize,
}

/// 帯の端をつなぐ線。`ends` は新しい頂点。
struct Seam {
    curve: Curve,
    range: (f64, f64),
    ends: [VertexId; 2],
}

/// 作業台。段が順に書き進める。
struct Bench<'a> {
    body: &'a Body,
    /// エッジごとの両側の面
    sides: Vec<[FaceId; 2]>,
    /// 選んだエッジ
    bands: HashMap<EdgeId, Band>,
    draft: Draft,
    /// 動いた端の (パラメータ, 新しい頂点)
    moved: HashMap<End, (f64, VertexId)>,
    seams: Vec<Seam>,
    /// 触れる線に追い越されて消えるエッジ
    gone: Vec<EdgeId>,
    /// 角を埋める球の面: 半径を決める帯と、使う `seams` の番号
    balls: Vec<(crate::geom::Surface, bool, Vec<usize>)>,
}

/// 置き換えた立体と、面ごとの元の面（帯と角は `None`）。
type Made = (Body, Vec<Option<FaceId>>);

/// 選んだエッジを置き換える。
///
/// 帯が、選んでいない穴やボスに届く形では、それを切り離して丸め、合わせ直す。壁を使い切る形では、壁を広げて丸め、元の広さに戻す。
pub fn blend(body: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Made> {
    match within(body, edges, size, kind) {
        Err(Error::Unsupported(why)) => {
            widen::widened(body, edges, size, kind)?.ok_or(Error::Unsupported(why))
        }
        made => made,
    }
}

/// 帯が両側の壁に収まる形。
fn within(body: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Made> {
    match attached(body, edges, size, kind) {
        Err(Error::Unsupported(why)) => match detached(body, edges, size, kind) {
            Ok(Some(made)) => Ok(made),
            // 切り離しても作れなければ、はじめの理由を伝える
            Ok(None) | Err(Error::Unsupported(_)) => Err(Error::Unsupported(why)),
            Err(e) => Err(e),
        },
        made => made,
    }
}

/// 穴とボスを切り離して丸め、合わせ直す。切り離す所が無ければ `None`。
fn detached(whole: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Option<Made>> {
    const HIT: Error = Error::Unsupported("丸みが、ほかの縁にぶつかる形");
    let is_picked = |l: &[Coedge]| l.iter().any(|c| edges.contains(&c.edge));
    let Some(parts) = apart::split(whole, is_picked)? else {
        return Ok(None);
    };
    /// 面の由来: 元の面と、それが切り口のふたか
    type From = Option<(FaceId, bool)>;
    let moved = parts.iter().map(|part| {
        let own = part.edges.iter().enumerate().filter(|(_, e)| edges.contains(e));
        let own: Vec<EdgeId> = own.map(|(i, _)| EdgeId(i as u32)).collect();
        let (body, from) = match own.is_empty() {
            true => {
                let all = (0..part.faces.len() as u32).map(|f| Some(FaceId(f)));
                (part.body.clone(), all.collect())
            }
            false => attached(&part.body, &own, size, kind)?,
        };
        let is_lid = |f: &Option<FaceId>| f.is_some_and(|f| part.lids[f.index()]);
        let body = match part.adds {
            true => body,
            false => raised(body, from.iter().map(is_lid).collect(), size, whole)?,
        };
        let from = from
            .iter()
            .map(|f| f.map(|f| (part.faces[f.index()], part.lids[f.index()])));
        Ok(Some((body, from.collect())))
    });
    let moved = moved.collect::<Result<_>>()?;
    let (made, from): apart::Made<From> = apart::joined(&parts, moved, &HIT)?;
    // 切り口のふたは、元の面と重なって消えるはず。残れば、ボスの下がえぐれたか、穴の口がふさがっている
    if from.iter().any(|f| matches!(f, Some((_, true)))) {
        return Err(HIT);
    }
    Ok(Some((made, from.into_iter().map(|f| f.map(|f| f.0)).collect())))
}

/// 穴の形の、切り口のふたを、`by` だけ外へ持ち上げる。ふたが元の面の高さのままだと、丸みの面と線に沿って接し、ブーリアンのいちばん
/// 苦手な形になる。持ち上げた所に材料（穴の上にかぶさる壁など）があれば、元のまま返す。
fn raised(hole: Body, lids: Vec<bool>, by: f64, whole: &Body) -> Result<Body> {
    let moved = hole.faces().iter().zip(&lids).map(|(face, is_lid)| match is_lid {
        true => face.surface.shifted(if face.flipped { -by } else { by }),
        false => Ok(Some(face.surface.clone())),
    });
    let Ok((longer, _)) = reface(&hole, &moved.collect::<Result<_>>()?) else {
        return Ok(hole);
    };
    match boolean(Operation::Common, &[whole, &longer]) {
        // 重なる所が無い
        Err(Error::Invalid(_)) => Ok(longer),
        _ => Ok(hole),
    }
}

/// 穴もボスも付いたまま、選んだエッジを置き換える。
fn attached(body: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Made> {
    if size.is_nan() || size <= TOLERANCE {
        return Err(Error::Invalid("半径・距離は 0 より大きくしてください"));
    }
    if edges.iter().any(|e| e.index() >= body.edges().len()) {
        return Err(Error::Invalid("エッジがありません"));
    }
    let mut left = match kind {
        Kind::Round => order::passes(body, edges)?,
        Kind::Chamfer => vec![edges.to_vec()],
    };
    let first = left.remove(0);
    let (mut made, mut origins) = replaced(body, &first, size, kind)?;
    let (mut before, mut last) = (body.clone(), origins.clone());
    while !left.is_empty() {
        left = order::carried(&before, &made, &last, &left)?;
        let next = left.remove(0);
        let (body, from) = replaced(&made, &next, size, kind)?;
        origins = from.iter().map(|f| f.and_then(|f| origins[f.index()])).collect();
        before = std::mem::replace(&mut made, body);
        last = from;
    }
    Ok((made, origins))
}

/// 1 組のエッジを置き換える。
fn replaced(body: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Made> {
    let mut bench = Bench {
        body,
        sides: body.sides(),
        bands: HashMap::new(),
        draft: Draft::default(),
        moved: HashMap::new(),
        seams: vec![],
        gone: vec![],
        balls: vec![],
    };
    for &e in edges {
        let band = Band::new(body, e, bench.sides[e.index()], size, kind)?;
        bench.bands.insert(e, band);
    }
    corner::turn(&mut bench)?;
    bench.assemble(edges)
}

impl Bench<'_> {
    /// p にある頂点。無ければ作る。
    fn vertex(&mut self, p: P3) -> VertexId {
        let near = |q: &P3| distance(*q, p) < TOLERANCE;
        match self.draft.vertices.iter().position(near) {
            Some(n) => VertexId(n as u32),
            None => self.draft.vertex(p),
        }
    }

    fn assemble(mut self, picked: &[EdgeId]) -> Result<Made> {
        let mut kept = HashMap::new();
        let mut lines: HashMap<(EdgeId, usize), EdgeId> = HashMap::new();
        let (mut fresh, first) = (Vec::new(), self.seams.len());
        // 帯の端。番号は `seams` と同じになる
        for s in std::mem::take(&mut self.seams) {
            fresh.push(self.draft.edge(s.curve, s.range, s.ends));
        }
        // 触れる線と、残すエッジ
        for i in 0..self.body.edges().len() {
            let id = EdgeId(i as u32);
            if self.gone.contains(&id) {
                continue;
            }
            let old = self.body.edge(id);
            // 線と、元の始点から終点までのパラメータ。触れる線では、増える向きが元のエッジと違うことがある
            let lines_of = match self.bands.get(&id) {
                Some(band) => band.contacts.iter().cloned().zip(band.ranges).collect(),
                None => vec![(old.curve.clone(), old.range)],
            };
            for (side, (curve, whole)) in lines_of.into_iter().enumerate() {
                let mut place = |end: usize| {
                    let known = self.moved.get(&End { edge: id, side, end }).copied();
                    known.unwrap_or_else(|| {
                        let v = old.ends[end];
                        // 丸みがエッジをちょうど使い切ると、動いた頂点と重なる
                        let new = kept.entry(v).or_insert_with(|| self.vertex(self.body.vertex(v)));
                        ([whole.0, whole.1][end], *new)
                    })
                };
                let ((from, a), (to, b)) = (place(0), place(1));
                if is_point(&curve) {
                    if a != b {
                        return Err(Error::Unsupported("半径が、円の弧の半径より大きい形"));
                    }
                    continue;
                }
                let speed = norm(curve.velocity(from));
                let left = (to - from) * (whole.1 - whole.0).signum() * speed;
                if a == b && left.abs() < 10.0 * TOLERANCE {
                    continue;
                }
                if left < 10.0 * TOLERANCE {
                    return Err(Error::Unsupported("丸みが、隣のエッジを使い切る形"));
                }
                let new = self.draft.edge(curve, (from, to), [a, b]);
                lines.insert((id, side), new);
                if self.bands.contains_key(&id) {
                    fresh.push(new);
                }
            }
        }
        let mut origins = Vec::new();
        for (i, face) in self.body.faces().iter().enumerate() {
            // 1 点に縮んだ線は、輪から抜ける
            let turned = |c: &Coedge| {
                let side = usize::from(!c.forward && self.bands.contains_key(&c.edge));
                let edge = *lines.get(&(c.edge, side))?;
                Some(Coedge {
                    edge,
                    forward: c.forward,
                })
            };
            let loops = face.loops.iter();
            let loops = loops.map(|l| self.bridged(l.iter().filter_map(turned).collect(), &fresh[..first]));
            let loops = loops.collect::<Result<_>>()?;
            self.draft.face(face.surface.clone(), face.flipped, loops);
            origins.push(Some(FaceId(i as u32)));
        }
        let mut done = Vec::new();
        for &e in picked {
            if done.contains(&e) {
                continue;
            }
            done.push(e);
            // 触れる線は、帯から見ると、両側の面が使うのと逆の向き
            let own = [(1, true), (0, false)].into_iter().filter_map(|(side, forward)| {
                let edge = *lines.get(&(e, side))?;
                Some(Coedge { edge, forward })
            });
            let own: Vec<Coedge> = own.collect();
            let is_ring = |c: &Coedge| {
                let ends = self.draft.edges[c.edge.index()].ends;
                ends[0] == ends[1]
            };
            let loops = match own.iter().all(is_ring) {
                true => own.into_iter().map(|c| vec![c]).collect(),
                false => vec![self.bridged(own, &fresh[..first])?],
            };
            let band = &self.bands[&e];
            let (surface, flipped) = (band.surface.clone(), band.flipped);
            self.draft.face(surface, flipped, loops);
            origins.push(None);
        }
        for (surface, flipped, seams) in std::mem::take(&mut self.balls) {
            let around = ring_of(&self.draft, seams.into_iter().map(|k| fresh[k]).collect())?;
            self.draft.face(surface, flipped, vec![around]);
            origins.push(None);
        }
        self.collapse(&mut origins, &mut fresh);
        let body = self.draft.finish_after(|body| clear::check(body, &fresh))?;
        Ok((body, origins))
    }

    /// 離れた端どうしを、帯の端でつないだ輪。
    fn bridged(&self, steps: Vec<Coedge>, seams: &[EdgeId]) -> Result<Vec<Coedge>> {
        let ends = |c: Coedge| ends(&self.draft, c);
        if steps.is_empty() {
            return Err(Error::Unsupported("丸みが、面を使い切る形"));
        }
        let mut out = Vec::with_capacity(steps.len());
        for (k, &step) in steps.iter().enumerate() {
            out.push(step);
            let gap = [ends(step)[1], ends(steps[(k + 1) % steps.len()])[0]];
            if gap[0] == gap[1] {
                continue;
            }
            // 帯の端は、ふつう 1 本。途中で折れる帯では 2〜3 本をつなぐ
            let bridge = (1..=3).find_map(|most| self.path(gap, seams, most));
            out.extend(bridge.ok_or(Error::Unsupported("角に集まるエッジの一部だけを丸める形"))?);
        }
        Ok(out)
    }
}

impl Bench<'_> {
    /// `seams` をちょうど `count` 本つないで、`from` から `to` へ行く道。
    fn path(&self, [from, to]: [VertexId; 2], seams: &[EdgeId], count: usize) -> Option<Vec<Coedge>> {
        let halves = seams
            .iter()
            .flat_map(|&edge| [true, false].map(|forward| Coedge { edge, forward }));
        let mut leaving = halves.filter(|&c| ends(&self.draft, c)[0] == from);
        leaving.find_map(|c| {
            let there = ends(&self.draft, c)[1];
            if count == 1 {
                return (there == to).then(|| vec![c]);
            }
            let left: Vec<EdgeId> = seams.iter().copied().filter(|&e| e != c.edge).collect();
            let rest = self.path([there, to], &left, count - 1)?;
            Some([vec![c], rest].concat())
        })
    }

    /// 丸みがちょうど使い切った面は、重なった 2 本の線だけになる。その面を消して、2 本を 1 本にする。
    fn collapse(&mut self, origins: &mut Vec<Option<FaceId>>, fresh: &mut Vec<EdgeId>) {
        let mut same: HashMap<EdgeId, Coedge> = HashMap::new();
        let mut flat = vec![false; self.draft.faces.len()];
        for (i, face) in self.draft.faces.iter().enumerate() {
            let around: Vec<Coedge> = face.loops.iter().flatten().copied().collect();
            let [a, b] = around[..] else { continue };
            let ends = |c| ends(&self.draft, c);
            let edge = |c: Coedge| &self.draft.edges[c.edge.index()];
            let lies = [0.3, 0.5].iter().all(|&s| {
                let p = edge(a).point(s);
                let on = &edge(b).curve;
                distance(on.point(on.parameter(p)), p) < TOLERANCE
            });
            if ends(a)[0] == ends(b)[1] && ends(a)[1] == ends(b)[0] && lies {
                // 新しい線を、元からある線で置き換える
                let (new, old) = if fresh.contains(&a.edge) { (a, b) } else { (b, a) };
                let turned = Coedge {
                    edge: old.edge,
                    forward: new.forward != old.forward,
                };
                same.insert(new.edge, turned);
                flat[i] = true;
            }
        }
        if same.is_empty() {
            return;
        }
        let keep = |i: usize| !same.contains_key(&EdgeId(i as u32));
        let mut number = vec![EdgeId(0); self.draft.edges.len()];
        let mut edges = Vec::new();
        for (i, edge) in std::mem::take(&mut self.draft.edges).into_iter().enumerate() {
            if keep(i) {
                number[i] = EdgeId(edges.len() as u32);
                edges.push(edge);
            }
        }
        self.draft.edges = edges;
        fresh.retain(|e| keep(e.index()));
        fresh.iter_mut().for_each(|e| *e = number[e.index()]);
        let mut stays = flat.iter().map(|f| !f);
        origins.retain(|_| stays.next().unwrap_or(true));
        let mut stays = flat.iter().map(|f| !f);
        self.draft.faces.retain(|_| stays.next().unwrap_or(true));
        for c in self
            .draft
            .faces
            .iter_mut()
            .flat_map(|f| f.loops.iter_mut().flatten())
        {
            if let Some(to) = same.get(&c.edge) {
                *c = Coedge {
                    edge: to.edge,
                    forward: c.forward == to.forward,
                };
            }
            c.edge = number[c.edge.index()];
        }
    }
}

/// 進む向きにそろえた、線の両端。
fn ends(draft: &Draft, c: Coedge) -> [VertexId; 2] {
    let [a, b] = draft.edges[c.edge.index()].ends;
    match c.forward {
        true => [a, b],
        false => [b, a],
    }
}

/// 帯の端だけでできた輪（球の角）。帯が使うのと逆の向きにたどる。
fn ring_of(draft: &Draft, seams: Vec<EdgeId>) -> Result<Vec<Coedge>> {
    // 帯が使っている向きは、もう面に入っている
    let used = |edge: EdgeId| {
        draft
            .faces
            .iter()
            .flat_map(|f| f.loops.iter().flatten())
            .find(|c| c.edge == edge)
    };
    let mut left: Vec<Coedge> = Vec::new();
    for edge in seams {
        let there = used(edge).ok_or(Error::Broken("帯の端が使われていません".into()))?;
        left.push(Coedge {
            edge,
            forward: !there.forward,
        });
    }
    let ends = |c: Coedge| ends(draft, c);
    let mut out: Vec<Coedge> = left.pop().into_iter().collect();
    while !left.is_empty() {
        let at = out.last().map(|&c| ends(c)[1]);
        let next = left.iter().position(|&c| Some(ends(c)[0]) == at);
        out.push(left.remove(next.ok_or(Error::Broken("角の輪がつながりません".into()))?));
    }
    Ok(out)
}
