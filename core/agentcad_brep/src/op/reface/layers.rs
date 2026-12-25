//! 段 6: 外形の壁どうしが食い込む、ずらし。
//!
//! 細い足のある L を厚くシェルにすると、ずらした足の壁どうしが入れ替わり、表面が自分と交わる。交わった表面を作ってから直すのでは
//! なく、面ごとに厚さの分の**層**を作り、ふつうのブーリアンで立体から引く（外へずらすなら、足す）。層はどれもおとなしい形で、
//! つながりの変わり目はブーリアンが見つける。
//!
//! ```text
//!   面（縁は出っ張り）          縁がへこんでいると、2 枚の層の間が空く
//!   ━━━━━━━━━━━┓                    ┃
//!   │    層    │← 面に直角         層│┃ 面
//!   └──────────┘                  ───┼┗━━━━━━
//!     離した面                     棒 │  層
//!                                 ───┴───────
//! ```
//!
//! - へこんだ縁の間は、縁に沿って断面を運んだ棒（[`Shift::bar`]）で埋める
//! - へこんだ縁が 3 本集まる角には、3 本の棒の間に六面体（[`Shift::gem`]）が残る
//! - 出っ張った縁では、両隣の層が重なって、すき間はできない
//!
//! できた立体の表に、離した面のほか（層の横の壁など）が出ていれば、埋め残しか、はみ出しなので断る。

use std::collections::HashMap;
use std::f64::consts::TAU;

use super::clash::HIT;
use super::{common_point, replaced, Line, Spent, Surfaces};
use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::section::{area, reversed, Region, Segment};
use crate::geom::{Cone, Curve, Cylinder, Plane, Surface};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::op::extrude::extrude;
use crate::op::outline::{self, backward, drawn, forward, Origin};
use crate::op::revolve::revolve;
use crate::topo::{Body, Coedge, Draft, EdgeId, FaceId, VertexId};

/// これより小さい折れは、なめらかな縁とみなす。
const SMOOTH: f64 = 1e-6;

/// 引く（足す）立体と、面ごとに、どの面を離したものか。
type Layer = (Body, Vec<Option<FaceId>>);

/// 面をどれも同じだけずらした立体と、面ごとの元の面。面によってずらし方が違えば `None`（動かさない面はあってよい）。
pub fn layered(body: &Body, surfaces: &Surfaces) -> Result<Option<(Body, Vec<FaceId>)>> {
    if surfaces.contains(&None) {
        // つぶれる丸みは、先に角へ戻す。どの点も両隣から厚さより近いので、結果は変わらない
        let faces = body.faces().iter().zip(surfaces);
        let sharp = faces.map(|(face, s)| s.as_ref().map(|_| face.surface.clone()));
        let sharp = replaced(body, &sharp.collect(), &Spent::default())?;
        let own = sharp.faces.iter().map(|f| surfaces[f.index()].clone()).collect();
        let made = layered(&sharp.body, &own)?;
        let named = |f: FaceId| sharp.faces[f.index()];
        return Ok(made.map(|(body, from)| (body, from.into_iter().map(named).collect())));
    }
    let Some(shift) = Shift::of(body, surfaces) else {
        return Ok(None);
    };
    let faces = (0..body.faces().len() as u32).map(FaceId);
    let mut layers: Vec<Layer> = (faces.clone().filter(|&f| shift.moves(f)))
        .map(|f| shift.layer(f))
        .collect::<Result<_>>()?;
    for e in (0..body.edges().len() as u32).map(EdgeId) {
        layers.extend(shift.bar(e)?);
    }
    for v in (0..body.vertices().len() as u32).map(VertexId) {
        layers.extend(shift.gem(v)?);
    }
    let mut origins: Vec<Option<FaceId>> = faces.map(|f| (!shift.moves(f)).then_some(f)).collect();
    origins.extend(layers.iter().flat_map(|l| &l.1));
    let bodies: Vec<&Body> = std::iter::once(body).chain(layers.iter().map(|l| &l.0)).collect();
    let operation = if shift.by < 0.0 {
        Operation::Cut
    } else {
        Operation::Union
    };
    let (made, sources) = match boolean(operation, &bodies) {
        // 何も残らない
        Err(Error::Invalid(_)) => return Err(HIT),
        made => made?,
    };
    let named = |s: &Vec<u32>| s.iter().find_map(|&k| origins[k as usize]);
    let from: Option<Vec<FaceId>> = sources.iter().map(named).collect();
    Ok(Some((made, from.ok_or(HIT)?)))
}

