//! 倒した壁どうしが食い込む抜き勾配。体積は、高さごとの切り口の面積（カーネルを使わずに求める）を積分して比べる。

mod common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Region, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::taper::taper;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, FaceId};
use common::*;

/// 0 から `to` までの積分。切り口の面積は、つながりの変わる高さの間では 2 次式なので、シンプソンの公式が正確。変わる高さは半分に
/// 割って追い詰める。
fn integral(f: &dyn Fn(f64) -> f64, to: f64) -> f64 {
    fn part(f: &dyn Fn(f64) -> f64, a: [f64; 2], m: [f64; 2], b: [f64; 2], depth: u32) -> f64 {
        let on = |x: f64| [x, f(x)];
        let (l, r) = (on((a[0] + m[0]) / 2.0), on((m[0] + b[0]) / 2.0));
        let simpson =
            |a: [f64; 2], m: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (a[1] + 4.0 * m[1] + b[1]) / 6.0;
        let halves = simpson(a, l, m) + simpson(m, r, b);
        match depth == 0 || (halves - simpson(a, m, b)).abs() < 1e-10 * (1.0 + halves.abs()) {
            true => halves,
            false => part(f, a, l, m, depth - 1) + part(f, m, r, b, depth - 1),
        }
    }
    // 粗い所だけを見て「2 次式だ」と早合点しないように、初めから分けておく
    const PARTS: usize = 16;
    let on = |x: f64| [x, f(x)];
    let step = to / PARTS as f64;
    let parts = (0..PARTS).map(|k| {
        let a = step * k as f64;
        part(f, on(a), on(a + step / 2.0), on(a + step), 30)
    });
    parts.sum()
}

/// へこんだ角のある、でたらめな多角形の柱を倒す。上の口が残れば必ず作れて体積が合い、残らなければ必ず断る。
#[test]
fn concave_posts_are_drafted_exactly() {
    const HEIGHT: f64 = 12.0;
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(300, |s| s.parse().unwrap());
    try_all(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let n = dice.roll(4.0, 9.99) as usize;
        let corner = |k: usize| {
            let r = dice.roll(2.0, 12.0);
            let a = TAU * (k as f64 + dice.roll(0.0, 0.7)) / n as f64;
            [r * a.cos(), r * a.sin()]
        };
        let corners: Vec<P2> = (0..n).map(corner).collect();
        if !holds(&corners, [0.0; 2], 0.1) {
            return;
        }
        let rate = dice.roll(0.02, 0.3);
        let split = dice.roll(0.1, 0.9) * HEIGHT;
        let body = extrude(&tilted(), &[solid(polygon(&corners))], 0.0, HEIGHT)
            .unwrap()
            .0;
        let sides: Vec<FaceId> = (0..n as u32).map(FaceId).collect();
        // 中立面が下・途中にあるときの、内へ倒す形と外へ倒す形
        for (below, angle) in [(0.0, rate), (0.0, -rate), (split, rate), (split, -rate)] {
            let corners = &corners;
            let area = |grows: bool| move |h: f64| moved_area(corners, h * rate, grows);
            let grows = angle < 0.0;
            let above = HEIGHT - below;
            let wanted = integral(&area(grows), above) + integral(&area(!grows), below);
            // 口の残らない側があるか
            let least = if grows { below } else { above };
            let mouth = moved_area(corners, least * rate, false);
            let name = format!("種 {seed} 角 {n} 傾き {angle} 中立面 {below}");
            match taper(&body, &sides, &level(below), angle.atan()) {
                Ok((out, _)) if mouth > 0.0 => {
                    tally.made += 1;
                    if (volume(&out) - wanted).abs() > 1e-7 * wanted {
                        tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                    }
                }
                Err(Error::Unsupported(_)) if mouth < 1e-6 => tally.refused += 1,
                out => tally
                    .wrong
                    .push(format!("{name}: 口 {mouth}: {:?}", out.map(|o| volume(&o.0)))),
            }
        }
    });
}

fn level(z: f64) -> Frame {
    tilted().moved_to(tilted().point([0.0; 2], z))
}

/// 立っている面。
fn upright(body: &Body) -> Vec<FaceId> {
    let is_upright = |f: &FaceId| {
        let surface = &body.faces()[f.index()].surface;
        dot(surface.normal(body.point_on(*f)), tilted().z).abs() < 0.5
    };
    (0..body.faces().len() as u32)
        .map(FaceId)
        .filter(is_upright)
        .collect()
}

