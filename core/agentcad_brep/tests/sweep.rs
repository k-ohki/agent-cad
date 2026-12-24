//! スイープ。断面の点は経路をずらした線の長さだけ動くので、体積は「断面積 × 重心の通る長さ」になる（角が直線どうしのとき）。

mod common;

use std::f64::consts::{PI, TAU};

use agentcad_brep::error::{Error, Result};
use agentcad_brep::geom::section::{reversed, Loop, Region, Segment};
use agentcad_brep::geom::Chain;
use agentcad_brep::math::*;
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::sweep::sweep;
use agentcad_brep::query::mass::volume;
use agentcad_brep::step;
use agentcad_brep::topo::Body;
use common::*;

/// 今の位置と向きから、線と円弧を継ぎ足して経路を描く。
struct Pen {
    at: P2,
    heading: f64,
    path: Vec<Segment>,
}

impl Pen {
    fn new() -> Pen {
        Pen {
            at: [3.0, -2.0],
            heading: 0.4,
            path: vec![],
        }
    }

    fn turn(mut self, angle: f64) -> Pen {
        self.heading += angle;
        self
    }

    fn line(mut self, length: f64) -> Pen {
        let (sin, cos) = self.heading.sin_cos();
        let end = [self.at[0] + length * cos, self.at[1] + length * sin];
        self.path.push(Segment::Line { start: self.at, end });
        self.at = end;
        self
    }

    /// `sweep` が正なら左へ曲がる。
    fn arc(mut self, radius: f64, sweep: f64) -> Pen {
        let side = sweep.signum();
        let (sin, cos) = self.heading.sin_cos();
        let arc = Segment::Arc {
            center: [self.at[0] - side * radius * sin, self.at[1] + side * radius * cos],
            radius,
            start: self.heading - side * PI / 2.0,
            sweep,
        };
        self.at = arc.point(1.0);
        self.heading += sweep;
        self.path.push(arc);
        self
    }

    /// 経路の始まりに立てた断面 (左へ, 上へ) を掃引する。
    fn sweep(&self, regions: &[Region]) -> Result<Body> {
        let ground = tilted();
        let first = &self.path[0];
        let (p, q) = (first.point(0.0), first.point(1e-7));
        let ahead = unit(sub(ground.point(q, 0.0), ground.point(p, 0.0)));
        let ahead = match *first {
            Segment::Line { .. } => ahead,
            Segment::Arc { center, sweep: s, .. } => unit(cross(
                ground.z,
                scale(sub(ground.point(p, 0.0), ground.point(center, 0.0)), s.signum()),
            )),
            Segment::Spline(_) => panic!("経路にスプラインは使わない"),
        };
        let left = cross(ground.z, ahead);
        let plane = Frame::new(ground.point(p, 0.0), left, ground.z);
        sweep(&plane, regions, &ground, &self.path).map(|made| made.0)
    }

    fn body(&self, regions: &[Region]) -> Body {
        self.sweep(regions)
            .unwrap_or_else(|e| panic!("{e}\n{:?}", self.path))
    }
}

/// 重心が (0.5, 0.25)、面積 6 の L 字に近い断面と、丸い断面。
fn sections() -> [(Loop, f64, f64); 3] {
    [
        (rect([-1.0, -1.0], [3.0, 2.0]), 6.0, 0.5),
        (polygon(&[[-1.0, 0.0], [2.0, -1.0], [2.0, 2.0]]), 4.5, 1.0),
        (circle([0.3, 0.2], 1.5, TAU), PI * 2.25, 0.3),
    ]
}

