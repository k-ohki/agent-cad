//! 投影図の計算（D60）: 表示メッシュを平行投影し、見える線と隠れた線（隠線）に分ける。
//!
//! 入力は表示メッシュ（三角形と、名前の付いたエッジの線分）だけで、カーネルに投影の機能が要らない。
//! 1. 線の候補 = 名前の付いたエッジ（継ぎ目は除く）+ 輪郭線（なめらかな面の中で、手前向きと向こう向きの境目）
//! 2. 見える所と隠れた所に分ける（`agentcad_core::hlr`）
//! 3. 寸法のスナップ先（頂点・中点・円の中心）と、エッジごとの形（直線 / 正面を向いた円・円弧）を付ける
//!
//! 断面図は、切ったメッシュ（[`super::section`]）を同じ計算に通す。切り口の輪郭とハッチングも線の候補に入れ、手前の部品に
//! 隠れる所を除く。座標はビューの座標（単位はモデルの mm。原点 = ワールドの原点の投影）。

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::f64::consts::FRAC_1_SQRT_2;

use agentcad_core::hlr::{visible_lines, Piece};
use agentcad_core::polyline::EdgeShape;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::section::{self, Cut, CutPlane, Scene};
use super::{dot2, left_of, length2, minus, plus, times};
use crate::curves2::{distance, P2};
use crate::display::DisplayMesh;
use crate::geom::{along, bounds, cross, dot, scale, sub, P3};

/// 線分 x1, y1, x2, y2。
pub type Segment = [f64; 4];
pub type Shapes = BTreeMap<i64, EdgeShape>;

/// ビューの向き。手前（見る人の側）は 右 × 上。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    #[serde(rename = "R")]
    pub right: P3,
    #[serde(rename = "U")]
    pub up: P3,
}

/// 標準の向きと、図の名前。
pub const ORIENTS: [(&str, &str); 7] = [
    ("front", "正面図"),
    ("back", "背面図"),
    ("top", "平面図"),
    ("bottom", "下面図"),
    ("right", "右側面図"),
    ("left", "左側面図"),
    ("iso", "等角投影図"),
];

impl Frame {
    /// 標準の向き。第三角法の配置に合わせる（平面図は奥が上）。
    pub fn by_name(name: &str) -> Option<Frame> {
        let s6 = 6f64.sqrt();
        let (right, up) = match name {
            "front" => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            "back" => ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            "top" => ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            "bottom" => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            "right" => ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
            "left" => ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            "iso" => (
                [FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2],
                [-1.0 / s6, 2.0 / s6, -1.0 / s6],
            ),
            _ => return None,
        };
        Some(Frame { right, up })
    }

    pub fn toward(&self) -> P3 {
        cross(self.right, self.up)
    }

    pub fn flat(&self, p: P3) -> P2 {
        [dot(p, self.right), dot(p, self.up)]
    }

    /// 図の名前。標準の向きでなければ「投影図」。
    pub fn label(&self) -> &'static str {
        let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-6 + 1e-5 * b[k].abs());
        let same = |f: Frame| near(self.right, f.right) && near(self.up, f.up);
        let found = ORIENTS
            .iter()
            .find(|(name, _)| Frame::by_name(name).is_some_and(same));
        found.map_or("投影図", |(_, label)| label)
    }
}

/// モデルの大きさ（許容差の基準）。
pub fn extent(positions: &[P3]) -> f64 {
    if positions.is_empty() {
        return 1.0;
    }
    let (low, high) = bounds(positions.iter().copied());
    sub(high, low).into_iter().fold(1e-9, f64::max)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub seg: Segment,
    pub hidden: bool,
    /// 元のエッジの番号（輪郭線は -1）。
    pub edge: i64,
}

/// 図の上でのエッジの形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Line {
        p1: P2,
        p2: P2,
    },
    Circle {
        c: P2,
        r: f64,
    },
    /// 角度は度、反時計回り。
    Arc {
        c: P2,
        r: f64,
        a0: f64,
        a1: f64,
    },
    Curve,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EdgeView {
    pub index: i64,
    pub name: String,
    /// 全部見えているか。
    pub whole: bool,
    pub form: Form,
}

/// エッジの上の、寸法を付ける点の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    Vertex,
    Mid,
    Center,
}

impl At {
    pub fn name(self) -> &'static str {
        match self {
            At::Vertex => "vertex",
            At::Mid => "mid",
            At::Center => "center",
        }
    }

    pub fn by_name(name: &str) -> Option<At> {
        [At::Vertex, At::Mid, At::Center]
            .into_iter()
            .find(|a| a.name() == name)
    }
}

