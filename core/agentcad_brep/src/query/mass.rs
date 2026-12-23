//! 体積。メッシュにせず、面の縁だけから求める。
//!
//! 発散定理: 体積 = ⅓ Σ ∬ p·n dA（p は面の上の点、n は外向きの法線）。面ごとの二重積分は、グリーンの定理で縁の
//! 積分になる（曲面ごとの公式が [`crate::geom::Form::flux`]）。輪は「外から見て内側が左」なので、裏返しの面
//! （穴の壁）でも符号の場合分けが要らない。

use crate::topo::{Body, Coedge, FaceId};

pub fn volume(body: &Body) -> f64 {
    body.shells().iter().map(|s| shell_volume(body, s)).sum()
}

pub fn shell_volume(body: &Body, shell: &[FaceId]) -> f64 {
    let Some(first) = shell.first() else { return 0.0 };
    let start = body.faces()[first.index()].loops[0][0];
    // 原点から遠い形で桁落ちしないよう、殻の上の点から測る
    let from = body.vertex(body.ends(start)[0]);
    let flux = |f: &FaceId| {
        let face = &body.faces()[f.index()];
        let along_edge = |c: &Coedge| {
            let e = body.edge(c.edge);
            let around = integral(e.range, e.curve.is_periodic(), |t| {
                face.surface.flux(from, e.curve.point(t), e.curve.velocity(t))
            });
            if c.forward {
                around
            } else {
                -around
            }
        };
        face.loops.iter().flatten().map(along_edge).sum::<f64>()
    };
    shell.iter().map(flux).sum::<f64>() / 3.0
}

/// ガウスの求積法（8 点）。直線の上の多項式にはそのまま正確で、曲線は 45° ごとに分けると計算機の丸めまで合う。
fn integral((from, to): (f64, f64), curved: bool, f: impl Fn(f64) -> f64) -> f64 {
    const NODES: [(f64, f64); 4] = [
        (0.183_434_642_495_649_8, 0.362_683_783_378_362),
        (0.525_532_409_916_329, 0.313_706_645_877_887_3),
        (0.796_666_477_413_626_7, 0.222_381_034_453_374_48),
        (0.960_289_856_497_536_3, 0.101_228_536_290_376_26),
    ];
    let pieces = if curved {
        ((to - from).abs() / std::f64::consts::FRAC_PI_4).ceil().max(1.0)
    } else {
        1.0
    };
    let half = (to - from) / pieces / 2.0;
    let piece = |i: usize| {
        let middle = from + half * (2 * i + 1) as f64;
        let pair = |&(x, w): &(f64, f64)| w * (f(middle - half * x) + f(middle + half * x));
        NODES.iter().map(pair).sum::<f64>()
    };
    (0..pieces as usize).map(piece).sum::<f64>() * half
}
