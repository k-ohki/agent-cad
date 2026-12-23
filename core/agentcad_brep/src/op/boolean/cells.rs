//! 段 3: 縁と刻みで、面をセルに分ける。
//!
//! 線の 1 本 1 本を、進む向きのついた 2 本の「片側」と考える。片側は、左にある面だけを縁取る。
//!
//! 1. 片側の終点で、いちばん左へ曲がる片側へ進む。元に戻るまでたどると、輪が 1 つできる
//! 2. 輪のすぐ下（縦の線を下へたどって最初に当たる所）にある輪は、同じセルを縁取っている。つないで組にする
//!
//! 「外形と、その中の穴」を探すのではなく、「すぐ下の輪」をつなぐので、外形の無い円筒の帯も同じ手順で済む。

use std::collections::HashMap;
use std::f64::consts::TAU;

use super::board::{Board, Cell, Half, Lines};
use crate::error::{Error, Result};
use crate::geom::Surface;
use crate::math::*;
use crate::query::locate::{Hit, Span};

pub fn cut(board: &Board) -> Result<Vec<Cell>> {
    let mut out = Vec::new();
    for solid in 0..2 {
        for (number, sheet) in board.sheets[solid].iter().enumerate() {
            let patch = &board.scenes[solid].patches[number];
            // 刻みは、両側に面があるので、両方の片側を使う
            let marks = sheet.marks.iter().flat_map(|&piece| {
                let half = Half { piece, forward: true };
                [half, half.twin()]
            });
            let halves: Vec<Half> = sheet.rim.iter().copied().chain(marks).collect();
            let cells = arrange(&board.lines, patch.surface, &halves)?;
            out.extend(cells.into_iter().map(|(halves, inside)| Cell {
                sheet: (solid, number),
                halves,
                inside,
            }));
        }
    }
    Ok(out)
}

/// 見つけた中で、縁からいちばん離れた中の点 (上下の幅, 点)
type Widest = Option<(f64, P3)>;

/// 片側の集まりが縁取るセルの、片側と中の点。
fn arrange(lines: &Lines, surface: &Surface, halves: &[Half]) -> Result<Vec<(Vec<Half>, P3)>> {
    let loops = trace(lines, surface, halves)?;
    let shape: Vec<Vec<Span>> = loops
        .iter()
        .map(|l| l.iter().map(|&h| lines.span(h).0).collect())
        .collect();
    // 輪ごとの組の番号。すぐ下の輪と同じ番号にそろえる
    let mut group: Vec<usize> = (0..loops.len()).collect();
    let mut inside: Vec<Widest> = vec![None; loops.len()];
    for i in 0..loops.len() {
        let mut linked = loops.len() == 1;
        // 途中の点で見つからなければ、端の近くも見る（穴のいちばん低い所の下には、必ず別の輪がある）
        for s in [0.5, 0.27, 0.77, 0.06, 0.94, 0.003, 0.997] {
            for span in &shape[i] {
                let from = span.point(s);
                if heading_right(surface, span, s, from) > -1e-3 {
                    continue; // 左へ進む縁だけが、下に内側を持つ
                }
                let Some((below, gap, middle)) = look_down(surface, &shape, from) else {
                    continue;
                };
                if inside[i].is_none_or(|(best, _)| gap > best) {
                    inside[i] = Some((gap, middle));
                }
                if below != i {
                    let (a, b) = (group[i], group[below]);
                    group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
                    linked = true;
                }
            }
            if linked && inside[i].is_some() {
                break;
            }
        }
    }
    let upright = |s: &Span| {
        [0.2, 0.5]
            .iter()
            .all(|&k| heading_right(surface, s, k, s.point(k)).abs() < 1e-3)
    };
    // 行き止まりの縦の刻みだけの輪は、左へ進む所が無い。いちばん低い端から見る
    for i in 0..loops.len() {
        if shape[i].iter().all(upright) {
            let ends = shape[i].iter().map(|s| s.ends[0]);
            let lowest = ends.min_by(|&a, &b| surface.uv(a)[1].total_cmp(&surface.uv(b)[1]));
            if let Some((below, ..)) = lowest.and_then(|p| look_down(surface, &shape, p)) {
                let (a, b) = (group[i], group[below]);
                group.iter_mut().filter(|g| **g == a).for_each(|g| *g = b);
            }
        }
    }
    // 組ごとにまとめる。中の点は、いちばん広い所のもの
    let mut cells: Vec<(usize, Vec<Half>, Widest)> = Vec::new();
    for ((outline, group), found) in loops.into_iter().zip(group).zip(inside) {
        match cells.iter_mut().find(|(g, ..)| *g == group) {
            Some((_, halves, best)) => {
                halves.extend(outline);
                if found.map(|f| f.0) > best.map(|f| f.0) {
                    *best = found;
                }
            }
            None => cells.push((group, outline, found)),
        }
    }
    let finish = |(_, halves, best): (usize, Vec<Half>, Widest)| match best {
        Some((_, inside)) => Ok((halves, inside)),
        None => Err(Error::Unsupported("細すぎて内側が見つからない面")),
    };
    cells.into_iter().map(finish).collect()
}

