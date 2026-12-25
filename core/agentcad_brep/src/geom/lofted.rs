//! ロフトの側面。平行な断面の曲線を、高さで決まる割合（[`Across`]）で混ぜた面: `S(x, z) = Σ wᵢ(z)·Cᵢ(x)`。
//!
//! x は曲線に沿った位置（どの断面でも 0〜1）、z は断面に直角に測った高さ。断面の曲線は線・円弧・スプラインのどれでもよく、種類が違っても
//! そのまま混ざる。だから、四角から円へのロフトにも特別な扱いが要らない。
//!
//! 同じ高さの切り口は平面の曲線になる。そこで、u = z、v = −x の向きに測った長さとし、切り口を「縦の線」とみなす。縦の線を含む平面が
//! いつも断面に平行になり、「縦の線が縁を横切る所」が、縁と平面の交点として確かに求まる。

use std::f64::consts::TAU;
use std::ops::Range;
use std::sync::Arc;

use super::across::{Across, Level, Shares};
use super::blocks::{around, blocks, sift};
use super::bspline::{self, Grid};
use super::curve::on_curve;
use super::fit;
use super::foot::Foot;
use super::iso::Iso;
use super::section::Segment;
use super::strand::{self, even_pace, Strand};
use super::weave::{Jets, Weave};
use super::{span_of, Chain, Crossings, Curve, Form, Nurbs, Surface};
use crate::error::Result;
use crate::math::*;

/// 高さ z での切り口。
enum Cut {
    /// [`Weave`] で引く
    Woven(Level),
    /// 断面を、その場で混ぜる
    Mixed(Level, Shares),
}

/// 切り口の上の、いちばん近い点。
#[derive(Clone, Copy, Debug)]
struct Spot {
    /// 端の先では、0〜1 の外
    x: f64,
    jets: Jets,
}

/// 断面は frame の xy 平面に平行。法線は、断面の曲線の進む向きの右。
#[derive(Clone, Debug)]
pub struct Lofted(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    frame: Frame,
    strands: Vec<Strand>,
    across: Arc<Across>,
    /// どれかの断面でベジェが切り替わる位置（増える順）
    joints: Vec<f64>,
    /// 先に混ぜておいた式。円弧の断面があれば多項式にならないので、無い
    weave: Option<Weave>,
    /// 区間ごとの、割合の大きさの合計の上限
    totals: Vec<f64>,
    /// どの断面も、1 周して閉じているか
    closed: bool,
    /// x が 1 増えたときの v の幅
    scale: f64,
    /// 断面の曲線の長さの平均
    length: f64,
    /// x を等分した所での、断面ごとの点
    table: Vec<Vec<P2>>,
    /// x の区間ごとの、弦と断面の曲線の離れの上限（断面の中でいちばん大きいもの）
    sags: Vec<f64>,
    /// 高さごとの、x を等分した所の点
    net: Vec<(f64, Vec<P3>)>,
    /// `net` を断面の座標で見たものと、次の高さとの間をまっすぐ結んだときの離れの上限
    rows: Vec<(Vec<P2>, f64)>,
    /// 高さの区間ごとの、束ねた列を囲む箱（断面の座標）と、束の中の `sags` の最大
    cells: Vec<Vec<(Bounds, f64)>>,
    /// 網の目の中で、面が網の点の囲む箱から出る長さの上限
    bulge: f64,
    /// 法線の向きに測った、2 階の微分の大きさの上限 [zz, xx, zx]
    bends: P3,
    bounds: Bounds,
}

impl PartialEq for Lofted {
    fn eq(&self, other: &Lofted) -> bool {
        let (a, b) = (&self.0, &other.0);
        Arc::ptr_eq(a, b) || a.frame == b.frame && a.strands == b.strands && a.across == b.across
    }
}

impl Lofted {
    /// `segments` は断面ごとの曲線（frame の座標）。
    pub fn new(frame: Frame, segments: &[&Segment], across: Arc<Across>) -> Lofted {
        let strands = segments.iter().map(|s| Strand::of(s)).collect();
        let closed = segments.iter().all(|s| s.is_ring());
        Lofted::woven(frame, strands, closed, across)
    }

