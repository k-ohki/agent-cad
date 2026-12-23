//! 押し出し。断面の要素 1 つから側面 1 枚、領域 1 つから端面 2 枚ができる。

use crate::error::{Error, Result};
use crate::geom::section::{area, is_simple, reversed, untangled, validate, Loop, Region, Segment};
use crate::geom::{Curve, Cylinder, Plane, Surface};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::topo::{Body, Coedge, Draft, EdgeId, VertexId};

/// 面の由来。永続名（スケッチの要素の名前など）は、呼ぶ側がこれをもとに付ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `region` 番目の領域の、低いほうの端面
    Bottom { region: usize },
    /// 同じく高いほう
    Top { region: usize },
    /// 輪 `outline`（0 = 外形、1〜 = 穴）の `segment` 番目の要素からできた側面
    Side {
        region: usize,
        outline: usize,
        segment: usize,
    },
}

/// 断面を `plane` の法線の向きに、高さ `from` から `to` まで押し出す。2 つ目の値は、面ごとの由来。
pub fn extrude(plane: &Frame, regions: &[Region], from: f64, to: f64) -> Result<(Body, Vec<Origin>)> {
    if to - from < TOLERANCE {
        return Err(Error::Invalid("押し出しの厚さがありません"));
    }
    validate(regions)?;
    match is_simple(regions) {
        true => raise(plane, regions, from, to),
        false => raise_each(plane, regions, from, to),
    }
}

/// 輪が触れ合う・重なる・自分と交わる断面。触れ合わない輪に分けて 1 つずつ押し出し、外形どうしを合わせて穴を引く。
fn raise_each(plane: &Frame, regions: &[Region], from: f64, to: f64) -> Result<(Body, Vec<Origin>)> {
    let mut parts = Vec::new();
    for (region, shape) in regions.iter().enumerate() {
        let raise_loop = |outline: usize| {
            let segments = shape
                .loops()
                .nth(outline)
                .ok_or(Error::Invalid("輪がありません"))?;
            let n = segments.len();
            let named = |o: Origin, from: &[usize]| match o {
                Origin::Bottom { .. } => Origin::Bottom { region },
                Origin::Top { .. } => Origin::Top { region },
                Origin::Side { segment, .. } => Origin::Side {
                    region,
                    outline,
                    segment: if outline == 0 {
                        from[segment]
                    } else {
                        n - 1 - from[segment]
                    },
                },
            };
            let around = if outline == 0 {
                segments.clone()
            } else {
                reversed(segments)
            };
            let mut pieces = Vec::new();
            for (outer, from_segment) in untangled(&around) {
                // 交差の先で裏返った輪と、行って戻るだけの輪は、材料を囲んでいない
                if area(&outer) > TOLERANCE {
                    let (body, own) = raise(plane, &[Region { outer, holes: vec![] }], from, to)?;
                    let own = own.into_iter().map(|o| named(o, &from_segment)).collect();
                    pieces.push((body, own));
                }
            }
            traced(Operation::Union, pieces)
        };
        let loops = (0..=shape.holes.len()).map(raise_loop).collect::<Result<_>>()?;
        parts.push(traced(Operation::Cut, loops)?);
    }
    traced(Operation::Union, parts)
}

/// ブーリアンの結果の由来を、元の押し出しの由来に置き換える。
fn traced(operation: Operation, parts: Vec<(Body, Vec<Origin>)>) -> Result<(Body, Vec<Origin>)> {
    let (bodies, origins): (Vec<Body>, Vec<Vec<Origin>>) = parts.into_iter().unzip();
    let origins = origins.concat();
    let (body, sources) = boolean(operation, &bodies.iter().collect::<Vec<_>>())?;
    let first = |s: &Vec<u32>| origins[s[0] as usize];
    let origins = sources.iter().map(first).collect();
    Ok((body, origins))
}

