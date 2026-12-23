use super::*;

fn id(p: &str) -> PointRef {
    PointRef::Id(p.into())
}

fn near(a: P2, b: P2) -> bool {
    distance(a, b) < 1e-6
}

/// 線の端点。
fn ends(s: &Sketch, line: &str) -> [String; 2] {
    match s.entity(line).unwrap() {
        Entity::Line { p1, p2, .. } => [p1.clone(), p2.clone()],
        other => panic!("線ではありません: {other:?}"),
    }
}

/// 円・円弧の中心と半径。
fn round(s: &Sketch, of: &str) -> (P2, f64) {
    match s.entity(of).unwrap() {
        Entity::Circle { center, radius, .. } | Entity::Arc { center, radius, .. } => (s.xy(center), *radius),
        other => panic!("円ではありません: {other:?}"),
    }
}

fn set(s: &mut Sketch, constraint: &str, value: f64) {
    s.constraints[constraint].value = Some(value);
}

fn summary(r: &Solved) -> (&str, usize, &str) {
    (r.status, r.dof, r.state)
}

/// 原点に固定して、幅と高さを決めた長方形と、幅の寸法。
fn sized_rect(from: P2, width: f64, height: f64) -> (Sketch, Vec<String>, String) {
    let mut s = Sketch::default();
    let lines = s.rect(&from.into(), &[9.0, 4.5].into()).unwrap();
    let corner = ends(&s, &lines[0])[0].clone();
    s.constrain("fix", &[&corner], None).unwrap();
    let w = s.constrain("length", &[&lines[0]], Some(width)).unwrap();
    s.constrain("length", &[&lines[1]], Some(height)).unwrap();
    (s, lines, w)
}

#[test]
fn a_dimensioned_rectangle_is_fully_defined() {
    let (mut s, lines, _) = sized_rect([0.0, 0.0], 10.0, 5.0);
    let r = s.solve().unwrap();
    assert_eq!(summary(&r), ("ok", 0, "full"));
    assert!(r.entity_state.values().all(|&v| v == "full"));
    assert!(near(s.xy(&ends(&s, &lines[1])[1]), [10.0, 5.0]));

    let mut free = Sketch::default();
    let lines = free.rect(&[0.0, 0.0].into(), &[10.0, 5.0].into()).unwrap();
    assert_eq!(summary(&free.solve().unwrap()), ("ok", 4, "under"));
    let extra = free.constrain("parallel", &[&lines[0], &lines[2]], None).unwrap();
    let r = free.solve().unwrap();
    assert_eq!((r.state, r.redundant), ("over", vec![extra]));
}

#[test]
fn a_contradiction_leaves_the_shape_alone() {
    let mut s = Sketch::default();
    let l = s.line([0.0, 0.0], [10.0, 0.0], false);
    s.constrain("horizontal", &[&l], None).unwrap();
    s.constrain("length", &[&l], Some(10.0)).unwrap();
    let last = s.constrain("vertical", &[&l], None).unwrap();
    let r = s.solve().unwrap();
    assert_eq!(
        (r.status, r.state, r.conflicting),
        ("inconsistent", "over", vec![last])
    );
    assert!(near(s.xy(&ends(&s, &l)[1]), [10.0, 0.0]));
}

#[test]
fn free_points_move_as_little_as_possible() {
    let mut s = Sketch::default();
    let l = s.line([0.0, 0.0], [9.0, 1.0], false);
    s.constrain("horizontal", &[&l], None).unwrap();
    s.solve().unwrap();
    let [a, b] = ends(&s, &l);
    assert!(near(s.xy(&a), [0.0, 0.5]) && near(s.xy(&b), [9.0, 0.5]));
}

#[test]
fn a_tangent_circle_stays_on_its_side() {
    let mut s = Sketch::default();
    let l = s.line([0.0, 0.0], [10.0, 0.0], false);
    for p in ends(&s, &l) {
        s.constrain("fix", &[&p], None).unwrap();
    }
    let c = s.circle([5.0, 3.0], 2.0, false);
    s.constrain("tangent", &[&l, &c], None).unwrap();
    s.constrain("radius", &[&c], Some(4.0)).unwrap();
    assert_eq!(s.solve().unwrap().status, "ok");
    assert!((round(&s, &c).0[1] - 4.0).abs() < 1e-7);
}