#[test]
fn smooth_paths() {
    for (outline, area, a) in sections() {
        let length = 10.0 + (8.0 - a) * 1.2 + 5.0 + (6.0 + a) * 2.0;
        let pen = Pen::new().line(10.0).arc(8.0, 1.2).line(5.0).arc(6.0, -2.0);
        assert_sound(&pen.body(&[solid(outline.clone())]), area * length);
        let pen = Pen::new().arc(6.0, -2.0).arc(8.0, 1.2);
        let length = (8.0 - a) * 1.2 + (6.0 + a) * 2.0;
        assert_sound(&pen.body(&[solid(outline.clone())]), area * length);
        // 閉じた経路（競技場の形と、円）
        let pen = Pen::new().line(10.0).arc(8.0, PI).line(10.0).arc(8.0, PI);
        assert_sound(
            &pen.body(&[solid(outline.clone())]),
            area * (20.0 + TAU * (8.0 - a)),
        );
        for side in [1.0, -1.0] {
            let pen = Pen::new().arc(8.0, side * 2.0).arc(8.0, side * (TAU - 2.0));
            assert_sound(
                &pen.body(&[solid(outline.clone())]),
                area * TAU * (8.0 - side * a),
            );
        }
    }
}

#[test]
fn corners_between_lines_are_mitred() {
    for (outline, area, a) in sections() {
        let region = [solid(outline)];
        for turn in [0.01, 0.6, 1.5, -1.5, 2.2] {
            let length = 26.0 - 2.0 * a * (turn / 2.0f64).tan();
            let pen = Pen::new().line(14.0).turn(turn).line(12.0);
            assert_sound(&pen.body(&region), area * length);
        }
        let mut pen = Pen::new();
        for length in [20.0, 12.0, 20.0, 12.0] {
            pen = pen.line(length).turn(PI / 2.0);
        }
        assert_sound(&pen.body(&region), area * (64.0 - 8.0 * a));
    }
}

/// 角に円弧が入ると、重心だけでは決まらない。左へ a ずれた線の長さを、断面に沿って積分する。
#[test]
fn corners_with_arcs_follow_the_shifted_paths() {
    let (radius, bend) = (12.0, 1.1);
    for turn in [0.003f64, 0.15, -0.15, 0.6, -0.6] {
        let pen = Pen::new()
            .line(14.0)
            .turn(turn)
            .arc(radius, bend)
            .turn(turn)
            .line(14.0);
        // 角の点を原点、線を x 軸とすると、円の中心は (−R sin turn, R cos turn)
        let shifted = |a: f64| {
            let (r, h) = (radius - a, radius * turn.cos() - a);
            let x = -radius * turn.sin() + turn.signum() * (r * r - h * h).sqrt();
            let extra = (h / r).acos() - turn.abs();
            2.0 * (14.0 + x) + r * (bend - 2.0 * turn.signum() * extra)
        };
        // 半径 2 の円の断面: a = 2 sin s、幅 4 cos s
        let n = 2000;
        let total: f64 = (0..n)
            .map(|i| {
                let s = PI * ((f64::from(i) + 0.5) / f64::from(n) - 0.5);
                shifted(2.0 * s.sin()) * 8.0 * s.cos() * s.cos() * PI / f64::from(n)
            })
            .sum();
        let body = pen.body(&[solid(circle([0.0, 0.0], 2.0, TAU))]);
        assert!(
            (volume(&body) - total).abs() < 1e-7 * total,
            "{turn}: {} {total}",
            volume(&body)
        );
        assert_sound(&body, volume(&body));
        assert_eq!(body.faces().len(), 5);
        for (outline, ..) in sections() {
            let body = pen.body(&[solid(outline)]);
            assert_sound(&body, volume(&body));
        }
    }
    let pen = Pen::new()
        .arc(9.0, 1.0)
        .turn(0.3)
        .arc(15.0, 0.8)
        .turn(-0.4)
        .arc(8.0, -1.5);
    for (outline, ..) in sections() {
        let body = pen.body(&[solid(outline)]);
        assert_sound(&body, volume(&body));
    }
}

