//! 3D スケッチと、線に沿って組んだフレーム。どの答えも、線の長さと断面の寸法から計算した値と比べる。

use std::f64::consts::SQRT_2;

use agentcad_frame::bracket::brackets;
use agentcad_frame::layout::{lay, Bar, Joint, Laid, Member, Path, Rules};
use agentcad_frame::list::cut_list;
use agentcad_frame::section::STANDARD;
use agentcad_frame::wire::{Spot, Wire};
use agentcad_frame::{Axis, P3};

fn spot(at: P3) -> Spot {
    Spot {
        at: Some(at),
        ..Spot::default()
    }
}

/// 点をつないだ線。軸に沿う線には、決まりが付く。
fn wire(lines: &[(P3, P3)]) -> Wire {
    let mut w = Wire::default();
    for &(a, b) in lines {
        let axis = Axis::ALL
            .into_iter()
            .find(|k| (0..3).filter(|i| *i != k.index()).all(|i| a[i] == b[i]));
        w.draw(&spot(a), &spot(b), axis).unwrap();
    }
    w
}

fn stand() -> Wire {
    let mut w = Wire::default();
    w.draw_box([0.0; 3], [600.0, 800.0, 400.0]).unwrap();
    w
}

fn bar(size: [f64; 2]) -> Bar {
    Bar {
        key: format!("{}x{}", size[0], size[1]),
        size,
        angle: 0.0,
    }
}

fn rules(first: Axis, joints: &[(&str, &[&str], bool)]) -> Rules {
    let joint = |&(at, order, miter): &(&str, &[&str], bool)| {
        let order = order.iter().map(|s| s.to_string()).collect();
        (at.to_string(), Joint { order, miter })
    };
    Rules {
        first,
        joints: joints.iter().map(joint).collect(),
    }
}

fn built(w: &Wire, size: [f64; 2], rules: &Rules) -> Laid {
    lay(&Path::from(w), &[], rules, |_| bar(size)).unwrap()
}

fn get<'a>(laid: &'a Laid, id: &str) -> &'a Member {
    laid.members.iter().find(|m| m.id == id).unwrap()
}