/// 寸法のスナップ先。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snap {
    /// `edge:名前@vertex|mid|center`
    pub src: String,
    pub kind: At,
    /// ワールド座標
    pub w: P3,
    /// ビュー座標
    pub p: P2,
}

#[derive(Clone, Debug, Default)]
pub struct ViewGeometry {
    pub lines: Vec<Line>,
    /// 見える線の外接箱 x0, y0, x1, y1。
    pub bbox: [f64; 4],
    pub edges: Vec<EdgeView>,
    pub snaps: Vec<Snap>,
    /// 切り口の輪郭（断面図だけ）とハッチング。
    pub section: Vec<Segment>,
    pub hatch: Vec<Segment>,
    /// 中心マーク: 正面を向いた円の (中心, 半径)。
    pub marks: Vec<(P2, f64)>,
    /// 中心線: 横から見た円筒の軸。
    pub axes: Vec<[P2; 2]>,
}

/// 平行投影。
struct Projection {
    axes: [P3; 3],
    size: f64,
}

impl Projection {
    /// 右・上・手前の座標。
    fn view(&self, p: P3) -> P3 {
        self.axes.map(|a| dot(p, a))
    }

    fn flat(&self, p: P3) -> P2 {
        let [x, y, _] = self.view(p);
        [x, y]
    }

    /// 見える線と隠線、一部でも隠れているエッジ。
    fn lines(&self, scene: &Scene, edges: impl Iterator<Item = ([P3; 2], i64)>) -> (Vec<Line>, HashSet<i64>) {
        let (edges, owner): (Vec<[f64; 6]>, Vec<i64>) = edges
            .map(|([[a, b, c], [d, e, f]], owner)| ([a, b, c, d, e, f], owner))
            .unzip();
        let (tri, faces) = (&scene.triangles, &scene.faces);
        let seen = visible_lines(&scene.positions, tri, faces, &edges, &owner, self.axes, self.size);
        let line = |p: Piece| Line {
            seg: [p.a[0], p.a[1], p.b[0], p.b[1]],
            hidden: p.hidden,
            edge: p.edge,
        };
        (seen.pieces.into_iter().map(line).collect(), seen.obscured)
    }
}

/// メッシュを `frame` の向きで投影する。`shapes` はエッジの形（向きによらないので、同じメッシュのビューで使い回せる）。
/// `plane` があれば断面図。
pub fn project(mesh: &DisplayMesh, frame: Frame, shapes: &Shapes, plane: Option<&CutPlane>) -> ViewGeometry {
    let cut = plane.map(|p| (section::cut(mesh, frame, p), p.at));
    let whole;
    let scene = match &cut {
        Some((cut, _)) => &cut.scene,
        None => {
            whole = Scene::of(mesh);
            &whole
        }
    };
    let view = Projection {
        axes: [frame.right, frame.up, frame.toward()],
        size: extent(&scene.positions),
    };
    let edges = scene.edges.iter().copied().zip(scene.owner.iter().copied());
    let (lines, obscured) = view.lines(scene, edges.filter(|&(_, e)| !is_seam(mesh, e)));
    let mut g = ViewGeometry {
        lines,
        ..ViewGeometry::default()
    };
    g.bbox = visible_bbox(&g.lines);
    if let Some((cut, _)) = cut.as_ref().filter(|(cut, _)| !cut.outline.is_empty()) {
        let outline = cut.outline.iter().map(|&s| (s, 0));
        let hatch = cut.hatch.iter().map(|&s| (s, 1));
        let (mut shown, _) = view.lines(scene, outline.chain(hatch));
        shown.retain(|l| !l.hidden && l.edge >= 0);
        let of = |kind: i64| shown.iter().filter(move |l| l.edge == kind).map(|l| l.seg);
        (g.section, g.hatch) = (of(0).collect(), of(1).collect());
        shown.extend(g.lines.iter().filter(|l| !l.hidden));
        g.bbox = visible_bbox(&shown);
    }
    describe_edges(
        &mut g,
        mesh,
        shapes,
        &view,
        &obscured,
        cut.as_ref().map(|(cut, at)| (cut, *at)),
    );
    g
}

/// 円筒などの継ぎ目（両側が同じ面）のエッジ。描かない。
fn is_seam(mesh: &DisplayMesh, edge: i64) -> bool {
    let faces = usize::try_from(edge).ok().and_then(|e| mesh.edge_faces.get(e));
    faces.is_some_and(|[a, b]| a == b)
}

/// 見える線の外接箱（見える線が無ければ全部の線）。
fn visible_bbox(lines: &[Line]) -> [f64; 4] {
    if lines.is_empty() {
        return [0.0; 4];
    }
    let any = lines.iter().any(|l| !l.hidden);
    let shown = lines.iter().filter(|l| !any || !l.hidden);
    let start = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    shown.fold(start, |b, Line { seg: s, .. }| {
        [
            b[0].min(s[0]).min(s[2]),
            b[1].min(s[1]).min(s[3]),
            b[2].max(s[0]).max(s[2]),
            b[3].max(s[1]).max(s[3]),
        ]
    })
}

