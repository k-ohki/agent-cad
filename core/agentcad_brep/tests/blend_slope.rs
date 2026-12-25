//! 斜めに切った柱の口の丸み。縁に端があり、角では隣の丸みとつながる。
//!
//! 体積の正解は、カーネルを使わずに出す。口の上の点 p に残る高さは、柱の中に収まって p に届く球のうち、いちばん高い所まで届くもので
//! 決まる。それを点ごとに求めて足す。へこんだ縁（柱の形の穴の天井）では、同じだけ肉が増える。

mod common;

use std::f64::consts::TAU;

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::query::{mass::volume, mesh::mesh};
use agentcad_brep::topo::{Body, EdgeId};
use common::*;

const HIGH: f64 = 12.0;

/// 反時計回りの輪郭の柱を、斜めの平面 z = HIGH + a x + b y で切ったもの。
#[derive(Clone, Debug)]
struct Post {
    corners: Vec<P2>,
    /// 角の丸み。0 なら折れたまま
    round: Vec<f64>,
    slope: P2,
    /// 輪郭のどこからも見える、中の点
    middle: P2,
}

/// 輪郭の一部。番号 k の辺は角 k から角 k + 1 まで、番号 k の弧は角 k にある。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Side(usize),
    Turn(usize),
}

impl Post {
    fn count(&self) -> usize {
        self.corners.len()
    }

    fn heading(&self, k: usize) -> P2 {
        let n = self.count();
        let d = sub2(self.corners[(k + 1) % n], self.corners[k % n]);
        scale2(d, 1.0 / norm2(d))
    }

    /// 辺 k の、柱の中を向く法線。
    fn inward(&self, k: usize) -> P2 {
        let [x, y] = self.heading(k);
        [-y, x]
    }

    /// 角 k で曲がる角度と、角から弧の端までの長さ。
    fn turn(&self, k: usize) -> (f64, f64) {
        let n = self.count();
        let (d, e) = (self.heading(k + n - 1), self.heading(k));
        let angle = cross2(d, e).atan2(dot2(d, e));
        (angle, self.round[k % n] * (angle.abs() / 2.0).tan())
    }

    /// 角 k が出っ張っていれば 1、へこんでいれば −1。
    fn bulge(&self, k: usize) -> f64 {
        self.turn(k).0.signum()
    }

    /// 弧 k の中心と、始まりの角度。
    fn arc(&self, k: usize) -> (P2, f64) {
        let (n, side) = (self.count(), self.bulge(k));
        let (m, r) = (self.inward(k), side * self.round[k]);
        let center = along2(along2(self.corners[k], self.heading(k), self.turn(k).1), m, r);
        let [x, y] = self.inward(k + n - 1);
        (center, (-side * y).atan2(-side * x))
    }

    /// 弧 k の中心から見た点 q の、始まりからの角度（弧の進む向き）と、中心からの距離。
    fn around(&self, k: usize, q: P2) -> (f64, f64) {
        let (center, start) = self.arc(k);
        let [x, y] = sub2(q, center);
        let gone = self.bulge(k) * (y.atan2(x) - start);
        ((gone + TAU / 4.0).rem_euclid(TAU) - TAU / 4.0, x.hypot(y))
    }

    fn parts(&self) -> Vec<Part> {
        let at = |k: usize| {
            let turn = (self.round[k] > 0.0).then_some(Part::Turn(k));
            turn.into_iter().chain([Part::Side(k)])
        };
        (0..self.count()).flat_map(at).collect()
    }

    /// 輪郭の一部の上の点。s は 0〜1。
    fn on(&self, part: Part, s: f64) -> P2 {
        match part {
            Part::Side(k) => {
                let d = self.heading(k);
                let from = along2(self.corners[k], d, self.turn(k).1);
                let n = self.count();
                let to = along2(self.corners[(k + 1) % n], d, -self.turn(k + 1).1);
                along2(from, sub2(to, from), s)
            }
            Part::Turn(k) => {
                let (center, start) = self.arc(k);
                let t = start + s * self.turn(k).0;
                along2(center, [t.cos(), t.sin()], self.round[k])
            }
        }
    }

