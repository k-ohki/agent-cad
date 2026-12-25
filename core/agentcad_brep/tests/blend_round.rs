//! 断面の形が縁に沿って変わる丸み（曲がった面に付くボス・穴の口など、1 周する縁）。
//!
//! 体積の正解は、カーネルを使わずに出す。丸みは球を転がした跡なので、ボスの軸の向きに見た高さは、球の中心の通り道の上で
//! いちばん効く球 1 つから決まる。それを点ごとに求めて足す。

mod common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::Segment;
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::query::{mass::volume, mesh::mesh};
use agentcad_brep::topo::{Body, EdgeId};
use common::*;

/// ボス・穴を立てる面。ボスの軸は x で、面の高さは (y, z) の関数。
#[derive(Clone, Copy, Debug)]
enum Base {
    /// 軸が z の円筒
    Post(f64),
    /// 傾いた平面 x = a y + b z + c
    Slope([f64; 3]),
    /// 原点を中心とする球
    Ball(f64),
    /// 軸が z の円すい。z = 0 での半径と、z が 1 増えるごとに細くなる量
    Spire(f64, f64),
}

impl Base {
    /// 外へ `by` ずらした面の高さ。
    fn height(self, [y, z]: P2, by: f64) -> f64 {
        match self {
            Base::Post(r) => ((r + by).powi(2) - y * y).sqrt(),
            Base::Slope([a, b, c]) => a * y + b * z + c + by * (1.0 + a * a + b * b).sqrt(),
            Base::Ball(r) => ((r + by).powi(2) - y * y - z * z).sqrt(),
            Base::Spire(r, k) => ((r - k * z + by * k.hypot(1.0)).powi(2) - y * y).sqrt(),
        }
    }

    /// 面の上の点を、法線の向きに `by` 動かした点の (y, z)。
    fn lifted(self, [y, z]: P2, by: f64) -> P2 {
        let x = self.height([y, z], 0.0);
        let n = match self {
            Base::Post(_) => [x, y, 0.0],
            Base::Slope([a, b, _]) => [1.0, -a, -b],
            Base::Ball(_) => [x, y, z],
            Base::Spire(r, k) => [x, y, k * (r - k * z)],
        };
        let n = unit(n);
        [y + by * n[1], z + by * n[2]]
    }

    fn body(self) -> Body {
        let turned = |points: Vec<Segment>| {
            let upright = Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let axis = [[0.0, 0.0], [0.0, 1.0]];
            revolve(&upright, &[solid(points)], axis, TAU).unwrap().0
        };
        match self {
            Base::Post(r) => turned(rect([0.0, -10.0], [r, 20.0])),
            Base::Ball(r) => turned(vec![
                Segment::Arc {
                    center: [0.0; 2],
                    radius: r,
                    start: -FRAC_PI_2,
                    sweep: PI,
                },
                Segment::Line {
                    start: [0.0, r],
                    end: [0.0, -r],
                },
            ]),
            Base::Spire(r, k) => turned(polygon(&[
                [0.0, -10.0],
                [r + 10.0 * k, -10.0],
                [r - 10.0 * k, 10.0],
                [0.0, 10.0],
            ])),
            Base::Slope([a, b, c]) => {
                let x = unit([a, 1.0, 0.0]);
                let n = unit([1.0, -a, -b]);
                let plane = Frame::new([c, 0.0, 0.0], x, cross(n, x));
                extrude(&plane, &[solid(rect([-12.0, -12.0], [24.0, 24.0]))], -6.0, 0.0)
                    .unwrap()
                    .0
            }
        }
    }
}

