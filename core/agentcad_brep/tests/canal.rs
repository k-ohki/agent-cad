//! 両側の壁から等しく離れた線に沿う管（`Canal`）と、管が壁に触れる線（`Rail`）。
//!
//! 専用の式がある形（円筒・トーラス・`Tube`）では、その面と置き換えても何も変わらないことを確かめる。断面が縁に沿って変わる管では、
//! 式で出した微分と積分を、差分と細かい足し合わせで確かめる。

mod common;

use std::f64::consts::TAU;
use std::sync::Arc;

use agentcad_brep::error::Error;
use agentcad_brep::geom::meet::{meet, Meet, Near};
use agentcad_brep::geom::section::{Loop, Segment};
use agentcad_brep::geom::{
    Canal, Chain, Cone, Crossings, Curve, Cylinder, Extruded, Form, Nurbs, Plane, Rail, Sphere, Surface,
    Torus, Track,
};
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::loft::loft;
use agentcad_brep::query::mass::volume;
use agentcad_brep::topo::{Body, Coedge, Draft, Edge, EdgeId, FaceId};
use common::*;

const HEIGHT: f64 = 5.0;
const NEAR: Near = Near {
    center: [0.0; 3],
    reach: 40.0,
};

fn frame(origin: P3, z: P3) -> Frame {
    let x = sideways(unit(z));
    Frame::new(origin, x, cross(unit(z), x))
}

fn cylinder(origin: P3, axis: P3, radius: f64) -> Surface {
    let frame = frame(origin, axis);
    Cylinder { frame, radius }.into()
}

/// 壁をそれぞれ `by` だけずらした面どうしの、交線の全部。
fn tracks(walls: &[Surface; 2], by: f64) -> Vec<Arc<Track>> {
    let [a, b] = [0, 1].map(|k| walls[k].shifted(by).unwrap().unwrap());
    let Meet::Along(curves) = meet(&a, &b, NEAR).unwrap() else {
        panic!("同じ面")
    };
    let track = |c: Curve| {
        let guide = |s: f64| c.point(TAU * s);
        let walls = walls.clone().map(|w| (w, by));
        Arc::new(Track::beside(guide, c.is_periodic(), walls, 0.0).unwrap().0)
    };
    curves.into_iter().map(track).collect()
}

/// 中心のまわりを 1 周する、なめらかな曲線。
fn wavy() -> Chain {
    let Segment::Spline(chain) = blob([0.0; 2], &[6.0, 7.0, 5.5, 8.0, 6.5]).remove(0) else {
        panic!("スプライン")
    };
    chain
}

/// 断面が縁に沿って変わる管。
fn changing() -> Vec<(&'static str, Canal)> {
    let tilted: Surface = Plane(frame([0.0, 0.0, 4.0], [0.3, 0.1, 1.0])).into();
    let upright = cylinder([0.0; 3], [0.0, 0.0, 1.0], 6.0);
    let cone: Surface = Cone {
        frame: frame([0.0, 0.0, -30.0], [0.0, 0.0, 1.0]),
        slope: 0.3,
    }
    .into();
    let pairs = [
        (
            "T 字の配管",
            [upright.clone(), cylinder([0.0; 3], [1.0, 0.2, 0.1], 4.0)],
            1.0,
        ),
        (
            "交わりの角",
            [upright.clone(), cylinder([0.0; 3], [1.0, 0.2, 0.1], 4.0)],
            -1.0,
        ),
        ("斜めの切り口", [upright.clone(), tilted.clone()], -1.5),
        ("斜めの台", [upright.clone(), tilted.clone()], 1.5),
        (
            "円すいと円筒",
            [cone.clone(), cylinder([0.0; 3], [1.0, 0.2, 0.1], 3.0)],
            0.7,
        ),
        ("円すいの斜めの切り口", [cone, tilted], -1.0),
        (
            "球と円柱",
            [
                Sphere::new([1.0, 0.5, 0.0], 8.0).into(),
                cylinder([0.0; 3], [0.0, 0.0, 1.0], 3.0),
            ],
            0.8,
        ),
    ];
    let mut out = vec![];
    for (name, walls, by) in pairs {
        let found = tracks(&walls, by);
        assert!(!found.is_empty(), "{name}");
        out.extend(
            found
                .into_iter()
                .map(|t| (name, Canal::new(t, by.abs()).unwrap())),
        );
    }
    out
}

