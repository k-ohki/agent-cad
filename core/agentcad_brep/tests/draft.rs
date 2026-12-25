//! 倒した壁どうしが食い込む抜き勾配。体積は、高さごとの切り口の面積（カーネルを使わずに求める）を積分して比べる。

mod common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Region, Segment};
use agentcad_brep::math::*;
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::taper::taper;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, FaceId};
use common::*;

/// 0 から `to` までの積分。切り口の面積は、つながりの変わる高さの間では 2 次式なので、シンプソンの公式が正確。変わる高さは半分に
/// 割って追い詰める。
fn integral(f: &dyn Fn(f64) -> f64, to: f64) -> f64 {
    fn part(f: &dyn Fn(f64) -> f64, a: [f64; 2], m: [f64; 2], b: [f64; 2], depth: u32) -> f64 {
        let on = |x: f64| [x, f(x)];
        let (l, r) = (on((a[0] + m[0]) / 2.0), on((m[0] + b[0]) / 2.0));
        let simpson =
            |a: [f64; 2], m: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (a[1] + 4.0 * m[1] + b[1]) / 6.0;
        let halves = simpson(a, l, m) + simpson(m, r, b);
        match depth == 0 || (halves - simpson(a, m, b)).abs() < 1e-10 * (1.0 + halves.abs()) {
            true => halves,
            false => part(f, a, l, m, depth - 1) + part(f, m, r, b, depth - 1),
        }
    }
    // 粗い所だけを見て「2 次式だ」と早合点しないように、初めから分けておく
    const PARTS: usize = 16;
    let on = |x: f64| [x, f(x)];
    let step = to / PARTS as f64;
    let parts = (0..PARTS).map(|k| {
        let a = step * k as f64;
        part(f, on(a), on(a + step / 2.0), on(a + step), 30)
    });
    parts.sum()
}

/// へこんだ角のある、でたらめな多角形の柱を倒す。上の口が残れば必ず作れて体積が合い、残らなければ必ず断る。
#[test]
fn concave_posts_are_drafted_exactly() {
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
        let rate = dice.roll(0.02, 0.3);
        let split = dice.roll(0.1, 0.9) * HEIGHT;
        let body = extrude(&tilted(), &[solid(polygon(&corners))], 0.0, HEIGHT)
            .unwrap()
            .0;
        let sides: Vec<FaceId> = (0..n as u32).map(FaceId).collect();
        // 中立面が下・途中にあるときの、内へ倒す形と外へ倒す形
        for (below, angle) in [(0.0, rate), (0.0, -rate), (split, rate), (split, -rate)] {
            let corners = &corners;
            let area = |grows: bool| move |h: f64| moved_area(corners, h * rate, grows);
            let grows = angle < 0.0;
            let above = HEIGHT - below;
            let wanted = integral(&area(grows), above) + integral(&area(!grows), below);
            // 口の残らない側があるか
            let least = if grows { below } else { above };
            let mouth = moved_area(corners, least * rate, false);
            let name = format!("種 {seed} 角 {n} 傾き {angle} 中立面 {below}");
            match taper(&body, &sides, &level(below), angle.atan()) {
                Ok((out, _)) if mouth > 0.0 => {
                    tally.made += 1;
                    if (volume(&out) - wanted).abs() > 1e-7 * wanted {
                        tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                    }
                }
                Err(Error::Unsupported(_)) if mouth < 1e-6 => tally.refused += 1,
                out => tally
                    .wrong
                    .push(format!("{name}: 口 {mouth}: {:?}", out.map(|o| volume(&o.0)))),
            }
        }
    });
}

fn level(z: f64) -> Frame {
    tilted().moved_to(tilted().point([0.0; 2], z))
}

/// 立っている面。
fn upright(body: &Body) -> Vec<FaceId> {
    let is_upright = |f: &FaceId| {
        let surface = &body.faces()[f.index()].surface;
        dot(surface.normal(body.point_on(*f)), tilted().z).abs() < 0.5
    };
    (0..body.faces().len() as u32)
        .map(FaceId)
        .filter(is_upright)
        .collect()
}