/// 段やひさしのある、箱を積んだ形。どの高さの切り口も、その高さの分だけ縮む（広がる）。
#[test]
fn stacked_boxes_are_drafted_exactly() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(150, |s| s.parse().unwrap());
    try_all(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let mut tries = (0..100).map(|_| Blocks::random(&mut dice));
        let Some(blocks) = tries.find(Blocks::is_plain) else {
            return;
        };
        let rate = dice.roll(0.02, 0.4);
        let Some(body) = blocks.body() else { return };
        let stops = &blocks.stops[2];
        // 上と下の端の段が空なら、ふたの高さが変わる
        let is_used = |k: usize| blocks.full.iter().flatten().any(|row| row[k]);
        if ![0, SIDE - 1].into_iter().all(is_used) {
            return;
        }
        let split = dice.roll(0.1, 0.9) * stops[SIDE];
        for (neutral, grows) in [(0.0, false), (0.0, true), (split, false), (split, true)] {
            let slice = |z: f64| blocks.moved_slice(z, (z - neutral).abs() * rate, (z > neutral) == grows);
            let mut heights = stops.clone();
            heights.push(neutral);
            heights.sort_by(f64::total_cmp);
            let part = |w: &[f64]| {
                // 段の境をまたがないように、内側だけを見る
                let inside = |h: f64| slice((w[0] + h).clamp(w[0] + 1e-12, w[1] - 1e-12));
                if w[1] - w[0] < 1e-9 {
                    0.0
                } else {
                    integral(&inside, w[1] - w[0])
                }
            };
            let wanted: f64 = heights.windows(2).map(part).sum();
            let least = slice(1e-9).min(slice(stops[SIDE] - 1e-9));
            let name = format!("種 {seed} 傾き {rate} 中立面 {neutral} 外へ {grows}");
            let angle = if grows { -rate } else { rate };
            match taper(&body, &upright(&body), &level(neutral), angle.atan()) {
                Ok((out, _)) if least > 0.0 => {
                    tally.made += 1;
                    if (volume(&out) - wanted).abs() > 1e-6 * wanted {
                        tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                    }
                }
                Err(Error::Unsupported(_)) if least < 1e-6 => tally.refused += 1,
                out => tally.wrong.push(format!(
                    "{name}: 端 {least}: {:?} != {wanted}",
                    out.map(|o| volume(&o.0))
                )),
            }
        }
    });
}

/// 太さ `foot` の足が付いた L。
fn ell(foot: f64) -> [P2; 6] {
    [
        [0.0, 0.0],
        [30.0, 0.0],
        [30.0, foot],
        [12.0, foot],
        [12.0, 20.0],
        [0.0, 20.0],
    ]
}

/// できた形が、メッシュにしても破れず、体積が合うか。
fn assert_drafted(body: &Body, wanted: f64) {
    let v = volume(body);
    assert!((v - wanted).abs() < 1e-7 * wanted, "{v} != {wanted}");
    let fine = mesh(body, 0.005).unwrap();
    assert_watertight(&fine);
    assert!(
        (mesh_volume(&fine) - v).abs() < 2e-3 * v,
        "{} != {v}",
        mesh_volume(&fine)
    );
}

/// 勾配付きの押し出しで、足の壁どうしが途中で出会う。足だけが低くなる。
#[test]
fn a_thin_foot_ends_in_a_ridge() {
    let (rate, height) = (0.3, 12.0);
    let corners = ell(4.0);
    let (made, origins) =
        extrude_tapered(&tilted(), &[solid(polygon(&corners))], height, f64::atan(rate)).unwrap();
    assert_drafted(
        &made,
        integral(&|h| moved_area(&corners, h * rate, false), height),
    );
    assert_eq!(origins.len(), made.faces().len());
}