#[test]
fn an_angle_starts_at_its_present_value() {
    let mut s = Sketch::default();
    let l1 = s.line([0.0, 0.0], [10.0, 0.0], false);
    let l2 = s.line([0.0, 0.0], [5.0, 5.0], false);
    let (p1, p2) = (ends(&s, &l1)[0].clone(), ends(&s, &l2)[0].clone());
    s.constrain("coincident", &[&p1, &p2], None).unwrap();
    s.constrain("fix", &[&p1], None).unwrap();
    s.constrain("horizontal", &[&l1], None).unwrap();
    let angle = s.constrain("angle", &[&l1, &l2], None).unwrap();
    assert!((s.constraints[&angle].value.unwrap() - 45.0).abs() < 1e-9);
    set(&mut s, &angle, 30.0);
    s.constrain("length", &[&l2], Some(10.0)).unwrap();
    assert_eq!(s.solve().unwrap().status, "ok");
    let [x, y] = s.xy(&ends(&s, &l2)[1]);
    assert!((y.atan2(x).to_degrees() - 30.0).abs() < 1e-6);
}

#[test]
fn dragging_respects_what_is_fixed() {
    let mut s = Sketch::default();
    let l = s.line([0.0, 0.0], [10.0, 0.0], false);
    let [a, b] = ends(&s, &l);
    s.constrain("fix", &[&a], None).unwrap();
    s.constrain("length", &[&l], Some(10.0)).unwrap();
    s.drag(&[(b.clone(), [0.0, 20.0])], &[]).unwrap();
    let [x, y] = s.xy(&b);
    assert!(near(s.xy(&a), [0.0, 0.0]) && (x.hypot(y) - 10.0).abs() < 1e-6 && y > 9.0);
}

/// 長穴（2 直線 + 2 円弧、端点で正接）: (スケッチ, 中心間の寸法, 半径の寸法, [円弧 1, 円弧 2, 線 1])。
fn slot() -> (Sketch, String, String, [String; 3]) {
    let mut s = Sketch::default();
    let (c1, c2) = (s.point([0.0, 0.0]), s.point([20.0, 0.0]));
    let a1 = s.arc(&c1, [0.0, 5.0], [0.0, -5.0], false);
    let a2 = s.arc(&c2, [20.0, -5.0], [20.0, 5.0], false);
    let ends_of = |s: &Sketch, a: &str| match s.entity(a).unwrap() {
        Entity::Arc { start, end, .. } => (id(start), id(end)),
        _ => unreachable!(),
    };
    let ((s1, e1), (s2, e2)) = (ends_of(&s, &a1), ends_of(&s, &a2));
    let lines = [s.line(e1, s2, false), s.line(e2, s1, false)];
    s.constrain("fix", &[&c1], None).unwrap();
    s.constrain("horizontal", &[&c1, &c2], None).unwrap();
    for l in &lines {
        s.constrain("tangent", &[l, &a1], None).unwrap();
        s.constrain("tangent", &[l, &a2], None).unwrap();
    }
    s.constrain("equal", &[&a1, &a2], None).unwrap();
    let length = s.constrain("hdistance", &[&c1, &c2], Some(20.0)).unwrap();
    let radius = s.constrain("radius", &[&a1], Some(5.0)).unwrap();
    let [l1, _] = lines;
    (s, length, radius, [a1, a2, l1])
}

#[test]
fn a_slot_with_tangent_ends_is_fully_defined() {
    let (mut s, length, radius, [_, a2, l1]) = slot();
    assert_eq!(summary(&s.solve().unwrap()), ("ok", 0, "full"));
    set(&mut s, &length, 40.0);
    set(&mut s, &radius, 8.0);
    assert_eq!(s.solve().unwrap().status, "ok");
    let (center, r) = round(&s, &a2);
    assert!(near(center, [40.0, 0.0]) && (r - 8.0).abs() < 1e-9);
    assert!(near(s.xy(&ends(&s, &l1)[1]), [40.0, -8.0]));
    assert_eq!(s.profiles().iter().map(Vec::len).collect::<Vec<_>>(), [4]);
}