    fn outline(&self) -> Loop {
        let segment = |part: Part| match part {
            Part::Side(_) => Segment::Line {
                start: self.on(part, 0.0),
                end: self.on(part, 1.0),
            },
            Part::Turn(k) => Segment::Arc {
                center: self.arc(k).0,
                radius: self.round[k],
                start: self.arc(k).1,
                sweep: self.turn(k).0,
            },
        };
        self.parts().into_iter().map(segment).collect()
    }

    /// 折れた角で区切った、なめらかな列。
    fn rows(&self) -> Vec<Vec<Part>> {
        let mut parts = self.parts();
        let is_sharp = |k: usize| self.round[k] == 0.0;
        // 折れた角の辺から始まるように回す
        let first = parts
            .iter()
            .position(|p| matches!(p, Part::Side(k) if is_sharp(*k)));
        parts.rotate_left(first.unwrap_or(0));
        let mut out: Vec<Vec<Part>> = vec![];
        for part in parts {
            match (part, out.last_mut()) {
                (Part::Side(k), _) if is_sharp(k) => out.push(vec![part]),
                (_, Some(row)) => row.push(part),
                (_, None) => out.push(vec![part]),
            }
        }
        out
    }

    /// 列を、同じ角で両端が出会わないように分けたもの。折れた角が 1 つだけの柱では、列の始めと終わりの壁が、その角でぶつかる。
    /// 真ん中の辺を両方に入れておけば、どの点でも、効く壁がどちらかにそろう。
    fn split(&self, row: &[Part]) -> Vec<Vec<Part>> {
        if row.len() < self.parts().len() || self.round.iter().all(|&r| r > 0.0) {
            return vec![row.to_vec()];
        }
        let sides = (1..row.len() - 1).filter(|&i| matches!(row[i], Part::Side(_)));
        let long = |i: &usize| distance2(self.on(row[*i], 0.0), self.on(row[*i], 1.0));
        let middle = sides.max_by(|a, b| long(a).total_cmp(&long(b))).unwrap();
        vec![row[..=middle].to_vec(), row[middle..].to_vec()]
    }

    fn level(&self, p: P2) -> f64 {
        HIGH + dot2(self.slope, p)
    }

    /// 口の平面の、外向きの法線。
    fn up(&self) -> P3 {
        unit([-self.slope[0], -self.slope[1], 1.0])
    }

    /// 列 `row` の縁を半径 r で丸めたとき、p で削れる高さ。
    fn lost(&self, row: &[Part], r: f64, p: P2) -> f64 {
        let n = self.up();
        // 口の平面に p で触れる球。それが柱に収まるなら、削れない
        let free = [p[0] - r * n[0], p[1] - r * n[1]];
        let whole = row.len() == self.parts().len() && self.round.iter().all(|&r| r > 0.0);
        // 列の端の辺は、折れた角の先まで続くものとする
        let is_first = |part: Part| !whole && Some(&part) == row.first();
        let is_last = |part: Part| !whole && Some(&part) == row.last();
        let is_clear = row.iter().all(|&part| match part {
            Part::Side(k) => {
                let along = |q: P2| dot2(sub2(q, free), self.heading(k));
                let starts = is_first(part) || along(self.on(part, 0.0)) <= 0.0;
                let ends = is_last(part) || along(self.on(part, 1.0)) >= 0.0;
                !(starts && ends) || dot2(sub2(free, self.corners[k]), self.inward(k)) >= r
            }
            Part::Turn(k) => {
                let (gone, far) = self.around(k, free);
                let is_beside = (0.0..=self.turn(k).0.abs()).contains(&gone);
                !is_beside || self.bulge(k) * (self.round[k] - far) >= r
            }
        });
        if is_clear {
            return 0.0;
        }
        // 球の中心が、壁からちょうど r の所にあるもののうち、いちばん高くまで届くもの。口の平面から測る
        let depth = |c: P2| {
            let up = (r * r - distance2(c, p).powi(2)).max(0.0).sqrt();
            r / n[2] + dot2(self.slope, sub2(p, c)) - up
        };
        let reach = |part: Part| match part {
            Part::Side(k) => {
                let (d, m) = (self.heading(k), self.inward(k));
                let along = |q: P2| dot2(sub2(q, p), d);
                let foot = along2(p, m, r - dot2(sub2(p, self.corners[k]), m));
                let half = r * r - distance2(foot, p).powi(2);
                if half < 0.0 {
                    return f64::INFINITY;
                }
                let half = half.sqrt();
                let lo = match is_first(part) {
                    true => -half,
                    false => along(self.on(part, 0.0)),
                };
                let hi = match is_last(part) {
                    true => half,
                    false => along(self.on(part, 1.0)),
                };
                let (lo, hi) = (lo.max(-half), hi.min(half));
                if lo > hi {
                    return f64::INFINITY;
                }
                let lean = dot2(self.slope, d);
                let best = lean * half / lean.hypot(1.0);
                depth(along2(foot, d, best.clamp(lo, hi)))
            }
            Part::Turn(k) => {
                let ((center, start), side) = (self.arc(k), self.bulge(k));
                let far = self.round[k] - side * r;
                let (middle, s) = self.around(k, p);
                if far < 1e-9 {
                    // 角と同じ半径の球は、弧の中心から動かない
                    return if s > r { f64::INFINITY } else { depth(center) };
                }
                let half = (far * far + s * s - r * r) / (2.0 * far * s);
                if half > 1.0 {
                    return f64::INFINITY;
                }
                let half = half.max(-1.0).acos();
                let (lo, hi) = (
                    (middle - half).max(0.0),
                    (middle + half).min(self.turn(k).0.abs()),
                );
                if lo > hi {
                    return f64::INFINITY;
                }
                let at = |t: f64| {
                    let t = start + side * t;
                    depth(along2(center, [t.cos(), t.sin()], far))
                };
                at(lowest(at, (lo, hi)))
            }
        };
        row.iter().map(|&part| reach(part)).fold(f64::INFINITY, f64::min)
    }

