//! どのカーネルも満たすべき条件と、実カーネルの形・由来（`docs/SPEC.md` 6 章）。

use std::f64::consts::PI;

use super::profile::{Loop, Segment, SegmentKind};
use super::*;
use crate::geom::{bounds, standard_plane};

fn kernels() -> impl Iterator<Item = Kernel> {
    Kernel::names().into_iter().map(|n| Kernel::by_name(n).unwrap())
}

fn polygon(tag: &str, points: &[P2]) -> Loop {
    let next = |i: usize| points[(i + 1) % points.len()];
    let side = |(i, &p): (usize, &P2)| Segment::line(&format!("{tag}{i}"), p, next(i));
    points.iter().enumerate().map(side).collect()
}

fn rect(tag: &str, [x, y]: P2, [w, h]: P2) -> Loop {
    polygon(tag, &[[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

fn circle(tag: &str, center: P2, radius: f64) -> Loop {
    vec![Segment {
        kind: SegmentKind::Circle { radius },
        tag: tag.into(),
        points: vec![center],
    }]
}

fn arc(tag: &str, center: P2, start: P2, end: P2) -> Segment {
    Segment {
        kind: SegmentKind::Arc,
        tag: tag.into(),
        points: vec![center, start, end],
    }
}

fn front(loops: Vec<Loop>) -> Profile {
    let plane = standard_plane("Front").unwrap();
    Profile { plane, loops }
}

fn side(tag: &str) -> Origin {
    Origin::Side(tag.into())
}

const START: Origin = Origin::Cap("start");
const END: Origin = Origin::Cap("end");

/// 由来の面。ちょうど 1 枚でなければ失敗。
fn face(made: &Made, origin: &Origin) -> usize {
    let found: Vec<usize> = (0..made.history.len())
        .filter(|&i| made.history[i] == *origin)
        .collect();
    assert_eq!(found.len(), 1, "{origin:?} の面: {found:?}（{:?}）", made.history);
    found[0]
}

/// 面の頂点が、どれも座標 `axis` で `value` にあるか。
fn flat(made: &Made, origin: Origin, axis: usize, value: f64) -> bool {
    let points = &made.shape.faces()[face(made, &origin)].pos;
    !points.is_empty() && points.iter().all(|p| (p[axis] - value).abs() < 1e-6)
}

fn close(a: f64, b: f64, relative: f64) -> bool {
    (a - b).abs() <= relative * b.abs()
}

fn near(a: P3, b: P3) -> bool {
    distance(a, b) < 1e-6
}

#[test]
fn a_box_has_six_named_faces_and_twelve_edges() {
    for k in kernels() {
        let made = k
            .extrude(&front(vec![rect("L", [0.0, 0.0], [10.0, 5.0])]), 4.0)
            .unwrap();
        assert_eq!((made.shape.faces().len(), made.shape.edges().len()), (6, 12));
        assert!(flat(&made, START, 2, 0.0) && flat(&made, END, 2, 4.0));
        assert!(flat(&made, side("L0"), 1, 0.0) && flat(&made, side("L1"), 0, 10.0));
        assert!(flat(&made, side("L2"), 1, 5.0) && flat(&made, side("L3"), 0, 0.0));
        assert!(made.shape.edges().iter().all(|e| e.faces.0 != e.faces.1));
        assert!(made.shape.faces().iter().all(|f| !f.tri.is_empty()));
        let top = made.shape.face_plane(face(&made, &END)).unwrap();
        assert!(near(top.normal, [0.0, 0.0, 1.0]) && (top.origin[2] - 4.0).abs() < 1e-9);
        assert!(close(made.shape.volume().unwrap(), 200.0, 1e-9));
    }
}

#[test]
fn a_circle_becomes_one_cylindrical_face() {
    for k in kernels() {
        let made = k
            .extrude(&front(vec![circle("C", [2.0, 3.0], 1.5)]), 5.0)
            .unwrap();
        assert_eq!((made.shape.faces().len(), made.shape.edges().len()), (3, 2));
        let c = made.shape.face_cylinder(face(&made, &side("C"))).unwrap();
        assert_eq!((c.radius, c.direction), (1.5, [0.0, 0.0, 1.0]));
        assert!(near([c.point[0], c.point[1], 0.0], [2.0, 3.0, 0.0]));
        // 継ぎ目にも、同じ位置の頂点が 2 つ無い
        for f in made.shape.faces() {
            let mut keys: Vec<_> = f
                .pos
                .iter()
                .map(|p| p.map(|v| (v * 1e7).round() as i64))
                .collect();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), f.pos.len());
        }
    }
}

#[test]
fn extruding_backwards_starts_at_the_sketch() {
    for k in kernels() {
        let made = k
            .extrude(&front(vec![rect("L", [0.0, 0.0], [10.0, 5.0])]), -4.0)
            .unwrap();
        assert!(flat(&made, START, 2, 0.0) && flat(&made, END, 2, -4.0));
        assert!(close(made.shape.volume().unwrap(), 200.0, 1e-9));
    }
}

/// 曲面の許容誤差より薄い板でも、側面を端面と取り違えない。
#[test]
fn the_sides_of_a_thin_plate_are_not_caps() {
    for k in kernels() {
        for (size, thickness) in [([40000.0, 30000.0], 50.0), ([20000.0, 10000.0], 0.05)] {
            let made = k
                .extrude(&front(vec![rect("L", [0.0, 0.0], size)]), thickness)
                .unwrap();
            assert_eq!(made.history.len(), 6);
            assert!(flat(&made, START, 2, 0.0) && flat(&made, END, 2, thickness));
            assert!(flat(&made, side("L0"), 1, 0.0) && flat(&made, side("L1"), 0, size[0]));
            assert!(flat(&made, side("L2"), 1, size[1]) && flat(&made, side("L3"), 0, 0.0));
        }
    }
}

/// 回転とスイープのできるカーネル。
fn revolving() -> impl Iterator<Item = Kernel> {
    kernels().filter(|&k| k != Kernel::Prism)
}

#[test]
fn revolved_faces_are_told_apart() {
    for (k, angle) in revolving().flat_map(|k| [90.0f64, 200.0, 360.0].map(|a| (k, a))) {
        let loops = vec![rect("L", [5.0, 0.0], [4.0, 6.0]), circle("C", [7.0, 3.0], 1.0)];
        let made = k.revolve(&front(loops), [[0.0, 0.0], [0.0, 1.0]], angle).unwrap();
        assert_eq!(made.history.len(), if angle == 360.0 { 5 } else { 7 });
        face(&made, &side("C"));
        assert!(flat(&made, side("L0"), 1, 0.0) && flat(&made, side("L2"), 1, 6.0));
        if angle < 360.0 {
            assert!(flat(&made, START, 2, 0.0));
            let (sin, cos) = angle.to_radians().sin_cos(); // 右ねじ: +X から −Z へ
            for [x, _, z] in &made.shape.faces()[face(&made, &END)].pos {
                assert!((x * sin + z * cos).abs() < 1e-6 && x * cos - z * sin > 0.0);
            }
        }
        let turned = angle.to_radians() * 7.0 * (24.0 - PI); // パップスの定理
        assert!(close(made.shape.volume().unwrap(), turned, 1e-6));
        for (tag, radius) in [("L3", 5.0), ("L1", 9.0)] {
            let c = made.shape.face_cylinder(face(&made, &side(tag))).unwrap();
            assert!((c.radius - radius).abs() < 1e-9 && near(c.direction, [0.0, 1.0, 0.0]));
        }
        assert!(made.shape.face_cylinder(face(&made, &side("L0"))).is_none());
    }
}

#[test]
fn a_profile_beyond_the_axis_is_revolved() {
    for k in revolving() {
        let outline = vec![
            Segment::line("L", [-3.0, -1.0], [-3.0, 1.0]),
            arc("A", [-3.0, 0.0], [-3.0, 1.0], [-3.0, -1.0]),
        ];
        let made = k
            .revolve(&front(vec![outline]), [[0.0, 0.0], [0.0, 1.0]], 90.0)
            .unwrap();
        assert_eq!(made.history.len(), 4);
        face(&made, &side("A"));
        assert!(flat(&made, START, 2, 0.0) && flat(&made, END, 0, 0.0));
        let wall = &made.shape.faces()[face(&made, &side("L"))].pos;
        assert!(wall.iter().all(|p| (p[0].hypot(p[2]) - 3.0).abs() < 1e-6));
    }
}

fn extent(shape: &Shape) -> (P3, P3) {
    bounds(shape.faces().iter().flat_map(|f| f.pos.iter().copied()))
}

/// YZ 平面の矩形（u = Y、v = Z）を、正面の経路に沿って +X へ掃引する。
fn swept(k: Kernel, half: P2, path: Loop) -> Result<Made> {
    let plane = Plane {
        origin: [0.0; 3],
        x_dir: [0.0, 1.0, 0.0],
        normal: [1.0, 0.0, 0.0],
    };
    let [a, b] = half;
    let loops = vec![rect("L", [-a, -b], [2.0 * a, 2.0 * b])];
    k.sweep(&Profile { plane, loops }, &front(vec![path]))
}

#[test]
fn a_sweep_follows_a_line_and_an_arc() {
    for k in revolving() {
        let path = vec![
            Segment::line("P1", [0.0, 0.0], [20.0, 0.0]),
            arc("P2", [20.0, 10.0], [20.0, 0.0], [30.0, 10.0]),
        ];
        let made = swept(k, [1.0, 2.0], path).unwrap();
        assert!(flat(&made, START, 0, 0.0) && flat(&made, END, 1, 10.0));
        let points = |tag: &str| -> Vec<P3> {
            let faces = made.shape.faces().iter().zip(&made.history);
            let mine = faces.filter(|(_, o)| **o == side(tag));
            mine.flat_map(|(f, _)| f.pos.clone()).collect()
        };
        assert!(points("L0").iter().all(|p| (p[2] + 2.0).abs() < 1e-6));
        assert!(points("L2").iter().all(|p| (p[2] - 2.0).abs() < 1e-6));
        for (tag, radius) in [("L1", 9.0), ("L3", 11.0)] {
            let mut bent = points(tag);
            bent.retain(|p| p[0] > 20.0 + 1e-6);
            let from_center = |p: &P3| (p[0] - 20.0).hypot(p[1] - 10.0);
            assert!(!bent.is_empty() && bent.iter().all(|p| (from_center(p) - radius).abs() < 0.05));
        }
    }
}

#[test]
fn corners_of_a_path_are_mitred() {
    for k in revolving() {
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]];
        let closed = polygon("P", &corners);
        let made = swept(k, [1.0, 1.0], closed[..2].to_vec()).unwrap();
        assert!(close(made.shape.volume().unwrap(), 4.0 * 18.0, 1e-9));
        let (lo, hi) = extent(&made.shape);
        assert!(near(lo, [0.0, -1.0, -1.0]) && near(hi, [11.0, 8.0, 1.0]));
        face(&made, &START);
        face(&made, &END);
        assert!(!made.history.contains(&Origin::New));

        let made = swept(k, [1.0, 1.0], closed).unwrap(); // 閉じた経路には端面が無い
        assert!(close(made.shape.volume().unwrap(), 4.0 * 36.0, 1e-9));
        assert!(made.history.iter().all(|o| matches!(o, Origin::Side(_))));

        let sharp = polygon("P", &[[0.0, 0.0], [10.0, 0.0], [0.0, 0.1]])[..2].to_vec();
        assert!(swept(k, [1.0, 1.0], sharp)
            .err()
            .unwrap()
            .0
            .contains("鋭すぎます"));
    }
}

