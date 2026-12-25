//! 段 6（抜き勾配）: 倒した壁どうしが食い込む形。
//!
//! 倒す面ごとに、元の面と倒した面の間の**くさび**を作り、立体から引く（材料が太くなる側では、足す）。シェルの [`super::layers`] と同じ
//! 考えで、違うのは、動く長さが中立面からの高さに比例すること。
//!
//! ```text
//!   上から見た、ある高さの切り口（▒ がくさび）
//!
//!   ┏━━━━━━━━┓          どの縁も: 倒した 2 面の出会う線まで（両隣が 1 枚の壁を共有する）
//!   ┃▒▒▒▒▒▒▒▒▒▒┃          短い面の、出っ張った縁: 面に直角に切る（両隣が重なる）
//!   ┃▒┌────┐▒┃          動かない面との縁: その面まで
//!   ┃▒│    ┼▒┗━━━
//!   ┃▒│     ▒▒▒▒▒
//! ```
//!
//! 元の縁・倒した 2 面の出会う線・中立面が 1 点に集まるので、間の壁は 1 枚の平面になる。へこんだ縁の間も初めから埋まるので、シェルの
//! 棒や六面体は要らない。短い面を分ける理由は [`Tilt::wedges`]。
//!
//! 1 枚のくさびでは済まない所は、中立面に平行に切り、別々に倒して合わせ直す。
//! - 立体が中立面をまたぐとき: 中立面で切る（材料の増える側と減る側が分かれる）
//! - 1 本の縦の縁が、段を境に出っ張りからへこみに変わるとき: その高さで切る（横の壁が、上と下で違う）
//! - 丸みの半径を使い切る高さ（倒した円すいの頂点）があるとき: その高さで切る。頂点から先の段では、丸みを平らに戻してから倒す（[`blunt`]）
//! - 面が段の所で内へ折れているとき: その高さで切る（へこんだ縁へ延びたくさびが、棚の幅を使い切ることがある）

use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, TAU};

use super::clash::HIT;
use super::slab::{Layer, Slab};
use super::{common_point, replaced, Spent, Surfaces};
use crate::error::{Error, Result};
use crate::geom::section::{Region, Segment};
use crate::geom::{Plane, Surface};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::op::extrude::extrude;
use crate::query::unroll::difference;
use crate::topo::{Body, Coedge, FaceId};

/// これより小さい折れは、なめらかな縁とみなす。
const SMOOTH: f64 = 1e-6;

/// 中立面 `neutral` のまわりに倒した立体と、面ごとの元の面。`surfaces` は面ごとの、倒した曲面（動かない面では元のまま）。
pub fn wedged(body: &Body, surfaces: &[Surface], neutral: &Frame) -> Result<(Body, Vec<FaceId>)> {
    leaned(body, surfaces, neutral)?.ok_or(HIT)
}

/// 中立面から離れていくと半径の減る面が、使い切られる高さ（円すいの頂点）。
fn spent_at(surface: &Surface, neutral: &Frame) -> Option<f64> {
    match surface {
        Surface::Cone(cone) => Some(neutral.local(cone.frame.origin)[2]),
        _ => None,
    }
}

