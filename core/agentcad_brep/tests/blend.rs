//! フィレットと面取り。体積は、断面積を高さで積分した値と比べる。

mod common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{area, Loop, Region, Segment};
use agentcad_brep::geom::Chain;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::query::{mass::volume, mesh::mesh};
use agentcad_brep::topo::{Body, EdgeId};
use common::*;

const HEIGHT: f64 = 5.0;

fn block(outer: Loop, holes: Vec<Loop>) -> Body {
    extrude(&tilted(), &[Region { outer, holes }], 0.0, HEIGHT)
        .unwrap()
        .0
}

/// 押し出しの向きに測った高さで選んだエッジ。
fn edges_at(body: &Body, wanted: impl Fn([f64; 3]) -> bool) -> Vec<EdgeId> {
    let level = |i: usize| {
        let e = &body.edges()[i];
        [0.0, 0.5, 1.0].map(|s| tilted().local(e.point(s))[2])
    };
    let all = 0..body.edges().len();
    all.filter(|&i| wanted(level(i)))
        .map(|i| EdgeId(i as u32))
        .collect()
}

fn is_top(z: [f64; 3]) -> bool {
    z.iter().all(|z| (z - HEIGHT).abs() < 1e-6)
}

/// 輪郭を i だけ内側へ縮めた面積の係数 [i⁰, i¹, i²]。角は折れたまま、弧は半径だけが変わる。
fn shrinking(outline: &Loop) -> [f64; 3] {
    let ends = |s: &Segment| -> ([P2; 2], f64, f64) {
        match s {
            Segment::Line { start, end } => {
                let d = unit2(sub2(*end, *start));
                ([d, d], distance2(*start, *end), 0.0)
            }
            Segment::Arc {
                radius, start, sweep, ..
            } => {
                let along = |a: f64| [-a.sin() * sweep.signum(), a.cos() * sweep.signum()];
                (
                    [along(*start), along(start + sweep)],
                    radius * sweep.abs(),
                    *sweep,
                )
            }
            Segment::Spline(c) => {
                let turning = gauss_all(c, |x| c.curvature(x) * norm2(c.velocity(x)));
                ([c.tangent(0.0), c.tangent(c.span())], c.length(), turning)
            }
        }
    };
    let n = outline.len();
    let (mut round, mut turn) = (0.0, 0.0);
    for i in 0..n {
        let ([_, out], length, sweep) = ends(&outline[i]);
        let ([into, _], ..) = ends(&outline[(i + 1) % n]);
        round += length;
        turn += sweep / 2.0 + (cross2(out, into).atan2(dot2(out, into)) / 2.0).tan();
    }
    [area(outline), -round, turn]
}

/// ベジェごとに足した積分。
fn gauss_all(c: &Chain, f: impl Fn(f64) -> f64) -> f64 {
    let part = |w: &[f64]| {
        (0..8)
            .map(|k| {
                let at = |k: i32| w[0] + (w[1] - w[0]) * f64::from(k) / 8.0;
                gauss((at(k), at(k + 1)), &f)
            })
            .sum::<f64>()
    };
    c.starts().windows(2).map(part).sum()
}

fn unit2(a: P2) -> P2 {
    [a[0] / norm2(a), a[1] / norm2(a)]
}

/// 上の縁を全部丸めた（削った）柱の体積。
fn expected(loops: &[Loop], size: f64, kind: Kind) -> f64 {
    let k = loops
        .iter()
        .map(shrinking)
        .fold([0.0; 3], |a, b| [0, 1, 2].map(|i| a[i] + b[i]));
    // ∫i dz と ∫i² dz（i は、上から z 下がった所での縮み）
    let [first, second] = match kind {
        Kind::Round => [1.0 - PI / 4.0, 5.0 / 3.0 - FRAC_PI_2],
        Kind::Chamfer => [0.5, 1.0 / 3.0],
    };
    k[0] * HEIGHT + k[1] * size * size * first + k[2] * size.powi(3) * second
}

