//! 段 3: 縁と刻みで、面をセルに分ける。
//!
//! 線の 1 本 1 本を、進む向きのついた 2 本の「片側」と考える。片側は、左にある面だけを縁取る。
//!
//! 1. 片側の終点で、いちばん左へ曲がる片側へ進む。元に戻るまでたどると、輪が 1 つできる
//! 2. 輪のすぐ下（縦の線を下へたどって最初に当たる所）にある輪は、同じセルを縁取っている。つないで組にする。何にも当たらずに
//!    極に着いた輪どうしも、同じセル
//!
//! 「外形と、その中の穴」を探すのではなく、「すぐ下の輪」をつなぐので、外形の無い円筒の帯も同じ手順で済む。

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use super::board::{Board, Cell, Half, Lines};
use crate::error::{Error, Result};
use crate::geom::Surface;
use crate::math::*;
use crate::query::locate::{between_poles, fans_out, poles, Hit, Span};
use crate::query::unroll::difference;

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

/// 縁の角を、これより近くでかすめる眺めは信じない（`TOLERANCE` の倍数）。
const MARGIN: f64 = 20.0;
/// 細いセルを見直すときの [`MARGIN`]。点も線も `TOLERANCE` までずれるので、2 つ分より小さくはできない。
const CLOSE: f64 = 3.0;

/// 見つけた中で、縁からいちばん離れた中の点 (幅, 点)
type Widest = Option<(f64, P3)>;

/// 輪の組分け。同じセルを縁取る輪を、1 つの組にそろえていく。
struct Groups(Vec<usize>);

impl Groups {
    fn join(&mut self, i: usize, j: usize) {
        let (a, b) = (self.0[i], self.0[j]);
        self.0.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
    }
}

/// 片側の集まりが縁取るセルの、片側と中の点。
fn arrange(lines: &Lines, surface: &Surface, halves: &[Half]) -> Result<Vec<(Vec<Half>, P3)>> {
    if halves.is_empty() {
        return Ok(vec![(vec![], surface.point([0.0, 0.0]))]); // まるごとの球やトーラス
    }
    let loops = trace(lines, surface, halves)?;
    let poles = poles(surface);
    let shape: Vec<Vec<Span>> = loops
        .iter()
        .map(|l| {
            let ring: Vec<Span> = l.iter().map(|&h| lines.span(h).0).collect();
            between_poles(&ring, &poles)
        })
        .collect();
    let heights = match surface.lap() {
        Some(_) => shape
            .iter()
            .map(|l| l.iter().map(|s| s.heights(surface)).collect())
            .collect(),
        None => vec![],
    };
    let view = View {
        surface,
        loops: &shape,
        heights,
        poles,
        margin: MARGIN,
    };
    // 最後の 1 つは、下の極。縁が通らない極は 1 つのセルにしか入らないので、極が見える輪はどれも同じ組になる
    let pole = loops.len();
    let mut groups = Groups((0..=pole).collect());
    let mut inside: Vec<Widest> = vec![None; loops.len()];
    for i in 0..loops.len() {
        let mut linked = loops.len() == 1;
        // 下を見て、ほかの輪（か極）とつながれば true
        let mut look = |span: &Span, s: f64| -> bool {
            let from = span.point(s);
            if heading_right(surface, span, s, from) > -1e-3 {
                return false; // 左へ進む縁だけが、下に内側を持つ
            }
            let Some(seen) = view.look(from, false, Some(span)) else {
                return false;
            };
            if inside[i].is_none_or(|(best, _)| seen.gap > best) {
                inside[i] = Some((seen.gap, seen.middle));
            }
            let below = seen.what.unwrap_or(pole);
            if below != i {
                groups.join(i, below);
            }
            below != i
        };
        for s in [0.5, 0.27, 0.77] {
            shape[i].iter().for_each(|span| linked |= look(span, s));
        }
        if !linked {
            // 穴のいちばん低い所の下には、必ず別の輪がある。極のそばを通る縁では、そこがごく短いこともある
            for (span, s) in lowest(surface, &shape[i]) {
                look(span, s);
            }
        }
    }
    // 行き止まりの縦の刻みだけの輪は、左へ進む所が無い。いちばん低い端から見る
    let upright = |s: &Span| {
        [0.2, 0.5]
            .iter()
            .all(|&k| heading_right(surface, s, k, s.point(k)).abs() < 1e-3)
    };
    for (i, ring) in shape.iter().enumerate() {
        if surface.lap().is_none() && ring.iter().all(upright) {
            let ends = ring.iter().map(|s| s.ends[0]);
            let lowest = ends.min_by(|&a, &b| surface.uv(a)[1].total_cmp(&surface.uv(b)[1]));
            if let Some(seen) = lowest.and_then(|p| view.look(p, false, None)) {
                groups.join(seen.what.unwrap_or(pole), i);
            }
        }
    }
    if surface.lap().is_some() {
        link_around(&view, &mut groups, &mut inside);
    }
    look_closer(view, &mut groups, &mut inside);
    // 組ごとにまとめる。中の点は、いちばん広い所のもの
    let mut cells: Vec<(usize, Vec<usize>, Widest)> = Vec::new();
    for (i, found) in inside.into_iter().enumerate() {
        match cells.iter_mut().find(|(g, ..)| *g == groups.0[i]) {
            Some((_, own, best)) => {
                own.push(i);
                if found.map(|f| f.0) > best.map(|f| f.0) {
                    *best = found;
                }
            }
            None => cells.push((groups.0[i], vec![i], found)),
        }
    }
    let finish = |(_, own, best): (usize, Vec<usize>, Widest)| {
        let (_, inside) = best.ok_or(Error::Unsupported("細すぎて内側が見つからない面"))?;
        let halves = own.iter().flat_map(|&i| loops[i].iter().copied()).collect();
        Ok((halves, inside))
    };
    cells.into_iter().map(finish).collect()
}

