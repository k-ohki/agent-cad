//! 平面のなめらかな曲線: 3 次ベジェを、向きをそろえて端でつないだ列（スケッチのスプライン・楕円・文字の輪郭）。
//!
//! 位置の測り方は 2 つある。
//! - x: ベジェの式のままの位置（全体で 0〜[`Chain::span`]）。計算が速い。曲線（[`super::Spline`]）が使う
//! - s: 始まりからの長さ（全体で 0〜[`Chain::length`]）。曲面の (u, v) に使うと、どこでも縮尺が 1 になる
//!
//! 長さで測る側は、端の先も、端での向きのまま直線で続くものとして答える。

use std::ops::Range;
use std::sync::Arc;

use super::blocks::{blocks, sift};
use super::polynomial::{roots, value};
use super::section::View;
use crate::math::*;

/// 1 本のベジェを、長さの表のために分ける数。
const PARTS: usize = 8;

#[derive(Clone, Debug)]
pub struct Chain(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    /// 制御点 3n+1 個
    points: Vec<P2>,
    /// ベジェごとの、x の始まり（最後に全体の終わり）。幅はそれぞれの長さ
    starts: Vec<f64>,
    /// 1/[`PARTS`] ごとの、始まりからの長さと位置
    table: Vec<(f64, P2)>,
    /// ベジェごとの箱
    boxes: Vec<(P2, P2)>,
    /// 束（[`blocks`]）ごとの箱
    crates: Vec<(P2, P2)>,
    closed: bool,
    sharpest: f64,
}

impl PartialEq for Chain {
    fn eq(&self, other: &Chain) -> bool {
        self.0.points == other.0.points
    }
}

/// 曲線の上の 1 点。
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub s: f64,
    /// 端の先では、端の x
    pub x: f64,
    pub at: P2,
    /// 進む向き（単位ベクトル）
    pub along: P2,
}

impl Chain {
    /// 制御点は 3n+1 個。隣り合うベジェは、向きがそろっていること。
    pub fn new(points: Vec<P2>) -> Chain {
        let n = points.len() / 3;
        let bezier = |i: usize| Cubic(std::array::from_fn(|k| points[3 * i + k]));
        let (mut table, mut starts) = (vec![(0.0, points[0])], vec![0.0]);
        let (mut total, mut sharpest) = (0.0, 0.0f64);
        for i in 0..n {
            let b = bezier(i);
            for k in 0..PARTS {
                let part = |k: usize| k as f64 / PARTS as f64;
                total += b.length(part(k), part(k + 1));
                table.push((total, b.point(part(k + 1))));
                sharpest = sharpest
                    .max(b.curvature(part(k)))
                    .max(b.curvature(part(k) + 0.06));
            }
            sharpest = sharpest.max(b.curvature(1.0));
            starts.push(total);
        }
        let boxes: Vec<(P2, P2)> = (0..n)
            .map(|i| {
                let own = &points[3 * i..=3 * i + 3];
                let edge = |f: fn(f64, f64) -> f64| {
                    [0, 1].map(|k| own.iter().map(|p| p[k]).reduce(f).unwrap_or_default())
                };
                (edge(f64::min), edge(f64::max))
            })
            .collect();
        let both = |a: (P2, P2), b: (P2, P2)| {
            let of = |k: usize| (a.0[k].min(b.0[k]), a.1[k].max(b.1[k]));
            let [x, y] = [0, 1].map(of);
            ([x.0, y.0], [x.1, y.1])
        };
        let crates = blocks(n)
            .filter_map(|b| boxes[b].iter().copied().reduce(both))
            .collect();
        let (head, tail) = (bezier(0).tangent(0.0), bezier(n - 1).tangent(1.0));
        let closed = distance2(points[0], points[3 * n]) < TOLERANCE * 1e-3 && is_smooth(tail, head);
        Chain(Arc::new(Inner {
            points,
            starts,
            table,
            boxes,
            crates,
            closed,
            sharpest,
        }))
    }