/// 大きな丸み（半径は動く長さより大きい）と丸穴があっても、残りの壁の食い込みは直る。
#[test]
fn rounds_and_holes_lean_along() {
    let (rate, height, r, a) = (0.2, 12.0, 6.0, 1.0);
    let corners = ell(4.0);
    // 左の 2 つの角を丸める
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let round = |center: P2, start: f64| Segment::Arc {
        center,
        radius: r,
        start,
        sweep: FRAC_PI_2,
    };
    let outer: Loop = vec![
        line([r, 0.0], corners[1]),
        line(corners[1], corners[2]),
        line(corners[2], corners[3]),
        line(corners[3], corners[4]),
        line(corners[4], [r, 20.0]),
        round([r, 20.0 - r], FRAC_PI_2),
        line([0.0, 20.0 - r], [0.0, r]),
        round([r, r], PI),
    ];
    let holes = vec![circle([6.0, 10.0], a, -TAU)];
    let made = extrude_tapered(&tilted(), &[Region { outer, holes }], height, f64::atan(rate))
        .unwrap()
        .0;
    let area = |h: f64| {
        let d = h * rate;
        moved_area(&corners, d, false) - 2.0 * (1.0 - PI / 4.0) * (r - d).powi(2) - PI * (a + d).powi(2)
    };
    assert_drafted(&made, integral(&area, height));
}

/// 足の片側だけを倒しても、足は使い切られる。倒した平面が、足の先で反対側の壁と出会う。
#[test]
fn one_wall_may_use_up_a_foot() {
    let (rate, height, foot) = (0.5, 12.0, 4.0);
    let body = extrude(&tilted(), &[solid(polygon(&ell(foot)))], 0.0, height)
        .unwrap()
        .0;
    // 外形の 3 番目の要素が、足の上の壁
    let (made, from) = taper(&body, &[FaceId(2)], &level(0.0), f64::atan(rate)).unwrap();
    // 足の切り口は 18 × (4 − h/2)。高さ 8 で無くなる
    let wanted = 12.0 * 20.0 * height + 18.0 * foot * (foot / rate) / 2.0;
    assert_drafted(&made, wanted);
    assert!(from.contains(&FaceId(2)));
    // 中立面が途中にあれば、下では足が太る
    let made = taper(&body, &[FaceId(2)], &level(2.0), f64::atan(rate))
        .unwrap()
        .0;
    let grown = 18.0 * (foot + 2.0 * rate / 2.0) * 2.0;
    let left = 18.0 * foot * (foot / rate) / 2.0;
    assert_drafted(&made, 12.0 * 20.0 * height + grown + left);
}

/// 外へ広がる押し出しで、四角い窓は途中で閉じる。外形は、頼んだ高さまで届く。
#[test]
fn a_window_may_close_on_the_way() {
    let (rate, height) = (0.25, 12.0);
    let window = [[4.0, 5.0], [7.0, 5.0], [7.0, 15.0], [4.0, 15.0]];
    let outer = ell(6.0);
    let hole = window.into_iter().rev().collect::<Vec<P2>>();
    let region = Region {
        outer: polygon(&outer),
        holes: vec![polygon(&hole)],
    };
    let made = extrude_tapered(&tilted(), &[region], height, f64::atan(-rate))
        .unwrap()
        .0;
    let area = |h: f64| moved_area(&outer, h * rate, true) - moved_area(&window, h * rate, false);
    assert_drafted(&made, integral(&area, height));
}