#[test]
fn a_disturbed_slot_comes_back() {
    let mut seed = 3u32;
    let mut shift = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(seed >> 8) / f64::from(1u32 << 24) * 6.0 - 3.0
    };
    for _ in 0..40 {
        let (mut s, ..) = slot();
        for e in s.entities.values_mut() {
            if let Entity::Point { x, y, .. } = e {
                *x += shift();
                *y += shift();
            }
        }
        let r = s.solve().unwrap();
        assert_eq!((r.status, r.dof), ("ok", 0));
    }
}

/// 12 mm ごとに並べた、寸法の付いた長方形。
fn chain(n: usize) -> Sketch {
    let mut s = Sketch::default();
    let mut previous: Option<String> = None;
    for i in 0..n {
        let x = i as f64 * 12.0;
        let lines = s.rect(&[x, 0.0].into(), &[x + 10.3, 5.2].into()).unwrap();
        s.constrain("length", &[&lines[0]], Some(10.0)).unwrap();
        s.constrain("length", &[&lines[1]], Some(5.0)).unwrap();
        let corner = ends(&s, &lines[0])[0].clone();
        match &previous {
            None => drop(s.constrain("fix", &[&corner], None).unwrap()),
            Some(p) => {
                s.constrain("hdistance", &[p, &corner], Some(12.0)).unwrap();
                s.constrain("vdistance", &[p, &corner], Some(0.0)).unwrap();
            }
        }
        previous = Some(corner);
    }
    s
}

#[test]
fn a_zero_distance_still_takes_a_degree_of_freedom() {
    assert_eq!(summary(&chain(20).solve().unwrap()), ("ok", 0, "full"));
}

/// 対話の操作の目安: 400 変数のスケッチで、ドラッグ 1 回 100 ms 以内。
#[test]
fn a_large_sketch_is_dragged_within_a_tenth_of_a_second() {
    let mut s = chain(50);
    s.solve().unwrap();
    let point = s.entities.keys().nth(2).unwrap().clone();
    let begun = std::time::Instant::now();
    for k in 0..5 {
        s.drag(&[(point.clone(), [11.0 + f64::from(k), 6.0])], &[])
            .unwrap();
    }
    assert!(begun.elapsed().as_secs_f64() / 5.0 < 0.1, "{:?}", begun.elapsed());
}

#[test]
fn points_are_mirrored_about_a_line() {
    let mut s = Sketch::default();
    let axis = s.line([0.0, -5.0], [0.0, 5.0], true);
    for p in ends(&s, &axis) {
        s.constrain("fix", &[&p], None).unwrap();
    }
    let (a, b) = (s.point([-3.0, 1.0]), s.point([4.0, 2.0]));
    s.constrain("symmetric", &[&a, &b, &axis], None).unwrap();
    let r = s.solve().unwrap();
    let ([xa, ya], [xb, yb]) = (s.xy(&a), s.xy(&b));
    assert_eq!((r.status, r.dof), ("ok", 2));
    assert!(near([xa, ya], [-xb, yb]));
}

#[test]
fn wrong_references_are_refused_and_dependents_are_deleted() {
    let mut s = Sketch::default();
    let l = s.line([0.0, 0.0], [1.0, 0.0], false);
    let c = s.circle([0.0, 0.0], 1.0, false);
    assert!(s.constrain("parallel", &[&l, &c], None).is_err());
    assert!(s.constrain("radius", &[&l], None).is_err());
    assert!(s.constraints.is_empty());
    s.constrain("horizontal", &[&l], None).unwrap();
    s.delete(&ends(&s, &l)[0]).unwrap();
    assert!(!s.entities.contains_key(&l) && s.constraints.is_empty());
}