    /// 向きの折れる所で分けた列。1 つだけで、折れながら閉じる列は、真ん中でも分ける（始まりと終わりが同じ点の線は扱いにくい）。
    pub fn smooth_runs(points: &[P2]) -> Vec<Chain> {
        let n = points.len() / 3;
        let bezier = |i: usize| Cubic(std::array::from_fn(|k| points[3 * i + k]));
        let mut cuts = vec![0];
        cuts.extend((1..n).filter(|&i| !is_smooth(bezier(i - 1).tangent(1.0), bezier(i).tangent(0.0))));
        cuts.push(n);
        let runs: Vec<Chain> = cuts
            .windows(2)
            .map(|w| Chain::new(points[3 * w[0]..=3 * w[1]].to_vec()))
            .collect();
        match runs.as_slice() {
            [one] if !one.is_closed() && distance2(one.point(0.0), one.point(one.span())) < TOLERANCE => {
                let half = one.span() / 2.0;
                vec![one.part(0.0, half), one.part(half, one.span())]
            }
            _ => runs,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed
    }

    pub fn length(&self) -> f64 {
        self.0.table[self.0.table.len() - 1].0
    }

    /// x の全体の幅。
    pub fn span(&self) -> f64 {
        self.0.starts[self.0.starts.len() - 1]
    }

    /// 囲む箱 (最小, 最大)。制御点で見積もる。
    pub fn bounds(&self) -> (P2, P2) {
        let edge = |f: fn(f64, f64) -> f64| {
            [0, 1].map(|k| self.0.points.iter().map(|p| p[k]).reduce(f).unwrap_or_default())
        };
        (edge(f64::min), edge(f64::max))
    }

    /// いちばんきつく曲がる所の半径。
    pub fn tightest(&self) -> f64 {
        (1.0 / self.0.sharpest.max(1e-12)).max(self.length() * 1e-3)
    }

    /// ベジェの境目の x。
    pub fn starts(&self) -> &[f64] {
        &self.0.starts
    }

    pub fn points(&self) -> &[P2] {
        &self.0.points
    }

    fn count(&self) -> usize {
        self.0.boxes.len()
    }

    fn cubic(&self, i: usize) -> Cubic {
        Cubic(std::array::from_fn(|k| self.0.points[3 * i + k]))
    }

    /// x のある（ベジェの番号, その中の割合, その幅）。
    fn piece(&self, x: f64) -> (usize, f64, f64) {
        let x = match self.0.closed {
            true => x.rem_euclid(self.span()),
            false => x.clamp(0.0, self.span()),
        };
        let i = self.0.starts.partition_point(|&a| a <= x).clamp(1, self.count()) - 1;
        let width = self.0.starts[i + 1] - self.0.starts[i];
        (i, ((x - self.0.starts[i]) / width).clamp(0.0, 1.0), width)
    }

    /// p にいちばん近いベジェの番号。
    pub fn number(&self, p: P2) -> usize {
        self.closest(p).0
    }

    pub fn point(&self, x: f64) -> P2 {
        let (i, t, _) = self.piece(x);
        self.cubic(i).point(t)
    }

    /// x についての微分。
    pub fn velocity(&self, x: f64) -> P2 {
        let (i, t, width) = self.piece(x);
        self.cubic(i).velocity(t).map(|v| v / width)
    }

    pub fn tangent(&self, x: f64) -> P2 {
        let (i, t, _) = self.piece(x);
        self.cubic(i).tangent(t)
    }

    /// 符号つきの曲がり方（左へ曲がるなら正）。
    pub fn curvature(&self, x: f64) -> f64 {
        let (i, t, _) = self.piece(x);
        self.cubic(i).bend(t)
    }

    /// x までの長さ。
    fn length_to(&self, i: usize, t: f64) -> f64 {
        let k = ((t * PARTS as f64) as usize).min(PARTS - 1);
        self.0.table[i * PARTS + k].0 + self.cubic(i).length(k as f64 / PARTS as f64, t)
    }

    /// 始まりから s だけ進んだ点。
    pub fn at_length(&self, s: f64) -> Spot {
        let whole = self.length();
        let inner = match self.0.closed {
            true => s.rem_euclid(whole),
            false => s.clamp(0.0, whole),
        };
        let table = &self.0.table;
        let j = table.partition_point(|e| e.0 <= inner).clamp(1, table.len() - 1) - 1;
        let (i, k) = (j / PARTS, j % PARTS);
        let b = self.cubic(i);
        let (lo, hi) = (k as f64 / PARTS as f64, (k + 1) as f64 / PARTS as f64);
        let (from, to) = (table[j].0, table[j + 1].0);
        let mut t = lo + (hi - lo) * (inner - from) / (to - from).max(1e-300);
        for _ in 0..6 {
            let step = (from + b.length(lo, t) - inner) / norm2(b.velocity(t)).max(1e-300);
            t = (t - step).clamp(lo, hi);
            if step.abs() < 1e-14 {
                break;
            }
        }
        let along = b.tangent(t);
        let over = if self.0.closed { 0.0 } else { s - inner };
        let [a, z] = [self.0.starts[i], self.0.starts[i + 1]];
        Spot {
            s,
            x: a + (z - a) * t,
            at: along2(b.point(t), along, over),
            along,
        }
    }

    /// 始まりから s だけ進んだ、おおよその点。表の間を直線で結ぶだけなので速い。
    pub fn rough(&self, s: f64) -> P2 {
        let s = match self.0.closed {
            true => s.rem_euclid(self.length()),
            false => s.clamp(0.0, self.length()),
        };
        let table = &self.0.table;
        let j = table.partition_point(|e| e.0 <= s).clamp(1, table.len() - 1);
        let ((a, p), (b, q)) = (table[j - 1], table[j]);
        along2(p, sub2(q, p), (s - a) / (b - a).max(1e-300))
    }

    /// p にいちばん近い所の (ベジェの番号, 割合)。
    fn closest(&self, p: P2) -> (usize, f64) {
        // 箱までの距離の 2 乗（ベジェの数だけ求めるので、平方根は開かない）
        let away = |(lo, hi): &(P2, P2)| {
            let gap = |k: usize| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0);
            gap(0).powi(2) + gap(1).powi(2)
        };
        // 表の点から見当を付け、それより近くなり得るベジェだけを詳しく見る
        let near = |q: P2| distance2(p, q);
        let boxes = &self.0.boxes;
        let (mut best, mut found) = (f64::INFINITY, (0, 0.0));
        let look = |own: Range<usize>| {
            let first = own
                .clone()
                .min_by(|&i, &j| away(&boxes[i]).total_cmp(&away(&boxes[j])));
            for i in first.into_iter().chain(own) {
                if away(&boxes[i]) >= best * best {
                    continue;
                }
                let b = self.cubic(i);
                let row = &self.0.table[i * PARTS..=(i + 1) * PARTS];
                let off: [f64; PARTS + 1] = std::array::from_fn(|k| near(row[k].1));
                // 区間のどの点も、両端までの距離の和から長さを引いた半分よりは近くならない（鋭く折り返していても成り立つ）
                let floor = |k: usize| (off[k] + off[k + 1] - (row[k + 1].0 - row[k].0)) / 2.0;
                let likely = (0..PARTS).min_by(|&j, &k| floor(j).total_cmp(&floor(k)));
                for k in likely.into_iter().chain(0..PARTS) {
                    if floor(k) >= best {
                        continue;
                    }
                    let part = |k: usize| k as f64 / PARTS as f64;
                    let t = b.closest(p, part(k), part(k + 1));
                    let d = near(b.point(t));
                    if d < best {
                        (best, found) = (d, (i, t));
                    }
                }
            }
            best
        };
        sift(self.0.crates.iter().map(|b| away(b).sqrt()), self.count(), look);
        found
    }

