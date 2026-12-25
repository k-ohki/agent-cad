//! 段 1: 立体のエッジを、相手とぶつかる点で分ける。
//!
//! ぶつかり方は 2 つ: 相手のエッジに触れるか、相手の面を突き抜けるか。

use super::board::{Board, Half};
use crate::geom::Crossings;
use crate::math::*;
use crate::query::locate::{Place, Span};
use crate::topo::{Body, EdgeId};

/// エッジ 1 本。
struct Rim<'a> {
    span: Span<'a>,
    bounds: Bounds,
    ends: [usize; 2],
    /// 途中の点
    stops: Vec<usize>,
}

pub fn split(board: &mut Board, solids: [&Body; 2]) {
    let mut rims: [Vec<Rim>; 2] = solids.map(|body| {
        let vertices: Vec<usize> = body.vertices().iter().map(|&p| board.lines.node(p)).collect();
        let rim = |i: usize| {
            let span = body.span(EdgeId(i as u32));
            Rim {
                bounds: span.bounds(),
                span,
                ends: body.edges()[i].ends.map(|v| vertices[v.index()]),
                stops: vec![],
            }
        };
        (0..body.edges().len()).map(rim).collect()
    });
    touch_edges(board, &mut rims);
    pierce_faces(board, &mut rims, solids);
    for solid in 0..2 {
        let pieces: Vec<Vec<Half>> = rims[solid].iter_mut().map(|r| r.pieces(board)).collect();
        for (sheet, face) in board.sheets[solid].iter_mut().zip(solids[solid].faces()) {
            for c in face.loops.iter().flatten() {
                // 立体の輪は「外から見て左」、盤の片側は「法線の側から見て左」
                let along = c.forward != face.flipped;
                let own = pieces[c.edge.index()].iter();
                sheet.rim.extend(own.map(|&h| if along { h } else { h.twin() }));
            }
            let lines = &board.lines;
            sheet.nodes.extend(sheet.rim.iter().map(|&h| lines.span(h).1[0]));
            sheet.nodes.sort_unstable();
            sheet.nodes.dedup();
        }
    }
}

/// 線の端 `end` がもう相手に乗っていて（`off` は相手までの距離）、そこから交点 `p` までずっと相手に沿っているか。
///
/// 浅い角度で交わると、式で求めた交点は、端から何 µm も離れることがある（ずれは、丸めを角度で割った大きさ）。それでも出会いは 1 つなので、
/// 端のほうを使う。両方を点にすると、その間に、どの面のものとも決まらない短い線ができる。
fn is_one_meeting(span: &Span, [end, p]: [P3; 2], off: impl Fn(P3) -> f64) -> bool {
    let [a, b] = [end, p].map(|p| span.curve.ahead(span.range, span.curve.parameter(p)));
    let way = (span.range.1 - span.range.0).signum();
    let at = |s: f64| span.curve.point(span.range.0 + way * (a + (b - a) * s));
    [0.0, 0.25, 0.5, 0.75]
        .iter()
        .all(|&s| off(at(s)).abs() < TOLERANCE)
}

/// エッジどうしの出会う点。重なるエッジでは、相手の端が自分の途中に来る。
fn touch_edges(board: &mut Board, [ours, theirs]: &mut [Vec<Rim>; 2]) {
    for a in ours {
        for b in theirs.iter_mut().filter(|b| b.bounds.touches(&a.bounds)) {
            let is_shared = |&p: &P3| a.span.touches(p) && b.span.touches(p);
            let ends = a.span.ends.into_iter().chain(b.span.ends);
            let ends: Vec<P3> = ends.filter(is_shared).collect();
            let off = |p: P3| distance(b.span.curve.point(b.span.curve.parameter(p)), p);
            let meets = a.span.curve.meets(b.span.curve).into_iter().filter(is_shared);
            let meets = meets.filter(|&p| !ends.iter().any(|&end| is_one_meeting(&a.span, [end, p], off)));
            let stops: Vec<P3> = ends.iter().copied().chain(meets).collect();
            for p in stops {
                let n = board.lines.node(p);
                a.stops.push(n);
                b.stops.push(n);
            }
        }
    }
}

/// エッジが相手の面を通る点。
fn pierce_faces(board: &mut Board, rims: &mut [Vec<Rim>; 2], solids: [&Body; 2]) {
    for solid in 0..2 {
        let other = 1 - solid;
        for i in 0..rims[solid].len() {
            for (number, patch) in board.scenes[other].patches.iter().enumerate() {
                if !patch.bounds.touches(&rims[solid][i].bounds) {
                    continue;
                }
                // 面に沿って走るエッジも、端は面に乗る
                let mut ends = Vec::new();
                for (p, n) in rims[solid][i].span.ends.into_iter().zip(rims[solid][i].ends) {
                    if patch.surface.height(p).abs() < TOLERANCE && patch.locate(p) != Place::Out {
                        board.sheets[other][number].nodes.push(n);
                        ends.push(p);
                    }
                }
                let Crossings::At(at) = patch.surface.crossings(rims[solid][i].span.curve) else {
                    continue; // 縁との出会いは touch_edges が見つける
                };
                for t in at {
                    let p = rims[solid][i].span.curve.point(t);
                    let span = &rims[solid][i].span;
                    let height = |p: P3| patch.surface.height(p);
                    if !span.touches(p) || ends.iter().any(|&end| is_one_meeting(span, [end, p], height)) {
                        continue;
                    }
                    let place = patch.locate(p);
                    if place == Place::Out {
                        continue;
                    }
                    let n = board.lines.node(p);
                    rims[solid][i].stops.push(n);
                    board.sheets[other][number].nodes.push(n);
                    if place == Place::On {
                        // すれすれで縁に当たった: 縁のほうも、必ずここで分ける
                        let coedges = solids[other].faces()[number].loops.iter().flatten();
                        for (c, span) in coedges.zip(&patch.spans) {
                            if span.touches(p) {
                                rims[other][c.edge.index()].stops.push(n);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Rim<'_> {
    /// 途中の点で分けた線（進む順）。
    fn pieces(&mut self, board: &mut Board) -> Vec<Half> {
        let (curve, range) = (self.span.curve, self.span.range);
        let length = (range.1 - range.0).abs();
        let mut stops: Vec<(f64, usize)> = self
            .stops
            .iter()
            .filter(|n| !self.ends.contains(n))
            .map(|&n| (curve.ahead(range, curve.parameter(board.lines.nodes[n])), n))
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        stops.dedup_by_key(|s| s.1);
        stops.push((length, self.ends[1]));
        let mut from = (0.0, self.ends[0]);
        let mut out = Vec::with_capacity(stops.len());
        for to in stops {
            let t = |ahead: f64| range.0 + (range.1 - range.0).signum() * ahead;
            out.push(board.lines.piece(curve, (t(from.0), t(to.0)), [from.1, to.1]));
            from = to;
        }
        out
    }
}
