//! 直線がロフトの面・B スプラインの面を貫く所。正解は面の作り方から分かる: 面の上の 2 点を結ぶ線は、その 2 点を通り、断面の点を
//! まっすぐ結んだ線は、面に沿って走る。円すいの頂点を通る線は、頂点だけで交わる。

mod common;

use std::f64::consts::TAU;
use std::sync::Arc;

use agentcad_brep::geom::section::Segment;
use agentcad_brep::geom::{Across, Chain, Cone, Crossings, Curve, Form, Lofted, Nurbs, Surface};
use agentcad_brep::math::*;
use common::*;

struct Random(u64);

impl Random {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Wall {
    name: &'static str,
    own: Lofted,
    copy: Nurbs,
    /// 断面を結ぶ線・切り口が、まっすぐか
    is_ruled: bool,
    is_level: bool,
}

impl Wall {
    fn new(name: &'static str, sections: &[Segment], heights: &[f64], is_level: bool) -> Wall {
        let steps = vec![1.0; heights.len() - 1];
        let sections: Vec<&Segment> = sections.iter().collect();
        let own = Lofted::new(tilted(), &sections, Arc::new(Across::new(heights, &steps)));
        let copy = Nurbs::new(own.grid(0.0).unwrap()).unwrap();
        Wall {
            name,
            own,
            copy,
            is_ruled: heights.len() == 2,
            is_level,
        }
    }

    fn surfaces(&self) -> [&dyn Form; 2] {
        [&self.own, &self.copy]
    }

