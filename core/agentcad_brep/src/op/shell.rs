//! シェル: 立体の中をくり抜いて、壁だけを残す。
//!
//! 面をどれも厚さだけずらした立体を作り、大きいほうから小さいほうを引く。取り除く面はずらさないので、2 つの立体の面がそこで重なり、
//! 引くと口が開く。

use crate::error::{Error, Result};
use crate::geom::Surface;
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::op::reface::reface;
use crate::topo::{Body, FaceId};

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
    let moved = |(i, face): (usize, &crate::topo::Face)| -> Result<Option<Surface>> {
        match open.contains(&FaceId(i as u32)) {
            true => Ok(Some(face.surface.clone())),
            false => {
                let out = if face.flipped { -thickness } else { thickness };
                face.surface.shifted(out)
            }
        }
    };
    let surfaces = body
        .faces()
        .iter()
        .enumerate()
        .map(moved)
        .collect::<Result<_>>()?;
    let (other, from) = reface(body, &surfaces)?;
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