fn lengths(laid: &Laid) -> Vec<(f64, usize)> {
    let rows = cut_list(&laid.members);
    rows.iter().map(|r| (r.length, r.members.len())).collect()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

// ---------------------------------------------------------------- 3D スケッチ
#[test]
fn a_box_is_set_by_three_dimensions() {
    let mut w = stand();
    assert_eq!((w.points.len(), w.lines.len(), w.dims.len()), (8, 12, 3));
    // 角が原点にあるので、どこも動かない
    assert_eq!(w.freedom().unwrap().dof, 0);
    w.dims[0].value = 900.0;
    w.solve().unwrap();
    let far = w.points.values().map(|p| p.at[0]).fold(0.0, f64::max);
    near(far, 900.0);
    // もう決まっている所に、寸法は付かない
    let ends = w.lines["L3"].clone();
    assert_eq!(w.measure(ends, Some(Axis::X), None).unwrap(), None);
    // 原点から離した箱は、箱ごと 3 つの向きに動く
    let mut loose = Wire::default();
    loose.draw_box([10.0; 3], [1.0, 2.0, 3.0]).unwrap();
    assert_eq!(loose.freedom().unwrap().dof, 3);
}

#[test]
fn a_point_stays_on_its_line() {
    let mut w = stand();
    let post = w
        .lines
        .iter()
        .find(|(_, [a, b])| {
            let [a, b] = [&w.points[a], &w.points[b]].map(|p| p.at);
            a == [0.0; 3] && b == [0.0, 800.0, 0.0]
        })
        .map(|(id, _)| id.clone())
        .unwrap();
    let on = Spot {
        at: Some([0.0, 300.0, 0.0]),
        on: Some(post.clone()),
        ..Spot::default()
    };
    let rail = w.draw(&on, &spot([500.0, 300.0, 0.0]), Some(Axis::X)).unwrap();
    let [p, q] = w.lines[&rail].clone();
    // 高さと、先の長さの 2 つが残る
    assert_eq!(w.freedom().unwrap().dof, 2);
    w.drag(&p, [50.0, 420.0, 70.0]).unwrap();
    let at = |w: &Wire, id: &str| w.points[id].at;
    let [x, y, z] = at(&w, &p);
    near(x, 0.0);
    near(z, 0.0);
    assert!((y - 420.0).abs() < 0.1, "{y}");
    near(at(&w, &q)[1], y);
    let foot = w.lines[&post][0].clone();
    w.measure([p.clone(), foot], Some(Axis::Y), Some(250.0))
        .unwrap()
        .unwrap();
    near(at(&w, &p)[1], 250.0);

    // 斜めの線の上の点。寸法を変えても、線から離れない
    let mut w = wire(&[([0.0; 3], [300.0, 400.0, 0.0])]);
    let on = Spot {
        at: Some([150.0, 200.0, 0.0]),
        on: Some("L1".into()),
        ..Spot::default()
    };
    w.draw(&on, &spot([150.0, 200.0, 90.0]), Some(Axis::Z)).unwrap();
    let ends = w.lines["L1"].clone();
    let along = |w: &Wire| w.points[&ends[1]].at.map(|v| v * v).iter().sum::<f64>().sqrt();
    w.measure(ends.clone(), None, Some(1000.0)).unwrap().unwrap();
    near(along(&w), 1000.0);
    let (a, b) = (w.points[&ends[1]].at, w.points["P3"].at);
    near(a[0] * b[1] - a[1] * b[0], 0.0);
    near(b[2] * 1000.0, a[2] * (b[0] * b[0] + b[1] * b[1]).sqrt());
}

#[test]
fn impossible_drawings_are_refused() {
    let mut w = stand();
    let before = w.clone();
    let end = |w: &Wire, k: usize| spot(w.points[k].at);
    assert!(w
        .draw(&end(&w, 0), &end(&w, 0), None)
        .unwrap_err()
        .contains("長さ"));
    let mut again = w.clone();
    assert!(again
        .draw(&end(&w, 0), &end(&w, 1), None)
        .unwrap_err()
        .contains("L1"));
    assert!(w.draw_box([0.0; 3], [1.0, 0.0, 1.0]).is_err());
    assert!(w.align("L1", Some(Axis::Y)).is_err());
    assert!(w.remove(&["L99".into()]).is_err());
    assert_eq!(w, before);
    // 線を消すと、使わなくなった点と、その点の寸法も消える
    w.remove(&w.lines.keys().skip(1).cloned().collect::<Vec<_>>())
        .unwrap();
    assert_eq!((w.points.len(), w.lines.len(), w.dims.len()), (2, 1, 1));
    w.check().unwrap();
}

// ---------------------------------------------------------------- フレーム
#[test]
fn the_through_member_sets_the_lengths() {
    // 線は材の中心。通る材は、突き当たる材の半分だけ外へ伸びる
    let w = stand();
    let y = built(&w, [30.0, 30.0], &rules(Axis::Y, &[]));
    assert_eq!(lengths(&y), [(830.0, 4), (570.0, 4), (370.0, 4)]);
    let x = built(&w, [30.0, 30.0], &rules(Axis::X, &[]));
    assert_eq!(lengths(&x), [(770.0, 4), (630.0, 4), (370.0, 4)]);
    // 断面を差し替えると、長さだけが変わる
    let wide = built(&w, [40.0, 80.0], &rules(Axis::Y, &[]));
    assert_eq!(lengths(&wide), [(880.0, 4), (560.0, 4), (320.0, 4)]);
    assert_eq!(y.nodes.len(), 8);
    assert!(y
        .nodes
        .iter()
        .all(|n| n.members.len() == 3 && !n.miter && n.can_miter));
}

#[test]
fn each_joint_can_be_changed() {
    // L1: X に 600、L2: 端から Y に 400
    let w = wire(&[
        ([0.0; 3], [600.0, 0.0, 0.0]),
        ([600.0, 0.0, 0.0], [600.0, 400.0, 0.0]),
    ]);
    let size = [30.0, 30.0];
    let of = |r: &Rules| {
        let laid = built(&w, size, r);
        [get(&laid, "L1").span(), get(&laid, "L2").span()]
    };
    assert_eq!(of(&rules(Axis::Y, &[])), [[0.0, 585.0], [-15.0, 400.0]]);
    assert_eq!(
        of(&rules(Axis::Y, &[("P2", &["L1"], false)])),
        [[0.0, 615.0], [15.0, 400.0]]
    );
    // 留め: どちらも外の角まで伸び、45° に切る
    let miter = built(&w, size, &rules(Axis::Y, &[("P2", &[], true)]));
    let [a, b] = [get(&miter, "L1"), get(&miter, "L2")];
    near(a.span()[1], 615.0);
    near(b.span()[0], -15.0);
    near(a.slants()[1], 45.0);
    near(b.slants()[0], 45.0);
    let rows = cut_list(&miter.members);
    assert_eq!(rows[0].slants, [45.0, 0.0]);
    // 留めの内側の角は、線から断面の半分だけ内側
    let inner = a
        .solid
        .corners
        .iter()
        .filter(|p| p[1] > 0.0)
        .map(|p| p[0])
        .fold(0.0, f64::max);
    near(inner, 585.0);
}

#[test]
fn a_line_passes_the_ends_that_rest_on_it() {
    // 柱の途中に、梁の端が乗る。柱はどんな決まりでも通る
    let post = ([0.0; 3], [0.0, 800.0, 0.0]);
    let w = wire(&[post, ([0.0, 300.0, 0.0], [500.0, 300.0, 0.0])]);
    for first in Axis::ALL {
        let laid = built(&w, [30.0, 60.0], &rules(first, &[("P3", &["L2"], true)]));
        assert_eq!(get(&laid, "L1").span(), [0.0, 800.0]);
        assert_eq!(get(&laid, "L2").span(), [15.0, 500.0]);
        let node = laid.nodes.iter().find(|n| n.id == "P3").unwrap();
        assert_eq!(
            (&node.passing[..], node.miter, node.can_miter),
            (&["L1".to_string()][..], false, false)
        );
    }
    // まっすぐ続く 2 本は、点の所で分かれる
    let w = wire(&[
        ([0.0; 3], [300.0, 0.0, 0.0]),
        ([300.0, 0.0, 0.0], [700.0, 0.0, 0.0]),
        ([300.0, 0.0, 0.0], [300.0, 200.0, 0.0]),
    ]);
    let laid = built(&w, [30.0, 30.0], &rules(Axis::X, &[]));
    assert_eq!(get(&laid, "L1").span(), [0.0, 300.0]);
    assert_eq!(get(&laid, "L2").span(), [0.0, 400.0]);
    assert_eq!(get(&laid, "L3").span(), [15.0, 200.0]);
    // 柱が通れば、両側から突き当たる
    let laid = built(&w, [30.0, 30.0], &rules(Axis::Y, &[]));
    assert_eq!(get(&laid, "L1").span(), [0.0, 285.0]);
    assert_eq!(get(&laid, "L2").span(), [15.0, 400.0]);
    assert_eq!(get(&laid, "L3").span(), [-15.0, 200.0]);
}

#[test]
fn a_brace_is_cut_along_the_faces_it_meets() {
    // 柱と床の梁の間の、45° の筋交い。両端は、相手の途中に乗る
    let w = wire(&[
        ([0.0; 3], [600.0, 0.0, 0.0]),
        ([0.0; 3], [0.0, 600.0, 0.0]),
        ([400.0, 0.0, 0.0], [0.0, 400.0, 0.0]),
    ]);
    let laid = built(&w, [30.0, 30.0], &rules(Axis::Y, &[]));
    let brace = get(&laid, "L3");
    let slants = brace.slants();
    near(slants[0], 45.0);
    near(slants[1], 45.0);
    // 中心線は両端で 15√2 ずつ短くなり、長い側は断面の幅の分だけ長い
    near(brace.length(), 400.0 * SQRT_2 - 2.0 * 15.0 * SQRT_2 + 30.0);
    // 角に集まる 3 本: 筋交いは、柱と梁の両方で切る
    let w = wire(&[
        ([0.0; 3], [600.0, 0.0, 0.0]),
        ([0.0; 3], [0.0, 600.0, 0.0]),
        ([0.0; 3], [400.0, 400.0, 0.0]),
    ]);
    let laid = built(&w, [30.0, 30.0], &rules(Axis::Y, &[]));
    assert_eq!(get(&laid, "L3").ends[0].cuts.len(), 2);
    // 先端は、柱の右の面と梁の上の面が出会う (15, 15)
    near(get(&laid, "L3").span()[0], 15.0 * SQRT_2);
}

#[test]
fn members_that_run_into_each_other_are_refused() {
    let refuse = |lines: &[(P3, P3)], size, why: &str| {
        let e = lay(&Path::from(&wire(lines)), &[], &rules(Axis::Y, &[]), |_| {
            bar(size)
        })
        .unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    let cross = [
        ([0.0; 3], [100.0, 100.0, 0.0]),
        ([100.0, 0.0, 0.0], [0.0, 100.0, 0.0]),
    ];
    refuse(&cross, [30.0, 30.0], "ぶつかります");
    let short = [
        ([0.0; 3], [20.0, 0.0, 0.0]),
        ([0.0; 3], [0.0, 500.0, 0.0]),
        ([20.0, 0.0, 0.0], [20.0, 500.0, 0.0]),
    ];
    refuse(&short, [30.0, 30.0], "長さが残りません");
    refuse(&[], [30.0, 30.0], "線がありません");
}

/// いろいろな角度で 2 本をつなぐ。どの決まりでも食い込まず、すき間もない。
#[test]
fn two_members_meet_at_any_angle() {
    for degrees in (20..=160).step_by(7) {
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        let w = wire(&[
            ([0.0; 3], [600.0, 0.0, 0.0]),
            ([0.0; 3], [600.0 * cos, 600.0 * sin, 0.0]),
        ]);
        for (order, miter) in [(["L1"], false), (["L2"], false), (["L1"], true)] {
            let laid = built(&w, [40.0, 20.0], &rules(Axis::X, &[("P1", &order, miter)]));
            let [a, b] = [get(&laid, "L1"), get(&laid, "L2")];
            assert!(!a.solid.enters(&b.solid));
            // 少し寄せると食い込む = 触れている
            let shift = |v: P3| [v[0], v[1] - 0.01 * cos.abs().max(sin), v[2]];
            let mut moved = b.solid.clone();
            moved.planes.iter_mut().for_each(|p| p.at = shift(p.at));
            moved.corners.iter_mut().for_each(|p| *p = shift(*p));
            let first = laid.nodes[0].members[0].as_str();
            assert_eq!(first, order[0]);
            if !miter && order[0] == "L1" {
                assert!(a.solid.enters(&moved), "{degrees}");
            }
        }
    }
}

#[test]
fn brackets_sit_inside_the_corners() {
    let laid = built(&stand(), [30.0, 30.0], &rules(Axis::Y, &[]));
    // 突き当たる端は 8 本 × 2。梁の上下のうち、骨組みの内側に付く（床の梁の下、天井の梁の上には、柱の側面が足りない）
    let found = brackets(&laid.members, 1);
    assert_eq!(found.len(), 16);
    for b in &found {
        let inside = 400.0 - b.corner[1];
        assert!(b.arms[1][1] * inside > 0.0, "{b:?}");
        assert_eq!((b.leg, b.width), (30.0, 27.0));
    }
    assert!(brackets(&laid.members, 0).is_empty());
    // 留めと斜めの切り口には付けない
    let w = wire(&[([0.0; 3], [300.0, 0.0, 0.0]), ([0.0; 3], [200.0, 200.0, 0.0])]);
    assert!(brackets(&built(&w, [30.0, 30.0], &rules(Axis::X, &[])).members, 2).is_empty());
}

#[test]
fn standard_sections_close() {
    for s in STANDARD {
        for plain in [false, true] {
            for l in s.loops(plain) {
                let ends: Vec<_> = l.iter().filter_map(|(_, c)| c.ends()).collect();
                for (i, [_, b]) in ends.iter().enumerate() {
                    let [a, _] = ends[(i + 1) % ends.len()];
                    assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9, "{}", s.key);
                }
                let names: std::collections::BTreeSet<_> = l.iter().map(|(n, _)| n).collect();
                assert!(!names.is_empty());
            }
        }
    }
}
