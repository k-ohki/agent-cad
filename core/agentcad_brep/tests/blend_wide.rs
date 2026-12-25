//! 壁を使い切る丸み・面取り: 半径が壁の幅より大きく、触れる線が壁の先へ出る形。
//!
//! 正解は、深さ z での縮み i(z) を、壁の高さまでで打ち切って積分した値。カーネルは使わない。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{area, Loop, Region};
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, EdgeId};
use common::*;

const KINDS: [Kind; 2] = [Kind::Round, Kind::Chamfer];

/// 傾いた平面の上の、高さ `from` から `to` までの柱。
fn post(outline: Loop, from: f64, to: f64) -> Body {
    let region = Region {
        outer: outline,
        holes: vec![],
    };
    extrude(&tilted(), &[region], from, to).unwrap().0
}

fn combined(a: &Body, b: &Body, operation: Operation) -> Body {
    boolean(operation, &[a, b]).unwrap().0
}

/// 高さ `level` の水平なエッジのうち、真ん中が `wanted` のもの。
fn level_edges(body: &Body, level: f64, wanted: impl Fn(P2) -> bool) -> Vec<EdgeId> {
    let all = (0..body.edges().len() as u32).map(EdgeId);
    all.filter(|&e| {
        let at = [0.0, 0.5, 1.0].map(|s| tilted().local(body.edge(e).point(s)));
        at.iter().all(|p| (p[2] - level).abs() < 1e-6) && wanted([at[1][0], at[1][1]])
    })
    .collect()
}

/// 平らな面から z 離れた所での、縁の縮み。
fn shrink(z: f64, size: f64, kind: Kind) -> f64 {
    match kind {
        Kind::Round => size - (size * size - (size - z).powi(2)).max(0.0).sqrt(),
        Kind::Chamfer => size - z,
    }
}

/// 縮みの i^`power` を、平らな面から `height` まで積分したもの（z = size·(1 − cos a) と置いて、端の平方根を消す）。
fn moment(height: f64, size: f64, kind: Kind, power: i32) -> f64 {
    let depth = height.min(size);
    let end = (1.0 - depth / size).clamp(-1.0, 1.0).acos();
    let part = |k: i32| {
        let at = |k: i32| end * f64::from(k) / 4.0;
        gauss((at(k), at(k + 1)), |a| {
            let z = size * (1.0 - a.cos());
            shrink(z, size, kind).powi(power) * size * a.sin()
        })
    };
    (0..4).map(part).sum()
}

/// 高さ `height` の柱の体積。平らな面から離れるほど輪郭が太る（`out` なら細る）。
fn flared(outline: &Loop, height: f64, size: f64, kind: Kind, out: bool) -> f64 {
    let [a, b, c] = shrinking(outline);
    let b = if out { -b } else { b };
    a * height + b * moment(height, size, kind, 1) + c * moment(height, size, kind, 2)
}

/// 平行にずらしたスプラインは 5e-8 mm までの当てはめなので、体積は 5e-8 × 表面積まで違ってよい。薄い板では、これが目に見える。
fn assert_fits(body: &Body, expected: f64) {
    let area = mesh_area(&mesh(body, 0.1).unwrap());
    assert_sound_within(body, expected, (2e-9 * expected).max(5e-8 * area));
}

fn outlines() -> Vec<(&'static str, Loop, f64)> {
    let el = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 9.0],
        [9.0, 9.0],
        [9.0, 18.0],
        [0.0, 18.0],
    ];
    vec![
        ("箱", rect([0.0, 0.0], [20.0, 14.0]), 3.0),
        ("丸棒", circle([8.0, 8.0], 8.0, TAU), 3.0),
        ("角丸", rounded([20.0, 16.0], 5.0), 3.0),
        ("へこんだ角", polygon(&el), 3.0),
        (
            "斜めの四角",
            polygon(&[[0.0, 0.0], [20.0, 2.0], [16.0, 16.0], [3.0, 13.0]]),
            3.0,
        ),
        (
            "スプライン",
            blob([10.0, 10.0], &[9.0, 8.0, 8.5, 7.0, 8.0, 8.6, 7.5]),
            1.0,
        ),
    ]
}