    /// 選んだ列を丸めて削れる体積。
    fn removed(&self, picked: &[Vec<Part>], r: f64) -> f64 {
        let rows: Vec<Vec<Part>> = picked.iter().flat_map(|row| self.split(row)).collect();
        self.total(|p| rows.iter().map(|row| self.lost(row, r, p)).fold(0.0, f64::max))
    }

    /// 削れる高さを、口の全体で足す。
    fn total(&self, lost: impl Fn(P2) -> f64) -> f64 {
        let middle = self.middle;
        let fan = |part: Part| {
            gauss_in(24, (0.0, 1.0), |t| {
                let h = 1e-5;
                let q = self.on(part, t);
                let speed = scale2(sub2(self.on(part, t + h), self.on(part, t - h)), 0.5 / h);
                let out = sub2(q, middle);
                let at = |w: f64| along2(middle, out, 1.0 - w * w);
                // 外から真ん中へ向かって、削れなくなる所まで
                let end = bisect(|w| 1e-13 - lost(at(w)), 0.0, 1.0, true);
                let ray = |w: f64| lost(at(w)) * (1.0 - w * w) * 2.0 * w;
                cross2(out, speed) * gauss_in(6, (0.0, end), ray)
            })
        };
        self.parts().into_iter().map(fan).sum()
    }

    /// 丸みが収まる余り（mm）。角の丸みより小さく、口に残る辺がどれも無くならないこと。
    fn room(&self, picked: &[Vec<Part>], r: f64) -> f64 {
        let n = self.count();
        let up = self.up();
        let is_picked = |part: Part| picked.iter().any(|row| row.contains(&part));
        // 触れる線の、辺からの離れ
        let inset = |k: usize| match is_picked(Part::Side(k % n)) {
            true => r * (1.0 + dot2([up[0], up[1]], self.inward(k % n))),
            false => 0.0,
        };
        let side = |k: usize| {
            let d = self.heading(k);
            let own = along2(self.corners[k], self.inward(k), inset(k));
            // 隣の辺の触れる線と出会う所
            let end = |other: usize, corner: usize, rounded: f64| {
                let (m, at) = (self.inward(other), self.corners[corner % n]);
                match self.round[corner % n] > 0.0 {
                    true => dot2(sub2(at, own), d) + rounded,
                    false => (inset(other) - dot2(sub2(own, at), m)) / dot2(d, m),
                }
            };
            let from = end((k + n - 1) % n, k, self.turn(k).1);
            let to = end((k + 1) % n, k + 1, -self.turn(k + 1).1);
            to - from
        };
        let sides = (0..n).map(side).fold(f64::INFINITY, f64::min);
        let turns = (0..n).filter(|&k| is_picked(Part::Turn(k)));
        turns.map(|k| self.round[k] - r).fold(sides, f64::min)
    }

