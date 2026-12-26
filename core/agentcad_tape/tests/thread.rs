//! 答えの分かる通り道で確かめる。

use std::f64::consts::PI;

use agentcad_tape::run::{range, run};
use agentcad_tape::vec3::{along, cross, dot, norm, scale, sub, unit, V3};
use agentcad_tape::{path, roll_radius, thread, Mesh, Pulley, Stop, Tape};

const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
const W: f64 = 30.0;
const T: f64 = 0.1;

fn stop(center: V3, axis: V3, radius: f64, side: f64) -> Stop {
    let pulley = Pulley {
        center,
        axis,
        radius,
        width: 40.0,
    };
    Stop {
        pulley,
        side,
        turns: 0,
        flip: false,
        wound: 0.0,
    }
}

fn close(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} ≠ {b}（許す差 {tolerance}）");
}

fn made(stops: &[Stop]) -> Tape {
    let tape = thread(stops, W, T).unwrap();
    never_sinks(stops, &tape.mesh);
    is_closed(&tape.mesh);
    tape
}

/// どの三角形も、プーリーの円筒の中に入らない（重心・辺の中点・頂点で見る）。
fn never_sinks(stops: &[Stop], mesh: &Mesh) {
    for s in stops {
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| mesh.positions[i]);
            let mix = |x: f64, y: f64| along(along(a, sub(b, a), x), sub(c, a), y);
            for p in [
                a,
                mix(0.5, 0.0),
                mix(0.0, 0.5),
                mix(0.5, 0.5),
                mix(1.0 / 3.0, 1.0 / 3.0),
            ] {
                let d = sub(p, s.pulley.center);
                let z = dot(d, s.pulley.axis);
                let r = norm(along(d, s.pulley.axis, -z));
                assert!(
                    r > s.pulley.radius - 1e-6 || z.abs() > s.pulley.width,
                    "沈む: {r}"
                );
            }
        }
    }
}

/// 辺はどれも、逆向きの三角形とちょうど 1 回ずつ共有する。
fn is_closed(mesh: &Mesh) {
    let mut seen = std::collections::HashMap::new();
    for t in &mesh.triangles {
        for k in 0..3 {
            *seen.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    assert!(seen
        .iter()
        .all(|(&(a, b), &n)| n == 1 && seen.get(&(b, a)) == Some(&1)));
}

fn volume(mesh: &Mesh) -> f64 {
    let part = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| mesh.positions[i]);
        dot(a, cross(b, c)) / 6.0
    };
    mesh.triangles.iter().map(part).sum()
}

#[test]
fn parallel_pulleys_give_arcs_and_common_tangents() {
    // 同じ半径の 3 つ。真ん中だけ上にあり、テープは全部の上を通る
    let r = 20.0;
    let stops = [
        stop([0.0, 0.0, 0.0], Z, r, -1.0),
        stop([200.0, 150.0, 0.0], Z, r, -1.0),
        stop([400.0, 0.0, 0.0], Z, r, -1.0),
    ];
    let tape = made(&stops);
    // 上を平行に通る。巻き付き角は、向きの変わった角度
    let turn = 2.0 * (150.0f64 / 200.0).atan();
    close(tape.stops[1].wrap, turn.to_degrees(), 1e-9);
    close(tape.length, 500.0 + (r + T / 2.0) * turn, 1e-9);
    assert!(tape
        .stops
        .iter()
        .all(|s| s.twist.abs() < 1e-9 && s.lean.abs() < 1e-9 && s.offset[0].abs() < 1e-9));
    assert!(tape.notes.is_empty(), "{:?}", tape.notes);
    // 筒 2 つと帯。面を円筒の外に出す分（0.05 mm 以下）だけ違う
    let rolls = 2.0 * PI * ((r + T).powi(2) - r * r) * W;
    close(volume(&tape.mesh) / (tape.length * T * W + rolls), 1.0, 0.003);
}

#[test]
fn a_crossed_tape_touches_with_its_other_face_and_does_not_twist() {
    let (r, d) = (30.0, 200.0);
    let stops = [stop([0.0; 3], Z, r, 1.0), stop([d, 0.0, 0.0], Z, r, -1.0)];
    let tape = made(&stops);
    let c = r + T / 2.0;
    close(tape.length, (d * d - 4.0 * c * c).sqrt(), 1e-9);
    close(tape.stops[1].twist, 0.0, 1e-9);
}

