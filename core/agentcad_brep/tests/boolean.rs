//! ブーリアンを外から確かめる。答えの分かる形と、どんな形でも成り立つ式（和 = A + B − 積 など）で突き合わせる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::{Error, Result};
use agentcad_brep::math::*;
use agentcad_brep::op::boolean::{boolean, Operation, Sources};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::query::mass::volume;
use agentcad_brep::topo::Body;
use common::*;
use Operation::{Common, Cut, Union};

fn block(at: P3, size: P3) -> Body {
    let outline = solid(rect([at[0], at[1]], [size[0], size[1]]));
    extrude(&flat(), &[outline], at[2], at[2] + size[2]).unwrap().0
}

/// 原点を通る軸 `axis` のまわりの丸棒。
fn rod(center: P3, axis: P3, radius: f64, length: f64) -> Body {
    let x = sideways(axis);
    let frame = Frame::new(center, x, cross(axis, x));
    let round = solid(circle([0.0, 0.0], radius, TAU));
    extrude(&frame, &[round], -length / 2.0, length / 2.0).unwrap().0
}

fn both(operation: Operation, a: &Body, b: &Body) -> Result<(Body, Sources)> {
    boolean(operation, &[a, b])
}

/// (頂点, エッジ, 面, 殻) の数。
fn counts(body: &Body) -> [usize; 4] {
    [
        body.vertices().len(),
        body.edges().len(),
        body.faces().len(),
        body.shells().len(),
    ]
}

#[track_caller]
fn assert_made(operation: Operation, a: &Body, b: &Body, expected: f64, shape: [usize; 4]) {
    let (body, sources) = both(operation, a, b).unwrap();
    assert_sound(&body, expected);
    assert_eq!(counts(&body), shape, "{operation:?}\n{body}");
    assert_eq!(sources.len(), body.faces().len());
}

#[test]
fn blocks_overlap_touch_and_nest() {
    let a = block([0.0; 3], [10.0; 3]);
    // 角で重なる
    let b = block([5.0, 5.0, 5.0], [10.0; 3]);
    assert_made(Union, &a, &b, 1875.0, [20, 30, 12, 1]);
    assert_made(Cut, &a, &b, 875.0, [14, 21, 9, 1]);
    assert_made(Common, &a, &b, 125.0, [8, 12, 6, 1]);
    // 面で接し、側面がそろう: 1 つの長い箱になる
    let beside = block([10.0, 0.0, 0.0], [5.0, 10.0, 10.0]);
    assert_made(Union, &a, &beside, 1500.0, [8, 12, 6, 1]);
    assert_made(Cut, &a, &beside, 1000.0, [8, 12, 6, 1]);
    // 面の真ん中に立つ
    let on = block([3.0, 3.0, 10.0], [4.0, 4.0, 2.0]);
    assert_made(Union, &a, &on, 1032.0, [16, 24, 11, 1]);
    // 中に空洞
    let inner = block([3.0; 3], [4.0; 3]);
    assert_made(Cut, &a, &inner, 936.0, [16, 24, 12, 2]);
    assert_made(Union, &a, &inner, 1000.0, [8, 12, 6, 1]);
    // 同じ形
    assert_made(Union, &a, &a.clone(), 1000.0, [8, 12, 6, 1]);
    // 2 つに切り分ける
    let slab = block([-1.0, 4.0, -1.0], [12.0, 2.0, 12.0]);
    assert_made(Cut, &a, &slab, 800.0, [16, 24, 12, 2]);
}