struct Shift<'a> {
    body: &'a Body,
    /// 面ごとの、ずらした曲面
    surfaces: Vec<&'a Surface>,
    sides: Vec<[FaceId; 2]>,
    /// 立体の外へ動かす長さ
    by: f64,
}

impl<'a> Shift<'a> {
    fn of(body: &'a Body, surfaces: &'a Surfaces) -> Option<Shift<'a>> {
        let mut by = None;
        for (i, (face, surface)) in body.faces().iter().zip(surfaces).enumerate() {
            let surface = surface.as_ref()?;
            if *surface == face.surface {
                continue;
            }
            let edges = face.loops.iter().flatten().map(|c| body.edge(c.edge));
            let points = edges.flat_map(|e| [0.0, 0.3, 0.6, 1.0].map(|s| e.point(s)));
            for p in points.chain([body.point_on(FaceId(i as u32))]) {
                let own = surface.height(p) * if face.flipped { 1.0 } else { -1.0 };
                if (own - *by.get_or_insert(own)).abs() > TOLERANCE {
                    return None;
                }
            }
        }
        Some(Shift {
            body,
            surfaces: surfaces.iter().flatten().collect(),
            sides: body.sides(),
            by: by.filter(|by| by.abs() > TOLERANCE)?,
        })
    }

    fn moves(&self, f: FaceId) -> bool {
        *self.surfaces[f.index()] != self.body.faces()[f.index()].surface
    }

    /// 面の点での、立体の外への法線。
    fn outward(&self, f: FaceId, p: P3) -> P3 {
        let face = &self.body.faces()[f.index()];
        scale(face.surface.normal(p), if face.flipped { -1.0 } else { 1.0 })
    }

    /// 面の点の行き先。
    fn moved(&self, f: FaceId, p: P3) -> P3 {
        match self.moves(f) {
            true => along(p, self.outward(f, p), self.by),
            false => p,
        }
    }

    /// 面と、ずらした面の間。横の壁は、面に直角。
    fn layer(&self, f: FaceId) -> Result<Layer> {
        if let Surface::Plane(_) = self.body.faces()[f.index()].surface {
            const RIM: Error =
                Error::Unsupported("縁が線・円弧・スプラインでない平らな面の、食い込むほど大きな動かし方");
            let (plane, region) = drawn(self.body, f).ok_or(RIM)?;
            let (body, origins) = extrude(&plane, &[region], self.by.min(0.0), self.by.max(0.0))?;
            let is_far = |o: &Origin| match o {
                Origin::Bottom { .. } => self.by < 0.0,
                Origin::Top { .. } => self.by > 0.0,
                Origin::Side { .. } => false,
            };
            let from = origins.iter().map(|o| is_far(o).then_some(f)).collect();
            return Ok((body, from));
        }
        self.bent_layer(f)
    }

    /// 曲がった面の層。
    fn bent_layer(&self, f: FaceId) -> Result<Layer> {
        let face = &self.body.faces()[f.index()];
        let far = self.surfaces[f.index()];
        let mut draft = Draft::default();
        // 角ごとの、面の上の頂点と、ずらした頂点と、それをつなぐ縁
        let mut posts: Vec<(VertexId, [VertexId; 2], Option<EdgeId>)> = Vec::new();
        let (mut near_loops, mut far_loops, mut walls) = (Vec::new(), Vec::new(), Vec::new());
        for around in &face.loops {
            let is_ring = around.len() == 1;
            for &c in around {
                let v = self.body.ends(c)[0];
                if posts.iter().any(|post| post.0 == v) {
                    return Err(Error::Unsupported(
                        "1 点でくびれた面の、食い込むほど大きな動かし方",
                    ));
                }
                let p = self.body.vertex(v);
                let q = self.moved(f, p);
                let ends = [draft.vertex(p), draft.vertex(q)];
                let post = (!is_ring).then(|| {
                    let direction = unit(sub(q, p));
                    draft.edge(Curve::Line { origin: p, direction }, (0.0, distance(p, q)), ends)
                });
                posts.push((v, ends, post));
            }
            let (mut near_loop, mut far_loop) = (Vec::new(), Vec::new());
            for &c in around {
                let post = |v: VertexId| posts.iter().find(|post| post.0 == v);
                let [Some(&(_, a, up)), Some(&(_, b, down))] = self.body.ends(c).map(post) else {
                    return Err(Error::Broken("層の角がありません".into()));
                };
                let run = self.body.run(c);
                let wall = self.beside(f, c)?;
                let near = draft.edge(run.curve.clone(), run.range, [a[0], b[0]]);
                let line = self.far_line(f, c, &wall)?;
                let ends = [a[1], b[1]].map(|v| draft.vertices[v.index()]);
                let range = line.between(ends, is_ring)?.ok_or(HIT)?;
                let over = draft.edge(line.curve, range, [a[1], b[1]]);
                near_loop.push(forward(near));
                far_loop.push(forward(over));
                // 立体の外の側にある縁を逆に、中の側の縁をそのまま使う
                let (outer, inner) = if self.by < 0.0 { (near, over) } else { (over, near) };
                // 柱は、面の側から離した側へ向かう
                let is_in = self.by < 0.0;
                let post = |edge: EdgeId, inward: bool| Coedge {
                    edge,
                    forward: inward == is_in,
                };
                let loops = match (up, down) {
                    (Some(p), Some(q)) if !is_ring => {
                        vec![vec![
                            backward(outer),
                            post(p, true),
                            forward(inner),
                            post(q, false),
                        ]]
                    }
                    _ => {
                        vec![vec![backward(outer)], vec![forward(inner)]]
                    }
                };
                let p = run.point(0.5);
                let ahead = scale(
                    run.curve
                        .velocity(run.range.0 + (run.range.1 - run.range.0) / 2.0),
                    run.range.1 - run.range.0,
                );
                let outward = cross(ahead, self.outward(f, p));
                walls.push((wall.clone(), dot(outward, wall.normal(p)) < 0.0, loops));
            }
            near_loops.push(near_loop);
            far_loops.push(far_loop);
        }
        let turned = |loops: Vec<Vec<Coedge>>| -> Vec<Vec<Coedge>> {
            let back = |l: Vec<Coedge>| l.into_iter().rev().map(|c| backward(c.edge)).collect();
            loops.into_iter().map(back).collect()
        };
        // 外の側のふたは、元の面と同じ向き
        let (near_loops, far_loops) = match self.by < 0.0 {
            true => (near_loops, turned(far_loops)),
            false => (turned(near_loops), far_loops),
        };
        draft.face(face.surface.clone(), face.flipped != (self.by > 0.0), near_loops);
        draft.face(far.clone(), face.flipped != (self.by < 0.0), far_loops);
        let mut from = vec![None, Some(f)];
        for (surface, flipped, loops) in walls {
            draft.face(surface, flipped, loops);
            from.push(None);
        }
        Ok((draft.finish()?, from))
    }

    /// 縁に沿って、面に直角に立つ壁。
    fn beside(&self, f: FaceId, c: Coedge) -> Result<Surface> {
        const STOPS: [f64; 5] = [0.0, 0.2, 0.5, 0.8, 1.0];
        let run = self.body.run(c);
        let pairs = STOPS.map(|s| run.point(s)).map(|p| [p, self.moved(f, p)]);
        let holds = |s: &Surface| pairs.iter().flatten().all(|&p| s.height(p).abs() < TOLERANCE);
        let [p, q] = pairs[2];
        let up = unit(sub(q, p));
        let ahead = unit(run.curve.velocity((run.range.0 + run.range.1) / 2.0));
        let flat = Surface::Plane(Plane(Frame::new(p, ahead, up)));
        if holds(&flat) {
            return Ok(flat);
        }
        // 円に沿って、法線も同じ軸のまわりに回る
        if let Curve::Ellipse { center, x, y } = run.curve {
            let axis = unit(cross(*x, *y));
            let at = |p: P3| {
                let d = sub(p, *center);
                let z = dot(d, axis);
                (norm(along(d, axis, -z)), z)
            };
            let ((r0, z0), (r1, z1)) = (at(p), at(q));
            let x = unit(*x);
            let round = match (r1 - r0).abs() < TOLERANCE {
                true => Surface::Cylinder(Cylinder {
                    frame: Frame::new(*center, x, cross(axis, x)),
                    radius: r0,
                }),
                false => {
                    let slope = (r1 - r0) / (z1 - z0);
                    let tip = along(*center, axis, z0 - r0 / slope);
                    let axis = scale(axis, slope.signum());
                    Surface::Cone(Cone {
                        frame: Frame::new(tip, x, cross(axis, x)),
                        slope: slope.abs(),
                    })
                }
            };
            if holds(&round) {
                return Ok(round);
            }
        }
        Err(Error::Unsupported(
            "縁に沿って向きの変わる曲面の、食い込むほど大きな動かし方",
        ))
    }

    /// ずらした面の縁。
    fn far_line(&self, f: FaceId, c: Coedge, wall: &Surface) -> Result<Line> {
        let run = self.body.run(c);
        let at = |s: f64| self.moved(f, run.point(s));
        let mut bounds = Bounds::EMPTY;
        (0..=8).for_each(|k| bounds.include(at(f64::from(k) / 8.0)));
        let near = Near {
            center: scale(add(bounds.lo, bounds.hi), 0.5),
            reach: distance(bounds.lo, bounds.hi),
        };
        let curves = match meet(self.surfaces[f.index()], wall, near)? {
            Meet::Along(curves) => curves,
            Meet::Same { .. } => vec![],
        };
        let middle = at(0.5);
        let off = |c: &Curve| distance(c.point(c.parameter(middle)), middle);
        let best = curves.into_iter().min_by(|a, b| off(a).total_cmp(&off(b)));
        let curve = best.filter(|c| off(c) < JOINT).ok_or(HIT)?;
        let sweep = run.range.1 - run.range.0;
        let before = run.curve.velocity(run.range.0 + sweep / 2.0);
        let after = curve.velocity(curve.parameter(middle));
        Ok(Line {
            sense: (dot(before, after) * sweep).signum(),
            curve,
            turn: if run.curve.is_periodic() { sweep.abs() } else { 0.0 },
        })
    }

    /// 縁の両側の層の間を埋める棒。すき間が無ければ `None`。
    ///
    /// へこんだ縁（外へずらすなら、出っ張った縁）では、断面は「縁・両側へずらした点・ずらした面どうしの出会う点」の 4 点。片側だけが
    /// 動くなら、動かない面までの 3 点。
    fn bar(&self, e: EdgeId) -> Result<Option<Layer>> {
        let sides = self.sides[e.index()];
        if !sides.iter().any(|&f| self.moves(f)) || !self.opens(e, sides) {
            return Ok(None);
        }
        let edge = self.body.edge(e);
        let section = |s: f64| {
            let p = edge.point(s);
            let [a, b] = sides.map(|f| self.moved(f, p));
            [p, a, self.tip(sides, p), b]
        };
        let start = section(0.0);
        // 断面の辺ごとの、離した面
        let named = [None, Some(sides[0]), Some(sides[1]), None];
        // 曲がった面では、断面の辺も円弧になる。その途中の点
        let mut bulges = [None; 4];
        for (k, f) in [(1, sides[0]), (2, sides[1])] {
            let surface = self.surfaces[f.index()];
            let (p, q) = (start[k], start[k + 1]);
            let middle = scale(add(p, q), 0.5);
            let height = surface.height(middle);
            if height.abs() > TOLERANCE {
                let on = |p: P3| along(p, surface.normal(p), -surface.height(p));
                bulges[k] = Some([on(along(p, sub(q, p), 0.25)), on(middle)]);
            }
            if [p, q].iter().any(|&p| surface.height(p).abs() > TOLERANCE) {
                return Err(HIT);
            }
        }
        let is_side = |k: &usize| distance(start[*k], start[(*k + 1) % 4]) > TOLERANCE;
        let kept: Vec<usize> = (0..4).filter(is_side).collect();
        if kept.len() < 3 {
            return Ok(None);
        }
        let sweep = edge.range.1 - edge.range.0;
        let ahead = scale(unit(edge.curve.velocity(edge.range.0)), sweep.signum());
        // 縁の始まりの断面の平面と、端までの運び方
        let carried: Box<dyn Fn(f64, P3) -> P3>;
        let plane;
        let raised;
        match &edge.curve {
            Curve::Line { .. } => {
                let x = sideways(ahead);
                plane = Frame::new(start[0], x, cross(ahead, x));
                let length = distance(edge.point(0.0), edge.point(1.0));
                carried = Box::new(move |s, p| along(p, ahead, length * s));
                raised = section_solid(&plane, &start, &bulges, &kept, |r| {
                    extrude(&plane, &[r], 0.0, length)
                })?;
            }
            Curve::Ellipse { center, x, y } if (norm(*x) - norm(*y)).abs() < TOLERANCE => {
                let axis = scale(unit(cross(*x, *y)), sweep.signum());
                let out = unit(sub(start[0], *center));
                plane = Frame::new(*center, out, axis);
                let (own, center) = (plane, *center);
                carried = Box::new(move |s, p| {
                    let (sin, cos) = (sweep.abs() * s).sin_cos();
                    let [u, v, _] = own.local(p);
                    let turned = add(scale(own.x, cos), scale(cross(own.y, own.x), sin));
                    along(along(center, turned, u), own.y, v)
                });
                raised = section_solid(&plane, &start, &bulges, &kept, |r| {
                    revolve(&plane, &[r], [[0.0, 0.0], [0.0, 1.0]], sweep.abs())
                })?;
            }
            _ => return Err(Error::Unsupported("線・円弧でない縁へ食い込む動かし方")),
        }
        // 途中で断面が変わらないか
        for s in [0.4, 1.0] {
            let same = section(s).into_iter().zip(start);
            if same
                .map(|(own, first)| distance(own, carried(s, first)))
                .any(|d| d > JOINT)
            {
                return Err(Error::Unsupported("縁に沿って折れ方の変わる所へ食い込む動かし方"));
            }
        }
        let (body, origins) = raised;
        let from: Vec<Option<FaceId>> = (origins.iter())
            .map(|o| match o {
                Origin::Side { segment, .. } => named[*segment].filter(|&f| self.moves(f)),
                Origin::Bottom { .. } | Origin::Top { .. } => None,
            })
            .collect();
        Ok(Some((body, from)))
    }

    /// 縁の両側の層の間に、すき間が開くか。
    fn opens(&self, e: EdgeId, sides: [FaceId; 2]) -> bool {
        let edge = self.body.edge(e);
        let p = edge.point(0.5);
        let ahead = scale(
            unit(edge.curve.velocity((edge.range.0 + edge.range.1) / 2.0)),
            (edge.range.1 - edge.range.0).signum(),
        );
        let normals = sides.map(|f| self.outward(f, p));
        let bend = dot(cross(normals[0], normals[1]), ahead);
        if bend.abs() < SMOOTH {
            return false;
        }
        match sides.map(|f| self.moves(f)) {
            [true, true] => bend * self.by > 0.0,
            // 片側だけが動くとき: 層の横の壁が、動かない面に届いていないか
            [one, _] => {
                let k = usize::from(!one);
                // 面の外へ向かう向き。`sides` の先の面では、縁の右
                let beyond = scale(cross(ahead, normals[k]), if one { 1.0 } else { -1.0 });
                dot(sub(self.tip(sides, p), self.moved(sides[k], p)), beyond) > TOLERANCE
            }
        }
    }

    /// 縁の点 `p` での断面で、両側のずらした面が出会う点。
    fn tip(&self, sides: [FaceId; 2], p: P3) -> P3 {
        let [m, n] = sides.map(|f| self.outward(f, p));
        let [a, b] = sides.map(|f| if self.moves(f) { self.by } else { 0.0 });
        let sine = cross(m, n);
        let flat = dot(m, n);
        let toward = match self.moves(sides[0]) && self.moves(sides[1]) {
            // 同じだけ動くなら、法線の和の向き。折れが小さくても桁が落ちない
            true => scale(add(m, n), self.by / (1.0 + flat)),
            false => {
                let own = add(scale(m, a - b * flat), scale(n, b - a * flat));
                scale(own, 1.0 / dot(sine, sine))
            }
        };
        // 面の断面がまっすぐなら、これが答え。曲がっていれば、ここから寄せる
        common_point(add(p, toward), &sides.map(|f| self.surfaces[f.index()]))
    }

    /// 頂点に集まる縁。
    fn around(&self, v: VertexId) -> Vec<EdgeId> {
        let edges = (0..self.sides.len() as u32).map(EdgeId);
        edges.filter(|&e| self.body.edge(e).ends.contains(&v)).collect()
    }

    /// すき間の開く縁が 3 本集まる角で、3 本の棒の間に残る六面体。
    ///
    /// ```text
    ///   角 ── 1 枚の面を離した点（3 つ） ── 2 枚を離した面の出会う点（3 つ） ── 3 枚の出会う点
    /// ```
    fn gem(&self, v: VertexId) -> Result<Option<Layer>> {
        let around = self.around(v);
        let mut faces: Vec<FaceId> = around.iter().flat_map(|e| self.sides[e.index()]).collect();
        faces.sort_unstable();
        faces.dedup();
        let [a, b, c] = faces[..] else { return Ok(None) };
        let is_open = |e: &EdgeId| self.opens(*e, self.sides[e.index()]);
        let is_flat = |f: &FaceId| matches!(self.surfaces[f.index()], Surface::Plane(_));
        if around.len() != 3 || !around.iter().all(is_open) || !faces.iter().all(is_flat) {
            return Ok(None);
        }
        let p = self.body.vertex(v);
        let normals = [a, b, c].map(|f| self.outward(f, p));
        let [l, m, n] = normals;
        let det = dot(l, cross(m, n));
        let toward = [cross(m, n), cross(n, l), cross(l, m)];
        let far = [a, b, c]
            .iter()
            .zip(toward)
            .fold(p, |far, (&f, d)| match self.moves(f) {
                true => along(far, d, self.by / det),
                false => far,
            });
        let [i, j, k] = [a, b, c].map(|f| self.moved(f, p));
        let [ij, jk, ki] = [[a, b], [b, c], [c, a]].map(|s| self.tip(s, p));
        // 立方体の頂点と同じ並び: 番号の 1 の位が a、2 の位が b、4 の位が c
        let points = [p, i, j, ij, k, ki, jk, far];
        const SIDES: [[usize; 4]; 6] = [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ];
        // 動かない面では、離した点が角に重なる。重なった点は 1 つにまとめる
        let same = |n: usize| {
            (0..n)
                .find(|&m| distance(points[m], points[n]) < TOLERANCE)
                .unwrap_or(n)
        };
        let mut draft = Draft::default();
        let mut corners: HashMap<usize, VertexId> = HashMap::new();
        let mut lines: HashMap<[usize; 2], EdgeId> = HashMap::new();
        let mut from = Vec::new();
        for (side, own) in SIDES
            .into_iter()
            .zip([None, Some(a), None, Some(b), None, Some(c)])
        {
            let mut around: Vec<usize> = side.into_iter().map(same).collect();
            around.dedup();
            if around.first() == around.last() {
                around.pop();
            }
            if around.len() < 3 {
                continue;
            }
            let next = |n: usize| around[(n + 1) % around.len()];
            let run = around.iter().enumerate().map(|(n, &from)| {
                let to = next(n);
                let key = [from.min(to), from.max(to)];
                let edge = *lines.entry(key).or_insert_with(|| {
                    let [p, q] = key.map(|n| points[n]);
                    let direction = unit(sub(q, p));
                    let line = Curve::Line { origin: p, direction };
                    let ends = key.map(|n| *corners.entry(n).or_insert_with(|| draft.vertex(points[n])));
                    draft.edge(line, (0.0, distance(p, q)), ends)
                });
                Coedge {
                    edge,
                    forward: from < to,
                }
            });
            let run = run.collect();
            let at = |n: usize| points[around[n % around.len()]];
            let x = unit(sub(at(1), at(0)));
            let normal = unit(cross(sub(at(2), at(0)), sub(at(3), at(1))));
            draft.face(
                Surface::Plane(Plane(Frame::new(at(0), x, cross(normal, x)))),
                false,
                vec![run],
            );
            // 動かない面の上の側は、立体の面と重なって消える
            from.push(own.filter(|&f| self.moves(f)));
        }
        Ok(Some((draft.righted()?.0, from)))
    }
}

