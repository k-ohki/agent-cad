use super::*;
use crate::curves2::P2;
use crate::geom::{distance, standard_plane, Plane};
use crate::kernel::profile::{Loop, Profile, Segment, SegmentKind};
use crate::kernel::Kernel;
use crate::naming::name_result;
use MateKind::*;

/// 合致の参照。
fn at(comp: &str, name: &str) -> Ref {
    (comp.into(), name.into())
}

fn polygon(points: &[P2]) -> Loop {
    let next = |i: usize| points[(i + 1) % points.len()];
    let side = |(i, &p): (usize, &P2)| Segment::line(&format!("L{i}"), p, next(i));
    points.iter().enumerate().map(side).collect()
}

fn circle(center: P2, radius: f64) -> Loop {
    vec![Segment {
        kind: SegmentKind::Circle { radius },
        tag: "C".into(),
        points: vec![center],
    }]
}

/// 面の名前が `<id>/start`・`<id>/end`・`<id>/side/…` になるボディ。
fn body(id: &str, plane: Plane, loops: Vec<Loop>, depth: f64) -> Option<Body> {
    let made = Kernel::Prism.extrude(&Profile { plane, loops }, depth).unwrap();
    let names = name_result(id, &made, &[]).into();
    Some(Body {
        shape: made.shape,
        names,
    })
}

fn plane(name: &str) -> Plane {
    standard_plane(name).unwrap()
}

/// 板と、その横の `hole` に立てた同じ高さの半径 1 の円柱（簡易カーネルは穴を作れないので、穴の代わり）。
fn block(hole: P2, thickness: f64) -> Option<Body> {
    let outline = polygon(&[[20.0, 0.0], [30.0, 0.0], [30.0, 5.0], [20.0, 5.0]]);
    body("B", plane("Front"), vec![outline, circle(hole, 1.0)], thickness)
}

fn tilt() -> Quat {
    quat::about([1.0, 1.0, 0.0], 20.0)
}

/// 板（最初の部品なので固定）と、わざとずらして傾けたピン。
fn block_and_pin() -> Assembly {
    let mut a = Assembly::default();
    a.models
        .insert("block".into(), Model::Part(block([5.0, 2.5], 4.0)));
    let pin = body("P", plane("Front"), vec![circle([0.0, 0.0], 1.0)], 8.0);
    a.models.insert("pin".into(), Model::Part(pin));
    a.add("b", "block", [0.0; 3], quat::IDENTITY, None);
    a.add("p", "pin", [1.0, 7.0, 9.0], tilt(), None);
    a
}

fn mate(a: &mut Assembly, kind: MateKind, r1: Ref, r2: Ref, value: Option<f64>) -> String {
    let m = a.new_mate(kind, &r1, &r2, value, None).unwrap();
    a.insert_mate(m)
}

fn into_hole(a: &mut Assembly) {
    mate(a, Concentric, at("b", "B/side/C"), at("p", "P/side/C"), None);
}

fn origin_of(a: &Assembly, comp: &str) -> P3 {
    a.component(comp).unwrap().place([0.0; 3])
}

fn turned(a: &Assembly, comp: &str, v: P3) -> P3 {
    quat::rotate(a.component(comp).unwrap().rotation, v)
}

fn near(a: P3, b: P3) -> bool {
    distance(a, b) < 1e-6
}

const Z: P3 = [0.0, 0.0, 1.0];

#[test]
fn the_first_component_is_fixed() {
    let mut a = block_and_pin();
    let r = a.solve().unwrap();
    assert!(a.component("b").unwrap().fixed && !a.component("p").unwrap().fixed);
    assert_eq!((r.dof, r.state), (6, "under"));
    assert_eq!((r.component_dof["b"], r.component_dof["p"]), (0, 6));
}

