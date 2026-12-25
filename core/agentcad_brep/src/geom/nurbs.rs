//! 一般の B スプラインの面。ほかのソフトから STEP で来る自由曲面は、みなこれになる。
//!
//! 曲面の表 [`Form`] は「縦の線」が平面の上にあることを求めるが、B スプラインの面の (s, t) の線は、平面に乗らない。そこで、
//! 向き `axis` を 1 つ決めて、それに直角な平面での切り口を縦の線とみなす（ロフトの面と同じ考え）。
//!
//! ```text
//!   u = axis の向きに測った高さ      切り口は、t が決まれば s が 1 つに決まる線になる
//!   v = t（に決まった数を掛けたもの）  （s の向きに進むと、いつも axis の向きに登るため）
//! ```
//!
//! だから、s か t のどちらかの向きが「どこでも同じほうへ登る」面だけを扱う。半周より大きく曲がり込む向きと、1 周する向きを
//! 両方持つ面（管をねじ曲げた形など）は、登る向きが決まらないので断る。

use std::f64::consts::TAU;
use std::ops::Range;
use std::sync::Arc;

use super::beside::beside;
use super::blocks::{around, blocks, sift};
use super::bspline::{Grid, Jet};
use super::curve::on_curve;
use super::fit::finely;
use super::foot::Foot;
use super::{span_of, Crossings, Curve, Form, Free, Plane, Surface};
use crate::error::{Error, Result};
use crate::math::*;

#[derive(Clone, Debug)]
pub struct Nurbs(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    /// s が登る向き、t が縦の線に沿う向き。どちらも 0〜1 に直してある
    grid: Grid,
    axis: P3,
    /// t の向きに 1 周して閉じているか
    closed: bool,
    /// t が 1 増えたときの v の幅
    scale: f64,
    /// t の向きの長さの平均
    length: f64,
    /// 網の点。[s の番号][t の番号]
    net: Vec<Vec<P3>>,
    ss: Vec<f64>,
    ts: Vec<f64>,
    /// s の区間ごとの、束ねた t の列を囲む箱と、箱の中の点の高さの範囲
    cells: Vec<Vec<(Bounds, P2)>>,
    /// 束ねた t の列ごとの、どの列も端から端までの間で通る高さの範囲
    inner: Vec<P2>,
    /// 網の目の中で、面が目をまっすぐ張った面から離れる長さの上限
    bulge: f64,
    /// 法線の向きに測った、2 階の微分の大きさの上限 [ss, tt, st]
    bends: P3,
    /// s が 1 増えたときの、高さの増え方の平均
    rise: f64,
    bounds: Bounds,
}

impl PartialEq for Nurbs {
    fn eq(&self, other: &Nurbs) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.grid == other.0.grid
    }
}

/// 0〜1 に直した節の列。
fn stretched(mut grid: Grid) -> Grid {
    for knots in &mut grid.knots {
        let (from, to) = knots.ends();
        knots.at.iter_mut().for_each(|k| *k = (*k - from) / (to - from));
    }
    grid
}

/// どの向きとも鋭角になる向き（あれば）と、いちばん開いた角の余弦。
fn common(directions: &[P3]) -> Option<(P3, f64)> {
    let mut axis = directions.iter().fold([0.0; 3], |sum, &d| add(sum, d));
    let mut best: Option<(P3, f64)> = None;
    for round in 0..200 {
        let size = norm(axis);
        if size < 1e-9 {
            return best;
        }
        axis = scale(axis, 1.0 / size);
        let worst = directions
            .iter()
            .min_by(|a, b| dot(**a, axis).total_cmp(&dot(**b, axis)))?;
        let least = dot(*worst, axis);
        if best.is_none_or(|b| least > b.1) {
            best = Some((axis, least));
        }
        // いちばん外れた向きへ、少しずつ寄せる
        axis = along(axis, *worst, 1.0 / (2.0 + f64::from(round)));
    }
    best
}