    /// p にいちばん近い点の x（端の先は含まない）。
    pub fn parameter(&self, p: P2) -> f64 {
        let (i, t) = self.closest(p);
        let [a, b] = [self.0.starts[i], self.0.starts[i + 1]];
        a + (b - a) * t
    }

    /// p にいちばん近い点。端の先の直線も含む。
    pub fn nearest(&self, p: P2) -> Spot {
        let (i, t) = self.closest(p);
        let b = self.cubic(i);
        let (at, along) = (b.point(t), b.tangent(t));
        let [a, z] = [self.0.starts[i], self.0.starts[i + 1]];
        let x = a + (z - a) * t;
        let last = i + 1 == self.count();
        if !self.0.closed && (i == 0 && t < 1e-9 || last && t > 1.0 - 1e-9) {
            let over = dot2(sub2(p, at), along);
            if (t < 0.5) == (over < 0.0) {
                let s = if t < 0.5 { 0.0 } else { self.length() };
                return Spot {
                    s: s + over,
                    x,
                    at: along2(at, along, over),
                    along,
                };
            }
        }
        Spot {
            s: self.length_to(i, t),
            x,
            at,
            along,
        }
    }

    /// 網の線を張る x: ベジェごとに 12 と、p のそばの長さ `reach` ずつに 24。
    pub fn stops_near(&self, p: P2, reach: f64) -> Vec<f64> {
        let starts = self.starts().windows(2);
        let all = starts.flat_map(|w| (0..12).map(move |k| w[0] + (w[1] - w[0]) * f64::from(k) / 12.0));
        let middle = self.nearest(p).s;
        let near = (-12..=12).map(|k| middle + reach * f64::from(k) / 12.0);
        let inside = near.filter(|s| (0.0..=self.length()).contains(s));
        all.chain([self.span()])
            .chain(inside.map(|s| self.at_length(s).x))
            .collect()
    }