/// 中の点がまだ無い組を、見直す。
fn look_closer(mut view: View, groups: &mut Groups, inside: &mut [Widest]) {
    let n = view.loops.len();
    let is_found = |groups: &Groups, inside: &[Widest], i: usize| {
        (0..n).any(|j| groups.0[j] == groups.0[i] && inside[j].is_some())
    };
    // 上の極のまわりのように、下に何も無いセルは、上を見る
    for i in 0..n {
        if !is_found(groups, inside, i) {
            inside[i] = view.above(i);
        }
    }
    // 幅が `MARGIN` の数倍も無いセルでは、どこから見ても縁の角をかすめる。角のほうへ寄って、細かく探す
    view.margin = CLOSE;
    for i in 0..n {
        if is_found(groups, inside, i) {
            continue;
        }
        const PIECES: u32 = 32;
        for (span, k) in view.loops[i]
            .iter()
            .flat_map(|s| (0..PIECES).map(move |k| (s, k)))
        {
            let s = (f64::from(k) + 0.5) / f64::from(PIECES);
            let from = span.point(s);
            let right = heading_right(view.surface, span, s, from);
            if right.abs() < 1e-3 {
                continue;
            }
            let Some(seen) = view.look(from, right > 0.0, Some(span)) else {
                continue;
            };
            // 下に何も無ければ、下の極（番号は `arrange` と同じ、輪の次）
            if let Some(j) = seen.what.or((right < 0.0).then_some(n)) {
                groups.join(i, j);
            }
            if inside[i].is_none_or(|(best, _)| seen.gap > best) {
                inside[i] = Some((seen.gap, seen.middle));
            }
        }
    }
}

/// 輪の上の、低いほうから順に並べたいくつかの点。
fn lowest<'a>(surface: &Surface, spans: &'a [Span<'a>]) -> Vec<(&'a Span<'a>, f64)> {
    const PIECES: u32 = 64;
    const MOST: usize = 12;
    let along = |span: &'a Span<'a>| {
        let s = (0..PIECES).map(|k| (f64::from(k) + 0.41) / f64::from(PIECES));
        s.map(move |s| (surface.uv(span.point(s))[1], span, s))
    };
    let mut all: Vec<_> = spans.iter().flat_map(along).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().take(MOST).map(|(_, span, s)| (span, s)).collect()
}