/// 角丸の長方形。
fn rounded([w, h]: P2, r: f64) -> Loop {
    let mut out = vec![];
    let corners = [[w - r, r], [w - r, h - r], [r, h - r], [r, r]];
    for (k, center) in corners.into_iter().enumerate() {
        let start = FRAC_PI_2 * (k as f64 - 1.0);
        let next = corners[(k + 1) % 4];
        let at = |c: P2| along2(c, [(start + FRAC_PI_2).cos(), (start + FRAC_PI_2).sin()], r);
        out.push(Segment::Arc {
            center,
            radius: r,
            start,
            sweep: FRAC_PI_2,
        });
        out.push(Segment::Line {
            start: at(center),
            end: at(next),
        });
    }
    out
}

fn outlines() -> Vec<(&'static str, Vec<Loop>)> {
    let el = polygon(&[
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [4.0, 4.0],
        [4.0, 9.0],
        [0.0, 9.0],
    ]);
    let skew = polygon(&[[0.0, 0.0], [12.0, 1.0], [9.0, 8.0], [2.0, 6.0]]);
    vec![
        ("箱", vec![rect([0.0, 0.0], [10.0, 6.0])]),
        (
            "穴のある箱",
            vec![rect([0.0, 0.0], [10.0, 9.0]), circle([5.0, 4.5], 1.5, -TAU)],
        ),
        ("丸棒", vec![circle([0.0, 0.0], 4.0, TAU)]),
        ("へこんだ角", vec![el]),
        ("斜めの四角", vec![skew]),
        ("角丸", vec![rounded([12.0, 8.0], 2.0)]),
        (
            "スプラインの輪",
            vec![blob([0.0; 2], &[7.0, 6.0, 6.5, 5.0, 6.0, 6.6, 5.5])],
        ),
    ]
}

#[test]
fn the_rim_of_a_post_is_blended() {
    for (name, loops) in outlines() {
        let body = block(loops[0].clone(), loops[1..].to_vec());
        for (kind, size) in [(Kind::Round, 0.7), (Kind::Chamfer, 0.7), (Kind::Round, 1.3)] {
            let made = blend(&body, &edges_at(&body, is_top), size, kind);
            let (out, from) = made.unwrap_or_else(|e| panic!("{name} {kind:?} {size}: {e}"));
            println!("{name} {kind:?} {size}");
            assert_sound(&out, expected(&loops, size, kind));
            assert_eq!(from.iter().flatten().count(), body.faces().len(), "{name}");
        }
    }
}

/// 輪郭の角の丸みと同じ半径で丸めると、角は球になり、上の面の弧は 1 点に縮む。
#[test]
fn a_blend_as_large_as_the_corner_is_a_ball() {
    let outline = vec![rounded([12.0, 8.0], 1.5)];
    let body = block(outline[0].clone(), vec![]);
    for kind in [Kind::Round, Kind::Chamfer] {
        let (out, _) = blend(&body, &edges_at(&body, is_top), 1.5, kind).unwrap();
        assert_sound(&out, expected(&outline, 1.5, kind));
    }
}

/// スプラインと直線が、出っ張った角・へこんだ角で出会う輪郭。縮めた輪郭の面積は、細かい折れ線を縮めて確かめる代わりに、
/// 丸みと面取りの間の決まった関係で見る: 削る量は size² にほぼ比例し、比は (1 − π/4) : 1/2 になる。
#[test]
fn a_spline_meets_lines_at_corners() {
    let shapes = [
        arch(
            &[[8.0, 0.0], [7.0, 5.0], [3.0, 7.0], [0.0, 4.0]],
            &[[-3.0, 4.0], [-3.0, 0.0]],
        ),
        arch(
            &[[8.0, 0.0], [9.0, 4.0], [5.0, 8.0], [1.0, 6.0], [0.0, 3.0]],
            &[[-4.0, 3.0], [-4.0, 0.0]],
        ),
    ];
    for outline in shapes {
        let body = block(outline, vec![]);
        let cut = |kind, size| {
            let (out, _) = blend(&body, &edges_at(&body, is_top), size, kind).unwrap();
            assert_sound(&out, volume(&out));
            (volume(&body) - volume(&out)) / (size * size)
        };
        let (fine, round) = (cut(Kind::Round, 0.02), cut(Kind::Round, 0.7));
        assert!((round / fine - 1.0).abs() < 0.1, "{round} {fine}");
        let share = cut(Kind::Chamfer, 0.02) / fine;
        assert!((share - 0.5 / (1.0 - PI / 4.0)).abs() < 5e-3, "{share}");
    }
}

