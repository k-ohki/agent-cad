//! 押し出しを外から確かめる。正しさは、公式で求めた値・メッシュ・位相の 3 つの別の道で突き合わせる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{area, Region, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::outline::Origin;
use agentcad_brep::query::mass;
use agentcad_brep::query::mesh::mesh;
use common::*;

#[test]
fn a_plate_with_a_hole_is_exact_wherever_it_is() {
    let plate = Region {
        outer: rect([0.0, 0.0], [10.0, 6.0]),
        holes: vec![circle([5.0, 3.0], 2.0, -TAU)],
    };
    for plane in [flat(), tilted()] {
        for (from, to) in [(0.0, 2.0), (-7.0, -5.0)] {
            let (body, origins) = extrude(&plane, std::slice::from_ref(&plate), from, to).unwrap();
            assert_eq!(
                (body.vertices().len(), body.edges().len(), body.faces().len()),
                (10, 14, 7)
            );
            assert_sound(&body, (60.0 - 4.0 * PI) * 2.0);
            // 由来: 端面の高さと、穴の壁
            for (face, origin) in body.faces().iter().zip(&origins) {
                let start = body.vertex(body.ends(face.loops[0][0])[0]);
                match origin {
                    Origin::Bottom { .. } => assert!((plane.local(start)[2] - from).abs() < 1e-9),
                    Origin::Top { .. } => assert!((plane.local(start)[2] - to).abs() < 1e-9),
                    Origin::Side { outline, .. } => {
                        let round = matches!(face.surface, Surface::Cylinder(_));
                        assert_eq!((round, face.flipped), (*outline == 1, *outline == 1));
                    }
                }
            }
        }
    }
}

/// 線と円弧がなめらかにつながる長穴。円弧がとても大きくても、つなぎ目を交差と取り違えない。
#[test]
fn slots_of_any_size_are_accepted() {
    for r in [0.01, 1.0, 100.0, 40_000.0] {
        let arc = |x: f64, start: f64| Segment::Arc {
            center: [x, 0.0],
            radius: r,
            start,
            sweep: PI,
        };
        let line = |a: P2, b: P2| Segment::Line { start: a, end: b };
        let l = 3.0 * r;
        let slot = vec![
            line([0.0, -r], [l, -r]),
            arc(l, -PI / 2.0),
            line([l, r], [0.0, r]),
            arc(0.0, PI / 2.0),
        ];
        let (body, _) = extrude(&tilted(), &[solid(slot)], 0.0, r).unwrap();
        let volume = (PI * r * r + 2.0 * r * l) * r;
        assert!((mass::volume(&body) - volume).abs() < 1e-7 * volume);
        assert_watertight(&mesh(&body, 1e-3 * r).unwrap());
    }
}

#[test]
fn separate_regions_become_separate_shells() {
    let regions = [
        solid(rect([0.0, 0.0], [1.0, 1.0])),
        solid(circle([5.0, 0.0], 1.0, TAU)),
    ];
    let (body, _) = extrude(&flat(), &regions, 0.0, 3.0).unwrap();
    assert_eq!(body.shells().iter().map(Vec::len).collect::<Vec<_>>(), [6, 3]);
    assert_sound(&body, 3.0 + 3.0 * PI);
}

/// 重なる・接する・自分と交わる断面は、整理して 1 つの立体にする。
#[test]
fn untidy_outlines_are_tidied() {
    let square = |at: P2| solid(rect(at, [10.0, 10.0]));
    let made = |regions: &[Region]| extrude(&flat(), regions, 0.0, 1.0).unwrap();
    // 重なる・辺で接する・角で接する
    for (at, area, faces) in [
        ([5.0, 5.0], 175.0, 10),
        ([10.0, 0.0], 200.0, 6),
        ([10.0, 10.0], 200.0, 12),
    ] {
        let (body, origins) = made(&[square([0.0, 0.0]), square(at)]);
        assert_sound(&body, area);
        assert_eq!((body.faces().len(), origins.len()), (faces, faces), "{at:?}");
    }
    let tangent = solid(circle([15.0, 5.0], 5.0, TAU));
    assert_sound(&made(&[square([0.0, 0.0]), tangent]).0, 100.0 + 25.0 * PI);
    // 外形に内側から接する穴
    let holed = Region {
        outer: rect([0.0, 0.0], [10.0, 10.0]),
        holes: vec![circle([5.0, 2.0], 2.0, -TAU)],
    };
    let (body, origins) = made(&[holed]);
    assert_sound(&body, 100.0 - 4.0 * PI);
    let walls = origins
        .iter()
        .filter(|o| matches!(o, Origin::Side { outline: 1, .. }));
    assert_eq!(walls.count(), 1);
    // 8 の字: 裏返った側は捨てる。行って戻るひげは消える
    let bow = polygon(&[[0.0, 0.0], [4.0, 0.0], [0.0, 3.0], [4.0, 4.0], [0.0, 4.0]]);
    let (body, _) = made(&[solid(bow)]);
    assert!(mass::volume(&body) > 0.0);
    let spike = polygon(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [4.0, 1.0], [0.0, 1.0]]);
    let (body, _) = made(&[solid(spike)]);
    assert_sound(&body, 4.0);
    assert_eq!(body.faces().len(), 6);
}

