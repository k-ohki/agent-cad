//! ロフト。式で書ける体積・メッシュの体積・ブーリアンの足し算と突き合わせる。

mod common;

use std::f64::consts::TAU;

use agentcad_brep::error::Error;
use agentcad_brep::geom::meet::{meet, Meet, Near};
use agentcad_brep::geom::section::{area, Loop, Segment, View};
use agentcad_brep::geom::{Chain, Plane, Surface};
use agentcad_brep::math::*;
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::loft::loft;
use agentcad_brep::op::outline::Origin;
use agentcad_brep::op::shell::{shell, Origin as Hollow};
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, FaceId};
use common::*;

/// 平面 `on` から高さ z ずつ離した断面。
fn stacked(on: &Frame, sections: Vec<(f64, Loop)>) -> Vec<(Frame, Loop)> {
    let raised = |z: f64| on.moved_to(on.point([0.0; 2], z));
    sections.into_iter().map(|(z, l)| (raised(z), l)).collect()
}

fn made(sections: Vec<(f64, Loop)>, straight: bool) -> Body {
    loft(&stacked(&tilted(), sections), straight).unwrap().0
}

fn rounded([w, h]: P2, r: f64) -> Loop {
    let (x, y) = (w / 2.0, h / 2.0);
    let corner = |cx: f64, cy: f64, quarter: f64| Segment::Arc {
        center: [cx, cy],
        radius: r,
        start: quarter * std::f64::consts::FRAC_PI_2,
        sweep: std::f64::consts::FRAC_PI_2,
    };
    let line = |start: P2, end: P2| Segment::Line { start, end };
    vec![
        line([-x + r, -y], [x - r, -y]),
        corner(x - r, -y + r, 3.0),
        line([x, -y + r], [x, y - r]),
        corner(x - r, y - r, 0.0),
        line([x - r, y], [-x + r, y]),
        corner(-x + r, y - r, 1.0),
        line([-x, y - r], [-x, -y + r]),
        corner(-x + r, -y + r, 2.0),
    ]
}

/// 直線でつなぐと、切り口の面積は高さの 2 次式になる。シンプソンの公式がそのまま正確。
fn simpson(height: f64, [a, m, b]: [f64; 3]) -> f64 {
    height * (a + 4.0 * m + b) / 6.0
}

#[test]
fn a_tapered_box_and_a_cone_have_plain_faces() {
    let body = made(
        vec![
            (0.0, rect([-2.0, -1.0], [4.0, 2.0])),
            (3.0, rect([-1.0, -0.5], [2.0, 1.0])),
        ],
        true,
    );
    assert_sound(&body, simpson(3.0, [8.0, 4.5, 2.0]));
    assert!(
        body.faces().iter().all(|f| f.surface.describe() == "plane"),
        "{body}"
    );
    let round = made(
        vec![
            (0.0, circle([1.0, 2.0], 3.0, TAU)),
            (4.0, circle([1.0, 2.0], 1.0, TAU)),
        ],
        true,
    );
    assert_sound(&round, std::f64::consts::PI * 4.0 * 13.0 / 3.0);
    assert_eq!(round.faces().len(), 3);
}