    /// 2 つの高さの曲線を、同じ番号・同じ割合の点どうしでまっすぐ結んだ面。
    pub fn ruled(frame: Frame, chains: &[Chain; 2], levels: P2) -> Lofted {
        let starts = even_pace(&chains[0]);
        let strand = |c: &Chain| Strand::Smooth {
            starts: starts.clone(),
            points: c.points().to_vec(),
        };
        let across = Arc::new(Across::new(&levels, &[1.0]));
        let closed = chains.iter().all(Chain::is_closed);
        Lofted::woven(frame, chains.iter().map(strand).collect(), closed, across)
    }

    fn woven(frame: Frame, strands: Vec<Strand>, closed: bool, across: Arc<Across>) -> Lofted {
        // もともと細かく分かれた断面では、分ける数を減らす
        let pieces = strands.iter().map(Strand::pieces).max().unwrap_or(1);
        let columns = (pieces * (192 / pieces).clamp(1, 6)).max(8);
        let xs = || (0..=columns).map(|k| k as f64 / columns as f64);
        let table: Vec<Vec<P2>> = strands
            .iter()
            .map(|s| xs().map(|x| s.at(x)[0]).collect())
            .collect();
        let cell = 1.0 / columns as f64;
        let sag = |k: usize| {
            let bend = |s: &Strand| {
                let on = |w: f64| norm2(s.at((k as f64 + w) * cell)[2]);
                [0.02, 0.35, 0.65, 0.98].map(on).into_iter().fold(0.0, f64::max)
            };
            strands.iter().map(bend).fold(0.0, f64::max) * cell * cell / 8.0 * 1.2
        };
        let lengths = table
            .iter()
            .map(|t| t.windows(2).map(|w| distance2(w[0], w[1])).sum::<f64>());
        let mean = lengths.sum::<f64>() / strands.len() as f64;
        let starts = |s: &Strand| match s {
            Strand::Smooth { starts, .. } => starts.clone(),
            _ => vec![],
        };
        let mut joints: Vec<f64> = strands.iter().flat_map(starts).collect();
        joints.sort_by(f64::total_cmp);
        joints.dedup_by(|b, a| *b - *a < 1e-12);
        let is_round = |s: &Strand| matches!(s, Strand::Arc { .. });
        let weave = (!strands.iter().any(is_round)).then(|| {
            let curves: Vec<_> = strands.iter().map(|s| move |x| s.at(x)[0]).collect();
            let columns = if joints.is_empty() {
                vec![0.0, 1.0]
            } else {
                joints.clone()
            };
            Weave::new(&across, &curves, columns)
        });
        let total = |w: &[f64]| {
            let on = |k: u32| {
                let shares = across.at(w[0] + (w[1] - w[0]) * f64::from(k) / 16.0);
                shares.iter().map(|w| w.0.abs()).sum()
            };
            1.05 * (0..=16).map(on).fold(1.0, f64::max)
        };
        let mut inner = Inner {
            frame,
            totals: across.levels().windows(2).map(total).collect(),
            joints,
            weave,
            across,
            closed,
            scale: if closed { TAU } else { mean },
            length: mean,
            sags: (0..columns).map(sag).collect(),
            strands,
            table,
            net: vec![],
            rows: vec![],
            cells: vec![],
            bulge: 0.0,
            bends: [0.0; 3],
            bounds: Bounds::EMPTY,
        };
        inner.spread();
        Lofted(Arc::new(inner))
    }

    /// 高さ z、位置 x の点。
    pub fn on(&self, x: f64, z: f64) -> P3 {
        let jets = self.0.jets(x, &self.0.cut(z));
        self.0.frame.point(jets.at, z)
    }

    /// 点の x と、x が一定の線に沿って z が 1 増えたときの進み、z が一定の線に沿って x が 1 増えたときの進み。
    pub fn slopes(&self, x: f64, z: f64) -> [P3; 2] {
        self.0.jet([z, x]).slopes
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed
    }