#[test]
fn a_pipe_with_a_bore_is_cut_like_any_other_solid() {
    let bore = reversed(&circle([0.0, 0.0], 1.0, TAU));
    let pipe = Region {
        outer: circle([0.0, 0.0], 2.0, TAU),
        holes: vec![bore],
    };
    let pen = Pen::new().line(10.0).arc(8.0, 1.2).turn(0.2).line(6.0);
    let body = pen.body(&[pipe]);
    assert_eq!(body.faces().len(), 8);
    // 横から箱と丸棒を当てる。角・つなぎ目をまたぐ所も切る
    let ground = tilted();
    for (i, s) in pen.path.iter().enumerate() {
        for (k, t) in [0.1, 0.5, 0.97].into_iter().enumerate() {
            let p = s.point(t);
            let tool = match (i + k) % 2 {
                0 => rect([p[0] - 0.7, p[1] - 0.4], [1.5, 6.0]),
                _ => circle([p[0] + 0.6, p[1] + 0.3], 1.3, TAU),
            };
            let tool = extrude(&ground, &[solid(tool)], -5.0, 0.7).unwrap().0;
            let of = |operation| {
                let made = boolean(operation, &[&body, &tool]);
                volume(&made.unwrap_or_else(|e| panic!("{i} {k}: {e}")).0)
            };
            let (common, a, b) = (of(Operation::Common), volume(&body), volume(&tool));
            assert!((of(Operation::Cut) + common - a).abs() < 1e-6 * a, "{i} {k}");
            assert!(
                (of(Operation::Union) + common - a - b).abs() < 1e-6 * a,
                "{i} {k}"
            );
        }
    }
}

#[test]
fn paths_that_cannot_be_swept_are_refused() {
    let section = [solid(rect([-1.0, -1.0], [2.0, 2.0]))];
    let refused = |pen: Pen| pen.sweep(&section).err();
    let sharp = Pen::new().line(10.0).turn(3.1).line(10.0);
    assert!(matches!(refused(sharp), Some(Error::Invalid(_))));
    let tight = Pen::new().line(10.0).arc(0.9, 2.0);
    assert!(matches!(refused(tight), Some(Error::Invalid(_))));
    let short = Pen::new().line(10.0).turn(1.5).line(1.0).turn(1.5).line(10.0);
    assert!(matches!(refused(short), Some(Error::Invalid(_))));
    // 近くを通るだけなら、分けずに作る
    let beside = Pen::new()
        .line(20.0)
        .arc(1.5, PI)
        .line(4.0)
        .arc(1.4, -PI)
        .line(4.0)
        .arc(3.0, PI);
    assert!(refused(beside).is_none());
}

/// 経路の平面に平行な面は、経路がどう曲がっても 1 枚のまま。
#[test]
fn level_faces_are_not_split() {
    let mut pen = Pen::new();
    for length in [20.0, 12.0, 20.0, 12.0] {
        pen = pen.line(length).arc(5.0, PI / 2.0);
    }
    let body = pen.body(&[solid(rect([-1.0, -1.0], [2.0, 2.0]))]);
    assert_eq!(body.faces().len(), 18);
}

/// 滑らかな経路: 開いたスプライン、直線と円弧とスプライン、閉じたスプライン。
/// 自分を横切る経路。体積は「断面積 × 長さ」から、直角に横切る所の共通部分を 1 回ずつ引いたもの。
#[test]
fn paths_may_cross_themselves() {
    let tube = Region {
        outer: rect([-2.0, -2.0], [4.0, 4.0]),
        holes: vec![reversed(&rect([-1.0, -1.0], [2.0, 2.0]))],
    };
    // (断面, 面積, 直角に横切る所の共通部分)
    let sections = [
        ("角棒", solid(rect([-1.0, -1.0], [2.0, 2.0])), 4.0, 8.0),
        ("丸棒", solid(circle([0.0; 2], 1.0, TAU)), PI, 16.0 / 3.0),
        ("角管", tube, 12.0, 4.0 * 2.0 * 2.0 * 2.0 + 2.0 * 4.0),
    ];
    let turn = 1.5 * PI;
    let corner = PI / 2.0;
    // (経路, 長さ, 横切る回数)
    let routes = || {
        let ring = |pen: Pen| pen.line(20.0).arc(5.0, turn);
        [
            ("輪", ring(Pen::new()).line(20.0), 40.0 + 5.0 * turn, 1),
            (
                "輪 2 つ",
                ring(ring(Pen::new())).line(20.0),
                60.0 + 10.0 * turn,
                2,
            ),
            (
                "8 の字（閉じた経路）",
                Pen::new().line(10.0).arc(5.0, turn).line(10.0).arc(5.0, -turn),
                20.0 + 10.0 * turn,
                1,
            ),
            (
                "角のある輪",
                Pen::new()
                    .line(30.0)
                    .turn(corner)
                    .line(12.0)
                    .turn(corner)
                    .line(12.0)
                    .turn(corner)
                    .line(24.0),
                78.0,
                1,
            ),
        ]
    };
    for (what, section, area, shared) in sections {
        for (route, pen, length, times) in routes() {
            println!("{what}・{route}");
            let body = pen.body(std::slice::from_ref(&section));
            assert_sound(&body, area * length - f64::from(times) * shared);
        }
    }
}