#[test]
fn a_twisted_box_and_a_leaning_tube() {
    // 45° ねじった正方形: 真ん中の切り口は、角の中点を結ぶ四角
    let square = |turn: f64| -> Loop {
        let corner = |k: usize| {
            let (sin, cos) = (turn + k as f64 * std::f64::consts::FRAC_PI_2).sin_cos();
            [2.0 * cos, 2.0 * sin]
        };
        polygon(&[0, 1, 2, 3].map(corner))
    };
    let half = (std::f64::consts::PI / 8.0).cos();
    let body = made(
        vec![(0.0, square(0.0)), (3.0, square(std::f64::consts::FRAC_PI_4))],
        true,
    );
    assert_sound(&body, simpson(3.0, [8.0, 8.0 * half * half, 8.0]));
    // 斜めに立つ円の管と、角の丸い四角の管（カバリエリの原理で、面積 × 高さと同じ考え方）
    let turn = std::f64::consts::TAU;
    let body = made(
        vec![
            (0.0, circle([0.0, 0.0], 2.0, turn)),
            (5.0, circle([4.0, 1.0], 1.0, turn)),
        ],
        true,
    );
    assert_sound(&body, std::f64::consts::PI * simpson(5.0, [4.0, 2.25, 1.0]));
    let size = |s: f64| [6.0 * s, 4.0 * s];
    let own = |s: f64| area(&rounded(size(s), 0.8 * s));
    let body = made(
        vec![(0.0, rounded(size(1.0), 0.8)), (5.0, rounded(size(0.5), 0.4))],
        true,
    );
    assert_sound(&body, simpson(5.0, [own(1.0), own(0.75), own(0.5)]));
}

/// 同じ形を大きさだけ変えて並べると、なめらかなロフトの切り口は、割合で混ぜた大きさの同じ形になる。
#[test]
fn smooth_lofts_blend_their_sizes() {
    let shape = |s: f64| {
        blob(
            [0.0, 0.0],
            &[3.0 * s, 2.0 * s, 2.6 * s, 2.0 * s, 3.2 * s, 2.4 * s],
        )
    };
    // 大きさが高さの 1 次式なら、円すいの切れ端と同じ体積
    let sections = |sizes: &[(f64, f64)]| sizes.iter().map(|&(z, s)| (z, shape(s))).collect::<Vec<_>>();
    let body = made(
        sections(&[(0.0, 1.0), (2.0, 1.2), (5.0, 1.5), (6.0, 1.6), (10.0, 2.0)]),
        false,
    );
    assert_sound(&body, area(&shape(1.0)) * 10.0 * (1.0 + 2.0 + 4.0) / 3.0);
    assert_eq!(body.faces().len(), 3);
    // 大きさが 2 次式で変わる 3 つの断面。等しい間隔なので、割合は高さの 2 次式
    let body = made(sections(&[(0.0, 1.0), (2.0, 1.5), (4.0, 1.0)]), false);
    let size = |z: f64| 1.0 + 0.5 * (1.0 - (z / 2.0 - 1.0).powi(2));
    let exact = area(&shape(1.0)) * gauss((0.0, 4.0), |z| size(z).powi(2));
    assert_sound(&body, exact);
}

#[test]
fn corners_find_their_partners() {
    // 四角から円へ: 円は、四角の角の向きで 4 つに分かれる
    let square = rect([-2.0, -2.0], [4.0, 4.0]);
    let round = circle([0.0, 0.0], 2.0, std::f64::consts::TAU);
    let sections = stacked(&flat(), vec![(0.0, square.clone()), (3.0, round.clone())]);
    let (body, origins) = loft(&sections, true).unwrap();
    assert_eq!(body.faces().len(), 6);
    assert_eq!(
        origins
            .iter()
            .filter(|o| matches!(o, Origin::Side { .. }))
            .count(),
        4
    );
    let v = volume(&body);
    assert!(
        (mesh_volume(&mesh(&body, 1e-3).unwrap()) - v).abs() < 1e-3 * v,
        "{v}"
    );
    // 始まりの要素を回しても、裏から描いても、同じ形になる
    let mut turned = square.clone();
    turned.rotate_left(3);
    let same = loft(&stacked(&flat(), vec![(0.0, turned), (3.0, round)]), true)
        .unwrap()
        .0;
    assert!((volume(&same) - v).abs() < 1e-9 * v);
    let f = flat();
    let back = Frame::new([0.0, 0.0, 3.0], f.x, scale(f.y, -1.0));
    let body = loft(&[(f, square.clone()), (back, square)], true).unwrap().0;
    assert_sound(&body, 48.0);
}

