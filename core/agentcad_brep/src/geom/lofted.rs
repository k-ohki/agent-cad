//! ロフトの側面。平行な断面の曲線を、高さで決まる割合（[`Across`]）で混ぜた面: `S(x, z) = Σ wᵢ(z)·Cᵢ(x)`。
//!
//! x は曲線に沿った位置（どの断面でも 0〜1）、z は断面に直角に測った高さ。断面の曲線は線・円弧・スプラインのどれでもよく、種類が違っても
//! そのまま混ざる。だから、四角から円へのロフトにも特別な扱いが要らない。
//!
//! 同じ高さの切り口は平面の曲線になる。そこで、u = z、v = −x の向きに測った長さとし、切り口を「縦の線」とみなす。縦の線を含む平面が
//! いつも断面に平行になり、「縦の線が縁を横切る所」が、縁と平面の交点として確かに求まる。

use std::f64::consts::TAU;
use std::sync::Arc;

use super::across::{Across, Level, Shares};
use super::bspline::Grid;
use super::curve::on_curve;
use super::fit;
use super::iso::Iso;
use super::section::Segment;
use super::weave::{Jets, Weave};
use super::{Chain, Crossings, Curve, Form, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// 断面の曲線の 1 点: 位置と、x についての 1 階・2 階の微分。
type Jet = [P2; 3];

/// 断面の曲線 1 本。
#[derive(Clone, Debug, PartialEq)]
enum Strand {
    Line {
        start: P2,
        end: P2,
    },
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    /// 3 次ベジェの列。`starts` は、それぞれの x の始まり（最後に 1）
    Smooth {
        starts: Vec<f64>,
        points: Vec<P2>,
    },
}

impl Strand {
    fn of(segment: &Segment) -> Strand {
        match *segment {
            Segment::Line { start, end } => Strand::Line { start, end },
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => Strand::Arc {
                center,
                radius,
                start,
                sweep,
            },
            Segment::Spline(ref chain) => Strand::Smooth {
                starts: even_pace(chain),
                points: chain.points().to_vec(),
            },
        }
    }

    fn at(&self, x: f64) -> Jet {
        match self {
            Strand::Line { start, end } => {
                let d = sub2(*end, *start);
                [along2(*start, d, x), d, [0.0; 2]]
            }
            Strand::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let (sin, cos) = (start + sweep * x).sin_cos();
                let (r, d) = ([radius * cos, radius * sin], [-radius * sin, radius * cos]);
                [
                    [center[0] + r[0], center[1] + r[1]],
                    d.map(|v| v * sweep),
                    r.map(|v| -v * sweep * sweep),
                ]
            }
            Strand::Smooth { starts, points } => {
                let i = starts.partition_point(|&a| a <= x).clamp(1, starts.len() - 1) - 1;
                let width = starts[i + 1] - starts[i];
                let (t, own) = ((x - starts[i]) / width, &points[3 * i..=3 * i + 3]);
                let r = 1.0 - t;
                std::array::from_fn(|order| {
                    [0, 1].map(|k| {
                        let [a, b, c, d] = [own[0][k], own[1][k], own[2][k], own[3][k]];
                        match order {
                            0 => r * r * (r * a + 3.0 * t * b) + t * t * (3.0 * r * c + t * d),
                            1 => 3.0 * (r * r * (b - a) + 2.0 * r * t * (c - b) + t * t * (d - c)) / width,
                            _ => 6.0 * (r * (a - 2.0 * b + c) + t * (b - 2.0 * c + d)) / (width * width),
                        }
                    })
                })
            }
        }
    }

    fn pieces(&self) -> usize {
        match self {
            Strand::Line { .. } => 1,
            Strand::Arc { sweep, .. } => (sweep.abs() / 0.8).ceil() as usize,
            Strand::Smooth { starts, .. } => starts.len() - 1,
        }
    }
}

/// つなぎ目で速さが変わらないような、ベジェごとの x の幅（全体で 1）。断面を混ぜても、つなぎ目で折れない。
fn even_pace(chain: &Chain) -> Vec<f64> {
    let p = chain.points();
    let mut widths = vec![1.0];
    for i in 1..p.len() / 3 {
        let (before, after) = (
            distance2(p[3 * i - 1], p[3 * i]),
            distance2(p[3 * i], p[3 * i + 1]),
        );
        let last = widths[widths.len() - 1];
        widths.push(if before.min(after) > TOLERANCE {
            last * after / before
        } else {
            last
        });
    }
    let whole: f64 = widths.iter().sum();
    let mut starts = vec![0.0];
    widths
        .iter()
        .for_each(|w| starts.push(starts[starts.len() - 1] + w / whole));
    starts[widths.len()] = 1.0;
    starts
}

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
    at: P2,
    /// x についての微分
    along: P2,
    /// z についての微分
    rise: P2,
}

