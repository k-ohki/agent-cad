//! STEP の読み書き。書いて読み戻した形が、元と同じ面・エッジ・体積になるか。
//!
//! ほかのソフトが書くファイル（継ぎ目のある円筒、半分ずつの円筒、inch や度）は、書いた文字列を直して作る。

mod common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Region, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::loft::loft;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::query::mass::volume;
use agentcad_brep::step::{self, Found, Part, Pose};
use agentcad_brep::topo::{Body, EdgeId, FaceId};
use common::*;

fn part<'a>(name: &str, body: &'a Body) -> Part<'a> {
    Part {
        name: name.into(),
        body,
        color: None,
        face_colors: vec![],
    }
}

fn written(body: &Body) -> String {
    step::write("形", &[part("形", body)], &[]).unwrap()
}

/// 部品 1 つだけのファイルを読む。
fn one(text: &str) -> Found {
    let (mut found, refused) = step::read(text).unwrap();
    assert!(refused.is_empty() && found.len() == 1, "{refused:?}");
    found.remove(0)
}

/// 書いて読み戻しても、面とエッジの数・体積・面の向き（メッシュが作れて、体積が合う）が変わらない。
fn assert_round_trip(body: &Body) -> Body {
    let again = one(&written(body)).body;
    let count = |b: &Body| (b.faces().len(), b.edges().len());
    assert_eq!(count(&again), count(body), "{again}");
    assert_sound(&again, volume(&again));
    // B スプラインへの直しは、面から 1e-7 mm まで離れてよい
    let (v, w) = (volume(&again), volume(body));
    assert!((v - w).abs() < 1e-7 * w, "{v} != {w}");
    again
}

fn drilled() -> Body {
    let holes = vec![circle([3.0, 3.0], 1.0, -TAU), circle([7.0, 4.0], 1.5, -TAU)];
    let outer = rect([0.0; 2], [10.0, 8.0]);
    extrude(&tilted(), &[Region { outer, holes }], 0.0, 4.0)
        .unwrap()
        .0
}

fn turned(outer: Vec<Segment>, angle: f64) -> Body {
    let axis = [[0.0, 0.0], [0.0, 1.0]];
    revolve(&tilted(), &[solid(outer)], axis, angle).unwrap().0
}

#[test]
fn plain_solids_come_back_the_same() {
    let body = assert_round_trip(&drilled());
    let round = body
        .faces()
        .iter()
        .filter(|f| matches!(f.surface, Surface::Cylinder(_)));
    assert_eq!(round.count(), 2);
    // 円すい・平面と、穴のあいた輪
    let cone = polygon(&[[0.0, 0.0], [3.0, 0.0], [1.0, 4.0], [0.0, 4.0]]);
    assert_round_trip(&turned(cone.clone(), TAU));
    assert_round_trip(&turned(cone, 2.0));
    assert_round_trip(&turned(circle([5.0, 0.0], 2.0, TAU), TAU));
    // 球（縁の無い面）と、軸の上で閉じるトーラス
    let half = |reach: f64, r: f64| {
        let wide = (reach / r).acos();
        let end = r * wide.sin();
        let arc = Segment::Arc {
            center: [-reach, 0.0],
            radius: r,
            start: -wide,
            sweep: 2.0 * wide,
        };
        vec![
            arc,
            Segment::Line {
                start: [0.0, end],
                end: [0.0, -end],
            },
        ]
    };
    assert_round_trip(&turned(half(0.0, 3.0), TAU));
    assert_round_trip(&turned(half(1.0, 3.0), TAU));
}