/// 折れ線に幅 `wide` を付けた帯の面積。角は留め継ぎ。水平な線ごとに、四角形が切り取る区間を合わせて足す。
fn band(points: &[P2], wide: f64) -> f64 {
    let n = points.len();
    let ahead = |k: usize| {
        let d = sub2(points[k + 1], points[k]);
        [d[0] / d[0].hypot(d[1]), d[1] / d[0].hypot(d[1])]
    };
    // k 番目の点で、帯の左の縁までの向き
    let aside = |k: usize| {
        let (a, b) = (ahead(k.max(1) - 1), ahead(k.min(n - 2)));
        let size = 1.0 + a[0] * b[0] + a[1] * b[1];
        [
            -(a[1] + b[1]) / size * wide / 2.0,
            (a[0] + b[0]) / size * wide / 2.0,
        ]
    };
    let quads: Vec<[P2; 4]> = (0..n - 1)
        .map(|k| {
            let ([p, q], [a, b]) = ([points[k], points[k + 1]], [aside(k), aside(k + 1)]);
            [
                [p[0] - a[0], p[1] - a[1]],
                [q[0] - b[0], q[1] - b[1]],
                [q[0] + b[0], q[1] + b[1]],
                [p[0] + a[0], p[1] + a[1]],
            ]
        })
        .collect();
    let heights = || quads.iter().flatten().map(|p| p[1]);
    let (low, high) = (
        heights().fold(f64::INFINITY, f64::min),
        heights().fold(f64::NEG_INFINITY, f64::max),
    );
    const LINES: u32 = 2000;
    let step = (high - low) / f64::from(LINES);
    let covered = |k: u32| {
        let y = low + (f64::from(k) + 0.5) * step;
        let mut spans: Vec<[f64; 2]> = Vec::new();
        for quad in &quads {
            let hits = (0..4).filter_map(|i| {
                let (p, q) = (quad[i], quad[(i + 1) % 4]);
                ((p[1] < y) != (q[1] < y)).then(|| p[0] + (y - p[1]) / (q[1] - p[1]) * (q[0] - p[0]))
            });
            let span = hits.fold([f64::INFINITY, f64::NEG_INFINITY], |s, x| {
                [s[0].min(x), s[1].max(x)]
            });
            if span[0] < span[1] {
                spans.push(span);
            }
        }
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut end = f64::NEG_INFINITY;
        let mut total = 0.0;
        for [from, to] in spans {
            total += (to - from.max(end)).max(0.0);
            end = end.max(to);
        }
        total * step
    };
    (0..LINES).map(covered).sum()
}