/// 見えているエッジごとの形、寸法のスナップ先、中心マーク・中心線を付ける。
fn describe_edges(
    g: &mut ViewGeometry,
    mesh: &DisplayMesh,
    shapes: &Shapes,
    view: &Projection,
    obscured: &HashSet<i64>,
    cut: Option<(&Cut, f64)>,
) {
    let none = BTreeSet::new();
    let (gone, trimmed) = cut.map_or((&none, &none), |(c, _)| (&c.gone, &c.trimmed));
    let mut pieces = vec![(0, 0); mesh.edge_names.len()]; // エッジごとの線分の数と、そのうち隠れた数
    for l in &g.lines {
        if let Some(n) = usize::try_from(l.edge).ok().and_then(|e| pieces.get_mut(e)) {
            *n = (n.0 + 1, n.1 + usize::from(l.hidden));
        }
    }
    let mut marks: IndexMap<[i64; 2], (P2, f64)> = IndexMap::new();
    let mut rounds = Vec::new(); // 横から見た円
    let mut seen = HashSet::new();
    let mut snaps = Vec::new();
    let mut snap = |kind: At, name: &str, w: P3| {
        let [x, y, depth] = view.view(w);
        if cut.is_some_and(|(_, at)| kind != At::Center && depth > at + 1e-6 * view.size) {
            return; // 断面図で取り除いた側
        }
        if seen.insert((kind, [x, y].map(|v| (v * 1e6).round_ties_even() as i64))) {
            let src = format!("edge:{name}@{}", kind.name());
            snaps.push(Snap {
                src,
                kind,
                w,
                p: [x, y],
            });
        }
    };
    for (&index, edge) in shapes {
        let (name, (count, hidden)) = (&mesh.edge_names[index as usize], pieces[index as usize]);
        // 全部隠れているエッジには付けない
        if is_seam(mesh, index) || name == "?" || gone.contains(&index) || (count > 0 && hidden == count) {
            continue;
        }
        let points = &edge.points;
        let (first, last) = (points[0], points[points.len() - 1]);
        if !edge.closed {
            snap(At::Vertex, name, first);
            snap(At::Vertex, name, last);
        }
        let mut form = Form::Curve;
        if edge.straight {
            snap(At::Mid, name, along(scale(first, 0.5), last, 0.5));
            let mut ends = [first, last].map(|p| view.view(p));
            if let (Some((_, at)), true) = (cut, trimmed.contains(&index)) {
                // 切る平面までの長さにする
                if ends[1][2] < ends[0][2] {
                    ends.swap(0, 1);
                }
                let [a, b] = ends;
                ends[1] = along(a, sub(b, a), (at - a[2]) / (b[2] - a[2]));
            }
            let [p1, p2] = ends.map(|[x, y, _]| [x, y]);
            form = Form::Line { p1, p2 };
        } else if let Some((center, r, normal)) = edge.circle {
            snap(At::Center, name, center);
            let facing = dot(normal, view.axes[2]).abs();
            if facing > 1.0 - 1e-9 {
                // 正面を向いた円・円弧: そのままの形で写る
                let c = view.flat(center);
                if edge.closed {
                    form = Form::Circle { c, r };
                    // 同じ中心の円には、いちばん大きい円に 1 つだけ
                    let key = c.map(|v| (v / (1e-5 * view.size)).round_ties_even() as i64);
                    let mark = marks.entry(key).or_insert((c, r));
                    if mark.1 < r {
                        *mark = (c, r);
                    }
                } else {
                    form = facing_arc(points.iter().map(|&p| view.flat(p)).collect(), c, r);
                }
            } else if edge.closed && facing < 1e-6 {
                rounds.push((view.flat(center), view.flat(normal), r));
            }
        }
        g.edges.push(EdgeView {
            index,
            name: name.clone(),
            whole: count > 0 && !obscured.contains(&index) && !trimmed.contains(&index),
            form,
        });
    }
    g.snaps = snaps;
    g.marks = marks.into_values().collect();
    g.axes = axis_lines(&rounds, view.size);
}

/// 正面を向いた円弧の形。`points` は円弧の上の点。
fn facing_arc(points: Vec<P2>, c: P2, r: f64) -> Form {
    let angle = |p: P2| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees();
    let (mut a0, mut a1) = (angle(points[0]), angle(points[points.len() - 1]));
    let middle = angle(points[points.len() / 2]);
    if (middle - a0).rem_euclid(360.0) >= (a1 - a0).rem_euclid(360.0) {
        // 中ほどの点が a0 → a1（反時計回り）に無ければ逆
        std::mem::swap(&mut a0, &mut a1);
    }
    Form::Arc { c, r, a0, a1 }
}