#[cfg(feature = "solidcore")]
mod solidcore {
    use std::collections::BTreeSet;

    use super::*;
    use crate::geom::add;

    const K: Kernel = Kernel::Solidcore;

    fn extrude(loops: Vec<Loop>, length: f64) -> Made {
        K.extrude(&front(loops), length).unwrap()
    }

    fn volume(shape: &Shape) -> f64 {
        shape.volume().unwrap()
    }

    /// 残った面の (入力, 面)。
    fn kept(made: &Made) -> BTreeSet<(usize, usize)> {
        let of = |o: &Origin| match o {
            Origin::Kept { input, face } => Some((*input, *face)),
            _ => None,
        };
        made.history.iter().filter_map(of).collect()
    }

    // ------------------------------------------------------------ 押し出し（D81）
    #[test]
    fn a_tilted_plane_is_extruded_both_ways() {
        let s = 0.5f64.sqrt();
        let plane = Plane {
            origin: [10.0, 20.0, 30.0],
            x_dir: [s, s, 0.0],
            normal: [-s, s, 0.0],
        };
        let loops = vec![rect("L", [0.0, 0.0], [10.0, 10.0]), circle("C", [5.0, 5.0], 2.0)];
        for length in [5.0, -5.0] {
            let loops = loops.clone();
            let shape = K.extrude(&Profile { plane, loops }, length).unwrap().shape;
            let (lo, hi) = shape.extent(&plane).unwrap();
            assert!((lo - f64::min(0.0, length)).abs() < 1e-9 && (hi - f64::max(0.0, length)).abs() < 1e-9);
            assert!(close(volume(&shape), (100.0 - PI * 4.0) * 5.0, 1e-9));
        }
    }