impl Nurbs {
    /// 法線は S_s × S_t の向き。
    pub fn new(grid: Grid) -> Result<Nurbs> {
        if grid.points.iter().any(|p| p[3] <= 0.0) {
            return Err(Error::Unsupported("重みが正でない B スプラインの面"));
        }
        let grid = stretched(grid);
        let own = climbing(&grid);
        if let Some((axis, _)) = own.filter(|c| c.1 > 0.7) {
            return Ok(Nurbs(Arc::new(Inner::new(grid, axis))));
        }
        // もう片方の向きも比べる。入れ替えると法線が裏返るので、t を逆にたどって戻す
        let turned = stretched(grid.turned().mirrored());
        let other = climbing(&turned);
        let least = |c: Option<(P3, f64)>| c.map_or(-1.0, |c| c.1);
        let (found, grid) = match least(other) > least(own) {
            true => (other, turned),
            false => (own, grid),
        };
        match found.filter(|c| c.1 > 0.05) {
            Some((axis, _)) => Ok(Nurbs(Arc::new(Inner::new(grid, axis)))),
            None => Err(Error::Unsupported("大きく曲がり込んだ B スプラインの面")),
        }
    }

    pub fn grid(&self) -> &Grid {
        &self.0.grid
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed
    }

    /// (s, t) の点。
    pub fn on(&self, [s, t]: P2) -> P3 {
        self.0.jet(s, t).at
    }

    /// 点の (s, t)。
    pub fn place(&self, p: P3) -> P2 {
        let j = self.0.nearest(p);
        [j.s, j.t]
    }

    /// s か t（`k` = 0 か 1）が一定の線。もう片方が 0 から 1 へ進む。
    pub fn thread(&self, k: usize, value: f64) -> Curve {
        Curve::Free(Box::new(Free::new(self.0.grid.thread(k, value))))
    }

    /// 弦の離れを `chord` 以下にするときの、辺の [u の幅, v の幅]。
    fn steps(&self, chord: f64) -> P2 {
        let [up, side, twist] = self.0.bends;
        let step = |bend: f64| (8.0 * chord / 3.0 / bend).sqrt();
        let (s, t) = (step(up).min(1.0), step(side).min(1.0));
        let over = (2.0 * twist * s * t / (8.0 * chord / 3.0)).sqrt().max(1.0);
        let kept = |step: f64| (step / over).clamp(1e-3, 1.0);
        [kept(s) * self.0.rise, kept(t) * self.0.scale]
    }

