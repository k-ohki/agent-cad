//! スプライン: 曲線そのものの計算と、その断面の押し出し・回転・スイープ。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{untangled, Loop, Region, Segment};
use agentcad_brep::geom::Chain;
use agentcad_brep::math::*;
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::op::sweep::sweep;
use agentcad_brep::query::locate::{Place, Scene};
use common::*;

/// 長くて不ぞろいな曲線。
fn long(dice: &mut Dice) -> Chain {
    let mut points = vec![[0.0, 0.0]];
    for i in 1..8 {
        points.push([
            f64::from(i) * 400.0 + dice.roll(-150.0, 150.0),
            dice.roll(-300.0, 300.0),
        ]);
    }
    Chain::new(through(&points, false))
}

#[test]
fn length_and_position_are_inverse() {
    let mut dice = Dice(7);
    for _ in 0..20 {
        let c = long(&mut dice);
        for _ in 0..100 {
            let s = dice.roll(0.0, c.length());
            let spot = c.at_length(s);
            assert!((c.nearest(spot.at).s - s).abs() < 1e-9);
            // 端の先は、まっすぐ続く
            let beyond = c.at_length(c.length() + s);
            assert!((c.nearest(beyond.at).s - c.length() - s).abs() < 1e-9);
        }
    }
}

/// 折り返しの鋭い曲線では、答えの両側の目印の点のほうが、その先の点より遠いことがある。
#[test]
fn the_nearest_point_is_found_beside_a_sharp_bend() {
    let c = Chain::new(vec![
        [0.0, 26.0],
        [0.1, 16.0],
        [0.3, 6.0],
        [0.8, 4.0],
        [1.8, 0.4],
        [4.0, 21.0],
        [-1.4, 43.0],
    ]);
    for k in 0..=1000 {
        let s = c.length() * f64::from(k) / 1000.0;
        assert!((c.nearest(c.at_length(s).at).s - s).abs() < 1e-9, "{k}");
    }
}

#[test]
fn crossings_lie_on_both_curves() {
    let mut dice = Dice(11);
    for _ in 0..20 {
        let (a, b) = (long(&mut dice), long(&mut dice));
        let b = b.mapped(|[x, y]| [x + 13.0, y + 7.0]);
        let found = a.meets(&b).unwrap();
        // 細かい折れ線で、上下が入れ替わる回数を数える
        let above = |k: i32| {
            let p = a.point(a.span() * f64::from(k) / 4000.0);
            let near = b.nearest(p);
            // 端の先は、交わりに数えない
            (near.s > 0.0 && near.s < b.length()).then_some(cross2(near.along, sub2(p, near.at)) > 0.0)
        };
        let is_swap = |&k: &i32| above(k).zip(above(k + 1)).is_some_and(|(p, q)| p != q);
        let swaps = (0..4000).filter(is_swap).count();
        assert_eq!(found.len(), swaps);
        for (x, y) in found {
            assert!(distance2(a.point(x), b.point(y)) < TOLERANCE);
        }
    }
}

/// 端のそばに輪のある輪郭は、輪を切り離す。
#[test]
fn a_loop_within_one_curve_is_cut_off() {
    let curve = [
        [10.0, 0.0],
        [6.0, 8.0],
        [9.0, 11.0],
        [9.5, 8.5],
        [4.0, 9.0],
        [-10.0, 0.0],
    ];
    let parts = untangled(&arch(&curve, &[]));
    assert_eq!(parts.len(), 2);
    let whole = |l: &Loop| -> f64 {
        let part = |s: &Segment| match s {
            Segment::Spline(c) => c.area(),
            s => cross2(s.point(0.0), s.point(1.0)) / 2.0,
        };
        l.iter().map(part).sum()
    };
    let all: f64 = parts.iter().map(|(l, _)| whole(l)).sum();
    assert!((all - whole(&arch(&curve, &[]))).abs() < 1e-9);
}

/// (面積, 縦の軸まわりの 1 次モーメント)。輪郭に沿って積分する。
fn moments(outline: &Loop) -> [f64; 2] {
    let mut out = [0.0; 2];
    for s in outline {
        const PIECES: u32 = 400;
        let at = |k: u32| s.point(f64::from(k) / f64::from(PIECES));
        for k in 0..PIECES {
            // 3 点を通る放物線で近似して足す
            let half = s.point((f64::from(k) + 0.5) / f64::from(PIECES));
            let (a, b) = (at(k), at(k + 1));
            let slope = [b[1] - a[1], 4.0 * (half[1] - a[1]) - (b[1] - a[1])];
            for (power, out) in out.iter_mut().enumerate() {
                *out += gauss((0.0, 1.0), |t| {
                    let curve = |k: usize| {
                        a[k] + (4.0 * half[k] - 3.0 * a[k] - b[k]) * t
                            + 2.0 * (a[k] + b[k] - 2.0 * half[k]) * t * t
                    };
                    let rise = slope[1] + (slope[0] - slope[1]) * 2.0 * t;
                    let x = curve(0);
                    if power == 0 {
                        x * rise
                    } else {
                        x * x / 2.0 * rise
                    }
                });
            }
        }
    }
    out
}

