//! 面の差し替え: 面の曲面だけを取り替えて、縁と頂点を求め直す。面のつながりは、ふつうは変わらない。
//!
//! シェルは「面を厚さだけずらす」、抜き勾配は「面を倒す」演算で、違うのは新しい曲面の決め方だけ。残りは全部ここにある。
//!
//! | 段 | 所 | すること |
//! |---|---|---|
//! | 1 | [`links`] | 無くなる面（厚さより小さい丸み）を縮めて、両隣をじかにつなぐ |
//! | 2 | [`Bench::line`] | 縁ごとに、両側の新しい曲面の交線を求める |
//! | 3 | [`Bench::corner`] | 頂点ごとに、縁が、ほかの面を通る点を求める |
//! | 4 | [`clash`] | つながりが同じでも、面どうしがぶつかっていないかを確かめる |
//! | 5 | [`detached`] | ぶつかっていれば、穴・ボスを切り離して 1〜4 を別々に行い、ブーリアンで合わせ直す |
//! | 6 | [`layers`] | それでも外形の壁どうしが食い込むなら、面ごとに厚さの層を作り、立体から引く（足す） |

pub(super) mod clash;
mod layers;
mod links;
mod slab;
pub(super) mod wedges;

use links::{Fading, Links};

use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::{fit, Crossings, Curve, Free, Spline, Surface};
use crate::math::*;
use crate::op::apart;
use crate::topo::{Body, Coedge, Draft, Edge, EdgeId, Face, FaceId, VertexId};

/// 面ごとの新しい曲面。`None` の面は無くなる。
pub type Surfaces = Vec<Option<Surface>>;

/// つながりを保ったまま、曲面を取り替えた立体。
pub struct Refaced {
    pub body: Body,
    /// 面ごとの、元の面
    pub faces: Vec<FaceId>,
    /// 元のエッジごとの行き先。無くなったか、ほかのエッジにまとまれば `None`
    pub edges: Vec<Option<EdgeId>>,
}

/// 無くなると分かっている面と、その縁のうち長さの無くなるもの。残りの 2 本の縁は 1 本にまとまる。
#[derive(Default)]
pub struct Spent {
    pub faces: Vec<FaceId>,
    pub edges: Vec<EdgeId>,
}