/// 和 + 積 = 2 つの体積の和、差 + 積 = 元の体積。
fn assert_adds_up(a: &Body, b: &Body, what: &str) {
    let of = |operation| {
        let (body, _) = boolean(operation, &[a, b]).unwrap_or_else(|e| panic!("{what} {operation:?}: {e}"));
        let v = volume(&body);
        let mesh = mesh(&body, 1e-2).unwrap_or_else(|e| panic!("{what} {operation:?}: {e}"));
        assert_watertight(&mesh);
        assert!(
            (mesh_volume(&mesh) - v).abs() < 2e-2 * v,
            "{what} {operation:?}: {} {v}",
            mesh_volume(&mesh)
        );
        v
    };
    let (sum, both, rest) = (of(Operation::Union), of(Operation::Common), of(Operation::Cut));
    let (v, w) = (volume(a), volume(b));
    assert!(
        (sum + both - v - w).abs() < 1e-7 * (v + w),
        "{what}: {sum} + {both} != {v} + {w}"
    );
    assert!(
        (rest + both - v).abs() < 1e-7 * v,
        "{what}: {rest} + {both} != {v}"
    );
}

/// ブーリアンに使う、まっすぐ立ったロフト。
fn standing(sections: Vec<(f64, Loop)>, straight: bool) -> Body {
    loft(&stacked(&flat(), sections), straight).unwrap().0
}

fn hull(s: f64) -> Loop {
    blob(
        [0.0, 0.0],
        &[3.0 * s, 2.0 * s, 2.6 * s, 2.0 * s, 3.2 * s, 2.4 * s],
    )
}

/// 継ぎ目の無い管。
fn tube() -> Body {
    standing(
        vec![
            (0.0, hull(1.0)),
            (3.0, hull(1.4)),
            (6.0, hull(1.2)),
            (9.0, hull(0.6)),
        ],
        false,
    )
}

/// 側面が 8 枚の管。
fn duct() -> Body {
    let sizes = [
        (0.0, [6.0, 4.0], 0.8),
        (4.0, [5.0, 5.0], 1.5),
        (9.0, [3.0, 2.0], 0.5),
    ];
    standing(sizes.map(|(z, size, r)| (z, rounded(size, r))).into(), false)
}