#[test]
fn a_pin_goes_into_its_hole() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.component_dof["p"]), ("ok", 2)); // 軸の向きの移動と回転
    mate(&mut a, Coincident, at("b", "B/end"), at("p", "P/start"), None);
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.component_dof["p"], r.redundant), ("ok", 1, vec![]));
    assert!(near(origin_of(&a, "p"), [5.0, 2.5, 4.0]));
    assert!(near(turned(&a, "p", Z), Z)); // 面を突き合わせるので、上を向く
}

/// 開いて解き直すだけで、保存した内容から変わらない。
#[test]
fn solving_again_does_not_move_parts_by_rounding() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    mate(&mut a, Coincident, at("b", "B/end"), at("p", "P/start"), None);
    a.solve().unwrap();
    for (slip, is_kept) in [(4e-10, true), (1e-4, false)] {
        a.component_mut("p").unwrap().rotation[1] += slip;
        let saved = a.definition.clone();
        assert_eq!(a.solve().unwrap().status, "ok");
        assert_eq!(a.definition == saved, is_kept, "{slip}");
    }
}

#[test]
fn distances_and_angles_are_kept() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    mate(&mut a, Distance, at("b", "B/end"), at("p", "P/start"), Some(3.0));
    mate(&mut a, Angle, at("b", "Right"), at("p", "Right"), Some(30.0));
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.dof, r.state), ("ok", 0, "full"));
    assert!((origin_of(&a, "p")[2] - 7.0).abs() < 1e-6);
    let x = turned(&a, "p", [1.0, 0.0, 0.0]);
    assert!((x[0].acos().to_degrees() - 30.0).abs() < 1e-5);
}

#[test]
fn contradictions_and_redundant_mates_are_named() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    mate(&mut a, Distance, at("b", "B/end"), at("p", "P/start"), Some(3.0));
    a.solve().unwrap();
    let pose = a.component("p").unwrap().clone();
    let last = mate(&mut a, Distance, at("b", "B/end"), at("p", "P/start"), Some(5.0));
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.conflicting), ("inconsistent", vec![last.clone()]));
    assert_eq!(a.component("p").unwrap(), &pose); // 解けないときは動かさない
    a.mate_mut(&last).unwrap().value = Some(3.0);
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.state, r.redundant), ("ok", "over", vec![last]));
}

#[test]
fn dragging_moves_only_where_the_mates_allow() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    a.solve().unwrap();
    a.drag("p", [20.0, 20.0, 15.0]).unwrap();
    assert!(near(origin_of(&a, "p"), [5.0, 2.5, 15.0]));
}

#[test]
fn mates_are_undone_and_saved() {
    let mut a = block_and_pin();
    let done = a.transaction("合致", |a| {
        into_hole(a);
        Ok(())
    });
    assert_eq!(done, Ok(()));
    a.undo();
    assert!(a.definition.mates.is_empty());
    a.redo();
    assert_eq!(a.definition.mates.len(), 1);
    let mut again = Assembly::from_value(a.to_value()).unwrap();
    assert_eq!(again.definition, a.definition);
    again.models = std::mem::take(&mut a.models);
    assert_eq!(again.solve().unwrap().status, "ok");
}

#[test]
fn mates_follow_a_changed_part() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    mate(&mut a, Coincident, at("b", "B/end"), at("p", "P/start"), None);
    a.solve().unwrap();
    a.models
        .insert("block".into(), Model::Part(block([7.0, 2.5], 6.0)));
    assert_eq!(a.solve().unwrap().status, "ok");
    assert!(near(origin_of(&a, "p"), [7.0, 2.5, 6.0]));
}