    /// 同じ面の B スプライン。s は断面をまたぐ向き、t は断面の曲線に沿った向き。円弧の断面が無ければ、形は少しも変わらない。
    ///
    /// 1 周する面では、`from` の位置（0〜1）を t の始まりにする。
    pub fn grid(&self, from: f64) -> Result<Grid> {
        let inner = &self.0;
        let starts = inner.across.even_starts();
        let from = if inner.closed { from.rem_euclid(1.0) } else { 0.0 };
        let around = [0.0, 1.0]
            .into_iter()
            .flat_map(|k| self.joints().map(move |x| x + k));
        let mut xs: Vec<f64> = around.chain([from, 1.0, from + 1.0]).collect();
        xs.retain(|x| (from..=from + 1.0).contains(x));
        xs.sort_by(f64::total_cmp);
        xs.dedup_by(|b, a| *b - *a < 1e-9);
        let whole = |x: f64, by: f64| if by > 1.0 { x - 1.0 } else { x };
        // `inside` の側の区間の式で見た、s = `at` の高さ
        let level = |at: f64, inside: f64| {
            let next = starts.partition_point(|&a| a <= inside);
            let span = next.clamp(1, starts.len() - 1) - 1;
            let width = starts[span + 1] - starts[span];
            let (z, level) = inner.across.within(span, (at - starts[span]) / width);
            (z, level, width)
        };
        let corner = |[at, x]: P2, [inside, beside]: P2| {
            let (z, level, width) = level(at, inside);
            let shares = inner.across.shares(&level);
            let (x, beside) = (whole(x, beside), whole(beside, beside));
            let own = inner.jets(x, &Cut::Mixed(level, shares.clone()));
            let beside = inner.jets(beside, &Cut::Mixed(level, shares));
            let pace = level.rise / width;
            let rise = add(inner.lifted(own.rise), inner.frame.z);
            [
                inner.frame.point(own.at, z),
                scale(rise, pace),
                inner.lifted(beside.along),
                scale(inner.lifted(beside.twist), pace),
            ]
        };
        // 面からの離れでは足りない。1 周する断面が 1 点につぶれた写しも、面の上にはある
        let off = |[s, t]: P2, p: P3| distance(self.on(whole(t, t), level(s, s).0), p);
        fit::grid(starts.clone(), xs, corner, off)
    }

    /// 点の (x, z)。
    pub fn place(&self, p: P3) -> P2 {
        let [x, y, z] = self.0.frame.local(p);
        [self.0.nearest([x, y], z).x, z]
    }

    /// 最初と最後の断面の高さ。
    pub fn ends(&self) -> [f64; 2] {
        self.0.across.ends()
    }

    /// 網の横の線の高さ。
    pub fn levels(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.net.iter().map(|row| row.0)
    }

    /// 網の縦の線の数。
    pub fn columns(&self) -> usize {
        self.0.sags.len()
    }

    /// どれかの断面でベジェが切り替わる位置（増える順）。
    pub fn joints(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.joints.iter().copied()
    }

    /// 高さ z の切り口。線どうし・同じ角度の円弧どうしなら、直線・円で答える。
    pub fn slice(&self, z: f64) -> Curve {
        let shares = self.0.across.at(z);
        let mixed = |f: &dyn Fn(&Strand) -> f64| -> f64 {
            self.0.strands.iter().zip(&shares).map(|(s, w)| f(s) * w.0).sum()
        };
        let frame = &self.0.frame;
        if self.0.strands.iter().all(|s| matches!(s, Strand::Line { .. })) {
            let [a, b] = [0.0, 1.0].map(|x| self.on(x, z));
            return Curve::Line {
                origin: a,
                direction: unit(sub(b, a)),
            };
        }
        let turn = |s: &Strand| match *s {
            Strand::Arc { start, sweep, .. } => Some([start, sweep]),
            _ => None,
        };
        let first = turn(&self.0.strands[0]);
        let is_round = first.is_some_and(|[a, b]| {
            let same = |t: P2| (t[0] - a).abs() + (t[1] - b).abs() < 1e-12;
            self.0.strands.iter().all(|s| turn(s).is_some_and(same))
        });
        if is_round {
            let part = |k: usize| {
                mixed(&|s| match *s {
                    Strand::Arc { center, radius, .. } => [center[0], center[1], radius][k],
                    _ => 0.0,
                })
            };
            return Curve::circle(&frame.moved_to(frame.point([part(0), part(1)], z)), part(2));
        }
        Curve::Iso(Box::new(Iso::level(self.clone(), z)))
    }

    /// 位置 x を通って断面をまたぐ線。まっすぐなら直線で答える。2 つ目の値は、最初の断面から最後の断面までの範囲。
    pub fn rail(&self, x: f64) -> (Curve, (f64, f64)) {
        let [low, high] = self.ends();
        let (a, b) = (self.on(x, low), self.on(x, high));
        let length = distance(a, b);
        let direction = scale(sub(b, a), 1.0 / length);
        let is_straight = self.levels().all(|z| {
            let d = sub(self.on(x, z), a);
            norm(along(d, direction, -dot(d, direction))) < 1e-3 * TOLERANCE
        });
        match is_straight {
            true => (Curve::Line { origin: a, direction }, (0.0, length)),
            false => (Curve::Iso(Box::new(Iso::rail(self.clone(), x))), (0.0, TAU)),
        }
    }

