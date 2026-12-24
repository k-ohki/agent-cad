//! 段 2: 面と面の交わりの線を、両方の面に刻む。
//!
//! 交わる曲線の上の点は、段 1 でもう全部見つかっている（線の端は、必ずどちらかの面の縁にある）。だから、曲線の上の点を
//! 並べ、隣り合う点の間が両方の面に乗っているかを見るだけでよい。例外は、2 つの曲面が接する点で交わりの曲線どうしが
//! 交差するとき（同じ太さの円筒の直交など）で、その点はここで足す。

use std::collections::HashSet;
use std::f64::consts::TAU;

use super::board::Board;
use crate::error::Result;
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::Curve;
use crate::math::*;
use crate::query::locate::Place;

pub fn mark(board: &mut Board) -> Result<()> {
    for a in 0..board.sheets[0].len() {
        for b in 0..board.sheets[1].len() {
            let (p, q) = (&board.scenes[0].patches[a], &board.scenes[1].patches[b]);
            if !p.bounds.touches(&q.bounds) {
                continue;
            }
            let (center, reach) = p.bounds.overlap(&q.bounds);
            match meet(p.surface, q.surface, Near { center, reach })? {
                Meet::Same { .. } => {
                    copy_rim(board, [a, b], 0);
                    copy_rim(board, [a, b], 1);
                }
                Meet::Along(curves) => {
                    cross_each_other(board, [a, b], &curves);
                    curves.iter().for_each(|c| along_curve(board, [a, b], c));
                }
            }
        }
    }
    for sheet in board.sheets.iter_mut().flatten() {
        sheet.marks.sort_unstable();
        sheet.marks.dedup();
        // 縁とほとんど重なる交線は、盤では縁と同じ線になる。縁をもう一度刻むと、同じ片側が 2 つできる
        let rim: HashSet<usize> = sheet.rim.iter().map(|h| h.piece).collect();
        sheet.marks.retain(|piece| !rim.contains(piece));
    }
    Ok(())
}

/// 同じ曲面で重なる面: `from` の側の面の縁を、相手の面に刻む。
fn copy_rim(board: &mut Board, pair: [usize; 2], from: usize) {
    let to = 1 - from;
    let patch = &board.scenes[to].patches[pair[to]];
    let inside = |piece: &usize| {
        let half = super::board::Half {
            piece: *piece,
            forward: true,
        };
        patch.locate(board.lines.span(half).0.point(0.5)) == Place::In
    };
    let rim = board.sheets[from][pair[from]].rim.iter().map(|h| h.piece);
    let marks: Vec<usize> = rim.filter(inside).collect();
    board.sheets[to][pair[to]].marks.extend(marks);
}

/// 交わりの曲線どうしの交点（2 つの曲面が接する点）。ここだけは、面の縁に無いので段 1 では見つからない。
fn cross_each_other(board: &mut Board, pair: [usize; 2], curves: &[Curve]) {
    for (i, a) in curves.iter().enumerate() {
        let crossings = curves[i + 1..].iter().flat_map(|b| a.meets(b));
        for p in crossings.chain(a.pinches()) {
            if (0..2).all(|k| board.scenes[k].patches[pair[k]].locate(p) != Place::Out) {
                let n = board.lines.node(p);
                for (sheets, own) in board.sheets.iter_mut().zip(pair) {
                    let nodes = &mut sheets[own].nodes;
                    if !nodes.contains(&n) {
                        nodes.push(n);
                    }
                }
            }
        }
    }
}

fn along_curve(board: &mut Board, pair: [usize; 2], curve: &Curve) {
    let [ours, theirs] = [0, 1].map(|k| &board.sheets[k][pair[k]].nodes);
    let on = |&n: &usize| {
        let p = board.lines.nodes[n];
        distance(curve.point(curve.parameter(p)), p) < JOINT
    };
    let shared = ours.iter().copied().filter(|n| theirs.contains(n)).filter(on);
    let mut stops: Vec<(f64, usize)> = shared
        .map(|n| (curve.parameter(board.lines.nodes[n]), n))
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops.dedup_by_key(|s| s.1);
    let places =
        |board: &Board, t: f64| [0, 1].map(|k| board.scenes[k].patches[pair[k]].locate(curve.point(t)));
    if curve.is_periodic() {
        // 縁に触れない 1 周の線には点が無いので、始まりを 1 つ置く
        if stops.is_empty() {
            if places(board, 0.0) != [Place::In; 2] {
                return;
            }
            stops.push((0.0, board.lines.node(curve.point(0.0))));
        }
        stops.push((stops[0].0 + TAU, stops[0].1));
    } else if curve.returns() {
        // 両端が同じ点なので、パラメータからは片方しか出てこない
        let end = curve.point(0.0);
        if let Some(i) = stops
            .iter()
            .position(|s| distance(board.lines.nodes[s.1], end) < JOINT)
        {
            let (_, n) = stops.remove(i);
            stops.insert(0, (0.0, n));
            stops.push((TAU, n));
        }
    }
    for w in stops.windows(2) {
        let ((from, a), (to, b)) = (w[0], w[1]);
        let place = places(board, (from + to) / 2.0);
        if place.contains(&Place::Out) {
            continue;
        }
        let half = board.lines.piece(curve, (from, to), [a, b]);
        for k in 0..2 {
            // 縁の上を走る線は、もう縁として入っている
            if place[k] == Place::In {
                board.sheets[k][pair[k]].marks.push(half.piece);
            }
        }
    }
}