/// 段やひさしのある、箱を積んだ形。どの高さの切り口も、その高さの分だけ縮む（広がる）。
#[test]
fn stacked_boxes_are_drafted_exactly() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(150, |s| s.parse().unwrap());
    try_all(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let mut tries = (0..100).map(|_| Blocks::random(&mut dice));
        let Some(blocks) = tries.find(Blocks::is_plain) else {
            return;
        };
        let rate = dice.roll(0.02, 0.4);
        let Some(body) = blocks.body() else { return };
        let stops = &blocks.stops[2];
        // 上と下の端の段が空なら、ふたの高さが変わる
        let is_used = |k: usize| blocks.full.iter().flatten().any(|row| row[k]);
        if ![0, SIDE - 1].into_iter().all(is_used) {
            return;
        }
        let split = dice.roll(0.1, 0.9) * stops[SIDE];
        for (neutral, grows) in [(0.0, false), (0.0, true), (split, false), (split, true)] {
            let slice = |z: f64| blocks.moved_slice(z, (z - neutral).abs() * rate, (z > neutral) == grows);
            let mut heights = stops.clone();
            heights.push(neutral);
            heights.sort_by(f64::total_cmp);
            let part = |w: &[f64]| {
                // 段の境をまたがないように、内側だけを見る
                let inside = |h: f64| slice((w[0] + h).clamp(w[0] + 1e-12, w[1] - 1e-12));
                if w[1] - w[0] < 1e-9 {
                    0.0
                } else {
                    integral(&inside, w[1] - w[0])
                }
            };
            let wanted: f64 = heights.windows(2).map(part).sum();
            let least = slice(1e-9).min(slice(stops[SIDE] - 1e-9));
            let name = format!("種 {seed} 傾き {rate} 中立面 {neutral} 外へ {grows}");
            let angle = if grows { -rate } else { rate };
            match taper(&body, &upright(&body), &level(neutral), angle.atan()) {
                Ok((out, _)) if least > 0.0 => {
                    tally.made += 1;
                    if (volume(&out) - wanted).abs() > 1e-6 * wanted {
                        tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                    }
                }
                Err(Error::Unsupported(_)) if least < 1e-6 => tally.refused += 1,
                out => tally.wrong.push(format!(
                    "{name}: 端 {least}: {:?} != {wanted}",
                    out.map(|o| volume(&o.0))
                )),
            }
        }
    });
}

/// 太さ `foot` の足が付いた L。
fn ell(foot: f64) -> [P2; 6] {
    [
        [0.0, 0.0],
        [30.0, 0.0],
        [30.0, foot],
        [12.0, foot],
        [12.0, 20.0],
        [0.0, 20.0],
    ]
}

/// できた形が、メッシュにしても破れず、体積が合うか。
fn assert_drafted(body: &Body, wanted: f64) {
    let v = volume(body);
    assert!((v - wanted).abs() < 1e-7 * wanted, "{v} != {wanted}");
    let fine = mesh(body, 0.005).unwrap();
    assert_watertight(&fine);
    assert!(
        (mesh_volume(&fine) - v).abs() < 2e-3 * v,
        "{} != {v}",
        mesh_volume(&fine)
    );
}

/// 勾配付きの押し出しで、足の壁どうしが途中で出会う。足だけが低くなる。
#[test]
fn a_thin_foot_ends_in_a_ridge() {
    let (rate, height) = (0.3, 12.0);
    let corners = ell(4.0);
    let (made, origins) =
        extrude_tapered(&tilted(), &[solid(polygon(&corners))], height, f64::atan(rate)).unwrap();
    assert_drafted(
        &made,
        integral(&|h| moved_area(&corners, h * rate, false), height),
    );
    assert_eq!(origins.len(), made.faces().len());
}