/// 辺だけ・角だけで触れる箱は、つながらずに 2 つの固まりのまま残る。
#[test]
fn an_edge_contact_keeps_two_lumps() {
    let a = block([0.0; 3], [10.0; 3]);
    let edge = block([10.0, 10.0, 2.0], [10.0, 10.0, 5.0]);
    assert_made(Union, &a, &edge, 1500.0, [16, 26, 12, 2]);
    let corner = block([10.0; 3], [10.0; 3]);
    let (body, _) = both(Union, &a, &corner).unwrap();
    assert_eq!(body.lumps().unwrap().len(), 2);
    // 立方体の中を、辺で触れ合う 2 本の溝でくり抜く
    let slots = [[2.0, 2.0], [5.0, 5.0]].map(|[x, y]| block([x, y, -1.0], [3.0, 3.0, 12.0]));
    let (body, _) = boolean(Cut, &[&a, &slots[0], &slots[1]]).unwrap();
    assert_sound(&body, 1000.0 - 180.0);
}

#[test]
fn round_holes_and_bosses() {
    let a = block([0.0; 3], [10.0; 3]);
    let z = [0.0, 0.0, 1.0];
    let through = rod([5.0; 3], z, 2.0, 20.0);
    assert_made(Cut, &a, &through, 1000.0 - 40.0 * PI, [10, 14, 7, 1]);
    assert_made(Common, &a, &through, 40.0 * PI, [2, 2, 3, 1]);
    // 両側へ突き出す
    assert_made(Union, &a, &through, 1000.0 + 40.0 * PI, [12, 16, 10, 1]);
    // 辺の上に中心
    let edge = rod([10.0, 5.0, 5.0], z, 2.0, 20.0);
    assert_made(Cut, &a, &edge, 1000.0 - 20.0 * PI, [12, 18, 8, 1]);
    // 面に接する棒: 切っても何も変わらない
    let tangent = rod([12.0, 5.0, 5.0], z, 2.0, 20.0);
    assert_made(Cut, &a, &tangent, 1000.0, [8, 12, 6, 1]);
    // 同じ穴をもう一度: 何も変わらない
    let (drilled, _) = both(Cut, &a, &through).unwrap();
    assert_made(Cut, &drilled, &through, 1000.0 - 40.0 * PI, [10, 14, 7, 1]);
    // 穴に同じ太さの棒をはめる
    let plug = rod([5.0; 3], z, 2.0, 10.0);
    assert_made(Union, &drilled, &plug, 1000.0, [8, 12, 6, 1]);
}

/// 棒が箱の辺に沿って接する。つながらず、2 つの固まりのまま。
#[test]
fn a_rod_tangent_along_an_edge() {
    let a = block([0.0; 3], [10.0; 3]);
    let beside = rod([-2.0, 5.0, 0.0], [0.0, 1.0, 0.0], 2.0, 10.0);
    let (body, _) = both(Union, &a, &beside).unwrap();
    assert_sound(&body, 1000.0 + 40.0 * PI);
    assert_eq!(body.lumps().unwrap().len(), 2);
}

/// 箱が丸棒をほとんど 1 周くわえ込み、側面には細いすき間だけが残る。
#[test]
fn a_jaw_leaves_a_thin_strip_of_the_rod() {
    let round = rod([0.0; 3], [0.0, 0.0, 1.0], 2.0, 20.0);
    let jaw = block([-1.99, -5.0, -3.0], [10.0, 10.0, 6.0]);
    let (body, _) = both(Union, &round, &jaw).unwrap();
    let inside = volume(&both(Common, &round, &jaw).unwrap().0);
    assert_sound(&body, 80.0 * PI + 600.0 - inside);
}

/// 斜めの平面が円筒を楕円に切る。
#[test]
fn a_slanted_cut_makes_an_ellipse() {
    let round = rod([0.0; 3], [0.0, 0.0, 1.0], 3.0, 20.0);
    let tilt = Frame::new([0.0; 3], [0.8, 0.0, 0.6], [0.0, 1.0, 0.0]);
    let (knife, _) = extrude(&tilt, &[solid(rect([-50.0, -50.0], [100.0, 100.0]))], 0.0, 50.0).unwrap();
    assert_made(Cut, &round, &knife, 90.0 * PI, [2, 2, 3, 1]);
    assert_made(Common, &round, &knife, 90.0 * PI, [2, 2, 3, 1]);
}

