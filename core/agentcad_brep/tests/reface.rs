//! 面を動かす演算: 勾配付きの押し出し・抜き勾配・シェル。体積は、切り口の面積を高さで積分した値と比べる。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Region, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::outline;
use agentcad_brep::op::shell::{shell, Origin};
use agentcad_brep::op::taper::taper;
use agentcad_brep::query::mass::volume;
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
    // 丸みを使い切ると、角の作り方が変わる。まだできない
    let too_much = extrude_tapered(&tilted(), &region, HEIGHT, 0.35f64.atan());
    assert!(matches!(too_much, Err(Error::Unsupported(_))), "{too_much:?}");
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
        let leaned = taper(&body, &[side(0)], &level(height), angle).unwrap();
        assert_sound(&leaned, 4000.0 + expected);
        // 角度は引き抜く向きから測る。もう一度倒しても変わらない
        let again = taper(&leaned, &[side(0)], &level(height), angle).unwrap();
        assert!(relative(volume(&again), 4000.0 + expected) < 1e-12);
    }
    let cap = taper(&body, &[top(&body)], &level(0.0), angle);
    assert!(matches!(cap, Err(Error::Invalid(_))));
    // 筒の外と内を、真ん中の高さで倒す
    let tube = block(circle([0.0; 2], 10.0, TAU), vec![circle([0.0; 2], 5.0, -TAU)]);
    let leaned = taper(&tube, &[side(0), side(1)], &level(5.0), angle).unwrap();
    let k = 5.0 * angle.tan();
    let expected = frustum(10.0 + k, 10.0 - k, HEIGHT) - frustum(5.0 - k, 5.0 + k, HEIGHT);
    assert_sound(&leaned, expected);
    // 円すいも倒し直せる
    let back = taper(&leaned, &[side(0)], &level(5.0), 0.001).unwrap();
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
    // 穴のまわりの壁が、外の壁に食い込む
    let near = block(
        rect([0.0, 0.0], [30.0, 20.0]),
        vec![circle([7.0, 10.0], 4.0, -TAU)],
    );
    refused(&near, -2.0);
    // 2 つの穴のまわりの壁どうしがぶつかる
    let holes = vec![circle([10.0, 10.0], 3.0, -TAU), circle([19.0, 10.0], 3.0, -TAU)];
    let twins = block(rect([0.0, 0.0], [30.0, 20.0]), holes);
    refused(&twins, -2.0);
    assert!(shell(&twins, &[top(&twins)], -1.0).is_ok());
}