    #[test]
    fn overlapping_and_touching_loops_merge() {
        let two = |at: P2| vec![rect("A", [0.0, 0.0], [10.0, 10.0]), rect("B", at, [10.0, 10.0])];
        let shape = extrude(two([5.0, 5.0]), 2.0).shape;
        assert!(shape.faces().len() == 10 && close(volume(&shape), 350.0, 1e-9));
        let shape = extrude(two([10.0, 0.0]), 2.0).shape;
        assert!(shape.faces().len() == 6 && close(volume(&shape), 400.0, 1e-9));
        assert!(K.extrude(&front(two([10.0, 10.0])), 2.0).is_err()); // 1 点だけで接する
    }

    #[test]
    fn the_order_of_the_loops_does_not_matter() {
        let loops = [
            rect("A", [0.0, 0.0], [5.0, 5.0]),
            circle("B", [20.0, 2.0], 3.0),
            rect("C", [40.0, 0.0], [5.0, 5.0]),
        ];
        let orders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
        let histories = orders.map(|order| {
            let mut loops = order.map(|i| loops[i].clone()).to_vec();
            loops[0].rotate_left(1);
            extrude(loops, 3.0).history
        });
        assert!(histories.iter().all(|h| *h == histories[0]));
    }

    // ------------------------------------------------------------ 回転・スイープ（D84）
    /// 矩形（r 5〜9、y 0〜6）に丸い穴のある断面を y 軸のまわりに回す。1 周なら端面は無い。
    // ------------------------------------------------------------ 演算の後の由来
    #[test]
    fn every_face_of_a_cut_comes_from_an_input() {
        let plate = extrude(vec![rect("L", [0.0, 0.0], [10.0, 5.0])], 4.0);
        let pin = extrude(vec![circle("C", [5.0, 2.5], 1.0)], 4.0);
        let made = K.boolean(Boolean::Cut, &[&plate.shape, &pin.shape]).unwrap();
        let from = kept(&made);
        assert_eq!((made.history.len(), from.len()), (7, 7));
        assert!((0..6).all(|f| from.contains(&(0, f))));
        let wall = Origin::Kept {
            input: 1,
            face: face(&pin, &side("C")),
        };
        assert_eq!(made.shape.face_cylinder(face(&made, &wall)).unwrap().radius, 1.0); // 軸と半径も引き継ぐ
        assert!(close(volume(&made.shape), 200.0 - 4.0 * PI, 1e-4));
    }