/// 高さと同じ半径で丸めると、側面は消えて、帯が下の面に直接つながる。
#[test]
fn a_blend_as_tall_as_the_wall_uses_it_up() {
    for (name, loops) in [
        ("丸棒", vec![circle([0.0, 0.0], 8.0, TAU)]),
        ("箱", vec![rect([0.0, 0.0], [20.0, 16.0])]),
        ("角丸", vec![rounded([20.0, 18.0], 6.0)]),
    ] {
        let body = block(loops[0].clone(), vec![]);
        for kind in [Kind::Round, Kind::Chamfer] {
            let (out, from) = blend(&body, &edges_at(&body, is_top), HEIGHT, kind).unwrap();
            assert_sound(&out, expected(&loops, HEIGHT, kind));
            // 残るのは、上と下の面だけ
            assert_eq!(from.iter().flatten().count(), 2, "{name}");
        }
    }
}

/// 角の丸み（半径 1）より大きく、1 本のエッジだけを丸めると、触れる線は角の弧を追い越して、その先の辺に届く。
#[test]
fn a_contact_line_may_overrun_a_short_edge() {
    let (width, r, size) = (12.0, 1.0, 1.8);
    let body = block(rounded([width, 8.0], r), vec![]);
    let front = |i: &EdgeId| {
        let e = &body.edges()[i.index()];
        [0.0, 1.0]
            .iter()
            .all(|&s| tilted().local(e.point(s))[1].abs() < 1e-6)
    };
    let edge: Vec<EdgeId> = edges_at(&body, is_top).into_iter().filter(front).collect();
    assert_eq!(edge.len(), 1);
    let (out, _) = blend(&body, &edge, size, Kind::Round).unwrap();
    // 手前から y の所で、削る深さ × 幅を足す
    let depth = |y: f64| size - (size * size - (size - y) * (size - y)).sqrt();
    let wide = |y: f64| {
        width
            - 2.0
                * if y < r {
                    r - (r * r - (r - y) * (r - y)).sqrt()
                } else {
                    0.0
                }
    };
    // 端で傾きが無限大になるので、y = s² と置く
    let cut = |(from, to): (f64, f64)| {
        let step = |k: i32| from.sqrt() + (to.sqrt() - from.sqrt()) * f64::from(k) / 40.0;
        let slice = |s: f64| depth(s * s) * wide(s * s) * 2.0 * s;
        (0..40).map(|k| gauss((step(k), step(k + 1)), slice)).sum::<f64>()
    };
    assert_sound(&out, volume(&body) - cut((0.0, r)) - cut((r, size)));
}

/// 直角でない壁に囲まれた面の縁では、隣り合う丸みの触れる高さがそろわない。
#[test]
fn neighbours_may_touch_at_different_heights() {
    let skew = polygon(&[[0.0, 0.0], [12.0, 0.0], [9.0, 8.0], [2.0, 8.0]]);
    let body = block(skew, vec![]);
    // 手前の側面のまわりの 4 本
    let front: Vec<EdgeId> = (0..body.edges().len())
        .filter(|&i| {
            [0.0, 1.0]
                .iter()
                .all(|&s| tilted().local(body.edges()[i].point(s))[1].abs() < 1e-6)
        })
        .map(|i| EdgeId(i as u32))
        .collect();
    assert_eq!(front.len(), 4);
    let (out, _) = blend(&body, &front, 1.0, Kind::Round).unwrap();
    assert_sound(&out, volume(&out));
    assert!(volume(&out) < volume(&body));
}

