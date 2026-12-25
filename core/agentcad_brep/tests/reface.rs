//! 面を動かす演算: 勾配付きの押し出し・抜き勾配・シェル。体積は、切り口の面積を高さで積分した値と比べる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Region, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::outline;
use agentcad_brep::op::shell::{shell, Origin};
use agentcad_brep::op::taper::taper;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, EdgeId, FaceId};
use common::*;

const HEIGHT: f64 = 10.0;

fn block(outer: Loop, holes: Vec<Loop>) -> Body {
    extrude(&tilted(), &[Region { outer, holes }], 0.0, HEIGHT)
        .unwrap()
        .0
}

/// 押し出した形の、側面と両端の面。
fn side(i: u32) -> FaceId {
    FaceId(i)
}

fn top(body: &Body) -> FaceId {
    FaceId(body.faces().len() as u32 - 1)
}

/// 押し出しの向きに測った高さの、中立面。
fn level(height: f64) -> Frame {
    tilted().moved_to(tilted().point([0.0; 2], height))
}

fn relative(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

/// 半径が r0 から r1 へまっすぐ変わる、高さ h の円すい台。
fn frustum(r0: f64, r1: f64, h: f64) -> f64 {
    PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1)
}

/// 角を半径 r で丸めた、w × h の長方形。
fn rounded([w, h]: P2, r: f64) -> Loop {
    use std::f64::consts::FRAC_PI_2;
    let corners = [[w - r, r], [w - r, h - r], [r, h - r], [r, r]];
    let mut out = vec![];
    for (i, &center) in corners.iter().enumerate() {
        let arc = |k: usize| Segment::Arc {
            center: corners[k % 4],
            radius: r,
            start: FRAC_PI_2 * (k % 4) as f64 - FRAC_PI_2,
            sweep: FRAC_PI_2,
        };
        out.push(Segment::Arc {
            center,
            radius: r,
            start: FRAC_PI_2 * i as f64 - FRAC_PI_2,
            sweep: FRAC_PI_2,
        });
        out.push(Segment::Line {
            start: arc(i).point(1.0),
            end: arc(i + 1).point(0.0),
        });
    }
    out
}

#[test]
fn walls_lean_inwards_and_holes_open_up() {
    let regions = [Region {
        outer: rect([0.0, 0.0], [20.0, 20.0]),
        holes: vec![circle([10.0, 10.0], 3.0, -TAU)],
    }];
    for (length, degrees) in [(HEIGHT, 3.0f64), (-HEIGHT, 3.0), (HEIGHT, -3.0)] {
        let (body, origins) = extrude_tapered(&tilted(), &regions, length, degrees.to_radians()).unwrap();
        let lean = HEIGHT * degrees.to_radians().tan();
        let far = 20.0 - 2.0 * lean;
        let outer = HEIGHT / 3.0 * (400.0 + far * far + 20.0 * far);
        assert_sound(&body, outer - frustum(3.0, 3.0 + lean, HEIGHT));
        // 面の並びは、まっすぐな押し出しと同じ
        let (_, plain) = extrude(&tilted(), &regions, 0.0, HEIGHT).unwrap();
        assert_eq!(origins, plain);
        assert!(matches!(body.faces()[4].surface, Surface::Cone(_)));
    }
}

/// 断面では離れていても、広がるとぶつかる 2 つの角材は、1 つにまとまる。
#[test]
fn walls_that_run_into_each_other_are_united() {
    let bar = |x: f64| solid(rect([x, 0.0], [10.0, 10.0]));
    let angle = -0.1f64;
    let wide = |gap: f64| extrude_tapered(&tilted(), &[bar(0.0), bar(10.0 + gap)], HEIGHT, angle).unwrap();
    let k = angle.tan().abs();
    let one = HEIGHT / 3.0 * (100.0 + (10.0 + 2.0 * k * HEIGHT).powi(2) + 10.0 * (10.0 + 2.0 * k * HEIGHT));
    let (apart, _) = wide(5.0);
    assert_eq!(apart.shells().len(), 2);
    assert_sound(&apart, 2.0 * one);
    let gap = 1.0;
    let (body, origins) = wide(gap);
    assert_eq!(body.shells().len(), 1);
    // 高さ z での重なりは、幅 2kz − gap、奥行き 10 + 2kz
    let from = gap / (2.0 * k);
    let shared = gauss((from, HEIGHT), |z| (2.0 * k * z - gap) * (10.0 + 2.0 * k * z));
    assert_sound(&body, 2.0 * one - shared);
    let ends = |o: &&outline::Origin| matches!(o, outline::Origin::Top { .. });
    assert_eq!(origins.iter().filter(ends).count(), 1);
}