    #[test]
    fn several_tools_keep_their_faces() {
        let plate = extrude(vec![rect("L", [0.0, 0.0], [10.0, 5.0])], 4.0);
        let pegs = [1.0, 4.0, 7.0].map(|x| extrude(vec![rect("P", [x, 2.0], [1.0, 1.0])], 6.0));
        let shapes: Vec<&Shape> = [&plate].into_iter().chain(&pegs).map(|m| &*m.shape).collect();
        let from = kept(&K.boolean(Boolean::Union, &shapes).unwrap());
        assert!((0..4).all(|input| from.iter().any(|f| f.0 == input)));
    }

    #[test]
    fn a_fillet_names_the_edge_it_replaced() {
        let plate = extrude(vec![rect("L", [0.0, 0.0], [10.0, 5.0])], 4.0);
        let made = K.fillet(&plate.shape, &[0], 0.5).unwrap();
        let blend = Origin::Blend {
            chamfer: false,
            edge: 0,
        };
        face(&made, &blend);
        assert_eq!((made.history.len(), kept(&made).len()), (7, 6));
    }

    /// 重なって 1 枚になった面は、先のフィーチャーのもの（D77）。
    #[test]
    fn merged_faces_belong_to_the_earlier_body() {
        let low = extrude(vec![circle("C", [0.0, 0.0], 5.0)], 4.0);
        let mut upper = front(vec![circle("C", [0.0, 0.0], 5.0)]);
        upper.plane = upper.plane.raised(4.0);
        let high = K.extrude(&upper, 6.0).unwrap();
        let made = K.boolean(Boolean::Union, &[&low.shape, &high.shape]).unwrap();
        let expected = [
            (0, face(&low, &START)),
            (0, face(&low, &side("C"))),
            (1, face(&high, &END)),
        ];
        assert_eq!(made.history.len(), 3);
        assert_eq!(kept(&made), BTreeSet::from(expected));

        let left = extrude(vec![rect("L", [0.0, 0.0], [10.0, 10.0])], 5.0);
        let right = extrude(vec![rect("L", [10.0, 0.0], [10.0, 10.0])], 5.0);
        let from = kept(&K.boolean(Boolean::Union, &[&left.shape, &right.shape]).unwrap());
        for cap in [START, END] {
            assert!(from.contains(&(0, face(&left, &cap))) && !from.contains(&(1, face(&right, &cap))));
        }
    }