/// 弧と直線が角を作って出会う所では、縮めた輪郭の面積が 2 次式にならないので、数値で積分する。
#[test]
fn an_arc_meets_a_line_at_an_angle() {
    let half = vec![
        Segment::Arc {
            center: [0.0, 0.0],
            radius: 6.0,
            start: 0.0,
            sweep: PI,
        },
        Segment::Line {
            start: [-6.0, 0.0],
            end: [6.0, 0.0],
        },
    ];
    let body = block(half, vec![]);
    for (kind, size) in [(Kind::Round, 0.7), (Kind::Chamfer, 0.7), (Kind::Round, 1.3)] {
        let (out, _) = blend(&body, &edges_at(&body, is_top), size, kind).unwrap();
        let area = |i: f64| {
            let r = 6.0 - i;
            r * r * (i / r).acos() - i * (r * r - i * i).sqrt()
        };
        // 丸みの角度 a で積分する（縮みは size(1 − cos a)、高さは size·sin a）
        let steps = (0..40).map(|k| f64::from(k) / 40.0);
        let slice = |s: f64| match kind {
            Kind::Round => {
                let a = s * FRAC_PI_2;
                area(size * (1.0 - a.cos())) * size * a.cos() * FRAC_PI_2
            }
            Kind::Chamfer => area(size * s) * size,
        };
        let top: f64 = steps.map(|s| gauss((s, s + 1.0 / 40.0), slice)).sum();
        assert_sound(&out, area(0.0) * (HEIGHT - size) + top);
    }
}

/// 全部の辺を丸めた箱: 縮めた箱から r 以内の点の集まり。
#[test]
fn a_box_is_rounded_all_over() {
    let body = block(rect([0.0, 0.0], [10.0, 6.0]), vec![]);
    let r = 0.8;
    let (out, _) = blend(&body, &edges_at(&body, |_| true), r, Kind::Round).unwrap();
    let [a, b, c] = [10.0, 6.0, HEIGHT].map(|v| v - 2.0 * r);
    let faces = 2.0 * r * (a * b + b * c + c * a);
    let volume = a * b * c + faces + PI * r * r * (a + b + c) + 4.0 / 3.0 * PI * r.powi(3);
    assert_sound(&out, volume);
    assert_eq!(out.faces().len(), 6 + 12 + 8);
}

/// 角が 1 つへこんだ輪郭。へこみは (4, 4)。
const EL: [P2; 6] = [
    [0.0, 0.0],
    [10.0, 0.0],
    [10.0, 4.0],
    [4.0, 4.0],
    [4.0, 9.0],
    [0.0, 9.0],
];

/// 面取りの面どうしは、角で 1 点に集まる。エッジごとの三角柱の重なりは、角の形ごとに式で求まる。
#[test]
fn chamfers_meet_in_a_point_at_a_corner() {
    let d = 0.8;
    // 出っ張りだけの角では、3 本の三角柱（d³/2 ずつ）の和が 3/4 d³ になる
    let body = block(rect([0.0, 0.0], [10.0, 6.0]), vec![]);
    let (out, _) = blend(&body, &edges_at(&body, |_| true), d, Kind::Chamfer).unwrap();
    let edges = 4.0 * (10.0 + 6.0 + HEIGHT);
    let cut = edges * d * d / 2.0 - 8.0 * 0.75 * d.powi(3);
    assert_sound(&out, 300.0 - cut);
    assert_eq!(out.faces().len(), 6 + 12);

    // へこんだ角では、上の縁の面取りが、角に付いた材料と、角の先の四角も削る（1/2 + 1/12 + 1/3）
    let body = block(polygon(&EL), vec![]);
    let (out, _) = blend(&body, &edges_at(&body, |_| true), d, Kind::Chamfer).unwrap();
    let edges = 2.0 * 38.0 + (5.0 - 1.0) * HEIGHT;
    let cut = edges * d * d / 2.0 - 10.0 * 0.75 * d.powi(3) + 2.0 * 11.0 / 12.0 * d.powi(3);
    assert_sound(&out, 60.0 * HEIGHT - cut);
    assert_eq!(out.faces().len(), 8 + 18);
}