#[test]
fn circles_touch_from_outside_or_inside() {
    let mut s = Sketch::default();
    let circles = [(0.0, 5.0), (9.0, 3.0), (1.5, 3.0)].map(|(x, r)| s.circle([x, 0.0], r, false));
    let centers = circles.each_ref().map(|c| match s.entity(c).unwrap() {
        Entity::Circle { center, .. } => center.clone(),
        _ => unreachable!(),
    });
    s.constrain("fix", &[&centers[0]], None).unwrap();
    for i in 0..3 {
        s.constrain("radius", &[&circles[i]], Some([5.0, 3.0, 3.0][i]))
            .unwrap();
        if i > 0 {
            s.constrain("horizontal", &[&centers[0], &centers[i]], None)
                .unwrap();
            s.constrain("tangent", &[&circles[0], &circles[i]], None).unwrap();
        }
    }
    let r = s.solve().unwrap();
    assert_eq!((r.status, r.dof), ("ok", 0));
    assert!(near(s.xy(&centers[1]), [8.0, 0.0]) && near(s.xy(&centers[2]), [2.0, 0.0]));
}

#[test]
fn arcs_sharing_their_point_of_contact_stay_independent() {
    let mut s = Sketch::default();
    let a1 = s.arc([0.0, 0.0], [5.0, 0.0], [-5.0, 0.0], false);
    let Entity::Arc { center, start, .. } = s.entity(&a1).unwrap().clone() else {
        unreachable!()
    };
    let a2 = s.arc([8.0, 0.5], id(&start), [11.0, 0.0], false);
    s.constrain("fix", &[&center], None).unwrap();
    s.constrain("fix", &[&start], None).unwrap();
    let k = s.constrain("tangent", &[&a1, &a2], None).unwrap();
    let r = s.solve().unwrap();
    assert!(r.status == "ok" && !r.redundant.contains(&k));
    assert!(round(&s, &a2).0[1].abs() < 1e-7); // 中心と接点が一直線
}

#[test]
fn a_fillet_keeps_the_dimensions_of_the_sharp_corner() {
    let (mut s, lines, width) = sized_rect([0.0, 0.0], 10.0, 5.0);
    s.solve().unwrap();
    let arc = s.fillet(&lines[0], &lines[1], 2.0).unwrap();
    assert_eq!(summary(&s.solve().unwrap()), ("ok", 0, "full"));
    assert!(near(round(&s, &arc).0, [8.0, 2.0]) && near(s.xy(&ends(&s, &lines[0])[1]), [8.0, 0.0]));
    assert_eq!(s.profiles().iter().map(Vec::len).collect::<Vec<_>>(), [5]);
    set(&mut s, &width, 20.0);
    s.solve().unwrap();
    assert!(near(round(&s, &arc).0, [18.0, 2.0]));
    assert!(s.fillet(&lines[2], &lines[3], 50.0).is_err()); // 半径が大きすぎる
    assert!(s.fillet(&lines[0], &lines[2], 1.0).is_err()); // 角を共有していない
}

#[test]
fn lines_are_trimmed_to_the_nearest_crossing() {
    let cross = |s: &mut Sketch| [3.0, 7.0].map(|x| s.line([x, -2.0], [x, 2.0], false));
    let mut s = Sketch::default();
    let h = s.line([0.0, 0.0], [10.0, 0.0], false);
    let [v, _] = cross(&mut s);
    assert_eq!(s.trim(&h, [1.0, 0.0]).unwrap(), std::slice::from_ref(&h));
    assert!(near(s.xy(&ends(&s, &h)[0]), [3.0, 0.0]));
    s.trim(&v, [3.0, 1.0]).unwrap();
    assert!(near(s.xy(&ends(&s, &v)[1]), [3.0, 0.0]));

    let mut s = Sketch::default();
    let h = s.line([0.0, 0.0], [10.0, 0.0], false);
    cross(&mut s);
    let halves = s.trim(&h, [5.0, 0.0]).unwrap(); // 中央を切ると 2 本に分かれる
    assert!(near(s.xy(&ends(&s, &halves[0])[1]), [3.0, 0.0]));
    assert!(near(s.xy(&ends(&s, &halves[1])[0]), [7.0, 0.0]));
    assert_eq!(s.solve().unwrap().status, "ok");
    assert!(s.trim(&halves[1], [9.0, 0.0]).unwrap().is_empty()); // 交点が残っていなければ、丸ごと消える
    assert!(!s.entities.contains_key(&halves[1]));
}