    // ------------------------------------------------------------ 原点から遠いボディ（D83）
    /// `at` を角とする直方体。
    fn block(at: P3, [w, d, h]: P3) -> Arc<Shape> {
        let mut profile = front(vec![rect("L", [0.0, 0.0], [w, d])]);
        profile.plane.origin = at;
        K.extrude(&profile, h).unwrap().shape
    }

    /// 板に、離れた 2 つの突起、切り欠き、フィレット、シェル。段ごとの形。
    fn stages(at: P3) -> Vec<Arc<Shape>> {
        let place = |p: P3| add(at, p);
        let plate = block(at, [100.0, 60.0, 20.0]);
        let bumps = [10.0, 70.0].map(|x| block(place([x, 20.0, 20.0]), [10.0, 10.0, 15.0]));
        let joined = K
            .boolean(Boolean::Union, &[&plate, &bumps[0], &bumps[1]])
            .unwrap()
            .shape;
        let tool = block(place([40.0, -5.0, -5.0]), [20.0, 20.0, 50.0]);
        let notch = K.boolean(Boolean::Cut, &[&joined, &tool]).unwrap().shape;
        let corner = place([0.0, 0.0, 10.0]);
        let edges = notch.edges();
        let nearest = (0..edges.len())
            .min_by(|&a, &b| distance(edges[a].mid, corner).total_cmp(&distance(edges[b].mid, corner)))
            .unwrap();
        let rounded = K.fillet(&notch, &[nearest], 4.0).unwrap().shape;
        let top = place([50.0, 30.0, 20.0]);
        let lid = plate
            .faces()
            .iter()
            .position(|f| near(f.centroid(), top))
            .unwrap();
        let shelled = K.shell(&plate, &[lid], -2.0).unwrap().shape;
        vec![plate, joined, notch, rounded, shelled]
    }