/// x の向きに押し出す平面。輪郭は (y, z) で描く。
fn side() -> Frame {
    Frame::new([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
}

fn block(outer: Loop, from: f64, to: f64) -> Body {
    extrude(&side(), &[solid(outer)], from, to).unwrap().0
}

fn assert_all_add_up(own: &Body) {
    let round = || circle([0.2, 4.3], 0.7, TAU);
    for (what, tool) in [
        ("slab", block(rect([-9.0, 3.1], [18.0, 2.2]), -9.0, 9.0)),
        ("quarter", block(rect([-0.3, 2.1], [18.0, 3.3]), -9.0, 9.0)),
        ("pin", block(round(), -9.0, 9.0)),
        ("boss", block(round(), 0.5, 9.0)),
        ("window", block(rect([0.4, 4.1], [0.6, 0.9]), 0.0, 9.0)),
        // ふたと同じ高さの面: 側面の切り口が、ふたの縁と同じ線になる（進む速さは違う）
        ("flush", block(rect([-9.0, 6.5], [9.4, 2.5]), -9.0, 9.0)),
    ] {
        assert_adds_up(own, &tool, what);
    }
}

#[test]
fn a_seamless_loft_joins_and_cuts() {
    assert_all_add_up(&tube());
}

#[test]
fn a_loft_with_corners_joins_and_cuts() {
    assert_all_add_up(&duct());
}

#[test]
fn lofts_meet_each_other() {
    let slim = |s: f64| blob([0.3, 0.2], &[1.5 * s, 1.1 * s, 1.3 * s, 1.2 * s, 1.6 * s]);
    let up = standing(
        vec![(-1.0, slim(1.0)), (4.0, slim(1.2)), (10.0, slim(0.9))],
        false,
    );
    assert_adds_up(&tube(), &up, "up");
    let across = Frame::new([0.0, 0.1, 4.0], side().x, side().y);
    let wing = vec![(-8.0, rounded([2.0, 1.0], 0.4)), (8.0, rounded([4.0, 2.0], 0.8))];
    let wing = loft(&stacked(&across, wing), true).unwrap().0;
    assert_adds_up(&tube(), &wing, "wing");
    assert_adds_up(&duct(), &wing, "duct wing");
}

/// 最後の断面の先へ形を延ばすと、すぐに崩れる。交線は、曲面の終わりのすぐ先で止まる。
#[test]
fn curves_stop_just_past_the_last_section() {
    let sizes = [
        (0.0, 1.0),
        (15.0, 1.1),
        (30.0, 1.0),
        (38.0, 0.8),
        (39.6, 0.5),
        (40.0, 0.2),
    ];
    let nose = standing(sizes.map(|(z, s)| (z, hull(s))).into(), false);
    let upright = Plane(Frame::new([0.0, 0.3, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]));
    let near = Near {
        center: [0.0, 0.0, 20.0],
        reach: 60.0,
    };
    let Meet::Along(curves) = meet(&nose.faces()[0].surface, &Surface::Plane(upright), near).unwrap() else {
        panic!("同じ曲面ではない");
    };
    assert_eq!(curves.len(), 2);
    for curve in &curves {
        let heights = [0.0, std::f64::consts::TAU].map(|t| curve.point(t)[2]);
        let (low, high) = (heights[0].min(heights[1]), heights[0].max(heights[1]));
        assert!(
            (-0.1..0.0).contains(&low) && (40.0..40.1).contains(&high),
            "{low} {high}"
        );
    }
    assert_adds_up(&nose, &block(rect([0.3, -1.0], [9.0, 50.0]), -9.0, 9.0), "nose");
}

#[test]
fn unusual_sections_are_refused() {
    let f = flat();
    let square = || rect([-1.0, -1.0], [2.0, 2.0]);
    let refused = |sections: &[(Frame, Loop)]| match loft(sections, false) {
        Err(Error::Unsupported(why)) => why,
        other => panic!("{:?}", other.map(|m| m.0.faces().len())),
    };
    // 断面の平面が、もう一方の断面の中を通る
    let leaning = Frame::new([0.0, 0.0, 0.5], [1.0, 0.0, 0.0], [0.0, 0.8, 0.6]);
    assert!(refused(&[(f, square()), (leaning, square())]).contains("横切る"));
    let back = stacked(&f, vec![(0.0, square()), (4.0, square()), (2.0, square())]);
    assert!(refused(&back).contains("行き来"));
    // 急にすぼむ断面を、間をあけてなめらかにつなぐ: 途中で大きさが 0 を通り越し、裏返る
    let sizes = [(0.0, 1.0), (30.0, 1.0), (38.0, 0.8), (40.0, 0.2)];
    assert!(refused(&stacked(&f, sizes.map(|(z, s)| (z, hull(s))).into())).contains("自分と交わる"));
}

/// 床から立つ柱。
fn post(outer: Loop, from: f64, to: f64) -> Body {
    extrude(&flat(), &[solid(outer)], from, to).unwrap().0
}

/// 角の数の違う断面: 角を順番に結び、余った角の所では相手の辺を割る。
#[test]
fn sections_with_different_corners_are_matched() {
    // 四角の角 4 つのうち 3 つが三角の角と結ばれ、残る角は、いちばん長い辺を 5 : 4（角の前後の辺の長さ）に分ける所へ行く
    let square = [[-2.5, -2.0], [2.5, -2.0], [2.5, 2.0], [-2.5, 2.0]];
    let three = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0]];
    let split = [three[0], three[1], three[2], [-1.0 / 9.0; 2]];
    let between = |a: &[P2], b: &[P2], w: f64| -> f64 {
        let mixed: Vec<P2> = a.iter().zip(b).map(|(&p, &q)| along2(p, sub2(q, p), w)).collect();
        area(&polygon(&mixed))
    };
    let expected = simpson(3.0, [20.0, between(&square, &split, 0.5), 2.0]);
    for upward in [true, false] {
        let mut sections = vec![(0.0, polygon(&square)), (3.0, polygon(&three))];
        if !upward {
            sections = vec![(0.0, polygon(&three)), (3.0, polygon(&square))];
        }
        let body = made(sections, true);
        assert_sound(&body, expected);
        assert_eq!(body.faces().len(), 6);
    }
    // 角の数がばらばらな 4 つの断面（円は、角と同じ向きの所で分かれる）
    let turn = std::f64::consts::TAU;
    let regular = |n: usize, r: f64| -> Loop {
        let corner = |k: usize| (turn * k as f64 / n as f64).sin_cos();
        let corners: Vec<P2> = (0..n).map(corner).map(|(sin, cos)| [r * cos, r * sin]).collect();
        polygon(&corners)
    };
    let mixed = || {
        vec![
            (0.0, regular(4, 3.0)),
            (4.0, regular(7, 3.5)),
            (8.0, circle([0.5, 0.0], 2.0, turn)),
            (12.0, regular(3, 3.0)),
        ]
    };
    for straight in [true, false] {
        let body = standing(mixed(), straight);
        assert_sound(&body, volume(&body));
        assert_eq!(body.faces().len(), if straight { 23 } else { 9 });
        assert_adds_up(&body, &post(rect([-1.0, -2.0], [9.0, 9.0]), 1.0, 9.0), "mixed");
    }
}