/// へこんだ縦のエッジと、出っ張った上の縁を一緒に丸めると、角を丸めた輪郭の縁を丸めた形になる。
#[test]
fn an_inner_corner_is_blended_together_with_the_rim() {
    let r = 0.8;
    let mut outline = polygon(&EL);
    let (before, after) = ([4.0 + r, 4.0], [4.0, 4.0 + r]);
    outline[2] = Segment::Line {
        start: EL[2],
        end: before,
    };
    outline[3] = Segment::Line {
        start: after,
        end: EL[4],
    };
    let arc = Segment::Arc {
        center: [4.0 + r, 4.0 + r],
        radius: r,
        start: -FRAC_PI_2,
        sweep: -FRAC_PI_2,
    };
    outline.insert(3, arc);
    let body = block(polygon(&EL), vec![]);
    let inner = tilted().point([4.0, 4.0], HEIGHT / 2.0);
    let mut picked = edges_at(&body, is_top);
    picked.extend(edges_at(&body, |z| (z[0] - z[2]).abs() > 1.0));
    picked.retain(|e| {
        let p = body.edges()[e.index()].point(0.5);
        is_top([tilted().local(p)[2]; 3]) || distance(p, inner) < 1e-6
    });
    assert_eq!(picked.len(), 7);
    let (out, from) = blend(&body, &picked, r, Kind::Round).unwrap();
    assert_sound(&out, expected(&[outline], r, Kind::Round));
    assert_eq!(from.iter().flatten().count(), body.faces().len());

    // 全部のエッジ。角は 12 か所、どれも 1 枚の面になる
    let (out, _) = blend(&body, &edges_at(&body, |_| true), r, Kind::Round).unwrap();
    assert_sound(&out, volume(&out));
    assert_eq!(out.faces().len(), 8 + 18 + 12);
}

/// 段が重なる形では、丸める順番が 3 段になる。
#[test]
fn a_blend_may_take_three_passes() {
    let base = block(rect([0.0, 0.0], [12.0, 9.0]), vec![]);
    let above = tilted().moved_to(tilted().point([0.0, 0.0], HEIGHT));
    let step = Region {
        outer: rect([0.0, 0.0], [6.0, 4.0]),
        holes: vec![],
    };
    let (step, _) = extrude(&above, &[step], 0.0, 3.0).unwrap();
    let (body, _) = boolean(Operation::Union, &[&base, &step]).unwrap();
    let all: Vec<EdgeId> = (0..body.edges().len()).map(|i| EdgeId(i as u32)).collect();
    let (out, from) = blend(&body, &all, 0.6, Kind::Round).unwrap();
    assert_sound(&out, volume(&out));
    assert_eq!(from.iter().flatten().count(), body.faces().len());
    let corners = body.vertices().len();
    assert_eq!(
        out.faces().len(),
        body.faces().len() + body.edges().len() + corners
    );
}

/// 1 本だけの丸みは、両端の面で切れる。
#[test]
fn a_single_edge_runs_out_at_its_ends() {
    let body = block(rect([0.0, 0.0], [10.0, 6.0]), vec![]);
    let upright = edges_at(&body, |z| (z[0] - z[2]).abs() > 1.0);
    let volume = 10.0 * 6.0 * HEIGHT;
    for (kind, gone) in [(Kind::Round, 1.0 - PI / 4.0), (Kind::Chamfer, 0.5)] {
        let (one, _) = blend(&body, &upright[..1], 1.5, kind).unwrap();
        assert_sound(&one, volume - gone * 1.5 * 1.5 * HEIGHT);
        let (all, _) = blend(&body, &upright, 1.5, kind).unwrap();
        assert_sound(&all, volume - 4.0 * gone * 1.5 * 1.5 * HEIGHT);
        // 丸めたあとの縁も、続けて丸められる
        let (again, _) = blend(&all, &edges_at(&all, is_top), 0.5, kind).unwrap();
        assert!(again.faces().len() > all.faces().len());
    }
}

/// へこんだ角には、材料が付く。
#[test]
fn an_inner_corner_is_filled() {
    let el = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [4.0, 4.0],
        [4.0, 9.0],
        [0.0, 9.0],
    ];
    let body = block(polygon(&el), vec![]);
    let inner = tilted().point([4.0, 4.0], HEIGHT / 2.0);
    let edge = (0..body.edges().len()).find(|&i| distance(body.edges()[i].point(0.5), inner) < 1e-6);
    let (out, _) = blend(&body, &[EdgeId(edge.unwrap() as u32)], 1.0, Kind::Round).unwrap();
    assert_sound(&out, (60.0 + 1.0 - PI / 4.0) * HEIGHT);
}