/// 板の縁を、厚さより大きく丸める。側面は消え、帯が下の面で終わる。
#[test]
fn a_blend_larger_than_the_plate_ends_at_the_far_face() {
    for (name, outline, size) in outlines() {
        for kind in KINDS {
            for height in [0.7 * size, 0.13 * size] {
                let body = post(outline.clone(), 0.0, height);
                let made = blend(&body, &level_edges(&body, height, |_| true), size, kind);
                let (out, from) = made.unwrap_or_else(|e| panic!("{name} {kind:?} {height}: {e}"));
                println!("{name} {kind:?} {height}");
                assert_fits(&out, flared(&outline, height, size, kind, false));
                assert_eq!(from.iter().flatten().count(), 2, "{name}: 残るのは上と下だけ");
            }
        }
    }
}

/// 板の上の低いボスの縁と付け根、浅いくぼみの口と底。先の面は、出っ張った縁の先にも、へこんだ縁の先にもある。
#[test]
fn low_bosses_and_shallow_pockets() {
    let base = rect([-20.0, -20.0], [70.0, 70.0]);
    let whole = area(&base) * 6.0;
    for (name, outline, size) in outlines() {
        for kind in KINDS {
            let height = 0.7 * size;
            let own = area(&outline) * height;
            let boss = combined(
                &post(base.clone(), -6.0, 0.0),
                &post(outline.clone(), 0.0, height),
                Operation::Union,
            );
            let pocket = combined(
                &post(base.clone(), -6.0, 0.0),
                &post(outline.clone(), -height, 0.0),
                Operation::Cut,
            );
            let near = |p: P2| p[0] > -19.0 && p[0] < 49.0 && p[1] > -19.0 && p[1] < 49.0;
            let flare = |out: bool| flared(&outline, height, size, kind, out);
            for (place, body, level, wanted) in [
                ("ボスの縁", &boss, height, whole + flare(false)),
                ("ボスの付け根", &boss, 0.0, whole + flare(true)),
                ("くぼみの口", &pocket, 0.0, whole - flare(true)),
                ("くぼみの底", &pocket, -height, whole - flare(false)),
            ] {
                assert!((volume(body) - whole).abs() - own < 1e-6);
                let made = blend(body, &level_edges(body, level, near), size, kind);
                let (out, _) = made.unwrap_or_else(|e| panic!("{name} {place} {kind:?}: {e}"));
                println!("{name} {place} {kind:?}");
                assert_fits(&out, wanted);
            }
        }
    }
}

/// 1 本の縁だけ。両端は行き止まりの面で終わる。
#[test]
fn a_single_edge_uses_its_wall_up() {
    let body = post(rect([0.0, 0.0], [12.0, 9.0]), 0.0, 2.0);
    for kind in KINDS {
        let (out, from) = blend(&body, &level_edges(&body, 2.0, |p| p[1] < 1e-6), 3.0, kind).unwrap();
        assert_sound(&out, 12.0 * (18.0 - moment(2.0, 3.0, kind, 1)));
        assert_eq!(from.iter().flatten().count(), 5);
    }
}