/// 広がった穴が外の壁を突き抜けると、壁に切り欠きができる。
#[test]
fn a_hole_that_breaks_through_the_wall_leaves_a_notch() {
    let regions = [Region {
        outer: rect([0.0, 0.0], [20.0, 20.0]),
        holes: vec![circle([4.0, 10.0], 3.0, -TAU)],
    }];
    let k = 0.1f64;
    let (body, origins) = extrude_tapered(&tilted(), &regions, HEIGHT, k.atan()).unwrap();
    // 縮みが i のとき、壁は x = i、穴は半径 3 + i。壁より外に出た弓形は、引く材料が無い
    let area = |z: f64| {
        let (r, wall) = (3.0 + k * z, 4.0 - k * z);
        let outside = match wall < r {
            true => r * r * (wall / r).acos() - wall * (r * r - wall * wall).sqrt(),
            false => 0.0,
        };
        (20.0 - 2.0 * k * z).powi(2) - PI * r * r + outside
    };
    let steps = 400;
    let part = |i: u32| HEIGHT * f64::from(i) / f64::from(steps);
    let expected: f64 = (0..steps).map(|i| gauss((part(i), part(i + 1)), area)).sum();
    assert!(
        relative(volume(&body), expected) < 1e-8,
        "{} {expected}",
        volume(&body)
    );
    let hole = |o: &&outline::Origin| matches!(o, outline::Origin::Side { outline: 1, .. });
    assert_eq!(origins.iter().filter(hole).count(), 1);
}

#[test]
fn a_tapered_round_corner_becomes_a_cone() {
    let (k, area) = (0.05f64, |i: f64| {
        (20.0 - 2.0 * i) * (12.0 - 2.0 * i) - (4.0 - PI) * (3.0 - i).powi(2)
    });
    let region = [solid(rounded([20.0, 12.0], 3.0))];
    let (body, _) = extrude_tapered(&tilted(), &region, HEIGHT, k.atan()).unwrap();
    assert_sound(&body, gauss((0.0, HEIGHT), |z| area(k * z)));
    // 途中で使い切ると、円すいの頂点から先は角になる
    let k = 0.35f64;
    let (body, _) = extrude_tapered(&tilted(), &region, HEIGHT, k.atan()).unwrap();
    let sharp = |i: f64| (20.0 - 2.0 * i) * (12.0 - 2.0 * i);
    let used_up = 3.0 / k;
    let below = gauss((0.0, used_up), |z| area(k * z));
    assert_sound(&body, below + gauss((used_up, HEIGHT), |z| sharp(k * z)));
}

/// スプラインの壁は、向かい合う点どうしを結んだ面になる。高さ z の切り口は、断面の輪郭を z tanθ だけ縮めた形。
#[test]
fn a_spline_wall_tapers_at_the_same_angle_everywhere() {
    let outline = blob([0.0, 0.0], &[10.0, 11.0, 10.5, 9.5, 10.0, 11.5]);
    let Segment::Spline(chain) = &outline[0] else {
        unreachable!()
    };
    let k = 0.05;
    // 縮めた輪郭の面積は A − L i + π i²（曲がり方の合計は 1 周で 2π）
    let area = |i: f64| chain.area() - chain.length() * i + PI * i * i;
    let (body, _) = extrude_tapered(&tilted(), &[solid(outline.clone())], HEIGHT, f64::atan(k)).unwrap();
    let expected = gauss((0.0, HEIGHT), |z| area(k * z));
    assert!(relative(volume(&body), expected) < 1e-7);
    let wall = &body.faces()[0].surface;
    let up = tilted().z;
    for k in 0..12 {
        let u = f64::from(k) / 2.0;
        let p = body.edges()[0].curve.point(u);
        assert!((dot(wall.normal(p), up) - f64::sin(f64::atan(0.05))).abs() < 1e-6);
    }
}