#[test]
fn a_helix_unrolls_to_a_straight_line() {
    // 軸が平行で、終わりのリールだけ軸の向きに h ずれている。平らに広げれば直線なので、長さは三平方の定理になる
    let (r, h) = (50.0, 200.0);
    let mut stops = [
        stop([-300.0, 0.0, 0.0], Z, 20.0, 1.0),
        stop([0.0, 0.0, h / 2.0], Z, r, 1.0),
        stop([300.0, 0.0, h], Z, 20.0, 1.0),
    ];
    stops[1].turns = 2;
    let tape = made(&stops);
    let flat = {
        let mut level = stops;
        (0..3).for_each(|i| level[i].pulley.center[2] = 0.0);
        thread(&level, W, T).unwrap()
    };
    close(tape.length, flat.length.hypot(h), 1e-8);
    let lean = (h / flat.length).atan().to_degrees();
    tape.stops.iter().for_each(|s| close(s.lean, lean, 1e-8));
    close(tape.stops[1].wrap, flat.stops[1].wrap, 1e-8);
    assert!(tape.stops[1].wrap > 720.0);
    // 巻く間の進みは、ドラムの中央をはさんで両側に同じだけ
    close(tape.stops[1].offset[0], -tape.stops[1].offset[1], 1e-8);
}