fn outlines() -> [Loop; 3] {
    [
        blob([9.0, 1.0], &[4.0, 2.5, 3.0, 5.0, 2.0]),
        arch(
            &[[5.0, 0.0], [8.0, 2.0], [6.0, 5.0], [7.0, 9.0]],
            &[[2.0, 9.0], [2.0, 0.0]],
        ),
        // 両端が軸に着く
        arch(&[[0.0, -3.0], [4.0, -1.0], [3.0, 3.0], [0.0, 5.0]], &[]),
    ]
}

#[test]
fn smooth_outlines_are_extruded() {
    for outline in outlines() {
        let [area, _] = moments(&outline);
        let count = outline.len() + 2;
        let (body, made) = extrude(&tilted(), &[solid(outline)], -1.0, 3.0).unwrap();
        assert_close(&body, 4.0 * area);
        assert_eq!((body.faces().len(), made.len()), (count, count));
    }
    let region = Region {
        outer: blob([0.0, 0.0], &[9.0, 8.0, 10.0, 7.0]),
        holes: vec![agentcad_brep::geom::section::reversed(&blob(
            [1.0, 0.0],
            &[3.0, 2.0, 4.0],
        ))],
    };
    let area: f64 = moments(&region.outer)[0] + moments(&region.holes[0])[0];
    let (body, _) = extrude(&flat(), &[region], 0.0, 2.0).unwrap();
    assert_close(&body, 2.0 * area);
    let scene = Scene::new(&body);
    assert_eq!(scene.locate([1.0, 0.0, 1.0]).unwrap(), Place::Out);
    assert_eq!(scene.locate([6.0, 0.0, 1.0]).unwrap(), Place::In);
}

/// 突き合わせる側の積分が 1e-9 まで正確でないので、少し緩めて比べる。
#[track_caller]
fn assert_close(body: &agentcad_brep::topo::Body, expected: f64) {
    let volume = agentcad_brep::query::mass::volume(body);
    assert!((volume - expected).abs() < 1e-7 * expected, "{volume} {expected}");
    assert_sound(body, volume);
}

#[test]
fn smooth_outlines_are_revolved() {
    for outline in outlines() {
        let [_, moment] = moments(&outline);
        for angle in [TAU, 0.7, PI, 5.0] {
            let up = [[0.0, 0.0], [0.0, 1.0]];
            let (body, _) = revolve(&tilted(), &[solid(outline.clone())], up, angle).unwrap();
            assert_close(&body, moment * angle);
        }
    }
}

#[test]
fn a_smooth_section_is_swept_around_corners() {
    let ground = tilted();
    let section = blob([0.4, 0.2], &[1.5, 1.0, 1.2, 0.8]);
    let [area, moment] = moments(&section);
    let across = Frame::new(ground.origin, ground.y, ground.z); // 経路は x へ進む
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let turn = 0.9f64;
    let corner = [10.0, 0.0];
    let end = along2(corner, [turn.cos(), turn.sin()], 12.0);
    let bent = [line([0.0, 0.0], corner), line(corner, end)];
    let body = sweep(&across, &[solid(section.clone())], &ground, &bent)
        .unwrap()
        .0;
    assert_close(&body, area * 22.0 - 2.0 * moment * (turn / 2.0).tan());

    let arc = Segment::Arc {
        center: [10.0, 8.0],
        radius: 8.0,
        start: -PI / 2.0,
        sweep: 1.5,
    };
    let smooth = [bent[0].clone(), arc.clone()];
    let body = sweep(&across, &[solid(section.clone())], &ground, &smooth)
        .unwrap()
        .0;
    assert_close(&body, area * (10.0 + 8.0 * 1.5) - moment * 1.5);

    // 円弧の入る角の縁と、スプラインの経路は、まだ作らない
    let kinked = [
        line([0.0, 0.0], [9.0, 1.0]),
        Segment::Arc {
            center: [9.0, 9.0],
            radius: 8.0,
            start: -PI / 2.0,
            sweep: 1.0,
        },
    ];
    let curved = [Segment::Spline(Chain::new(through(
        &[[0.0, 0.0], [5.0, 0.0], [9.0, 3.0]],
        false,
    )))];
    for path in [&kinked[..], &curved[..]] {
        let first = path[0].point(1e-6);
        let ahead = unit(sub(ground.point(first, 0.0), ground.origin));
        let across = Frame::new(ground.origin, cross(ground.z, ahead), ground.z);
        let made = sweep(&across, &[solid(section.clone())], &ground, path);
        assert!(matches!(made, Err(Error::Unsupported(_))));
    }
}