    /// 柱（付いた縁は出っ張り）と、柱の形にくり抜いた塊（へこみ）。体積の増え方の符号と一緒に。
    fn bodies(&self) -> [(Body, f64); 2] {
        let n = self.up();
        let slope = Frame::new([0.0, 0.0, HIGH], sideways(n), cross(n, sideways(n)));
        let below = extrude(&slope, &[solid(rect([-40.0, -40.0], [80.0, 80.0]))], -40.0, 0.0);
        let post = extrude(&flat(), &[solid(self.outline())], 0.0, 30.0).unwrap().0;
        let post = boolean(Operation::Common, &[&post, &below.unwrap().0]).unwrap().0;
        let block = extrude(&flat(), &[solid(rect([-10.0, -10.0], [20.0, 20.0]))], 1.0, 25.0);
        let hollow = boolean(Operation::Cut, &[&block.unwrap().0, &post]).unwrap().0;
        [(post, -1.0), (hollow, 1.0)]
    }

    /// 選んだ列の、口の縁。
    fn edges(&self, body: &Body, picked: &[Vec<Part>]) -> Vec<EdgeId> {
        let find = |&part: &Part| {
            let p = self.on(part, 0.5);
            let p = [p[0], p[1], self.level(p)];
            let is_own = |e: &agentcad_brep::topo::Edge| {
                let is_level = |s: &f64| {
                    let [x, y, z] = e.point(*s);
                    (z - self.level([x, y])).abs() < 1e-6
                };
                let q = e.curve.point(e.curve.parameter(p));
                [0.2, 0.7].iter().all(is_level) && distance(p, q) < 1e-6
            };
            let found = body.edges().iter().position(is_own);
            EdgeId(found.expect("口の縁") as u32)
        };
        picked.iter().flatten().map(find).collect()
    }
}

fn scale2([x, y]: P2, s: f64) -> P2 {
    [x * s, y * s]
}

/// 谷が 1 つの関数の、いちばん低い所。
fn lowest(f: impl Fn(f64) -> f64, (mut lo, mut hi): (f64, f64)) -> f64 {
    for _ in 0..50 {
        let (a, b) = (lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618);
        if f(a) < f(b) {
            hi = b
        } else {
            lo = a
        }
    }
    (lo + hi) / 2.0
}

fn gauss_in(parts: u32, (from, to): (f64, f64), f: impl Fn(f64) -> f64) -> f64 {
    let at = |k: u32| from + (to - from) * f64::from(k) / f64::from(parts);
    (0..parts).map(|k| gauss((at(k), at(k + 1)), &f)).sum()
}

fn square(round: [f64; 4], slope: P2) -> Post {
    let corners = vec![[-6.0, -4.0], [6.0, -4.0], [6.0, 4.0], [-6.0, 4.0]];
    Post {
        corners,
        round: round.to_vec(),
        slope,
        middle: [0.0; 2],
    }
}

/// 角の丸い柱・折れた柱・混ざった柱を斜めに切った口を、1 周丸める。
#[test]
fn slanting_mouths_are_rounded_all_around() {
    let cases = [
        ("角丸", square([2.0; 4], [0.4, 0.0])),
        ("角丸の斜め", square([2.0, 1.5, 3.0, 1.2], [0.3, -0.4])),
        ("折れた角", square([0.0; 4], [0.4, 0.2])),
        ("混ざった角", square([0.0, 2.0, 0.0, 1.5], [0.3, -0.4])),
    ];
    for (name, post) in cases {
        for (body, side) in post.bodies() {
            let (rows, r) = (post.rows(), 0.8);
            let (out, from) = blend(&body, &post.edges(&body, &rows), r, Kind::Round)
                .unwrap_or_else(|e| panic!("{name} {side}: {e}"));
            let is_canal = |f: &&agentcad_brep::topo::Face| matches!(f.surface, Surface::Canal(_));
            let turns = post.round.iter().filter(|&&r| r > 0.0).count();
            assert_eq!(out.faces().iter().filter(is_canal).count(), turns, "{name}");
            assert_eq!(from.iter().flatten().count(), body.faces().len(), "{name}");
            let expected = volume(&body) + side * post.removed(&rows, r);
            println!("{name} {side}: {} {expected}", volume(&out));
            assert_sound_within(&out, expected, 1e-4);
        }
    }
}

