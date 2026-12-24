//! 段 4: 面どうしがぶつかっていないかを確かめる。
//!
//! 立体の検査（[`crate::topo::check`]）は、つながりと体積の向きしか見ない。動かしすぎた面は、つながりの正しいまま、離れた所の面を
//! 突き抜けることがある。

use crate::error::{Error, Result};
use crate::geom::{Crossings, Surface};
use crate::math::*;
use crate::query::locate::{Patch, Place, Span};
use crate::topo::{Body, Coedge, EdgeId, FaceId};

pub const HIT: Error = Error::Unsupported("面どうしがぶつかるほど大きな動かし方");

pub fn check(body: &Body) -> Result<()> {
    let faces: Vec<Patch> = (0..body.faces().len())
        .map(|i| Patch::new(body, FaceId(i as u32)))
        .collect();
    let sides = body.sides();
    for (i, sides) in sides.iter().enumerate() {
        let span = body.span(EdgeId(i as u32));
        let own = span.bounds();
        let others = (0..faces.len()).filter(|&f| !sides.contains(&FaceId(f as u32)));
        for f in others.filter(|&f| faces[f].bounds.touches(&own)) {
            if is_hit(&span, &faces[f]) {
                return Err(HIT);
            }
        }
    }
    let is_flat = |f: &&FaceId| matches!(body.faces()[f.index()].surface, Surface::Plane(_));
    let all: Vec<FaceId> = (0..faces.len()).map(|i| FaceId(i as u32)).collect();
    match all.iter().filter(is_flat).all(|&f| is_nested(body, f)) {
        true => Ok(()),
        false => Err(HIT),
    }
}

/// エッジが、縁を共有しない面に当たるか。角を共有しているだけなら、当たっていない。
fn is_hit(span: &Span, face: &Patch) -> bool {
    let corners: Vec<P3> = face.spans.iter().flat_map(|s| s.ends).collect();
    let shared = |p: &P3| corners.iter().any(|&q| distance(*p, q) < TOLERANCE);
    let at = match face.surface.crossings(span.curve) {
        Crossings::At(at) => at.into_iter().map(|t| span.curve.point(t)).collect(),
        // 同じ平面の上の、隣の面の縁
        Crossings::Within => vec![span.point(0.3), span.point(0.7)],
    };
    at.into_iter().any(|p| {
        // 共有する角から出てすぐは、面に接したまま離れていくことがある
        let leaves = |&q: &P3| {
            let between = span.curve.parameter(scale(add(p, q), 0.5));
            face.surface.height(span.curve.point(between)).abs() < JOINT
        };
        span.touches(p) && !span.ends.iter().filter(|q| shared(q)).any(leaves) && face.locate(p) != Place::Out
    })
}

/// 平らな面の穴が、どれも外形の中にあるか。線が交わらなくても、広がった穴が、縮んだ外形をまるごと飲み込むことがある。
fn is_nested(body: &Body, id: FaceId) -> bool {
    let face = &body.faces()[id.index()];
    let side = if face.flipped { -1.0 } else { 1.0 };
    let area = |l: &Vec<Coedge>| {
        let round = l
            .iter()
            .flat_map(|&c| (0..8).map(move |k| body.run(c).point(f64::from(k) / 8.0)));
        let points: Vec<P2> = round.map(|p| face.surface.uv(p)).collect();
        let next = |i: usize| points[(i + 1) % points.len()];
        points
            .iter()
            .enumerate()
            .map(|(i, &p)| side * cross2(p, next(i)))
            .sum::<f64>()
    };
    let (outer, holes): (Vec<_>, Vec<_>) = face.loops.iter().partition(|l| area(l) > 0.0);
    let [outer] = outer[..] else { return false };
    let mut whole = Patch::new(body, id);
    whole.spans = outer.iter().map(|&c| body.run(c)).collect();
    holes
        .iter()
        .all(|h| whole.locate(body.edge(h[0].edge).point(0.5)) == Place::In)
}