    /// x の範囲だけの列。
    pub fn part(&self, from: f64, to: f64) -> Chain {
        let ((i, a, _), (mut j, mut b, _)) = (self.piece(from), self.piece(to));
        if to >= self.span() {
            (j, b) = (self.count() - 1, 1.0); // 閉じた列の終わりは、始まりに戻さない
        }
        if j > i && b < 1e-12 {
            (j, b) = (j - 1, 1.0);
        }
        let mut points: Vec<P2> = Vec::new();
        for k in i..=j {
            let ends = (if k == i { a } else { 0.0 }, if k == j { b } else { 1.0 });
            let Cubic(own) = self.cubic(k).part(ends.0, ends.1);
            points.extend(&own[usize::from(k > i)..]);
        }
        Chain::new(points)
    }

    /// 閉じた列を、始まりから s だけ進んだ所を始まりにしたもの。
    pub fn started_at(&self, s: f64) -> Chain {
        self.turned_to(self.at_length(s).x)
    }

    /// 閉じた列を、x の所を始まりにしたもの。
    pub fn turned_to(&self, x: f64) -> Chain {
        let least = 1e-6 * self.span();
        if x < least || x > self.span() - least {
            return self.clone();
        }
        let (tail, head) = (self.part(0.0, x), self.part(x, self.span()));
        Chain::new([head.points(), &tail.points()[1..]].concat())
    }

    pub fn reversed(&self) -> Chain {
        Chain::new(self.0.points.iter().rev().copied().collect())
    }

    /// 点ごとに移した列。
    pub fn mapped(&self, by: impl Fn(P2) -> P2) -> Chain {
        Chain::new(self.0.points.iter().map(|&p| by(p)).collect())
    }

    /// 進む向きの右へ、`by` ずつ離れた曲線（負なら左へ）。どれも同じ所で同じ数のベジェに分かれ、同じ番号・同じ割合の点どうしが向かい合う。
    ///
    /// 離れた曲線はベジェにならないので、十分近くなるまで半分ずつに分けて当てはめる。曲がり方より大きく離して折り返す所があれば `None`。
    pub fn beside<const N: usize>(&self, by: [f64; N]) -> Option<[Chain; N]> {
        const FINEST: f64 = 1.0 / 1024.0;
        let mut out: [Vec<P2>; N] = std::array::from_fn(|_| vec![]);
        for i in 0..self.count() {
            let whole = self.cubic(i);
            let mut left = vec![(0.0, 1.0)];
            while let Some((from, to)) = left.pop() {
                let part = whole.part(from, to);
                let row: Option<Vec<Cubic>> = by.iter().map(|&d| part.beside(d)).collect();
                match row {
                    Some(row) => {
                        for (points, Cubic(own)) in out.iter_mut().zip(row) {
                            points.extend(&own[usize::from(!points.is_empty())..]);
                        }
                    }
                    None if to - from > FINEST => {
                        let middle = (from + to) / 2.0;
                        left.extend([(middle, to), (from, middle)]);
                    }
                    None => return None,
                }
            }
        }
        if self.0.closed {
            for points in &mut out {
                let last = points.len() - 1;
                points[last] = points[0];
            }
        }
        Some(out.map(Chain::new))
    }

    /// 両端を、向きのまま `by` だけまっすぐ延ばした列。
    pub fn extended(&self, by: f64) -> Chain {
        let (start, end) = (self.point(0.0), self.point(self.span()));
        let (ahead, on) = (self.tangent(0.0), self.tangent(self.span()));
        let third = by / 3.0;
        let before = [3.0, 2.0, 1.0].map(|k| along2(start, ahead, -third * k));
        let after = [1.0, 2.0, 3.0].map(|k| along2(end, on, third * k));
        let points = self.0.points.iter().copied();
        Chain::new(before.into_iter().chain(points).chain(after).collect())
    }