/// 縦にも 1 周する曲面では、下を見ても自分に戻ってくることがある。ほかの輪のある所まで横へ進み、そこから縦に見る。
fn link_around(view: &View, groups: &mut Groups, inside: &mut [Widest]) {
    let n = view.loops.len();
    for i in 0..n {
        if inside[i].is_none() {
            // 縦に 1 周する輪: 左が内側なので、上へ進む所では左を、下へ進む所では右を見る
            let looks = view.loops[i].iter().filter_map(|s| {
                let from = s.point(0.4);
                let up = climbing(view.surface, s, 0.4, from);
                (up.abs() > 1e-3).then(|| view.row(from).look(up < 0.0))?
            });
            if let Some(seen) = looks.max_by(|a, b| a.gap.total_cmp(&b.gap)) {
                inside[i] = Some((seen.gap, seen.middle));
                groups.join(i, seen.what.unwrap_or(i));
            }
        }
        let Some((_, middle)) = inside[i] else { continue };
        if groups.0[..n].iter().all(|&g| g == groups.0[i]) {
            continue;
        }
        // ここからの横の眺めは、どの輪を相手にしても同じ
        let row = view.row(view.off_corners(middle));
        let (left, right) = row.clear_width();
        for j in 0..n {
            if groups.0[i] == groups.0[j] {
                continue;
            }
            let [u, v] = row.at;
            let targets = || {
                view.loops[j]
                    .iter()
                    .flat_map(|s| [0.5, 0.23, 0.81].map(|k| s.point(k)))
            };
            for to in targets().map(|p| view.surface.uv(p)[0]) {
                if view.ahead(u, to, true) >= right && view.ahead(u, to, false) >= left {
                    // どちらへ進んでも途中に輪がある。それも同じセルを縁取っている
                    for seen in [false, true].iter().filter_map(|&r| row.look(r)) {
                        groups.join(i, seen.what.unwrap_or(i));
                    }
                } else {
                    let there = view.surface.point([to, v]);
                    for seen in [false, true].iter().filter_map(|&up| view.look(there, up, None)) {
                        groups.join(i, seen.what.unwrap_or(i));
                    }
                }
                if groups.0[i] == groups.0[j] {
                    break;
                }
            }
        }
    }
}

/// 見えたもの。
struct Seen {
    /// 輪の番号。極なら `None`
    what: Option<usize>,
    /// そこまでの長さの半分
    gap: f64,
    /// 途中の点
    middle: P3,
}

/// 曲面と、その上の輪。
struct View<'a> {
    surface: &'a Surface,
    loops: &'a [Vec<Span<'a>>],
    /// 縦にも 1 周する曲面だけ: 縁ごとの高さの表
    heights: Vec<Vec<Vec<f64>>>,
    /// 極の点
    poles: Vec<P3>,
    /// [`MARGIN`] か [`CLOSE`]
    margin: f64,
}

/// 縁の上の点 p で、どれだけ右（u の増える向き）へ進んでいるか（−1〜1）。
fn heading_right(surface: &Surface, span: &Span, s: f64, p: P3) -> f64 {
    let along = span.range.1 - span.range.0;
    let velocity = scale(span.curve.velocity(span.range.0 + along * s), along.signum());
    dot(velocity, surface.rightward(p)) / norm(velocity)
}

/// 縁の上の点 p で、どれだけ上（v の増える向き）へ進んでいるか（−1〜1）。
fn climbing(surface: &Surface, span: &Span, s: f64, p: P3) -> f64 {
    let along = span.range.1 - span.range.0;
    let velocity = scale(span.curve.velocity(span.range.0 + along * s), along.signum());
    let up = cross(surface.normal(p), surface.rightward(p));
    dot(velocity, up) / norm(velocity)
}