/// でたらめに折れて何度も横切る経路。体積は、水平に切った帯の面積を高さで積分した値と比べる。
#[test]
fn tangled_paths_are_swept() {
    let seeds: u64 = std::env::var("AGENTCAD_SEEDS").map_or(400, |s| s.parse().unwrap());
    let next = std::sync::atomic::AtomicU64::new(0);
    let refused = std::sync::Mutex::new(Vec::new());
    let work = || loop {
        let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if seed >= seeds {
            return;
        }
        let mut dice = Dice::of(seed);
        // 角は 2.2 ラジアンまで。それでも留め継ぎに足りる長さにする
        let mut pen = Pen::new();
        for _ in 0..dice.roll(4.0, 9.0) as usize {
            pen = pen.line(dice.roll(5.0, 25.0)).turn(dice.roll(-2.2, 2.2));
        }
        let path = pen.path;
        let points: Vec<P2> = std::iter::once(path[0].point(0.0))
            .chain(path.iter().map(|s| s.point(1.0)))
            .collect();
        let is_round = seed.is_multiple_of(2);
        let ground = tilted();
        let plane = stand(&ground, &path, 0.0);
        let outline = match is_round {
            true => circle([0.0; 2], 1.0, TAU),
            false => rect([-1.0, -1.0], [2.0, 2.0]),
        };
        let body = match sweep(&plane, &[solid(outline)], &ground, &path) {
            Ok((body, _)) => body,
            Err(Error::Broken(why)) => panic!("{seed}: {why}"),
            Err(e) => {
                refused.lock().unwrap().push(format!("{seed}: {e}"));
                continue;
            }
        };
        let expected = match is_round {
            true => {
                let slices = 40;
                let slice = |k: i32| {
                    let turn = (f64::from(k) + 0.5) / f64::from(slices) * PI - PI / 2.0;
                    band(&points, 2.0 * turn.cos()) * turn.cos() * PI / f64::from(slices)
                };
                (0..slices).map(slice).sum()
            }
            false => 2.0 * band(&points, 2.0),
        };
        let v = volume(&body);
        assert!(
            (v - expected).abs() < 2e-3 * expected,
            "{seed}: {v} != {expected}"
        );
    };
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            scope.spawn(work);
        }
    });
    let refused = refused.into_inner().unwrap();
    assert!(
        refused.is_empty(),
        "断った組 {} / {seeds}: {refused:#?}",
        refused.len()
    );
}

/// 1 本のスプラインが自分を横切る形。真上から見た影の面積を、細かい升目で数えて比べる。
#[test]
fn a_spline_may_cross_itself() {
    let points = [
        [0.0, 0.0],
        [10.0, 0.0],
        [16.0, 6.0],
        [10.0, 10.0],
        [4.0, 6.0],
        [10.0, -6.0],
    ];
    let path = [Segment::Spline(Chain::new(through(&points, false)))];
    let ground = tilted();
    let plane = stand(&ground, &path, 0.0);
    let section = [solid(rect([-1.0, -1.0], [2.0, 2.0]))];
    let (body, _) = sweep(&plane, &section, &ground, &path).unwrap();
    // 影は、経路の細かい刻みごとの、幅 2 の四角形を合わせたもの
    const FINE: f64 = 0.02;
    let mut shade = std::collections::HashSet::new();
    let steps = 8000;
    let at = |k: u32| path[0].point(f64::from(k) / f64::from(steps));
    for k in 0..steps {
        let (p, q) = (at(k), at(k + 1));
        let long = distance2(p, q);
        let ahead = [(q[0] - p[0]) / long, (q[1] - p[1]) / long];
        for j in 0..400 {
            let aside = (f64::from(j) + 0.5) / 200.0 - 1.0;
            let spot = [p[0] - aside * ahead[1], p[1] + aside * ahead[0]];
            shade.insert(spot.map(|x| (x / FINE).floor() as i64));
        }
    }
    // 縁の升目は半分ほど数えすぎる
    let edge = 2.0 * length(&path) * FINE;
    let expected = 2.0 * shade.len() as f64 * FINE * FINE;
    let v = volume(&body);
    assert!((v - expected).abs() < 2.0 * edge, "{v} != {expected}");
    assert!(4.0 * length(&path) - v > 8.0, "重なりを二重に数えた");
}

fn smooth_routes() -> Vec<(&'static str, Vec<Segment>)> {
    let chain = |points: &[P2], closed: bool| Segment::Spline(Chain::new(through(points, closed)));
    let wave = chain(&[[0.0, 0.0], [30.0, 20.0], [60.0, -10.0], [100.0, 0.0]], false);
    let long = chain(
        &[
            [0.0, 0.0],
            [40.0, 30.0],
            [10.0, 60.0],
            [-30.0, 20.0],
            [-60.0, 50.0],
        ],
        false,
    );
    let oval: Vec<P2> = (0..8)
        .map(|k| (TAU * f64::from(k) / 8.0).sin_cos())
        .map(|(sin, cos)| [40.0 * cos, 25.0 * sin])
        .collect();
    let mut mixed = Pen::new().line(12.0).arc(20.0, -0.9).path;
    let (end, last) = (mixed[1].point(1.0), 0.4 - 0.9f64);
    let ahead = |s: f64| [end[0] + s * last.cos(), end[1] + s * last.sin()];
    let far = [end[0] + 40.0, end[1] + 5.0];
    mixed.push(Segment::Spline(Chain::new(vec![
        end,
        ahead(12.0),
        [far[0] - 12.0, far[1]],
        far,
    ])));
    vec![
        ("波", vec![wave]),
        ("折り返す曲線", vec![long]),
        ("線・円弧・曲線", mixed),
        ("閉じた曲線", vec![chain(&oval, true)]),
    ]
}

