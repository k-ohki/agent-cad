//! 外形の壁どうしが食い込むシェル。芯の大きさは、カーネルを使わずに求めて比べる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::Segment;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::op::shell::shell;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, EdgeId, FaceId};
use common::*;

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