    /// 断面の座標での、点の位置。
    pub fn flat(&self, p: P3) -> P2 {
        let [x, y, _] = self.0.frame.local(p);
        [x, y]
    }

    /// 切り口が自分と交わらずに続くかを見るための、高さごとの折れ線。
    pub fn outlines(&self) -> impl Iterator<Item = &[P3]> {
        self.0.net.iter().map(|row| row.1.as_slice())
    }

    /// 箱 (`center`, `reach`) に掛かる網の目の、(x の範囲, z の範囲)。
    fn part_in(&self, center: P3, reach: f64) -> Option<[(f64, f64); 2]> {
        let mut out: Option<[(f64, f64); 2]> = None;
        let columns = self.columns() as f64;
        for rows in self.0.net.windows(2) {
            for k in 0..self.columns() {
                let mut cell = Bounds::EMPTY;
                rows.iter()
                    .for_each(|r| r.1[k..k + 2].iter().for_each(|&p| cell.include(p)));
                if cell.away(center) > reach + self.0.bulge {
                    continue;
                }
                let own = [
                    (k as f64 / columns, (k + 1) as f64 / columns),
                    (rows[0].0, rows[1].0),
                ];
                out = Some(match out {
                    Some(known) => [0, 1].map(|i| (known[i].0.min(own[i].0), known[i].1.max(own[i].1))),
                    None => own,
                });
            }
        }
        out
    }

    /// 直線が通る (x, z)。面に沿って走る線では `None`。
    fn hits(&self, origin: P3, direction: P3) -> Option<Vec<P2>> {
        let inner = &self.0;
        let e = sideways(direction);
        let f = cross(direction, e);
        // 線の向きから見た平面で、線は原点の 1 点になる
        let flat = |p: P3| {
            let d = sub(p, origin);
            [dot(d, e), dot(d, f)]
        };
        let rows: Vec<(f64, Vec<P2>)> = inner
            .net
            .iter()
            .map(|(z, row)| (*z, row.iter().map(|&p| flat(p)).collect()))
            .collect();
        let columns = self.columns() as f64;
        let mut out: Vec<P2> = Vec::new();
        for w in rows.windows(2) {
            for k in 0..self.columns() {
                let corners = [w[0].1[k], w[0].1[k + 1], w[1].1[k], w[1].1[k + 1]];
                let misses = |i: usize| {
                    let of = |f: fn(f64, f64) -> f64| corners.iter().map(|c| c[i]).reduce(f).unwrap_or(0.0);
                    of(f64::min) > inner.bulge || of(f64::max) < -inner.bulge
                };
                if misses(0) || misses(1) {
                    continue;
                }
                let (x0, dx, z0, dz) = (k as f64 / columns, 1.0 / columns, w[0].0, w[1].0 - w[0].0);
                // 線が面をかすめると、1 つの目の中で 2 回通ることがある
                for [s, t] in [[0.5, 0.5], [0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
                    let start = [x0 + s * dx, z0 + t * dz];
                    let Some([x, z]) = self.home_in(start, &flat, [e, f]) else {
                        if s == 0.5 && self.runs_along(origin, direction, start, [dx, dz]) {
                            return None;
                        }
                        continue;
                    };
                    let inside = (x - x0 + 0.01 * dx) * (x0 + 1.01 * dx - x) >= 0.0
                        && (z - z0 + 0.01 * dz) * (z0 + 1.01 * dz - z) >= 0.0;
                    let p = self.on(x, z);
                    // ねじれた面のまっすぐな縁では、目の真ん中からでも、線の上の点に着いてしまう
                    let is_along = dot(self.normal(p), direction).abs() < 1e-9;
                    if inside && is_along && self.runs_along(origin, direction, [x, z], [dx, dz]) {
                        return None;
                    }
                    if inside && !out.iter().any(|&[a, b]| distance(self.on(a, b), p) < TOLERANCE) {
                        out.push([x, z]);
                    }
                }
            }
        }
        Some(out)
    }

    /// 直線が、`start` のある網の目の中で、ずっと面に乗っているか。
    fn runs_along(&self, origin: P3, direction: P3, [x, z]: P2, [dx, dz]: P2) -> bool {
        let middle = dot(sub(self.on(x, z), origin), direction);
        let cell = distance(
            self.on(x - dx / 2.0, z - dz / 2.0),
            self.on(x + dx / 2.0, z + dz / 2.0),
        );
        [-0.3, 0.0, 0.2]
            .iter()
            .all(|w| self.height(along(origin, direction, middle + w * cell)).abs() < TOLERANCE)
    }

    /// `flat` で見て原点に来る (x, z) を、ニュートン法で探す。
    fn home_in(&self, [mut x, mut z]: P2, flat: &dyn Fn(P3) -> P2, axes: [P3; 2]) -> Option<P2> {
        for _ in 0..20 {
            let off = flat(self.on(x, z));
            let [up, side] = self.slopes(x, z).map(|d| axes.map(|a| dot(d, a)));
            let area = cross2(side, up);
            if area.abs() < 1e-9 * norm2(side) * norm2(up) {
                return None;
            }
            let (dx, dz) = (-cross2(off, up) / area, -cross2(side, off) / area);
            (x, z) = (x + dx, z + dz);
            if dx.abs() * norm2(side) + dz.abs() * norm2(up) < 1e-10 {
                return Some([x, z]);
            }
            if !(-1.0..=2.0).contains(&x) {
                return None;
            }
        }
        None
    }
}

impl Inner {
    fn lifted(&self, [x, y]: P2) -> P3 {
        add(scale(self.frame.x, x), scale(self.frame.y, y))
    }