#[test]
fn chosen_faces_turn_about_the_neutral_plane() {
    let body = block(rect([0.0, 0.0], [20.0, 20.0]), vec![]);
    let angle = 5f64.to_radians();
    let prism = |h: f64| h * h * angle.tan() / 2.0 * 20.0;
    for (height, expected) in [
        (0.0, -prism(10.0)),
        (HEIGHT, prism(10.0)),
        (4.0, prism(4.0) - prism(6.0)),
    ] {
        let (leaned, _) = taper(&body, &[side(0)], &level(height), angle).unwrap();
        assert_sound(&leaned, 4000.0 + expected);
        // 角度は引き抜く向きから測る。もう一度倒しても変わらない
        let (again, _) = taper(&leaned, &[side(0)], &level(height), angle).unwrap();
        assert!(relative(volume(&again), 4000.0 + expected) < 1e-12);
    }
    let cap = taper(&body, &[top(&body)], &level(0.0), angle);
    assert!(matches!(cap, Err(Error::Invalid(_))));
    // 筒の外と内を、真ん中の高さで倒す
    let tube = block(circle([0.0; 2], 10.0, TAU), vec![circle([0.0; 2], 5.0, -TAU)]);
    let (leaned, _) = taper(&tube, &[side(0), side(1)], &level(5.0), angle).unwrap();
    let k = 5.0 * angle.tan();
    let expected = frustum(10.0 + k, 10.0 - k, HEIGHT) - frustum(5.0 - k, 5.0 + k, HEIGHT);
    assert_sound(&leaned, expected);
    // 円すいも倒し直せる
    let (back, _) = taper(&leaned, &[side(0)], &level(5.0), 0.001).unwrap();
    let d = 5.0 * 0.001f64.tan();
    let expected = frustum(10.0 + d, 10.0 - d, HEIGHT) - frustum(5.0 - k, 5.0 + k, HEIGHT);
    assert_sound(&back, expected);
}

#[test]
fn a_shell_leaves_walls_of_even_thickness() {
    let body = block(rect([0.0, 0.0], [20.0, 20.0]), vec![]);
    let open = [top(&body)];
    let (inward, origins) = shell(&body, &open, -2.0).unwrap();
    assert_sound(&inward, 4000.0 - 16.0 * 16.0 * 8.0);
    let kept = |o: &&Origin| matches!(o, Origin::Kept(_));
    assert_eq!(origins.iter().filter(kept).count(), 6);
    assert_eq!(origins.len(), 11);
    let (outward, _) = shell(&body, &open, 2.0).unwrap();
    assert_sound(&outward, 24.0 * 24.0 * 12.0 - 4000.0);
    // 口が無ければ、中が空洞になる
    let (hollow, _) = shell(&body, &[], -2.0).unwrap();
    assert_eq!(hollow.shells().len(), 2);
    assert_sound(&hollow, 4000.0 - 16.0 * 16.0 * 6.0);
    // 隣り合う 2 面・向かい合う 2 面
    let (corner, _) = shell(&body, &[top(&body), side(0)], -2.0).unwrap();
    assert_sound(&corner, 4000.0 - 16.0 * 18.0 * 8.0);
    let (pipe, _) = shell(&body, &[side(0), side(2)], -2.0).unwrap();
    assert_sound(&pipe, 4000.0 - 16.0 * 20.0 * 6.0);
}

/// 厚さより小さい丸みは、内側では角になる。大きい丸みは、厚さだけ小さい丸みになる。
#[test]
fn rounds_thinner_than_the_wall_become_corners() {
    let bevel = 4.0 - PI;
    for r in [1.0, 2.0, 3.0] {
        let body = block(rounded([20.0, 16.0], r), vec![]);
        let inner = 16.0 * 12.0 - bevel * f64::max(r - 2.0, 0.0).powi(2);
        let (made, origins) = shell(&body, &[top(&body)], -2.0).unwrap();
        assert_sound(&made, (320.0 - bevel * r * r) * HEIGHT - inner * (HEIGHT - 2.0));
        assert_eq!(origins.len(), 10 + if r > 2.0 { 9 } else { 5 });
    }
}

