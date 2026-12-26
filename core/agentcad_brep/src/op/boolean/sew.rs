//! 段 5: 残ったセルを縫い合わせて、立体にする。
//!
//! 1. 立体が線だけで触れ合う所は、線を 2 本に分ける（どのエッジも、ちょうど 2 枚の面をつなぐように）
//! 2. 同じ曲面で隣り合うセルをまとめ、間の線を消す
//! 3. 2 本だけが集まり、まっすぐ通り抜ける点を消して、線をつなぐ
//! 4. まとめたセルごとに輪をたどり、面にする

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;

use super::board::{Board, Half, Lines, Piece, SheetId};
use super::cells::trace;
use super::choose::Kept;
use crate::error::{Error, Result};
use crate::geom::meet::{same, Near};
use crate::math::*;
use crate::topo::{Body, Coedge, Draft, EdgeId, VertexId};

pub const NOTHING: Error =
    Error::Invalid("演算の結果、何も残りません（共通部分なら、形どうしが重なっていません）");

pub fn sew(mut board: Board, kept: Vec<Kept>) -> Result<(Body, Vec<Vec<SheetId>>)> {
    if kept.is_empty() {
        return Err(NOTHING);
    }
    let rims = separate(&mut board, &kept)?;
    let (group, seams) = merge(&board, &kept, &rims);
    let (lines, place) = join(&board.lines, &seams)?;

    let mut draft = Draft::default();
    let mut vertices: HashMap<usize, VertexId> = HashMap::new();
    let edges: Vec<EdgeId> = lines
        .pieces
        .iter()
        .map(|p| {
            let ends = p
                .ends
                .map(|n| *vertices.entry(n).or_insert_with(|| draft.vertex(lines.nodes[n])));
            draft.edge(p.curve.clone(), p.range, ends)
        })
        .collect();

    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &g) in group.iter().enumerate() {
        members.entry(g).or_default().push(i);
    }
    let mut sources = Vec::with_capacity(members.len());
    for (&first, all) in &members {
        let patch = board.patch(kept[first].cell.sheet);
        let flipped = kept[first].flipped;
        // つないだ線の片側。1 本の線に元の線がいくつあっても 1 回
        let mut halves: Vec<Half> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for h in all.iter().flat_map(|&i| &rims[i]) {
            if let Some(&Half { piece, forward }) = place.get(&h.piece) {
                let half = Half {
                    piece,
                    forward: forward == h.forward,
                };
                if seen.insert(half) {
                    halves.push(if flipped { half.twin() } else { half });
                }
            }
        }
        let coedge = |h: Half| Coedge {
            edge: edges[h.piece],
            forward: h.forward,
        };
        let outline = |l: Vec<Half>| match flipped {
            true => l.into_iter().rev().map(|h| coedge(h.twin())).collect(),
            false => l.into_iter().map(coedge).collect(),
        };
        let loops = trace(&lines, patch.surface, &halves)?;
        draft.face(
            patch.surface.clone(),
            flipped,
            loops.into_iter().map(outline).collect(),
        );
        let mut from: Vec<SheetId> = all.iter().map(|&i| kept[i].cell.sheet).collect();
        from.sort_unstable();
        from.dedup();
        sources.push(from);
    }
    Ok((draft.finish()?, sources))
}

/// 線ごとの、それを正の向き・逆の向きに使うセル。
type Users = BTreeMap<usize, [Vec<usize>; 2]>;

fn users(rims: &[Vec<Half>]) -> Users {
    let mut out = Users::new();
    for (i, rim) in rims.iter().enumerate() {
        for h in rim {
            out.entry(h.piece).or_default()[usize::from(!h.forward)].push(i);
        }
    }
    out
}

/// セルごとの外向きの片側。線だけで触れ合う所（面が 4 枚以上集まる線）では、線の写しを作り、材料をはさむ 2 枚ずつに分ける。
fn separate(board: &mut Board, kept: &[Kept]) -> Result<Vec<Vec<Half>>> {
    let mut rims: Vec<Vec<Half>> = kept.iter().map(|k| k.outward().collect()).collect();
    for (piece, [mut forward, mut back]) in users(&rims) {
        if forward.len() != back.len() {
            return Err(Error::Unsupported("片側にしか面の無い線ができる形"));
        }
        if forward.len() == 1 {
            continue;
        }
        let line = Half { piece, forward: true };
        let (span, _) = board.lines.span(line);
        let middle = span.point(0.5);
        let along = unit(scale(
            span.curve.velocity((span.range.0 + span.range.1) / 2.0),
            (span.range.1 - span.range.0).signum(),
        ));
        let (right, up) = (sideways(along), cross(along, sideways(along)));
        // 線のまわりの、面の内側のある角度。正の向きに使う面の材料は、そこから時計回りの側にある
        let angle = |&i: &usize, along: P3| {
            let patch = board.patch(kept[i].cell.sheet);
            let normal = patch.surface.normal(middle);
            let into = cross(scale(normal, if kept[i].flipped { -1.0 } else { 1.0 }), along);
            dot(into, up).atan2(dot(into, right))
        };
        // 両側に続いている面は、そのままつなぐ（接するだけの面では、角度で決められない）
        let mut pairs = Vec::new();
        let sheet = |i: usize| kept[i].cell.sheet;
        forward.retain(|&f| {
            let own = back.iter().position(|&b| sheet(b) == sheet(f));
            own.inspect(|&at| pairs.push((f, back.swap_remove(at)))).is_none()
        });
        for f in forward {
            let from = angle(&f, along);
            let turn = |b: &usize| (from - angle(b, scale(along, -1.0))).rem_euclid(TAU);
            let nearest = (0..back.len()).min_by(|&i, &j| turn(&back[i]).total_cmp(&turn(&back[j])));
            pairs.push((f, back.swap_remove(nearest.unwrap_or_default())));
        }
        for (f, b) in pairs.into_iter().skip(1) {
            let copy = board.lines.pieces.len();
            board.lines.pieces.push(board.lines.pieces[piece].clone());
            for (i, forward) in [(f, true), (b, false)] {
                let own = rims[i].iter_mut().find(|h| **h == Half { piece, forward });
                if let Some(h) = own {
                    h.piece = copy;
                }
            }
        }
    }
    Ok(rims)
}