/// x の向きに `from` から `to` まで伸びる丸棒。軸は y = `aside`。
fn rod(radius: f64, aside: f64, from: f64, to: f64) -> Body {
    let end = Frame::new([0.0, aside, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    extrude(&end, &[solid(circle([0.0; 2], radius, TAU))], from, to)
        .unwrap()
        .0
}

/// 丸みの、ボスの軸の向きに測った厚みが (y, z) = p でどれだけか。丸みの外では 0。`side` は、ボスの付け根なら 1、穴の口なら −1。
fn thickness(base: Base, [rho, aside, r, side]: [f64; 4], p: P2) -> f64 {
    if beyond(base, [rho, aside, r, side], p) >= 0.0 {
        return 0.0;
    }
    let far = rho + r;
    // 球の中心の通り道の、角度 t の所の (y, z)
    let at = |t: f64| [aside + far * t.cos(), far * t.sin()];
    // 点 p に届く球のうち、いちばん面の側まで届くもの
    let own = [p[0] - aside, p[1]];
    let (s, middle) = (norm2(own), own[1].atan2(own[0]));
    let half = ((s * s + far * far - r * r) / (2.0 * s * far)).min(1.0).acos();
    let reach =
        |t: f64| side * base.height(at(t), side * r) - (r * r - distance2(at(t), p).powi(2)).max(0.0).sqrt();
    lowest(reach, (middle - half, middle + half)) - side * base.height(p, 0.0)
}

/// 丸みの終わりから、どれだけ外にあるか。終わるのは、持ち上げた点がちょうど球の中心の通り道に来る所。
fn beyond(base: Base, [rho, aside, r, side]: [f64; 4], p: P2) -> f64 {
    let [y, z] = base.lifted(p, side * r);
    (y - aside).hypot(z) - rho - r
}

/// 谷が 1 つの関数の、いちばん低い値。
fn lowest(f: impl Fn(f64) -> f64, (mut lo, mut hi): (f64, f64)) -> f64 {
    for _ in 0..60 {
        let (a, b) = (lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618);
        if f(a) < f(b) {
            hi = b
        } else {
            lo = a
        }
    }
    f((lo + hi) / 2.0)
}

/// 丸みが足す（穴の口では削る）体積。
fn rolled(base: Base, rho: f64, aside: f64, r: f64, side: f64) -> f64 {
    let form = [rho, aside, r, side];
    let ray = |t: f64| {
        let point = |s: f64| [aside + s * t.cos(), s * t.sin()];
        let end = bisect(|s| beyond(base, form, point(s)), rho, rho + 3.0 * r, true);
        // 棒の壁のそばでは傾きが急なので、壁からの離れの平方根で刻む
        gauss_in(6, (0.0, (end - rho).sqrt()), |w| {
            let s = rho + w * w;
            thickness(base, form, point(s)) * s * 2.0 * w
        })
    };
    gauss_in(16, (0.0, TAU), ray)
}

/// 区間を `parts` に分けた求積。
fn gauss_in(parts: u32, (from, to): (f64, f64), f: impl Fn(f64) -> f64) -> f64 {
    let at = |k: u32| from + (to - from) * f64::from(k) / f64::from(parts);
    (0..parts).map(|k| gauss((at(k), at(k + 1)), &f)).sum()
}

/// `base` の面と、棒の側面が出会う縁。1 周する 1 本。
fn rim(body: &Body, base: Base, rho: f64, aside: f64) -> EdgeId {
    let found = rims(body, base, rho, aside);
    assert_eq!(found.len(), 1, "{base:?}");
    found[0]
}

fn rims(body: &Body, base: Base, rho: f64, aside: f64) -> Vec<EdgeId> {
    let is_rim = |e: &agentcad_brep::topo::Edge| {
        [0.1, 0.4, 0.8].into_iter().all(|s| {
            let [x, y, z] = e.point(s);
            ((y - aside).hypot(z) - rho).abs() < 1e-6 && (x - base.height([y, z], 0.0)).abs() < 1e-6
        })
    };
    let all = (0..body.edges().len()).filter(|&i| is_rim(&body.edges()[i]));
    all.map(|i| EdgeId(i as u32)).collect()
}

/// ボスを付けた形と、穴をあけた形（縁の番号、付け根なら 1・口なら −1）。
fn joined(base: Base, rho: f64, aside: f64) -> [(Body, EdgeId, f64); 2] {
    let own = base.body();
    [(Operation::Union, 16.0, 1.0), (Operation::Cut, 16.0, -1.0)].map(|(how, to, side)| {
        // 棒は、どの形でも面の中から始まる
        let body = boolean(how, &[&own, &rod(rho, aside, inner_end(base), to)])
            .unwrap()
            .0;
        let edge = rim(&body, base, rho, aside);
        (body, edge, side)
    })
}

#[test]
fn bosses_and_mouths_on_curved_faces_are_rounded() {
    let cases = [
        ("円筒", Base::Post(6.0), 2.5, 0.0, 0.8),
        ("円筒の脇", Base::Post(6.0), 2.0, 1.5, 0.6),
        ("傾いた平面", Base::Slope([0.4, 0.2, 5.0]), 3.0, 0.0, 1.0),
        ("球の脇", Base::Ball(7.0), 2.0, 1.2, 0.7),
        ("円すい", Base::Spire(6.0, 0.2), 2.0, 0.5, 0.7),
    ];
    for (name, base, rho, aside, r) in cases {
        for (body, edge, side) in joined(base, rho, aside) {
            let (out, from) =
                blend(&body, &[edge], r, Kind::Round).unwrap_or_else(|e| panic!("{name} {side}: {e}"));
            assert_eq!(from.iter().filter(|f| f.is_none()).count(), 1, "{name}");
            assert!(
                out.faces().iter().any(|f| matches!(f.surface, Surface::Canal(_))),
                "{name}"
            );
            let expected = volume(&body) + side * rolled(base, rho, aside, r, side);
            assert_sound(&out, expected);
        }
    }
}

/// 丸みが収まるなら正、収まらなければ負。0 に近いほど境目に近い。
///
/// 収まらないのは、球の中心の通り道が途切れるとき、触れる線が穴の底を越えるとき、通り道の曲がりがきつく管が折り返すとき。
fn room(base: Base, rho: f64, aside: f64, r: f64, side: f64) -> f64 {
    const N: i32 = 256;
    const H: f64 = 1e-3;
    let far = rho + r;
    let center = |t: f64| {
        let p = [aside + far * t.cos(), far * t.sin()];
        [base.height(p, side * r), p[0], p[1]]
    };
    let one = |k: i32| {
        let t = TAU * f64::from(k) / f64::from(N);
        let [before, c, after] = [center(t - H), center(t), center(t + H)];
        if [before, c, after].iter().flatten().any(|v| v.is_nan()) {
            return -1.0;
        }
        let depth = match side > 0.0 {
            true => 1.0,
            false => c[0] - inner_end(base),
        };
        let velocity = scale(sub(after, before), 0.5 / H);
        let speed = norm(velocity);
        let turn = scale(add(sub(after, c), sub(before, c)), 1.0 / (H * H));
        let ahead = scale(velocity, 1.0 / speed);
        let bend = scale(along(turn, ahead, -dot(turn, ahead)), 1.0 / (speed * speed));
        // 触れる点の向き: 棒の軸の側と、面の側
        let inward = [0.0, -t.cos(), -t.sin()];
        let foot = {
            let q = base.lifted([c[1], c[2]], 0.0);
            // 面の上の足は、持ち上げると中心に戻る点。少しずつ直して求める
            let mut p = q;
            for _ in 0..200 {
                let [y, z] = base.lifted(p, side * r);
                p = [p[0] + 0.5 * (c[1] - y), p[1] + 0.5 * (c[2] - z)];
            }
            scale(sub([base.height(p, 0.0), p[0], p[1]], c), 1.0 / r)
        };
        let fold = (0..=32).map(|k| {
            let s = f64::from(k) / 32.0;
            let n = unit(add(scale(inward, 1.0 - s), scale(foot, s)));
            1.0 - r * dot(bend, n)
        });
        fold.fold(depth, f64::min)
    };
    (0..N).map(one).fold(f64::INFINITY, f64::min)
}

/// 棒の、面の中にある端の高さ。
fn inner_end(base: Base) -> f64 {
    match base {
        Base::Slope(_) => 0.5,
        _ => 1.0,
    }
}

/// 収まる丸みは必ず作れて理論値と合い、収まらない丸みは必ず断る。
#[test]
fn random_rims_are_made_exactly_when_they_fit() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(60, |s| s.parse().unwrap());
    let (mut made, mut refused, mut wrong) = (0, 0, vec![]);
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let base = match seed % 4 {
            0 => Base::Post(dice.roll(5.0, 7.0)),
            1 => Base::Slope([dice.roll(-0.6, 0.6), dice.roll(-0.6, 0.6), 5.0]),
            2 => Base::Ball(dice.roll(6.0, 8.0)),
            _ => Base::Spire(dice.roll(5.0, 7.0), dice.roll(-0.3, 0.3)),
        };
        let (rho, aside, r) = (dice.roll(0.8, 3.0), dice.roll(0.0, 1.5), dice.roll(0.1, 3.5));
        for (body, edge, side) in joined(base, rho, aside) {
            let about = format!("種 {seed} {side}: {base:?} 太さ {rho} ずれ {aside} 半径 {r}");
            // ほとんど境目の形は、どちらに転んでもよい
            let room = room(base, rho, aside, r, side);
            if room.abs() < 0.02 {
                continue;
            }
            let fits = room > 0.0;
            match (blend(&body, &[edge], r, Kind::Round), fits) {
                (Ok((out, _)), true) => {
                    let expected = volume(&body) + side * rolled(base, rho, aside, r, side);
                    let own = volume(&out);
                    if (own - expected).abs() > 1e-7 * expected {
                        wrong.push(format!("{about}: {own} != {expected}"));
                    }
                    let mesh = mesh(&out, 0.05).unwrap();
                    assert_watertight(&mesh);
                    // 弦の離れ × 表面積より近い
                    let slack = 0.05 * mesh_area(&mesh);
                    if (mesh_volume(&mesh) - own).abs() > slack {
                        wrong.push(format!("{about}: メッシュ {} != {own}", mesh_volume(&mesh)));
                    }
                    made += 1;
                }
                (Err(Error::Unsupported(_)), false) => refused += 1,
                (Err(e), true) => wrong.push(format!("{about}: 収まるのに断った: {e}")),
                (Err(e), false) => wrong.push(format!("{about}: 断り方が違う: {e}")),
                (Ok(_), false) => wrong.push(format!("{about}: 収まらないのに作った")),
            }
        }
    }
    println!("作れた {made}・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
}

/// 丸めた形は、さらに切れる。対称な形を真ん中の平面で切れば、体積はちょうど半分になる。
#[test]
fn a_rounded_boss_can_be_cut_in_half() {
    let (base, rho, r) = (Base::Post(6.0), 2.5, 0.8);
    for (body, edge, side) in joined(base, rho, 0.0) {
        let (whole, _) = blend(&body, &[edge], r, Kind::Round).unwrap();
        for normal in [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]] {
            let x = [1.0, 0.0, 0.0];
            let plane = Frame::new([0.0; 3], x, cross(normal, x));
            let half = extrude(&plane, &[solid(rect([-20.0, -20.0], [40.0, 40.0]))], 0.0, 20.0)
                .unwrap()
                .0;
            let (cut, _) = boolean(Operation::Common, &[&whole, &half]).unwrap();
            assert_sound(
                &cut,
                (volume(&body) + side * rolled(base, rho, 0.0, r, side)) / 2.0,
            );
        }
    }
}