    pub fn seen(&self, by: &View) -> Chain {
        self.mapped(|p| by.point(p))
    }

    /// 弦と曲線の間の面積（左回りなら正）を含む、原点から見た面積。
    pub fn area(&self) -> f64 {
        let part = |i: usize| {
            let b = self.cubic(i);
            gauss((0.0, 1.0), |t| cross2(b.point(t), b.velocity(t))) / 2.0
        };
        (0..self.count()).map(part).sum()
    }

    /// n の向きに測って、進む・戻るが切り替わる所の x。
    pub fn turns(&self, n: P2) -> Vec<f64> {
        let slope = |b: Cubic| {
            let [x, y] = b.powers();
            let c = |k: usize| k as f64 * (x[k] * n[0] + y[k] * n[1]);
            vec![c(1), c(2), c(3)]
        };
        self.solve(slope, |_| f64::INFINITY)
    }

    /// 直線 `n·p = level` を通る x（n は単位ベクトル）。接する所は 1 つ。
    pub fn on_line(&self, n: P2, level: f64) -> Vec<f64> {
        let f = |b: Cubic| {
            let [x, y] = b.powers();
            let mut c: Vec<f64> = (0..4).map(|k| x[k] * n[0] + y[k] * n[1]).collect();
            c[0] -= level;
            c
        };
        self.solve(f, |x| (dot2(self.point(x), n) - level).abs())
    }

    /// 直線 `n·p = level` に、ある長さにわたって重なる所が、点 `center` から `reach` 以内にあるか。
    pub fn runs_along(&self, n: P2, level: f64, center: P2, reach: f64) -> bool {
        (0..self.count()).map(|i| self.cubic(i).0).any(|p| {
            // まっすぐなベジェは、両端の間から出ない
            let (from, to) = (p[0], p[3]);
            let along = sub2(to, from);
            let s = dot2(sub2(center, from), along) / dot2(along, along).max(1e-300);
            p.iter().all(|&c| (dot2(c, n) - level).abs() < TOLERANCE)
                && distance2(along2(from, along, s.clamp(0.0, 1.0)), center) <= reach
        })
    }

    /// 2 次の曲線 `|a·p + b|² = 1`（a は 2 × 2 の行）を通る x。`size` は、左辺の 1 からのずれを長さに直す倍率。
    pub fn on_conic(&self, a: [P2; 2], b: P2, size: f64) -> Vec<f64> {
        let f = |c: Cubic| {
            let [x, y] = c.powers();
            let row = |i: usize| -> Vec<f64> {
                let mut r: Vec<f64> = (0..4).map(|k| x[k] * a[i][0] + y[k] * a[i][1]).collect();
                r[0] += b[i];
                r
            };
            let mut sum = square(&row(0));
            sum.iter_mut().zip(square(&row(1))).for_each(|(s, v)| *s += v);
            sum[0] -= 1.0;
            sum
        };
        let off = |x: f64| {
            let p = self.point(x);
            let at = |i: usize| dot2(a[i], p) + b[i];
            (at(0).hypot(at(1)) - 1.0).abs() * size
        };
        self.solve(f, off)
    }