fn length(path: &[Segment]) -> f64 {
    let steps = 4000;
    let own = |s: &Segment| -> f64 {
        let at = |k: u32| s.point(f64::from(k) / f64::from(steps));
        (0..steps).map(|k| distance2(at(k), at(k + 1))).sum()
    };
    path.iter().map(own).sum()
}

/// 経路の始まりに立つ断面の平面を、上の軸のまわりに `lean` だけ傾けたもの。
fn stand(ground: &Frame, path: &[Segment], lean: f64) -> Frame {
    let p = path[0].point(0.0);
    let [x, y] = match &path[0] {
        Segment::Spline(chain) => chain.tangent(0.0),
        first => sub2(first.point(1e-7), p),
    };
    let (sin, cos) = (y.atan2(x) + lean).sin_cos();
    let left = add(scale(ground.x, -sin), scale(ground.y, cos));
    Frame::new(ground.point(p, 0.0), left, ground.z)
}

/// 重心が経路の上にある断面なら、体積は「面積 × cos(傾き) × 経路の長さ」。
fn carry_sections(route: usize) {
    let oval: Vec<f64> = vec![2.0, 3.0, 2.0, 3.0, 2.0, 3.0];
    let sections: Vec<(&str, Loop)> = vec![
        ("円", circle([0.0; 2], 2.5, TAU)),
        ("長方形", rect([-2.0, -1.0], [4.0, 2.0])),
        (
            "ひし形",
            polygon(&[[3.0, 0.0], [0.0, 2.0], [-3.0, 0.0], [0.0, -2.0]]),
        ),
        ("閉じた曲線", blob([0.0; 2], &oval)),
    ];
    let (route, path) = smooth_routes().swap_remove(route);
    let long = length(&path);
    let carry = |(name, outline): &(&str, Loop), lean: f64| {
        let size = agentcad_brep::geom::section::area(outline);
        let what = format!("{route}・{name}・傾き {lean}");
        let ground = tilted();
        let plane = stand(&ground, &path, lean);
        let made = sweep(&plane, &[solid(outline.clone())], &ground, &path);
        let (body, _) = made.unwrap_or_else(|e| panic!("{what}: {e}"));
        let expected = size * f64::cos(lean) * long;
        let v = volume(&body);
        assert!(
            (v - expected).abs() < 2e-6 * expected,
            "{what}: {v} != {expected}"
        );
        let m = agentcad_brep::query::mesh::mesh(&body, 0.02).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_watertight(&m);
        let meshed = mesh_volume(&m);
        assert!((meshed - v).abs() < 2e-2 * v, "{what}: メッシュ {meshed} != {v}");
    };
    // 斜めの面は求積が重いので、並べて流す
    std::thread::scope(|scope| {
        for section in &sections {
            for lean in [0.0, 0.35] {
                let carry = &carry;
                scope.spawn(move || carry(section, lean));
            }
        }
    });
}

#[test]
fn a_wavy_path_carries_sections() {
    carry_sections(0);
}

#[test]
fn a_path_that_turns_back_carries_sections() {
    carry_sections(1);
}

#[test]
fn a_mixed_path_carries_sections() {
    carry_sections(2);
}

#[test]
fn a_closed_path_carries_sections() {
    carry_sections(3);
}

