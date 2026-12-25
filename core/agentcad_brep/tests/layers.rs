//! 外形の壁どうしが食い込むシェル。芯の大きさは、カーネルを使わずに求めて比べる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::Segment;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::op::shell::shell;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, EdgeId, FaceId};
use common::*;

/// 試した結果の数。
#[derive(Default)]
struct Tally {
    made: u32,
    refused: u32,
    wrong: Vec<String>,
}

/// 種を手分けして試し、おかしなものが無く、作れる形も断る形も十分に試したことを確かめる。
fn try_all(seeds: u64, trial: impl Fn(u64, &mut Tally) + Sync) {
    const HANDS: u64 = 8;
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let hands = (0..HANDS).map(|hand| {
            let trial = &trial;
            scope.spawn(move || {
                let mut tally = Tally::default();
                (hand..seeds)
                    .step_by(HANDS as usize)
                    .for_each(|seed| trial(seed, &mut tally));
                tally
            })
        });
        let hands: Vec<_> = hands.collect();
        hands.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let made: u32 = tallies.iter().map(|t| t.made).sum();
    let refused: u32 = tallies.iter().map(|t| t.refused).sum();
    let wrong: Vec<String> = tallies.into_iter().flat_map(|t| t.wrong).collect();
    println!("作れた {made}・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    assert!(made > 100 && refused > 0, "どちらも試す");
}

const SIDE: usize = 3;

/// 箱を積んだ形。どのます目に材料があるかと、ます目の境の位置。
struct Blocks {
    full: [[[bool; SIDE]; SIDE]; SIDE],
    stops: [Vec<f64>; 3],
}

impl Blocks {
    fn random(dice: &mut Dice) -> Blocks {
        let mut full = [[[false; SIDE]; SIDE]; SIDE];
        full.iter_mut()
            .flatten()
            .flatten()
            .for_each(|c| *c = dice.roll(0.0, 1.0) < 0.6);
        let stops = [0, 1, 2].map(|_| {
            let mut at = 0.0;
            let steps = (0..SIDE).map(|_| {
                at += dice.roll(1.0, 6.0);
                at
            });
            std::iter::once(0.0).chain(steps.collect::<Vec<_>>()).collect()
        });
        Blocks { full, stops }
    }

    fn is_full(&self, [i, j, k]: [i32; 3]) -> bool {
        let n = SIDE as i32;
        [i, j, k].iter().all(|v| (0..n).contains(v)) && self.full[i as usize][j as usize][k as usize]
    }

    /// 縁や角だけで触れ合う所が無いか。
    fn is_plain(&self) -> bool {
        let n = SIDE as i32;
        let near = |[i, j, k]: [i32; 3]| {
            [0, 1, 2, 3, 4, 5, 6, 7].map(|b| self.is_full([i + (b & 1), j + (b >> 1 & 1), k + (b >> 2 & 1)]))
        };
        // 角のまわりの 8 ますで、材料も空気も、それぞれ面でつながっている
        let is_joined = |cells: [bool; 8], kind: bool| {
            let own: Vec<usize> = (0..8).filter(|&b| cells[b] == kind).collect();
            let Some(&first) = own.first() else { return true };
            let mut seen = vec![first];
            let mut at = 0;
            while at < seen.len() {
                let b = seen[at];
                seen.extend(
                    (0..3)
                        .map(|k| b ^ (1 << k))
                        .filter(|c| own.contains(c) && !seen.contains(c))
                        .collect::<Vec<_>>(),
                );
                at += 1;
            }
            seen.len() == own.len()
        };
        let all = (-1..n).flat_map(|i| (-1..n).flat_map(move |j| (-1..n).map(move |k| [i, j, k])));
        all.map(near).all(|c| is_joined(c, true) && is_joined(c, false))
    }

    fn body(&self) -> Option<Body> {
        let mut boxes = Vec::new();
        for (i, plate) in self.full.iter().enumerate() {
            for (j, row) in plate.iter().enumerate() {
                for k in (0..SIDE).filter(|&k| row[k]) {
                    let [x, y, z] = &self.stops;
                    let outline = rect([x[i], y[j]], [x[i + 1] - x[i], y[j + 1] - y[j]]);
                    boxes.push(extrude(&tilted(), &[solid(outline)], z[k], z[k + 1]).unwrap().0);
                }
            }
        }
        let all: Vec<&Body> = boxes.iter().collect();
        (!all.is_empty()).then(|| boolean(Operation::Union, &all).unwrap().0)
    }

    /// 1 辺 2t の立方体が、中にすっぽり入る点（`grows` なら、材料に触れる点）の集まりの体積。
    fn moved(&self, t: f64, grows: bool) -> f64 {
        let cuts = self.stops.clone().map(|s| {
            let mut all: Vec<f64> = s.iter().flat_map(|v| [v - t, v + t]).collect();
            all.sort_by(f64::total_cmp);
            all
        });
        let cells = |axis: usize, p: f64| -> Vec<i32> {
            let s = &self.stops[axis];
            let at = |v: f64| s.iter().filter(|&&x| x < v).count() as i32 - 1;
            (at(p - t)..=at(p + t)).collect()
        };
        let mut sum = 0.0;
        for x in cuts[0].windows(2) {
            for y in cuts[1].windows(2) {
                for z in cuts[2].windows(2) {
                    let size: f64 = [x, y, z].iter().map(|w| w[1] - w[0]).product();
                    if size < 1e-12 {
                        continue;
                    }
                    let [a, b, c] = [x, y, z].map(|w| (w[0] + w[1]) / 2.0);
                    let (a, b, c) = (cells(0, a), cells(1, b), cells(2, c));
                    let mut all = a
                        .iter()
                        .flat_map(|&i| b.iter().flat_map(move |&j| [(i, j)]).collect::<Vec<_>>());
                    let is_full = |(i, j): (i32, i32)| {
                        let mut row = c.iter().map(|&k| self.is_full([i, j, k]));
                        if grows {
                            row.any(|f| f)
                        } else {
                            row.all(|f| f)
                        }
                    };
                    let is_in = if grows { all.any(is_full) } else { all.all(is_full) };
                    if is_in {
                        sum += size;
                    }
                }
            }
        }
        sum
    }
}

/// 箱を積んだ形のシェル。芯は「1 辺 2t の立方体が入る所」。芯が残れば必ず作れ、残らなければ必ず断る。
#[test]
fn stacked_boxes_are_hollowed_exactly() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(150, |s| s.parse().unwrap());
    try_all(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let mut tries = (0..100).map(|_| Blocks::random(&mut dice));
        let Some(blocks) = tries.find(Blocks::is_plain) else {
            return;
        };
        let t = dice.roll(0.2, 3.0);
        let Some(body) = blocks.body() else { return };
        let own = volume(&body);
        for grows in [false, true] {
            let core = blocks.moved(t, grows);
            let wanted = (own - core).abs();
            let name = format!("種 {seed} 厚さ {t} 外へ {grows}");
            match shell(&body, &[], if grows { t } else { -t }) {
                Ok((out, _)) if core > 0.0 => {
                    tally.made += 1;
                    if (volume(&out) - wanted).abs() > 1e-9 * own {
                        tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                    }
                }
                Err(Error::Unsupported(_)) if core == 0.0 => tally.refused += 1,
                out => tally
                    .wrong
                    .push(format!("{name}: 芯 {core}: {:?}", out.map(|o| volume(&o.0)))),
            }
        }
    });
}

