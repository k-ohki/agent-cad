//! ブーリアンを外から確かめる。答えの分かる形と、どんな形でも成り立つ式（和 = A + B − 積 など）で突き合わせる。

mod common;

use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};

use agentcad_brep::error::{Error, Result};
use agentcad_brep::geom::section::Segment;
use agentcad_brep::math::*;
use agentcad_brep::op::boolean::{boolean, Operation, Sources};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::query::{mass::volume, mesh::mesh};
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

/// 体積の式（和 = A + B − 積、差 = A − 積）が成り立つ。`check` は、できた立体ごとの検査。断った演算の数を返す。
fn assert_adds_up(name: &str, a: &Body, b: &Body, check: impl Fn(&Body)) -> usize {
    let (va, vb) = (volume(a), volume(b));
    let mut refused = 0;
    // 断ったときは `None`、何も残らなければ 0
    let mut made = |operation| match both(operation, a, b) {
        Ok((body, _)) => {
            check(&body);
            Some(volume(&body))
        }
        Err(Error::Invalid(_)) => Some(0.0),
        Err(Error::Unsupported(_)) => {
            refused += 1;
            None
        }
        Err(e) => panic!("{name} {operation:?}: {e}\n{a}\n{b}"),
    };
    let Some(common) = made(Common) else { return 1 };
    for (operation, expected) in [(Union, va + vb - common), (Cut, va - common)] {
        if let Some(v) = made(operation) {
            assert!(
                (v - expected).abs() < 1e-6 * (va + vb),
                "{name} {operation:?}: {v} != {expected}\n{a}\n{b}"
            );
        }
    }
    refused
}

/// 乱数で決めた数。`snap` なら粗い格子に乗せて、面や辺のぴったり重なる場合を多く作る。
fn roll(dice: &mut Dice, snap: bool, lo: f64, hi: f64) -> f64 {
    let v = dice.roll(lo, hi);
    if snap {
        v.round()
    } else {
        v
    }
}