/// 外形のほうが途中で閉じる形は、頼まれた高さまで届かないので断る。
#[test]
fn a_post_that_closes_is_refused() {
    for corners in [
        [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
        [[0.0, 0.0], [9.0, 0.0], [9.0, 4.0], [0.0, 4.0]],
    ] {
        let made = extrude_tapered(&tilted(), &[solid(polygon(&corners))], 12.0, f64::atan(0.25));
        assert!(matches!(made, Err(Error::Unsupported(_))));
    }
}

/// 角ごとに半径の違う丸みを付けた多角形。半径 0 の角は丸めない。
struct Rounded {
    corners: Vec<P2>,
    radii: Vec<f64>,
}

impl Rounded {
    /// 角の前後の辺の向き。
    fn ways(&self, i: usize) -> [P2; 2] {
        let n = self.corners.len();
        let [a, b, c] = [i + n - 1, i, i + 1].map(|k| self.corners[k % n]);
        [[a, b], [b, c]].map(|[a, b]| unit2([b[0] - a[0], b[1] - a[1]]))
    }

    /// 角での曲がり（出っ張りなら正）。
    fn turn(&self, i: usize) -> f64 {
        let [u, v] = self.ways(i);
        f64::atan2(u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1])
    }

    /// 壁を材料の側へ `d` だけ動かしたときの半径。使い切ると 0。
    fn radius(&self, i: usize, d: f64) -> f64 {
        match self.radii[i] {
            r if r > 0.0 => (r - d * self.turn(i).signum()).max(0.0),
            _ => 0.0,
        }
    }

    fn outline(&self) -> Loop {
        let n = self.corners.len();
        let ends: Vec<[P2; 2]> = (0..n)
            .map(|i| {
                let ([u, v], c) = (self.ways(i), self.corners[i]);
                let t = self.radii[i] * (self.turn(i).abs() / 2.0).tan();
                [
                    [c[0] - u[0] * t, c[1] - u[1] * t],
                    [c[0] + v[0] * t, c[1] + v[1] * t],
                ]
            })
            .collect();
        let mut out = Loop::new();
        for i in 0..n {
            if self.radii[i] > 0.0 {
                let ([u, _], turn) = (self.ways(i), self.turn(i));
                let r = self.radii[i] * turn.signum();
                let [x, y] = ends[i][0];
                out.push(Segment::Arc {
                    center: [x - u[1] * r, y + u[0] * r],
                    radius: r.abs(),
                    start: f64::atan2(-u[0] * r, u[1] * r),
                    sweep: turn,
                });
            }
            out.push(Segment::Line {
                start: ends[i][1],
                end: ends[(i + 1) % n][0],
            });
        }
        out
    }

    /// 壁を材料の側へ `d` だけ動かした切り口の面積。
    fn area(&self, d: f64) -> f64 {
        let saved = |i: usize| {
            let (turn, r) = (self.turn(i), self.radius(i, d));
            turn.signum() * ((turn / 2.0).abs().tan() - (turn / 2.0).abs()) * r * r
        };
        let sharp = moved_area(&self.corners, d.abs(), d < 0.0);
        sharp - (0..self.corners.len()).map(saved).sum::<f64>()
    }

    /// `d` だけ動かしても、どの辺も両端の丸みの分より長く、離れた辺どうしがぶつからないか（ぶつかると [`Self::area`] は当てはまらない）。
    fn is_plain(&self, d: f64) -> bool {
        let n = self.corners.len();
        let half = |i: usize| (self.turn(i) / 2.0).tan();
        let has_room = (0..n).all(|i| {
            let j = (i + 1) % n;
            let ([a, b], own) = ([self.corners[i], self.corners[j]], half(i) + half(j));
            let length = f64::hypot(b[0] - a[0], b[1] - a[1]) - d * own;
            let used = [i, j].map(|k| self.radius(k, d) * half(k).abs());
            length > used[0] + used[1] + 0.05
        });
        let moved: Vec<P2> = (0..n)
            .map(|i| {
                let ([u, _], c) = (self.ways(i), self.corners[i]);
                let along = d * half(i);
                [c[0] - u[1] * d + u[0] * along, c[1] + u[0] * d + u[1] * along]
            })
            .collect();
        let apart = |i: usize, j: usize| {
            let [a, b] = [i, j].map(|k| [moved[k], moved[(k + 1) % n]]);
            let near = a.map(|p| gap(p, b)).into_iter().chain(b.map(|p| gap(p, a)));
            near.fold(f64::INFINITY, f64::min) > 0.05 && !crosses(a, b)
        };
        let far = |i: usize, j: usize| (i + 1) % n != j && (j + 1) % n != i;
        has_room && (0..n).all(|i| (0..i).all(|j| !far(i, j) || apart(i, j)))
    }
}

fn crosses([a, b]: [P2; 2], [c, d]: [P2; 2]) -> bool {
    let side = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]) > 0.0;
    side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
}