/// 断面は frame の xy 平面に平行。法線は、断面の曲線の進む向きの右。
#[derive(Clone, Debug)]
pub struct Lofted(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    frame: Frame,
    strands: Vec<Strand>,
    across: Arc<Across>,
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
        let joints = |s: &Strand| match s {
            Strand::Line { .. } => Some(vec![0.0, 1.0]),
            Strand::Smooth { starts, .. } => Some(starts.clone()),
            Strand::Arc { .. } => None,
        };
        let weave = strands
            .iter()
            .map(joints)
            .collect::<Option<Vec<_>>>()
            .map(|joints| {
                let curves: Vec<_> = strands.iter().map(|s| move |x| s.at(x)[0]).collect();
                Weave::new(&across, &curves, joints.concat())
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
            bulge: 0.0,
            bends: [0.0; 3],
            bounds: Bounds::EMPTY,
        };
        inner.spread();
        Lofted(Arc::new(inner))
    }

    /// 高さ z、位置 x の点。
    pub fn on(&self, x: f64, z: f64) -> P3 {
        let spot = self.0.spot(x, &self.0.cut(z));
        self.0.frame.point(spot.at, z)
    }

    /// 点の x と、x が一定の線に沿って z が 1 増えたときの進み、z が一定の線に沿って x が 1 増えたときの進み。
    pub fn slopes(&self, x: f64, z: f64) -> [P3; 2] {
        let spot = self.0.spot(x, &self.0.cut(z));
        [
            add(self.0.lifted(spot.rise), self.0.frame.z),
            self.0.lifted(spot.along),
        ]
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
        let corner = |[at, x]: P2, [inside, beside]: P2| {
            let span = starts
                .partition_point(|&a| a <= inside)
                .clamp(1, starts.len() - 1)
                - 1;
            let width = starts[span + 1] - starts[span];
            let (z, level) = inner.across.within(span, (at - starts[span]) / width);
            let shares = inner.across.shares(&level);
            let (x, beside) = (whole(x, beside), whole(beside, beside));
            let own = inner.jets(x, &Cut::Mixed(level, shares.clone()));
            let [_, along, _, _, twist] = inner.jets(beside, &Cut::Mixed(level, shares));
            let pace = level.rise / width;
            let rise = add(inner.lifted(own[3]), inner.frame.z);
            [
                inner.frame.point(own[0], z),
                scale(rise, pace),
                inner.lifted(along),
                scale(inner.lifted(twist), pace),
            ]
        };
        fit::grid(starts.clone(), xs, corner, |_, p| self.height(p))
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

    /// どれかの断面でベジェが切り替わる位置（断面ごとに並び、重なりもある）。
    pub fn joints(&self) -> impl Iterator<Item = f64> + '_ {
        let starts = |s: &'_ Strand| match s {
            Strand::Smooth { starts, .. } => starts.clone(),
            _ => vec![],
        };
        self.0.strands.iter().flat_map(starts)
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
                let gap = |i: usize| (cell.lo[i] - center[i]).max(center[i] - cell.hi[i]).max(0.0);
                if norm([gap(0), gap(1), gap(2)]) > reach + self.0.bulge {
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
            let (z, step) = ((w[0] + w[1]) / 2.0, (w[1] - w[0]) * 1e-3);
            let [before, shares, after] = [z - step, z, z + step].map(|z| self.across.at(z));
            for k in 0..columns {
                let x = (k as f64 + 0.5) / columns as f64;
                let jets: Vec<Jet> = self.strands.iter().map(|s| s.at(x)).collect();
                let sum = |shares: &Shares, order: usize, rate: bool| {
                    self.mixed_by(|i| {
                        let share = if rate { shares[i].1 } else { shares[i].0 };
                        (share, jets[i][order])
                    })
                };
                let zz = sub2(sum(&after, 0, true), sum(&before, 0, true)).map(|v| v / (2.0 * step));
                let second = [zz, sum(&shares, 2, false), sum(&shares, 1, true)];
                lift = lift.max(norm2(zz));
                let n = facing(sum(&shares, 1, false), sum(&shares, 0, true));
                for (i, d) in second.into_iter().enumerate() {
                    full[i] = full[i].max(norm2(d));
                    self.bends[i] = self.bends[i].max((d[0] * n[0] + d[1] * n[1]).abs());
                }
            }
            // 測るのは目の真ん中だけなので、余裕を見る
            self.rows[row].1 = 2.0 * lift * (w[1] - w[0]).powi(2) / 8.0;
        }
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
        self.mixed_by(|i| (shares[i].0, at(i)))
    }

    fn mixed_by(&self, part: impl Fn(usize) -> (f64, P2)) -> P2 {
        (0..self.strands.len()).fold([0.0; 2], |sum, i| {
            let (w, p) = part(i);
            along2(sum, p, w)
        })
    }

    fn cut(&self, z: f64) -> Cut {
        let level = self.across.level(z);
        match self.weave {
            Some(_) => Cut::Woven(level),
            None => Cut::Mixed(level, self.across.shares(&level)),
        }
    }

    /// 切り口の x（0〜1）の点。
    fn jets(&self, x: f64, cut: &Cut) -> Jets {
        if let (Some(weave), Cut::Woven(level)) = (&self.weave, cut) {
            return weave.jets(x, level);
        }
        let mut out = [[0.0; 2]; 5];
        let (Cut::Woven(level) | Cut::Mixed(level, _)) = cut;
        let shares = match cut {
            Cut::Mixed(_, shares) => shares,
            Cut::Woven(_) => &self.across.shares(level),
        };
        for (strand, &(w, d)) in self.strands.iter().zip(shares) {
            let [at, along, bend] = strand.at(x);
            for (sum, (part, by)) in out
                .iter_mut()
                .zip([(at, w), (along, w), (bend, w), (at, d), (along, d)])
            {
                *sum = along2(*sum, part, by);
            }
        }
        out
    }

    /// 切り口の x の点。端の先は、端での向きのまま直線で続くものとする。
    fn spot(&self, x: f64, cut: &Cut) -> Spot {
        let inner = if self.closed {
            x.rem_euclid(1.0)
        } else {
            x.clamp(0.0, 1.0)
        };
        let [at, along, _, rise, twist] = self.jets(inner, cut);
        let mut out = Spot { x, at, along, rise };
        if !self.closed && inner != x {
            out.at = along2(out.at, out.along, x - inner);
            out.rise = along2(out.rise, twist, x - inner);
        }
        out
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
        let points: Vec<P2> = match is_between {
            true => below
                .iter()
                .zip(above)
                .map(|(&a, &b)| along2(a, sub2(b, a), s))
                .collect(),
            false => (0..=columns)
                .map(|k| self.jets(k as f64 / columns as f64, cut)[0])
                .collect(),
        };
        let drift = if is_between { *drift } else { 0.0 };
        // 弦までの距離から、曲線までの距離の下限と上限が分かる。いちばん近くなり得る区間だけを詳しく見る
        let gap = |k: usize| {
            let (a, d) = (points[k], sub2(points[k + 1], points[k]));
            let s = (dot2(sub2(p, a), d) / dot2(d, d).max(1e-300)).clamp(0.0, 1.0);
            (distance2(along2(a, d, s), p), self.sags[k] * total + drift, s)
        };
        let gaps: Vec<(f64, f64, f64)> = (0..columns).map(gap).collect();
        let most = gaps.iter().map(|g| g.0 + g.1).fold(f64::INFINITY, f64::min);
        let mut best = (f64::INFINITY, 0.0);
        for (k, &(off, sag, s)) in gaps.iter().enumerate() {
            if off - sag > most.min(best.0) + 1e-12 {
                continue;
            }
            let x = self.closest(p, cut, k, s);
            let d = distance2(self.spot(x, cut).at, p);
            if d < best.0 {
                best = (d, x);
            }
        }
        let x = best.1;
        let spot = self.spot(x, cut);
        if self.closed || (x > 0.0 && x < 1.0) {
            return spot;
        }
        let over = dot2(sub2(p, spot.at), spot.along) / dot2(spot.along, spot.along).max(1e-300);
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
            let [at, d, dd, ..] = self.jets(x, cut);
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

    /// 高さは、切り口の平面の中で測った離れを、面の傾きで直したもの。面のそばでは、本当の距離と 2 次の違いしかない。
    fn near(&self, p: P3) -> (f64, P3) {
        let [x, y, z] = self.0.frame.local(p);
        let spot = self.0.nearest([x, y], z);
        let n = facing(spot.along, spot.rise);
        let off = sub2([x, y], spot.at);
        // 曲線から離れるほど、足の向きは法線に近い。切り口の端の先でも符号が決まるように、右への離れで測る
        let height = off[0] * n[0] + off[1] * n[1];
        let f = &self.0.frame;
        (height, add(self.0.lifted([n[0], n[1]]), scale(f.z, n[2])))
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
        let jets: Vec<Jet> = inner.strands.iter().map(|s| s.at(x)).collect();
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

    fn shifted(&self, _: f64) -> Result<Option<Surface>> {
        Err(Error::Unsupported("ロフトの面のシェル"))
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