    fn inside(&self, random: &mut Random) -> P2 {
        let [low, high] = self.own.ends();
        [
            random.between(0.02, 0.98),
            random.between(low + 0.02, high - 0.02),
        ]
    }
}

fn walls() -> Vec<Wall> {
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let arc = |center: P2, radius: f64, start: f64, sweep: f64| Segment::Arc {
        center,
        radius,
        start,
        sweep,
    };
    let wave = |points: &[P2]| Segment::Spline(Chain::new(through(points, false)));
    let low = line([0.0, 0.0], [4.0, 0.0]);
    vec![
        Wall::new(
            "ねじれた板",
            &[low.clone(), line([0.5, 1.0], [3.0, 2.5])],
            &[0.0, 3.0],
            true,
        ),
        Wall::new(
            "線から円弧",
            &[line([-2.0, 0.0], [2.0, 0.0]), arc([0.0, 3.0], 2.0, -2.4, 1.6)],
            &[0.0, 3.0],
            false,
        ),
        Wall::new(
            "円から円",
            &[arc([0.0; 2], 3.0, 0.0, TAU), arc([1.0, 0.0], 1.5, 0.6, TAU)],
            &[0.0, 4.0],
            false,
        ),
        Wall::new(
            "スプライン",
            &[
                wave(&[[0.0, 0.0], [1.0, 0.8], [2.5, -0.6], [4.0, 0.0]]),
                wave(&[[0.0, 1.0], [1.5, 0.9], [3.0, 2.0], [4.5, 1.0]]),
            ],
            &[0.0, 3.0],
            false,
        ),
        Wall::new(
            "なめらかな 3 断面",
            &[low, line([0.2, 1.0], [3.5, 1.4]), line([0.0, 0.3], [4.0, 1.5])],
            &[0.0, 2.0, 5.0],
            true,
        ),
    ]
}

fn line(from: P3, to: P3) -> Curve {
    Curve::Line {
        origin: from,
        direction: unit(sub(to, from)),
    }
}

/// 面の上へ落とした点。写しは、元の面からわずかに離れている。
fn settled(surface: &dyn Form, p: P3) -> P3 {
    (0..3).fold(p, |p, _| {
        let (height, normal) = surface.near(p);
        along(p, normal, -height)
    })
}

fn has(at: &[f64], wanted: f64) -> bool {
    at.iter().any(|t| (t - wanted).abs() < 1e-4)
}

/// 2 点が近いほど、線は面にすれすれになる。
#[test]
fn a_line_through_two_points_finds_both() {
    let mut random = Random(88172645463325252);
    for wall in walls() {
        let [low, high] = wall.own.ends();
        for surface in wall.surfaces() {
            for near in [1.0, 0.02, 0.001] {
                for _ in 0..200 {
                    let [x, z] = wall.inside(&mut random);
                    let beside = [
                        (x + near * random.between(-1.0, 1.0)).clamp(0.01, 0.99),
                        (z + near * (high - low) * random.between(-1.0, 1.0)).clamp(low + 0.01, high - 0.01),
                    ];
                    let [p, q] = [[x, z], beside].map(|[x, z]| settled(surface, wall.own.on(x, z)));
                    let length = distance(p, q);
                    if length < 1e-4 {
                        continue;
                    }
                    let what = format!("{} {} {near} {x} {z} {beside:?}", wall.name, surface.describe());
                    // 許容誤差の中で面に沿う線なら、「沿う」でよい
                    if let Crossings::At(at) = surface.crossings(&line(p, q)) {
                        assert!(has(&at, 0.0) && has(&at, length), "{what}: {at:?} {length}");
                        let is_on = |&t: &f64| surface.height(line(p, q).point(t)).abs() < TOLERANCE;
                        assert!(at.iter().all(is_on), "{what}: {at:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_line_that_touches_finds_the_point() {
    let mut random = Random(1234567891);
    for wall in walls() {
        for surface in wall.surfaces() {
            for _ in 0..200 {
                let [x, z] = wall.inside(&mut random);
                let p = settled(surface, wall.own.on(x, z));
                let [up, side] = wall.own.slopes(x, z);
                let turn = random.between(0.0, TAU);
                let d = along(scale(unit(up), turn.cos()), unit(side), turn.sin());
                let normal = surface.normal(p);
                let d = along(d, normal, -dot(d, normal));
                if let Crossings::At(at) = surface.crossings(&line(p, add(p, d))) {
                    let what = format!("{} {} {x} {z} {turn}", wall.name, surface.describe());
                    assert!(has(&at, 0.0), "{what}: {at:?}");
                }
            }
        }
    }
}

#[test]
fn straight_lines_on_the_surface_run_along_it() {
    let mut random = Random(987654321);
    for wall in walls() {
        let [low, high] = wall.own.ends();
        for _ in 0..200 {
            let [x, z] = wall.inside(&mut random);
            let rail = wall.is_ruled.then_some([[x, low], [x, high]]);
            let slice = wall.is_level.then_some([[0.0, z], [1.0, z]]);
            for [a, b] in rail.into_iter().chain(slice) {
                let ends = [a, b].map(|[x, z]| wall.own.on(x, z));
                for surface in wall.surfaces() {
                    let found = surface.crossings(&line(ends[0], ends[1]));
                    let what = format!("{} {} {a:?} {b:?}", wall.name, surface.describe());
                    assert_eq!(found, Crossings::Within, "{what}");
                }
            }
        }
    }
}

/// 面の上の縦の線は、切り口の曲線と 1 点で出会う。
#[test]
fn slices_meet_the_straight_lines_of_the_surface() {
    let mut random = Random(555555555);
    for wall in walls().into_iter().filter(|w| w.is_ruled) {
        let [low, high] = wall.own.ends();
        for _ in 0..50 {
            let [x, z] = wall.inside(&mut random);
            let rail = line(wall.own.on(x, low), wall.own.on(x, high));
            let p = wall.own.on(x, z);
            for found in [wall.own.slice(z).meets(&rail), rail.meets(&wall.own.slice(z))] {
                let what = format!("{} {x} {z}: {found:?}", wall.name);
                assert!(found.iter().any(|&q| distance(p, q) < TOLERANCE), "{what}");
            }
        }
    }
}

/// 頂点を通る線は、傾きが母線にどれだけ近くても、頂点の 1 点だけで交わる。式では重なった根なので、丸めの誤差で 2 点に分かれやすい。
#[test]
fn a_line_through_the_tip_of_a_cone_meets_it_once() {
    let mut random = Random(192837465);
    for _ in 0..2000 {
        let slope = random.between(0.05, 2.0);
        let tip = [0; 3].map(|_| random.between(-50.0, 50.0));
        let frame = tilted().moved_to(tip);
        let cone = Surface::Cone(Cone { frame, slope });
        // 円すいの外を通る向き: 軸からの開きが、母線より大きい
        let open = slope * (1.0 + random.between(1e-6, 1.0));
        let turn = random.between(0.0, TAU);
        let way = sub(frame.point([open * turn.cos(), open * turn.sin()], 1.0), tip);
        let from = along(tip, way, random.between(-30.0, 30.0));
        let Crossings::At(at) = cone.crossings(&line(from, add(from, way))) else {
            panic!("面に沿う線ではない: {slope} {open}");
        };
        assert_eq!(at.len(), 1, "{slope} {open}: {at:?}");
        let found = line(from, add(from, way)).point(at[0]);
        assert!(
            distance(found, tip) < 1e-6,
            "{slope} {open}: {}",
            distance(found, tip)
        );
    }
}
