//! 段 3: 平行な断面の側面。切り口がどの高さでも平面の曲線になるので、専用の曲面（[`Lofted`]）が使える。

use std::sync::Arc;

use super::{steps, Section, Wall, TANGLED};
use crate::error::Result;
use crate::geom::section::Segment;
use crate::geom::{Across, Lofted, Plane, Surface};
use crate::math::*;
use crate::op::revolve::swept;

/// 要素ごとの側面。`part` は、続けてつなぐ断面。
pub fn walls(part: &[Section]) -> Result<Vec<Wall>> {
    let frame = part[0].frame;
    let heights: Vec<f64> = part.iter().map(|s| frame.local(s.frame.origin)[2]).collect();
    let across = Arc::new(Across::new(&heights, &steps(part)));
    let column = |i: usize| -> Vec<&Segment> { part.iter().map(|s| &s.outline[i]).collect() };
    let lofted: Vec<Lofted> = (0..part[0].outline.len())
        .map(|i| Lofted::new(frame, &column(i), across.clone()))
        .collect();
    if !stays_apart(&lofted) {
        return Err(TANGLED);
    }
    let wall = |(i, wall): (usize, Lofted)| {
        let rail = wall.rail(0.0);
        let (surface, flipped) =
            plain(&frame, &column(i), &heights).unwrap_or((Surface::Lofted(wall), false));
        Wall {
            surface,
            flipped,
            rail,
        }
    };
    Ok(lofted.into_iter().enumerate().map(wall).collect())
}

/// 側面が、平面・円筒・円すいになるなら、その曲面と、裏返しか。式のある曲面のほうが、ほかの面との交わりが確かに求まる。
fn plain(frame: &Frame, column: &[&Segment], heights: &[f64]) -> Option<(Surface, bool)> {
    let ends = |s: &Segment, z: f64| [0.0, 1.0].map(|t| frame.point(s.point(t), z));
    let is_line = |s: &&Segment| matches!(s, Segment::Line { .. });
    if column.iter().all(is_line) {
        let points: Vec<P3> = column
            .iter()
            .zip(heights)
            .flat_map(|(s, &z)| ends(s, z))
            .collect();
        let side = unit(sub(points[1], points[0]));
        let up = sub(points[points.len() - 2], points[0]);
        let plane = Plane(Frame::new(points[0], side, unit(along(up, side, -dot(up, side)))));
        let n = plane.0.z;
        let is_flat = points
            .iter()
            .all(|&p| dot(sub(p, points[0]), n).abs() < 0.1 * TOLERANCE);
        return is_flat.then_some((Surface::Plane(plane), false));
    }
    let (&[a, b], &[low, high]) = (column, heights) else {
        return None;
    };
    match (a, b) {
        (
            &Segment::Arc {
                center: c,
                radius: r,
                start: s,
                sweep,
            },
            &Segment::Arc {
                center: d,
                radius: q,
                start: t,
                sweep: turn,
            },
        ) if distance2(c, d) < 1e-9 && (s - t).abs() + (sweep - turn).abs() < 1e-12 => {
            let axis = frame.moved_to(frame.point(c, 0.0));
            let slant = Segment::Line {
                start: [r, low],
                end: [q, high],
            };
            let (surface, flipped) = swept(&axis, &slant);
            Some((surface, flipped != (sweep < 0.0)))
        }
        _ => None,
    }
}

/// どの高さの切り口も自分と交わらず、途中で裏返りもしないか。
///
/// 間のあいた断面をなめらかにつなぐと、行き過ぎて大きさが 0 を通り越すことがある。その先の切り口は半回転した形なので、1 つだけ
/// 見ても分からない。すぐ下の切り口と、真ん中から見た向きを比べる。
fn stays_apart(walls: &[Lofted]) -> bool {
    let rows: Vec<Vec<&[P3]>> = walls.iter().map(|w| w.outlines().collect()).collect();
    let slice = |k: usize| -> Vec<P2> {
        let own = rows.iter().flat_map(|r| r[k][..r[k].len() - 1].iter());
        own.map(|&p| walls[0].flat(p)).collect()
    };
    let slices: Vec<Vec<P2>> = (0..rows[0].len()).map(slice).collect();
    let from_middle = |points: &[P2]| -> Vec<P2> {
        let sum = points.iter().fold([0.0; 2], |sum, &p| along2(sum, p, 1.0));
        let middle = sum.map(|v| v / points.len() as f64);
        points.iter().map(|&p| sub2(p, middle)).collect()
    };
    let keeps_facing = |w: &[Vec<P2>]| {
        let (below, above) = (from_middle(&w[0]), from_middle(&w[1]));
        below.iter().zip(&above).map(|(&a, &b)| dot2(a, b)).sum::<f64>() > 0.0
    };
    slices.windows(2).all(keeps_facing) && !slices.iter().any(|s| is_tangled(s))
}

/// 折れ線の輪が、自分と交わるか。
pub(super) fn is_tangled(points: &[P2]) -> bool {
    let n = points.len();
    let turn = |a: P2, b: P2, c: P2| cross2(sub2(b, a), sub2(c, a));
    let span = |i: usize| {
        let (p, q) = (points[i], points[(i + 1) % n]);
        (p[0].min(q[0]), p[0].max(q[0]))
    };
    // 左の端の順に並べ、横に重なる組だけを調べる
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| span(i).0.total_cmp(&span(j).0));
    order.iter().enumerate().any(|(k, &i)| {
        let right = span(i).1;
        let beside = order[k + 1..].iter().take_while(|&&j| span(j).0 <= right);
        beside.copied().any(|j| {
            if (i + 1) % n == j || (j + 1) % n == i {
                return false;
            }
            let (a, b, c, d) = (points[i], points[(i + 1) % n], points[j], points[(j + 1) % n]);
            turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
        })
    })
}
