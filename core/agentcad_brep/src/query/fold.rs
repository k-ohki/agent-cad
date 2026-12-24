//! エッジの折れ方: 出っ張っているか、へこんでいるか、なめらかに続くか。

use crate::math::*;
use crate::topo::{Body, EdgeId, FaceId};

/// エッジの真ん中での折れ方。
pub struct Fold {
    pub p: P3,
    /// 進む向き
    pub ahead: P3,
    /// 両側の面の、外向きの法線
    pub normals: [P3; 2],
    /// 折れの大きさ（法線どうしの sin）。正なら出っ張り、負ならへこみ
    pub bend: f64,
}

/// `sides` は、エッジの両側の面（[`Body::sides`]）。
pub fn fold(body: &Body, id: EdgeId, sides: [FaceId; 2]) -> Fold {
    let edge = body.edge(id);
    let middle = (edge.range.0 + edge.range.1) / 2.0;
    let p = edge.curve.point(middle);
    let sign = (edge.range.1 - edge.range.0).signum();
    let ahead = scale(unit(edge.curve.velocity(middle)), sign);
    let normals = sides.map(|f| {
        let face = &body.faces()[f.index()];
        scale(face.surface.near(p).1, if face.flipped { -1.0 } else { 1.0 })
    });
    let bend = dot(cross(normals[0], normals[1]), ahead);
    Fold {
        p,
        ahead,
        normals,
        bend,
    }
}

/// エッジの端 `end` から、別のエッジへ折れずに続くか。
pub fn is_smooth(body: &Body, (one, end): (EdgeId, usize), other: EdgeId) -> bool {
    let v = body.edge(one).ends[end];
    // 端から離れていく向き
    let leaving = |e: EdgeId, end: usize| {
        let edge = body.edge(e);
        let t = [edge.range.0, edge.range.1];
        scale(unit(edge.curve.velocity(t[end])), (t[1 - end] - t[end]).signum())
    };
    let own = leaving(one, end);
    let is_next = |k: usize| body.edge(other).ends[k] == v && norm(add(own, leaving(other, k))) < 1e-6;
    one != other && [0, 1].into_iter().any(is_next)
}