/// 高さが 2 から 5 へ変わる壁を、半径 3 で丸める。壁は途中まで使い切られ、残りはふつうに丸まる。くり抜いた形では、へこんだ縁になる。
#[test]
fn a_wall_may_be_used_up_only_in_part() {
    let wedge = polygon(&[[0.0, 0.0], [12.0, 0.0], [12.0, 5.0], [0.0, 2.0]]);
    let (long, size) = (8.0, 3.0);
    for kind in KINDS {
        // 幅 dx ごとの、削る面積
        let cut = |x: f64| moment(2.0 + 3.0 * x / 12.0, size, kind, 1);
        let part = |k: i32| gauss((4.0 * f64::from(k) / 8.0, 4.0 * f64::from(k + 1) / 8.0), cut);
        let cut = (0..8).map(part).sum::<f64>() + 8.0 * moment(size, size, kind, 1);
        let body = post(wedge.clone(), 0.0, long);
        let front = |p: P2| p[1].abs() < 1e-6;
        let (out, _) = blend(&body, &level_edges(&body, 0.0, front), size, kind).unwrap();
        assert_sound(&out, area(&wedge) * long - cut);

        let around = post(rect([-5.0, -5.0], [22.0, 15.0]), -5.0, long);
        let mold = combined(&around, &body, Operation::Cut);
        let (out, _) = blend(&mold, &level_edges(&mold, 0.0, front), size, kind).unwrap();
        assert_sound(&out, volume(&around) - area(&wedge) * long + cut);
    }
}

/// 傾いた壁（円すい台）を使い切る。上の面が半径 8、壁は 1 下がるごとに `slope` 広がる。
#[test]
fn a_leaning_wall_is_used_up() {
    for slope in [0.4, -0.3] {
        let (height, size, top) = (1.5, 3.0, 8.0);
        let side = |z: f64| top + slope * z;
        // 上の面から 3 下がった所にある中心。壁からも 3 離れている
        let center = side(size) - size * f64::hypot(1.0, slope);
        let touch = size + size * slope / f64::hypot(1.0, slope);
        assert!(touch > height, "壁を使い切る");
        let r = |z: f64| center + (size * size - (size - z).powi(2)).sqrt();
        // z = w² と置いて、始まりの平方根を消す
        let end = height.sqrt();
        let part = |k: i32| {
            let at = |k: i32| end * f64::from(k) / 16.0;
            gauss((at(k), at(k + 1)), |w| PI * r(w * w).powi(2) * 2.0 * w)
        };
        let wanted: f64 = (0..16).map(part).sum();

        let axis = tilted();
        let upright = Frame::new(axis.origin, axis.x, axis.z);
        let half = polygon(&[[0.0, 0.0], [side(height), 0.0], [top, height], [0.0, height]]);
        let body = revolve(&upright, &[solid(half)], [[0.0, 0.0], [0.0, 1.0]], TAU)
            .unwrap()
            .0;
        let (out, _) = blend(&body, &level_edges(&body, height, |_| true), size, Kind::Round).unwrap();
        assert_sound(&out, wanted);
    }
}

/// 斜めに切った丸棒の口。低い側では壁を使い切り、高い側では残る。高い棒を丸めてから切った形と同じになる。
#[test]
fn a_slanted_mouth_uses_up_the_low_side() {
    let axis = tilted();
    let mouth = |bottom: f64| {
        let post = post(circle([0.0, 0.0], 8.0, TAU), bottom, 12.0);
        let (sin, cos) = 0.3f64.sin_cos();
        let up = add(scale(axis.y, cos), scale(axis.z, sin));
        let slant = Frame::new(along(axis.origin, axis.z, 4.0), axis.x, up);
        let above = extrude(&slant, &[solid(rect([-20.0, -20.0], [40.0, 40.0]))], 0.0, 30.0)
            .unwrap()
            .0;
        let body = combined(&post, &above, Operation::Cut);
        let is_mouth = |i: &u32| {
            let at = body.edge(EdgeId(*i)).point(0.5);
            slant.local(at)[2].abs() < 1e-6 && slant.local(body.edge(EdgeId(*i)).point(0.2))[2].abs() < 1e-6
        };
        let edges: Vec<EdgeId> = (0..body.edges().len() as u32)
            .filter(is_mouth)
            .map(EdgeId)
            .collect();
        blend(&body, &edges, 3.0, Kind::Round).unwrap().0
    };
    let below = post(rect([-20.0, -20.0], [40.0, 40.0]), -20.0, 0.0);
    let wanted = volume(&combined(&mouth(-10.0), &below, Operation::Cut));
    let out = mouth(0.0);
    let own = volume(&out);
    assert!((own - wanted).abs() < 1e-7 * wanted, "{own} != {wanted}");
    assert_watertight(&mesh(&out, 0.05).unwrap());
}