/// 使い切られた丸みの代わりに置く、丸みに接する平面と、それを倒した平面。両隣を延ばした角へ戻せばよいときと、穴をふさぐときは `None`。
///
/// 角は、曲がりが大きいほど丸みから離れ、半周で無くなる。だから 120° を超える丸みは、角の先を落とした形に戻す。戻して増えた所は、どちらの
/// 形でも、くさびが必ず取り除く（倒した平面は、どれも円すいの頂点を通る）。
fn blunt(body: &Body, f: FaceId, leaned: &Surface) -> Result<Option<[Surface; 2]>> {
    let face = &body.faces()[f.index()];
    if face.loops.iter().all(|around| around.len() == 1) {
        return Ok(None);
    }
    let Surface::Cone(cone) = leaned else {
        return Err(HIT);
    };
    // 軸のまわりの角度で、丸みの両端を探す。始まりの点から測ると、どちら回りか決まらないので、両端からいちばん遠い点から測る
    let edges = face.loops.iter().flatten();
    let angles: Vec<f64> = edges
        .flat_map(|&c| [0.0, 0.25, 0.5, 0.75, 1.0].map(|s| body.run(c).point(s)))
        .map(|p| {
            let [x, y, _] = cone.frame.local(p);
            y.atan2(x)
        })
        .collect();
    let reach = |from: f64| {
        let around = angles.iter().map(|&a| difference(a, from, Some(TAU)));
        around.fold([0.0; 2], |[lo, hi]: [f64; 2], d| [lo.min(d), hi.max(d)])
    };
    let widest = |from: f64| reach(from).into_iter().map(f64::abs).fold(0.0, f64::max);
    let inner = angles
        .iter()
        .copied()
        .min_by(|&a, &b| widest(a).total_cmp(&widest(b)));
    let inner = inner.ok_or(HIT)?;
    let [lo, hi] = reach(inner);
    let half = (hi - lo) / 2.0;
    if half < FRAC_PI_3 + SMOOTH {
        return Ok(None);
    }
    if half > FRAC_PI_2 + SMOOTH {
        return Err(Error::Unsupported("半周を超える丸みを使い切る抜き勾配"));
    }
    let middle = inner + (lo + hi) / 2.0;
    let [x, y, z] = cone.frame.local(body.point_on(f));
    let r = x.hypot(y);
    let touch = cone.frame.point([r * middle.cos(), r * middle.sin()], z);
    let flat = |surface: &Surface, on: P3, at: P3| {
        let across = surface.rightward(on);
        let frame = Frame::new(at, across, cross(surface.normal(on), across));
        Surface::Plane(Plane(frame))
    };
    let on_cone = leaned.point([middle, 1.0]);
    Ok(Some([
        flat(&face.surface, touch, touch),
        flat(leaned, on_cone, cone.frame.origin),
    ]))
}

/// 使い切られた丸み `gone` を平らに（穴は、ふさいだ形に）戻してから、倒す。
fn sharpened(
    body: &Body,
    surfaces: &[Surface],
    neutral: &Frame,
    gone: &[bool],
) -> Result<Option<(Body, Vec<FaceId>)>> {
    let pairs = (0..surfaces.len()).map(|i| match gone[i] {
        true => blunt(body, FaceId(i as u32), &surfaces[i]),
        false => Ok(Some([body.faces()[i].surface.clone(), surfaces[i].clone()])),
    });
    let pairs = pairs.collect::<Result<Vec<_>>>()?;
    let left: Surfaces = pairs.iter().map(|p| p.as_ref().map(|p| p[0].clone())).collect();
    let sharp = replaced(body, &left, &Spent::default())?;
    let own = sharp.faces.iter().filter_map(|f| pairs[f.index()].as_ref());
    let own: Vec<Surface> = own.map(|p| p[1].clone()).collect();
    let made = leaned(&sharp.body, &own, neutral)?;
    let named = |f: FaceId| sharp.faces[f.index()];
    Ok(made.map(|(body, from)| (body, from.into_iter().map(named).collect())))
}