/// 原点を通る軸のまわりに、`turn` だけ回した所にある断面。輪の座標は [軸からの離れ, 軸に沿った位置]。
fn around(turn: f64, outline: Loop) -> (Frame, Loop) {
    let (sin, cos) = turn.sin_cos();
    (Frame::new([0.0; 3], [cos, sin, 0.0], [0.0, 0.0, 1.0]), outline)
}

/// 平行でない断面。まっすぐつないだ曲がり角の体積は、軸に沿った切り口（台形）の面積の積分。
#[test]
fn sections_may_lean() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let turn = std::f64::consts::TAU;
    for bend in [0.3, quarter, 2.0] {
        // 切り口は、離れが a〜b の 2 つの点を結ぶ形: (b² − a²)/2 · sin
        let square = || rect([3.0, -1.0], [2.0, 2.0]);
        let body = loft(&[around(0.0, square()), around(bend, square())], true)
            .unwrap()
            .0;
        assert_sound(&body, 2.0 * (25.0 - 9.0) / 2.0 * bend.sin());
        assert_eq!(body.faces().len(), 6);
        assert!(body.faces().iter().all(|f| f.surface.describe() == "plane"));
        // 円: (R + c)² − (R − c)² = 4Rc を c = √(r² − w²) で積分して πRr²·sin
        let ring = || circle([4.0, 0.0], 1.0, turn);
        let body = loft(&[around(0.0, ring()), around(bend, ring())], true)
            .unwrap()
            .0;
        assert_sound_within(
            &body,
            2.0 * turn * bend.sin(),
            1e-7 * mesh_area(&mesh(&body, 0.01).unwrap()),
        );
        assert_eq!(body.faces().len(), 3);
        let cut = post(rect([2.0, 0.3], [1.5, 1.0]), -0.3, 9.0);
        assert_adds_up(&body, &cut, "elbow");
    }
}