/// 丸みのどれかを途中で使い切る倒し方を、中立面が下にあるときと途中（`split`）にあるとき、内へと外へで試す。作れるはずの形だけを選ぶので、
/// どれも作れて、体積が合わなければならない。
fn use_up(seed: u64, shape: &Rounded, rate: f64, split: f64, tally: &mut Tally) {
    const HEIGHT: f64 = 12.0;
    let n = shape.corners.len();
    for (below, slope) in [(0.0, rate), (0.0, -rate), (split, rate), (split, -rate)] {
        // 下の端・上の端での、動く長さ
        let ends = [-below * slope, (HEIGHT - below) * slope];
        let steps = (0..=24).map(|k| ends[0] + (ends[1] - ends[0]) * f64::from(k) / 24.0);
        let is_used = |i: usize| shape.radii[i] > 0.0 && ends.iter().any(|&d| shape.radius(i, d) == 0.0);
        if !holds(&shape.corners, [0.0; 2], 0.1)
            || !steps.into_iter().all(|d| shape.is_plain(d))
            || !(0..n).any(is_used)
        {
            continue;
        }
        let outline = shape.outline();
        let count = outline.len() as u32;
        let body = extrude(&tilted(), &[solid(outline)], 0.0, HEIGHT).unwrap().0;
        let sides: Vec<FaceId> = (0..count).map(FaceId).collect();
        let wanted = integral(&|h| shape.area(h * slope), HEIGHT - below)
            + integral(&|h| shape.area(-h * slope), below);
        let turns: Vec<f64> = (0..n).map(|i| shape.turn(i)).collect();
        let name = format!(
            "種 {seed} 傾き {slope} 中立面 {below} 丸み {:?} 曲がり {turns:?}",
            shape.radii
        );
        match taper(&body, &sides, &level(below), f64::atan(slope)) {
            Ok((out, _)) => {
                tally.made += 1;
                if (volume(&out) - wanted).abs() > 1e-7 * wanted {
                    tally.wrong.push(format!("{name}: {} != {wanted}", volume(&out)));
                }
            }
            Err(e) => tally.wrong.push(format!("{name}: {e:?} != {wanted}")),
        }
    }
}

/// 角の丸みを途中で使い切る、でたらめな多角形の柱。出っ張った角の丸みは細くなる側で、へこんだ角の丸みは太くなる側で無くなる。
#[test]
fn rounds_are_used_up_on_the_way() {
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(300, |s| s.parse().unwrap());
    let [made, _] = try_each(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let n = dice.roll(3.0, 7.99) as usize;
        let corner = |k: usize| {
            let r = dice.roll(6.0, 20.0);
            let a = TAU * (k as f64 + dice.roll(0.0, 0.7)) / n as f64;
            [r * a.cos(), r * a.sin()]
        };
        let corners: Vec<P2> = (0..n).map(corner).collect();
        let radii = (0..n).map(|_| dice.roll(-0.5, 3.0).max(0.0)).collect();
        let shape = Rounded { corners, radii };
        let rate = dice.roll(0.05, 0.35);
        let split = dice.roll(1.2, 10.8);
        use_up(seed, &shape, rate, split, tally);
    });
    assert!(made > 100, "{made}");
}

/// 上と同じことを、ほとんど接する面のある形でする: まっすぐに近い角・直角に近い角・ごく短い弧。
#[test]
fn nearly_flat_corners_and_tiny_rounds_are_used_up() {
    /// 曲がり（rad）と弧の長さ（mm）は、これより小さくしない。下回ると、断る組が 3 % ほど出る（`docs/PLAN.md` 7.1 章）
    const LEAST: f64 = 1e-3;
    let seeds = std::env::var("AGENTCAD_SEEDS").map_or(300, |s| s.parse().unwrap());
    let [made, _] = try_each(seeds, |seed, tally| {
        let mut dice = Dice::of(seed);
        let mut slight = |least: f64, most: f64| {
            let sign = if dice.roll(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
            sign * 10f64.powf(dice.roll(least.log10(), most.log10()))
        };
        // 角が直角からわずかにずれた四角。辺の途中に、ほとんどまっすぐな角を足す
        let (w, h) = (16.0, 12.0);
        let square = [
            [-w, -h],
            [0.0, -h],
            [w, -h],
            [w, 0.0],
            [w, h],
            [0.0, h],
            [-w, h],
            [-w, 0.0],
        ];
        let corners: Vec<P2> = square
            .into_iter()
            .map(|p| p.map(|v| v + slight(1e-3, 0.3)))
            .collect();
        let radii = corners.iter().map(|_| slight(1e-3, 3.0).max(0.0)).collect();
        let mut shape = Rounded { corners, radii };
        let turns: Vec<f64> = (0..shape.radii.len()).map(|i| shape.turn(i).abs()).collect();
        if turns.iter().any(|&turn| turn < LEAST) {
            return;
        }
        for (r, turn) in shape.radii.iter_mut().zip(turns) {
            if *r * turn < LEAST {
                *r = 0.0;
            }
        }
        let (rate, split) = (dice.roll(0.05, 0.35), dice.roll(1.2, 10.8));
        use_up(seed, &shape, rate, split, tally);
    });
    assert!(made > 100, "{made}");
}

/// 角の丸み 1 つ分の、角のある形との面積の差。壁が `d` 動くと半径が減り、使い切ると 0。
fn saved(r: f64, d: f64) -> f64 {
    (1.0 - PI / 4.0) * (r - d).max(0.0).powi(2)
}

/// 4 つの角の半径が違えば、使い切る高さも違う。
#[test]
fn each_corner_turns_sharp_at_its_own_height() {
    let (rate, height) = (0.25, 12.0);
    let shape = Rounded {
        corners: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 14.0], [0.0, 14.0]],
        radii: vec![0.5, 1.0, 2.0, 5.0],
    };
    let (made, origins) =
        extrude_tapered(&tilted(), &[solid(shape.outline())], height, f64::atan(rate)).unwrap();
    let area = |h: f64| {
        let d = h * rate;
        let rounds: f64 = shape.radii.iter().map(|&r| saved(r, d)).sum();
        (20.0 - 2.0 * d) * (14.0 - 2.0 * d) - rounds
    };
    assert_drafted(&made, integral(&area, height));
    // 丸みの 4 枚とも、円すいとして残る
    let is_cone = |f: &&agentcad_brep::topo::Face| matches!(f.surface, Surface::Cone(_));
    assert_eq!(made.faces().iter().filter(is_cone).count(), 4);
    assert_eq!(origins.len(), made.faces().len());
}