/// 面の向きは、始めの姿勢に関係なく守られる。
#[test]
fn faces_meet_the_right_way_round_from_any_start() {
    let starts = [
        quat::IDENTITY,
        quat::about([1.0, 0.0, 0.0], 180.0),
        quat::about([1.0, 2.0, 0.0], 150.0),
    ];
    for start in starts {
        let mut a = block_and_pin();
        a.component_mut("p").unwrap().rotation = start;
        into_hole(&mut a);
        mate(&mut a, Coincident, at("b", "B/end"), at("p", "P/start"), None);
        let r = a.solve().unwrap();
        assert!(r.status == "ok" && r.flipped.is_empty());
        assert!(near(turned(&a, "p", Z), Z));
    }
    let mut a = block_and_pin();
    let (top, bottom) = (at("b", "B/end"), at("p", "P/start"));
    let m = a.new_mate(Coincident, &top, &bottom, None, Some(true)).unwrap();
    a.insert_mate(m);
    assert_eq!(a.solve().unwrap().status, "ok");
    assert!(near(turned(&a, "p", Z), [0.0, 0.0, -1.0])); // 同じ向きと決めれば、裏返しで付く
}

#[test]
fn an_axis_can_lie_in_a_plane() {
    let mut a = block_and_pin();
    mate(&mut a, Coincident, at("p", "P/side/C"), at("b", "B/end"), None);
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.component_dof["p"]), ("ok", 4));
    assert!(turned(&a, "p", Z)[2].abs() < 1e-7 && (origin_of(&a, "p")[2] - 4.0).abs() < 1e-7);
}

#[test]
fn impossible_mates_are_refused() {
    let a = block_and_pin();
    let refused = |kind, r1: Ref, r2: Ref| a.new_mate(kind, &r1, &r2, None, None).is_err();
    assert!(refused(Concentric, at("b", "B/end"), at("p", "P/side/C")));
    assert!(refused(Parallel, at("b", "Origin"), at("p", "P/side/C")));
    assert!(refused(Coincident, at("b", "B/end"), at("b", "Right")));
    assert!(refused(Tangent, at("b", "B/end"), at("p", "P/start")));
}

#[test]
fn a_roller_stays_on_the_plane_it_touches() {
    let mut a = block_and_pin();
    let roller = body("R", plane("Top"), vec![circle([0.0, 0.0], 2.0)], 5.0);
    a.models.insert("roller".into(), Model::Part(roller));
    let tilted = quat::about([1.0, 0.0, 0.0], 25.0);
    a.add("r", "roller", [3.0, 1.0, 9.0], tilted, None);
    mate(&mut a, Tangent, at("r", "R/side/C"), at("b", "B/end"), None);
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.component_dof["r"]), ("ok", 4));
    assert!((origin_of(&a, "r")[2] - 6.0).abs() < 1e-6); // 面 z = 4 と半径 2
    assert!(turned(&a, "r", [0.0, 1.0, 0.0])[2].abs() < 1e-7);
    a.drag("r", [8.0, 3.0, 20.0]).unwrap();
    assert!((origin_of(&a, "r")[2] - 6.0).abs() < 1e-6);
}

#[test]
fn locked_components_move_as_one() {
    let mut a = block_and_pin();
    a.component_mut("b").unwrap().fixed = false;
    a.add("base", "block", [0.0; 3], quat::IDENTITY, Some(true));
    mate(&mut a, Lock, at("b", ""), at("p", ""), None);
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.dof), ("ok", 6));
    mate(&mut a, Coincident, at("base", "B/end"), at("b", "Right"), None);
    mate(&mut a, Angle, at("base", "Right"), at("b", "B/end"), Some(40.0));
    assert_eq!(a.solve().unwrap().status, "ok");
    // 板の座標で見たピンの位置と軸は変わらない
    let back = quat::inverse(a.component("b").unwrap().rotation);
    let apart = sub(origin_of(&a, "p"), origin_of(&a, "b"));
    assert!(near(quat::rotate(back, apart), [1.0, 7.0, 9.0]));
    assert!(near(
        quat::rotate(back, turned(&a, "p", Z)),
        quat::rotate(tilt(), Z)
    ));
}