    /// 直線が通る (s, t)。面に沿って走る線では `None`。
    fn hits(&self, origin: P3, direction: P3) -> Option<Vec<P2>> {
        let inner = &self.0;
        let e = sideways(direction);
        let axes = [e, cross(direction, e)];
        let flat = |p: P3| axes.map(|a| dot(sub(p, origin), a));
        let rows: Vec<Vec<P2>> = inner
            .net
            .iter()
            .map(|row| row.iter().map(|&p| flat(p)).collect())
            .collect();
        let mut out: Vec<P2> = Vec::new();
        for (i, w) in rows.windows(2).enumerate() {
            for j in 0..inner.ts.len() - 1 {
                let corners = [w[0][j], w[0][j + 1], w[1][j], w[1][j + 1]];
                let misses = |k: usize| {
                    let of = |f: fn(f64, f64) -> f64| corners.iter().map(|c| c[k]).reduce(f).unwrap_or(0.0);
                    of(f64::min) > inner.bulge || of(f64::max) < -inner.bulge
                };
                if misses(0) || misses(1) {
                    continue;
                }
                let (s0, s1, t0, t1) = (inner.ss[i], inner.ss[i + 1], inner.ts[j], inner.ts[j + 1]);
                let (ds, dt) = (s1 - s0, t1 - t0);
                for [a, b] in [[0.5, 0.5], [0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
                    let start = [s0 + a * ds, t0 + b * dt];
                    let Some([s, t]) = inner.home_in(start, &flat, axes) else {
                        if a == 0.5 && self.runs_along(origin, direction, start, [ds, dt]) {
                            return None;
                        }
                        continue;
                    };
                    let inside =
                        s > s0 - 0.01 * ds && s < s1 + 0.01 * ds && t > t0 - 0.01 * dt && t < t1 + 0.01 * dt;
                    let p = inner.jet(s, t).at;
                    // ねじれた面のまっすぐな縁では、目の真ん中からでも、線の上の点に着いてしまう
                    let is_along = dot(self.normal(p), direction).abs() < 1e-9;
                    if inside && is_along && self.runs_along(origin, direction, [s, t], [ds, dt]) {
                        return None;
                    }
                    if inside && !out.iter().any(|&q| distance(self.on(q), p) < TOLERANCE) {
                        out.push([s, t]);
                    }
                }
            }
        }
        Some(out)
    }

    /// 直線が、`start` のある網の目の中で、ずっと面に乗っているか。
    fn runs_along(&self, origin: P3, direction: P3, [s, t]: P2, [ds, dt]: P2) -> bool {
        let middle = dot(sub(self.on([s, t]), origin), direction);
        let cell = distance(
            self.on([s - ds / 2.0, t - dt / 2.0]),
            self.on([s + ds / 2.0, t + dt / 2.0]),
        );
        [-0.3, 0.0, 0.2]
            .iter()
            .all(|w| self.height(along(origin, direction, middle + w * cell)).abs() < TOLERANCE)
    }
}

/// s が増える向きの単位ベクトルが、どこでも同じほうを向いていれば、その向き。
fn climbing(grid: &Grid) -> Option<(P3, f64)> {
    // もともと細かく分かれた面では、分ける数を減らす
    let [ss, ts] = [0, 1].map(|k| {
        let stops = grid.knots[k].stops();
        finely(&stops, (24 / (stops.len() - 1)).clamp(1, 4))
    });
    let slopes = ss
        .iter()
        .flat_map(|&s| ts.iter().map(move |&t| grid.at(s, t).slopes[0]));
    let slopes: Vec<P3> = slopes.collect();
    let longest = slopes.iter().map(|&d| norm(d)).fold(0.0, f64::max);
    // 1 点につぶれた縁では、向きが決まらない
    let kept = slopes.into_iter().filter(|&d| norm(d) > 1e-3 * longest);
    common(&kept.map(unit).collect::<Vec<_>>())
}

/// 切り口の折れ線の 1 本: 点までの離れ、番号、いちばん近い所の割合と s の見当。
struct Gap {
    off: f64,
    k: usize,
    w: f64,
    s: f64,
}

/// 切り口の上の、いちばん近い点。
#[derive(Clone, Copy, Debug)]
struct Spot {
    /// 端の先では、0〜1 の外
    s: f64,
    t: f64,
    jet: Jet,
}

impl Inner {
    fn new(grid: Grid, axis: P3) -> Inner {
        let [ss, ts] = [0, 1].map(|k| {
            let stops = grid.knots[k].stops();
            // もともと細かく分かれた面では、分ける数を減らす
            let many = grid.knots[k].degree == 1 || stops.len() > 48;
            let parts = (24 / (stops.len() - 1)).clamp(if many { 1 } else { 2 }, 8);
            finely(&stops, parts)
        });
        let net: Vec<Vec<P3>> = ss
            .iter()
            .map(|&s| ts.iter().map(|&t| grid.at(s, t).at).collect())
            .collect();
        let lengths = net
            .iter()
            .map(|row| row.windows(2).map(|w| distance(w[0], w[1])).sum::<f64>());
        let length = lengths.sum::<f64>() / net.len() as f64;
        let closed = ss.iter().all(|&s| {
            let (a, b) = (grid.at(s, 0.0), grid.at(s, 1.0));
            let is_same_way = |d: P3, e: P3| norm(cross(d, e)) <= 1e-5 * norm(d) * norm(e) + 1e-12;
            // 曲がり方の変わる所では、面がなめらかでも t の線は面の中で折れるので、法線で見る。つぶれた縁では、線の向きしか無い
            let [m, n] = [a, b].map(|j| cross(j.slopes[0], j.slopes[1]));
            let (d, e) = (a.slopes[1], b.slopes[1]);
            distance(a.at, b.at) < TOLERANCE
                && dot(d, e) >= 0.0
                && (is_same_way(d, e) || is_same_way(m, n) && dot(m, n) > 0.0)
        });
        let mut bounds = Bounds::EMPTY;
        // 重みが正なら、面は制御点を囲む箱の中にある
        grid.points
            .iter()
            .for_each(|&[x, y, z, w]| bounds.include([x / w, y / w, z / w]));
        bounds.lo = bounds.lo.map(|v| v - TOLERANCE);
        bounds.hi = bounds.hi.map(|v| v + TOLERANCE);
        // 2 階の微分を、網の目の真ん中で測る
        let (mut bulge, mut bends, mut rise) = (0.0f64, [0.0f64; 3], 0.0);
        for a in ss.windows(2) {
            for b in ts.windows(2) {
                let j = grid.at((a[0] + a[1]) / 2.0, (b[0] + b[1]) / 2.0);
                let n = cross(j.slopes[0], j.slopes[1]);
                let n = scale(n, 1.0 / norm(n).max(1e-300));
                let steps = [a[1] - a[0], b[1] - b[0]];
                let whole = j.bends.map(norm);
                let sum = whole[0] * steps[0].powi(2)
                    + whole[1] * steps[1].powi(2)
                    + 2.0 * whole[2] * steps[0] * steps[1];
                bulge = bulge.max(sum / 8.0);
                (0..3).for_each(|k| bends[k] = bends[k].max(dot(j.bends[k], n).abs()));
                rise += dot(j.slopes[0], axis) / ((ss.len() - 1) * (ts.len() - 1)) as f64;
            }
        }
        let columns = ts.len() - 1;
        let levels = |row: &[P3], lines: &Range<usize>| {
            let own = row[lines.start..=lines.end].iter().map(|&p| dot(p, axis));
            own.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], h| {
                [lo.min(h), hi.max(h)]
            })
        };
        let cell = |w: &[Vec<P3>]| {
            let of = |lines: Range<usize>| {
                let ([a, b], [c, d]) = (levels(&w[0], &lines), levels(&w[1], &lines));
                (around(&[&w[0], &w[1]], &lines), [a.min(c), b.max(d)])
            };
            blocks(columns).map(of).collect()
        };
        let cells = net.windows(2).map(cell).collect();
        let within = |lines: Range<usize>| {
            let [bottom, top] = [&net[0], &net[ss.len() - 1]].map(|row| levels(row, &lines));
            [bottom[1], top[0]]
        };
        let inner = blocks(columns).map(within).collect();
        // 平らに近い面でも、辺が面全体より長くならないように、わずかに曲がっているものとする
        let least = 1e-9 * distance(bounds.lo, bounds.hi);
        Inner {
            grid,
            axis,
            closed,
            scale: if closed { TAU } else { length },
            length,
            net,
            ss,
            ts,
            cells,
            inner,
            bulge: 1.5 * bulge + 1e-3 * TOLERANCE,
            bends: [bends[0].max(least), bends[1].max(least), bends[2]],
            rise,
            bounds,
        }
    }

    /// (s, t) の所。端の先は、端での向きのまま、まっすぐ続くものとする。
    fn jet(&self, s: f64, t: f64) -> Jet {
        let inner = [
            s.clamp(0.0, 1.0),
            if self.closed {
                t.rem_euclid(1.0)
            } else {
                t.clamp(0.0, 1.0)
            },
        ];
        let mut j = self.grid.at(inner[0], inner[1]);
        let over = [s - inner[0], if self.closed { 0.0 } else { t - inner[1] }];
        if over != [0.0; 2] {
            let [ds, dt] = j.slopes;
            let [ss, tt, twist] = j.bends;
            j.at = along(
                along(along(j.at, ds, over[0]), dt, over[1]),
                twist,
                over[0] * over[1],
            );
            j.slopes = [along(ds, twist, over[1]), along(dt, twist, over[0])];
            // 延ばした向きにはまっすぐで、もう片方の向きの曲がり方は、延ばすにつれて同じ調子で変わる
            let curl = |k: usize| {
                const STEP: f64 = 1e-4;
                let lo = (inner[k] - STEP).max(0.0);
                let mut ends = [inner, inner];
                (ends[0][k], ends[1][k]) = (lo, (inner[k] + STEP).min(1.0));
                let [a, b] = ends.map(|[s, t]| self.grid.at(s, t).bends[2]);
                scale(sub(b, a), 1.0 / (ends[1][k] - lo))
            };
            let bend = |k: usize, own: P3| match (over[k], over[1 - k]) {
                (0.0, far) => along(own, curl(k), far),
                _ => [0.0; 3],
            };
            j.bends = [bend(0, ss), bend(1, tt), twist];
        }
        j
    }

    fn level(&self, p: P3) -> f64 {
        dot(p, self.axis)
    }

    /// t の列の上で、高さが `h` になる s。`s` は見当。
    fn climb_to(&self, h: f64, mut s: f64, t: f64) -> (f64, Jet) {
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut j = self.jet(s, t);
        for _ in 0..40 {
            let off = self.level(j.at) - h;
            if off > 0.0 {
                hi = hi.min(s)
            } else {
                lo = lo.max(s)
            }
            let next = s - off / self.level(j.slopes[0]).max(1e-9 * self.rise);
            let next = if next > lo && next < hi || next == s {
                next
            } else {
                (lo + hi) / 2.0
            };
            let step = (next - s).abs();
            if !next.is_finite() {
                break;
            }
            s = next;
            j = self.jet(s, t);
            // 2 乗で収束するので、ここまで来れば残りは丸めの雑音
            if step < 1e-12 {
                break;
            }
        }
        (s, j)
    }

    /// 切り口の線の、t が 1 増えたときの進みと、その変わり方。
    fn along_slice(&self, j: &Jet) -> [P3; 2] {
        let [ds, dt] = j.slopes;
        // 1 点につぶれた縁では、登る速さが 0 になる
        let up = self.level(ds).max(1e-9 * self.rise);
        let pace = -self.level(dt) / up;
        let d = along(dt, ds, pace);
        let free = add(
            add(j.bends[1], scale(j.bends[2], 2.0 * pace)),
            scale(j.bends[0], pace * pace),
        );
        [d, along(free, ds, -self.level(free) / up)]
    }

    /// p の高さの切り口の上で、p にいちばん近い所。
    fn nearest(&self, p: P3) -> Spot {
        let h = self.level(p);
        let columns = self.ts.len();
        let rows = self.ss.len();
        // 列ごとの、高さ h の所の見当 (s, 点)
        let guess = |j: usize| {
            let height = |i: usize| self.level(self.net[i][j]);
            let (mut lo, mut hi) = (0, rows - 1);
            while hi - lo > 1 {
                let middle = (lo + hi) / 2;
                if height(middle) <= h {
                    lo = middle
                } else {
                    hi = middle
                }
            }
            let (a, b) = (height(lo), height(hi));
            // 1 点につぶれた縁の列は登らないので、見当が果てまで飛ばないようにする
            let w = ((h - a) / (b - a).max(1e-300)).clamp(-8.0, 9.0);
            let d = sub(self.net[hi][j], self.net[lo][j]);
            (
                self.ss[lo] + (self.ss[hi] - self.ss[lo]) * w,
                along(self.net[lo][j], d, w),
                w,
            )
        };
        // 折れ線から曲線までの離れの上限。端の先では、まっすぐ延ばした分だけ見当が粗くなる
        let slack_at = |loose: f64| 2.0 * self.bulge * (1.0 + loose * loose);
        // 束のどの列も、面の中で高さ h を通るなら、切り口は、その高さの箱のどれかの中にある
        let away = |(b, &[bottom, top]): (usize, &P2)| match (bottom..=top).contains(&h) {
            true => {
                let own = self.cells.iter().map(|row| &row[b]);
                let crossed = own.filter(|(_, [lo, hi])| (*lo..=*hi).contains(&h));
                let least = crossed.map(|(c, _)| c.away(p)).fold(f64::INFINITY, f64::min);
                least - slack_at(0.0)
            }
            false => 0.0,
        };
        let (mut gaps, mut most, mut loose): (Vec<Gap>, _, _) = (vec![], f64::INFINITY, 0.0f64);
        let look = |lines: Range<usize>| {
            let mut from = guess(lines.start);
            for k in lines {
                let to = guess(k + 1);
                for g in [&from, &to] {
                    loose = loose.max((g.2 - 1.0).max(-g.2));
                }
                let d = sub(to.1, from.1);
                let w = (dot(sub(p, from.1), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
                let off = distance(along(from.1, d, w), p);
                gaps.push(Gap {
                    off,
                    k,
                    w,
                    s: from.0 + (to.0 - from.0) * w,
                });
                most = most.min(off);
                from = to;
            }
            most + slack_at(loose)
        };
        sift(self.inner.iter().enumerate().map(away), columns - 1, look);
        let slack = slack_at(loose);
        gaps.sort_by(|a, b| a.off.total_cmp(&b.off).then(a.k.cmp(&b.k)));
        let mut best: Option<(f64, Spot)> = None;
        for &Gap { off, k, w, s } in &gaps {
            if best.is_some_and(|(d, _)| off - slack > d) {
                break;
            }
            let spot = self.closest(p, h, s, k, w);
            let d = distance(spot.jet.at, p);
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, spot));
            }
        }
        let spot = best.map(|b| b.1).unwrap_or(Spot {
            s: 0.0,
            t: 0.0,
            jet: self.jet(0.0, 0.0),
        });
        if self.closed || (spot.t > 0.0 && spot.t < 1.0) {
            return spot;
        }
        // 端の先
        let [d, _] = self.along_slice(&spot.jet);
        let over = dot(sub(p, spot.jet.at), d) / dot(d, d).max(1e-300);
        if (spot.t <= 0.0) != (over < 0.0) || over == 0.0 {
            return spot;
        }
        let t = spot.t + over;
        let (s, jet) = self.climb_to(h, spot.s, t);
        Spot { s, t, jet }
    }

    /// 点から面へ下ろした足。
    fn foot(&self, p: P3) -> Foot {
        let spot = self.nearest(p);
        let [ds, dt] = spot.jet.slopes;
        if norm(cross(ds, dt)) < 1e-9 * norm(ds) * self.length {
            // 1 点につぶれた縁の上では、少し中へ入った所の向き
            let [s, t] = [spot.s, spot.t].map(|v| v.clamp(1e-4, 1.0 - 1e-4));
            return Foot::seen(p, [spot.s, spot.t], spot.jet.at, self.jet(s, t));
        }
        Foot::below(p, [spot.s, spot.t], |[s, t]| self.jet(s, t))
    }

    /// t の k 番目の区間の中で、p にいちばん近い所。
    fn closest(&self, p: P3, h: f64, mut s: f64, k: usize, w: f64) -> Spot {
        let (mut lo, mut hi) = (self.ts[k], self.ts[k + 1]);
        let ends = (lo, hi);
        let mut t = lo + (hi - lo) * w;
        let mut jet;
        (s, jet) = self.climb_to(h, s, t);
        for _ in 0..50 {
            let [d, dd] = self.along_slice(&jet);
            let off = sub(jet.at, p);
            let f = dot(off, d);
            if f > 0.0 {
                hi = t
            } else {
                lo = t
            }
            let slope = dot(d, d) + dot(off, dd);
            let next = if slope > 0.0 {
                (t - f / slope).clamp(ends.0, ends.1)
            } else {
                (lo + hi) / 2.0
            };
            let next = if (lo..=hi).contains(&next) {
                next
            } else {
                (lo + hi) / 2.0
            };
            let step = (next - t).abs();
            t = next;
            (s, jet) = self.climb_to(h, s, t);
            if step < 1e-12 {
                break;
            }
        }
        Spot { s, t, jet }
    }

    /// `flat` で見て原点に来る (s, t) を、ニュートン法で探す。
    fn home_in(&self, [mut s, mut t]: P2, flat: &dyn Fn(P3) -> P2, axes: [P3; 2]) -> Option<P2> {
        for _ in 0..20 {
            let j = self.jet(s, t);
            let off = flat(j.at);
            let [up, side] = j.slopes.map(|d| axes.map(|a| dot(d, a)));
            let area = cross2(up, side);
            if area.abs() < 1e-9 * norm2(side) * norm2(up) {
                return None;
            }
            let (ds, dt) = (-cross2(off, side) / area, -cross2(up, off) / area);
            (s, t) = (s + ds, t + dt);
            if ds.abs() * norm2(up) + dt.abs() * norm2(side) < 1e-10 {
                return Some([s, t]);
            }
            if !(-1.0..=2.0).contains(&s) || !(-1.0..=2.0).contains(&t) {
                return None;
            }
        }
        None
    }
}