/// 縦のエッジも一緒に丸めると、折れた角には球が入る。角を同じ半径で丸めておいた柱の口を丸めたものと同じ形になる。
#[test]
fn corners_of_a_slanting_mouth_get_balls() {
    let r = 0.8;
    for round in [[0.0; 4], [0.0, 2.0, 0.0, 1.5]] {
        let (post, slope) = (square(round, [0.3, -0.4]), [0.3, -0.4]);
        let soft = square(round.map(|own| if own > 0.0 { own } else { r }), slope);
        let cut = soft.removed(&soft.rows(), r);
        for ((body, side), (gentle, _)) in post.bodies().into_iter().zip(soft.bodies()) {
            let mut edges = post.edges(&body, &post.rows());
            edges.extend((0..body.edges().len() as u32).map(EdgeId).filter(|&e| {
                let e = body.edge(e);
                let ends = [0.0, 1.0].map(|s| e.point(s));
                (0..4).any(|k| {
                    post.round[k] == 0.0
                        && ends
                            .iter()
                            .all(|&[x, y, _]| distance2([x, y], post.corners[k]) < 1e-6)
                })
            }));
            let sharp = post.round.iter().filter(|&&r| r == 0.0).count();
            assert_eq!(edges.len(), post.parts().len() + sharp);
            let (out, _) = blend(&body, &edges, r, Kind::Round).unwrap();
            let is_ball = |f: &&agentcad_brep::topo::Face| matches!(f.surface, Surface::Sphere(_));
            assert_eq!(out.faces().iter().filter(is_ball).count(), sharp);
            assert_sound_within(&out, volume(&gentle) + side * cut, 1e-4);
        }
    }
}