#[test]
fn a_trimmed_circle_becomes_an_arc() {
    let mut s = Sketch::default();
    let c = s.circle([0.0, 0.0], 5.0, false);
    s.line([-10.0, 0.0], [10.0, 0.0], false);
    assert_eq!(s.trim(&c, [0.0, 5.0]).unwrap(), std::slice::from_ref(&c));
    let Entity::Arc { start, end, .. } = s.entity(&c).unwrap() else {
        panic!("円弧になっていません");
    };
    assert!(near(s.xy(start), [-5.0, 0.0]) && near(s.xy(end), [5.0, 0.0]));
    assert_eq!(s.solve().unwrap().status, "ok");
}

/// オフセットの側は、いちばん近い要素で決める。円弧の、実際には無い部分の近くをクリックしても取り違えない。
#[test]
fn the_side_of_an_offset_ignores_the_missing_part_of_an_arc() {
    let mut s = Sketch::default();
    s.slot(&[0.0, 0.0].into(), &[25.0, 0.0].into(), 8.0).unwrap();
    let outline: Vec<String> = s.profiles().concat();
    let before = s.clone();
    s.offset(&outline, 1.3, Some([7.9, 0.5]), false, None).unwrap();
    let new = s
        .entities
        .iter()
        .filter(|(id, _)| !before.entities.contains_key(*id));
    let radii: Vec<f64> = new
        .filter_map(|(_, e)| match e {
            Entity::Arc { radius, .. } => Some(*radius),
            _ => None,
        })
        .collect();
    assert!(
        radii.len() == 2 && radii.iter().all(|r| (r - 6.7).abs() < 1e-9),
        "{radii:?}"
    );
}

/// モデルのエッジに固定した要素（on_edge）は、固定した所から動かない。
#[test]
fn projected_edges_are_fully_defined() {
    let mut s = Sketch::default();
    let arc = s.arc([0.0, 0.0], [5.0, 0.0], [0.0, 5.0], false);
    let line = s.line([0.0, 0.0], [3.0, 4.0], false);
    let circle = s.circle([1.0, 1.0], 2.0, false);
    for e in [&arc, &line, &circle] {
        s.constrain("on_edge", &[e], None).unwrap();
    }
    let r = s.solve().unwrap();
    assert_eq!((r.state, r.redundant), ("full", vec![]));
}

#[test]
fn a_sketch_survives_being_saved() {
    let (s, ..) = slot();
    let value = serde_json::to_value(&s).unwrap();
    assert_eq!(Sketch::from_value(value).unwrap(), s);
}

#[test]
fn free_shapes_are_outlines_of_their_own_and_survive_being_saved() {
    let mut s = Sketch::default();
    let at = |x: f64, y: f64| PointRef::At([x, y]);
    let ellipse = s.ellipse(at(0.0, 0.0), at(20.0, 0.0), at(0.0, 10.0), false);
    let closed = [at(50.0, 0.0), at(70.0, 0.0), at(60.0, 20.0)];
    s.spline(&closed, true, false);
    s.spline(&[at(0.0, 50.0), at(10.0, 60.0), at(20.0, 50.0)], false, false);
    // 開いたスプラインは輪郭にならない
    assert_eq!(s.profiles().len(), 2);
    // 長軸を動かしても、軸は直角のまま
    let (center, major, minor) = match s.entity(&ellipse).unwrap() {
        Entity::Ellipse {
            center, major, minor, ..
        } => (center.clone(), major.clone(), minor.clone()),
        other => panic!("楕円ではありません: {other:?}"),
    };
    s.constrain("fix", &[&center], None).unwrap();
    s.drag(&[(major.clone(), [10.0, 20.0])], &[]).unwrap();
    let ([cx, cy], [ax, ay], [bx, by]) = (s.xy(&center), s.xy(&major), s.xy(&minor));
    assert!(((ax - cx) * (bx - cx) + (ay - cy) * (by - cy)).abs() < 1e-6);
    let value = serde_json::to_value(&s).unwrap();
    assert_eq!(Sketch::from_value(value).unwrap(), s);
}