/// 穴のある薄い板で、丸みが下の面にも穴にも届く。
#[test]
fn a_thin_plate_keeps_its_holes() {
    let hole = circle([10.0, 7.0], 1.5, -TAU);
    let outer = rect([0.0, 0.0], [20.0, 14.0]);
    let region = Region {
        outer: outer.clone(),
        holes: vec![hole.clone()],
    };
    let body = extrude(&tilted(), &[region], 0.0, 2.0).unwrap().0;
    let rim = level_edges(&body, 2.0, |p| distance2(p, [10.0, 7.0]) > 2.0);
    let (out, _) = blend(&body, &rim, 3.0, Kind::Round).unwrap();
    let wanted = flared(&outer, 2.0, 3.0, Kind::Round, false) + area(&hole) * 2.0;
    assert_sound(&out, wanted);
}

/// 上の面で丸みどうしがぶつかる形は、板が薄くても断る。
#[test]
fn bands_that_meet_on_the_top_are_refused() {
    let body = post(rect([0.0, 0.0], [10.0, 6.0]), 0.0, 1.0);
    let made = blend(&body, &level_edges(&body, 1.0, |_| true), 3.5, Kind::Round);
    assert!(matches!(made, Err(Error::Unsupported(_))));
}

/// でたらめな多角形の板。上の面で収まる丸みは、厚さがいくつでも必ず作れて、体積が式と合う。収まらない丸みは必ず断る。
#[test]
fn random_plates_are_made_exactly_when_they_fit() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(1500, |s| s.parse().unwrap());
    let (mut made, mut wide, mut refused, mut wrong) = (0, 0, 0, vec![]);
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
        let (height, size) = (dice.roll(0.2, 4.0), dice.roll(0.2, 4.0));
        let kind = KINDS[usize::from(dice.roll(0.0, 1.0) > 0.5)];
        if !holds(&corners, [0.0; 2], 0.1) {
            continue;
        }
        let outline = polygon(&corners);
        let body = post(outline.clone(), 0.0, height);
        let result = blend(&body, &level_edges(&body, height, |_| true), size, kind);
        let name = format!("種 {seed} {kind:?} 厚さ {height} 半径 {size}");
        match (result, shrinks(&corners, size)) {
            (Ok((out, _)), true) => {
                let (own, wanted) = (volume(&out), flared(&outline, height, size, kind, false));
                if (own - wanted).abs() > 1e-8 * wanted {
                    wrong.push(format!("{name}: {own} != {wanted}"));
                }
                assert_watertight(&mesh(&out, 0.05).unwrap());
                made += 1;
                wide += usize::from(size > height);
            }
            (Err(Error::Unsupported(_)), false) => refused += 1,
            (Err(e), true) => wrong.push(format!("{name}: 収まるのに断った: {e}")),
            (Err(e), false) => wrong.push(format!("{name}: 断り方が違う: {e}")),
            (Ok(_), false) => wrong.push(format!("{name}: 収まらないのに作った")),
        }
    }
    println!("作れた {made}（うち壁を使い切る {wide}）・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    assert!(wide > seeds as usize / 10 && refused > seeds as usize / 20);
}

/// 凸多角形を、辺 (a → b) の線から内側へ i の線で切った、辺の側の面積。
fn strip(corners: &[P2], [a, b]: [P2; 2], i: f64) -> f64 {
    let d = sub2(b, a);
    let depth = |p: P2| cross2(d, sub2(p, a)) / norm2(d) - i;
    let mut kept: Vec<P2> = vec![];
    for [p, q] in sides(corners) {
        let (s, t) = (depth(p), depth(q));
        if s <= 0.0 {
            kept.push(p);
        }
        if (s < 0.0) != (t < 0.0) && s != t {
            kept.push(along2(p, sub2(q, p), s / (s - t)));
        }
    }
    let twice: f64 = sides(&kept)
        .iter()
        .map(|&[p, q]| cross2(sub2(p, a), sub2(q, a)))
        .sum();
    twice / 2.0
}