/// 2 つの円筒の壁が折れて出会う、レンズ形の柱。管どうしがぶつかる角になる。
#[test]
fn canals_meet_at_a_fold() {
    let (radius, half, r, slope) = (6.0, 1.0, 0.8, [0.3, -0.4]);
    let far = 5.0;
    let open = f64::acos(far / radius);
    let arc = |side: f64| Segment::Arc {
        center: [-side * far, 0.0],
        radius,
        start: if side > 0.0 { -open } else { TAU / 2.0 - open },
        sweep: 2.0 * open,
    };
    let n = unit([-slope[0], -slope[1], 1.0]);
    let plane = Frame::new([0.0, 0.0, HIGH], sideways(n), cross(n, sideways(n)));
    let below = extrude(&plane, &[solid(rect([-40.0, -40.0], [80.0, 80.0]))], -40.0, 0.0);
    let below = below.unwrap().0;
    let post = extrude(&flat(), &[solid(vec![arc(1.0), arc(-1.0)])], 0.0, 30.0);
    let body = boolean(Operation::Common, &[&post.unwrap().0, &below]).unwrap().0;
    let level = |p: P2| HIGH + dot2(slope, p);
    let pick = |body: &Body, wanted: &dyn Fn(P3) -> bool| -> Vec<EdgeId> {
        let ids = (0..body.edges().len() as u32).map(EdgeId);
        ids.filter(|&e| [0.2, 0.5, 0.7].iter().all(|&s| wanted(body.edge(e).point(s))))
            .collect()
    };
    let is_rim = |[x, y, z]: P3| (z - level([x, y])).abs() < 1e-6;
    let is_upright = |[x, y, z]: P3| x.abs() < 1e-6 && y.abs() > half && z > 0.1;
    let (rim, upright) = (pick(&body, &is_rim), pick(&body, &is_upright));
    assert_eq!((rim.len(), upright.len()), (2, 2));

    // 口だけ: 片方ずつ、円筒の柱の口として測った高さの大きいほうが削れる
    let lost = |side: f64, p: P2| {
        let from = [p[0] + side * far, p[1]];
        let free = [from[0] - r * n[0], from[1] - r * n[1]];
        if norm2(free) <= radius - r {
            return 0.0;
        }
        let depth = |t: f64| {
            let c = scale2([t.cos(), t.sin()], radius - r);
            let up = (r * r - distance2(c, from).powi(2)).max(0.0).sqrt();
            r / n[2] + dot2(slope, sub2(from, c)) - up
        };
        let (s, inner) = (norm2(from), radius - r);
        let reach = ((inner * inner + s * s - r * r) / (2.0 * inner * s))
            .min(1.0)
            .acos();
        let middle = from[1].atan2(from[0]);
        depth(lowest(depth, (middle - reach, middle + reach)))
    };
    let fan = |side: f64| {
        gauss_in(32, (-open, open), |t| {
            let q = [radius * t.cos() - far, radius * t.sin()];
            // 真ん中から見た、弧の進む速さ
            let speed = radius * (q[0] * t.cos() + q[1] * t.sin());
            let at = |w: f64| scale2(q, side * (1.0 - w * w));
            let lost = |w: f64| lost(1.0, at(w)).max(lost(-1.0, at(w)));
            let end = bisect(|w| 1e-13 - lost(w), 0.0, 1.0, true);
            speed * gauss_in(8, (0.0, end), |w| lost(w) * (1.0 - w * w) * 2.0 * w)
        })
    };
    let (out, _) = blend(&body, &rim, r, Kind::Round).unwrap();
    assert_sound_within(&out, volume(&body) - fan(1.0) - fan(-1.0), 1e-4);

    // 縦のエッジも一緒に丸めると、残るのは、柱の中に収まる球が届く所だけになる。球の中心は、縮めたレンズの中
    let inner = radius - r;
    let corner = f64::acos(far / inner);
    let left = |p: P2| -> f64 {
        let free = [p[0] - r * n[0], p[1] - r * n[1]];
        let holds = |c: P2| {
            [1.0, -1.0]
                .iter()
                .all(|side| norm2([c[0] + side * far, c[1]]) <= inner)
        };
        if holds(free) {
            return level(p);
        }
        // 縮めたレンズの縁の上の、点 p に届く球の頂
        let along = |side: f64| {
            let from = [side * p[0] + far, p[1]];
            let s = norm2(from);
            let half = (inner * inner + s * s - r * r) / (2.0 * inner * s);
            let (middle, half) = (from[1].atan2(from[0]), half.clamp(-1.0, 1.0).acos());
            let depth = |t: f64| {
                let c = [side * (inner * t.cos() - far), inner * t.sin()];
                let up = r * r - distance2(c, p).powi(2);
                match up >= -1e-12 {
                    true => -(level(c) - r / n[2] + up.max(0.0).sqrt()),
                    false => 0.0,
                }
            };
            let range = ((middle - half).max(-corner), (middle + half).min(corner));
            match range.0 <= range.1 {
                true => -depth(lowest(depth, range)),
                false => 0.0,
            }
        };
        along(1.0).max(along(-1.0))
    };
    let ray = |t: f64| {
        let d = [t.cos(), t.sin()];
        let at = |s: f64| scale2(d, s);
        let end = bisect(|s| 0.5 - left(at(s)).min(1.0), 0.0, 2.0 * half + 3.0, true);
        let whole = bisect(|s| left(at(s)) - level(at(s)) + 1e-13, 0.0, end, false);
        let edge = |w: f64| left(at(end - w * w)) * (end - w * w) * 2.0 * w;
        gauss_in(1, (0.0, whole), |s| level(at(s)) * s) + gauss_in(8, (0.0, (end - whole).sqrt()), edge)
    };
    let expected: f64 = (0..4)
        .map(|k| gauss_in(24, (f64::from(k) * TAU / 4.0, f64::from(k + 1) * TAU / 4.0), ray))
        .sum();
    let (all, _) = blend(&body, &[rim, upright].concat(), r, Kind::Round).unwrap();
    println!("{} {expected}", volume(&all));
    assert_sound_within(&all, expected, 1e-3);
}