/// 曲面を取り替えた立体と、面ごとの元の面。
pub fn reface(body: &Body, surfaces: &Surfaces) -> Result<(Body, Vec<FaceId>)> {
    match replaced(body, surfaces, &Spent::default()).map(|made| (made.body, made.faces)) {
        // どの道でも作れなければ、はじめの理由を伝える
        Err(Error::Unsupported(why)) => {
            for way in [detached, layers::layered] {
                match way(body, surfaces) {
                    Ok(Some(made)) => return Ok(made),
                    Ok(None) | Err(Error::Unsupported(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Err(Error::Unsupported(why))
        }
        made => made,
    }
}

/// 穴とボスを切り離し、部品ごとに曲面を取り替えて、合わせ直す。切り離す所が無ければ `None`。
fn detached(body: &Body, surfaces: &Surfaces) -> Result<Option<(Body, Vec<FaceId>)>> {
    let Some(parts) = apart::split(body, |_| false)? else {
        return Ok(None);
    };
    let moved = parts.iter().map(|part| {
        let own: Surfaces = part.faces.iter().map(|f| surfaces[f.index()].clone()).collect();
        let mut all = own.iter().zip(&part.lids);
        // まるごと縮んだ部品は、ふさがった穴
        if !all.any(|(s, &is_lid)| s.is_some() && !is_lid) {
            return Ok(None);
        }
        let made = replaced(&part.body, &own, &Spent::default())?;
        let from = made.faces.iter().map(|f| part.faces[f.index()]);
        Ok(Some((made.body, from.collect())))
    });
    let moved = moved.collect::<Result<_>>()?;
    apart::joined(&parts, moved, &clash::HIT).map(Some)
}

/// 無くなる面を縮めるほかは、つながりを変えずに、曲面を取り替える。
///
/// 縁の長さが無くなる面は、動かしてみて初めて分かる。見つけたら無くすことにして、やり直す。初めから分かっているものは `known` で渡す。
pub fn replaced(body: &Body, surfaces: &Surfaces, known: &Spent) -> Result<Refaced> {
    const USED_UP: Error = Error::Unsupported("エッジを使い切るほど大きな動かし方");
    let mut left = surfaces.clone();
    let mut spent_faces = vec![false; surfaces.len()];
    let mut spent_edges = vec![false; body.edges().len()];
    for f in &known.faces {
        (left[f.index()], spent_faces[f.index()]) = (None, true);
    }
    known.edges.iter().for_each(|e| spent_edges[e.index()] = true);
    loop {
        let fading = Fading {
            surfaces,
            spent_faces: &spent_faces,
            spent_edges: &spent_edges,
            known: &known.faces,
        };
        let links = Links::new(body, &fading)?;
        let spent = match attempt(body, &left, &fading, &links) {
            Ok(Attempt::Made(made)) => return Ok(made),
            Ok(Attempt::Spent(edges)) => edges,
            // 面を無くしても作れなければ、縁を使い切ったことを理由にする
            Err(Error::Unsupported(_)) if spent_faces.contains(&true) => return Err(USED_UP),
            Err(e) => return Err(e),
        };
        spent.iter().for_each(|e| spent_edges[e.index()] = true);
        // 向かい合う 2 本のほかは長さの無くなった面と、どの縁も長さの無くなった面
        let is_spent = |f: &usize| {
            let around = || body.faces()[*f].loops.iter().flatten();
            let gone = around().filter(|c| spent_edges[c.edge.index()]).count();
            left[*f].is_some() && gone > 0 && matches!(around().count() - gone, 0 | 2)
        };
        let found: Vec<usize> = (0..left.len()).filter(is_spent).collect();
        if found.is_empty() {
            return Err(USED_UP);
        }
        for f in found {
            (left[f], spent_faces[f]) = (None, true);
        }
    }
}

enum Attempt {
    Made(Refaced),
    /// 長さの無くなった縁
    Spent(Vec<EdgeId>),
}

fn attempt(body: &Body, surfaces: &Surfaces, fading: &Fading, links: &Links) -> Result<Attempt> {
    let bench = Bench::new(body, surfaces, links);
    let is_used_up = |(own, face): (&Vec<_>, &Face)| own.is_empty() && !face.loops.is_empty();
    let mut left = bench.loops.iter().zip(body.faces()).zip(surfaces);
    if left.any(|(pair, surface)| surface.is_some() && is_used_up(pair)) {
        return Err(Error::Unsupported("面が無くなるほど大きな動かし方"));
    }
    let mut lines: Vec<Option<Line>> = Vec::with_capacity(body.edges().len());
    for (i, sides) in bench.sides.iter().enumerate() {
        let line = sides.map(|sides| bench.line(EdgeId(i as u32), sides));
        lines.push(line.transpose()?);
    }
    let mut draft = Draft::default();
    let mut corners: Vec<Option<VertexId>> = vec![None; body.vertices().len()];
    for v in 0..corners.len() {
        if !bench.around[v].is_empty() {
            corners[v] = Some(draft.vertex(bench.corner(v, &lines)));
        }
    }
    let mut edges: Vec<Option<EdgeId>> = vec![None; lines.len()];
    let mut spent = Vec::new();
    for (i, line) in lines.into_iter().enumerate() {
        let Some(line) = line else { continue };
        let ends = body.edges()[i].ends.map(|v| corners[links.vertex(v)]);
        let [Some(a), Some(b)] = ends else { continue };
        match line.between([a, b].map(|v| draft.vertices[v.index()]), a == b)? {
            Some(range) => edges[i] = Some(draft.edge(line.curve, range, [a, b])),
            None => spent.push(EdgeId(i as u32)),
        }
    }
    if !spent.is_empty() {
        return Ok(Attempt::Spent(spent));
    }
    let place = |v: VertexId| corners[links.vertex(v)].map(|v| draft.vertices[v.index()]);
    if !fading.is_hidden(body, place) {
        return Err(clash::HIT);
    }
    let mut kept = Vec::new();
    for (i, surface) in surfaces.iter().enumerate() {
        let Some(surface) = surface else { continue };
        let renumbered = |c: &Coedge| {
            let edge = edges[c.edge.index()]?;
            Some(Coedge { edge, ..*c })
        };
        let loops = bench.loops[i].iter();
        let loops = loops.map(|l| l.iter().filter_map(renumbered).collect()).collect();
        draft.face(surface.clone(), body.faces()[i].flipped, loops);
        kept.push(FaceId(i as u32));
    }
    if kept.is_empty() {
        return Err(clash::HIT);
    }
    Ok(Attempt::Made(Refaced {
        body: draft.finish_after(clash::check)?,
        faces: kept,
        edges,
    }))
}

/// 縁の新しい曲線。
struct Line {
    curve: Curve,
    /// 元のエッジと同じ向きに進むとき、パラメータが増えるか（1 か −1）
    sense: f64,
    /// 元のエッジが回った角度（直線など、回らない線では 0）
    turn: f64,
}

impl Line {
    /// 2 つの頂点の間の範囲。長さが無くなれば `None`。
    fn between(&self, ends: [P3; 2], is_ring: bool) -> Result<Option<(f64, f64)>> {
        use std::f64::consts::TAU;
        let [a, b] = ends.map(|p| self.curve.parameter(p));
        let off = |(p, t): (P3, f64)| distance(self.curve.point(t), p) > JOINT;
        if ends.into_iter().zip([a, b]).any(off) {
            return Err(Error::Unsupported("角に集まる面が 1 点で交わらなくなる動かし方"));
        }
        let sweep = match (self.curve.is_periodic(), is_ring) {
            (true, true) => self.sense * TAU,
            (true, false) => {
                let near = (self.sense * self.turn - (b - a)) / TAU;
                let sweep = b - a + near.round() * TAU;
                // 端が入れ替わって、1 周を超えて自分に重なる
                if sweep.abs() > TAU {
                    return Err(clash::HIT);
                }
                sweep
            }
            (false, true) => return Err(Error::Unsupported("1 点へ戻る縁を持つ面の動かし方")),
            (false, false) => b - a,
        };
        let speed = norm(self.curve.velocity(a + sweep / 2.0));
        Ok((sweep * self.sense * speed > 10.0 * TOLERANCE).then_some((a, a + sweep)))
    }
}

/// 作業台。つながりは [`Links`] で縮めたあとのもの。
struct Bench<'a> {
    body: &'a Body,
    surfaces: &'a Surfaces,
    links: &'a Links,
    /// 面ごとの輪
    loops: Vec<Vec<Vec<Coedge>>>,
    /// エッジごとの両側の面。無くなるエッジでは `None`
    sides: Vec<Option<[FaceId; 2]>>,
    /// 頂点ごとの、集まるエッジ
    around: Vec<Vec<EdgeId>>,
}

impl<'a> Bench<'a> {
    fn new(body: &'a Body, surfaces: &'a Surfaces, links: &'a Links) -> Bench<'a> {
        // まるごと縮んだ輪は、ふさがった穴
        let left = |(face, s): (&Face, &Option<Surface>)| match s {
            Some(_) => {
                let loops = face.loops.iter().map(|l| links.left(l));
                loops.filter(|l: &Vec<Coedge>| !l.is_empty()).collect()
            }
            None => vec![],
        };
        let loops: Vec<Vec<Vec<Coedge>>> = body.faces().iter().zip(surfaces).map(left).collect();
        let mut halves = vec![[None; 2]; body.edges().len()];
        for (i, l) in loops.iter().enumerate() {
            for c in l.iter().flatten() {
                halves[c.edge.index()][usize::from(!c.forward)] = Some(FaceId(i as u32));
            }
        }
        let sides: Vec<Option<[FaceId; 2]>> = halves.iter().map(|&[a, b]| Some([a?, b?])).collect();
        let mut around = vec![Vec::new(); body.vertices().len()];
        for i in (0..sides.len()).filter(|&i| sides[i].is_some()) {
            for v in body.edges()[i].ends {
                around[links.vertex(v)].push(EdgeId(i as u32));
            }
        }
        Bench {
            body,
            surfaces,
            links,
            loops,
            sides,
            around,
        }
    }

    fn is_moved(&self, f: FaceId) -> bool {
        self.surfaces[f.index()].as_ref() != Some(&self.body.faces()[f.index()].surface)
    }

    fn surface(&self, f: FaceId) -> &'a Surface {
        // 残る面だけが `sides` に出てくる
        self.surfaces[f.index()]
            .as_ref()
            .unwrap_or(&self.body.faces()[f.index()].surface)
    }

    fn line(&self, id: EdgeId, sides: [FaceId; 2]) -> Result<Line> {
        let old = self.body.edge(id);
        let sweep = old.range.1 - old.range.0;
        let turn = if old.curve.is_periodic() { sweep.abs() } else { 0.0 };
        if !self.links.is_joined(id) && !sides.iter().any(|&f| self.is_moved(f)) {
            return Ok(Line {
                curve: old.curve.clone(),
                sense: sweep.signum(),
                turn,
            });
        }
        let walls = sides.map(|f| self.surface(f));
        let fold = |walls: [&Surface; 2], p: P3| {
            let [m, n] = walls.map(|w| w.normal(p));
            norm(cross(m, n))
        };
        let before = sides.map(|f| &self.body.faces()[f.index()].surface);
        let was_smooth = fold(before, old.point(0.5)) < 1e-6;
        let is_off = |p: P3| walls.iter().any(|w| w.height(p).abs() > TOLERANCE);
        // なめらかな縁は、どちらの面の上も、法線に沿って動く。面に沿って滑ると、つなぎ目から外れる
        let slides = |p: P3| straight_to(p, before[0].normal(p), walls[0]);
        // なめらかだった縁でも、面を取り替えたあとは折れて交わることがある（丸みを平面に替えたときなど）
        let stays_smooth = was_smooth && !is_off(slides(old.point(0.5)));
        let goes = |p: P3| match stays_smooth {
            true => slides(p),
            false => common_point(p, &walls),
        };
        let moved = |s: f64| goes(old.point(s));
        let middle = moved(0.5);
        // 接していた面の片方だけを離すと、もう出会わない
        if is_off(middle) {
            return Err(Error::Unsupported("なめらかにつながる面の片方だけの動かし方"));
        }
        // 写し取った面の法線は 1e-6 ほどしか合わないので、もともとなめらかな縁では、ゆるく見る
        let limit = if stays_smooth { 1e-4 } else { 1e-6 };
        let curve = match fold(walls, middle) < limit {
            true => {
                let marks = [0.1, 0.45, 0.8];
                let simple = touching(&old.curve, marks.map(|s| old.point(s)), marks.map(moved), &walls);
                let holds = |c: &Curve| {
                    let on = |s: f64| distance(c.point(c.parameter(moved(s))), moved(s)) < TOLERANCE;
                    [0.0, 0.3, 0.6, 1.0].into_iter().all(on)
                };
                match simple.filter(holds) {
                    Some(curve) => curve,
                    None => followed(old, goes, &walls)?,
                }
            }
            false => {
                let mut bounds = Bounds::EMPTY;
                (0..=8).for_each(|k| bounds.include(moved(f64::from(k) / 8.0)));
                old.ends
                    .iter()
                    .for_each(|&v| bounds.include(self.guess(self.links.vertex(v))));
                let near = Near {
                    center: scale(add(bounds.lo, bounds.hi), 0.5),
                    reach: distance(bounds.lo, bounds.hi),
                };
                let curves = match meet(walls[0], walls[1], near)? {
                    Meet::Along(curves) => curves,
                    Meet::Same { .. } => vec![],
                };
                let off = |c: &Curve| distance(c.point(c.parameter(middle)), middle);
                let best = curves.into_iter().min_by(|a, b| off(a).total_cmp(&off(b)));
                best.filter(|c| off(c) < JOINT)
                    .ok_or(Error::Unsupported("隣の面から離れるほど大きな動かし方"))?
            }
        };
        let (_, before) = old.curve.passing((old.range.0 + old.range.1) / 2.0);
        let after = curve.velocity(curve.parameter(middle));
        Ok(Line {
            sense: (dot(before, after) * sweep).signum(),
            curve,
            turn,
        })
    }

    /// 頂点に集まる面。
    fn walls(&self, v: usize) -> Vec<FaceId> {
        let mut out: Vec<FaceId> = self.around[v]
            .iter()
            .filter_map(|e| self.sides[e.index()])
            .flatten()
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 頂点に集まる面が、どれも元のままか。
    fn is_still(&self, v: usize) -> bool {
        self.links.is_alone(v) && !self.walls(v).iter().any(|&f| self.is_moved(f))
    }

    /// 頂点の、おおよその行き先。面が接していなければ、これがもう答え。
    fn guess(&self, v: usize) -> P3 {
        let from = self.links.middle(self.body, v);
        if self.is_still(v) {
            return from;
        }
        let walls: Vec<&Surface> = self.walls(v).iter().map(|&f| self.surface(f)).collect();
        common_point(from, &walls)
    }

    /// 頂点の行き先: 集まる縁のうち、ほかの面をいちばんまっすぐ通るものが、その面と交わる点。
    fn corner(&self, v: usize, lines: &[Option<Line>]) -> P3 {
        let guess = self.guess(v);
        if self.is_still(v) {
            return guess;
        }
        // まっすぐさは 0（縁が面に沿う）〜1（直角）。沿っている面との交点は、当てにならない
        let (mut straightest, mut best) = (1e-3, None);
        let mut on_line = None;
        for &e in &self.around[v] {
            let (Some(line), Some(sides)) = (&lines[e.index()], self.sides[e.index()]) else {
                continue;
            };
            let t = line.curve.parameter(guess);
            on_line = Some(line.curve.point(t));
            let along = unit(line.curve.velocity(t));
            for f in self.walls(v).into_iter().filter(|f| !sides.contains(f)) {
                let wall = self.surface(f);
                let straight = dot(along, wall.normal(guess)).abs();
                if straight < straightest + 1e-6 {
                    continue;
                }
                let Crossings::At(at) = wall.crossings(&line.curve) else {
                    continue;
                };
                let at = at.into_iter().map(|t| line.curve.point(t));
                let nearest = at.min_by(|&p, &q| distance(p, guess).total_cmp(&distance(q, guess)));
                if nearest.is_some() {
                    (straightest, best) = (straight, nearest);
                }
            }
        }
        // 円だけの縁の頂点は、円の上のどこでもよい
        best.or(on_line).unwrap_or(guess)
    }
}

/// `from` に近い、どの曲面の上にもある点。
///
/// 曲面を平面とみなして解くのを繰り返す。前の曲面と同じ向きの法線（なめらかにつながる面）は、前の曲面と同じ条件なので飛ばす。
/// ほとんどまっすぐな角（0.01° など）は別の条件なので、写し取った面の法線の誤差（1e-6 ほど）より大きければ数える。
fn common_point(from: P3, walls: &[&Surface]) -> P3 {
    let mut p = from;
    for _ in 0..50 {
        let (mut step, mut known) = ([0.0; 3], Vec::with_capacity(3));
        for wall in walls {
            let (height, normal) = wall.near(p);
            let fresh = known.iter().fold(normal, |n, &k| along(n, k, -dot(normal, k)));
            let size = norm(fresh);
            if size > 1e-5 && known.len() < 3 {
                let left = -height - dot(normal, step);
                step = along(step, fresh, left / (size * size));
                known.push(scale(fresh, 1.0 / size));
            }
        }
        p = add(p, step);
        if norm(step) < 1e-11 * (1.0 + norm(p)) {
            break;
        }
    }
    p
}

/// `from` から `direction` の向きにまっすぐ進んで、曲面に出会う点。
fn straight_to(from: P3, direction: P3, wall: &Surface) -> P3 {
    let mut p = from;
    for _ in 0..50 {
        let (height, normal) = wall.near(p);
        let facing = dot(normal, direction);
        // 面に沿う向きでは出会わない
        if facing.abs() < 0.1 {
            return from;
        }
        p = along(p, direction, -height / facing);
        if height.abs() < 1e-11 * (1.0 + norm(p)) {
            break;
        }
    }
    p
}

/// 元の線の点を 1 つずつ動かした先をたどる線。接する 2 面がずれたあとも接しているときの、つなぎ目になる。
///
/// 角は線の端の先へ動くことがあるので、両側へ、動いた長さの何倍かだけ余分に作る。ただし、面の終わりは越えない。1 周する線は、
/// 端と端がつながったままなので、延ばさない。
fn followed(old: &Edge, moved: impl Fn(P3) -> P3, walls: &[&Surface]) -> Result<Curve> {
    const MARGINS: [f64; 5] = [4.0, 2.0, 1.0, 0.5, 0.25];
    let whole = old.range.1 - old.range.0;
    // 端の先は、端での向きのまままっすぐ
    let source = |s: f64| {
        let inside = s.clamp(0.0, 1.0);
        let (p, d) = old.curve.passing(old.range.0 + whole * inside);
        along(p, d, whole * (s - inside))
    };
    let is_ring = old.ends[0] == old.ends[1];
    let shift = |s: f64| distance(source(s), moved(source(s)));
    let speed = |s: f64| norm(old.curve.passing(old.range.0 + whole * s).1) * whole.abs();
    let over = [(0.0, -1.0), (1.0, 1.0)].map(|(s, way)| {
        if is_ring {
            return 0.0;
        }
        let unit = shift(s) / speed(s).max(TOLERANCE);
        let is_on = |w: &f64| {
            let p = moved(source(s + way * w));
            walls.iter().all(|wall| wall.overrun(p) == 0.0)
        };
        let longest = MARGINS.map(|m| m * unit).into_iter().find(is_on);
        longest.unwrap_or(0.0)
    });
    let joints = old
        .curve
        .pieces(old.range)
        .into_iter()
        .map(|p| (p.1 - old.range.0) / whole);
    let mut stops = vec![-over[0], 0.0];
    stops.extend(joints.chain([1.0 + over[1]]));
    stops.dedup_by(|b, a| *b - *a < 1e-9);
    let on = |s: f64| {
        const STEP: f64 = 1e-4;
        let at = |s: f64| moved(source(s));
        // 区切りでは速さが変わるので、またがずに、片側の 3 点で微分する
        let joint = stops.iter().find(|&&joint| (s - joint).abs() < STEP);
        let step = if joint.is_some_and(|&joint| s < joint) {
            -STEP
        } else {
            STEP
        };
        let [a, b, c] = [0.0, step, 2.0 * step].map(|by| at(s + by));
        let rise = along(sub(scale(b, 4.0), c), a, -3.0);
        (a, scale(rise, 0.5 / step))
    };
    Ok(Curve::Free(Box::new(Free::new(fit::trace(&stops, on)?))))
}

/// 接する 2 面 `walls` のつなぎ目になる、元の曲線と同じ種類の線。接する面の交線は交わりとしては求めにくいので、元の線の上の
/// 3 点 `from` と、その行き先 `to` から決める。
fn touching(old: &Curve, from: [P3; 3], to: [P3; 3], walls: &[&Surface]) -> Option<Curve> {
    let [p, q, r] = to;
    match old {
        Curve::Line { .. } => {
            let direction = unit(sub(r, p));
            Some(Curve::Line { origin: p, direction })
        }
        Curve::Ellipse { .. } => {
            let (a, b) = (sub(q, p), sub(r, p));
            let axis = cross(a, b);
            let size = dot(axis, axis);
            if size < TOLERANCE.powi(2) {
                return None;
            }
            let toward = sub(scale(cross(b, axis), dot(a, a)), scale(cross(a, axis), dot(b, b)));
            let center = along(p, toward, 0.5 / size);
            let (x, z) = (sub(p, center), unit(axis));
            let radius = norm(x);
            let x = scale(x, 1.0 / radius);
            Some(Curve::circle(&Frame::new(center, x, cross(z, x)), radius))
        }
        // 輪郭を平面の中で平行にずらし、平面ごと持ち上げたもの
        Curve::Spline(s) => {
            let ahead = unit(old.passing(old.parameter(from[0])).1);
            let gone = sub(p, from[0]);
            let aside = dot(gone, cross(ahead, s.plane.z));
            let [chain] = s.chain.beside([aside])?;
            let plane = s
                .plane
                .moved_to(along(s.plane.origin, s.plane.z, dot(gone, s.plane.z)));
            Some(Curve::Spline(Box::new(Spline { plane, chain })))
        }
        // 丸みがそのまま太る（細る）と、触れる線もいっしょに動く
        Curve::Rail(rail) => {
            let moved = walls.iter().find_map(|wall| rail.moved_to(wall));
            moved.map(|rail| Curve::Rail(Box::new(rail)))
        }
        _ => None,
    }
}
