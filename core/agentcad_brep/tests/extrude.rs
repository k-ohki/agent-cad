//! 押し出しを外から確かめる。正しさは、公式で求めた値・メッシュ・位相の 3 つの別の道で突き合わせる。

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{area, Loop, Region, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::extrude::{extrude, Origin};
use agentcad_brep::query::mass;
use agentcad_brep::query::mesh::{mesh, Mesh};
use agentcad_brep::topo::Body;

fn polygon(points: &[P2]) -> Loop {
    let next = |i: usize| points[(i + 1) % points.len()];
    points
        .iter()
        .enumerate()
        .map(|(i, &start)| Segment::Line { start, end: next(i) })
        .collect()
}

fn rect([x, y]: P2, [w, h]: P2) -> Loop {
    polygon(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

fn circle(center: P2, radius: f64, sweep: f64) -> Loop {
    vec![Segment::Arc {
        center,
        radius,
        start: 0.3,
        sweep,
    }]
}

fn solid(outer: Loop) -> Region {
    Region { outer, holes: vec![] }
}

fn flat() -> Frame {
    Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
}

/// 原点から遠い、傾いた平面。
fn tilted() -> Frame {
    let (sin, cos) = 0.7f64.sin_cos();
    Frame::new(
        [1000.0, -2000.0, 500.0],
        [cos, sin, 0.0],
        [-sin * 0.6, cos * 0.6, 0.8],
    )
}

/// 三角形の辺がどれも、ちょうど 2 枚の三角形に逆向きで使われる（水が漏れない）。
fn assert_watertight(mesh: &Mesh) {
    let mut uses: HashMap<(usize, usize), i32> = HashMap::new();
    for &[a, b, c] in mesh.faces.iter().flatten() {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            *uses.entry((p, q)).or_default() += 1;
        }
    }
    for (&(p, q), &n) in &uses {
        assert_eq!((n, uses.get(&(q, p))), (1, Some(&1)), "辺 {p}-{q}");
    }
}

fn mesh_volume(mesh: &Mesh) -> f64 {
    let from = mesh.points[0];
    let part = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| sub(mesh.points[i], from));
        dot(a, cross(b, c)) / 6.0
    };
    mesh.faces.iter().flatten().map(part).sum()
}

/// 体積（公式）= 断面積 × 高さ、メッシュは閉じていて、細かくすると体積が近づく。
fn assert_sound(body: &Body, expected: f64) {
    let volume = mass::volume(body);
    assert!(
        (volume - expected).abs() <= 1e-9 * expected,
        "{volume} != {expected}"
    );
    let error = |chord: f64| {
        let mesh = mesh(body, chord).unwrap();
        assert_watertight(&mesh);
        (mesh_volume(&mesh) - expected).abs() / expected
    };
    let (coarse, fine) = (error(1e-1), error(1e-4));
    assert!(fine <= coarse + 1e-12 && fine < 1e-3, "{coarse} -> {fine}");
}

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

/// できないことは「まだできない」、作れない形は「おかしい」と、分けて断る。
#[test]
fn refusals_say_whether_another_kernel_could_do_it() {
    let try_on = |regions: &[Region]| extrude(&flat(), regions, 0.0, 1.0).map(|_| ()).unwrap_err();
    let square = || solid(rect([0.0, 0.0], [10.0, 10.0]));
    for at in [[5.0, 5.0], [10.0, 0.0], [10.0, 10.0]] {
        // 重なる・辺で接する・角で接する
        let error = try_on(&[square(), solid(rect(at, [10.0, 10.0]))]);
        assert!(matches!(error, Error::Unsupported(_)), "{at:?}: {error:?}");
    }
    let tangent = solid(circle([15.0, 5.0], 5.0, TAU));
    assert!(matches!(try_on(&[square(), tangent]), Error::Unsupported(_)));

    let bow = polygon(&[[0.0, 0.0], [4.0, 0.0], [0.0, 3.0], [4.0, 4.0]]);
    let spike = polygon(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [4.0, 1.0], [0.0, 1.0]]);
    let mut open = rect([0.0, 0.0], [1.0, 1.0]);
    open.pop();
    let backwards = polygon(&[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
    for outline in [bow, spike] {
        assert!(matches!(try_on(&[solid(outline)]), Error::Unsupported(_)));
    }
    for outline in [open, backwards] {
        assert!(matches!(try_on(&[solid(outline)]), Error::Invalid(_)));
    }
    assert!(matches!(
        extrude(&flat(), &[square()], 1.0, 1.0),
        Err(Error::Invalid(_))
    ));
}

/// 決まった種から作る乱数（どの機械でも同じ形になる）。
struct Dice(u64);

impl Dice {
    fn roll(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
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