#[test]
fn free_forms_come_back_the_same() {
    let wavy = || blob([6.0, 0.0], &[2.0, 2.6, 1.8, 2.4, 2.1]);
    assert_round_trip(&extrude(&tilted(), &[solid(wavy())], 0.0, 5.0).unwrap().0);
    assert_round_trip(&turned(wavy(), TAU));
    let at = |z: f64, radii: &[f64]| {
        (
            tilted().moved_to(tilted().point([0.0; 2], z)),
            blob([0.0; 2], radii),
        )
    };
    let sections = [
        at(0.0, &[3.0, 3.4, 2.8, 3.1]),
        at(4.0, &[2.0, 2.3, 2.1, 1.9]),
        at(9.0, &[3.0, 2.6, 2.9, 3.2]),
    ];
    let body = assert_round_trip(&loft(&sections, false).unwrap().0);
    // 読んだ面も、切り分けられる
    let half = extrude(&tilted(), &[solid(rect([-9.0, 0.4], [18.0, 9.0]))], -1.0, 10.0)
        .unwrap()
        .0;
    let [inside, outside] =
        [Operation::Common, Operation::Cut].map(|op| volume(&boolean(op, &[&body, &half]).unwrap().0));
    let whole = volume(&body);
    assert!(
        (inside + outside - whole).abs() < 1e-7 * whole,
        "{inside} + {outside} != {whole}"
    );
}

/// 円から、中心のずれた円へのロフト。体積は、傾けても真っすぐな円すい台と同じ。
#[test]
fn a_leaning_cone_comes_back_the_same() {
    let frame = tilted();
    let round = |start: f64, x: f64, radius: f64| {
        vec![Segment::Arc {
            center: [x, 0.0],
            radius,
            start,
            sweep: TAU,
        }]
    };
    for (turn, r) in [(0.0, 1.5), (0.0, 3.0), (0.4, 1.5)] {
        let sections = [
            (frame, round(0.0, 0.0, 3.0)),
            (frame.moved_to(frame.point([0.0; 2], 4.0)), round(turn, 1.0, r)),
        ];
        let body = loft(&sections, true).unwrap().0;
        let again = assert_round_trip(&body);
        if turn == 0.0 {
            let v = PI * 4.0 * (9.0 + 3.0 * r + r * r) / 3.0;
            assert!((volume(&again) - v).abs() < 1e-7 * v, "{} != {v}", volume(&again));
        }
        // 途中で切った口の線も、1 周して途中に区切りが無い
        let slab = extrude(&frame, &[solid(rect([-9.0; 2], [18.0; 2]))], 1.0, 9.0)
            .unwrap()
            .0;
        assert_round_trip(&boolean(Operation::Cut, &[&body, &slab]).unwrap().0);
    }
}

#[test]
fn rounded_edges_come_back_the_same() {
    let body = drilled();
    let top = |i: &u32| {
        (0..=4).all(|k| {
            (tilted().local(body.edges()[*i as usize].point(f64::from(k) / 4.0))[2] - 4.0).abs() < 1e-6
        })
    };
    let edges: Vec<EdgeId> = (0..body.edges().len() as u32).filter(top).map(EdgeId).collect();
    assert_round_trip(&blend(&body, &edges, 0.5, Kind::Round).unwrap().0);
}

/// 丸みが薄い板の壁を使い切り、下の面で終わる形。
#[test]
fn rounds_that_use_their_walls_up_come_back() {
    for outline in [rect([0.0, 0.0], [20.0, 12.0]), circle([0.0, 0.0], 8.0, TAU)] {
        let plate = extrude(&flat(), &[solid(outline)], 8.5, 10.0).unwrap().0;
        let out = rounded(&plate, &edges_on(&plate, is_top), 3.0);
        assert!(out.faces().len() <= plate.faces().len(), "壁が無くなる");
        assert_round_trip(&out);
    }
}

/// 全部の点が条件に合う縁。
fn edges_on(body: &Body, is_on: impl Fn(P3) -> bool) -> Vec<EdgeId> {
    let is_wanted = |&e: &EdgeId| (0..=6).all(|k| is_on(body.edge(e).point(f64::from(k) / 6.0)));
    (0..body.edges().len() as u32)
        .map(EdgeId)
        .filter(is_wanted)
        .collect()
}

fn rounded(body: &Body, edges: &[EdgeId], r: f64) -> Body {
    blend(body, edges, r, Kind::Round).unwrap().0
}