/// 点が動くときの (u, v) の進みと、面積の広がり方。
#[test]
fn derivatives_agree_with_differences() {
    const H: f64 = 1e-4;
    let mut dice = Dice::of(1);
    for (name, canal) in changing() {
        let s = Surface::from(canal);
        for _ in 0..40 {
            let (u, v) = (dice.roll(-3.0, 3.0), dice.roll(-1.0, 1.0));
            let p = s.point([u, v]);
            let ([a, b], (h, n)) = (s.uv(p), s.near(p));
            assert!(
                ((a - u) / TAU - ((a - u) / TAU).round()).abs() < 1e-9,
                "{name}: {a} {u}"
            );
            assert!((b - v).abs() < 1e-9 && h.abs() < 1e-10, "{name}: {b} {v} {h}");
            // 節のすぐそばでは、パラメータの速さが跳ぶ
            let slope = |d: P2| {
                let at = |k: f64| s.point([u + d[0] * k * H, v + d[1] * k * H]);
                let near = |k: f64| scale(sub(at(k), at(-k)), 0.5 / (k * H));
                (near(1.0), distance(near(1.0), near(2.0)))
            };
            let ((du, unsure), (dv, _)) = (slope([1.0, 0.0]), slope([0.0, 1.0]));
            if unsure > 1e-5 {
                continue;
            }
            assert!(dot(n, du).abs() < 1e-5 && dot(n, dv).abs() < 1e-5, "{name}");
            let moved = |d: P3| [s.turning(p, d), s.climbing(p, d)];
            let ([a, b], [c, d]) = (moved(du), moved(dv));
            assert!((a - 1.0).abs() < 1e-5 && b.abs() < 1e-5, "{name}: {a} {b}");
            assert!(c.abs() < 1e-5 && (d - 1.0).abs() < 1e-5, "{name}: {c} {d}");
            // 縦に足した量の増え方は、その点の (p − from)·n dA
            let from = [3.0, -2.0, 1.0];
            let grows = (s.below(from, [u, v + H]) - s.below(from, [u, v - H])) / (2.0 * H);
            let expected = dot(sub(p, from), cross(du, dv));
            assert!(
                (grows - expected).abs() < 1e-4 * (1.0 + expected.abs()),
                "{name}: {grows} {expected}"
            );
        }
    }
}