impl View<'_> {
    /// 縁の点から、面の内側を縦の線に沿って見る（`up` なら上へ）。はっきりしなければ `None`。
    ///
    /// `own` は、p の乗っている縁。
    fn look(&self, p: P3, up: bool, own: Option<&Span>) -> Option<Seen> {
        let surface = self.surface;
        let right = surface.rightward(p);
        let [u, v] = surface.uv(p);
        let slack = TOLERANCE / surface.climb();
        let away = |w: f64| {
            let d = if up { w - v } else { v - w };
            surface.lap().map_or(d, |lap| d.rem_euclid(lap))
        };
        let far = surface.lap().map_or(f64::INFINITY, |lap| lap - slack);
        let mut nearest: Option<(usize, Hit)> = None;
        let (mut hits, mut corners) = (Vec::new(), Vec::new());
        for (i, spans) in self.loops.iter().enumerate() {
            hits.clear();
            for span in spans {
                let first = hits.len();
                span.hits(surface, &self.poles, (p, right), &mut hits, &mut corners);
                // ほかの縁がすぐそばにある（接する角の近く）と、どちらが先か決まらない
                let is_own = own.is_some_and(|o| std::ptr::eq(o.curve, span.curve));
                let close = |h: &Hit| {
                    let (d, near) = (away(h.v), self.margin * slack);
                    d.abs() < near || surface.lap().is_some_and(|lap| lap - d < near)
                };
                if own.is_some() && !is_own && hits[first..].iter().any(close) {
                    return None;
                }
            }
            for &hit in hits.iter().filter(|h| away(h.v) > slack && away(h.v) < far) {
                // 刻みは両方の片側が同じ高さにある。下にあって面を縁取るのは右へ、上なら左へ進むほう
                let nearer = |(_, best): (usize, Hit)| match (hit.v - best.v).abs() < slack {
                    true => hit.rightward != up && best.rightward == up,
                    false => away(hit.v) < away(best.v),
                };
                if nearest.is_none_or(nearer) {
                    nearest = Some((i, hit));
                }
            }
        }
        let (what, end) = match nearest {
            Some((i, hit)) if hit.rightward != up => (Some(i), hit.v),
            Some(_) => return None,
            // 1 周しても何も無ければ、自分の反対側に着く（両側に面のある刻みだけが、そうなる）
            None if surface.lap().is_some() => {
                let is_own = |s: &Span| own.is_some_and(|o| std::ptr::eq(o, s));
                let ring = self.loops.iter().position(|l| l.iter().any(is_own))?;
                (Some(ring), if up { v - slack } else { v + slack })
            }
            None => (self.at_pole(u, up), surface.poles()[usize::from(up)]?),
        };
        let reach = away(end);
        // 縁の端や折り返しをかすめるときは、どの縁に当たったか決まらない。縁に沿って下りていることもある
        let grazes = |e: P3| {
            let d = away(surface.uv(e)[1]);
            dot(sub(e, p), right).abs() < self.margin * TOLERANCE
                && dot(surface.rightward(e), right) > 0.0
                && d > slack
                && d < reach + slack
        };
        // 極は、縁の端でも構わない（どの縦の線も、そこへ集まる）
        let is_pole = |e: P3| {
            surface
                .poles()
                .into_iter()
                .flatten()
                .any(|w| (surface.uv(e)[1] - w).abs() < slack)
        };
        if corners.into_iter().filter(|&e| !is_pole(e)).any(grazes) {
            return None;
        }
        let middle = surface.point([u, if up { v + reach / 2.0 } else { v - reach / 2.0 }]);
        Some(Seen {
            what,
            gap: reach * surface.climb() / 2.0,
            middle,
        })
    }

    /// 向き u で極に着いたとき、そこを縁取る輪。縁が極を通ると、極のまわりは扇形に分かれて、別々のセルに入る。
    fn at_pole(&self, u: f64, up: bool) -> Option<usize> {
        let mut rings = self.loops.iter();
        rings.position(|ring| fans_out(self.surface, ring, up, u) == Some(true))
    }

    /// 輪 i の、右へ進む縁から上を見る。
    fn above(&self, i: usize) -> Widest {
        let points = [0.5, 0.27, 0.77].into_iter();
        let mut seen = points.flat_map(|s| self.loops[i].iter().map(move |span| (span, s)));
        seen.find_map(|(span, s)| {
            let from = span.point(s);
            let seen = (heading_right(self.surface, span, s, from) > 1e-3)
                .then(|| self.look(from, true, Some(span)))
                .flatten()?;
            Some((seen.gap, seen.middle))
        })
    }

    /// 横の位置 u から、右（`right` でなければ左）へ w まで進む量。1 周しない曲面で、反対側にあれば無限大。
    fn ahead(&self, u: f64, w: f64, right: bool) -> f64 {
        let d = if right { w - u } else { u - w };
        match self.surface.period() {
            Some(period) => d.rem_euclid(period),
            None if d > 0.0 => d,
            None => f64::INFINITY,
        }
    }

    /// 高さ v に、輪の角があるか。
    fn has_corner(&self, v: f64) -> bool {
        let lap = self.surface.lap().unwrap_or(f64::INFINITY);
        let near = 20.0 * TOLERANCE / self.surface.climb();
        self.heights.iter().flatten().any(|h| {
            let off = (h[0] - v).abs();
            off.min((lap - off).abs()) < near
        })
    }

    /// 縦の線に沿って少し動かして、どの輪の角とも高さの違う点にする（横へ見るときの出発点）。
    fn off_corners(&self, p: P3) -> P3 {
        let [u, v] = self.surface.uv(p);
        let tries = [
            (true, 0.0),
            (true, 0.37),
            (false, 0.37),
            (true, 0.83),
            (false, 0.83),
        ];
        let moved = tries.into_iter().find_map(|(up, share)| {
            let room = self.look(p, up, None)?.gap / self.surface.climb();
            let w = if up { v + share * room } else { v - share * room };
            (!self.has_corner(w)).then(|| self.surface.point([u, w]))
        });
        moved.unwrap_or(p)
    }

    /// p と同じ高さの、横の眺め。
    fn row(&self, p: P3) -> Row<'_> {
        let at = self.surface.uv(p);
        let mut hits = Vec::new();
        for (i, (spans, heights)) in self.loops.iter().zip(&self.heights).enumerate() {
            for (span, heights) in spans.iter().zip(heights) {
                let levels = span.levels(self.surface, heights, at[1]);
                hits.extend(levels.into_iter().map(|(u, rising)| (u, rising, i)));
            }
        }
        Row { view: self, at, hits }
    }
}