/// 断面が縁に沿って変わる丸みは、B スプラインの面として書く。読むときは、転がった玉だと見分けて、触れている壁から引き直す
/// （D148）。面とエッジの数も体積も丸みの種類も、もとのとおりになる。
fn assert_rounds_return(body: &Body) -> Body {
    let canals = |b: &Body| {
        b.faces()
            .iter()
            .filter(|f| matches!(f.surface, Surface::Canal(_)))
            .count()
    };
    let again = assert_round_trip(body);
    let tubes = body
        .faces()
        .iter()
        .filter(|f| matches!(f.surface, Surface::Tube(_)));
    // まっすぐな壁の口の管（`Tube`）も、変わる断面の管として戻る
    assert_eq!(canals(&again), canals(body) + tubes.count(), "{again}");
    assert_ne!(canals(&again), 0);
    again
}

fn is_top(p: P3) -> bool {
    (p[2] - 10.0).abs() < 1e-6
}

fn wavy() -> Loop {
    blob([0.0; 2], &[6.0, 7.0, 6.5, 7.5, 6.5])
}

#[test]
fn rounds_between_crossing_cylinders_come_back() {
    // 丸棒の横に付けた丸棒の付け根と、横にあけた穴の口
    let post = extrude(&flat(), &[solid(circle([0.0; 2], 6.0, TAU))], -10.0, 10.0)
        .unwrap()
        .0;
    let across = Frame::new([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let rod = extrude(&across, &[solid(circle([1.0, 0.0], 2.0, TAU))], 0.0, 14.0)
        .unwrap()
        .0;
    let is_foot = |[x, y, z]: P3| ((y - 1.0).hypot(z) - 2.0).abs() < 1e-6 && (x.hypot(y) - 6.0).abs() < 1e-6;
    for operation in [Operation::Union, Operation::Cut] {
        let body = boolean(operation, &[&post, &rod]).unwrap().0;
        assert_rounds_return(&rounded(&body, &edges_on(&body, is_foot), 0.7));
    }
}

#[test]
fn a_round_of_a_straight_spline_mouth_comes_back() {
    let straight = extrude(&flat(), &[solid(wavy())], 0.0, 10.0).unwrap().0;
    assert_rounds_return(&rounded(&straight, &edges_on(&straight, is_top), 0.7));
}

/// 勾配付きの柱の口。溝で切って、端のある丸みにもする。
#[test]
fn rounds_of_a_drafted_mouth_come_back() {
    let drafted = extrude_tapered(&flat(), &[solid(wavy())], 10.0, 0.1).unwrap().0;
    let mouth = rounded(&drafted, &edges_on(&drafted, is_top), 0.7);
    let again = assert_rounds_return(&mouth);
    let groove = extrude(&flat(), &[solid(rect([-1.0, -9.0], [2.0, 9.0]))], 3.0, 30.0)
        .unwrap()
        .0;
    let cut = |body: &Body| boolean(Operation::Cut, &[body, &groove]).unwrap().0;
    let notched = cut(&mouth);
    assert_rounds_return(&notched);
    // 読んだ形も、同じように切れる
    let (own, expected) = (volume(&cut(&again)), volume(&notched));
    assert!((own - expected).abs() < 1e-7 * expected, "{own} != {expected}");
}

/// 四角から円へのロフトの、端で行き止まりになる 1 本。
#[test]
fn a_round_with_ends_on_a_loft_comes_back() {
    let above = Frame::new([0.0, 0.0, 10.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let sections = [
        (flat(), rect([-5.0; 2], [10.0; 2])),
        (above, circle([0.0; 2], 4.0, TAU)),
    ];
    let duct = loft(&sections, false).unwrap().0;
    assert_rounds_return(&rounded(&duct, &edges_on(&duct, is_top)[..1], 0.6));
}

/// 直径 2・高さ 3 の円筒を、縦の線で切り分けて書いたもの。`angles` は縦の線の位置。1 本なら継ぎ目になる。
fn split_cylinder(angles: &[f64]) -> String {
    let n = angles.len();
    let mut rows: Vec<String> = vec![
        "#1=DIRECTION('',(0.,0.,1.))".into(),
        "#2=DIRECTION('',(1.,0.,0.))".into(),
        "#3=CARTESIAN_POINT('',(0.,0.,0.))".into(),
        "#4=CARTESIAN_POINT('',(0.,0.,3.))".into(),
        "#5=AXIS2_PLACEMENT_3D('',#3,#1,#2)".into(),
        "#6=AXIS2_PLACEMENT_3D('',#4,#1,#2)".into(),
        "#7=CIRCLE('',#5,1.)".into(),
        "#8=CIRCLE('',#6,1.)".into(),
        "#9=CYLINDRICAL_SURFACE('',#5,1.)".into(),
        "#10=PLANE('',#5)".into(),
        "#11=PLANE('',#6)".into(),
        "#12=VECTOR('',#1,1.)".into(),
    ];
    let base = |i: usize| 100 * (i % n + 1);
    for (i, a) in angles.iter().enumerate() {
        let (b, next) = (base(i), base(i + 1));
        let (x, y) = (a.cos(), a.sin());
        rows.extend([
            format!("#{}=CARTESIAN_POINT('',({x:?},{y:?},0.))", b),
            format!("#{}=CARTESIAN_POINT('',({x:?},{y:?},3.))", b + 1),
            format!("#{}=VERTEX_POINT('',#{})", b + 2, b),
            format!("#{}=VERTEX_POINT('',#{})", b + 3, b + 1),
            format!("#{}=LINE('',#{},#12)", b + 4, b),
            format!("#{}=EDGE_CURVE('',#{},#{},#{},.T.)", b + 5, b + 2, b + 3, b + 4),
            format!("#{}=EDGE_CURVE('',#{},#{},#7,.T.)", b + 6, b + 2, next + 2),
            format!("#{}=EDGE_CURVE('',#{},#{},#8,.T.)", b + 7, b + 3, next + 3),
            format!("#{}=ORIENTED_EDGE('',*,*,#{},.T.)", b + 10, b + 6),
            format!("#{}=ORIENTED_EDGE('',*,*,#{},.T.)", b + 11, next + 5),
            format!("#{}=ORIENTED_EDGE('',*,*,#{},.F.)", b + 12, b + 7),
            format!("#{}=ORIENTED_EDGE('',*,*,#{},.F.)", b + 13, b + 5),
            format!(
                "#{}=EDGE_LOOP('',(#{},#{},#{},#{}))",
                b + 14,
                b + 10,
                b + 11,
                b + 12,
                b + 13
            ),
            format!("#{}=FACE_OUTER_BOUND('',#{},.T.)", b + 15, b + 14),
            format!("#{}=ADVANCED_FACE('',(#{}),#9,.T.)", b + 16, b + 15),
            // 上のふたは正の向き、下のふたは逆の向きに回る
            format!("#{}=ORIENTED_EDGE('',*,*,#{},.T.)", b + 20, b + 7),
            format!("#{}=ORIENTED_EDGE('',*,*,#{},.F.)", b + 21, b + 6),
        ]);
    }
    let each = |k: usize, back: bool| {
        let mut ids: Vec<String> = (0..n).map(|i| format!("#{}", base(i) + k)).collect();
        if back {
            ids.reverse();
        }
        ids.join(",")
    };
    rows.extend([
        format!("#20=EDGE_LOOP('',({}))", each(20, false)),
        "#21=FACE_OUTER_BOUND('',#20,.T.)".into(),
        "#22=ADVANCED_FACE('',(#21),#11,.T.)".into(),
        format!("#23=EDGE_LOOP('',({}))", each(21, true)),
        "#24=FACE_OUTER_BOUND('',#23,.T.)".into(),
        "#25=ADVANCED_FACE('',(#24),#10,.F.)".into(),
        format!("#26=CLOSED_SHELL('',({},#22,#25))", each(16, false)),
        "#27=MANIFOLD_SOLID_BREP('rod',#26)".into(),
    ]);
    format!(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n{};\nENDSEC;\nEND-ISO-10303-21;\n",
        rows.join(";\n")
    )
}

#[test]
fn seams_and_split_faces_are_joined() {
    for angles in [&[0.4][..], &[0.4, 0.4 + PI], &[0.1, 1.0, 4.0]] {
        let found = one(&split_cylinder(angles));
        assert_eq!(found.name, "rod");
        assert_eq!(
            (found.body.faces().len(), found.body.edges().len()),
            (3, 2),
            "{}",
            found.body
        );
        assert_sound(&found.body, 3.0 * PI);
    }
}

#[test]
fn units_are_converted() {
    let body = turned(polygon(&[[0.0, 0.0], [3.0, 0.0], [1.0, 4.0], [0.0, 4.0]]), TAU);
    let text = written(&body);
    let inch = text.replace(
        "(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))",
        "(CONVERSION_BASED_UNIT('INCH',#90001) LENGTH_UNIT() NAMED_UNIT(#90003))",
    );
    assert_ne!(inch, text);
    let inch = inch.replacen(
        "DATA;",
        "DATA;\n#90001=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#90002);\n\
         #90002=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\n\
         #90003=DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);",
        1,
    );
    assert!((volume(&one(&inch).body) / volume(&body) / 25.4f64.powi(3) - 1.0).abs() < 1e-9);
    let metre = text.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT($,.METRE.)");
    assert!((volume(&one(&metre).body) / volume(&body) / 1e9 - 1.0).abs() < 1e-9);
}

#[test]
fn places_names_and_colors_are_kept() {
    let (plate, pin) = (
        drilled(),
        extrude(&flat(), &[solid(circle([0.0; 2], 1.0, TAU))], 0.0, 9.0)
            .unwrap()
            .0,
    );
    let red = [0.8, 0.1, 0.2];
    let mut painted = part("板 'A'", &plate);
    painted.color = Some([0.2, 0.4, 0.6]);
    painted.face_colors = vec![(FaceId(1), red)];
    let (sin, cos) = 0.3f64.sin_cos();
    let lying: Pose = [
        [1.0, 0.0, 0.0, 5.0],
        [0.0, cos, -sin, -7.0],
        [0.0, sin, cos, 2.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut far = lying;
    far[0][3] = 100.0;
    let stay: Pose = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
    let placed = [
        (0, stay, "板<1>".into()),
        (1, lying, "軸<1>".into()),
        (1, far, "軸<2>".into()),
    ];
    let text = step::write("組", &[painted, part("軸", &pin)], &placed).unwrap();
    let (found, refused) = step::read(&text).unwrap();
    assert!(refused.is_empty(), "{refused:?}");
    let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["板 'A'", "軸"]);
    assert_eq!(
        (found[0].color, &found[0].face_colors),
        (Some([0.2, 0.4, 0.6]), &vec![(FaceId(1), red)])
    );
    assert_eq!((found[1].color, found[1].face_colors.len()), (None, 0));
    let near = |a: &Pose, b: &Pose| {
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(a, b)| (a - b).abs() < 1e-12)
    };
    assert!(near(&found[0].placements[0], &stay) && found[0].placements.len() == 1);
    assert!(near(&found[1].placements[0], &lying) && near(&found[1].placements[1], &far));
}

#[test]
fn lumps_and_hollows_stay_in_one_part() {
    let block = |x: f64, size: f64| {
        extrude(&flat(), &[solid(rect([x, x], [size, size]))], x, x + size)
            .unwrap()
            .0
    };
    let hollow = boolean(Operation::Cut, &[&block(0.0, 9.0), &block(3.0, 2.0)])
        .unwrap()
        .0;
    let two = boolean(Operation::Union, &[&hollow, &block(20.0, 4.0)])
        .unwrap()
        .0;
    let again = one(&written(&two)).body;
    assert_eq!((again.shells().len(), again.faces().len()), (3, 18));
    assert!((volume(&again) - (729.0 - 8.0 + 64.0)).abs() < 1e-9);
}

#[test]
fn damaged_files_are_refused() {
    for text in ["hello", "", "ISO-10303-21;\nDATA;\nENDSEC;\nEND-ISO-10303-21;"] {
        assert!(matches!(step::read(text), Err(Error::File(_))), "{text}");
    }
    // どこで切れていても、止まったり落ちたりしない。読めたふりもしない
    let text = split_cylinder(&[0.0, FRAC_PI_2]);
    for end in (0..text.len()).step_by(97) {
        if let Ok((found, _)) = step::read(&text[..end]) {
            assert!(found.is_empty(), "{end} 文字目まで");
        }
    }
    // 面が 1 枚足りない
    let open = split_cylinder(&[0.0]).replace(",#22,#25)", ",#22)");
    let (found, refused) = step::read(&open).unwrap();
    assert!(
        found.is_empty() && refused[0].contains("閉じていない"),
        "{refused:?}"
    );
}