/// 切り口に直角でない、(s, t) の式で書かれた面: 傾いたスプラインの壁・ふくらんだロフト・円弧から四角へのロフトと、その B スプラインの写し。
fn woven() -> Vec<Surface> {
    let seat = |z: f64| Frame::new([0.0, 0.0, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let ring = |r: f64| vec![Segment::Spline(wavy().mapped(|p| p.map(|v| v * r)))];
    let bulging = [(0.0, 1.0), (3.0, 1.4), (6.0, 1.2), (9.0, 0.6)].map(|(z, r)| (seat(z), ring(r)));
    let (disk, slab) = (circle([0.0; 2], 6.0, TAU), rect([-5.0, -5.0], [10.0, 10.0]));
    let mixed = [(seat(0.0), slab), (seat(4.0), disk.clone()), (seat(9.0), disk)];
    let mut out: Vec<Surface> = vec![];
    for sections in [bulging.to_vec(), mixed.to_vec()] {
        let body = loft(&sections, false).unwrap().0;
        out.push(body.faces()[0].surface.clone());
    }
    let upright = Extruded {
        frame: seat(0.0),
        chain: wavy(),
    };
    out.push(upright.tilted(&seat(0.0), -0.1, (0.0, 9.0)).unwrap());
    let copy = |s: &Surface| match s {
        Surface::Lofted(l) => Surface::from(Nurbs::new(l.grid(0.0).unwrap()).unwrap()),
        _ => panic!("ロフトの面"),
    };
    let copies: Vec<Surface> = out.iter().map(copy).collect();
    out.extend(copies);
    out
}

/// 面から離れた点の高さは、面までの本当の距離。法線は、足での法線。
#[test]
fn heights_are_true_distances() {
    let mut dice = Dice::of(3);
    for s in woven() {
        let mut most = [0.0f64; 2];
        for _ in 0..200 {
            let on = match &s {
                Surface::Nurbs(n) => n.on([dice.roll(0.0, 1.0), dice.roll(0.0, 1.0)]),
                Surface::Lofted(l) => l.on(dice.roll(0.0, 1.0), dice.roll(0.0, 9.0)),
                _ => panic!("(s, t) の面"),
            };
            let (n, far) = (s.normal(on), dice.roll(-0.4, 0.4));
            let (h, m) = s.near(along(on, n, far));
            most = [most[0].max((h - far).abs()), most[1].max(distance(m, n))];
        }
        assert!(most[0] < 1e-10 && most[1] < 1e-8, "{}: {most:?}", s.describe());
    }
}

/// 法線の変わり方の式は、差分と合う（壁から離れた所でも）。
#[test]
fn normals_swing_as_the_formulas_say() {
    const H: f64 = 1e-4;
    let mut dice = Dice::of(2);
    let chain = wavy();
    let axis = frame([0.5, 0.2, -9.0], [0.2, 0.1, 1.0]);
    let surfaces: Vec<Surface> = vec![
        Plane(axis).into(),
        cylinder([0.0; 3], [0.2, 0.1, 1.0], 6.0),
        Cone {
            frame: axis,
            slope: 0.4,
        }
        .into(),
        Sphere::new([0.0; 3], 6.0).into(),
        Torus {
            frame: axis,
            major: 7.0,
            minor: 2.0,
        }
        .into(),
        Surface::Extruded(Extruded {
            frame: axis,
            chain: chain.clone(),
        }),
        changing().swap_remove(0).1.into(),
    ];
    let boxes = |s: &Surface| match s {
        Surface::Lofted(l) => [l.ends(), [-3.0, 3.0]],
        _ => [[-3.0, 3.0], [0.3, 1.2]],
    };
    for s in surfaces.into_iter().chain(woven()) {
        let [us, vs] = boxes(&s);
        for _ in 0..40 {
            let on = s.point([dice.roll(us[0], us[1]), dice.roll(vs[0], vs[1])]);
            let p = along(on, s.normal(on), dice.roll(-0.5, 0.5));
            let d = [0; 3].map(|_| dice.roll(-1.0, 1.0));
            let apart = |k: f64| sub(s.normal(along(p, d, k * H)), s.normal(along(p, d, -k * H)));
            let (one, two) = (scale(apart(1.0), 0.5 / H), scale(apart(2.0), 0.25 / H));
            // スプラインのつなぎ目では、曲がり方が跳ぶ
            if distance(one, two) < 1e-6 {
                assert!(distance(s.swinging(p, d), one) < 1e-6, "{}", s.describe());
            }
        }
    }
}

/// 触れる線は、壁と管の両方の上にあり、そこで 2 つの面が接する。
#[test]
fn contacts_lie_on_the_wall_and_the_canal() {
    const H: f64 = 1e-5;
    for (name, canal) in changing() {
        let (track, s) = (canal.track().clone(), Surface::from(canal.clone()));
        for side in 0..2 {
            let (wall, line) = (
                &track.walls()[side],
                Curve::Rail(Box::new(Rail::contact(&track, side))),
            );
            assert!(matches!(wall.crossings(&line), Crossings::Within), "{name}");
            assert!(matches!(s.crossings(&line), Crossings::Within), "{name}");
            for k in 0..50 {
                let t = 0.1 + f64::from(k) * 0.12;
                let (p, velocity) = line.passing(t);
                assert!(
                    wall.height(p).abs() < 1e-11 && s.height(p).abs() < 1e-10,
                    "{name}"
                );
                assert!(norm(cross(wall.normal(p), s.normal(p))) < 1e-9, "{name}");
                let back = line.parameter(p) - t;
                assert!(
                    (back / TAU - (back / TAU).round()).abs() < 1e-10,
                    "{name}: {back}"
                );
                let near = |k: f64| scale(sub(line.point(t + k * H), line.point(t - k * H)), 0.5 / (k * H));
                if distance(near(1.0), near(2.0)) < 1e-6 {
                    assert!(
                        distance(velocity, near(1.0)) < 1e-5 * (1.0 + norm(velocity)),
                        "{name}"
                    );
                }
            }
            // 管が沿っている壁とは、触れる線だけで出会う
            let Meet::Along(found) = meet(&s, wall, NEAR).unwrap() else {
                panic!("{name}")
            };
            assert!(found.len() == 1 && found[0].same(&line), "{name}");
        }
    }
}

/// 壁の上の線は、触れる線を横切る所で、傾きを持って見つかる。
#[test]
fn contacts_meet_other_lines_on_the_wall() {
    for (name, canal) in changing().into_iter().take(4) {
        let track = canal.track();
        let line = Curve::Rail(Box::new(Rail::contact(track, 0)));
        // 円筒の母線。1 周する触れる線を 1 回ずつ通る
        for k in 0..12 {
            let p = line.point(f64::from(k) * 0.5 + 0.1);
            let upright = Curve::Line {
                origin: [p[0], p[1], 0.0],
                direction: [0.0, 0.0, 1.0],
            };
            let found = line.meets(&upright);
            assert!(
                found.iter().any(|&q| distance(p, q) < TOLERANCE),
                "{name}: {p:?} {found:?}"
            );
        }
    }
}

/// 平面で切った交線は、管の上にも平面の上にもある。
#[test]
fn canals_meet_planes() {
    for (name, canal) in changing() {
        let s = Surface::from(canal);
        let p = s.point([1.0, 0.0]);
        for n in [s.rightward(p), s.normal(p), add(s.rightward(p), s.normal(p))] {
            let plane: Surface = Plane(frame(along(p, s.normal(p), -0.2), n)).into();
            let near = Near {
                center: p,
                reach: 2.0,
            };
            let Meet::Along(found) = meet(&s, &plane, near).unwrap() else {
                panic!("{name}")
            };
            assert!(!found.is_empty(), "{name}");
            for c in &found {
                for k in 0..20 {
                    let q = c.point(f64::from(k) * 0.3);
                    assert!(s.height(q).abs().max(plane.height(q).abs()) < 1e-8, "{name}");
                }
            }
        }
    }
}

/// 面 `id` を管に、その縁のうち壁に触れている線を、管に沿った線に置き換えた立体。
fn replaced(body: &Body, id: FaceId, canal: &Canal) -> Body {
    let (mut draft, _) = body.draft_of(body.faces().to_vec());
    let edges: Vec<EdgeId> = draft.faces[id.index()]
        .loops
        .iter()
        .flatten()
        .map(|c| c.edge)
        .collect();
    let mut count = 0;
    for e in edges {
        let e = &mut draft.edges[e.index()];
        let sign = (e.range.1 - e.range.0).signum();
        for side in 0..2 {
            let line = Curve::Rail(Box::new(Rail::contact(canal.track(), side)));
            let is_on = |s: f64| distance(line.point(line.parameter(e.point(s))), e.point(s)) < TOLERANCE;
            if ![0.0, 0.3, 0.7].into_iter().all(is_on) {
                continue;
            }
            let from = line.parameter(e.point(0.0));
            let ahead = sign * dot(line.velocity(from), e.curve.velocity(e.range.0)).signum();
            let to = match e.ends[0] == e.ends[1] {
                true => from + ahead * TAU,
                false => line.parameter(e.point(1.0)),
            };
            assert!((to - from) * ahead > 0.0);
            (e.curve, e.range) = (line, (from, to));
            count += 1;
            break;
        }
    }
    assert_eq!(count, 2);
    draft.faces[id.index()].surface = canal.clone().into();
    draft.finish().unwrap()
}

/// 丸みの面を管に置き換えても、体積もメッシュも変わらない。
fn assert_same(body: &Body, canal: &Canal, is_round: impl Fn(&Surface) -> bool) {
    let faces = body.faces();
    let i = faces.iter().position(|f| is_round(&f.surface)).unwrap();
    let (known, own) = (&faces[i].surface, Surface::from(canal.clone()));
    let mut dice = Dice::of(3);
    for _ in 0..100 {
        let on = own.point([dice.roll(-0.5, 3.0), dice.roll(-0.7, 0.7)]);
        let p = along(on, own.normal(on), dice.roll(-0.5, 0.5));
        let ((h, n), (g, m)) = (known.near(p), own.near(p));
        assert!(
            (h - g).abs() < 1e-7 && distance(n, m) < 1e-6,
            "{h} {g} {n:?} {m:?}"
        );
        // 円筒の u は軸のまわりの角度なので、向きが違う。`Tube` の中心線は当てはめ（5e-8 mm まで）で、向きは少しずれる
        let skew = norm(cross(known.rightward(p), own.rightward(p)));
        assert!(matches!(known, Surface::Cylinder(_)) || skew < 3e-6, "{skew}");
    }
    let new = replaced(body, FaceId(i as u32), canal);
    let expected = volume(body);
    assert_sound(&new, expected);
    assert_copied(canal);
}

/// STEP に書く B スプラインの写しは、管の上にあり、同じ u の断面をまわる（重みつきの弧なので、まわる速さは v と少し違う）。
fn assert_copied(canal: &Canal) {
    let s = Surface::from(canal.clone());
    let grid = canal.grid(0.4, [-0.8, 0.8]).unwrap();
    let ([a, b], [c, d]) = (grid.knots[0].ends().into(), grid.knots[1].ends().into());
    let mut dice = Dice::of(4);
    for _ in 0..300 {
        let (u, v) = (dice.roll(a, b), dice.roll(c, d));
        let p = grid.at(u, v).at;
        assert!(s.height(p).abs() < 2e-7, "{}", s.height(p));
        let v = s.uv(p)[1];
        assert!((c - 1e-9..=d + 1e-9).contains(&v) && distance(p, s.point([u, v])) < 1e-4);
    }
}

fn top() -> Surface {
    Plane(frame([0.0, 0.0, HEIGHT], [0.0, 0.0, 1.0])).into()
}

/// 押し出した柱の、上の縁の 1 本を丸めた立体。
fn rounded(outline: Loop, r: f64) -> Body {
    let body = extrude(&flat(), &[solid(outline)], 0.0, HEIGHT).unwrap().0;
    let is_top = |e: &Edge| [0.0, 0.3].into_iter().all(|s| e.point(s)[2] > HEIGHT - 1e-6);
    let i = body.edges().iter().position(is_top).unwrap();
    blend(&body, &[EdgeId(i as u32)], r, Kind::Round).unwrap().0
}

#[test]
fn a_canal_along_a_circle_is_a_torus() {
    let r = 1.2;
    let body = rounded(circle([0.0; 2], 6.0, TAU), r);
    let walls = [top(), cylinder([0.0; 3], [0.0, 0.0, 1.0], 6.0)];
    let canal = Canal::new(tracks(&walls, -r).remove(0), r).unwrap();
    assert_same(&body, &canal, |s| matches!(s, Surface::Torus(_)));
}

#[test]
fn a_canal_along_a_spline_is_a_tube() {
    let r = 0.8;
    let body = rounded(blob([0.0; 2], &[6.0, 7.0, 5.5, 8.0, 6.5]), r);
    let wall = Surface::Extruded(Extruded {
        frame: flat(),
        chain: wavy(),
    });
    let canal = Canal::new(tracks(&[top(), wall], -r).remove(0), r).unwrap();
    assert_same(&body, &canal, |s| matches!(s, Surface::Tube(_)));
}

/// 直線は、2 つの平面に挟まれた、端のある線として持つ。
#[test]
fn a_canal_along_a_line_is_a_cylinder() {
    let r = 1.0;
    let body = rounded(rect([-6.0, 0.0], [12.0, 8.0]), r);
    let i = body
        .faces()
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(_)))
        .unwrap();
    let Surface::Cylinder(own) = &body.faces()[i].surface else {
        panic!()
    };
    // 丸めた縁の、上でないほうの壁
    let (at, ahead) = (own.frame.origin, unit(own.frame.z));
    let side = body.faces().iter().find_map(|f| match &f.surface {
        Surface::Plane(p) if dot(p.0.z, ahead).abs() < 1e-9 && p.0.z[2].abs() < 1e-9 => {
            let h = f.surface.height(at);
            (h.abs() < r + 1e-9).then(|| (f.surface.clone(), h))
        }
        _ => None,
    });
    let walls = [(top(), -r), side.unwrap()];
    let middle = along(at, ahead, dot(sub([0.0, 4.0, 4.0], at), ahead));
    let guide = |s: f64| along(middle, ahead, 24.0 * s - 12.0);
    let track = Arc::new(Track::beside(guide, false, walls, 0.0).unwrap().0);
    let canal = Canal::new(track, r).unwrap();
    assert_same(&body, &canal, |s| matches!(s, Surface::Cylinder(_)));
}

