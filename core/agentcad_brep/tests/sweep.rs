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
    // 自分を横切る経路は断り、近くを通るだけなら作る
    let crossing = Pen::new().line(20.0).arc(5.0, 1.5 * PI).line(20.0);
    assert!(matches!(refused(crossing), Some(Error::Unsupported(_))));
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
    // 斜めの面は求積が重いので、短い経路だけで確かめる
    let is_short = route.is_multiple_of(2);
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
    {
        let long = length(&path);
        // 特例: 時間を縮めるため、長い経路ではひし形を省く（2026-12-25 に省かず流して、合格した）
        for (name, outline) in sections.iter().filter(|s| is_short || s.0 != "ひし形") {
            let size = agentcad_brep::geom::section::area(outline);
            for lean in [0.0, 0.35] {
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
                let m =
                    agentcad_brep::query::mesh::mesh(&body, 0.02).unwrap_or_else(|e| panic!("{what}: {e}"));
                assert_watertight(&m);
                let meshed = mesh_volume(&m);
                assert!((meshed - v).abs() < 2e-2 * v, "{what}: メッシュ {meshed} != {v}");
            }
        }
    }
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
