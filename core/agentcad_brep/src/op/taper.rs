//! 抜き勾配: 型から抜けるように、面を倒す。

use std::f64::consts::FRAC_PI_2;

use crate::error::{Error, Result};
use crate::geom::Surface;
use crate::math::*;
use crate::op::reface::reface;
use crate::topo::{Body, FaceId};

/// `faces` を、中立面 `neutral` と交わる線のまわりに倒す。中立面の法線の向き（引き抜く向き）に進むほど、材料が `angle`（rad）だけ
/// 細くなる（負なら太くなる）。角度は引き抜く向きから測り、もとの傾きにはよらない。
///
/// 2 つ目の値は、面ごとの元の面。
pub fn taper(body: &Body, faces: &[FaceId], neutral: &Frame, angle: f64) -> Result<(Body, Vec<FaceId>)> {
    // ごく小さい角度では、円すいの頂点が遠くなりすぎて、桁が落ちる
    if !(1e-5..FRAC_PI_2).contains(&angle.abs()) {
        return Err(Error::Invalid("角度は 0.001° 以上、90° 未満にしてください"));
    }
    if faces.iter().any(|f| f.index() >= body.faces().len()) {
        return Err(Error::Invalid("面がありません"));
    }
    let tilted = |i: usize| -> Result<Option<Surface>> {
        let face = &body.faces()[i];
        if !faces.contains(&FaceId(i as u32)) {
            return Ok(Some(face.surface.clone()));
        }
        // 材料は法線の逆の側にある。細くなる向きは、法線の逆
        let rate = if face.flipped { angle.tan() } else { -angle.tan() };
        face.surface
            .tilted(neutral, rate, reach(body, i, neutral))
            .map(Some)
    };
    let surfaces = (0..body.faces().len()).map(tilted).collect::<Result<_>>()?;
    reface(body, &surfaces)
}

/// 面の縁の、中立面から測った高さの範囲。隣の面との縁は倒すと動くので、少し広げておく。
fn reach(body: &Body, face: usize, neutral: &Frame) -> (f64, f64) {
    const MARGIN: f64 = 0.05;
    let coedges = body.faces()[face].loops.iter().flatten();
    let points = coedges.flat_map(|&c| (0..8).map(move |k| body.run(c).point(f64::from(k) / 8.0)));
    let (low, high) = points
        .map(|p| neutral.local(p)[2])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| {
            (lo.min(h), hi.max(h))
        });
    let more = MARGIN * (high - low);
    (low - more, high + more)
}