/// 平面の多角形（反時計回り）から、辺ごとの帯と、すき間の開く角の凧形を引いた（足した）面積。帯は辺に直角に `t` の幅。
///
/// 縦の線で細かく分けると、どの短冊の中でも切り口の長さはまっすぐ変わるので、真ん中の長さ × 幅で正確に求まる。
fn moved_area(corners: &[P2], t: f64, grows: bool) -> f64 {
    let n = corners.len();
    let way = if grows { -t } else { t };
    let side = |k: usize| [corners[k % n], corners[(k + 1) % n]];
    let inward = |[a, b]: [P2; 2]| {
        let d = unit2(sub2(b, a));
        [-d[1] * way, d[0] * way]
    };
    let mut bands: Vec<Vec<P2>> = Vec::new();
    for k in 0..n {
        let (one, two) = (side(k + n - 1), side(k));
        let (m, l) = (inward(one), inward(two));
        let [a, b] = two;
        bands.push(vec![a, b, along2(b, l, 1.0), along2(a, l, 1.0)]);
        let turn = cross2(sub2(one[1], one[0]), sub2(two[1], two[0]));
        if (turn > 0.0) == grows {
            // 2 本の離した線の出会う点は、両方の法線の向きに同じだけ離れている
            let both = [m[0] + l[0], m[1] + l[1]];
            let tip = along2(a, both, 2.0 * t * t / dot2(both, both));
            bands.push(vec![a, along2(a, m, 1.0), tip, along2(a, l, 1.0)]);
        }
    }
    let edges: Vec<[P2; 2]> = (bands.iter())
        .chain([&corners.to_vec()])
        .flat_map(|c| sides(c))
        .collect();
    let mut stops: Vec<f64> = edges.iter().map(|e| e[0][0]).collect();
    for (i, [a, b]) in edges.iter().enumerate() {
        for [c, d] in &edges[..i] {
            let (u, v) = (sub2(*b, *a), sub2(*d, *c));
            let s = cross2(sub2(*c, *a), v) / cross2(u, v);
            if (0.0..=1.0).contains(&s) {
                stops.push(a[0] + u[0] * s);
            }
        }
    }
    stops.sort_by(f64::total_cmp);
    let mut area = 0.0;
    for w in stops.windows(2) {
        let x = (w[0] + w[1]) / 2.0;
        if w[1] - w[0] < 1e-13 {
            continue;
        }
        let crossings = |c: &[P2]| {
            let mut at: Vec<f64> = sides(c)
                .iter()
                .filter(|[a, b]| (a[0] < x) != (b[0] < x))
                .map(|[a, b]| a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]))
                .collect();
            at.sort_by(f64::total_cmp);
            at
        };
        let own = crossings(corners);
        let cut: Vec<Vec<f64>> = bands.iter().map(|b| crossings(b)).collect();
        let mut all: Vec<f64> = own.iter().chain(cut.iter().flatten()).copied().collect();
        all.sort_by(f64::total_cmp);
        let is_in = |c: &[f64], y: f64| c.iter().filter(|&&v| v < y).count() % 2 == 1;
        for h in all.windows(2) {
            let y = (h[0] + h[1]) / 2.0;
            let banded = cut.iter().any(|c| is_in(c, y));
            if if grows {
                is_in(&own, y) || banded
            } else {
                is_in(&own, y) && !banded
            } {
                area += (h[1] - h[0]) * (w[1] - w[0]);
            }
        }
    }
    area
}