impl Form for Nurbs {
    fn height(&self, p: P3) -> f64 {
        self.near(p).0
    }

    fn normal(&self, p: P3) -> P3 {
        self.near(p).1
    }

    fn near(&self, p: P3) -> (f64, P3) {
        let foot = self.0.foot(p);
        (foot.height, foot.normal)
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        self.0.foot(p).swinging(d)
    }

    fn piece(&self, p: P3) -> usize {
        let foot = self.0.foot(p);
        let [s, t] = [0, 1].map(|k| self.0.grid.knots[k].stops());
        let [ds, dt] = foot.jet.slopes.map(|d| TOLERANCE / norm(d).max(TOLERANCE));
        let t_at = match self.0.closed {
            true => foot.at[1].rem_euclid(1.0),
            false => foot.at[1],
        };
        span_of(&s, foot.at[0], ds) * (t.len() + 1) + span_of(&t, t_at, dt)
    }

    fn overrun(&self, p: P3) -> f64 {
        let spot = self.0.nearest(p);
        let past = |x: f64, d: P3| (-x).max(x - 1.0).max(0.0) * norm(d);
        let [ds, dt] = spot.jet.slopes;
        // 1 周する向きに、終わりは無い
        past(spot.s, ds).max(if self.0.closed { 0.0 } else { past(spot.t, dt) })
    }

