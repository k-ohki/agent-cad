//! 回転。体積は「断面積 × 重心の描く円の長さ」（パップスの定理）と比べる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::geom::section::{Loop, Segment};
use agentcad_brep::math::*;
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::query::locate::{Place, Scene};
use agentcad_brep::query::mass;
use agentcad_brep::topo::Body;
use common::*;

const UP: [P2; 2] = [[0.0, 0.0], [0.0, 1.0]];

fn turned(outline: Loop, angle: f64) -> Body {
    revolve(&tilted(), &[solid(outline)], UP, angle)
        .unwrap_or_else(|e| panic!("{e}"))
        .0
}

fn arc(center: P2, radius: f64, start: f64, sweep: f64) -> Segment {
    Segment::Arc {
        center,
        radius,
        start,
        sweep,
    }
}

fn line(start: P2, end: P2) -> Segment {
    Segment::Line { start, end }
}

/// 断面積 × 重心の距離。
fn check(outline: Loop, moment: f64) {
    for angle in [TAU, 0.4, 2.0, PI, 5.0] {
        let body = turned(outline.clone(), angle);
        assert_sound(&body, moment * angle);
    }
}

#[test]
fn straight_outlines() {
    check(rect([5.0, 0.0], [4.0, 6.0]), 24.0 * 7.0);
    check(rect([0.0, 0.0], [4.0, 6.0]), 24.0 * 2.0); // 軸に沿う丸棒
    let slanted = polygon(&[[1.0, 0.0], [4.0, 2.0], [2.0, 5.0]]);
    check(slanted, 6.5 * 7.0 / 3.0);
    check(polygon(&[[0.0, 0.0], [3.0, 0.0], [0.0, 4.0]]), 6.0); // 円すい
    check(polygon(&[[0.0, -3.0], [2.0, 1.0], [0.0, 4.0]]), 7.0 * 2.0 / 3.0); // 両側がとがる
}

#[test]
fn round_outlines() {
    let ball = vec![arc([0.0, 0.0], 3.0, -PI / 2.0, PI), line([0.0, 3.0], [0.0, -3.0])];
    check(ball, 18.0);
    let cap = vec![
        arc([0.0, 0.0], 3.0, 0.0, PI / 2.0),
        line([0.0, 3.0], [0.0, 0.0]),
        line([0.0, 0.0], [3.0, 0.0]),
    ];
    check(cap, 9.0);
    check(circle([5.0, 1.0], 2.0, TAU), 4.0 * PI * 5.0);
    // トーラスの外側だけ・内側だけ
    let half = |start: f64| {
        let ends = [start, start + PI].map(|t: f64| [5.0 + 2.0 * t.cos(), 2.0 * t.sin()]);
        vec![arc([5.0, 0.0], 2.0, start, PI), line(ends[1], ends[0])]
    };
    let shift = 2.0 * 4.0 / (3.0 * PI) * 2.0 / 2.0;
    check(half(-PI / 2.0), 2.0 * PI * (5.0 + shift));
    check(half(PI / 2.0), 2.0 * PI * (5.0 - shift));
    // 軸をまたぐ円の、右にある部分（レモンとりんご）
    for center in [-1.0, 1.0f64] {
        let (r, top) = (2.0f64, 3f64.sqrt());
        let a = (-center / r).acos();
        let outline = vec![arc([center, 0.0], r, -a, 2.0 * a), line([0.0, top], [0.0, -top])];
        let area = r * r * (a - a.sin() * a.cos());
        check(outline, area * center + 2.0 / 3.0 * (r * a.sin()).powi(3));
    }
}

/// 穴のある断面と、軸の反対側・逆向きの軸でも同じ形になる。
#[test]
fn the_side_of_the_axis_does_not_matter() {
    let region = agentcad_brep::geom::section::Region {
        outer: rect([5.0, 0.0], [4.0, 6.0]),
        holes: vec![circle([7.0, 3.0], 1.0, -TAU)],
    };
    for angle in [1.5, TAU] {
        for axis in [
            UP,
            [[0.0, 3.0], [0.0, -3.0]],
            [[20.0, 0.0], [20.0, 1.0]],
            [[0.0, 8.0], [1.0, 8.0]],
        ] {
            let (body, origins) = revolve(&flat(), std::slice::from_ref(&region), axis, angle).unwrap();
            let lever = match axis[0] {
                [_, 8.0] => 5.0,
                [x, _] => (7.0 - x).abs(),
            };
            assert_sound(&body, angle * lever * (24.0 - PI));
            assert_eq!(origins.len(), if angle == TAU { 5 } else { 7 });
        }
    }
    let across = revolve(&flat(), &[solid(rect([-1.0, 0.0], [3.0, 1.0]))], UP, TAU);
    assert!(across.is_err());
}