/// へこんだ角のある、でたらめな多角形の柱のシェル。芯が残れば必ず作れて体積が合い、残らなければ必ず断る。
#[test]
fn concave_posts_are_hollowed_exactly() {
    const HEIGHT: f64 = 12.0;
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(300, |s| s.parse().unwrap());
    try_all(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let n = dice.roll(4.0, 9.99) as usize;
        let corner = |k: usize| {
            let r = dice.roll(2.0, 12.0);
            let a = TAU * (k as f64 + dice.roll(0.0, 0.7)) / n as f64;
            [r * a.cos(), r * a.sin()]
        };
        let corners: Vec<P2> = (0..n).map(corner).collect();
        if !holds(&corners, [0.0; 2], 0.1) {
            return;
        }
        let t = dice.roll(0.2, 2.5);
        let body = extrude(&tilted(), &[solid(polygon(&corners))], 0.0, HEIGHT)
            .unwrap()
            .0;
        let top = FaceId(body.faces().len() as u32 - 1);
        let own = volume(&body);
        for (grows, open) in [(false, false), (false, true), (true, false), (true, true)] {
            let core = moved_area(&corners, t, grows);
            let ends = if open { 1.0 } else { 2.0 };
            let long = if grows {
                HEIGHT + ends * t
            } else {
                HEIGHT - ends * t
            };
            let wanted = (own - core * long).abs();
            let name = format!("種 {seed} 角 {n} 厚さ {t} 外へ {grows} 口 {open}");
            let opened: &[FaceId] = if open { &[top] } else { &[] };
            match shell(&body, opened, if grows { t } else { -t }) {
                Ok((out, _)) if core > 0.0 => {
                    tally.made += 1;
                    if (volume(&out) - wanted).abs() > 1e-8 * own {
                        tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                    }
                }
                Err(Error::Unsupported(_)) if core < 1e-6 => tally.refused += 1,
                out => tally
                    .wrong
                    .push(format!("{name}: 芯 {core}: {:?}", out.map(|o| volume(&o.0)))),
            }
        }
    });
}