    /// 網・曲がり方・箱を求める。
    fn spread(&mut self) {
        /// 高さの区間 1 つを分ける数
        const PARTS: usize = 4;
        let levels = self.across.levels().to_vec();
        let straight = self.strands.len() == 2;
        let parts = if straight { 2 } else { PARTS };
        let mut zs: Vec<f64> = Vec::new();
        for w in levels.windows(2) {
            zs.extend((0..parts).map(|k| w[0] + (w[1] - w[0]) * k as f64 / parts as f64));
        }
        zs.extend(levels.last());
        let columns = self.sags.len();
        for &z in &zs {
            let shares = self.across.at(z);
            let flat = |k: usize| self.mixed(&shares, |i| self.table[i][k]);
            let own: Vec<P2> = (0..=columns).map(flat).collect();
            let row: Vec<P3> = own.iter().map(|&p| self.frame.point(p, z)).collect();
            self.rows.push((own, 0.0));
            row.iter().for_each(|&p| self.bounds.include(p));
            self.net.push((z, row));
        }
        // 2 階の微分を、網の目の真ん中で測る
        let mut full = [0.0f64; 3];
        for (row, w) in zs.windows(2).enumerate() {
            let mut lift = 0.0f64;
            let cut = self.cut((w[0] + w[1]) / 2.0);
            for k in 0..columns {
                let jets = self.jets((k as f64 + 0.5) / columns as f64, &cut);
                lift = lift.max(norm2(jets.lift));
                let n = facing(jets.along, jets.rise);
                for (i, d) in [jets.lift, jets.bend, jets.twist].into_iter().enumerate() {
                    full[i] = full[i].max(norm2(d));
                    self.bends[i] = self.bends[i].max((d[0] * n[0] + d[1] * n[1]).abs());
                }
            }
            // 測るのは目の真ん中だけなので、余裕を見る
            self.rows[row].1 = 2.0 * lift * (w[1] - w[0]).powi(2) / 8.0;
        }
        let flat: Vec<Vec<P3>> = self
            .rows
            .iter()
            .map(|r| r.0.iter().map(|&[x, y]| [x, y, 0.0]).collect())
            .collect();
        let cell = |w: &[Vec<P3>]| {
            let of = |lines: Range<usize>| {
                let sag = self.sags[lines.clone()].iter().copied().fold(0.0, f64::max);
                (around(&[&w[0], &w[1]], &lines), sag)
            };
            blocks(columns).map(of).collect()
        };
        self.cells = flat.windows(2).map(cell).collect();
        let tallest = zs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        let wide = 1.0 / columns as f64;
        let sum = full[0] * tallest * tallest + full[1] * wide * wide + 2.0 * full[2] * tallest * wide;
        self.bulge = 1.3 * sum / 8.0 + 1e-3 * TOLERANCE;
        let margin = [self.bulge + TOLERANCE; 3];
        self.bounds.lo = sub(self.bounds.lo, margin);
        self.bounds.hi = add(self.bounds.hi, margin);
        // 平らに近い面でも、辺が面全体より長くならないように、わずかに曲がっているものとする
        let height = levels[levels.len() - 1] - levels[0];
        let least = 1e-9 * self.length.max(height);
        self.bends[0] = self.bends[0].max(least / (height * height));
        self.bends[1] = self.bends[1].max(least);
    }