#[test]
fn what_does_not_fit_is_refused() {
    let plate = block(rect([0.0, 0.0], [10.0, 6.0]), vec![circle([5.0, 1.6], 1.0, -TAU)]);
    let refused = |body: &Body, size: f64| {
        let made = blend(body, &edges_at(body, is_top), size, Kind::Round);
        assert!(matches!(made, Err(Error::Unsupported(_))), "{size}");
    };
    // 縁の丸みと、穴の丸みがぶつかる
    refused(&plate, 0.5);
    refused(&block(rect([0.0, 0.0], [10.0, 6.0]), vec![]), 3.5);
    refused(&block(circle([0.0, 0.0], 2.0, TAU), vec![]), 2.5);
}

/// 丸い穴の上で `height(穴の中の点)` を積分する。中心からの向きと離れに分けたシンプソンの公式。
fn over_disk(center: P2, r: f64, height: impl Fn(P2) -> f64) -> f64 {
    const N: usize = 240;
    let weight = |k: usize| match k {
        0 | N => 1.0,
        k if k % 2 == 1 => 4.0,
        _ => 2.0,
    };
    let mut sum = 0.0;
    for i in 0..N {
        let (sin, cos) = (TAU * i as f64 / N as f64).sin_cos();
        for k in 0..=N {
            let s = r * k as f64 / N as f64;
            sum += weight(k) * s * height(along2(center, [cos, sin], s));
        }
    }
    sum * (TAU / N as f64) * (r / N as f64) / 3.0
}

/// 縁から y だけ入った所で、丸み・面取りが下げる深さ。
fn drop(y: f64, size: f64, kind: Kind) -> f64 {
    let left = (size - y).max(0.0);
    match kind {
        Kind::Chamfer => left,
        Kind::Round => size - (size * size - left * left).max(0.0).sqrt(),
    }
}

/// 縁のそばの穴に、丸みが届く。板を丸めてから穴をあけた形と同じで、浅い穴は消えることもある。
#[test]
fn a_blend_runs_into_holes() {
    let [w, h] = [10.0, 6.0];
    let outer = rect([0.0, 0.0], [w, h]);
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(120, |s| s.parse().unwrap());
    let (mut reached, mut wrong) = (0, vec![]);
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let (size, r) = (dice.roll(0.3, 1.8), dice.roll(0.1, 1.2));
        let kind = [Kind::Round, Kind::Chamfer][seed as usize % 2];
        let gap = r + 0.02;
        let center = [dice.roll(gap, w - gap), dice.roll(gap, 0.6 * h)];
        let depth = [HEIGHT, dice.roll(0.1, 2.0)][usize::from(dice.roll(0.0, 1.0) > 0.5)];
        let plate = block(outer.clone(), vec![]);
        let tool = Region {
            outer: circle(center, r, TAU),
            holes: vec![],
        };
        let tool = extrude(&tilted(), &[tool], HEIGHT - depth, HEIGHT).unwrap().0;
        let body = boolean(Operation::Cut, &[&plate, &tool]).unwrap().0;
        let is_straight = |e: &EdgeId| body.edge(*e).ends[0] != body.edge(*e).ends[1];
        let rim: Vec<EdgeId> = edges_at(&body, is_top).into_iter().filter(is_straight).collect();
        assert_eq!(rim.len(), 4);
        let about = format!("種 {seed} {kind:?} {size} 穴 {center:?} {r} 深さ {depth}");
        let made = match blend(&body, &rim, size, kind) {
            Ok((made, _)) => made,
            Err(e) => {
                wrong.push(format!("{about}: {e}"));
                continue;
            }
        };
        // 隣り合う 2 辺の丸みは、低いほうが残る
        let hole = over_disk(center, r, |[x, y]| {
            let near = x.min(w - x).min(y).min(h - y);
            (depth - drop(near, size, kind)).max(0.0)
        });
        let wanted = expected(std::slice::from_ref(&outer), size, kind) - hole;
        let own = volume(&made);
        if (own - wanted).abs() > 1e-3 * r * r {
            wrong.push(format!("{about}: {own} != {wanted}"));
        }
        assert_watertight(&mesh(&made, 0.05).unwrap());
        reached += u32::from(center[1] - r < size);
    }
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    assert!(u64::from(reached) > seeds / 4, "{reached}");
}