/// 厚さに比べて小さい面取りは、内側では消えて角になる。大きければ、短くなって残る。
#[test]
fn chamfers_thinner_than_the_wall_become_corners() {
    // 縦の角を c だけ落とした長方形
    let cut = |[w, h]: P2, c: f64| {
        polygon(&[
            [c, 0.0],
            [w - c, 0.0],
            [w, c],
            [w, h - c],
            [w - c, h],
            [c, h],
            [0.0, h - c],
            [0.0, c],
        ])
    };
    for c in [0.5, 1.0, 2.0, 5.0] {
        let body = block(cut([20.0, 16.0], c), vec![]);
        let (made, _) = shell(&body, &[top(&body)], -2.0).unwrap();
        // 45° の面が 2 進むと、角を落とす幅は 2(2 − √2) だけ減る
        let left = f64::max(c - 2.0 * (2.0 - 2f64.sqrt()), 0.0);
        let core = 16.0 * 12.0 - 2.0 * left * left;
        assert_sound(&made, (320.0 - 2.0 * c * c) * HEIGHT - core * (HEIGHT - 2.0));
    }
    // 上の縁の面取り・全部の辺の面取り。芯は、面取りの無い箱になる
    let body = block(rect([0.0, 0.0], [20.0, 16.0]), vec![]);
    let all: Vec<EdgeId> = (0..body.edges().len() as u32).map(EdgeId).collect();
    let is_top = |e: &EdgeId| {
        let level = |s: f64| tilted().local(body.edges()[e.index()].point(s))[2];
        (level(0.0) - HEIGHT).abs() + (level(1.0) - HEIGHT).abs() < 1e-6
    };
    let rim: Vec<EdgeId> = all.iter().copied().filter(is_top).collect();
    for edges in [rim, all] {
        let (beveled, _) = blend(&body, &edges, 0.8, Kind::Chamfer).unwrap();
        let (made, _) = shell(&beveled, &[], -2.0).unwrap();
        assert_sound(&made, volume(&beveled) - 16.0 * 12.0 * 6.0);
    }
}

/// 立体の角の球も、まわりの丸みといっしょに 1 点になる。
#[test]
fn a_block_rounded_all_over_can_be_hollowed() {
    let body = block(rect([0.0, 0.0], [20.0, 16.0]), vec![]);
    let edges: Vec<EdgeId> = (0..body.edges().len() as u32).map(EdgeId).collect();
    // 丸めた直方体 = 芯 + 面の板 + エッジの 4 分円柱 + 角の球
    let soft = |[a, b, c]: P3, r: f64| {
        let [p, q, s] = [a, b, c].map(|v| v - 2.0 * r);
        p * q * s + 2.0 * r * (p * q + q * s + s * p) + PI * r * r * (p + q + s) + 4.0 / 3.0 * PI * r.powi(3)
    };
    for r in [1.0, 3.0] {
        let (ball, _) = blend(&body, &edges, r, Kind::Round).unwrap();
        for t in [-2.0, 2.0] {
            let (hollow, _) = shell(&ball, &[], t).unwrap();
            let (big, small) = match t < 0.0 {
                true => (
                    soft([20.0, 16.0, 10.0], r),
                    soft([16.0, 12.0, 6.0], f64::max(r - 2.0, 0.0)),
                ),
                false => (soft([24.0, 20.0, 14.0], r + 2.0), soft([20.0, 16.0, 10.0], r)),
            };
            assert_sound(&hollow, big - small);
        }
    }
}

#[test]
fn a_shell_follows_holes_and_curved_walls() {
    // 穴のまわりにも壁が残る
    let body = block(
        rect([0.0, 0.0], [30.0, 20.0]),
        vec![circle([15.0, 10.0], 4.0, -TAU)],
    );
    let (made, _) = shell(&body, &[top(&body)], -2.0).unwrap();
    let ring = PI * 36.0;
    assert_sound(&made, (600.0 - PI * 16.0) * 10.0 - (26.0 * 16.0 - ring) * 8.0);
    // スプラインの壁
    let outline = blob([0.0, 0.0], &[10.0, 11.0, 10.5, 9.5, 10.0, 11.5]);
    let Segment::Spline(chain) = &outline[0] else {
        unreachable!()
    };
    let inner = chain.area() - 2.0 * chain.length() + PI * 4.0;
    let expected = chain.area() * HEIGHT - inner * (HEIGHT - 2.0);
    let body = block(outline.clone(), vec![]);
    let (made, _) = shell(&body, &[top(&body)], -2.0).unwrap();
    assert!(relative(volume(&made), expected) < 1e-7);
}

