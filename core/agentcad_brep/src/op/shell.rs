//! シェル: 立体の中をくり抜いて、壁だけを残す。
//!
//! 面をどれも厚さだけずらした立体を作り、大きいほうから小さいほうを引く。取り除く面はずらさないので、2 つの立体の面がそこで重なり、
//! 引くと口が開く。
//!
//! 取り除く面が丸みになめらかにつながっていると、ずらした丸みは取り除く面に届かない。そのときは、取り除く面もいったんずらし、
//! 間を首（[`neck`]）でつなぐ。
//!
//! ```text
//!        取り除く面
//!      ╭───┊━━━━━┊───╮
//!      │ ╭─┊     ┊─╮ │     ┊ 首の壁（丸みとの境から、面にまっすぐ）
//!      │ │         │ │
//! ```

use crate::error::{Error, Result};
use crate::geom::section::Region;
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::op::extrude::extrude;
use crate::op::outline::{self, drawn};
use crate::op::reface::{reface, Surfaces};
use crate::topo::{Body, EdgeId, Face, FaceId};

/// シェルの面の由来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 元の面のまま
    Kept(FaceId),
    /// 元の面から厚さだけ離れた面（取り除いた面では、外へのシェルの口の縁）
    Wall(FaceId),
}

/// `open` を取り除き、残りの面を厚さ |thickness| の壁にする（負なら内側へ、正なら外側へ厚みを付ける）。
pub fn shell(body: &Body, open: &[FaceId], thickness: f64) -> Result<(Body, Vec<Origin>)> {
    if thickness.is_nan() || thickness.abs() < TOLERANCE {
        return Err(Error::Invalid("厚さは 0 より大きくしてください"));
    }
    if open.iter().any(|f| f.index() >= body.faces().len()) {
        return Err(Error::Invalid("面がありません"));
    }
    let shifted = |f: FaceId| {
        let face = &body.faces()[f.index()];
        face.surface
            .shifted(if face.flipped { -thickness } else { thickness })
    };
    let moved = |f: FaceId| match open.contains(&f) {
        true => Ok(Some(body.faces()[f.index()].surface.clone())),
        false => shifted(f),
    };
    let mut surfaces: Surfaces = (0..body.faces().len() as u32)
        .map(|f| moved(FaceId(f)))
        .collect::<Result<_>>()?;
    let is_blended = |f: &&FaceId| !smooth_neighbours(body, **f, open, &surfaces).is_empty();
    let blended: Vec<FaceId> = open.iter().filter(is_blended).copied().collect();
    let necks: Vec<Body> = blended
        .iter()
        .map(|&f| neck(body, f, open, &surfaces, thickness))
        .collect::<Result<_>>()?;
    for &f in &blended {
        surfaces[f.index()] = shifted(f)?;
    }
    let (mut other, mut from) = reface(body, &surfaces)?;
    for (&f, neck) in blended.iter().zip(&necks) {
        let operation = if thickness < 0.0 {
            Operation::Union
        } else {
            Operation::Cut
        };
        let (made, sources) = boolean(operation, &[&other, neck])?;
        from = sources
            .iter()
            .map(|s| from.get(s[0] as usize).copied().unwrap_or(f))
            .collect();
        other = made;
    }
    let kept = (0..body.faces().len() as u32).map(|i| Origin::Kept(FaceId(i)));
    let walls = from.into_iter().map(Origin::Wall);
    let (bodies, origins): (_, Vec<Origin>) = match thickness < 0.0 {
        true => ([body, &other], kept.chain(walls).collect()),
        false => ([&other, body], walls.chain(kept).collect()),
    };
    let (made, sources) = boolean(Operation::Cut, &bodies)?;
    let origins = sources.iter().map(|s| origins[s[0] as usize]).collect();
    Ok((made, origins))
}

/// 面 `f` と、残ってずれる面とがなめらかにつながる所: (その面, 縁)。
fn smooth_neighbours(body: &Body, f: FaceId, open: &[FaceId], surfaces: &Surfaces) -> Vec<(FaceId, EdgeId)> {
    let sides = body.sides();
    let own = &body.faces()[f.index()];
    let next = own.loops.iter().flatten().map(|c| {
        let [a, b] = sides[c.edge.index()];
        (if a == f { b } else { a }, c.edge)
    });
    next.filter(|&(g, e)| {
        let p = body.edge(e).point(0.5);
        let is_smooth = norm(cross(
            own.surface.normal(p),
            body.faces()[g.index()].surface.normal(p),
        )) < 1e-6;
        is_smooth && !open.contains(&g) && surfaces[g.index()].is_some()
    })
    .collect()
}

/// 取り除く面と、それを厚さだけずらした面の間の立体。横の壁は、なめらかな縁では面に直角、ほかの縁ではずらした隣の面。
fn neck(body: &Body, f: FaceId, open: &[FaceId], surfaces: &Surfaces, thickness: f64) -> Result<Body> {
    let (plane, region): (Frame, Region) = drawn(body, f).ok_or(Error::Unsupported(
        "丸みとなめらかにつながる面のうち、平らでないか、縁が線・円弧・スプラインでない面を取り除くシェル",
    ))?;
    let smooth = smooth_neighbours(body, f, open, surfaces);
    let sides = body.sides();
    let (post, origins) = extrude(&plane, &[region], thickness.min(0.0), thickness.max(0.0))?;
    let wall = |(face, origin): (&Face, &outline::Origin)| match *origin {
        outline::Origin::Side { outline, segment, .. } => {
            let edge = body.faces()[f.index()].loops[outline][segment].edge;
            let [a, b] = sides[edge.index()];
            let next = if a == f { b } else { a };
            match smooth.contains(&(next, edge)) {
                true => Some(face.surface.clone()),
                false => surfaces[next.index()].clone(),
            }
        }
        _ => Some(face.surface.clone()),
    };
    let walls: Surfaces = post.faces().iter().zip(&origins).map(wall).collect();
    Ok(reface(&post, &walls)?.0)
}