/// 縦にも 1 周する曲面の、ある点と同じ高さの横の線。横切る所を求めるのは手間なので、一度求めて使い回す。
struct Row<'a> {
    view: &'a View<'a>,
    /// 眺める点の (u, v)
    at: [f64; 2],
    /// 輪が横切る所: (u, 上へ進んでいるか, 輪の番号)
    hits: Vec<(f64, bool, usize)>,
}

impl Row<'_> {
    /// (左, 右) へ、輪に当たらずに進める角度。
    fn clear_width(&self) -> (f64, f64) {
        let ahead = |w: f64, right: bool| self.view.ahead(self.at[0], w, right);
        let ends = self.hits.iter().map(|&(w, ..)| (ahead(w, false), ahead(w, true)));
        ends.fold((f64::INFINITY, f64::INFINITY), |(l, r), (a, b)| {
            (l.min(a), r.min(b))
        })
    }

    /// 横へ見る（`right` なら右へ）。輪の角に当たると、どの輪か決まらないので `None`。
    fn look(&self, right: bool) -> Option<Seen> {
        let (view, surface, [u, v]) = (self.view, self.view.surface, self.at);
        if view.has_corner(v) {
            return None;
        }
        let slack = TOLERANCE / surface.around(v);
        let mut nearest: Option<(f64, bool, usize)> = None;
        for &(w, rising, i) in &self.hits {
            let ahead = view.ahead(u, w, right);
            if ahead < slack || ahead > surface.period().unwrap_or(f64::MAX) - slack {
                continue;
            }
            // 刻みは両方の片側が同じ所にある。右にあって面を縁取るのは上へ、左なら下へ進むほう
            let faces = rising == right;
            let nearer = |(best, facing, _): (f64, bool, usize)| match (ahead - best).abs() < slack {
                true => faces && !facing,
                false => ahead < best,
            };
            if nearest.is_none_or(nearer) {
                nearest = Some((ahead, faces, i));
            }
        }
        let (ahead, _, i) = nearest.filter(|&(_, faces, _)| faces)?;
        let sign = if right { 1.0 } else { -1.0 };
        Some(Seen {
            what: Some(i),
            gap: ahead * surface.around(v) / 2.0,
            middle: surface.point([u + sign * ahead / 2.0, v]),
        })
    }
}