/// 輪が互いに離れている断面。
fn raise(plane: &Frame, regions: &[Region], from: f64, to: f64) -> Result<(Body, Vec<Origin>)> {
    let (mut draft, mut origins) = (Draft::default(), Vec::new());
    for (region, shape) in regions.iter().enumerate() {
        let (mut bottom, mut top) = (Vec::new(), Vec::new());
        for (outline, segments) in shape.loops().enumerate() {
            let walls = Walls::build(&mut draft, plane, segments, from, to);
            let sides = (0..segments.len()).map(|segment| Origin::Side {
                region,
                outline,
                segment,
            });
            origins.extend(sides);
            // 端面は側面と逆の向きにエッジを使う。下の端面は下から見るので、断面を逆に回る
            bottom.push(walls.low.iter().rev().map(|&e| backward(e)).collect());
            top.push(walls.high.iter().map(|&e| forward(e)).collect());
        }
        let below = Frame::new(plane.point([0.0; 2], from), plane.x, scale(plane.y, -1.0));
        draft.face(Surface::Plane(Plane(below)), false, bottom);
        draft.face(
            Surface::Plane(Plane(plane.moved_to(plane.point([0.0; 2], to)))),
            false,
            top,
        );
        origins.extend([Origin::Bottom { region }, Origin::Top { region }]);
    }
    Ok((draft.finish()?, origins))
}

fn forward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: true }
}

fn backward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: false }
}

/// 輪 1 つ分の側面の、下と上のエッジ（要素の順）。
struct Walls {
    low: Vec<EdgeId>,
    high: Vec<EdgeId>,
}

impl Walls {
    fn build(draft: &mut Draft, plane: &Frame, outline: &Loop, from: f64, to: f64) -> Walls {
        let n = outline.len();
        let mut rim = |height: f64| {
            let corners: Vec<VertexId> = outline
                .iter()
                .map(|s| draft.vertex(plane.point(s.point(0.0), height)))
                .collect();
            let edge = |(i, s): (usize, &Segment)| {
                let (curve, range) = lifted(plane, s, height);
                draft.edge(curve, range, [corners[i], corners[(i + 1) % n]])
            };
            let edges: Vec<EdgeId> = outline.iter().enumerate().map(edge).collect();
            (corners, edges)
        };
        let ((a, low), (b, high)) = (rim(from), rim(to));
        // 円は角が無いので、縦のエッジ（継ぎ目）も無い
        let posts: Vec<EdgeId> = match outline.as_slice() {
            [_] => vec![],
            _ => {
                let post = |(&a, &b): (&VertexId, &VertexId)| {
                    let line = Curve::Line {
                        origin: draft.vertices[a.index()],
                        direction: plane.z,
                    };
                    draft.edge(line, (0.0, to - from), [a, b])
                };
                a.iter().zip(&b).map(post).collect()
            }
        };
        for (i, segment) in outline.iter().enumerate() {
            let (surface, flipped) = swept(plane, segment);
            let loops = match posts.as_slice() {
                [] => vec![vec![forward(low[i])], vec![backward(high[i])]],
                posts => vec![vec![
                    forward(low[i]),
                    forward(posts[(i + 1) % n]),
                    backward(high[i]),
                    backward(posts[i]),
                ]],
            };
            draft.face(surface, flipped, loops);
        }
        Walls { low, high }
    }
}

/// 断面の要素を、高さ `height` に持ち上げた曲線。
fn lifted(plane: &Frame, s: &Segment, height: f64) -> (Curve, (f64, f64)) {
    match *s {
        Segment::Line { start, end } => {
            let (a, b) = (plane.point(start, height), plane.point(end, height));
            let length = distance(a, b);
            let direction = scale(sub(b, a), 1.0 / length);
            (Curve::Line { origin: a, direction }, (0.0, length))
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let frame = plane.moved_to(plane.point(center, height));
            (Curve::circle(&frame, radius), (start, start + sweep))
        }
    }
}

/// 断面の要素が通ったあとの曲面と、裏返しか。輪は材料を左に見るので、外は進む向きの右。
fn swept(plane: &Frame, s: &Segment) -> (Surface, bool) {
    match *s {
        Segment::Line { start, end } => {
            let (a, b) = (plane.point(start, 0.0), plane.point(end, 0.0));
            let along = scale(sub(b, a), 1.0 / distance(a, b));
            (Surface::Plane(Plane(Frame::new(a, along, plane.z))), false)
        }
        Segment::Arc {
            center,
            radius,
            sweep,
            ..
        } => {
            let frame = plane.moved_to(plane.point(center, 0.0));
            (Surface::Cylinder(Cylinder { frame, radius }), sweep < 0.0)
        }
    }
}