#[test]
fn outlines_that_are_not_a_shape_are_refused() {
    let mut open = rect([0.0, 0.0], [1.0, 1.0]);
    open.pop();
    let backwards = polygon(&[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
    for outline in [open, backwards] {
        let error = extrude(&flat(), &[solid(outline)], 0.0, 1.0).unwrap_err();
        assert!(matches!(error, Error::Invalid(_)));
    }
    let square = solid(rect([0.0, 0.0], [10.0, 10.0]));
    let flat_one = extrude(&flat(), &[square], 1.0, 1.0);
    assert!(matches!(flat_one, Err(Error::Invalid(_))));
}

/// でたらめな凹んだ多角形に、でたらめな穴を並べた 120 個の形。
#[test]
fn random_shapes_are_sound() {
    let mut dice = Dice(20_261_224);
    for round in 0..120 {
        let n = 3 + (dice.roll(0.0, 30.0) as usize);
        let star = |i: usize, r: f64| {
            let a = TAU * i as f64 / n as f64;
            [r * a.cos(), r * a.sin()]
        };
        let outer = polygon(&(0..n).map(|i| star(i, dice.roll(40.0, 90.0))).collect::<Vec<_>>());
        // 三角形（内接円の半径 20 以上）でも必ず中に入る大きさの格子に、円と多角形の穴を置く
        let mut holes = Vec::new();
        for i in 0..9 {
            let at = [f64::from(i % 3 - 1) * 8.0, f64::from(i / 3 - 1) * 8.0];
            let r = dice.roll(0.5, 3.5);
            match dice.roll(0.0, 3.0) as usize {
                0 => holes.push(circle(at, r, -TAU)),
                1 => {
                    let m = 3 + (dice.roll(0.0, 5.0) as usize);
                    let corner = |k: usize| {
                        let a = -TAU * k as f64 / m as f64;
                        [at[0] + r * a.cos(), at[1] + r * a.sin()]
                    };
                    holes.push(polygon(&(0..m).map(corner).collect::<Vec<_>>()));
                }
                _ => {}
            }
        }
        let region = Region { outer, holes };
        let expected: f64 = region.loops().map(area).sum::<f64>() * 12.0;
        let plane = if round % 2 == 0 { flat() } else { tilted() };
        let (body, _) = extrude(&plane, &[region], -4.0, 8.0).unwrap();
        assert_sound(&body, expected);
    }
}

/// 曲がりの違う 2 つの円弧が 1 点で接する、先のとがった三日月。先のそばでも、縁の折れ線どうしが交差してはいけない。
#[test]
fn a_crescent_is_meshed_to_its_tip() {
    let arc = |radius: f64, start: f64, sweep: f64| Segment::Arc {
        center: [radius, 0.0],
        radius,
        start,
        sweep,
    };
    // 折れ線は、内側が 12.4° ずつ（5 つ）、外側が 15° ずつ（3 つ）。曲がりのゆるい外側のほうが、先では内側へ出てしまう
    let (near, far) = (62f64.to_radians(), 45f64.to_radians());
    let end = |r: f64, turn: f64| [r - r * turn.cos(), r * turn.sin()];
    let (p, q) = (end(50.0, near), end(60.0, far));
    let crescent = vec![
        arc(50.0, PI, -near),
        Segment::Line { start: p, end: q },
        arc(60.0, PI - far, far),
    ];
    let (body, _) = extrude(&flat(), &[solid(crescent)], 0.0, 1.0).unwrap();
    // 三角形と、2 つの弓形
    let bow = |r: f64, turn: f64| r * r * (turn - turn.sin()) / 2.0;
    assert_sound(&body, cross2(p, q) / 2.0 + bow(60.0, far) - bow(50.0, near));
    for chord in [0.01, 0.1, 1.0, 10.0] {
        assert_watertight(&mesh(&body, chord).unwrap());
    }
}

/// 平らな面の三角形は、どの内側の辺でも、向かい合う 2 つの角の和が 180° を超えない（ドロネーの条件）。
/// 針のように細い三角形があると、画面で点が抜ける。
#[test]
fn flat_faces_have_no_needles() {
    let plate = Region {
        outer: rect([0.0, 0.0], [60.0, 40.0]),
        holes: vec![circle([15.0, 20.0], 8.75, -TAU), circle([45.0, 20.0], 8.75, -TAU)],
    };
    let (body, _) = extrude(&flat(), &[plate], 0.0, 10.0).unwrap();
    let mesh = mesh(&body, 0.07).unwrap();
    let angle = |k: usize, a: usize, b: usize| {
        let [p, q] = [a, b].map(|i| sub(mesh.points[i], mesh.points[k]));
        norm(cross(p, q)).atan2(dot(p, q))
    };
    let mut checked = 0;
    for (face, triangles) in body.faces().iter().zip(&mesh.faces) {
        if !matches!(face.surface, Surface::Plane(_)) {
            continue;
        }
        let corners = |[a, b, c]: [usize; 3]| [((a, b), c), ((b, c), a), ((c, a), b)];
        let sides: std::collections::HashMap<_, _> = triangles.iter().flat_map(|&t| corners(t)).collect();
        for (&(a, b), &c) in &sides {
            if let Some(&d) = sides.get(&(b, a)) {
                assert!(angle(c, a, b) + angle(d, a, b) < PI + 1e-6, "{a}-{b}");
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "{checked}");
}

/// 輪が 1 点で自分に触れて、内側に穴を作る断面。1 続きの線で描いても、穴は穴になる。
#[test]
fn a_hole_touching_its_outline_at_a_corner_stays_open() {
    let outline = polygon(&[
        [0.0, 0.0],
        [2.0, 3.0],
        [5.0, 5.0],
        [3.0, 2.0],
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 8.0],
        [0.0, 8.0],
    ]);
    let hole = 5.0; // 内側のひし形の面積
    let (body, _) = extrude(&tilted(), &[solid(outline)], 0.0, 3.0).unwrap();
    assert_sound(&body, (80.0 - hole) * 3.0);
}