/// 2 つの丸い頭を細い首でつないだ板。首は芯に残らず、丸い芯が 2 つに分かれる。
#[test]
fn a_thin_neck_parts_the_core_in_two() {
    let (radius, half, reach, height, t) = (6.0, 1.0, 10.0, 8.0, 1.5);
    let from = f64::asin(half / radius);
    let foot = reach - radius * from.cos();
    let head = |side: f64| Segment::Arc {
        center: [side * reach, 0.0],
        radius,
        start: if side > 0.0 { PI + from } else { from },
        sweep: TAU - 2.0 * from,
    };
    let line = |y: f64| Segment::Line {
        start: [y.signum() * foot, y],
        end: [-y.signum() * foot, y],
    };
    let bone = vec![head(1.0), line(half), head(-1.0), line(-half)];
    let body = extrude(&tilted(), &[solid(bone)], 0.0, height).unwrap().0;
    let (out, _) = shell(&body, &[], -t).unwrap();
    let core = PI * (radius - t).powi(2);
    // 首の壁は互いを通り越すので、頭の芯は丸のまま残る
    let lost = volume(&body) - volume(&out);
    let sound = 2.0 * core * (height - 2.0 * t);
    assert!((lost - sound).abs() < 1e-8 * sound, "{lost} != {sound}");
    assert_eq!(out.shells().len(), 3, "外と、2 つの中空");
}

/// 2 枚の円板を軸でつないだ糸巻き。軸や円板が芯に残らない厚さでくり抜く（外へなら、間の溝を埋める）。
#[test]
fn spools_are_hollowed_wherever_there_is_room() {
    let spool = |big: f64, thin: f64, thick: f64, height: f64| {
        let half = polygon(&[
            [0.0, 0.0],
            [big, 0.0],
            [big, thick],
            [thin, thick],
            [thin, height - thick],
            [big, height - thick],
            [big, height],
            [0.0, height],
        ]);
        revolve(&tilted(), &[solid(half)], [[0.0, 0.0], [0.0, 1.0]], TAU)
            .unwrap()
            .0
    };
    let check = |body: &Body, t: f64, inside: f64| {
        let (out, _) = shell(body, &[], t).unwrap();
        assert_sound(&out, (volume(body) - inside).abs());
    };
    let t = 1.5;
    // 細い軸: 円板ごとの芯が残る
    check(&spool(8.0, 1.0, 5.0, 14.0), -t, 2.0 * PI * 6.5f64.powi(2) * 2.0);
    // 薄い円板: 軸の芯だけが残る
    check(&spool(8.0, 5.0, 2.0, 14.0), -t, PI * 3.5f64.powi(2) * 11.0);
    // 外へ: 幅 2 の溝は埋まる
    check(&spool(8.0, 5.0, 6.0, 14.0), t, PI * 9.5f64.powi(2) * 17.0);
}