    fn mixed(&self, shares: &Shares, at: impl Fn(usize) -> P2) -> P2 {
        let parts = shares.iter().enumerate();
        parts.fold([0.0; 2], |sum, (i, w)| along2(sum, at(i), w.0))
    }

    fn cut(&self, z: f64) -> Cut {
        let level = self.across.level(z);
        match self.weave {
            Some(_) => Cut::Woven(level),
            None => Cut::Mixed(level, self.across.shares(&level)),
        }
    }

    /// 切り口の x の点。端の先は、端での向きのまま直線で続くものとする。
    fn jets(&self, x: f64, cut: &Cut) -> Jets {
        if self.closed {
            return self.inside(x.rem_euclid(1.0), cut);
        }
        let inner = x.clamp(0.0, 1.0);
        let (own, over) = (self.inside(inner, cut), x - inner);
        if over == 0.0 {
            return own;
        }
        Jets {
            at: along2(own.at, own.along, over),
            bend: [0.0; 2],
            rise: along2(own.rise, own.twist, over),
            lift: along2(own.lift, own.curl, over),
            ..own
        }
    }

    /// 切り口の x（0〜1）の点。
    fn inside(&self, x: f64, cut: &Cut) -> Jets {
        if let (Some(weave), Cut::Woven(level)) = (&self.weave, cut) {
            return weave.jets(x, level);
        }
        let mut out = Jets::default();
        let (Cut::Woven(level) | Cut::Mixed(level, _)) = cut;
        let shares = match cut {
            Cut::Mixed(_, shares) => shares,
            Cut::Woven(_) => &self.across.shares(level),
        };
        for (strand, &(w, d, dd)) in self.strands.iter().zip(shares) {
            let [at, along, bend] = strand.at(x);
            for (sum, part, by) in [
                (&mut out.at, at, w),
                (&mut out.along, along, w),
                (&mut out.bend, bend, w),
                (&mut out.rise, at, d),
                (&mut out.twist, along, d),
                (&mut out.lift, at, dd),
                (&mut out.curl, along, dd),
            ] {
                *sum = along2(*sum, part, by);
            }
        }
        out
    }

    /// (z, x) の所の、空間での位置と微分。
    fn jet(&self, [z, x]: P2) -> bspline::Jet {
        self.raised(z, &self.jets(x, &self.cut(z)))
    }

    fn raised(&self, z: f64, jets: &Jets) -> bspline::Jet {
        bspline::Jet {
            at: self.frame.point(jets.at, z),
            slopes: [add(self.lifted(jets.rise), self.frame.z), self.lifted(jets.along)],
            bends: [jets.lift, jets.bend, jets.twist].map(|d| self.lifted(d)),
        }
    }

    fn spot(&self, x: f64, cut: &Cut) -> Spot {
        Spot {
            x,
            jets: self.jets(x, cut),
        }
    }

    /// 点から面へ下ろした足。
    fn foot(&self, p: P3) -> Foot {
        let [x, y, z] = self.frame.local(p);
        Foot::below(p, [z, self.nearest([x, y], z).x], |at| self.jet(at))
    }