/// 同じ太さの丸棒が直角に交わる。重なり（シュタインメッツの立体）の体積は 16r³/3。
#[test]
fn equal_rods_cross() {
    let (a, b) = (
        rod([0.0; 3], [0.0, 0.0, 1.0], 3.0, 20.0),
        rod([0.0; 3], [1.0, 0.0, 0.0], 3.0, 20.0),
    );
    let shared = 16.0 * 27.0 / 3.0;
    assert_made(Common, &a, &b, shared, [2, 4, 4, 1]);
    let each = 180.0 * PI;
    let (cross, _) = both(Union, &a, &b).unwrap();
    assert_sound(&cross, 2.0 * each - shared);
}

/// 同じ太さの管のエルボ。片方の端の円が、もう片方の側面に接する。
#[test]
fn an_elbow_of_equal_pipes() {
    let r = 130.0;
    let upright = rod([0.0; 3], [0.0, 0.0, 1.0], r, 1000.0);
    let half = rod([500.0, 0.0, 0.0], [1.0, 0.0, 0.0], r, 1000.0);
    let expected = 2.0 * PI * r * r * 1000.0 - 8.0 * r.powi(3) / 3.0;
    assert_made(Union, &upright, &half, expected, [5, 5, 5, 1]);
}

/// 太さの違う丸棒が交わる。細いほうの円の上で、太いほうの厚み 2√(R² − y²) を数で積分した体積と比べる。
#[test]
fn a_thin_rod_through_a_thick_one() {
    let wide = rod([0.0; 3], [0.0, 0.0, 1.0], 5.0, 40.0);
    for (lean, off, r) in [(0.0, 0.0, 2.0), (0.5, 0.0, 2.0), (0.3, 1.5, 3.0), (0.0, 0.0, 4.9)] {
        let axis = [f64::cos(lean), 0.0, f64::sin(lean)];
        let thin = rod([0.0, off, 0.0], axis, r, 30.0);
        let strips = 20_000;
        let strip = |i: i32| {
            // y = off + r sin a
            let a = PI * ((f64::from(i) + 0.5) / f64::from(strips) - 0.5);
            let y = off + r * a.sin();
            2.0 * (25.0 - y * y).sqrt() * 2.0 * (r * a.cos()).powi(2) * PI / f64::from(strips)
        };
        let shared = (0..strips).map(strip).sum::<f64>() / lean.cos();
        let (body, _) = both(Common, &wide, &thin).unwrap();
        assert!(
            (volume(&body) - shared).abs() < 1e-6 * shared,
            "{} != {shared}",
            volume(&body)
        );
        assert_sound(&body, volume(&body));
        assert_eq!(counts(&body), [2, 2, 3, 1]);
        let (drilled, _) = both(Cut, &wide, &thin).unwrap();
        assert_sound(&drilled, 1000.0 * PI - volume(&body));
        let (cross, _) = both(Union, &wide, &thin).unwrap();
        assert_sound(&cross, 1000.0 * PI + 30.0 * PI * r * r - volume(&body));
    }
}

/// 由来: 残った面は元の面を指し、まとまった面は両方を指す。
#[test]
fn faces_remember_where_they_came_from() {
    let a = block([0.0; 3], [10.0; 3]);
    let beside = block([10.0, 0.0, 0.0], [5.0, 10.0, 10.0]);
    let (body, sources) = both(Union, &a, &beside).unwrap();
    assert_eq!(sources.iter().filter(|s| s.len() == 2).count(), 4);
    let bodies = [&a, &beside];
    for (face, from) in body.faces().iter().zip(&sources) {
        for &f in from {
            let (solid, number) = (f as usize / 6, f as usize % 6);
            let old = &bodies[solid].faces()[number];
            let p = body.vertex(body.ends(face.loops[0][0])[0]);
            assert!(old.surface.height(p).abs() < 1e-9);
        }
    }
}