/// 大きな丸み（半径は動く長さより大きい）と丸穴があっても、残りの壁の食い込みは直る。
#[test]
fn rounds_and_holes_lean_along() {
    let (rate, height, r, a) = (0.2, 12.0, 6.0, 1.0);
    let corners = ell(4.0);
    // 左の 2 つの角を丸める
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let round = |center: P2, start: f64| Segment::Arc {
        center,
        radius: r,
        start,
        sweep: FRAC_PI_2,
    };
    let outer: Loop = vec![
        line([r, 0.0], corners[1]),
        line(corners[1], corners[2]),
        line(corners[2], corners[3]),
        line(corners[3], corners[4]),
        line(corners[4], [r, 20.0]),
        round([r, 20.0 - r], FRAC_PI_2),
        line([0.0, 20.0 - r], [0.0, r]),
        round([r, r], PI),
    ];
    let holes = vec![circle([6.0, 10.0], a, -TAU)];
    let made = extrude_tapered(&tilted(), &[Region { outer, holes }], height, f64::atan(rate))
        .unwrap()
        .0;
    let area = |h: f64| {
        let d = h * rate;
        moved_area(&corners, d, false) - 2.0 * (1.0 - PI / 4.0) * (r - d).powi(2) - PI * (a + d).powi(2)
    };
    assert_drafted(&made, integral(&area, height));
}

/// 足の片側だけを倒しても、足は使い切られる。倒した平面が、足の先で反対側の壁と出会う。
#[test]
fn one_wall_may_use_up_a_foot() {
    let (rate, height, foot) = (0.5, 12.0, 4.0);
    let body = extrude(&tilted(), &[solid(polygon(&ell(foot)))], 0.0, height)
        .unwrap()
        .0;
    // 外形の 3 番目の要素が、足の上の壁
    let (made, from) = taper(&body, &[FaceId(2)], &level(0.0), f64::atan(rate)).unwrap();
    // 足の切り口は 18 × (4 − h/2)。高さ 8 で無くなる
    let wanted = 12.0 * 20.0 * height + 18.0 * foot * (foot / rate) / 2.0;
    assert_drafted(&made, wanted);
    assert!(from.contains(&FaceId(2)));
    // 中立面が途中にあれば、下では足が太る
    let made = taper(&body, &[FaceId(2)], &level(2.0), f64::atan(rate))
        .unwrap()
        .0;
    let grown = 18.0 * (foot + 2.0 * rate / 2.0) * 2.0;
    let left = 18.0 * foot * (foot / rate) / 2.0;
    assert_drafted(&made, 12.0 * 20.0 * height + grown + left);
}

/// 外へ広がる押し出しで、四角い窓は途中で閉じる。外形は、頼んだ高さまで届く。
#[test]
fn a_window_may_close_on_the_way() {
    let (rate, height) = (0.25, 12.0);
    let window = [[4.0, 5.0], [7.0, 5.0], [7.0, 15.0], [4.0, 15.0]];
    let outer = ell(6.0);
    let hole = window.into_iter().rev().collect::<Vec<P2>>();
    let region = Region {
        outer: polygon(&outer),
        holes: vec![polygon(&hole)],
    };
    let made = extrude_tapered(&tilted(), &[region], height, f64::atan(-rate))
        .unwrap()
        .0;
    let area = |h: f64| moved_area(&outer, h * rate, true) - moved_area(&window, h * rate, false);
    assert_drafted(&made, integral(&area, height));
}

/// 外形のほうが途中で閉じる形は、頼まれた高さまで届かないので断る。
#[test]
fn a_post_that_closes_is_refused() {
    for corners in [
        [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
        [[0.0, 0.0], [9.0, 0.0], [9.0, 4.0], [0.0, 4.0]],
    ] {
        let made = extrude_tapered(&tilted(), &[solid(polygon(&corners))], 12.0, f64::atan(0.25));
        assert!(matches!(made, Err(Error::Unsupported(_))));
    }
}

/// 頼んだ高さが、ちょうど足の尾根の高さ。足のくさびどうしが、上の面の上の 1 本の線で触れる。
#[test]
fn a_foot_may_end_exactly_at_the_top() {
    let corners = ell(4.0);
    for rate in [0.3, 0.25] {
        let height = 2.0 / rate;
        let made = extrude_tapered(&tilted(), &[solid(polygon(&corners))], height, f64::atan(rate));
        let area = |h: f64| moved_area(&corners, h * rate, false);
        assert_drafted(&made.unwrap().0, integral(&area, height));
    }
}