    #[test]
    fn shapes_do_not_depend_on_their_distance_from_the_origin() {
        let near_origin = stages([0.0; 3]);
        for at in [
            [5000.0, -3000.0, 12000.0],
            [-900.0, 0.0, 0.0],
            [123456.5, 0.25, -7.0],
        ] {
            for (a, b) in near_origin.iter().zip(stages(at)) {
                assert_eq!(
                    (a.faces().len(), a.edges().len()),
                    (b.faces().len(), b.edges().len())
                );
                assert!(close(volume(&b), volume(a), 1e-9));
                let home = |p: P3| sub(p, at);
                let ((lo, hi), (lo2, hi2)) = (extent(a), extent(&b));
                assert!(near(lo, home(lo2)) && near(hi, home(hi2)));
                for f in a.faces() {
                    let same = |g: &FaceMesh| distance(f.centroid(), home(g.centroid())) < 1e-5;
                    assert!(b.faces().iter().any(same));
                }
                // 代表点は、中央の 2 線分のどちらになるかが丸めで変わるので、端から端までの範囲で比べる
                let span = |e: &TopoEdge| bounds(e.segments.iter().flatten().copied());
                for e in a.edges() {
                    let (lo, hi) = span(e);
                    let same = |g: &TopoEdge| {
                        let (l, h) = span(g);
                        distance(lo, home(l)) < 1e-5 && distance(hi, home(h)) < 1e-5
                    };
                    assert!(b.edges().iter().any(same));
                }
            }
        }
    }

    #[test]
    fn a_body_growing_away_from_its_first_origin_stays_in_place() {
        let mut body = block([0.0; 3], [1000.0, 100.0, 100.0]);
        for i in 1..8 {
            let i = f64::from(i);
            let next = block([i * 1000.0, 0.0, 0.0], [1000.0, 100.0, 100.0 + 10.0 * i]);
            body = K.boolean(Boolean::Union, &[&body, &next]).unwrap().shape;
        }
        let Raw::Solid(solid) = &body.raw else { panic!() };
        assert!(
            solid.origin() != [0.0; 3],
            "原点が動いていない（テストの意味がない）"
        );
        let (lo, hi) = extent(&body);
        assert!(near(lo, [0.0; 3]) && near(hi, [8000.0, 100.0, 170.0]));
        assert!(close(volume(&body), 1e5 * (800.0 + 280.0), 1e-9));
    }

    /// 原点の近くへ動かすと断られる形は、ワールドの座標でやり直す。以後の演算も続けられる。
    #[test]
    fn slanted_cylinders_far_away_can_be_cut_and_rounded() {
        for at in [[1514.3, -1200.7, 900.1], [123456.7, -65432.1, 2345.6]] {
            let cylinder = |radius, depth| {
                let plane = Plane {
                    origin: at,
                    x_dir: [1.0, 0.0, 0.0],
                    normal: [0.0, 0.6, 0.8],
                };
                let loops = vec![circle("C", [0.0, 0.0], radius)];
                K.extrude(&Profile { plane, loops }, depth).unwrap().shape
            };
            let cut = |a: &Shape, b: &Shape| K.boolean(Boolean::Cut, &[a, b]).unwrap().shape;
            let cup = cut(&cylinder(10.0, 20.0), &cylinder(4.0, 9.0));
            let ring = cut(&cup, &cylinder(2.0, 20.0));
            assert!(close(volume(&cup), PI * (2000.0 - 144.0), 1e-6));
            assert!(close(volume(&ring), PI * (2000.0 - 144.0 - 44.0), 1e-6));
            let reach = |e: &TopoEdge| bounds(e.segments.iter().flatten().copied()).1[0];
            let edges = ring.edges();
            let rim = (0..edges.len()).max_by(|&a, &b| reach(&edges[a]).total_cmp(&reach(&edges[b])));
            let rounded = K.fillet(&ring, &[rim.unwrap()], 0.5).unwrap().shape;
            assert!(volume(&rounded) < volume(&ring));
        }
    }

    #[test]
    fn a_shell_wall_knows_the_face_outside() {
        let plate = extrude(vec![rect("L", [0.0, 0.0], [10.0, 10.0])], 6.0);
        let lid = face(&plate, &END);
        let made = K.shell(&plate.shape, &[lid], -1.0).unwrap();
        assert!(close(volume(&made.shape), 600.0 - 8.0 * 8.0 * 5.0, 1e-9));
        let floor = Origin::Wall(Some(face(&plate, &START)));
        let inside = &made.shape.faces()[face(&made, &floor)];
        assert!(near(inside.centroid(), [5.0, 5.0, 1.0]));
    }
}