/// 外へ厚くすると、厚さより小さい穴はふさがる。
#[test]
fn a_hole_smaller_than_the_wall_closes() {
    let body = block(
        rect([0.0, 0.0], [30.0, 20.0]),
        vec![circle([15.0, 10.0], 1.5, -TAU)],
    );
    let (made, _) = shell(&body, &[], 2.0).unwrap();
    assert_sound(&made, 34.0 * 24.0 * 14.0 - (600.0 - PI * 2.25) * HEIGHT);
}

/// 作れない厚さでは、つながりの正しい変な形を返さずに断る。
#[test]
fn walls_that_do_not_fit_are_refused() {
    let refused = |body: &Body, t: f64| {
        let made = shell(body, &[top(body)], t);
        assert!(matches!(made, Err(Error::Unsupported(_))), "{t}: {made:?}");
    };
    let plate = block(rect([0.0, 0.0], [30.0, 20.0]), vec![]);
    refused(&plate, -10.5); // 底が口を突き抜ける
                            // 筒の壁より厚い
    let tube = block(circle([0.0; 2], 10.0, TAU), vec![circle([0.0; 2], 5.0, -TAU)]);
    refused(&tube, -3.0);
}

/// 半径 r の円を、中心から d の所で切った弓形の面積。
fn segment(r: f64, d: f64) -> f64 {
    r * r * (d / r).acos() - d * (r * r - d * d).sqrt()
}

/// 穴のまわりの壁が、外の壁やほかの穴の壁に食い込むと、壁どうしが 1 つにつながる。
#[test]
fn walls_that_run_together_are_joined() {
    let plate = |holes: Vec<Loop>| block(rect([0.0, 0.0], [30.0, 20.0]), holes);
    let hollow = |body: &Body, core: f64| {
        let (made, _) = shell(body, &[top(body)], -2.0).unwrap();
        assert_sound(&made, volume(body) - core * (HEIGHT - 2.0));
    };
    // 外の壁の内側（x = 2）から、穴の壁が 1 だけはみ出す
    let near = plate(vec![circle([7.0, 10.0], 4.0, -TAU)]);
    hollow(&near, 26.0 * 16.0 - PI * 36.0 + segment(6.0, 5.0));
    // 中心が 9 離れた、半径 3 の穴が 2 つ
    let twins = plate(vec![
        circle([10.0, 10.0], 3.0, -TAU),
        circle([19.0, 10.0], 3.0, -TAU),
    ]);
    hollow(&twins, 26.0 * 16.0 - 2.0 * PI * 25.0 + 2.0 * segment(5.0, 4.5));
}

/// 下から開けた穴がボスの中まで届いていても、穴のまわりには壁が残る。
#[test]
fn a_hole_reaching_into_a_boss_keeps_its_wall() {
    let up = |z: f64| tilted().moved_to(tilted().point([0.0; 2], z));
    let post = |r: f64, z: f64, h: f64| {
        let round = solid(circle([10.0, 10.0], r, TAU));
        extrude(&up(z), &[round], 0.0, h).unwrap().0
    };
    let plate = block(rect([0.0, 0.0], [40.0, 20.0]), vec![]);
    // ボス（半径 7、高さ 12）の中へ、下から半径 2・深さ 16 の穴。もう 1 つの穴は、外の壁に食い込ませる
    let (body, _) = boolean(Operation::Union, &[&plate, &post(7.0, HEIGHT, 12.0)]).unwrap();
    let side = solid(circle([34.0, 10.0], 3.0, TAU));
    let (side, _) = extrude(&tilted(), &[side], 0.0, HEIGHT).unwrap();
    let (body, _) = boolean(Operation::Cut, &[&body, &post(2.0, 0.0, 16.0), &side]).unwrap();
    let (made, _) = shell(&body, &[], -2.0).unwrap();
    // 芯 = 板の芯 + ボスの芯 − 穴のまわり
    let plate = 36.0 * 16.0 * 6.0 - (PI * 25.0 - segment(5.0, 4.0)) * 6.0;
    let core = plate + PI * 25.0 * 12.0 - PI * 16.0 * 16.0;
    assert_sound(&made, volume(&body) - core);
}

