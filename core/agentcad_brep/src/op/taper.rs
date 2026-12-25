//! 抜き勾配: 型から抜けるように、面を倒す。

use std::f64::consts::FRAC_PI_2;

use crate::error::{Error, Result};
use crate::geom::Surface;
use crate::math::*;
use crate::op::reface::{reface, wedges::wedged};
use crate::topo::{Body, FaceId};

/// `faces` を、中立面 `neutral` と交わる線のまわりに倒す。中立面の法線の向き（引き抜く向き）に進むほど、材料が `angle`（rad）だけ
/// 細くなる（負なら太くなる）。角度は引き抜く向きから測り、もとの傾きにはよらない。
///
/// 2 つ目の値は、面ごとの元の面。
pub fn taper(body: &Body, faces: &[FaceId], neutral: &Frame, angle: f64) -> Result<(Body, Vec<FaceId>)> {
    let made = lean(body, faces, neutral, angle)?;
    match keeps_ends(body, faces, &made.0, neutral) {
        true => Ok(made),
        false => Err(Error::Unsupported("上や下の面が残らないほど大きな勾配")),
    }
}

/// [`taper`] と同じ。ただし、壁どうしが途中で出会って、上や下の面が無くなってもよい（途中で閉じる穴の形）。
pub(super) fn lean(
    body: &Body,
    faces: &[FaceId],
    neutral: &Frame,
    angle: f64,
) -> Result<(Body, Vec<FaceId>)> {
    // ごく小さい角度では、円すいの頂点が遠くなりすぎて、桁が落ちる
    if !(1e-5..FRAC_PI_2).contains(&angle.abs()) {
        return Err(Error::Invalid("角度は 0.001° 以上、90° 未満にしてください"));
    }
    if faces.iter().any(|f| f.index() >= body.faces().len()) {
        return Err(Error::Invalid("面がありません"));
    }
    let tilted = |i: usize| -> Result<Surface> {
        let face = &body.faces()[i];
        if !faces.contains(&FaceId(i as u32)) {
            return Ok(face.surface.clone());
        }
        // 材料は法線の逆の側にある。細くなる向きは、法線の逆
        let rate = if face.flipped { angle.tan() } else { -angle.tan() };
        face.surface.tilted(neutral, rate, reach(body, i, neutral))
    };
    let surfaces: Vec<Surface> = (0..body.faces().len()).map(tilted).collect::<Result<_>>()?;
    match reface(body, &surfaces.iter().cloned().map(Some).collect()) {
        // 倒した壁どうしが食い込むなら、面ごとのくさびを引く。それでも作れなければ、はじめの理由を伝える
        Err(Error::Unsupported(why)) => match wedged(body, &surfaces, neutral) {
            Err(Error::Unsupported(_)) => Err(Error::Unsupported(why)),
            made => made,
        },
        made => made,
    }
}

/// 倒さない平らなふたが、いちばん上（下）にあったなら、倒したあとも同じ高さまで届いているか。
///
/// 壁どうしが途中で出会うと、ふたが無くなって屋根の形になる。頼まれた高さより低い形なので、作れたことにはしない。
fn keeps_ends(body: &Body, tilted: &[FaceId], made: &Body, neutral: &Frame) -> bool {
    let highest = |body: &Body, way: f64| {
        let heights = body.outline().into_iter().map(|p| way * neutral.local(p)[2]);
        heights.fold(f64::NEG_INFINITY, f64::max)
    };
    [1.0, -1.0].into_iter().all(|way| {
        let top = highest(body, way);
        let is_lid = |i: usize| {
            let mut rim = body.faces()[i].loops.iter().flatten();
            !tilted.contains(&FaceId(i as u32))
                && !body.faces()[i].loops.is_empty()
                && rim.all(|&c| {
                    let run = body.run(c);
                    [0.0, 0.3, 0.7]
                        .iter()
                        .all(|&s| (way * neutral.local(run.point(s))[2] - top).abs() < TOLERANCE)
                })
        };
        !(0..body.faces().len()).any(is_lid) || (highest(made, way) - top).abs() < TOLERANCE
    })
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
