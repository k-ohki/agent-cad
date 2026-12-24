//! 断面から立体を作る演算（押し出し・回転・スイープ）に共通の部分: 面の由来と、輪の整理。

use crate::error::{Error, Result};
use crate::geom::section::{area, is_simple, reversed, untangled, validate, Region};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::topo::{Body, Coedge, EdgeId};

/// 面の由来。永続名（スケッチの要素の名前など）は、呼ぶ側がこれをもとに付ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `region` 番目の領域の、始まりの側（押し出しでは低いほう）の端面
    Bottom { region: usize },
    /// 同じく終わりの側
    Top { region: usize },
    /// 輪 `outline`（0 = 外形、1〜 = 穴）の `segment` 番目の要素からできた側面
    Side {
        region: usize,
        outline: usize,
        segment: usize,
    },
}

/// 立体と、面ごとの由来。
pub type Made = (Body, Vec<Origin>);

/// 断面が何になるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Material,
    /// あとで引く、穴の形
    Hole,
}

/// 断面を立体にする。`raise` は、輪が互いに離れている断面から立体を作る。
///
/// 輪が触れ合う・重なる・自分と交わる断面は、触れ合わない輪に分けて 1 つずつ立体にし、外形どうしを合わせて穴を引く。
/// 断面では離れていても、立体にすると側面がぶつかる（勾配で広がるなど）ときも、同じようにする。
pub fn solid_from(regions: &[Region], raise: impl Fn(&[Region], Role) -> Result<Made>) -> Result<Made> {
    validate(regions)?;
    if is_simple(regions) {
        let made = raise(regions, Role::Material);
        let is_one = regions.iter().flat_map(Region::loops).count() == 1;
        if is_one || !matches!(made, Err(Error::Unsupported(_))) {
            return made;
        }
    }
    let mut parts = Vec::new();
    for (region, shape) in regions.iter().enumerate() {
        let raise_loop = |(outline, segments): (usize, &Vec<_>)| {
            let n = segments.len();
            let named = |o: Origin, from: &[usize]| match o {
                Origin::Bottom { .. } => Origin::Bottom { region },
                Origin::Top { .. } => Origin::Top { region },
                Origin::Side { segment, .. } => Origin::Side {
                    region,
                    outline,
                    segment: match outline {
                        0 => from[segment],
                        _ => n - 1 - from[segment],
                    },
                },
            };
            let (around, role) = match outline {
                0 => (segments.clone(), Role::Material),
                _ => (reversed(segments), Role::Hole),
            };
            let mut pieces = Vec::new();
            for (outer, from) in untangled(&around) {
                // 交差の先で裏返った輪と、行って戻るだけの輪は、材料を囲んでいない
                if area(&outer) > TOLERANCE {
                    let (body, own) = raise(&[Region { outer, holes: vec![] }], role)?;
                    pieces.push((body, own.into_iter().map(|o| named(o, &from)).collect()));
                }
            }
            joined(Operation::Union, pieces)
        };
        let loops = shape.loops().enumerate().map(raise_loop).collect::<Result<_>>()?;
        parts.push(joined(Operation::Cut, loops)?);
    }
    joined(Operation::Union, parts)
}

/// ブーリアンの結果の由来を、元の立体の由来に置き換える。
fn joined(operation: Operation, parts: Vec<Made>) -> Result<Made> {
    let (bodies, origins): (Vec<Body>, Vec<Vec<Origin>>) = parts.into_iter().unzip();
    let origins = origins.concat();
    if bodies.is_empty() {
        return Err(Error::Invalid("断面が面積を囲んでいません"));
    }
    let (body, sources) = boolean(operation, &bodies.iter().collect::<Vec<_>>())?;
    let origins = sources.iter().map(|s| origins[s[0] as usize]).collect();
    Ok((body, origins))
}

/// エッジを、そのままの向きに使う。
pub(super) fn forward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: true }
}

/// エッジを、逆の向きに使う。
pub(super) fn backward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: false }
}