/// 角のある経路に、傾いた断面や、スプラインの混ざった経路。重心が経路の上にあり、角のそばがまっすぐなら、体積は
/// 「面積 × cos(傾き) × 経路の長さ」。
#[test]
fn cornered_paths_carry_any_section() {
    let bent = |pen: Pen, ahead: f64| {
        // 今の向きからなめらかに出て、`ahead` 進んで元の向きに戻るスプライン
        let (sin, cos) = pen.heading.sin_cos();
        let from = pen.at;
        let to = |x: f64, y: f64| [from[0] + x * cos - y * sin, from[1] + x * sin + y * cos];
        let curve = vec![pen.at, to(0.4 * ahead, 0.0), to(0.6 * ahead, 8.0), to(ahead, 8.0)];
        let mut pen = pen;
        pen.at = to(ahead, 8.0);
        pen.path.push(Segment::Spline(Chain::new(curve)));
        pen
    };
    let line = |pen: Pen| pen.line(15.0).turn(1.1).line(20.0).turn(-1.8).line(14.0);
    let mixed = |pen: Pen| {
        bent(pen.line(15.0).turn(1.1).line(12.0), 30.0)
            .line(12.0)
            .turn(-0.7)
            .line(12.0)
    };
    let loops = |pen: Pen| {
        let quarter = PI / 2.0;
        let pen = pen.line(40.0).turn(quarter).line(30.0).turn(quarter);
        pen.line(40.0).turn(quarter).line(30.0)
    };
    let sections = [
        ("長方形", rect([-2.0, -1.0], [4.0, 2.0])),
        ("円", circle([0.0; 2], 1.5, TAU)),
        ("閉じた曲線", blob([0.0; 2], &[1.5, 2.0, 1.5, 2.0])),
    ];
    let routes = [
        ("折れ線", line(Pen::new()).path),
        ("曲線の混ざった経路", mixed(Pen::new()).path),
        ("閉じた折れ線", loops(Pen::new()).path),
    ];
    std::thread::scope(|scope| {
        for (route, path) in &routes {
            for (name, outline) in &sections {
                scope.spawn(move || {
                    for lean in [0.0, 0.35] {
                        let what = format!("{route}・{name}・傾き {lean}");
                        let ground = tilted();
                        let made = sweep(
                            &stand(&ground, path, lean),
                            &[solid(outline.clone())],
                            &ground,
                            path,
                        );
                        let (body, _) = made.unwrap_or_else(|e| panic!("{what}: {e}"));
                        let size = agentcad_brep::geom::section::area(outline);
                        let expected = size * f64::cos(lean) * length(path);
                        let v = volume(&body);
                        assert!(
                            (v - expected).abs() < 2e-6 * expected,
                            "{what}: {v} != {expected}"
                        );
                        let m = agentcad_brep::query::mesh::mesh(&body, 0.02).unwrap();
                        assert_watertight(&m);
                    }
                });
            }
        }
    });
}

/// でたらめな折れ線に傾けた断面を沿わせても、横切らなければ、体積は「面積 × cos(傾き) × 経路の長さ」。
#[test]
fn leaning_sections_turn_random_corners() {
    let seeds: u64 = std::env::var("AGENTCAD_SEEDS").map_or(60, |s| s.parse().unwrap());
    for seed in 0..seeds {
        let mut dice = Dice::of(seed);
        let mut pen = Pen::new();
        for _ in 0..dice.roll(2.0, 6.0) as usize {
            pen = pen.line(dice.roll(12.0, 25.0)).turn(dice.roll(-1.8, 1.8));
        }
        let (path, lean) = (pen.path, dice.roll(-0.6, 0.6));
        let ground = tilted();
        let plain = 4.0 * lean.cos() * length(&path);
        // 自分を横切る経路では、端の傾きも交差に掛かる。両端を延ばしても重ならない経路だけを比べる
        let mut longer = path.clone();
        let last = longer.len() - 1;
        longer[0] = longer[0].part(-0.1, 1.0);
        longer[last] = longer[last].part(0.0, 1.1);
        let whole = sweep(
            &stand(&ground, &longer, 0.0),
            &[solid(rect([-1.0, -1.0], [2.0, 2.0]))],
            &ground,
            &longer,
        );
        if (volume(&whole.unwrap().0) - 4.0 * length(&longer)).abs() > 1e-6 * plain {
            continue;
        }
        let section = [solid(rect([-1.0, -1.0], [2.0, 2.0]))];
        let made = sweep(&stand(&ground, &path, lean), &section, &ground, &path);
        let (body, _) = made.unwrap_or_else(|e| panic!("{seed}: {e}"));
        let v = volume(&body);
        assert!((v - plain).abs() < 1e-6 * plain, "{seed}: {v} != {plain}");
    }
}