/// 倒した立体。何も残らなければ `None`。
fn leaned(body: &Body, surfaces: &[Surface], neutral: &Frame) -> Result<Option<(Body, Vec<FaceId>)>> {
    let tilt = Tilt {
        body,
        surfaces,
        sides: body.sides(),
    };
    let heights: Vec<f64> = body.outline().iter().map(|&p| neutral.local(p)[2]).collect();
    let (low, high) = (heights.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &h| {
        (lo.min(h), hi.max(h))
    });
    let is_inside = |h: &f64| low + TOLERANCE < *h && *h < high - TOLERANCE;
    let mut cuts: Vec<f64> = match is_inside(&0.0) {
        true => vec![0.0],
        false => {
            let Some(adds) = tilt.grows()? else {
                let all = (0..surfaces.len() as u32).map(FaceId);
                return Ok(Some((body.clone(), all.collect())));
            };
            // 立体は中立面の片側だけにある。中立面と立体の間に頂点のある円すいは、もう使い切られている
            let spent: Vec<Option<f64>> = (0..surfaces.len())
                .map(|i| spent_at(&surfaces[i], neutral).filter(|_| tilt.moves(FaceId(i as u32))))
                .collect();
            let is_above = low > -TOLERANCE;
            let is_gone = |at: &Option<f64>| match (*at, is_above) {
                (Some(at), true) => 0.0 < at && at < low + TOLERANCE,
                (Some(at), false) => high - TOLERANCE < at && at < 0.0,
                (None, _) => false,
            };
            let gone: Vec<bool> = spent.iter().map(is_gone).collect();
            if gone.contains(&true) {
                return sharpened(body, surfaces, neutral, &gone);
            }
            let forks = tilt.forks(adds)?.into_iter().map(|p| neutral.local(p)[2]);
            let mut at: Vec<f64> = forks
                .chain(spent.into_iter().flatten())
                .filter(is_inside)
                .collect();
            if at.is_empty() {
                return tilt.carved(adds);
            }
            at.sort_by(f64::total_cmp);
            at.dedup_by(|b, a| *b - *a < TOLERANCE);
            at
        }
    };
    cuts.insert(0, low - 1.0);
    cuts.push(high + 1.0);
    let mut parts: Vec<(Body, Vec<Option<usize>>)> = Vec::new();
    for w in cuts.windows(2) {
        let (part, sources) = match boolean(Operation::Common, &[body, &slice(body, neutral, w[0], w[1])?]) {
            Ok(made) => made,
            // この高さには材料が無い
            Err(Error::Invalid(_)) => continue,
            Err(e) => return Err(e),
        };
        let own = |s: &Vec<u32>| Some(s[0] as usize).filter(|&i| i < surfaces.len());
        let from: Vec<Option<usize>> = sources.iter().map(own).collect();
        let moved = part.faces().iter().zip(&from).map(|(face, from)| match from {
            Some(i) => surfaces[*i].clone(),
            None => face.surface.clone(),
        });
        if let Some((made, names)) = leaned(&part, &moved.collect::<Vec<_>>(), neutral)? {
            parts.push((made, names.iter().map(|f| from[f.index()]).collect()));
        }
    }
    if parts.is_empty() {
        return Ok(None);
    }
    let bodies: Vec<&Body> = parts.iter().map(|p| &p.0).collect();
    let (made, sources) = boolean(Operation::Union, &bodies)?;
    // 切り口は合わせ直すと消えるか、同じ高さの元の面とまとまる
    let names: Vec<Option<usize>> = parts.iter().flat_map(|p| p.1.iter().copied()).collect();
    let named = |s: &Vec<u32>| {
        s.iter()
            .find_map(|&k| names[k as usize])
            .map(|i| FaceId(i as u32))
    };
    let from: Option<Vec<FaceId>> = sources.iter().map(named).collect();
    Ok(Some((made, from.ok_or(HIT)?)))
}

/// 中立面に平行な、立体を覆う板。
fn slice(body: &Body, neutral: &Frame, from: f64, to: f64) -> Result<Body> {
    let mut bounds = Bounds::EMPTY;
    for p in body.outline() {
        let [x, y, _] = neutral.local(p);
        bounds.include([x, y, 0.0]);
    }
    let margin = 1.0 + distance(bounds.lo, bounds.hi);
    let [[a, b, _], [c, d, _]] = [bounds.lo.map(|v| v - margin), bounds.hi.map(|v| v + margin)];
    let corners = [[a, b], [c, b], [c, d], [a, d]];
    let side = |k: usize| Segment::Line {
        start: corners[k],
        end: corners[(k + 1) % 4],
    };
    Ok(extrude(neutral, &[Region::plain((0..4).map(side).collect())], from, to)?.0)
}

struct Tilt<'a> {
    body: &'a Body,
    surfaces: &'a [Surface],
    sides: Vec<[FaceId; 2]>,
}