/// 細い足の先の丸みは、足が尾根になるより先に使い切られる。
#[test]
fn a_rounded_foot_turns_sharp_and_then_ends_in_a_ridge() {
    let (rate, height, r) = (0.3, 12.0, 1.0);
    let corners = ell(4.0).to_vec();
    let shape = Rounded {
        corners: corners.clone(),
        radii: vec![0.0, r, r, 0.0, 0.0, 0.0],
    };
    let made = extrude_tapered(&tilted(), &[solid(shape.outline())], height, f64::atan(rate))
        .unwrap()
        .0;
    let area = |h: f64| moved_area(&corners, h * rate, false) - 2.0 * saved(r, h * rate);
    assert_drafted(&made, integral(&area, height));
}

/// 先が半円の足は、尾根になる高さと、丸みを使い切る高さが同じ。
#[test]
fn a_foot_with_a_round_end_closes_all_at_once() {
    let (rate, height, r) = (0.3, 12.0, 2.0);
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let outline = vec![
        line([0.0, 0.0], [28.0, 0.0]),
        Segment::Arc {
            center: [28.0, r],
            radius: r,
            start: -FRAC_PI_2,
            sweep: PI,
        },
        line([28.0, 2.0 * r], [12.0, 2.0 * r]),
        line([12.0, 2.0 * r], [12.0, 20.0]),
        line([12.0, 20.0], [0.0, 20.0]),
        line([0.0, 20.0], [0.0, 0.0]),
    ];
    let made = extrude_tapered(&tilted(), &[solid(outline)], height, f64::atan(rate))
        .unwrap()
        .0;
    let area = |h: f64| {
        let d = h * rate;
        let left = (r - d).max(0.0);
        (12.0 - 2.0 * d) * (20.0 - 2.0 * d) + (16.0 + d) * 2.0 * left + PI / 2.0 * left * left
    };
    assert_drafted(&made, integral(&area, height));
}