    /// ベジェごとに式を立てて、その零点を集める。`off` は、本当の曲線からの距離（接しているかの判断に使う）。
    pub(super) fn solve(&self, f: impl Fn(Cubic) -> Vec<f64>, off: impl Fn(f64) -> f64) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        for i in 0..self.count() {
            let (a, b) = (self.0.starts[i], self.0.starts[i + 1]);
            let x = |w: f64| a + (b - a) * (w + 0.5);
            // 真ん中を 0 にすると、桁が落ちにくい
            let c = shifted(&f(self.cubic(i)), 0.5);
            let touches = |w: f64| off(x(w)) < TOLERANCE;
            out.extend(roots(&c, 0.5 + 1e-9, &touches).into_iter().map(x));
            // 端がちょうど 0 の所は、丸めで抜けることがある
            let size = c.iter().map(|v| v.abs()).fold(0.0, f64::max);
            out.extend(
                [-0.5, 0.5]
                    .into_iter()
                    .filter(|&w| value(&c, w).abs() < 1e-13 * size)
                    .map(x),
            );
        }
        let span = self.span();
        out.iter_mut().for_each(|x| *x = x.clamp(0.0, span));
        out.sort_by(f64::total_cmp);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-7 * span;
        out.dedup_by(|a, b| close(*a, *b));
        if self.0.closed && out.len() > 1 && close(out[0] + span, out[out.len() - 1]) {
            out.pop();
        }
        out
    }

    /// ほかの列と触れ合う所 (自分の x, 相手の x)。重なって続く所があれば `None`。
    pub fn meets(&self, other: &Chain) -> Option<Vec<(f64, f64)>> {
        let mut out = Vec::new();
        for i in 0..self.count() {
            for j in 0..other.count() {
                self.meets_piece(i, other, j, &mut out)?;
            }
        }
        Some(self.distinct(out))
    }

    /// 自分自身と交わる所。
    pub fn own_crossings(&self) -> Option<Vec<(f64, f64)>> {
        let mut out = Vec::new();
        for i in 0..self.count() {
            // 1 本のベジェの中の輪は、半分に分ければ 2 本の交わりになる
            let halves =
                [(0.0, 0.5), (0.5, 1.0)].map(|(a, b)| Chain::new(self.cubic(i).part(a, b).0.to_vec()));
            let (start, width) = (self.0.starts[i], self.0.starts[i + 1] - self.0.starts[i]);
            let x = |k: usize, x: f64| start + width * (k as f64 + x / halves[k].span()) / 2.0;
            let mut own = Vec::new();
            halves[0].meets_piece(0, &halves[1], 0, &mut own)?;
            out.extend(own.into_iter().map(|(a, b)| (x(0, a), x(1, b))));
            for j in i + 1..self.count() {
                self.meets_piece(i, self, j, &mut out)?;
            }
        }
        // つなぎ目は交わりではない
        let slack = 1e-3 * self.span();
        let apart = |&(a, b): &(f64, f64)| {
            let gap = (a - b).abs();
            gap > slack && !(self.0.closed && self.span() - gap < slack)
        };
        out.retain(apart);
        Some(self.distinct(out))
    }

    fn distinct(&self, found: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        for hit in found {
            let p = self.point(hit.0);
            if out
                .iter()
                .all(|&(a, _)| distance2(self.point(a), p) > 10.0 * TOLERANCE)
            {
                out.push(hit);
            }
        }
        out
    }

    /// i 番目と、相手の j 番目のベジェの触れ合う所。箱が重なる間は半分に分け、小さくなったら式を解いて仕上げる。
    fn meets_piece(&self, i: usize, other: &Chain, j: usize, out: &mut Vec<(f64, f64)>) -> Option<()> {
        /// これより多くの切れ端が残るのは、線が重なっているとき
        const MOST: usize = 600;
        const DEPTH: u32 = 9;
        let (a, b) = (self.cubic(i), other.cubic(j));
        let x = |c: &Chain, i: usize, t: f64| c.0.starts[i] + (c.0.starts[i + 1] - c.0.starts[i]) * t;
        let mut leaves = 0;
        let mut stack = vec![((0.0, 1.0), (0.0, 1.0), 0)];
        while let Some((s, t, depth)) = stack.pop() {
            let (p, q) = (a.part(s.0, s.1), b.part(t.0, t.1));
            if !p.touches(&q) {
                continue;
            }
            if depth == DEPTH {
                leaves += 1;
                if leaves > MOST {
                    return None;
                }
                if let Some((s, t)) = a.joins(&b, (s.0 + s.1) / 2.0, (t.0 + t.1) / 2.0) {
                    out.push((x(self, i, s), x(other, j, t)));
                }
                continue;
            }
            let halves = |(a, b): (f64, f64)| [(a, (a + b) / 2.0), ((a + b) / 2.0, b)];
            for s in halves(s) {
                stack.extend(halves(t).map(|t| (s, t, depth + 1)));
            }
        }
        Some(())
    }

    /// `other` の上に、全部乗っているか。
    pub fn lies_on(&self, other: &Chain) -> bool {
        (0..=16).all(|k| {
            let p = self.point(self.span() * f64::from(k) / 16.0);
            distance2(other.point(other.parameter(p)), p) < TOLERANCE
        })
    }
}

/// ベジェ 1 本（制御点）。
#[derive(Clone, Copy, Debug)]
pub(super) struct Cubic([P2; 4]);

impl Cubic {
    fn point(&self, t: f64) -> P2 {
        let ([a, b, c, d], r) = (self.0, 1.0 - t);
        let w = [r * r * r, 3.0 * r * r * t, 3.0 * r * t * t, t * t * t];
        [0, 1].map(|k| w[0] * a[k] + w[1] * b[k] + w[2] * c[k] + w[3] * d[k])
    }