#[test]
fn axes_are_kept_apart() {
    let from_hole = |a: &Assembly| {
        let [x, y, _] = origin_of(a, "p");
        (x - 5.0).hypot(y - 2.5)
    };
    let mut a = block_and_pin();
    mate(
        &mut a,
        Distance,
        at("b", "B/side/C"),
        at("p", "P/side/C"),
        Some(3.0),
    );
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.component_dof["p"]), ("ok", 3));
    assert!((from_hole(&a) - 3.0).abs() < 1e-6 && (turned(&a, "p", Z)[2].abs() - 1.0).abs() < 1e-6);
    let mut a = block_and_pin();
    mate(
        &mut a,
        Distance,
        at("p", "Origin"),
        at("b", "B/side/C"),
        Some(2.0),
    );
    let r = a.solve().unwrap();
    assert_eq!((r.status, r.component_dof["p"]), ("ok", 5));
    assert!((from_hole(&a) - 2.0).abs() < 1e-6);
}

/// 部品の原点から遠い軸のまわりに、角度の合致で一度に 90° 開ける（D70）。
#[test]
fn a_door_far_from_the_origin_opens_at_once() {
    let hinge = || circle([-470.0, -480.0], 5.0); // Top の座標は (x, −z)
    let slope = polygon(&[[0.0, 0.0], [100.0, 100.0], [0.0, 100.0]]);
    let panel = polygon(&[
        [-400.0, -465.0],
        [400.0, -465.0],
        [400.0, -435.0],
        [-400.0, -435.0],
    ]);
    let top = plane("Top");
    let mut a = Assembly::default();
    let frame = body("F", top.raised(1000.0), vec![hinge(), slope], 150.0);
    let door = body("D", top.raised(1150.0), vec![hinge(), panel], 500.0);
    a.models.insert("frame".into(), Model::Part(frame));
    a.models.insert("door".into(), Model::Part(door));
    a.add("f", "frame", [0.0; 3], quat::IDENTITY, None);
    a.add("d", "door", [0.0; 3], quat::IDENTITY, None);
    mate(&mut a, Concentric, at("f", "F/side/C"), at("d", "D/side/C"), None);
    mate(&mut a, Coincident, at("f", "F/end"), at("d", "D/start"), None);
    let angle = mate(
        &mut a,
        Angle,
        at("f", "F/side/L0"),
        at("d", "D/side/L0"),
        Some(45.0),
    );
    assert_eq!(a.solve().unwrap().status, "ok");
    a.mate_mut(&angle).unwrap().value = Some(135.0);
    assert_eq!(a.solve().unwrap().status, "ok");
    let door = a.component("d").unwrap();
    assert!(distance(door.place([440.0, 1400.0, 430.0]), [-420.0, 1400.0, 1390.0]) < 1e-3);
    assert!(near(door.place([-470.0, 1400.0, 480.0]), [-470.0, 1400.0, 480.0]));
}

#[test]
fn a_mate_follows_its_expression() {
    let mut a = block_and_pin();
    into_hole(&mut a);
    let id = mate(&mut a, Distance, at("b", "B/end"), at("p", "P/start"), Some(1.0));
    a.definition.variables.insert("gap".into(), "2 * 3".into());
    a.mate_mut(&id).unwrap().expr = Some("gap + 1".into());
    assert_eq!(a.solve().unwrap().status, "ok");
    assert!((origin_of(&a, "p")[2] - 11.0).abs() < 1e-6);
    a.mate_mut(&id).unwrap().expr = Some("nothing".into());
    let r = a.solve().unwrap();
    assert!(r.status == "ok" && r.expr_errors.contains_key(&id)); // 値は前のまま
}