    /// 高さ z の切り口の上で、p にいちばん近い所。
    fn nearest(&self, p: P2, z: f64) -> Spot {
        let cut = &self.cut(z);
        let (Cut::Woven(level) | Cut::Mixed(level, _)) = cut;
        let columns = self.sags.len();
        // 端の先では、割合が中より大きくなる
        let total = match level.over == 0.0 {
            true => self.totals[level.span],
            false => self.across.shares(level).iter().map(|w| w.0.abs()).sum(),
        };
        // 断面を全部混ぜると重いので、当たりを付けるのは、すぐ下と上の網の線を混ぜた折れ線で足りる
        let row = self
            .net
            .partition_point(|r| r.0 <= z)
            .clamp(1, self.net.len() - 1)
            - 1;
        let s = (z - self.net[row].0) / (self.net[row + 1].0 - self.net[row].0);
        let ((below, drift), (above, _)) = (&self.rows[row], &self.rows[row + 1]);
        let is_between = (0.0..=1.0).contains(&s);
        let drift = if is_between { *drift } else { 0.0 };
        let point = |k: usize| match is_between {
            true => along2(below[k], sub2(above[k], below[k]), s),
            false => self.jets(k as f64 / columns as f64, cut).at,
        };
        // 弦までの距離から、曲線までの距離の下限と上限が分かる。いちばん近くなり得る区間だけを詳しく見る
        let mut gaps: Vec<(usize, f64, f64, f64)> = Vec::new();
        let mut most = f64::INFINITY;
        let look = |lines: Range<usize>| {
            let mut a = point(lines.start);
            for k in lines {
                let b = point(k + 1);
                let d = sub2(b, a);
                let s = (dot2(sub2(p, a), d) / dot2(d, d).max(1e-300)).clamp(0.0, 1.0);
                let (off, sag) = (distance2(along2(a, d, s), p), self.sags[k] * total + drift);
                gaps.push((k, off, sag, s));
                most = most.min(off + sag);
                a = b;
            }
            most
        };
        // 端の先では、切り口が箱から出ていく
        let away = |(cell, sag): &(Bounds, f64)| match is_between {
            true => cell.away([p[0], p[1], 0.0]) - sag * total - drift,
            false => 0.0,
        };
        sift(self.cells[row].iter().map(away), columns, look);
        // 同じ近さの所が 2 つあるときの答えが、見た順によらないように
        gaps.sort_unstable_by_key(|g| g.0);
        let mut best = (f64::INFINITY, 0.0);
        for &(k, off, sag, s) in &gaps {
            if off - sag > most.min(best.0) + 1e-12 {
                continue;
            }
            let x = self.closest(p, cut, k, s);
            let d = distance2(self.jets(x, cut).at, p);
            if d < best.0 {
                best = (d, x);
            }
        }
        let x = best.1;
        let spot = self.spot(x, cut);
        if self.closed || (x > 0.0 && x < 1.0) {
            return spot;
        }
        let (at, d) = (spot.jets.at, spot.jets.along);
        let over = dot2(sub2(p, at), d) / dot2(d, d).max(1e-300);
        match (x == 0.0) == (over < 0.0) {
            true => self.spot(x + over, cut),
            false => spot,
        }
    }

    /// k 番目の区間の中で、p にいちばん近い x。`s` は見当。
    fn closest(&self, p: P2, cut: &Cut, k: usize, s: f64) -> f64 {
        let columns = self.sags.len() as f64;
        let (mut lo, mut hi) = (k as f64 / columns, (k + 1) as f64 / columns);
        let ends = (lo, hi);
        let mut x = lo + (hi - lo) * s;
        for _ in 0..50 {
            let Jets {
                at,
                along: d,
                bend: dd,
                ..
            } = self.jets(x, cut);
            let off = sub2(at, p);
            let f = dot2(off, d);
            if f > 0.0 {
                hi = x;
            } else {
                lo = x;
            }
            let slope = dot2(d, d) + dot2(off, dd);
            let next = x - f / slope;
            let next = match slope > 0.0 {
                true => next.clamp(ends.0, ends.1),
                false => (lo + hi) / 2.0,
            };
            let next = if (lo..=hi).contains(&next) {
                next
            } else {
                (lo + hi) / 2.0
            };
            let step = (next - x).abs();
            x = next;
            if step < 1e-15 {
                break;
            }
        }
        x
    }
}

/// 切り口の進む向き `along` と、高さについての変わり方 `rise` から、面の単位法線（frame の座標）。
fn facing(along: P2, rise: P2) -> P3 {
    let n = [along[1], -along[0], cross2(along, rise)];
    let size = norm(n);
    n.map(|v| v / size.max(1e-300))
}

impl Form for Lofted {
    fn height(&self, p: P3) -> f64 {
        self.near(p).0
    }

    fn normal(&self, p: P3) -> P3 {
        self.near(p).1
    }

    fn near(&self, p: P3) -> (f64, P3) {
        // 法線は、断面の曲線の進む向きの右。(断面をまたぐ向き) × (断面に沿う向き) の逆になる
        let foot = self.0.foot(p);
        (-foot.height, scale(foot.normal, -1.0))
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        scale(self.0.foot(p).swinging(d), -1.0)
    }

    fn piece(&self, p: P3) -> usize {
        let [z, x] = self.0.foot(p).at;
        let x = match self.0.closed {
            true => x.rem_euclid(1.0),
            false => x,
        };
        let across = span_of(self.0.across.levels(), z, TOLERANCE);
        let slack = TOLERANCE / self.0.length;
        let ends = [0.0, 1.0];
        let joints = if self.0.joints.is_empty() {
            &ends[..]
        } else {
            &self.0.joints
        };
        across * (joints.len() + 1) + span_of(joints, x, slack)
    }