/// 同じ曲面で隣り合うセルをまとめる。(セルごとの組の番号 = いちばん先のセル, 残る線の番号)
fn merge(board: &Board, kept: &[Kept], rims: &[Vec<Half>]) -> (Vec<usize>, Vec<usize>) {
    let mut group: Vec<usize> = (0..kept.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let mut seams = Vec::new();
    for (piece, [forward, back]) in users(rims) {
        let (a, b) = (forward[0], back[0]);
        if is_one_surface(board, &kept[a], &kept[b]) {
            let (a, b) = (root(&mut group, a), root(&mut group, b));
            group[a.max(b)] = a.min(b);
        } else {
            seams.push(piece);
        }
    }
    let group = (0..kept.len()).map(|i| root(&mut group, i)).collect();
    (group, seams)
}

fn is_one_surface(board: &Board, a: &Kept, b: &Kept) -> bool {
    if a.cell.sheet == b.cell.sheet {
        return true;
    }
    let [p, q] = [a, b].map(|k| board.patch(k.cell.sheet));
    let (center, _) = p.bounds.overlap(&q.bounds);
    let size = |b: &Bounds| distance(b.lo, b.hi);
    let near = Near {
        center,
        reach: size(&p.bounds).max(size(&q.bounds)),
    };
    same(p.surface, q.surface, near) == Some(a.flipped == b.flipped)
}

/// 通り抜けるだけの点を消して、線をつなぐ。(新しい線の一覧, 元の線の番号 → 新しい線と、向きが同じか)
fn join(old: &Lines, seams: &[usize]) -> Result<(Lines, HashMap<usize, Half>)> {
    let mut around: HashMap<usize, Vec<Half>> = HashMap::new();
    for &piece in seams {
        // 点から出ていく向きの片側
        let half = Half { piece, forward: true };
        for h in [half, half.twin()] {
            around.entry(old.span(h).1[0]).or_default().push(h);
        }
    }
    // 片側 h の終点を通り抜けた先の片側
    let onward = |h: Half| -> Option<Half> {
        let out = &around[&old.span(h).1[1]];
        let next = match out[..] {
            [a, b] if a == h.twin() => b,
            [a, b] if b == h.twin() => a,
            _ => return None,
        };
        let curve = &old.pieces[h.piece].curve;
        // くびれから出て戻る線の先は角で、通り抜けられない
        let is_tip = curve.returns() && distance(curve.point(0.0), old.nodes[old.span(h).1[1]]) < JOINT;
        // ずれが許容誤差の境目にあると、どちらから比べるかで答えが割れる。行きと帰りで違うと、線が 1 本消える
        let other = &old.pieces[next.piece].curve;
        let same = next.piece != h.piece && !is_tip && curve.same(other) && other.same(curve);
        same.then_some(next)
    };
    let mut lines = Lines::on(old.nodes.clone());
    let mut place: HashMap<usize, Half> = HashMap::new();
    for &piece in seams {
        if place.contains_key(&piece) {
            continue;
        }
        // 端まで戻ってから、進みながら集める。1 周つながっていれば、いちばん先に置いた点から始める
        let first = Half { piece, forward: true };
        let walk = |from: Half| {
            let mut chain = vec![from];
            let mut here = from;
            while let Some(next) = onward(here).filter(|n| *n != from) {
                chain.push(next);
                here = next;
            }
            (onward(here).is_some(), chain)
        };
        let (closed, mut chain) = walk(first.twin());
        if closed {
            let start = |h: &Half| old.span(*h).1[0];
            let least = (0..chain.len()).min_by_key(|&i| start(&chain[i])).unwrap_or(0);
            chain.rotate_left(least);
        } else {
            let last = chain[chain.len() - 1];
            chain = walk(last.twin()).1;
        }
        let head = old.span(chain[0]);
        let (curve, from) = (head.0.curve, head.0.range.0);
        let end = old.span(chain[chain.len() - 1]).1[1];
        let ends = [head.1[0], end];
        let to = if chain.len() == 1 {
            head.0.range.1
        } else if ends[0] == ends[1] {
            from + (head.0.range.1 - from).signum() * TAU
        } else {
            let ahead = curve.ahead(head.0.range, curve.parameter(old.nodes[end]));
            from + (head.0.range.1 - from).signum() * ahead
        };
        lines.pieces.push(Piece {
            curve: curve.clone(),
            range: (from, to),
            ends,
        });
        for h in chain {
            place.insert(
                h.piece,
                Half {
                    piece: lines.pieces.len() - 1,
                    forward: h.forward,
                },
            );
        }
    }
    Ok((lines, place))
}