/// 縁の上の点 p で、どれだけ右（u の増える向き）へ進んでいるか（−1〜1）。
fn heading_right(surface: &Surface, span: &Span, s: f64, p: P3) -> f64 {
    let along = span.range.1 - span.range.0;
    let velocity = scale(span.curve.velocity(span.range.0 + along * s), along.signum());
    dot(velocity, surface.rightward(p)) / norm(velocity)
}

/// 点から、面の内側を下へ見る。(当たった輪, 高さの差, 間の点)。はっきりしなければ `None`。
fn look_down(surface: &Surface, loops: &[Vec<Span>], p: P3) -> Option<(usize, f64, P3)> {
    let right = surface.rightward(p);
    let [u, v] = surface.uv(p);
    let mut nearest: Option<(usize, Hit)> = None;
    let mut hits = Vec::new();
    for (i, spans) in loops.iter().enumerate() {
        hits.clear();
        spans.iter().for_each(|s| s.hits(surface, p, right, &mut hits));
        for &hit in hits.iter().filter(|h| h.v < v - TOLERANCE) {
            // 刻みは両方の片側が同じ高さにある。面を縁取るのは、右へ進むほう
            let nearer = |(_, best): (usize, Hit)| match (hit.v - best.v).abs() < TOLERANCE {
                true => hit.rightward && !best.rightward,
                false => hit.v > best.v,
            };
            if nearest.is_none_or(nearer) {
                nearest = Some((i, hit));
            }
        }
    }
    let (i, hit) = nearest.filter(|(_, h)| h.rightward)?;
    // 縁の端をかすめるときは、どの縁に当たったか決まらない。縁に沿って下りていることもある
    let grazes = |e: P3| {
        let d = sub(e, p);
        let height = surface.uv(e)[1];
        dot(d, right).abs() < 20.0 * TOLERANCE
            && dot(surface.normal(e), surface.normal(p)) > 0.0
            && (hit.v - TOLERANCE..v - TOLERANCE).contains(&height)
    };
    if loops.iter().flatten().any(|s| grazes(s.ends[0])) {
        return None;
    }
    Some((i, v - hit.v, surface.point([u, (v + hit.v) / 2.0])))
}

/// 片側をたどって輪にする。
pub fn trace(lines: &Lines, surface: &Surface, halves: &[Half]) -> Result<Vec<Vec<Half>>> {
    let mut leaving: HashMap<usize, Vec<Half>> = HashMap::new();
    for &h in halves {
        leaving.entry(lines.span(h).1[0]).or_default().push(h);
    }
    // 点を出る向き。接して出る線も見分けられるよう、少し進んだ所で測る
    let heading = |h: Half, reach: f64| {
        let (span, _) = lines.span(h);
        let from = span.ends[0];
        let s = match distance(span.point(0.5), from) > reach {
            true => bisect(|s| distance(span.point(s), from) - reach, 0.0, 0.5, true),
            false => 0.5,
        };
        let (d, right) = (sub(span.point(s), from), surface.rightward(from));
        dot(d, cross(surface.normal(from), right)).atan2(dot(d, right))
    };
    let next = |h: Half| -> Option<Half> {
        let node = lines.span(h).1[1];
        let out = leaving.get(&node)?;
        if let [only] = out[..] {
            return Some(only);
        }
        let size = |h: Half| {
            let (span, _) = lines.span(h);
            distance(span.point(0.5), span.ends[0])
        };
        let shortest = out.iter().map(|&o| size(o)).fold(size(h.twin()), f64::min);
        let reach = shortest * 0.02;
        let back = heading(h.twin(), reach);
        // 来た道を引き返すのは最後
        let turn = |o: Half| {
            if o == h.twin() {
                TAU
            } else {
                (back - heading(o, reach)).rem_euclid(TAU)
            }
        };
        out.iter()
            .copied()
            .map(|o| (turn(o), o))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, o)| o)
    };
    let mut used: HashMap<Half, bool> = halves.iter().map(|&h| (h, false)).collect();
    let mut out = Vec::new();
    for &seed in halves {
        let mut outline = Vec::new();
        let mut here = seed;
        while used.get(&here) == Some(&false) {
            used.insert(here, true);
            outline.push(here);
            here = next(here).ok_or_else(|| Error::Broken("面の縁が途切れています".into()))?;
        }
        if outline.is_empty() {
            continue;
        }
        if here != seed {
            return Err(Error::Broken("面の縁が元に戻りません".into()));
        }
        out.push(outline);
    }
    Ok(out)
}