/// でたらめな凸多角形の、1 本の縁だけを大きく丸める。側面も上の面も、まるごとか一部だけ使い切られる。
///
/// 同じ多角形を、板・くぼみ（底の縁に材料が付く）・板の上のボスの 3 通りで試す。どれも、式は同じ。
/// 作れたものは必ず式と合い、断るのは一部だけ。
#[test]
fn random_single_edges_use_up_what_is_around_them() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(1500, |s| s.parse().unwrap());
    let (mut made, mut refused, mut wrong) = (0, 0, vec![]);
    let mut reasons = std::collections::BTreeMap::<String, Vec<u64>>::new();
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let n = dice.roll(3.0, 7.99) as usize;
        let r = dice.roll(3.0, 6.0);
        // 円の上の点なので、いつも凸
        let corner = |k: usize| {
            let a = TAU * (k as f64 + dice.roll(0.0, 0.7)) / n as f64;
            [r * a.cos(), r * a.sin()]
        };
        let corners: Vec<P2> = (0..n).map(corner).collect();
        let (height, size) = (dice.roll(0.3, 5.0), dice.roll(0.3, 6.0));
        let kind = KINDS[usize::from(dice.roll(0.0, 1.0) > 0.5)];
        let outline = polygon(&corners);
        let base = |from, to| post(rect([-9.0, -9.0], [18.0, 18.0]), from, to);
        let place = seed % 3;
        // 多角形の柱が、体積に効く向き
        let (body, level, whole, sign) = match place {
            0 => (post(outline.clone(), 0.0, height), height, 0.0, 1.0),
            1 => {
                // 上の口からくり抜く。底が、板の上の面にあたる
                let pocket = post(outline.clone(), 0.0, height);
                let block = base(-2.0, height);
                (
                    combined(&block, &pocket, Operation::Cut),
                    0.0,
                    volume(&block),
                    -1.0,
                )
            }
            _ => {
                let boss = post(outline.clone(), 0.0, height);
                (
                    combined(&base(-7.0, 0.0), &boss, Operation::Union),
                    height,
                    324.0 * 7.0,
                    1.0,
                )
            }
        };
        let own = sides(&corners)[0];
        let middle = along2(own[0], sub2(own[1], own[0]), 0.5);
        let edge = level_edges(&body, level, |p| distance2(p, middle) < 1e-6);
        let name = format!("種 {seed} 所 {place} 辺 {n} {kind:?} 厚さ {height:.3} 半径 {size:.3}");
        let made_of = match blend(&body, &edge, size, kind) {
            Ok((out, _)) => out,
            Err(Error::Unsupported(why)) => {
                refused += 1;
                reasons.entry(format!("所 {place} {why}")).or_default().push(seed);
                continue;
            }
            Err(e) => {
                wrong.push(format!("{name}: {e}"));
                continue;
            }
        };
        // 帯が角を越える所で折れるので、細かく分けて足す
        let end = (1.0 - height.min(size) / size).acos();
        let part = |k: i32| {
            let at = |k: i32| end * f64::from(k) / 400.0;
            gauss((at(k), at(k + 1)), |a| {
                strip(&corners, own, shrink(size * (1.0 - a.cos()), size, kind)) * size * a.sin()
            })
        };
        let own = area(&outline) * height - (0..400).map(part).sum::<f64>();
        let wanted = whole + sign * own;
        let volume = volume(&made_of);
        if (volume - wanted).abs() > 1e-6 * area(&outline).max(1.0) * height.max(1.0) {
            wrong.push(format!("{name}: {volume} != {wanted}"));
        }
        assert_watertight(&mesh(&made_of, 0.05).unwrap());
        made += 1;
    }
    println!("作れた {made}・断った {refused}");
    for (why, seeds) in &reasons {
        println!("  {} {why} {:?}", seeds.len(), &seeds[..seeds.len().min(8)]);
    }
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    assert!(made > 9 * refused);
}