/// 断面を平面に描いて、立体にする。`kept` は、長さのある辺の始まりの点。由来の `segment` は、その辺の番号に直す。
fn section_solid(
    plane: &Frame,
    section: &[P3; 4],
    bulges: &[Option<[P3; 2]>; 4],
    kept: &[usize],
    raise: impl Fn(Region) -> Result<outline::Made>,
) -> Result<outline::Made> {
    let flat = |p: P3| {
        let [x, y, _] = plane.local(p);
        [x, y]
    };
    let side = |i: usize| {
        let [start, end] = [i, (i + 1) % kept.len()].map(|i| flat(section[kept[i]]));
        match bulges[kept[i]] {
            None => Ok(Segment::Line { start, end }),
            Some([quarter, middle]) => arc([start, flat(quarter), flat(middle), end]).ok_or(
                Error::Unsupported("断面が円弧でない面の、へこんだ縁へ食い込む動かし方"),
            ),
        }
    };
    let mut outer = (0..kept.len()).map(side).collect::<Result<Vec<_>>>()?;
    let mut names = kept.to_vec();
    // 輪は反時計回りに描く
    if area(&outer) < 0.0 {
        outer = reversed(&outer);
        names.reverse();
    }
    let (body, origins) = raise(Region::plain(outer))?;
    let named = |o: Origin| match o {
        Origin::Side {
            region,
            outline,
            segment,
        } => Origin::Side {
            region,
            outline,
            segment: names[segment],
        },
        end => end,
    };
    Ok((body, origins.into_iter().map(named).collect()))
}

/// 4 点を順に通る円弧。1 つの円に乗っていなければ `None`。
fn arc([from, early, by, to]: [P2; 4]) -> Option<Segment> {
    let (a, b) = (sub2(by, from), sub2(to, from));
    let twice = 2.0 * cross2(a, b);
    if twice.abs() < TOLERANCE.powi(2) {
        return None;
    }
    let (aa, bb) = (dot2(a, a), dot2(b, b));
    let out = [(b[1] * aa - a[1] * bb) / twice, (a[0] * bb - b[0] * aa) / twice];
    let off = distance2(sub2(early, from), out) - norm2(out);
    if off.abs() > TOLERANCE {
        return None;
    }
    let angle = |p: P2| (p[1] - out[1]).atan2(p[0] - out[0]);
    let turn = (angle(b) - angle([0.0; 2])).rem_euclid(TAU);
    Some(Segment::Arc {
        center: [from[0] + out[0], from[1] + out[1]],
        radius: norm2(out),
        start: angle([0.0; 2]),
        sweep: if twice > 0.0 { turn } else { turn - TAU },
    })
}