#[test]
fn a_bar_at_45_degrees_turns_the_tape_by_90_degrees() {
    // x の向きに来たテープを、45° の棒に半周掛けると、y の向きに出ていく
    let bar = unit([1.0, 1.0, 0.0]);
    let stops = [
        stop([-300.0, 0.0, -20.0], Y, 20.0, 1.0),
        stop([0.0, 0.0, 0.0], bar, 10.0, 1.0),
        stop([0.0, 300.0, 20.0], X, 20.0, 1.0),
    ];
    let sides = path::sides(&stops.map(|s| s.pulley)).0;
    let tried = [[1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [-1.0, -1.0]]
        .into_iter()
        .find_map(|[a, c]| {
            let mut s = stops;
            (s[0].side, s[1].side, s[2].side) = (a, sides[1], c);
            let tape = thread(&s, W, T).ok()?;
            let p = tape.stops[1];
            ((p.wrap - 180.0).abs() < 15.0 && (p.lean.abs() - 45.0).abs() < 8.0).then_some((s, tape))
        });
    let (stops, tape) = tried.expect("45° の棒に半周掛かる向きがある");
    never_sinks(&stops, &tape.mesh);
    is_closed(&tape.mesh);
    // 伸び縮みしない: 体積 = 長さ × 幅 × 厚さ + リール
    let rolls = 2.0 * PI * (20.1f64.powi(2) - 400.0) * W;
    close(volume(&tape.mesh) / (tape.length * T * W + rolls), 1.0, 0.01);
}

#[test]
fn a_quarter_twist_turns_by_90_degrees_either_way() {
    let mut stops = [
        stop([0.0; 3], Z, 20.0, 1.0),
        stop([20.05, 300.0, -20.05], X, 20.0, 1.0),
    ];
    // 左右に 20.05 ずらしてあるので、テープは y に平行にまっすぐ上がる
    let tape = [1.0, -1.0].into_iter().find_map(|side| {
        stops[1].side = side;
        thread(&stops, W, T)
            .ok()
            .filter(|t| (t.length - 300.0).abs() < 1e-6)
    });
    let tape = tape.expect("まっすぐ上がる向きがある");
    close(tape.stops[1].twist.abs(), 90.0, 1e-6);
    close(tape.stops[1].lean, 0.0, 1e-6);
    stops[1].flip = true;
    let other = made(&stops);
    close(other.stops[1].twist, -tape.stops[1].twist, 1e-6);
}

#[test]
fn the_taut_line_is_the_shortest() {
    // 向きのばらばらな軸。触れる点を少し動かした線は、どれも長くなる
    let stops = [
        stop([0.0, 0.0, 0.0], Z, 40.0, 1.0),
        stop([250.0, -60.0, 30.0], unit([0.2, 0.1, 1.0]), 25.0, 1.0),
        stop([260.0, 240.0, 60.0], unit([0.3, -0.4, 1.0]), 30.0, 1.0),
        stop([-50.0, 260.0, 0.0], unit([0.0, 0.2, 1.0]), 40.0, 1.0),
    ];
    let radii = [40.05, 25.05, 30.05, 40.05];
    let contacts = path::taut(&stops, &radii).unwrap();
    // 間の 2 つのプーリーの、入りと出（角度, 位置）
    let length = |shift: &[f64; 8]| {
        let mut total = 0.0;
        let mut from = contacts[0].exit_point();
        for (k, c) in contacts[1..3].iter().enumerate() {
            let move_by =
                |[t, z]: [f64; 2], j: usize| [t + shift[4 * k + j] / c.radius, z + shift[4 * k + j + 1]];
            let (a, b) = (move_by(c.start, 0), move_by(c.end(), 2));
            total += norm(sub(c.frame.point(c.radius, a[0], a[1]), from));
            total += (c.radius * (b[0] - a[0])).hypot(b[1] - a[1]);
            from = c.frame.point(c.radius, b[0], b[1]);
        }
        total + norm(sub(contacts[3].entry_point(), from))
    };
    let best = length(&[0.0; 8]);
    for axis in 1..8 {
        // 軸に沿った動きだけを見る（角度の向きは、円筒の中を通る近道になりうる）
        if axis % 2 == 1 {
            for s in [-0.5, 0.5] {
                let mut shift = [0.0; 8];
                shift[axis] = s;
                assert!(length(&shift) > best, "{axis} {s}");
            }
        }
    }
    made(&stops);
}

#[test]
fn a_roll_grows_with_the_wound_length() {
    // 100 m、厚さ 0.1、芯 40: 断面積 = 長さ × 厚さ
    let r = roll_radius(40.0, T, 100_000.0);
    close(PI * (r * r - 1600.0), 100_000.0 * T, 1e-6);
    let mut stops = [
        stop([0.0; 3], Z, 40.0, 1.0),
        stop([400.0, 0.0, 0.0], Z, 40.0, 1.0),
    ];
    stops[0].wound = 100_000.0;
    let tape = made(&stops);
    close(tape.stops[0].radius, r, 1e-12);
    close(
        tape.length,
        (400.0f64.powi(2) - (r - 40.0 - T).powi(2)).sqrt(),
        1e-9,
    );
}

#[test]
fn what_cannot_be_threaded_is_refused_and_doubts_are_noted() {
    let a = stop([0.0; 3], Z, 20.0, 1.0);
    assert!(thread(&[a], W, T).is_err());
    assert!(thread(&[a, stop([200.0, 0.0, 0.0], Z, 20.0, 1.0)], W, 0.0).is_err());
    // 間のプーリーが、張った線に届いていない
    let stops = [
        a,
        stop([100.0, -8.0, 0.0], Z, 10.0, 1.0),
        stop([200.0, 0.0, 0.0], Z, 20.0, 1.0),
    ];
    let error = thread(&stops, W, T).unwrap_err();
    assert!(error.contains("2 番目"), "{error}");
    // 円筒どうしが重なっていて、接線が無い
    assert!(thread(&[a, stop([10.0, 0.0, 0.0], Z, 20.0, -1.0)], W, T).is_err());
    // 1 周の進みが幅より小さいらせん、幅からはみ出すプーリー
    let mut stops = [
        a,
        stop([200.0, 0.0, 5.0], Z, 20.0, 1.0),
        stop([400.0, 0.0, 10.0], Z, 20.0, 1.0),
    ];
    stops[1].turns = 1;
    stops[1].pulley.width = 31.0;
    let tape = thread(&stops, W, T).unwrap();
    assert!(
        tape.notes.iter().any(|n| n.contains("重なり")),
        "{:?}",
        tape.notes
    );
    assert!(
        tape.notes.iter().any(|n| n.contains("はみ出し")),
        "{:?}",
        tape.notes
    );
}

/// 送ると、出たテープの分だけ初めのリールが細り、終わりのリールが太る。回転は、巻きの数と、プーリーの上を滑らない長さ。
#[test]
fn running_moves_the_tape_from_reel_to_reel() {
    let mut stops = [
        stop([0.0; 3], Z, 40.0, -1.0),
        stop([200.0, 150.0, 0.0], Z, 20.0, -1.0),
        stop([400.0, 0.0, 0.0], scale(Z, -1.0), 40.0, 1.0),
    ];
    (stops[0].wound, stops[2].wound) = (40_000.0, 10_000.0);
    assert_eq!(range(&stops), [-10_000.0, 40_000.0]);
    let area = |r: f64| PI * (r * r - 40.0 * 40.0);
    for by in [-10_000.0, 0.0, 12_345.0, 40_000.0] {
        let now = run(&stops, W, T, by).unwrap();
        close(now.wound[0] + now.wound[1], 50_000.0, 1e-9);
        // 巻いた断面積 = 長さ × 厚さ。空のリールにも、1 枚の厚さは残る
        for (i, wound) in [(0, now.wound[0]), (2, now.wound[1])] {
            if wound > 0.0 {
                close(area(now.tape.stops[i].radius), wound * T, 1e-6);
            }
        }
        close(now.turns[1].angle, -by / (20.0 + T / 2.0), 1e-9);
        // リールの回転の数 = 巻きの厚さの差 ÷ テープの厚さ
        let radius = |wound: f64| (40.0f64 * 40.0 + wound * T / PI).sqrt();
        let first = (radius(40_000.0) - radius(40_000.0 - by)) / T;
        let last = (radius(10_000.0 + by) - radius(10_000.0)) / T;
        close(now.turns[0].angle, -2.0 * PI * first, 1e-6);
        close(now.turns[2].angle, 2.0 * PI * last, 1e-6);
    }
    assert!(run(&stops, W, T, 40_001.0).is_err() && run(&stops, W, T, -10_001.0).is_err());
}

/// 回転の速さと向きは、どこでもテープの進む速さと向きに合う（ひねり・らせんのあるところでも、軸のまわりの分）。
#[test]
fn every_pulley_turns_with_the_tape() {
    let mut drum = stop([0.0; 3], Z, 60.0, 1.0);
    drum.pulley.width = 300.0;
    drum.turns = 2;
    let mut stops = [
        stop([-300.0, 0.0, -80.0], Z, 40.0, 1.0),
        drum,
        stop([300.0, 0.0, 80.0], Z, 40.0, 1.0),
    ];
    (stops[0].wound, stops[2].wound) = (20_000.0, 20_000.0);
    let step = 1.0;
    let [a, b] = [0.0, step].map(|by| run(&stops, W, T, by).unwrap());
    for i in 0..3 {
        let turned = b.turns[i].angle - a.turns[i].angle;
        close(turned / step, a.turns[i].pace, 1e-5);
        let radius = a.tape.stops[i].radius - if i == 1 { T / 2.0 } else { 0.0 };
        let lean = a.tape.stops[i].lean.to_radians();
        close(a.turns[i].pace * radius, stops[i].side * lean.cos(), 1e-9);
    }
    assert!(a.tape.stops[1].lean.abs() > 1.0);
}

/// 目印は幅いっぱいの線で、送った分だけ進む。50 mm 送ると、次の目印の所に重なる。
#[test]
fn marks_travel_with_the_tape() {
    let mut stops = [
        stop([0.0; 3], Z, 40.0, -1.0),
        stop([400.0, 0.0, 0.0], Z, 40.0, -1.0),
    ];
    // 同じ太さのリールの間なので、テープは x の向きにまっすぐ進む
    (stops[0].wound, stops[1].wound) = (10_000.0, 10_000.0);
    let first = |by: f64| run(&stops, W, T, by).unwrap().marks;
    let (still, moved) = (first(0.0), first(10.0));
    assert_eq!(still.len(), 2 * 9);
    for [a, b] in &still {
        close(norm(sub(*a, *b)), W, 1e-9);
    }
    close(moved[0][0][0] - still[0][0][0], 10.0, 0.01);
    close(first(50.0)[0][0][0], still[0][0][0], 0.05);
}