/// 丸めた口は、さらに切れる。両側に分けた体積の和が、もとの体積になる。
#[test]
fn a_rounded_mouth_can_be_cut_again() {
    let post = square([2.0, 1.5, 0.0, 1.2], [0.3, -0.4]);
    let [(body, _), _] = post.bodies();
    let (whole, _) = blend(&body, &post.edges(&body, &post.rows()), 0.8, Kind::Round).unwrap();
    // 丸みの角を通る平面（縦と、口をかすめる水平）と、角に開ける穴
    let cutter = |normal: P3, far: f64| {
        let n = unit(normal);
        let plane = Frame::new(scale(n, far), sideways(n), cross(n, sideways(n)));
        let big = [solid(rect([-40.0, -40.0], [80.0, 80.0]))];
        extrude(&plane, &big, 0.0, 60.0).unwrap().0
    };
    let hole = extrude(&flat(), &[solid(circle([-4.8, -2.8], 0.6, TAU))], -1.0, 30.0);
    for tool in [
        cutter([1.0, 1.0, 0.0], -5.8),
        cutter([1.0, 0.0, 0.0], 5.0),
        cutter([0.0, 0.0, 1.0], 11.7),
        hole.unwrap().0,
    ] {
        let (inside, _) = boolean(Operation::Common, &[&whole, &tool]).unwrap();
        let (outside, _) = boolean(Operation::Cut, &[&whole, &tool]).unwrap();
        assert!(volume(&inside) > 1e-3);
        assert_sound_within(&outside, volume(&whole) - volume(&inside), 1e-6);
        assert_sound(&inside, volume(&inside));
    }
}

/// L 字の柱。
fn el(round: [f64; 6], slope: P2) -> Post {
    let corners = vec![
        [-6.0, -6.0],
        [6.0, -6.0],
        [6.0, -1.0],
        [-1.0, -1.0],
        [-1.0, 6.0],
        [-6.0, 6.0],
    ];
    Post {
        corners,
        round: round.to_vec(),
        slope,
        middle: [-3.5; 2],
    }
}

/// へこんだ角が丸いと、球はその外側を回る。
#[test]
fn a_slanting_mouth_turns_an_inner_corner() {
    for inner in [0.5, 2.0] {
        let post = el([1.5, 2.0, 1.2, inner, 1.8, 1.4], [0.3, -0.4]);
        for (body, side) in post.bodies() {
            let (rows, r) = (post.rows(), 0.7);
            let (out, _) = blend(&body, &post.edges(&body, &rows), r, Kind::Round).unwrap();
            assert_sound_within(&out, volume(&body) + side * post.removed(&rows, r), 1e-4);
        }
    }
}

/// へこんだ角が折れていると、どちらかの丸みに残る所が残る。
#[test]
fn a_slanting_mouth_folds_at_an_inner_corner() {
    let post = el([0.0; 6], [0.3, -0.4]);
    let r = 0.7;
    let beside = |k: usize, p: P2| match dot2(sub2(p, post.corners[k]), post.inward(k)) > 0.0 {
        true => post.lost(&[Part::Side(k)], r, p),
        false => f64::INFINITY,
    };
    let lost = |p: P2| {
        let outer = [0, 1, 4, 5].map(|k| beside(k, p)).into_iter().fold(0.0, f64::max);
        outer.max(beside(2, p).min(beside(3, p)))
    };
    let cut = post.total(lost);
    for (body, side) in post.bodies() {
        let (out, _) = blend(&body, &post.edges(&body, &post.rows()), r, Kind::Round).unwrap();
        assert_sound_within(&out, volume(&body) + side * cut, 1e-3);
    }
}

/// ごくわずかに折れる角でも、折れた角としてつながる。
#[test]
fn a_slanting_mouth_may_bend_only_a_little() {
    for bend in [0.1, 1e-2, 1e-3, 1e-4] {
        let mut post = square([2.0, 0.0, 0.0, 1.5], [0.3, -0.4]);
        post.corners.insert(1, [0.0, -4.0 - 6.0 * bend]);
        post.round.insert(1, 0.0);
        for (body, side) in post.bodies() {
            let (rows, r) = (post.rows(), 0.8);
            let (out, _) = blend(&body, &post.edges(&body, &rows), r, Kind::Round)
                .unwrap_or_else(|e| panic!("{bend} {side}: {e}"));
            assert_sound_within(&out, volume(&body) + side * post.removed(&rows, r), 1e-4);
        }
    }
}