/// 片側をたどって輪にする。
pub fn trace(lines: &Lines, surface: &Surface, halves: &[Half]) -> Result<Vec<Vec<Half>>> {
    let mut leaving: HashMap<usize, Vec<Half>> = HashMap::new();
    for &h in halves {
        leaving.entry(lines.span(h).1[0]).or_default().push(h);
    }
    // 点を出る向き。接して出る線も見分けられるよう、少し進んだ所で測る。盤の点は、線の端と TOLERANCE までずれる。
    // 短い線があると、進む長さがそのずれより短くなるので、点からではなく、線そのものの端から測る
    let heading = |h: Half, reach: f64| {
        let (span, _) = lines.span(h);
        let (node, from) = (span.ends[0], span.point(0.0));
        let s = match distance(span.point(0.5), from) > reach {
            true => bisect(|s| distance(span.point(s), from) - reach, 0.0, 0.5, true),
            false => 0.5,
        };
        let (d, right) = (sub(span.point(s), from), surface.rightward(node));
        dot(d, cross(surface.normal(node), right)).atan2(dot(d, right))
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
        // b から a へ、左回りに測った角度（−π〜π）。曲がった線の向きは測る所で変わるので、比べる線はどれも同じ長さだけ
        // 進んだ所で測る。ほとんど同じ向き（接して出る 2 本）なら、その 2 本だけで、なるべく遠くで比べ直す
        let nearest = 0.02 * out.iter().map(|&o| size(o)).fold(size(h.twin()), f64::min);
        let angle = |a: Half, b: Half| {
            const ALIKE: f64 = 0.02;
            let at = |reach: f64| difference(heading(a, reach), heading(b, reach), Some(TAU));
            match at(nearest) {
                rough if rough.abs() < ALIKE => at(0.02 * size(a).min(size(b))),
                rough => rough,
            }
        };
        // 引き返す道。立体が線だけで触れ合う所では、同じ所を通る線が 2 本ある（`sew` の `separate`）。その間に面は無いので、
        // 写しの線を戻るのも、引き返すのと同じ
        let back = h.twin();
        let is_back = |o: Half| o == back || lines.overlap(o.piece, h.piece);
        // 来た道から、右回りに測った角度。引き返すのは最後
        let turn = |o: Half| match is_back(o) {
            true => TAU,
            false => angle(back, o).rem_euclid(TAU),
        };
        let mut all: Vec<(f64, Half)> = out.iter().map(|&o| (turn(o), o)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = all.into_iter().reduce(|best, o| {
            // 角度が近いのに順番が逆なら、2 本を直に比べたほうを信じる
            let is_close = !is_back(o.1) && o.0 - best.0 < PI / 2.0;
            match is_close && angle(o.1, best.1) > 0.0 {
                true => o,
                false => best,
            }
        });
        first.map(|(_, o)| o)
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