/// ボスのまわりの丸みと、へこんだ縁の丸み。縁のそばのボスや穴に届いてもよいが、ボスの下はえぐれない。
#[test]
fn a_blend_runs_into_a_boss_but_never_under_it() {
    // 段のある板。奥（y > 4）が高い
    let low = block(rect([0.0, 0.0], [10.0, 6.0]), vec![]);
    let raised = |outer: Loop, to: f64| {
        let region = Region { outer, holes: vec![] };
        extrude(&tilted(), &[region], HEIGHT, to).unwrap().0
    };
    let joined = |a: &Body, b: &Body, how: Operation| boolean(how, &[a, b]).unwrap().0;
    let step = joined(
        &low,
        &raised(rect([0.0, 4.0], [10.0, 2.0]), 8.0),
        Operation::Union,
    );
    // 段の付け根: 高さ HEIGHT で、奥行き 4 の所
    let foot = |body: &Body| -> Vec<EdgeId> {
        let is_foot = |e: &EdgeId| {
            let [_, y, z] = tilted().local(body.edge(*e).point(0.5));
            (y - 4.0).abs() < 1e-6 && (z - HEIGHT).abs() < 1e-6
        };
        (0..body.edges().len() as u32)
            .map(EdgeId)
            .filter(is_foot)
            .collect()
    };
    let (center, r, size) = ([5.0, 2.8], 0.8, 1.0);
    let fillet = 10.0 * (1.0 - PI / 4.0) * size * size;
    let boss = joined(&step, &raised(circle(center, r, TAU), 7.5), Operation::Union);
    let (made, _) = blend(&boss, &foot(&boss), size, Kind::Round).unwrap();
    // 丸みの肉のうち、ボスの中に入る分は増えない
    let inside = over_disk(center, r, |[_, y]| drop(4.0 - y, size, Kind::Round));
    let wanted = volume(&boss) + fillet - inside;
    assert!(
        (volume(&made) - wanted).abs() < 1e-4,
        "{} {wanted}",
        volume(&made)
    );
    // 付け根のそばの穴は、丸みの肉を貫いて開いたままになる
    let hole = extrude(&tilted(), &[solid(circle(center, r, TAU))], 0.0, HEIGHT);
    let holed = joined(&step, &hole.unwrap().0, Operation::Cut);
    let (made, _) = blend(&holed, &foot(&holed), size, Kind::Round).unwrap();
    let wanted = volume(&holed) + fillet - inside;
    assert!(
        (volume(&made) - wanted).abs() < 1e-4,
        "{} {wanted}",
        volume(&made)
    );
    // ボスの下がえぐれる形は、断る
    let refused = |body: &Body, edges: &[EdgeId]| match blend(body, edges, size, Kind::Round) {
        Err(Error::Unsupported(why)) => assert!(why.contains("ぶつかる"), "{why}"),
        other => panic!("{:?}", other.map(|m| volume(&m.0))),
    };
    let island = joined(&low, &raised(rect([3.0, 0.5], [2.0, 2.0]), 7.0), Operation::Union);
    let front: Vec<EdgeId> = (0..island.edges().len() as u32)
        .map(EdgeId)
        .filter(|&e| {
            let [_, y, z] = tilted().local(island.edge(e).point(0.5));
            y.abs() < 1e-6 && (z - HEIGHT).abs() < 1e-6
        })
        .collect();
    assert_eq!(front.len(), 1);
    refused(&island, &front);
}

/// 点から線分までの距離。
fn gap(p: P2, [a, b]: [P2; 2]) -> f64 {
    let d = sub2(b, a);
    let t = (dot2(sub2(p, a), d) / dot2(d, d)).clamp(0.0, 1.0);
    distance2(p, along2(a, d, t))
}

/// 多角形の辺。
fn sides(corners: &[P2]) -> Vec<[P2; 2]> {
    let n = corners.len();
    (0..n).map(|k| [corners[k], corners[(k + 1) % n]]).collect()
}

/// 半径 r の円が、多角形（反時計回り）の内側に離れて収まるか。
fn holds(corners: &[P2], center: P2, r: f64) -> bool {
    let turn = |[a, b]: [P2; 2]| {
        let (u, v) = (sub2(a, center), sub2(b, center));
        cross2(u, v).atan2(dot2(u, v))
    };
    let around: f64 = sides(corners).into_iter().map(turn).sum();
    around > PI && sides(corners).into_iter().all(|s| gap(center, s) > r)
}