impl Tilt<'_> {
    fn moved(&self) -> impl Iterator<Item = FaceId> + '_ {
        (0..self.surfaces.len() as u32)
            .map(FaceId)
            .filter(|&f| self.moves(f))
    }

    /// 材料が増えるか。動く面が無ければ `None`。中立面の片側だけにある立体で使う。
    fn grows(&self) -> Result<Option<bool>> {
        let mut grows = None;
        for f in self.moved() {
            let edges = self.body.faces()[f.index()].loops.iter().flatten();
            let points = edges.flat_map(|&c| [0.0, 0.3, 0.6].map(|s| self.body.run(c).point(s)));
            for by in points
                .map(|p| self.moved_by(f, p))
                .filter(|by| by.abs() > TOLERANCE)
            {
                if *grows.get_or_insert(by > 0.0) != (by > 0.0) {
                    return Err(Error::Unsupported(
                        "材料の増える面と減る面が混ざる、食い込むほど大きな抜き勾配",
                    ));
                }
            }
        }
        Ok(grows)
    }

    /// 1 枚のくさびでは済まない角。面が内へ折れている角と、まっすぐ続く 2 本の縁で横の壁の向きが変わる角（縦の縁が、段を境に
    /// 出っ張りからへこみに変わる所など）。
    fn forks(&self, adds: bool) -> Result<Vec<P3>> {
        let mut out = Vec::new();
        for f in self.moved() {
            for around in &self.body.faces()[f.index()].loops {
                for (i, &c) in around.iter().enumerate() {
                    let pair = [around[(i + around.len() - 1) % around.len()], c];
                    let p = self.body.vertex(self.body.ends(c)[0]);
                    let ahead = pair.map(|c| {
                        let run = self.body.run(c);
                        let way = (run.range.1 - run.range.0).signum();
                        scale(unit(run.curve.velocity(run.curve.parameter(p))), way)
                    });
                    if self.surfaces[f.index()].height(p).abs() < TOLERANCE {
                        continue;
                    }
                    let turn = dot(cross(ahead[0], ahead[1]), self.outward(f, p));
                    if turn.abs() > SMOOTH {
                        if turn < 0.0 {
                            out.push(p);
                        }
                        continue;
                    }
                    let upright = vec![true; self.surfaces.len()];
                    let [m, n] = [pair[0], c].map(|c| self.wall(f, c, adds, &upright));
                    let [m, n] = [m?, n?].map(|w| w.0.normal(p));
                    if norm(cross(m, n)) > SMOOTH {
                        out.push(p);
                    }
                }
            }
        }
        Ok(out)
    }

    /// 倒す面ごとのくさびを引いた（足した）立体と、面ごとの元の面。何も残らなければ `None`。
    fn carved(&self, adds: bool) -> Result<Option<(Body, Vec<FaceId>)>> {
        let layers = self.wedges(adds)?;
        let all = (0..self.surfaces.len() as u32).map(FaceId);
        let mut origins: Vec<Option<FaceId>> = all.map(|f| (!self.moves(f)).then_some(f)).collect();
        origins.extend(layers.iter().flat_map(|l| &l.1));
        let bodies: Vec<&Body> = (std::iter::once(self.body))
            .chain(layers.iter().map(|l| &l.0))
            .collect();
        let operation = if adds { Operation::Union } else { Operation::Cut };
        let (made, sources) = match boolean(operation, &bodies) {
            Err(Error::Invalid(_)) => return Ok(None),
            made => made?,
        };
        let named = |s: &Vec<u32>| s.iter().find_map(|&k| origins[k as usize]);
        let from: Option<Vec<FaceId>> = sources.iter().map(named).collect();
        Ok(Some((made, from.ok_or(HIT)?)))
    }

    fn moves(&self, f: FaceId) -> bool {
        self.surfaces[f.index()] != self.body.faces()[f.index()].surface
    }

    /// 面の点での、立体の外への法線。
    fn outward(&self, f: FaceId, p: P3) -> P3 {
        let face = &self.body.faces()[f.index()];
        scale(face.surface.normal(p), if face.flipped { -1.0 } else { 1.0 })
    }

    /// 面の点から倒した面までの、立体の外へ測った長さ。
    fn moved_by(&self, f: FaceId, p: P3) -> f64 {
        let height = self.surfaces[f.index()].height(p);
        if self.body.faces()[f.index()].flipped {
            height
        } else {
            -height
        }
    }

    /// 倒す面ごとのくさび。
    ///
    /// 出っ張った縁では、横の壁を両隣で共有する（倒した 2 面の出会う線まで）。短い面では、両端の壁が途中で交差して、共有できない。その面の
    /// 縁だけは、面に直角な壁にして、両隣を重ねる。初めから全部を直角にすると、まっすぐや直角に近い角で、隣の面とわずかに向きの違う
    /// 壁になり、間に幅が µm の切れ端が残る。
    fn wedges(&self, adds: bool) -> Result<Vec<Layer>> {
        let mut is_short = vec![false; self.surfaces.len()];
        let mut layers = Vec::new();
        for f in self.moved() {
            let made = self.wedge(f, adds, &is_short);
            layers.push((f, made));
        }
        for (f, made) in &layers {
            is_short[f.index()] = matches!(made, Err(Error::Unsupported(_)));
        }
        let touches_short = |f: FaceId| {
            let mut edges = self.body.faces()[f.index()].loops.iter().flatten();
            edges.any(|c| self.sides[c.edge.index()].iter().any(|s| is_short[s.index()]))
        };
        let settle = |(f, made): (FaceId, Result<Layer>)| match touches_short(f) {
            true => self.wedge(f, adds, &is_short),
            false => made,
        };
        layers.into_iter().map(settle).collect()
    }

    fn wedge(&self, f: FaceId, adds: bool, is_short: &[bool]) -> Result<Layer> {
        let far = &self.surfaces[f.index()];
        let on_far = |p: P3| along(p, far.normal(p), -far.height(p));
        let slab = Slab {
            body: self.body,
            face: f,
            far,
            adds,
            wall: &|c| self.wall(f, c, adds, is_short),
            corner: &|p, [a, b]| common_point(on_far(p), &[far, a, b]),
            along: &|p, wall| common_point(on_far(p), &[far, wall]),
        };
        slab.build()
    }

    /// 縁に沿って立つ、くさびの横の壁と、それが動かない面の続きなら、その面。
    fn wall(&self, f: FaceId, c: Coedge, adds: bool, is_short: &[bool]) -> Result<(Surface, Option<FaceId>)> {
        let [a, b] = self.sides[c.edge.index()];
        let other = if a == f { b } else { a };
        if !self.moves(other) {
            return Ok((self.surfaces[other.index()].clone(), Some(other)));
        }
        let run = self.body.run(c);
        let p = run.point(0.5);
        let sweep = run.range.1 - run.range.0;
        let ahead = scale(
            unit(run.curve.velocity(run.range.0 + sweep / 2.0)),
            sweep.signum(),
        );
        let normals = [f, other].map(|f| self.outward(f, p));
        // 輪は、材料を左に見て回る。正なら出っ張り
        let bend = dot(cross(normals[0], normals[1]), ahead);
        let walls = [f, other].map(|f| &self.surfaces[f.index()]);
        let is_shared = bend.abs() > SMOOTH
            && ((bend > 0.0) == adds || !(is_short[f.index()] || is_short[other.index()]));
        let toward = |p: P3| match is_shared {
            true => sub(common_point(p, &walls), p),
            false => self.outward(f, p),
        };
        // 縁が中立面の上にあれば、どこへも動かず、壁は使われない
        let steepest = [0.0, 0.5, 1.0].map(|s| toward(run.point(s)));
        let up = steepest.into_iter().max_by(|a, b| norm(*a).total_cmp(&norm(*b)));
        let up = up.filter(|&up| norm(up) > TOLERANCE).unwrap_or(normals[0]);
        let flat = Surface::Plane(Plane(Frame::new(
            p,
            ahead,
            unit(along(up, ahead, -dot(up, ahead))),
        )));
        let holds = |s: f64| {
            let p = run.point(s);
            let q = along(p, toward(p), 1.0);
            [p, q].iter().all(|&p| flat.height(p).abs() < TOLERANCE)
        };
        match [0.0, 0.2, 0.5, 0.8, 1.0].into_iter().all(holds) || self.is_still(c, walls[0]) {
            true => Ok((flat, None)),
            false => Err(Error::Unsupported("曲がった縁へ食い込むほど大きな抜き勾配")),
        }
    }

    fn is_still(&self, c: Coedge, far: &Surface) -> bool {
        let run = self.body.run(c);
        [0.0, 0.3, 0.7, 1.0]
            .iter()
            .all(|&s| far.height(run.point(s)).abs() < TOLERANCE)
    }
}