/// 半分に切った糸巻き。へこんだ半円の縁に沿って、棒も半周する。
#[test]
fn half_a_spool_keeps_the_core_of_its_shaft() {
    let (big, thin, thick, height, t) = (9.0, 6.0, 2.0, 14.0, 1.5);
    let half = polygon(&[
        [0.0, 0.0],
        [big, 0.0],
        [big, thick],
        [thin, thick],
        [thin, height - thick],
        [big, height - thick],
        [big, height],
        [0.0, height],
    ]);
    let body = revolve(&tilted(), &[solid(half)], [[0.0, 0.0], [0.0, 1.0]], PI)
        .unwrap()
        .0;
    let (out, _) = shell(&body, &[], -t).unwrap();
    // 半径 4.5 の円を、切り口から 1.5 離れた線で切った弓形
    let r = thin - t;
    let core = (r * r * (t / r).acos() - t * (r * r - t * t).sqrt()) * (height - 2.0 * t);
    assert_sound(&out, volume(&body) - core);
}

/// 縦の角と上の縁を丸めた L。厚さより小さい丸みは、芯には残らない。
#[test]
fn small_rounds_do_not_reach_the_core() {
    let corners = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 3.0],
        [8.0, 3.0],
        [8.0, 16.0],
        [0.0, 16.0],
    ];
    let (height, t) = (10.0, 2.0);
    let sharp = extrude(&tilted(), &[solid(polygon(&corners))], 0.0, height)
        .unwrap()
        .0;
    let frame = tilted();
    let at = |p: P3| frame.local(p);
    let round = |body: &Body, is_picked: &dyn Fn(P3, P3) -> bool| {
        let all = (0..body.edges().len() as u32).map(EdgeId);
        let picked: Vec<EdgeId> = all
            .filter(|&e| is_picked(at(body.edge(e).point(0.0)), at(body.edge(e).point(1.0))))
            .collect();
        assert!(!picked.is_empty());
        blend(body, &picked, 0.7, Kind::Round).unwrap().0
    };
    let is_notch = |p: P3| (p[0] - 8.0).abs() < 1e-6 && (p[1] - 3.0).abs() < 1e-6;
    let posts = round(&sharp, &|p, q| (p[2] - q[2]).abs() > 1.0 && !is_notch(p));
    let soft = round(&posts, &|p, q| p[2] > height - 1e-6 && q[2] > height - 1e-6);
    let core = moved_area(&corners, t, false) * (height - 2.0 * t);
    assert!(core > 0.0);
    for body in [&sharp, &posts, &soft] {
        let (out, _) = shell(body, &[], -t).unwrap();
        let lost = volume(body) - volume(&out);
        assert!((lost - core).abs() < 1e-8 * core, "{lost} != {core}");
        assert_watertight(&mesh(&out, 0.05).unwrap());
    }
}

/// 勾配の付いた L の、口を開けたシェル。どの高さの切り口でも、壁の厚さは t / cos θ。
#[test]
fn leaning_walls_may_run_into_each_other() {
    let corners = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 5.0],
        [9.0, 5.0],
        [9.0, 16.0],
        [0.0, 16.0],
    ];
    let (height, t) = (10.0, 2.0);
    for angle in [0.1f64, -0.05] {
        let body = extrude_tapered(&tilted(), &[solid(polygon(&corners))], height, angle)
            .unwrap()
            .0;
        let frame = tilted();
        let level = |f: &FaceId| {
            let mut all = body.faces()[f.index()].loops.iter().flatten();
            all.all(|c| (frame.local(body.edge(c.edge).point(0.5))[2] - height).abs() < 1e-6)
        };
        let top = (0..body.faces().len() as u32).map(FaceId).find(level).unwrap();
        let (out, _) = shell(&body, &[top], -t).unwrap();
        // 高さ z の切り口は、辺を z tan θ だけ内側へ動かした L
        let core = |z: f64| {
            let by = z * angle.tan();
            let [w, h] = [20.0 - by, 16.0 - by];
            let [x, y] = [9.0 - by, 5.0 - by];
            let outline = [[by, by], [w, by], [w, y], [x, y], [x, h], [by, h]];
            moved_area(&outline, t / angle.cos(), false)
        };
        let part = |k: i32| {
            let at = |k: i32| t + (height - t) * f64::from(k) / 400.0;
            gauss((at(k), at(k + 1)), core)
        };
        let core: f64 = (0..400).map(part).sum();
        let lost = volume(&body) - volume(&out);
        assert!((lost - core).abs() < 1e-5 * core, "{angle}: {lost} != {core}");
    }
}