/// 曲がったまま角に来る経路。両側が鏡に映した形なら、切り口がそろう。そろわない形は断る。
#[test]
fn curves_may_meet_at_a_corner_in_mirror() {
    let wave = |points: &[P2]| Segment::Spline(Chain::new(through(points, false)));
    let left = wave(&[[0.0, 0.0], [20.0, 8.0], [40.0, 0.0]]);
    let right = wave(&[[40.0, 0.0], [60.0, 8.0], [80.0, 0.0]]);
    let other = wave(&[[40.0, 0.0], [50.0, 20.0], [40.0, 40.0]]);
    let ground = tilted();
    for outline in [rect([-1.5, -1.0], [3.0, 2.0]), circle([0.0; 2], 1.5, TAU)] {
        let made = |second: &Segment| {
            let path = [left.clone(), second.clone()];
            sweep(
                &stand(&ground, &path, 0.0),
                &[solid(outline.clone())],
                &ground,
                &path,
            )
        };
        let (body, _) = made(&right).unwrap();
        // 角のそばは、内側と外側で失う分と得る分がそろわない。ずれは「断面積 × 幅」に比べて小さい
        let area = agentcad_brep::geom::section::area(&outline);
        let expected = area * length(&[left.clone(), right.clone()]);
        let v = volume(&body);
        assert!((v - expected).abs() < 0.1 * area * 3.0, "{v} != {expected}");
        assert_watertight(&agentcad_brep::query::mesh::mesh(&body, 0.02).unwrap());
        let refused = made(&other).err();
        assert!(matches!(refused, Some(Error::Unsupported(_))), "{refused:?}");
    }
}

/// 曲がった管も、ほかの立体と足し引きでき、STEP に書いて読み戻せる。
#[test]
fn a_bent_pipe_is_a_solid_like_any_other() {
    for (route, path) in smooth_routes() {
        let ground = tilted();
        let plane = stand(&ground, &path, 0.0);
        let pipe = Region {
            outer: circle([0.0; 2], 2.5, TAU),
            holes: vec![circle([0.0; 2], 1.5, -TAU)],
        };
        let (pipe, _) = sweep(&plane, &[pipe], &ground, &path).unwrap();
        let long = length(&path);
        assert!((volume(&pipe) - 4.0 * PI * long).abs() < 2e-6 * long, "{route}");
        // 経路の途中に、斜めに置いた箱
        let middle = path[path.len() - 1].point(0.45);
        let on = ground.moved_to(ground.point(middle, -1.0));
        let (block, _) = extrude(&on, &[solid(rect([-4.0, -5.0], [9.0, 8.0]))], 0.0, 6.0).unwrap();
        let made = |operation| {
            let (body, _) = boolean(operation, &[&pipe, &block]).unwrap_or_else(|e| panic!("{route}: {e}"));
            let v = volume(&body);
            let meshed = mesh_volume(&agentcad_brep::query::mesh::mesh(&body, 0.02).unwrap());
            assert!((meshed - v).abs() < 1e-2 * v, "{route}: {meshed} != {v}");
            v
        };
        let [both, common, cut] = [Operation::Union, Operation::Common, Operation::Cut].map(made);
        let (a, b) = (volume(&pipe), volume(&block));
        assert!((both + common - a - b).abs() < 1e-6 * both, "{route}");
        assert!((cut + common - a).abs() < 1e-6 * a, "{route}");
        let part = step::Part {
            name: route.into(),
            body: &pipe,
            color: None,
            face_colors: vec![],
        };
        let text = step::write(route, &[part], &[]).unwrap_or_else(|e| panic!("{route}: {e}"));
        let (found, refused) = step::read(&text).unwrap();
        assert!(refused.is_empty(), "{route}: {refused:?}");
        assert!((volume(&found[0].body) - a).abs() < 1e-6 * a, "{route}");
    }
}