/// 乱数の柱。隣の角の丸みどうしが重ならない大きさにする。
fn random_post(dice: &mut Dice, n: usize) -> Post {
    let mut corners = vec![];
    for k in 0..n {
        let t = (k as f64 + dice.roll(-0.25, 0.25)) * TAU / n as f64;
        corners.push(scale2([t.cos(), t.sin()], dice.roll(5.0, 7.5)));
    }
    let middle = corners
        .iter()
        .fold([0.0; 2], |a, &c| along2(a, c, 1.0 / n as f64));
    let mut post = Post {
        corners,
        round: vec![1.0; n],
        slope: [dice.roll(-0.5, 0.5), dice.roll(-0.5, 0.5)],
        middle,
    };
    let short = (0..n).map(|k| distance2(post.corners[k], post.corners[(k + 1) % n]));
    let short = short.fold(f64::INFINITY, f64::min);
    let round = (0..n).map(|k| {
        let own = dice.roll(0.4, 3.0);
        match dice.roll(0.0, 1.0) < 0.5 {
            true => 0.0,
            false => own.min(0.45 * short / post.turn(k).1),
        }
    });
    post.round = round.collect();
    post
}

/// 1 つの種で試した結果: (作れた数, 断った数, おかしなもの)
type Tally = (usize, usize, Vec<String>);

/// 1 つの種の柱を、縁の全部と一部で丸める。
fn try_one(seed: u64) -> Tally {
    let (mut made, mut refused, mut wrong) = (0, 0, vec![]);
    let mut dice = Dice::of(seed);
    let n = 3 + (seed % 3) as usize;
    let post = random_post(&mut dice, n);
    if (0..n).any(|k| post.turn(k).0 < 0.1) {
        return (0, 0, vec![]);
    }
    let r = dice.roll(0.1, 1.6);
    let rows = post.rows();
    let some = rows.iter().filter(|_| dice.roll(0.0, 1.0) < 0.5);
    let some: Vec<Vec<Part>> = some.cloned().collect();
    let is_part = !some.is_empty() && some.len() < rows.len();
    for picked in [Some(&rows), is_part.then_some(&some)].into_iter().flatten() {
        let room = post.room(picked, r);
        if room.abs() < 0.02 {
            continue; // ほとんど境目の形は、どちらに転んでもよい
        }
        let cut = post.removed(picked, r);
        for (body, side) in post.bodies() {
            let about = format!(
                "種 {seed} {side} {}/{} 半径 {r} 余り {room}",
                picked.len(),
                rows.len()
            );
            match blend(&body, &post.edges(&body, picked), r, Kind::Round) {
                Ok(_) if room < 0.0 && !is_part => wrong.push(format!("{about}: 収まらないのに作った")),
                Ok((out, _)) => {
                    let (own, expected) = (volume(&out), volume(&body) + side * cut);
                    if (own - expected).abs() > 1e-3 * cut {
                        wrong.push(format!("{about}: {own} != {expected}（{cut}）"));
                    }
                    let mesh = mesh(&out, 0.05).unwrap();
                    assert_watertight(&mesh);
                    // 弦の離れ × 表面積より近い
                    if (mesh_volume(&mesh) - own).abs() > 0.05 * mesh_area(&mesh) {
                        wrong.push(format!("{about}: メッシュ {} != {own}", mesh_volume(&mesh)));
                    }
                    made += 1;
                }
                Err(Error::Unsupported(_)) if room < 0.0 => refused += 1,
                Err(e) => wrong.push(format!("{about}: 断った: {e}")),
            }
        }
    }
    (made, refused, wrong)
}

/// 種を手分けして試す。
fn try_all(seeds: u64, one: impl Fn(u64) -> Tally + Sync) -> Tally {
    const HANDS: u64 = 4;
    let one = &one;
    let share = |hand: u64| (hand..seeds).step_by(HANDS as usize).map(one).collect::<Vec<_>>();
    let all: Vec<Tally> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..HANDS).map(|h| scope.spawn(move || share(h))).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    all.into_iter()
        .fold((0, 0, vec![]), |a, b| (a.0 + b.0, a.1 + b.1, [a.2, b.2].concat()))
}

/// 収まる丸みは必ず作れて理論値と合い、収まらない丸みは断る（1 周しない丸みでは、角を追い越しても作れることがある）。
#[test]
fn random_mouths_are_made_exactly_when_they_fit() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(60, |s| s.parse().unwrap());
    let (made, refused, wrong) = try_all(seeds, try_one);
    println!("作れた {made}・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
}