/// 部品がまっすぐ置いてあって、残差の傾きがちょうど 0 になる向き（直角・平行）からでも解ける。
#[test]
fn mates_are_solved_from_square_starts() {
    let turns = [
        quat::IDENTITY,
        quat::about([1.0, 0.0, 0.0], 90.0),
        quat::about([0.0, 1.0, 0.0], 90.0),
        quat::about([0.0, 0.0, 1.0], 90.0),
        quat::about([1.0, 0.0, 0.0], 180.0),
    ];
    let mut failed = Vec::new();
    for (kind, value) in [
        (Coincident, None),
        (Distance, Some(3.0)),
        (Parallel, None),
        (Perpendicular, None),
        (Angle, Some(30.0)),
        (Angle, Some(90.0)),
        (Tangent, None),
        (Concentric, None),
    ] {
        for a_name in ["Front", "Top", "Right", "B/end", "B/side/C"] {
            for b_name in ["Front", "Top", "P/end", "P/side/C"] {
                for (i, turn) in turns.into_iter().enumerate() {
                    let mut a = block_and_pin();
                    a.component_mut("p").unwrap().rotation = turn;
                    let Ok(m) = a.new_mate(kind, &at("b", a_name), &at("p", b_name), value, None) else {
                        continue;
                    };
                    a.insert_mate(m);
                    if a.solve().unwrap().status != "ok" {
                        failed.push(format!("{kind:?} {value:?} {a_name} {b_name} {i}"));
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{} 件: {failed:#?}", failed.len());
}

/// 閉じた扉（0°）から、角度の合致で開く。軸はヒンジのまま。
#[test]
fn a_closed_door_opens_from_zero_degrees() {
    let mut a = block_and_pin();
    a.component_mut("p").unwrap().rotation = quat::IDENTITY;
    into_hole(&mut a);
    mate(&mut a, Coincident, at("b", "B/end"), at("p", "P/start"), None);
    let angle = mate(&mut a, Angle, at("b", "Right"), at("p", "Right"), None);
    for value in [0.0, 30.0, 180.0, 90.0, 0.0] {
        a.mate_mut(&angle).unwrap().value = Some(value);
        assert_eq!(a.solve().unwrap().status, "ok", "{value}°");
        let x = turned(&a, "p", [1.0, 0.0, 0.0]);
        assert!((x[0].clamp(-1.0, 1.0).acos().to_degrees() - value).abs() < 1e-3);
        assert!(near(turned(&a, "p", Z), Z) && near(origin_of(&a, "p"), [5.0, 2.5, 4.0]));
    }
}

#[test]
fn a_subassembly_is_one_rigid_part() {
    // 箱の上に同じ箱を重ねたサブアセンブリを、横に置いて回し、中の箱の面で合致する
    let mut a = Assembly::default();
    a.models
        .insert("block".into(), Model::Part(block([5.0, 2.5], 4.0)));
    let mut inner = Assembly::default();
    inner.add("下<1>", "block", [0.0; 3], quat::IDENTITY, None);
    inner.add("上<1>", "block", [0.0, 0.0, 4.0], quat::IDENTITY, None);
    let parts = inner.definition.components.values().cloned().collect();
    a.models.insert("stack".into(), Model::Assembly(parts));
    a.add("台<1>", "block", [0.0; 3], quat::IDENTITY, None);
    let quarter = quat::about([0.0, 0.0, 1.0], 90.0);
    a.add("組<1>", "stack", [40.0, 0.0, 0.0], quarter, None);
    let r = |c: &str, name: &str| (c.to_owned(), name.to_owned());
    let top = a.world(&r("組<1>", "上<1>/B/end")).unwrap();
    assert!((top.origin()[2] - 8.0).abs() < 1e-9 && top.origin()[0] > 30.0);
    assert!(a.world(&r("組<1>", "上<2>/B/end")).is_err());
    let mate = a
        .new_mate(
            Distance,
            &r("台<1>", "B/end"),
            &r("組<1>", "上<1>/B/end"),
            Some(10.0),
            Some(true),
        )
        .unwrap();
    let id = a.insert_mate(mate);
    assert_eq!(a.solve().unwrap().status, "ok");
    assert!((a.component("組<1>").unwrap().position[2] - 6.0).abs() < 1e-6);
    // 値を式で決める。読めない変数なら、値はそのまま
    a.definition.variables.insert("gap".into(), "3 * 4".into());
    a.mate_mut(&id).unwrap().expr = Some("gap + 1".into());
    a.solve().unwrap();
    assert!((a.component("組<1>").unwrap().position[2] - 9.0).abs() < 1e-6);
    a.definition.variables.clear();
    let solved = a.solve().unwrap();
    assert!(solved.expr_errors[&id].contains("gap") && a.definition.mates[&id].value == Some(13.0));
}

#[test]
fn a_drawer_slides_along_the_direction_its_mates_leave() {
    let mut a = Assembly::default();
    a.models
        .insert("block".into(), Model::Part(block([5.0, 2.5], 4.0)));
    a.add("棚<1>", "block", [0.0; 3], quat::IDENTITY, None);
    a.add("引き出し<1>", "block", [0.0; 3], quat::IDENTITY, None);
    let r = |c: &str, name: &str| (c.to_owned(), name.to_owned());
    let mut join = |plane: &str, kind: MateKind, value: Option<f64>| {
        let mate = a.new_mate(
            kind,
            &r("棚<1>", plane),
            &r("引き出し<1>", plane),
            value,
            Some(true),
        );
        a.insert_mate(mate.unwrap());
        a.joints()
            .unwrap()
            .iter()
            .map(|j| (j.slides, j.direction.map(f64::abs)))
            .collect::<Vec<_>>()
    };
    assert_eq!(join("Top", Coincident, None), []);
    assert_eq!(join("Right", Coincident, None), [(true, [0.0, 0.0, 1.0])]);
    // 出す長さを距離で決めてあっても、その向きに動かせる
    assert_eq!(join("Front", Distance, Some(3.0)), [(true, [0.0, 0.0, 1.0])]);
}

/// 配置（D162）: つながった部品は形を保って動き、合致を解き直しても動かない。
#[test]
fn placing_moves_connected_components_as_one() {
    let mut a = block_and_pin();
    a.models.insert("cap".into(), Model::Part(block([5.0, 2.5], 1.0)));
    a.add("c", "cap", [2.0, 3.0, 4.0], tilt(), None);
    a.add("far", "cap", [90.0, 0.0, 0.0], quat::IDENTITY, None);
    mate(&mut a, Lock, at("p", ""), at("c", ""), None);
    assert_eq!(a.connected("c").unwrap(), ["c", "p"]);
    let before = a.definition.clone();
    // 点 (1, 2, 3) を通る縦の軸で 90°: (x, z) の差は (z, -x) になる
    let (about, shift) = ([1.0, 2.0, 3.0], [10.0, 20.0, 30.0]);
    a.place("c", quat::about([0.0, 1.0, 0.0], 90.0), about, shift)
        .unwrap();
    for id in ["p", "c"] {
        let [x, y, z] = before.components[id].position;
        let expected = [1.0 + (z - 3.0) + 10.0, y + 20.0, 3.0 - (x - 1.0) + 30.0];
        assert!(near(origin_of(&a, id), expected), "{id}");
    }
    assert_eq!(a.definition.components["far"], before.components["far"]);
    let placed = a.definition.clone();
    assert_eq!(a.solve().unwrap().status, "ok");
    assert_eq!(a.definition, placed);
}

#[test]
fn placing_is_refused_when_held_by_a_fixed_component() {
    let mut a = block_and_pin();
    let still = |a: &mut Assembly, comp: &str| a.place(comp, quat::IDENTITY, [0.0; 3], [1.0, 0.0, 0.0]);
    assert!(still(&mut a, "b").unwrap_err().0.contains("固定"));
    still(&mut a, "p").unwrap();
    into_hole(&mut a);
    let before = a.definition.clone();
    assert!(still(&mut a, "p").unwrap_err().0.contains("b"));
    assert_eq!(a.definition, before);
    // 抑制した合致では、つながらない
    a.definition.mates.values_mut().for_each(|m| m.suppressed = true);
    still(&mut a, "p").unwrap();
}