/// 中と外の判定を、断面の側の答えと比べる。
#[test]
fn points_are_inside_or_outside() {
    let mut dice = Dice(11);
    let outline = vec![
        arc([0.0, 0.0], 5.0, -PI / 2.0, PI / 2.0),
        arc([6.0, 0.0], 1.0, PI, PI),
        line([7.0, 0.0], [7.0, 2.0]),
        line([7.0, 2.0], [3.0, 5.0]),
        line([3.0, 5.0], [0.0, 5.0]),
        line([0.0, 5.0], [0.0, -5.0]),
    ];
    let region = |r: f64, z: f64| -> bool {
        let ball = z < 0.0 && r.hypot(z) < 5.0;
        let ring = z < 0.0 && (r - 6.0).hypot(z) < 1.0;
        ball || ring
            || (0.0..5.0).contains(&z) && r < 7.0 && (z < 2.0 || (r - 3.0) / 4.0 + (z - 2.0) / 3.0 < 1.0)
    };
    for angle in [TAU, 2.5] {
        let body = revolve(&flat(), &[solid(outline.clone())], UP, angle).unwrap().0;
        let scene = Scene::new(&body);
        for _ in 0..3000 {
            let p = [dice.roll(-8.0, 8.0), dice.roll(-6.0, 6.0), dice.roll(-8.0, 8.0)];
            // y が軸。x から −z へ回る
            let turn = (-p[2]).atan2(p[0]).rem_euclid(TAU);
            let expected = region(p[0].hypot(p[2]), p[1]) && turn < angle;
            let found = scene.locate(p).unwrap();
            assert_eq!(found == Place::In, expected, "{p:?} {found:?}");
        }
    }
}

/// 管と同じ太さの丸棒が、管の中心に刺さる。2 つの面が 2 点で接し、交線はそこで交差する。
#[test]
fn a_rod_as_thick_as_the_ring_it_enters() {
    let (major, minor) = (9.0, 1.5);
    let ground = tilted();
    let ring = turned(circle([major, 0.0], minor, TAU), TAU);
    // 輪の軸は断面の平面の y。輪の平面に直角・輪の中心を向く・斜め
    for (x, y) in [
        ([1.0, 0.0], [0.0, 1.0]),
        ([0.0, 1.0], [1.0, 0.0]),
        ([0.6, 0.8], [0.8, -0.6]),
    ] {
        let (out, up) = (ground.x, ground.y);
        let dir = |[a, b]: P2| add(scale(out, a), scale(up, b));
        let center = ground.point([major, 0.0], 0.0);
        let plane = Frame::new(center, dir(x), cross(dir(y), dir(x)));
        let (rod, _) = extrude(&plane, &[solid(circle([0.0, 0.0], minor, TAU))], 0.0, 5.0).unwrap();
        let of = |operation| {
            let made = boolean(operation, &[&ring, &rod]).unwrap_or_else(|e| panic!("{x:?} {e}"));
            mass::volume(&made.0)
        };
        let (common, a, b) = (of(Operation::Common), mass::volume(&ring), mass::volume(&rod));
        assert!(common > 0.0 && common < b);
        assert!((of(Operation::Cut) + common - a).abs() < 1e-7 * a, "{x:?}");
        assert!((of(Operation::Union) + common - a - b).abs() < 1e-7 * a, "{x:?}");
    }
}

/// 輪の形の平らな面では、断面をどちら向きに回っても、外形の輪が先頭に来る。
#[test]
fn the_outline_of_a_washer_comes_first() {
    let body = turned(rect([3.0, 0.0], [5.0, 2.0]), TAU);
    let size = |c: &agentcad_brep::topo::Coedge| {
        let e = body.edge(c.edge);
        distance(e.point(0.0), e.point(0.5))
    };
    let flat = body
        .faces()
        .iter()
        .filter(|f| matches!(f.surface, agentcad_brep::geom::Surface::Plane(_)));
    let sizes: Vec<Vec<f64>> = flat
        .map(|f| f.loops.iter().map(|l| size(&l[0])).collect())
        .collect();
    assert_eq!(sizes.len(), 2);
    assert!(sizes.iter().all(|s| s.len() == 2 && s[0] > s[1]), "{sizes:?}");
}