/// 縁が途中で切れていると、丸みはその面で行き止まりになる。先に丸めてから切った形と同じになる。
#[test]
fn a_rim_runs_out_at_a_cut() {
    for (base, rho, aside, r) in [
        (Base::Post(6.0), 2.5, 0.5, 0.8),
        (Base::Ball(7.0), 2.0, 1.2, 0.7),
        (Base::Spire(6.0, 0.2), 2.0, 0.5, 0.7),
    ] {
        for (body, edge, side) in joined(base, rho, aside) {
            let (whole, _) = blend(&body, &[edge], r, Kind::Round).unwrap();
            // 真ん中を通る平面と、脇を斜めに通る平面
            for (normal, far) in [
                ([0.0, 0.0, 1.0], 0.0),
                ([0.3, 0.5, 1.0], 0.9),
                ([0.5, -1.0, 0.2], 3.0),
            ] {
                let n = unit(normal);
                let x = sideways(n);
                let plane = Frame::new(scale(n, far), x, cross(n, x));
                let half = extrude(&plane, &[solid(rect([-30.0, -30.0], [60.0, 60.0]))], 0.0, 40.0);
                let half = half.unwrap().0;
                let (part, _) = boolean(Operation::Common, &[&body, &half]).unwrap();
                let (cut, _) = boolean(Operation::Common, &[&whole, &half]).unwrap();
                let rims = rims(&part, base, rho, aside);
                assert!(!rims.is_empty());
                let (out, _) = blend(&part, &rims, r, Kind::Round)
                    .unwrap_or_else(|e| panic!("{base:?} {side} {normal:?}: {e}"));
                assert_sound(&out, volume(&cut));
            }
        }
    }
}