    fn rightward(&self, _: P3) -> P3 {
        self.0.axis
    }

    fn uv(&self, p: P3) -> P2 {
        [self.0.level(p), self.0.nearest(p).t * self.0.scale]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let t = v / self.0.scale;
        self.0.climb_to(u, 0.5, t).1.at
    }

    fn period(&self) -> Option<f64> {
        None
    }

    fn lap(&self) -> Option<f64> {
        self.0.closed.then_some(TAU)
    }

    fn around(&self, _: f64) -> f64 {
        1.0
    }

    fn climb(&self) -> f64 {
        self.0.length / self.0.scale
    }

    fn widest(&self, chord: f64, _: f64) -> f64 {
        self.steps(chord)[0]
    }

    fn tallest(&self, chord: f64) -> f64 {
        self.steps(chord)[1]
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        let &Curve::Line { origin, direction } = curve else {
            return on_curve(self, curve);
        };
        let t = |at: P2| dot(sub(self.on(at), origin), direction);
        self.hits(origin, direction).map_or(Crossings::Within, |hits| {
            Crossings::At(hits.into_iter().map(t).collect())
        })
    }

    /// 縦ではなく s の向きに、s = 0 の縁から足す（[`Form::sums_sideways`]）。
    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let t = v / self.0.scale;
        let (end, _) = self.0.climb_to(u, 0.5, t);
        let part = |s: f64| {
            let j = self.0.jet(s, t);
            dot(sub(j.at, from), cross(j.slopes[0], j.slopes[1]))
        };
        let stops = self.0.grid.knots[0].stops();
        let mut total = 0.0;
        for (i, w) in stops.windows(2).enumerate() {
            // 縁の先は、最後の区間に含める
            let to = if i + 2 == stops.len() || end < w[1] {
                end
            } else {
                w[1]
            };
            total += gauss((w[0], to), part);
            if end <= w[1] {
                break;
            }
        }
        total / self.0.scale
    }

    fn sums_sideways(&self) -> bool {
        true
    }

    fn creases(&self) -> [Vec<f64>; 2] {
        let stops = self.0.grid.knots[1].stops().into_iter();
        [vec![], stops.map(|t| t * self.0.scale).collect()]
    }

    fn climbing(&self, p: P3, d: P3) -> f64 {
        let [ds, dt] = self.0.nearest(p).jet.slopes;
        let n = cross(ds, dt);
        dot(cross(ds, d), n) / dot(n, n).max(1e-300) * self.0.scale
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 24;
        let inner = &self.0;
        // 箱に掛かる網の目の範囲
        let mut part: Option<[(f64, f64); 2]> = None;
        for (i, rows) in inner.net.windows(2).enumerate() {
            for j in 0..inner.ts.len() - 1 {
                let mut cell = Bounds::EMPTY;
                rows.iter()
                    .for_each(|r| r[j..j + 2].iter().for_each(|&p| cell.include(p)));
                if cell.away(center) > reach + inner.bulge {
                    continue;
                }
                let own = [(inner.ss[i], inner.ss[i + 1]), (inner.ts[j], inner.ts[j + 1])];
                part = Some(part.map_or(own, |known| {
                    [0, 1].map(|k| (known[k].0.min(own[k].0), known[k].1.max(own[k].1)))
                }));
            }
        }
        let Some(part) = part else { return vec![] };
        let threads = part.into_iter().enumerate().flat_map(|(k, (from, to))| {
            (0..=LINES).map(move |i| self.thread(k, from + (to - from) * i as f64 / LINES as f64))
        });
        threads.collect()
    }

    fn bounds(&self) -> Option<Bounds> {
        Some(self.0.bounds)
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let made = beside(&self.0.grid, self.0.closed, by)?;
        Ok(Some(Surface::Nurbs(Nurbs::new(made)?)))
    }

    fn describe(&self) -> String {
        let grid = &self.0.grid;
        let width = grid.width();
        format!("free surface of {} x {} points", grid.points.len() / width, width)
    }
}

/// 平らな B スプラインの面なら、その平面。
pub fn flat(grid: &Grid) -> Option<Plane> {
    let points: Vec<P3> = grid
        .points
        .iter()
        .map(|&[x, y, z, w]| [x / w, y / w, z / w])
        .collect();
    let (from, to) = (grid.knots[0].ends(), grid.knots[1].ends());
    let j = grid.at((from.0 + from.1) / 2.0, (to.0 + to.1) / 2.0);
    let [ds, dt] = j.slopes;
    let n = cross(ds, dt);
    if norm(n) < 1e-12 * norm(ds) * norm(dt) {
        return None;
    }
    let (x, z) = (unit(ds), unit(n));
    let plane = Plane(Frame::new(j.at, x, cross(z, x)));
    points
        .iter()
        .all(|&p| plane.height(p).abs() < 1e-2 * TOLERANCE)
        .then_some(plane)
}