/// なめらかにつないだ曲がった管。面は 1/4 周ごとに分かれる。
#[test]
fn a_smooth_bend_is_close_to_a_torus() {
    let turn = std::f64::consts::TAU;
    let ring = |r: f64| circle([6.0, 0.0], r, turn);
    let step = std::f64::consts::FRAC_PI_4;
    let bent = |n: u32| -> Body {
        let sections: Vec<(Frame, Loop)> = (0..=n).map(|k| around(step * f64::from(k), ring(1.0))).collect();
        loft(&sections, false).unwrap().0
    };
    for (n, walls) in [(2, 1), (4, 2), (6, 3)] {
        let body = bent(n);
        assert_sound(&body, volume(&body));
        assert_eq!(body.faces().len(), walls + 2);
        // 半径 1 の円を、半径 6 で回した管
        let whole = turn / 2.0 * 6.0 * step * f64::from(n);
        assert!(
            (volume(&body) / whole - 1.0).abs() < 0.02,
            "{n}: {} {whole}",
            volume(&body)
        );
    }
    // 断面の種類が混ざっても、四角と円を結べる
    let mixed = [
        around(0.0, rect([4.0, -1.5], [4.0, 3.0])),
        around(0.7, ring(1.0)),
        around(
            1.4,
            rounded([2.0, 2.0], 0.3)
                .iter()
                .map(|s| {
                    s.seen(&View {
                        origin: [6.0, 0.0],
                        x: [1.0, 0.0],
                        y: [0.0, 1.0],
                    })
                })
                .collect(),
        ),
    ];
    let body = loft(&mixed, false).unwrap().0;
    assert_sound(&body, volume(&body));
    assert_adds_up(
        &body,
        &post(rect([1.0, 2.0], [9.0, 2.0]), -0.7, 3.0),
        "mixed bend",
    );
}

/// 上の口と底の、4 通りの開け方のシェル。壁の面は、元の面のどの点からも、法線の向きにちょうど厚さだけ離れている。
fn assert_hollows(body: &Body, thickness: f64) {
    let last = body.faces().len() as u32 - 1;
    let spots = mesh(body, 0.05).unwrap();
    let whole = volume(body);
    for open in [vec![], vec![FaceId(last)], vec![FaceId(last), FaceId(last - 1)]] {
        let what = format!("厚さ {thickness}・開ける面 {open:?}");
        let (made, origins) = shell(body, &open, thickness).unwrap_or_else(|e| panic!("{what}: {e}"));
        let v = volume(&made);
        // 薄い殻では、内と外のメッシュの誤差が打ち消し合う。離れの上限 × 表面積で見る
        let fine = mesh(&made, 0.02).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_watertight(&fine);
        assert!((mesh_volume(&fine) - v).abs() < 0.02 * mesh_area(&fine), "{what}");
        assert!(v > 0.0 && v < whole, "{what}: {v}");
        let mut walls = 0;
        for (face, origin) in made.faces().iter().zip(&origins) {
            let &Hollow::Wall(f) = origin else { continue };
            if open.contains(&f) {
                continue;
            }
            walls += 1;
            let old = &body.faces()[f.index()];
            assert!(!old.flipped);
            for p in spots.faces[f.index()].iter().flatten().map(|&i| spots.points[i]) {
                let n = old.surface.normal(p);
                let (height, normal) = face.surface.near(along(p, n, thickness));
                assert!(height.abs() < TOLERANCE, "{what}: {height}");
                assert!(norm(cross(n, normal)) < 1e-4, "{what}");
            }
        }
        assert_eq!(walls, body.faces().len() - open.len(), "{what}");
    }
}

#[test]
fn a_seamless_loft_can_be_hollowed() {
    // 傾いた円すいの断面は、途中に区切りの無い円
    let cone = standing(
        vec![
            (0.0, circle([0.0; 2], 3.0, TAU)),
            (4.0, circle([1.0, 0.0], 1.5, TAU)),
        ],
        true,
    );
    let bodies = [tube(), cone];
    std::thread::scope(|scope| {
        for body in &bodies {
            for thickness in [-0.2, 0.2] {
                scope.spawn(move || assert_hollows(body, thickness));
            }
        }
    });
}