/// でたらめな箱と丸棒の組。
#[test]
fn volumes_add_up_for_blocks_and_rods() {
    let mut dice = Dice(5);
    let mut refused = 0;
    for round in 0..300 {
        let mut shape = |snap: bool| {
            let mut at = |lo: f64, hi: f64| roll(&mut dice, snap, lo, hi);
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
        refused += assert_adds_up(&round.to_string(), &a, &b, |body| {
            assert_sound(body, volume(body))
        });
    }
    // 特例: 300 組のうち 9 組まで、断っても合格にする（2026-12-25 の実際の数は 0）
    assert!(refused < 10, "{refused}");
}

/// でたらめな、丸棒・球・円すい・円すい台・輪・箱。
fn round_shape(dice: &mut Dice, snap: bool) -> Body {
    let mut at = |lo: f64, hi: f64| roll(dice, snap, lo, hi);
    let center = [at(-3.0, 3.0), at(-3.0, 3.0), at(-3.0, 3.0)];
    let [a, b, c] = [at(2.0, 6.0), at(2.0, 6.0), at(2.0, 6.0)];
    let axis = if snap {
        let mut axis = [0.0; 3];
        axis[(at(0.0, 2.9) as usize).min(2)] = 1.0;
        axis
    } else {
        unit([at(-1.0, 1.0), at(-1.0, 1.0), at(0.1, 1.0)])
    };
    let kind = at(0.0, 5.99) as usize;
    let x = sideways(axis);
    let across = Frame::new(center, x, cross(axis, x));
    // 断面は (軸からの距離, 高さ)
    let turned = |outline| {
        let up = [[0.0, 0.0], [0.0, 1.0]];
        revolve(&Frame::new(center, x, axis), &[solid(outline)], up, TAU)
            .unwrap()
            .0
    };
    let arc = |center: P2, radius: f64, start: f64, sweep: f64| Segment::Arc {
        center,
        radius,
        start,
        sweep,
    };
    match kind {
        0 => rod(center, axis, a / 2.0, 2.0 * b),
        1 => {
            let r = a / 1.5;
            let flat = Segment::Line {
                start: [0.0, r],
                end: [0.0, -r],
            };
            turned(vec![arc([0.0, 0.0], r, -PI / 2.0, PI), flat])
        }
        2 => turned(polygon(&[[0.0, 0.0], [a, 0.0], [0.0, b]])),
        3 => turned(polygon(&[[0.0, 0.0], [a, 0.0], [a / 2.0, b], [0.0, b]])),
        4 => turned(vec![arc([a, 0.0], b / 6.5 * 1.9, 0.0, TAU)]),
        _ => {
            let outline = solid(rect([-a / 2.0, -b / 2.0], [a, b]));
            extrude(&across, &[outline], 0.0, c).unwrap().0
        }
    }
}

/// でたらめな、スプラインの断面の押し出しと回転。
fn smooth_shape(dice: &mut Dice, snap: bool) -> Body {
    let mut at = |lo: f64, hi: f64| roll(dice, snap, lo, hi);
    let center = [at(-3.0, 3.0), at(-3.0, 3.0), at(-3.0, 3.0)];
    let axis = if snap {
        let mut axis = [0.0; 3];
        axis[(at(0.0, 2.9) as usize).min(2)] = 1.0;
        axis
    } else {
        unit([at(-1.0, 1.0), at(-1.0, 1.0), at(0.1, 1.0)])
    };
    let x = sideways(axis);
    let kind = at(0.0, 3.99) as usize;
    let radii: [f64; 6] = std::array::from_fn(|_| at(2.0, 5.0));
    let turned = |outline| {
        let up = [[0.0, 0.0], [0.0, 1.0]];
        let frame = Frame::new(center, x, axis);
        revolve(&frame, &[solid(outline)], up, TAU).unwrap().0
    };
    let [a, b, c, d, e, _] = radii;
    match kind {
        0 | 1 => {
            let outline = match kind {
                0 => blob([0.0, 0.0], &radii),
                _ => arch(
                    &[[a, -3.0], [b, -1.0], [c, 1.0], [d, 3.0]],
                    &[[-e, 3.0], [-e, -3.0]],
                ),
            };
            let frame = Frame::new(center, x, cross(axis, x));
            extrude(&frame, &[solid(outline)], -b, c).unwrap().0
        }
        // 両端が軸に着く（極）
        2 => turned(arch(&[[0.0, -a], [b, -1.0], [c, 1.0], [0.0, d]], &[])),
        // 縦にも 1 周する輪
        _ => turned(blob([a + 4.0, 0.0], &[b, c, d, e].map(|r| r / 2.0))),
    }
}

/// 種 `seed` の列の、スプラインの形と、ほかの形の組。
fn smooth_pairs(seed: u64) -> impl Iterator<Item = (usize, Body, Body)> {
    let mut dice = Dice(seed * 7919 + 29);
    (0..).map(move |round| {
        let snap = round % 2 == 0;
        let a = smooth_shape(&mut dice, snap);
        let b = match round % 3 {
            0 => smooth_shape(&mut dice, snap),
            _ => round_shape(&mut dice, snap),
        };
        (round, a, b)
    })
}

/// 種 `seed` の列の、`round` 番目の組。
fn round_pairs(seed: u64) -> impl Iterator<Item = (usize, Body, Body)> {
    let mut dice = Dice(seed * 7919 + 13);
    (0..).map(move |round| {
        let snap = round % 2 == 0;
        let a = round_shape(&mut dice, snap);
        (round, a, round_shape(&mut dice, snap))
    })
}

/// メッシュが閉じていて、体積が弦の離れ × 表面積の範囲で合う。
fn assert_mesh_fits(body: &Body) {
    const CHORD: f64 = 0.02;
    let mesh = mesh(body, CHORD).unwrap_or_else(|e| panic!("{e}\n{body}"));
    assert_watertight(&mesh);
    let (exact, rough) = (volume(body), mesh_volume(&mesh));
    assert!(
        (exact - rough).abs() < CHORD * mesh_area(&mesh) + 1e-6,
        "{exact} {rough}\n{body}"
    );
}

/// 種ごとに 30 組ずつ、式が成り立つことを確かめる。1 つ失敗しても止まらず、失敗した組を全部並べる。
/// 広く調べるときは種を増やす: `AGENTCAD_SEEDS=60`
fn assert_all_add_up<I: Iterator<Item = (usize, Body, Body)>>(pairs: impl Fn(u64) -> I + Sync, seeds: u64) {
    let wider = std::env::var("AGENTCAD_SEEDS").ok().and_then(|n| n.parse().ok());
    let seeds: u64 = wider.unwrap_or(seeds);
    let next = AtomicU64::new(0);
    let run = || {
        let (mut refused, mut failed) = (Vec::new(), Vec::new());
        loop {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            if seed >= seeds {
                return (refused, failed);
            }
            for (round, a, b) in pairs(seed).take(30) {
                let name = format!("{seed}/{round}");
                match std::panic::catch_unwind(|| assert_adds_up(&name, &a, &b, assert_mesh_fits)) {
                    Ok(0) => {}
                    Ok(_) => refused.push(name),
                    Err(_) => failed.push(name),
                }
            }
        }
    };
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let (refused, failed): (Vec<_>, Vec<_>) = std::thread::scope(|scope| {
        let all: Vec<_> = (0..workers).map(|_| scope.spawn(run)).collect();
        all.into_iter().map(|h| h.join().unwrap()).unzip()
    });
    let (refused, failed) = (refused.concat(), failed.concat());
    println!("断った組 {refused:?}");
    assert!(failed.is_empty(), "失敗した組 {failed:?}");
    // 特例: 種 5 つにつき 1 組ほど、断っても合格にする（2026-12-25 の実際の数は、ふだんの種で 0）
    assert!(refused.len() as u64 <= 1 + seeds / 5, "{refused:?}");
}

#[test]
fn volumes_add_up_for_round_shapes() {
    assert_all_add_up(round_pairs, 6);
}

#[test]
fn volumes_add_up_for_smooth_shapes() {
    assert_all_add_up(smooth_pairs, 4);
}

/// 一度は失敗した組。どれも、まれな置き方で見つかった。
#[test]
fn stubborn_pairs_of_round_shapes() {
    const PAIRS: [(u64, usize, &str); 13] = [
        (0, 21, "球の薄い三日月。粗い折れ線では、外形の向きが逆に見える"),
        (
            0,
            32,
            "縁が円すいの頂点を通り、頂点のまわりが 2 つのセルに分かれる",
        ),
        (0, 4, "トーラスの面を、左右両方の側から刻む"),
        (2, 9, "トーラスの穴が、切り開く線より 1 周下に写る"),
        (4, 90, "円に双曲線の頂上が接する角"),
        (6, 63, "管の輪切りの帯に、もう 1 つ穴がある"),
        (7, 35, "縁が球の極をかすめる"),
        (8, 1, "円すいの頂点の向こう側を、平面が通る"),
        (11, 1, "円すいの先が、相手の縁を 0.005 だけ越える"),
        (22, 20, "弧の横の端が、ちょうど視線の上にある"),
        (22, 72, "空洞が、外の殻に 1 点で触れる"),
        (33, 74, "トーラスに、上下対称な 2 つの穴"),
        (
            38,
            21,
            "円の縁が箱の稜線をかすめ、2 つの交点が 1.25e-6 だけ離れて並ぶ",
        ),
    ];
    std::thread::scope(|scope| {
        for (seed, round, why) in PAIRS {
            scope.spawn(move || {
                let (_, a, b) = round_pairs(seed).nth(round).unwrap();
                let name = format!("{seed}/{round}（{why}）");
                assert_eq!(assert_adds_up(&name, &a, &b, assert_mesh_fits), 0, "{name}");
            });
        }
    });
}

/// 以前に失敗した、スプラインの形の組。
#[test]
fn stubborn_pairs_of_smooth_shapes() {
    const PAIRS: [(u64, usize, &str); 4] = [
        (0, 24, "8 の字の交点と、横へ見る高さがちょうど同じ"),
        (22, 24, "交線の枝が浅く交差し、隣の枝へ乗り移りやすい"),
        (11, 12, "交線が、くびれから出て同じくびれへ戻る"),
        (8, 8, "縦にも 1 周する面に、切れ込みが 1 つだけ付く"),
    ];
    std::thread::scope(|scope| {
        for (seed, round, why) in PAIRS {
            scope.spawn(move || {
                let (_, a, b) = smooth_pairs(seed).nth(round).unwrap();
                let name = format!("{seed}/{round}（{why}）");
                assert_eq!(assert_adds_up(&name, &a, &b, assert_mesh_fits), 0, "{name}");
            });
        }
    });
}

/// 大きな曲面の隅にかかる小さな箱。交線を探す網の目が箱より大きいと、線を見落とす。
#[test]
fn a_small_block_on_a_huge_round_part() {
    let half = |r: f64| [[0.0, 0.0], [r, 0.0], [r * 0.6, r * 0.4], [0.0, r * 0.4]];
    let up = [[0.0, 0.0], [0.0, 1.0]];
    let part = revolve(&flat(), &[solid(polygon(&half(1000.0)))], up, TAU)
        .unwrap()
        .0;
    // 回転の軸は y。斜面のいちばん外側の少し内に、軸に正対する面を持つ箱を置く
    let (sin, cos) = 0.3f64.sin_cos();
    let on = Frame::new([0.0; 3], [cos, 0.0, sin], [0.0, 1.0, 0.0]);
    let at = on.point([798.9, 200.0], -1.0);
    let block = extrude(&on.moved_to(at), &[solid(rect([0.0, 0.0], [2.0, 3.0]))], 0.0, 2.0);
    assert_eq!(
        assert_adds_up("小さな箱", &part, &block.unwrap().0, assert_mesh_fits),
        0
    );
}