    fn velocity(&self, t: f64) -> P2 {
        let ([a, b, c, d], r) = (self.0, 1.0 - t);
        let w = [3.0 * r * r, 6.0 * r * t, 3.0 * t * t];
        [0, 1].map(|k| w[0] * (b[k] - a[k]) + w[1] * (c[k] - b[k]) + w[2] * (d[k] - c[k]))
    }

    fn acceleration(&self, t: f64) -> P2 {
        let p = &self.0;
        let second = |j: usize, k: usize| p[j + 2][k] - 2.0 * p[j + 1][k] + p[j][k];
        [0, 1].map(|k| 6.0 * ((1.0 - t) * second(0, k) + t * second(1, k)))
    }

    /// 進む向き。制御点が重なって微分が 0 の所は、すぐ内側の向き。
    fn tangent(&self, t: f64) -> P2 {
        let size = distance2(self.0[0], self.0[3]) + distance2(self.0[1], self.0[2]);
        let mut v = self.velocity(t);
        if norm2(v) < 1e-7 * size {
            v = self.velocity(if t < 0.5 { t + 1e-5 } else { t - 1e-5 });
        }
        let n = norm2(v).max(1e-300);
        [v[0] / n, v[1] / n]
    }

    fn bend(&self, t: f64) -> f64 {
        let v = self.velocity(t);
        match norm2(v) {
            n if n < 1e-9 => 0.0,
            n => cross2(v, self.acceleration(t)) / (n * n * n),
        }
    }

    fn curvature(&self, t: f64) -> f64 {
        self.bend(t.min(1.0)).abs()
    }

    /// 右へ `by` だけ離れた曲線を、両端の位置と速さで当てはめたもの。途中が離れすぎるか、折り返すなら `None`。
    fn beside(&self, by: f64) -> Option<Cubic> {
        let place = |t: f64| {
            let [x, y] = self.tangent(t);
            along2(self.point(t), [y, -x], by)
        };
        // 左へ曲がる所では、右へ離れるほど長くなる
        let stretch = |t: f64| 1.0 + by * self.bend(t);
        if (0..=8).any(|k| stretch(f64::from(k) / 8.0) < 1e-3) {
            return None;
        }
        let speed = |t: f64| self.velocity(t).map(|v| v * stretch(t) / 3.0);
        let (a, d) = (place(0.0), place(1.0));
        let out = Cubic([a, along2(a, speed(0.0), 1.0), along2(d, speed(1.0), -1.0), d]);
        let off = |t: f64| distance2(out.point(t), place(t));
        [0.2, 0.4, 0.5, 0.6, 0.8]
            .iter()
            .all(|&t| off(t) < TOLERANCE * 0.05)
            .then_some(out)
    }

    fn length(&self, from: f64, to: f64) -> f64 {
        gauss((from, to), |t| norm2(self.velocity(t)))
    }

    /// 座標ごとの、t のべきの係数。
    pub(super) fn powers(&self) -> [[f64; 4]; 2] {
        [0, 1].map(|k| {
            let [a, b, c, d] = self.0.map(|p| p[k]);
            [a, 3.0 * (b - a), 3.0 * (a - 2.0 * b + c), d - a + 3.0 * (b - c)]
        })
    }