/// 付け根の丸みの中に、別の小さな穴や出っ張りがあっても、黙って飲み込まない。穴は丸みの肉を貫き、出っ張りはその分だけ肉が減る。
#[test]
fn a_rounded_foot_never_swallows_its_neighbours() {
    let (base, thin) = (Base::Post(6.0), 0.3);
    let boss = &joined(base, 2.0, 0.0)[0].0;
    // 丸みに丸ごと入るもの 2 つと、縁だけ掛かるもの
    for (how, gap, r) in [
        (Operation::Cut, 0.7, 1.5),
        (Operation::Union, 0.7, 1.5),
        (Operation::Cut, 0.1, 0.4),
    ] {
        let high = 2.0 + thin + gap;
        let at = Frame::new([0.0, 0.0, high], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let pin = extrude(&at, &[solid(circle([0.0; 2], thin, TAU))], 1.0, 9.0)
            .unwrap()
            .0;
        let body = boolean(how, &[boss, &pin]).unwrap().0;
        let (out, _) = blend(&body, &[rim(&body, base, 2.0, 0.0)], r, Kind::Round).unwrap();
        let ring = |t: f64| {
            gauss_in(8, (0.0, thin), |s| {
                s * thickness(base, [2.0, 0.0, r, 1.0], [s * t.cos(), high + s * t.sin()])
            })
        };
        let inside = gauss_in(16, (0.0, TAU), ring);
        let expected = volume(&body) + rolled(base, 2.0, 0.0, r, 1.0) - inside;
        assert!(
            (volume(&out) - expected).abs() < 1e-5,
            "{} {expected}",
            volume(&out)
        );
        assert_sound(&out, volume(&out));
    }
}

/// スプラインの柱を斜めに切った口。壁に沿った長さと、壁からの深さで刻んで、球を転がした高さを足す。
#[test]
fn the_slanting_mouth_of_a_spline_post_is_rounded() {
    let (r, high) = (0.8, 9.0);
    let outline = blob([0.0; 2], &[6.0, 7.0, 5.5, 8.0, 6.5]);
    let Segment::Spline(chain) = &outline[0] else {
        panic!("スプライン")
    };
    let chain = chain.clone();
    let post = extrude(&flat(), &[solid(outline)], 0.0, 20.0).unwrap().0;
    let n = unit([0.3, 0.1, 1.0]);
    let slope = Frame::new([0.0, 0.0, high], sideways(n), cross(n, sideways(n)));
    let below = extrude(&slope, &[solid(rect([-20.0, -20.0], [40.0, 40.0]))], -20.0, 0.0);
    let body = boolean(Operation::Common, &[&post, &below.unwrap().0]).unwrap().0;
    let top = body.edges().iter().position(|e| e.point(0.0)[2] > 1.0).unwrap();
    let (out, _) = blend(&body, &[EdgeId(top as u32)], r, Kind::Round).unwrap();

    let level = |p: P2| high - (n[0] * p[0] + n[1] * p[1]) / n[2];
    // 壁の x の所から、深さ d だけ入った点
    let inside = |x: f64, d: f64| {
        let [a, b] = chain.tangent(x);
        along2(chain.point(x), [-b, a], d)
    };
    let lost = |x: f64, p: P2| {
        let ball = |x: f64| {
            let c = inside(x, r);
            r / n[2] - level(c) - (r * r - distance2(c, p).powi(2)).max(0.0).sqrt()
        };
        // 点に届く球の範囲。曲がりの内側では、壁に沿って半径の何倍も離れた球まで届く
        let reach = |sign: f64| {
            let far = |by: f64| distance2(inside(x + sign * by, r), p) - r;
            sign * bisect(far, 0.0, 4.0 * r, true)
        };
        lowest(ball, (x + reach(-1.0), x + reach(1.0))) + level(p)
    };
    let strip = |x: f64| {
        let speed = norm2(chain.velocity(x));
        // 切り口に触れる球の中心が、壁からちょうど r になる深さまで
        let left = |d: f64| {
            let p = inside(x, d);
            let c = [p[0] - r * n[0], p[1] - r * n[1]];
            let near = chain.nearest(c);
            cross2(near.along, sub2(c, near.at)) - r
        };
        let end = bisect(left, 0.0, 2.0 * r, true);
        gauss_in(4, (0.0, end.sqrt()), |w| {
            let d = w * w;
            lost(x, inside(x, d)) * (1.0 - chain.curvature(x) * d) * speed * 2.0 * w
        })
    };
    let removed: f64 = chain
        .starts()
        .windows(2)
        .map(|w| gauss_in(6, (w[0], w[1]), strip))
        .sum();
    assert_sound(&out, volume(&body) - removed);
}