// ------------------------------------------------------------ 接する輪郭（D118）
fn at(x: f64, y: f64) -> PointRef {
    PointRef::At([x, y])
}

/// 対角の 2 点を結ぶ長方形を並べたスケッチ。線の名前は長方形ごと。
fn rects(corners: &[[f64; 4]]) -> (Sketch, Vec<Vec<String>>) {
    let mut s = Sketch::default();
    let lines = corners
        .iter()
        .map(|&[x0, y0, x1, y1]| s.rect(&at(x0, y0), &at(x1, y1)).unwrap())
        .collect();
    (s, lines)
}

/// 輪郭を、順番によらない形にする。
fn sorted(mut loops: Vec<Vec<String>>) -> Vec<Vec<String>> {
    loops.iter_mut().for_each(|l| l.sort());
    loops.sort();
    loops
}

#[test]
fn rectangles_that_share_edges_or_corners_stay_separate_outlines() {
    let cases: [&[[f64; 4]]; 6] = [
        &[[0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 20.0, 10.0]],
        &[[0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 20.0, 5.0]],
        &[[0.0, 0.0, 10.0, 10.0], [10.0, 10.0, 20.0, 20.0]],
        &[
            [0.0, 0.0, 10.0, 10.0],
            [10.0, 0.0, 20.0, 10.0],
            [20.0, 0.0, 30.0, 10.0],
        ],
        // 田の字
        &[
            [0.0, 0.0, 10.0, 10.0],
            [10.0, 0.0, 20.0, 10.0],
            [0.0, 10.0, 10.0, 20.0],
            [10.0, 10.0, 20.0, 20.0],
        ],
        // 角をそろえた入れ子
        &[[0.0, 0.0, 20.0, 20.0], [0.0, 0.0, 10.0, 10.0]],
    ];
    for corners in cases {
        let (s, lines) = rects(corners);
        let found = s.profiles();
        assert_eq!(found.len(), lines.len(), "{corners:?}");
        assert!(found.iter().all(|l| l.len() == 4), "{corners:?}: {found:?}");
        let all = |loops: &[Vec<String>]| sorted(vec![loops.concat()]);
        assert_eq!(all(&found), all(&lines)); // どの線も 1 回ずつ
        assert!(s.tangled().is_empty());
    }
    // 重なる辺が無ければ、描いたとおりの組になる
    let (s, lines) = rects(cases[2]);
    assert_eq!(sorted(s.profiles()), sorted(lines));
}

/// 1 点で接して出る円弧と線も、曲がり方で見分ける。
#[test]
fn tangent_arcs_at_a_shared_corner_are_told_apart() {
    let mut s = Sketch::default();
    let tip = s.point([0.0, 0.0]);
    let mut lens = Vec::new();
    // 原点で x 軸に接する円弧（半径 20 と 10）と縦の線で閉じた 2 つの輪。片方は上、片方は下
    for (up, r) in [(1.0, 20.0), (-1.0, 10.0)] {
        let far = s.point([r, up * r]);
        let corner = s.point([r, 0.0]);
        let center = [0.0, up * r];
        let (from, to) = if up > 0.0 { (&tip, &far) } else { (&far, &tip) };
        let arc = s.arc(center, id(from), id(to), false);
        let wall = s.line(id(&far), id(&corner), false);
        let floor = s.line(id(&corner), id(&tip), false);
        lens.push(vec![arc, wall, floor]);
    }
    assert_eq!(sorted(s.profiles()), sorted(lens));
}

/// 線 1 本で仕切った長方形は、どこが輪郭か決まらない。ほかの輪郭はそのまま使える。
#[test]
fn a_divided_rectangle_is_reported_instead_of_guessed() {
    let (mut s, _) = rects(&[[0.0, 0.0, 10.0, 10.0], [20.0, 0.0, 30.0, 10.0]]);
    assert!(s.tangled().is_empty());
    s.line(at(0.0, 0.0), at(10.0, 10.0), false);
    assert_eq!((s.profiles().len(), s.tangled().len()), (1, 5));
}
