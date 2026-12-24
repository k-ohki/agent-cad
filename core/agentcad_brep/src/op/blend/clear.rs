//! 段 4: 丸みが、ほかの縁にぶつかっていないかを確かめる。
//!
//! 立体の検査（[`crate::topo::check`]）は、つながりと体積の向きしか見ない。大きすぎる丸みは、つながりの正しいまま面が裏返ったり
//! 重なったりするので、ここで断る。

use std::collections::HashMap;

use super::band::Band;
use crate::error::{Error, Result};
use crate::geom::Curve;
use crate::math::*;
use crate::query::locate::{Patch, Place};
use crate::topo::{Body, Coedge, EdgeId, FaceId};

/// 新しい線が、同じ面のほかの縁にぶつからず、面の穴を飲み込んでもいないか。
pub fn check(old: &Body, bands: &HashMap<EdgeId, Band>, body: &Body, fresh: &[EdgeId]) -> Result<()> {
    const HIT: Error = Error::Unsupported("丸みが、ほかの縁にぶつかる形");
    for face in body.faces() {
        let edges: Vec<EdgeId> = face.loops.iter().flatten().map(|c| c.edge).collect();
        for &new in edges.iter().filter(|e| fresh.contains(e)) {
            let own = body.span(new);
            for &other in edges.iter().filter(|&&e| e != new) {
                let span = body.span(other);
                let shared = |p: P3| {
                    let near = |q: &P3| distance(*q, p) < 10.0 * TOLERANCE;
                    own.ends.iter().any(near) && span.ends.iter().any(near)
                };
                let mut at = own.curve.meets(span.curve).into_iter();
                if at.any(|p| own.touches(p) && span.touches(p) && !shared(p)) {
                    return Err(HIT);
                }
            }
        }
    }
    // 線が交わらなくても、広がった穴が、縮んだ外形をまるごと飲み込むことがある
    for (i, face) in body.faces().iter().enumerate() {
        let is_new = |l: &Vec<Coedge>| l.iter().any(|c| fresh.contains(&c.edge));
        if face.surface.period().is_some() || !face.loops.iter().any(is_new) {
            continue;
        }
        // 輪の並び順に決まりは無い。外形は、いちばん大きく広がる輪
        let size = |l: &Vec<Coedge>| {
            let mut bounds = Bounds::EMPTY;
            let points = l
                .iter()
                .flat_map(|&c| [0.0, 0.25, 0.5, 0.75].map(|s| body.run(c).point(s)));
            points.for_each(|p| bounds.include(p));
            distance(bounds.lo, bounds.hi)
        };
        let outer = face.loops.iter().max_by(|a, b| size(a).total_cmp(&size(b)));
        for hole in face.loops.iter().filter(|l| Some(*l) != outer) {
            let mut rest = Patch::new(body, FaceId(i as u32));
            let others = face.loops.iter().filter(|l| *l != hole).flatten();
            rest.spans = others.map(|&c| body.run(c)).collect();
            if rest.locate(body.edge(hole[0].edge).point(0.5)) != Place::In {
                return Err(HIT);
            }
        }
    }
    for (id, band) in bands {
        let edge = old.edge(*id);
        let around = old
            .faces()
            .iter()
            .filter(|f| f.loops.iter().flatten().any(|c| c.edge == *id));
        for face in around {
            for l in face
                .loops
                .iter()
                .filter(|l| l.iter().all(|c| !bands.contains_key(&c.edge)))
            {
                let p = old.edge(l[0].edge).point(0.5);
                let t = edge.curve.parameter(p);
                let (foot, reach) = (edge.curve.point(t), edge.curve.ahead(edge.range, t));
                let is_beside = (0.0..=(edge.range.1 - edge.range.0).abs()).contains(&reach);
                let wide = |c: &Curve| distance(c.point(t), foot);
                if is_beside && distance(p, foot) < band.contacts.iter().map(wide).fold(0.0, f64::max) {
                    return Err(HIT);
                }
            }
        }
    }
    Ok(())
}