/// 上の縁を丸めた箱の、丸みに囲まれた面を取り除く。口の壁は、面にまっすぐ下りる。
#[test]
fn a_face_among_rounds_can_be_opened() {
    // 上の縁を r で丸めた箱。高さごとの切り口を積分したもの
    let soft = |[w, h, height]: P3, r: f64| {
        let (first, second) = (1.0 - PI / 4.0, 5.0 / 3.0 - PI / 2.0);
        w * h * height - 2.0 * (w + h) * r * r * first + 4.0 * r.powi(3) * second
    };
    let size = [30.0, 20.0, HEIGHT];
    let body = block(rect([0.0, 0.0], [30.0, 20.0]), vec![]);
    let is_top = |e: &EdgeId| {
        let level = |s: f64| tilted().local(body.edges()[e.index()].point(s))[2];
        (level(0.0) - HEIGHT).abs() + (level(1.0) - HEIGHT).abs() < 1e-6
    };
    let rim: Vec<EdgeId> = (0..body.edges().len() as u32)
        .map(EdgeId)
        .filter(is_top)
        .collect();
    let (body, from) = blend(&body, &rim, 3.0, Kind::Round).unwrap();
    let lid = from.iter().position(|f| *f == Some(FaceId(5))).unwrap();
    let mouth = 24.0 * 14.0 * 2.0;
    let (inward, _) = shell(&body, &[FaceId(lid as u32)], -2.0).unwrap();
    assert_sound(&inward, soft(size, 3.0) - soft([26.0, 16.0, 6.0], 1.0) - mouth);
    let (outward, _) = shell(&body, &[FaceId(lid as u32)], 2.0).unwrap();
    assert_sound(&outward, soft([34.0, 24.0, 14.0], 5.0) - soft(size, 3.0) - mouth);
}

/// 穴をでたらめに置いた板のシェル。穴のまわりの壁が、外の壁やほかの穴の壁とどうつながっても、必ず作れて体積が合う。
#[test]
fn random_holes_are_always_hollowed() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(150, |s| s.parse().unwrap());
    let (w, h, t) = (30.0, 20.0, 1.5);
    let mut joined = 0;
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let mut holes: Vec<(P2, f64)> = vec![];
        for _ in 0..12 {
            let r = dice.roll(0.5, 3.5);
            let c = [dice.roll(r + 0.1, w - r - 0.1), dice.roll(r + 0.1, h - r - 0.1)];
            if holes.len() < 5 && holes.iter().all(|&(d, s)| distance2(c, d) > r + s + 0.1) {
                holes.push((c, r));
            }
        }
        let is_joined = |&(c, r): &(P2, f64)| {
            let near = |&(d, s): &(P2, f64)| c != d && distance2(c, d) < r + s + 2.0 * t;
            let edge = c[0].min(w - c[0]).min(c[1]).min(h - c[1]);
            edge < r + 2.0 * t || holes.iter().any(near)
        };
        joined += u32::from(holes.iter().any(is_joined));
        let body = block(
            rect([0.0, 0.0], [w, h]),
            holes.iter().map(|&(c, r)| circle(c, r, -TAU)).collect(),
        );
        let made = shell(&body, &[top(&body)], -t);
        // ほとんど接する壁どうしは、交わるかどうかが許容誤差の中で決まらない。このときだけは断ってよい
        let is_grazing = |&(c, r): &(P2, f64)| {
            let grazes = |gap: f64| gap.abs() < 2e-5;
            let walls = [c[0], w - c[0], c[1], h - c[1]];
            let other = |&(d, s): &(P2, f64)| c != d && grazes(distance2(c, d) - r - s - 2.0 * t);
            walls.iter().any(|v| grazes(v - r - 2.0 * t)) || holes.iter().any(other)
        };
        if holes.iter().any(is_grazing) && matches!(made, Err(Error::Unsupported(_))) {
            continue;
        }
        let (made, _) = made.unwrap_or_else(|e| panic!("種 {seed}: {e}\n{holes:?}"));
        // 芯の切り口: 縦の線の上で、どの穴のまわりにも入らない長さを足す
        let free = |x: f64| {
            let blocks = holes.iter().filter(|(c, r)| (x - c[0]).abs() < r + t);
            let mut blocks: Vec<(f64, f64)> = blocks
                .map(|(c, r)| {
                    let half = ((r + t).powi(2) - (x - c[0]).powi(2)).sqrt();
                    ((c[1] - half).clamp(t, h - t), (c[1] + half).clamp(t, h - t))
                })
                .collect();
            blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut from, mut open) = (t, 0.0);
            for (lo, hi) in blocks {
                open += f64::max(lo - from, 0.0);
                from = from.max(hi);
            }
            open + (h - t - from)
        };
        let steps = 20_000;
        let step = (w - 2.0 * t) / f64::from(steps);
        let core: f64 = (0..steps)
            .map(|k| free(t + (f64::from(k) + 0.5) * step))
            .sum::<f64>()
            * step;
        let expected = volume(&body) - core * (HEIGHT - t);
        assert!(
            relative(volume(&made), expected) < 1e-5,
            "種 {seed}: {} {expected}\n{holes:?}",
            volume(&made)
        );
        assert_watertight(&mesh(&made, 0.05).unwrap());
    }
    assert!(joined > seeds as u32 / 2, "{joined}");
}