/// 辺を i だけ内側へ動かした多角形。角は、隣り合う 2 本の交点。
fn inset(corners: &[P2], i: f64) -> Vec<P2> {
    let n = corners.len();
    let dir = |k: usize| unit2(sub2(corners[(k + 1) % n], corners[k % n]));
    let corner = |k: usize| {
        let (into, out) = (dir(k + n - 1), dir(k));
        // 角から、両方の辺の内向きの法線の和に沿って動く
        let normals = [-into[1] - out[1], into[0] + out[0]];
        along2(corners[k], normals, i / (1.0 + dot2(into, out)))
    };
    (0..n).map(corner).collect()
}

/// 幅 size の丸みが、多角形と丸い穴の縁に収まるか。縮めていく途中で、辺が消えず、離れた辺や穴にぶつからないこと。
fn fits(corners: &[P2], center: P2, r: f64, size: f64) -> bool {
    let crosses = |[a, b]: [P2; 2], [c, d]: [P2; 2]| {
        let side = |p: P2, q: P2, x: P2| cross2(sub2(q, p), sub2(x, p)) > 0.0;
        side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
    };
    let old = sides(corners);
    (1..=50).all(|k| {
        let i = size * f64::from(k) / 50.0;
        let small = inset(corners, i);
        let new = sides(&small);
        let n = new.len();
        let keeps = |k: usize| dot2(sub2(new[k][1], new[k][0]), sub2(old[k][1], old[k][0])) > 0.0;
        let apart = |j: usize, k: usize| k - j < 2 || (j == 0 && k == n - 1) || !crosses(new[j], new[k]);
        (0..n).all(keeps) && (0..n).all(|j| (j + 1..n).all(|k| apart(j, k))) && holds(&small, center, r + i)
    })
}

/// でたらめな多角形の柱（丸い穴つき）の、上の縁を全部丸める。収まる丸みは必ず作れて体積が式と合い、収まらない丸みは必ず断る。
#[test]
fn random_rims_are_made_exactly_when_they_fit() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(5000, |s| s.parse().unwrap());
    let (mut made, mut refused, mut wrong) = (0, 0, vec![]);
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let n = dice.roll(3.0, 8.99) as usize;
        let corner = |k: usize| {
            let (r, a) = (
                dice.roll(4.0, 10.0),
                TAU * (k as f64 + dice.roll(0.0, 0.6)) / n as f64,
            );
            [r * a.cos(), r * a.sin()]
        };
        let corners: Vec<P2> = (0..n).map(corner).collect();
        let (center, r) = ([dice.roll(-2.0, 2.0), 0.0], dice.roll(0.2, 1.2));
        let size = dice.roll(0.05, 1.5);
        let kind = [Kind::Round, Kind::Chamfer][usize::from(dice.roll(0.0, 1.0) > 0.5)];
        if !holds(&corners, center, r) {
            continue; // 穴が輪郭からはみ出す。正しい入力ではない
        }
        let loops = [polygon(&corners), circle(center, r, -TAU)];
        let body = block(loops[0].clone(), loops[1..].to_vec());
        let result = blend(&body, &edges_at(&body, is_top), size, kind);
        match (result, fits(&corners, center, r, size)) {
            (Ok((out, _)), true) => {
                let (own, wanted) = (volume(&out), expected(&loops, size, kind));
                assert!(
                    (own - wanted).abs() < 1e-8 * wanted,
                    "種 {seed}: {own} != {wanted}\n{body}"
                );
                assert_watertight(&mesh(&out, 0.05).unwrap());
                made += 1;
            }
            (Err(Error::Unsupported(_)), false) => refused += 1,
            (Err(e), true) => wrong.push(format!("種 {seed} {kind:?} {size}: 収まるのに断った: {e}")),
            (Err(e), false) => wrong.push(format!("種 {seed} {kind:?} {size}: 断り方が違う: {e}")),
            (Ok(_), false) => wrong.push(format!("種 {seed} {kind:?} {size}: 収まらないのに作った")),
        }
    }
    println!("作れた {made}・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    assert!(made > seeds / 10 && refused > seeds / 10, "どちらも十分に試す");
}