/// 横から見た円（中心・軸の向き・半径）から中心線を作る。同じ直線に並ぶ同じ半径の円の端から端まで。重なるものは 1 本に
/// まとめる。
fn axis_lines(rounds: &[(P2, P2, f64)], size: f64) -> Vec<[P2; 2]> {
    struct Axis {
        direction: P2,
        /// 原点から下ろした垂線の足
        foot: P2,
        /// 半径 → 円の位置の範囲
        spans: BTreeMap<i64, (f64, f64)>,
    }
    let mut axes: IndexMap<[i64; 3], Axis> = IndexMap::new();
    for &(c, d, r) in rounds {
        let mut d = times(d, 1.0 / length2(d));
        if d[0] < -1e-6 || (d[0].abs() <= 1e-6 && d[1] < 0.0) {
            d = d.map(|v| -v);
        }
        let n = left_of(d);
        let grid = |v: f64, step: f64| (v / step).round_ties_even() as i64;
        let key = [grid(d[0], 1e-5), grid(d[1], 1e-5), grid(dot2(c, n), 1e-5 * size)];
        let axis = axes.entry(key).or_insert_with(|| Axis {
            direction: d,
            foot: times(n, dot2(c, n)),
            spans: BTreeMap::new(),
        });
        let t = dot2(c, d);
        let span = axis.spans.entry(grid(r, 1e-6)).or_insert((t, t));
        *span = (span.0.min(t), span.1.max(t));
    }
    let gap = 1e-6 * size;
    let mut out = Vec::new();
    for axis in axes.values() {
        let mut spans: Vec<(f64, f64)> = axis
            .spans
            .values()
            .copied()
            .filter(|(a, b)| b - a > gap)
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (a, b) in spans {
            match merged.last_mut().filter(|last| a <= last.1 + gap) {
                Some(last) => last.1 = last.1.max(b),
                None => merged.push((a, b)),
            }
        }
        let at = |t: f64| plus(axis.foot, axis.direction, t);
        out.extend(merged.into_iter().map(|(a, b)| [at(a), at(b)]));
    }
    out
}

/// 詳細図: 円の中だけを残す。
pub fn clip_to_circle(g: &ViewGeometry, center: P2, radius: f64) -> ViewGeometry {
    let clip = |[x0, y0, x1, y1]: Segment| -> Option<Segment> {
        let p = [x0, y0];
        let (from, d) = (minus(p, center), [x1 - x0, y1 - y0]);
        let (a, b, c) = (dot2(d, d), dot2(from, d), dot2(from, from) - radius * radius);
        let inside = b * b - a * c;
        if a <= 0.0 || inside <= 0.0 {
            return None;
        }
        let root = inside.sqrt();
        let (t0, t1) = (((-b - root) / a).max(0.0), ((-b + root) / a).min(1.0));
        let (p, q) = (plus(p, d, t0), plus(p, d, t1));
        (t1 > t0).then_some([p[0], p[1], q[0], q[1]])
    };
    let line = |p: P2, q: P2| clip([p[0], p[1], q[0], q[1]]).map(|[a, b, c, d]| [[a, b], [c, d]]);
    let within = |p: P2| distance(p, center) <= radius;
    let edge = |e: &EdgeView| {
        let mut e = e.clone();
        match &mut e.form {
            Form::Line { p1, p2 } => [*p1, *p2] = line(*p1, *p2)?,
            Form::Circle { c, r } | Form::Arc { c, r, .. } => {
                let away = distance(*c, center);
                if away - radius >= *r {
                    return None;
                }
                e.whole &= away + *r <= radius;
            }
            Form::Curve => return None,
        }
        Some(e)
    };
    let segments = |s: &[Segment]| s.iter().filter_map(|&s| clip(s)).collect();
    ViewGeometry {
        lines: g
            .lines
            .iter()
            .filter_map(|l| clip(l.seg).map(|seg| Line { seg, ..*l }))
            .collect(),
        bbox: [
            center[0] - radius,
            center[1] - radius,
            center[0] + radius,
            center[1] + radius,
        ],
        edges: g.edges.iter().filter_map(edge).collect(),
        snaps: g.snaps.iter().filter(|s| within(s.p)).cloned().collect(),
        section: segments(&g.section),
        hatch: segments(&g.hatch),
        marks: g.marks.iter().copied().filter(|m| within(m.0)).collect(),
        axes: g.axes.iter().filter_map(|&[p, q]| line(p, q)).collect(),
    }
}