    fn overrun(&self, p: P3) -> f64 {
        let z = self.0.frame.local(p)[2];
        let [low, high] = self.ends();
        (low - z).max(z - high).max(0.0)
    }

    fn rightward(&self, _: P3) -> P3 {
        self.0.frame.z
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, z] = self.place(p);
        [z, -x * self.0.scale]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        self.on(-v / self.0.scale, u)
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
        let t = |[x, z]: P2| dot(sub(self.on(x, z), origin), direction);
        self.hits(origin, direction).map_or(Crossings::Within, |hits| {
            Crossings::At(hits.into_iter().map(t).collect())
        })
    }

    /// 縦ではなく横に、最初の断面から足す（[`Form::sums_sideways`]）。
    fn below(&self, from: P3, [z, v]: P2) -> f64 {
        let inner = &self.0;
        let x = -v / inner.scale;
        let x = if inner.closed {
            x.rem_euclid(1.0)
        } else {
            x.clamp(0.0, 1.0)
        };
        let [a, b, c] = inner.frame.local(from);
        let jets: Vec<strand::Jet> = inner.strands.iter().map(|s| s.at(x)).collect();
        let part = |share: &dyn Fn(usize) -> (f64, f64), (h, dh): (f64, f64)| {
            let (mut at, mut along, mut rise) = ([0.0; 2], [0.0; 2], [0.0; 2]);
            for (i, [p, d, _]) in jets.iter().enumerate() {
                let (w, dw) = share(i);
                at = along2(at, *p, w);
                along = along2(along, *d, w);
                rise = along2(rise, *p, dw);
            }
            // (S − from) · (Sx × Ss)
            ((at[0] - a) * along[1] - (at[1] - b) * along[0]) * dh + (h - c) * cross2(along, rise)
        };
        inner.across.integral(z, part) / inner.scale
    }

    fn sums_sideways(&self) -> bool {
        true
    }

    fn creases(&self) -> [Vec<f64>; 2] {
        let vs = self.joints().map(|x| -x * self.0.scale).collect();
        [self.0.across.levels().to_vec(), vs]
    }

    fn climbing(&self, p: P3, d: P3) -> f64 {
        let [x, z] = self.place(p);
        let [up, side] = self.slopes(x, z);
        let rest = along(d, up, -dot(d, self.0.frame.z));
        -dot(rest, side) / dot(side, side) * self.0.scale
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 40;
        let Some([xs, zs]) = self.part_in(center, reach) else {
            return vec![];
        };
        let steps =
            |(from, to): (f64, f64)| (0..=LINES).map(move |k| from + (to - from) * k as f64 / LINES as f64);
        let rails = steps(xs).map(|x| self.rail(x).0);
        rails.chain(steps(zs).map(|z| self.slice(z))).collect()
    }

    fn bounds(&self) -> Option<Bounds> {
        Some(self.0.bounds)
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        // (断面をまたぐ向き) × (断面に沿う向き) は、この面の法線の逆なので、断面を逆にたどる
        Nurbs::new(self.grid(0.0)?.mirrored())?.shifted(by)
    }

    fn describe(&self) -> String {
        let [low, high] = self.ends();
        format!(
            "loft of {} curves over {}",
            self.0.strands.len(),
            tidy(high - low)
        )
    }
}

impl Lofted {
    /// 弦の離れを `chord` 以下にするときの、辺の [u の幅, v の幅]。
    fn steps(&self, chord: f64) -> P2 {
        let [up, side, twist] = self.0.bends;
        // 離れは (zz·Δz² + xx·Δx² + 2·zx·Δz·Δx) / 8。はじめの 2 つに 1/3 ずつ、残りをねじれに
        let step = |bend: f64| (8.0 * chord / 3.0 / bend).sqrt();
        let [low, high] = self.ends();
        // まっすぐな向きの幅には限りが無いので、ねじれを見る前に面の大きさで止める
        let (z, x) = (step(up).min(high - low), step(side).min(1.0));
        let over = (2.0 * twist * z * x / (8.0 * chord / 3.0)).sqrt().max(1.0);
        // 辺は、面全体の 1/1000 から面全体まで
        let kept = |step: f64, whole: f64| step.clamp(1e-3 * whole, whole);
        [kept(z / over, high - low), kept(x / over, 1.0) * self.0.scale]
    }
}