#[test]
fn a_loft_with_corners_can_be_hollowed() {
    let quarter = |outline: Loop| outline.iter().map(|s| turned(s, 0.4)).collect::<Loop>();
    let plain = || rect([-2.0, -1.5], [4.0, 3.0]);
    let bodies = [
        duct(),
        standing(vec![(0.0, plain()), (6.0, quarter(plain()))], true),
        standing(
            vec![(0.0, rounded([6.0, 4.0], 0.8)), (9.0, rounded([3.0, 2.0], 0.5))],
            true,
        ),
    ];
    std::thread::scope(|scope| {
        for body in &bodies {
            for thickness in [-0.2, 0.2] {
                scope.spawn(move || assert_hollows(body, thickness));
            }
        }
    });
}

/// 原点のまわりに回した線分。
fn turned(segment: &Segment, by: f64) -> Segment {
    let (sin, cos) = by.sin_cos();
    let to = |[x, y]: P2| [cos * x - sin * y, sin * x + cos * y];
    match *segment {
        Segment::Line { start, end } => Segment::Line {
            start: to(start),
            end: to(end),
        },
        _ => panic!("線分だけを回す"),
    }
}

/// 同じ形の断面を結んだ筒のシェルは、押し出した柱のシェルと同じ。
#[test]
fn hollowed_lofts_match_plain_shapes() {
    let outline = hull(1.0);
    let post = extrude(&flat(), &[solid(outline.clone())], 0.0, 5.0).unwrap().0;
    // 途中の断面をわずかに大きくして、押し出しに簡単にならないロフトにする
    let bulged = |size: f64| standing(vec![(0.0, hull(1.0)), (2.5, hull(size)), (5.0, hull(1.0))], false);
    let hollow = |body: &Body| {
        let last = FaceId(body.faces().len() as u32 - 1);
        volume(&shell(body, &[last], -0.2).unwrap().0)
    };
    let (plain, near) = (hollow(&post), hollow(&bulged(1.0 + 1e-6)));
    assert!((plain - near).abs() < 1e-4 * plain, "{plain} {near}");
}

/// 1 周する円の始まりが、ちょうど相手の角の向きにあっても、丸めに左右されずに分けられる。
#[test]
fn a_ring_may_start_right_at_a_corner() {
    let oval: Vec<P2> = (0..8)
        .map(|k| (std::f64::consts::TAU * f64::from(k) / 8.0).sin_cos())
        .map(|(sin, cos)| [12.0 * cos, 7.0 * sin])
        .collect();
    for (start, count) in
        (0..360).flat_map(|k| [(f64::from(k).to_radians(), 3), (f64::from(k).to_radians(), 4)])
    {
        let spun = |k: usize, r: f64| {
            let (sin, cos) = (start + std::f64::consts::TAU * k as f64 / count as f64).sin_cos();
            [r * cos, r * sin]
        };
        let corners: Vec<P2> = (0..count).map(|k| spun(k, 9.0)).collect();
        let ring = vec![Segment::Arc {
            center: [0.0; 2],
            radius: 5.0,
            start,
            sweep: std::f64::consts::TAU,
        }];
        let made = loft(
            &stacked(&flat(), vec![(0.0, polygon(&corners)), (10.0, ring)]),
            true,
        );
        assert!(made.is_ok(), "{start} {count}: {:?}", made.err());
    }
    standing(
        vec![
            (0.0, vec![Segment::Spline(Chain::new(through(&oval, true)))]),
            (9.0, hull(1.0)),
        ],
        true,
    );
}

#[test]
fn walls_thicker_than_the_bend_are_refused() {
    let last = FaceId(tube().faces().len() as u32 - 1);
    let refused = shell(&tube(), &[last], -1.9).err();
    assert!(matches!(refused, Some(Error::Unsupported(_))), "{refused:?}");
}
