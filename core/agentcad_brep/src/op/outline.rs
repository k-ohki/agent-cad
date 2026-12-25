//! 断面から立体を作る演算（押し出し・回転・スイープ）に共通の部分: 面の由来と、輪の整理。

use crate::error::{Error, Result};
use crate::geom::section::{area, is_simple, reversed, untangled, validate, Region, Segment};
use crate::geom::{Curve, Plane, Surface};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::query::locate::Span;
use crate::topo::{Body, Coedge, EdgeId, FaceId};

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

impl Role {
    fn other(self) -> Role {
        match self {
            Role::Material => Role::Hole,
            Role::Hole => Role::Material,
        }
    }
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
            let (mut pieces, mut inverted) = (Vec::new(), Vec::new());
            for (piece, from) in untangled(&around) {
                // 行って戻るだけの輪は、何も囲んでいない
                let size = area(&piece);
                if size > TOLERANCE {
                    let (body, own) = raise(&[Region::plain(piece)], role)?;
                    pieces.push((body, own.into_iter().map(|o| named(o, &from)).collect()));
                } else if size < -TOLERANCE {
                    let back: Vec<usize> = from.into_iter().rev().collect();
                    let (body, own) = raise(&[Region::plain(reversed(&piece))], role.other())?;
                    inverted.push((body, own.into_iter().map(|o| named(o, &back)).collect()));
                }
            }
            let whole = joined(Operation::Union, pieces)?;
            // 裏返った輪は、材料を囲んでいない。輪が 1 点で自分に触れて中に入れば穴、交差の先で外に出たのなら、引いても変わらない
            joined(Operation::Cut, std::iter::once(whole).chain(inverted).collect())
        };
        let loops = shape.loops().enumerate().map(raise_loop).collect::<Result<_>>()?;
        parts.push(joined(Operation::Cut, loops)?);
    }
    joined(Operation::Union, parts)
}

/// ブーリアンの結果の由来を、元の立体の由来に置き換える。
pub(super) fn joined(operation: Operation, parts: Vec<Made>) -> Result<Made> {
    let (bodies, origins): (Vec<Body>, Vec<Vec<Origin>>) = parts.into_iter().unzip();
    let origins = origins.concat();
    if bodies.is_empty() {
        return Err(Error::Invalid("断面が面積を囲んでいません"));
    }
    let (body, sources) = boolean(operation, &bodies.iter().collect::<Vec<_>>())?;
    let origins = sources.iter().map(|s| origins[s[0] as usize]).collect();
    Ok((body, origins))
}

/// 平らな面の縁を、断面として描き直す。平面の法線は、立体の外を向く。輪と要素の並びは、面の輪のまま。
/// 線・円弧・同じ平面のスプラインでない縁があれば `None`。
pub fn drawn(body: &Body, face: FaceId) -> Option<(Frame, Region)> {
    let face = &body.faces()[face.index()];
    let Surface::Plane(Plane(own)) = &face.surface else {
        return None;
    };
    let plane = match face.flipped {
        true => Frame::new(own.origin, own.x, scale(own.y, -1.0)),
        false => *own,
    };
    let flat = |p: P3| {
        let [x, y, _] = plane.local(p);
        [x, y]
    };
    let segment = |&c: &Coedge| {
        let Span {
            curve, range, ends, ..
        } = body.run(c);
        match curve {
            Curve::Line { .. } => Some(Segment::Line {
                start: flat(ends[0]),
                end: flat(ends[1]),
            }),
            Curve::Ellipse { center, x, y } if (norm(*x) - norm(*y)).abs() < TOLERANCE => {
                let from = sub2(flat(curve.point(range.0)), flat(*center));
                let turn = dot(cross(*x, *y), plane.z).signum();
                Some(Segment::Arc {
                    center: flat(*center),
                    radius: norm(*x),
                    start: from[1].atan2(from[0]),
                    sweep: (range.1 - range.0) * turn,
                })
            }
            Curve::Spline(s) if norm(cross(s.plane.z, plane.z)) < 1e-9 => {
                let x = |t: f64| t * s.chain.span() / std::f64::consts::TAU;
                let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
                let is_whole = s.chain.is_closed() && ends[0] == ends[1];
                let part = match is_whole {
                    true => s.chain.clone(),
                    false => s.chain.part(x(lo), x(hi)),
                };
                let part = part.mapped(|p| flat(s.plane.point(p, 0.0)));
                Some(Segment::Spline(match range.0 < range.1 {
                    true => part,
                    false => part.reversed(),
                }))
            }
            _ => None,
        }
    };
    let mut loops = face.loops.iter().map(|l| l.iter().map(segment).collect());
    let outer = loops.next()??;
    let holes = loops.collect::<Option<_>>()?;
    Some((plane, Region { outer, holes }))
}

/// エッジを、そのままの向きに使う。
pub(super) fn forward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: true }
}

/// エッジを、逆の向きに使う。
pub(super) fn backward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: false }
}