/// でたらめな凸多角形の柱のシェル。芯の切り口は、辺を厚さだけ内側へ動かした半平面の共通部分で、短い辺は消える。
/// 芯が残れば必ず作れ、残らなければ必ず断る。
#[test]
fn random_convex_posts_are_hollowed_exactly_when_a_core_is_left() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(400, |s| s.parse().unwrap());
    let (mut spent, mut refused, mut wrong) = (0, 0, vec![]);
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let n = dice.roll(3.0, 9.99) as usize;
        let mut angles: Vec<f64> = (0..n).map(|_| dice.roll(0.0, TAU)).collect();
        angles.sort_by(f64::total_cmp);
        let (a, b) = (dice.roll(4.0, 12.0), dice.roll(4.0, 12.0));
        let corners: Vec<P2> = angles.iter().map(|t| [a * t.cos(), b * t.sin()]).collect();
        let sides: Vec<[P2; 2]> = (0..n).map(|k| [corners[k], corners[(k + 1) % n]]).collect();
        if sides.iter().any(|[p, q]| distance2(*p, *q) < 1e-2) {
            continue;
        }
        let t = dice.roll(0.2, 3.0);
        // 半平面で順に切る
        let mut core = vec![[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]];
        for [p, q] in &sides {
            let d = sub2(*q, *p).map(|v| v / distance2(*p, *q));
            let depth = |x: P2| cross2(d, sub2(x, *p)) - t;
            let next = |k: usize| core[(k + 1) % core.len()];
            let cut = |(k, &x): (usize, &P2)| {
                let (from, to) = (depth(x), depth(next(k)));
                let kept = (from >= 0.0).then_some(x);
                let crossing =
                    ((from >= 0.0) != (to >= 0.0)).then(|| along2(x, sub2(next(k), x), from / (from - to)));
                kept.into_iter().chain(crossing)
            };
            core = core.iter().enumerate().flat_map(cut).collect();
            if core.is_empty() {
                break;
            }
        }
        let area = (0..core.len())
            .map(|k| cross2(core[k], core[(k + 1) % core.len()]) / 2.0)
            .sum::<f64>();
        let body = block(polygon(&corners), vec![]);
        match (shell(&body, &[top(&body)], -t), area > 0.0) {
            (Ok((made, _)), true) => {
                let expected = volume(&body) - area * (HEIGHT - t);
                if relative(volume(&made), expected) > 1e-9 {
                    wrong.push(format!("種 {seed}: {} != {expected}", volume(&made)));
                }
                spent += u32::from(core.len() < n);
            }
            (Err(Error::Unsupported(_)), false) => refused += 1,
            (made, _) => wrong.push(format!("種 {seed}: 芯 {area}: {:?}", made.map(|m| volume(&m.0)))),
        }
    }
    println!("辺が消えた {spent}・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    assert!(spent > 20 && refused > 20, "どちらも十分に試す");
}