/// 外へ広がる形では、丸穴と長丸の穴が途中で閉じ、へこんだ角の丸みが使い切られる。中立面が途中にあっても同じ。
#[test]
fn round_holes_may_close_on_the_way() {
    let (rate, height) = (0.25, 12.0);
    let (hole, slot, long, fillet) = (1.0, 1.5, 4.0, 0.8);
    let corners = ell(6.0).to_vec();
    let shape = Rounded {
        corners: corners.clone(),
        radii: vec![0.0, 0.0, 0.0, fillet, 0.0, 0.0],
    };
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let half = |center: P2, start: f64| Segment::Arc {
        center,
        radius: slot,
        start,
        sweep: -PI,
    };
    let slotted: Loop = vec![
        line([4.0, 10.0 + slot], [4.0 + long, 10.0 + slot]),
        half([4.0 + long, 10.0], FRAC_PI_2),
        line([4.0 + long, 10.0 - slot], [4.0, 10.0 - slot]),
        half([4.0, 10.0], -FRAC_PI_2),
    ];
    let region = Region {
        outer: shape.outline(),
        holes: vec![circle([6.0, 16.0], hole, -TAU), slotted],
    };
    // 壁が外へ d 動いたときの切り口。へこんだ角の丸みは、材料を足している
    let area = |d: f64| {
        let [hole, slot] = [hole, slot].map(|r| (r - d).max(0.0));
        let outer = moved_area(&corners, d.abs(), d > 0.0) + saved(fillet, d);
        outer - PI * hole * hole - PI * slot * slot - 2.0 * long * slot
    };
    let made = extrude_tapered(&tilted(), std::slice::from_ref(&region), height, f64::atan(-rate))
        .unwrap()
        .0;
    assert_drafted(&made, integral(&|h| area(h * rate), height));

    let (body, below) = (extrude(&tilted(), &[region], 0.0, height).unwrap().0, 3.0);
    let made = taper(&body, &upright(&body), &level(below), f64::atan(-rate))
        .unwrap()
        .0;
    let wanted = integral(&|h| area(h * rate), height - below) + integral(&|h| area(-h * rate), below);
    assert_drafted(&made, wanted);
}

/// 丸い柱は、頂点から先に何も残らない。頼まれた高さまで届かないので断る。
#[test]
fn a_round_post_that_closes_is_refused() {
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let half = |center: P2, start: f64| Segment::Arc {
        center,
        radius: 2.0,
        start,
        sweep: PI,
    };
    let long = vec![
        line([0.0, -2.0], [9.0, -2.0]),
        half([9.0, 0.0], -FRAC_PI_2),
        line([9.0, 2.0], [0.0, 2.0]),
        half([0.0, 0.0], FRAC_PI_2),
    ];
    for outline in [circle([0.0, 0.0], 2.0, TAU), long] {
        let made = extrude_tapered(&tilted(), &[solid(outline)], 12.0, f64::atan(0.25));
        assert!(matches!(made, Err(Error::Unsupported(_))), "{made:?}");
    }
}

/// 頼んだ高さが、ちょうど足の尾根の高さ。足のくさびどうしが、上の面の上の 1 本の線で触れる。
#[test]
fn a_foot_may_end_exactly_at_the_top() {
    let corners = ell(4.0);
    for rate in [0.3, 0.25] {
        let height = 2.0 / rate;
        let made = extrude_tapered(&tilted(), &[solid(polygon(&corners))], height, f64::atan(rate));
        let area = |h: f64| moved_area(&corners, h * rate, false);
        assert_drafted(&made.unwrap().0, integral(&area, height));
    }
}

/// 半周を超える丸み（首の付いた玉）は、使い切った先の形がまだ作れないので断る。
#[test]
fn a_round_beyond_half_a_turn_is_not_used_up() {
    let line = |start: P2, end: P2| Segment::Line { start, end };
    let (r, lean) = (1.5, 0.5_f64);
    // 玉の両側から、傾き `lean` で細くなる首
    let side = |y: f64| [26.0 - r * lean.sin(), 5.0 + y * r * lean.cos()];
    let root = |y: f64| {
        let p = side(y);
        [p[0] - 1.0, p[1] - y * lean.tan()]
    };
    let ball = Segment::Arc {
        center: [26.0, 5.0],
        radius: r,
        start: -FRAC_PI_2 - lean,
        sweep: PI + 2.0 * lean,
    };
    let wall = root(1.0)[0];
    let outline = vec![
        line([0.0, 0.0], [wall, 0.0]),
        line([wall, 0.0], root(-1.0)),
        line(root(-1.0), side(-1.0)),
        ball,
        line(side(1.0), root(1.0)),
        line(root(1.0), [wall, 20.0]),
        line([wall, 20.0], [0.0, 20.0]),
        line([0.0, 20.0], [0.0, 0.0]),
    ];
    let made = extrude_tapered(&tilted(), &[solid(outline)], 12.0, f64::atan(0.3));
    assert!(matches!(made, Err(Error::Unsupported(_))), "{made:?}");
}