#[test]
fn many_tools_are_joined_first() {
    let plate = block([0.0; 3], [100.0, 10.0, 2.0]);
    let pins: Vec<Body> = (0..9)
        .map(|i| rod([10.0 + 10.0 * f64::from(i), 5.0, 0.0], [0.0, 0.0, 1.0], 2.0, 10.0))
        .collect();
    let all: Vec<&Body> = std::iter::once(&plate).chain(&pins).collect();
    let (body, sources) = boolean(Cut, &all).unwrap();
    assert_sound(&body, 2000.0 - 9.0 * 8.0 * PI);
    assert_eq!(counts(&body), [26, 30, 15, 1]);
    // 穴の壁の由来は、順にそれぞれの棒の側面
    let walls: Vec<u32> = sources.iter().map(|s| s[0]).filter(|&s| s >= 6).collect();
    assert_eq!(walls, (0..9).map(|i| 6 + 3 * i).collect::<Vec<_>>());
}

#[test]
fn nothing_left_is_an_error() {
    let a = block([0.0; 3], [10.0; 3]);
    let far = block([20.0; 3], [1.0; 3]);
    assert!(matches!(both(Common, &a, &far), Err(Error::Invalid(_))));
}

/// でたらめな形と置き方で、体積の式が成り立つ。座標を粗い格子に乗せて、面や辺のぴったり重なる場合も多く作る。
#[test]
fn volumes_add_up_for_random_pairs() {
    let mut dice = Dice(5);
    let mut refused = 0;
    for round in 0..300 {
        let mut shape = |snap: bool| {
            let mut at = |lo: f64, hi: f64| {
                let v = dice.roll(lo, hi);
                if snap {
                    v.round()
                } else {
                    v
                }
            };
            let center = [at(-3.0, 3.0), at(-3.0, 3.0), at(-3.0, 3.0)];
            let size = [at(2.0, 6.0), at(2.0, 6.0), at(2.0, 6.0)];
            let kind = at(0.0, 3.0) as usize;
            let mut axis = [0.0; 3];
            axis[(at(0.0, 2.9) as usize).min(2)] = 1.0;
            match kind {
                0 => rod(center, axis, size[0] / 2.0, size[1] * 2.0),
                1 if !snap => {
                    let lean = unit([size[0] - 4.0, size[1] - 4.0, size[2]]);
                    let x = sideways(lean);
                    let frame = Frame::new(center, x, cross(lean, x));
                    let outline = solid(rect([-2.0, -2.0], [size[0], size[1]]));
                    extrude(&frame, &[outline], -size[2], size[2]).unwrap().0
                }
                _ => block(center, size),
            }
        };
        let snap = round % 2 == 0;
        let (a, b) = (shape(snap), shape(snap));
        let (va, vb) = (volume(&a), volume(&b));
        let common = match both(Common, &a, &b) {
            Ok((body, _)) => {
                assert_sound(&body, volume(&body));
                volume(&body)
            }
            Err(Error::Invalid(_)) => 0.0,
            Err(Error::Unsupported(_)) => {
                refused += 1;
                continue;
            }
            Err(e) => panic!("{round}: {e}\n{a}\n{b}"),
        };
        for (operation, expected) in [(Union, va + vb - common), (Cut, va - common)] {
            match both(operation, &a, &b) {
                Ok((body, _)) => {
                    let v = volume(&body);
                    assert!(
                        (v - expected).abs() < 1e-6 * (va + vb),
                        "{round} {operation:?}: {v} != {expected}\n{a}\n{b}"
                    );
                    assert_sound(&body, v);
                }
                Err(Error::Invalid(_)) => assert!(expected < 1e-6, "{round} {operation:?}"),
                Err(Error::Unsupported(_)) => refused += 1,
                Err(e) => panic!("{round} {operation:?}: {e}\n{a}\n{b}"),
            }
        }
    }
    println!("断った数 {refused}");
    assert!(refused < 60, "{refused}");
}