    /// `from`〜`to` の間で p にいちばん近い t。
    fn closest(&self, p: P2, from: f64, to: f64) -> f64 {
        let (v, w) = (self.velocity(from), self.velocity(to));
        if dot2(v, w) < 0.5 * norm2(v) * norm2(w) && to - from > 1e-4 {
            // 向きが大きく変わる所では、近い所が 2 つあり得る
            let middle = (from + to) / 2.0;
            let halves = [(from, middle), (middle, to)].map(|(a, b)| self.closest(p, a, b));
            let [d, e] = halves.map(|t| distance2(self.point(t), p));
            return if d <= e { halves[0] } else { halves[1] };
        }
        // 近づく速さの符号が変わる所を、二分法で挟みながらニュートン法で詰める
        let pull = |t: f64| dot2(sub2(self.point(t), p), self.velocity(t));
        let (mut lo, mut hi) = (from, to);
        let (a, b) = (dot2(sub2(self.point(lo), p), v), dot2(sub2(self.point(hi), p), w));
        if a >= 0.0 && b >= 0.0 {
            return if a == 0.0 || distance2(self.point(lo), p) <= distance2(self.point(hi), p) {
                lo
            } else {
                hi
            };
        }
        if a <= 0.0 && b <= 0.0 {
            return if b == 0.0 || distance2(self.point(hi), p) <= distance2(self.point(lo), p) {
                hi
            } else {
                lo
            };
        }
        if a > 0.0 {
            // 間に山がある
            return if distance2(self.point(lo), p) < distance2(self.point(hi), p) {
                lo
            } else {
                hi
            };
        }
        // 両端での「引く力」を結ぶ直線から始める
        let mut t = lo + (hi - lo) * a / (a - b);
        for _ in 0..60 {
            let f = pull(t);
            if f > 0.0 {
                hi = t;
            } else {
                lo = t;
            }
            let v = self.velocity(t);
            let slope = dot2(v, v) + dot2(sub2(self.point(t), p), self.acceleration(t));
            let step = if slope > 0.0 { f / slope } else { f64::INFINITY };
            // ニュートン法の誤差は 1 回ごとに 2 乗になるので、動きが 1e-9 なら次はもう丸めの大きさ
            if step.abs() < 1e-9 {
                return (t - step).clamp(from, to);
            }
            let next = if t - step > lo && t - step < hi {
                t - step
            } else {
                (lo + hi) / 2.0
            };
            t = next;
        }
        t
    }

    fn part(&self, from: f64, to: f64) -> Cubic {
        let third = (to - from) / 3.0;
        let (a, d) = (self.point(from), self.point(to));
        let (v, w) = (self.velocity(from), self.velocity(to));
        Cubic([a, along2(a, v, third), along2(d, w, -third), d])
    }

    /// 囲む箱が触れ合うか。
    fn touches(&self, other: &Cubic) -> bool {
        (0..2).all(|k| {
            let range = |c: &Cubic| {
                c.0.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                    (a.min(p[k]), b.max(p[k]))
                })
            };
            let ((a, b), (c, d)) = (range(self), range(other));
            a <= d + TOLERANCE && c <= b + TOLERANCE
        })
    }

    /// 見当 (s, t) のそばの、2 本の触れ合う所。
    fn joins(&self, other: &Cubic, mut s: f64, mut t: f64) -> Option<(f64, f64)> {
        for _ in 0..12 {
            let d = sub2(other.point(t), self.point(s));
            let (v, w) = (self.velocity(s), other.velocity(t));
            let turn = cross2(v, w);
            if turn.abs() < 1e-6 * norm2(v) * norm2(w) {
                break; // 接している
            }
            let (ds, dt) = (cross2(d, w) / turn, cross2(d, v) / turn);
            (s, t) = ((s + ds).clamp(0.0, 1.0), (t + dt).clamp(0.0, 1.0));
            if ds.abs() + dt.abs() < 1e-14 {
                break;
            }
        }
        // 接する所は、互いにいちばん近い点へ寄せていく
        let mut gap = distance2(self.point(s), other.point(t));
        for _ in 0..40 {
            if gap < TOLERANCE * 1e-3 {
                break;
            }
            s = self.closest(other.point(t), (s - 0.05).max(0.0), (s + 0.05).min(1.0));
            t = other.closest(self.point(s), (t - 0.05).max(0.0), (t + 0.05).min(1.0));
            let next = distance2(self.point(s), other.point(t));
            if gap - next < TOLERANCE * 1e-4 {
                gap = next;
                break;
            }
            gap = next;
        }
        (gap < TOLERANCE).then_some((s, t))
    }
}

/// 向きの折れが、面を分けるほどではないか。
fn is_smooth(a: P2, b: P2) -> bool {
    cross2(a, b).abs() < 1e-5 && dot2(a, b) > 0.0
}

pub(super) fn square(c: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; 2 * c.len() - 1];
    for (i, a) in c.iter().enumerate() {
        c.iter().enumerate().for_each(|(j, b)| out[i + j] += a * b);
    }
    out
}

/// t = w + by と置いたときの、w の係数。
fn shifted(c: &[f64], by: f64) -> Vec<f64> {
    let mut out = vec![0.0; c.len()];
    for &k in c.iter().rev() {
        // out = out · (w + by) + k
        for i in (1..out.len()).rev() {
            out[i] = out[i] * by + out[i - 1];
        }
        out[0] = out[0] * by + k;
    }
    out
}