/// 斜めに切った円柱の口を丸めた立体。体積は、球を転がした跡の高さを、点ごとに求めて足した値と比べる。
#[test]
fn a_rounded_slanting_mouth_has_the_right_volume() {
    let (radius, height, r) = (6.0, 9.0, 1.5);
    let n = unit([0.3, 0.1, 1.0]);
    let wall = cylinder([0.0; 3], [0.0, 0.0, 1.0], radius);
    let slope: Surface = Plane(frame([0.0, 0.0, height], n)).into();
    let base: Surface = Plane(frame([0.0; 3], [0.0, 0.0, -1.0])).into();
    let canal = Canal::new(tracks(&[wall.clone(), slope.clone()], -r).remove(0), r).unwrap();
    let mut draft = Draft::default();
    let mut ring = |c: Curve| {
        // どの輪も、上から見て反時計回りに
        let (p, d) = c.passing(0.0);
        let ahead = (p[0] * d[1] - p[1] * d[0]).signum();
        let v = draft.vertex(p);
        draft.edge(c, (0.0, ahead * TAU), [v, v])
    };
    let low = ring(Curve::circle(&flat(), radius));
    let [middle, high] = [0, 1].map(|k| ring(Curve::Rail(Box::new(Rail::contact(canal.track(), k)))));
    let used = |edge, forward| vec![Coedge { edge, forward }];
    draft.face(base, false, vec![used(low, false)]);
    draft.face(wall, false, vec![used(low, true), used(middle, false)]);
    draft.face(
        canal.clone().into(),
        false,
        vec![used(middle, true), used(high, false)],
    );
    draft.face(slope, false, vec![used(high, true)]);
    let body = draft.finish().unwrap();

    // 球の中心は、壁と切り口をどちらも r 縮めた中を動く。(x, y) での高さは、その真上の球のいちばん高い所
    let on_plane = |p: P2| height - (n[0] * p[0] + n[1] * p[1]) / n[2];
    let top = |p: P2| {
        let ball = |t: f64| {
            let c = [t.cos(), t.sin()].map(|v| v * (radius - r));
            on_plane(c) - r / n[2] + (r * r - distance2(c, p).powi(2)).max(0.0).sqrt()
        };
        // 切り口に触れる球の中心が、縮めた円の中にあるか
        if norm2([p[0] - r * n[0], p[1] - r * n[1]]) <= radius - r {
            return on_plane(p);
        }
        let (rho, middle) = (norm2(p), p[1].atan2(p[0]));
        // 球が p に届く角度の範囲。高さは、その中で上に凸
        let c = radius - r;
        let half = ((rho * rho + c * c - r * r) / (2.0 * rho * c)).min(1.0).acos();
        let slope = |t: f64| {
            let (from, across) = ([c * t.cos(), c * t.sin()], [-c * t.sin(), c * t.cos()]);
            let far = (r * r - distance2(from, p).powi(2)).max(1e-300).sqrt();
            dot2(sub2(p, from), across) / far - (n[0] * across[0] + n[1] * across[1]) / n[2]
        };
        ball(bisect(slope, middle - half, middle + half, false))
    };
    let along_ray = |t: f64| {
        let at = |rho: f64| [rho * t.cos(), rho * t.sin()];
        let edge = |rho: f64| norm2([at(rho)[0] - r * n[0], at(rho)[1] - r * n[1]]) - (radius - r);
        let start = bisect(edge, 0.0, radius, true);
        // 外の縁では高さが急に落ちるので、縁からの距離の平方根で刻む
        let most = (radius - start).sqrt();
        let outer = (0..4).map(|k| {
            let w = |k: i32| most * f64::from(k) / 4.0;
            gauss((w(k), w(k + 1)), |w| {
                let rho = radius - w * w;
                top(at(rho)) * rho * 2.0 * w
            })
        });
        gauss((0.0, start), |rho| on_plane(at(rho)) * rho) + outer.sum::<f64>()
    };
    let turn = |k: i32| TAU * f64::from(k) / 12.0;
    let expected: f64 = (0..12).map(|k| gauss((turn(k), turn(k + 1)), along_ray)).sum();
    assert_sound(&body, expected);
    assert_copied(&canal);
}

/// 半径が縁の曲がり方より大きければ断る。
#[test]
fn a_canal_never_folds_over_itself() {
    // 台の付け根の丸み。跡は半径 7 の円で、管はその内側を使う
    let track = tracks(&[top(), cylinder([0.0; 3], [0.0, 0.0, 1.0], 6.0)], 1.0).remove(0);
    let canal = Surface::from(Canal::new(track, 1.0).unwrap());
    assert!(canal.shifted(5.9).unwrap().is_some());
    assert!(matches!(canal.shifted(6.1), Err(Error::Unsupported(_))));
}
