//! フレーム（D170・D171）のつなぎ: 3D スケッチの線か、立体のまっすぐな辺に、断面を当てはめる。接続部の切り口・金具・切断リストの計算は、
//! 本体を知らない別のクレート `agentcad_frame` にある。
//!
//! フレームはパートのフィーチャー 1 つ。材と金具は、合わせずに触れたままの別々の固まりとして 1 つのボディに集める
//! （[`Kernel::gathered`]）。だから元に戻す・保存・図面・合致・STEP は、ほかのフィーチャーと同じに働く。
//!
//! 面の名前は `<ID>/side/<線の ID>.<w+ などの側 | start | end | 断面の要素>`、金具は `<ID>/side/brk.<金具>.<要素>`。
//! 外側の面を側で呼ぶので、断面を差し替えても、合致やスケッチの相手が切れない。

use std::collections::BTreeSet;

use agentcad_frame::bracket::{brackets, Bracket, PLATE, RIB};
use agentcad_frame::layout::{lay, Bar, Joint, Member, Node, Path, Rules, MOST};
use agentcad_frame::list::{cut_list, Row};
use agentcad_frame::section::{self, standard};
use agentcad_frame::solid::Plane as Cut;
use agentcad_frame::{Axis, SAME};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::curves2::{Curve, P2};
use crate::error::{fail, Error, Result};
use crate::geom::{along, bounds, cross, dot, norm, scale, sub, Plane, P3};
use crate::kernel::facemesh::TopoEdge;
use crate::kernel::profile::{Profile, Segment, SegmentKind};
use crate::kernel::{straight_edge, traced_through, Boolean, Kernel, Made, Origin};
use crate::naming::name_result;
use crate::part::context::{Body, Context, Output};
use crate::part::feature::{dims, Behavior, Choices, Info, OptionKind};
use crate::part::{Kind, PartDocument};
use crate::sketch::Entity;

/// 材の断面。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SectionRef {
    /// 標準の断面の名前（[`section::STANDARD`]）
    Standard(String),
    /// 同じパートのスケッチの ID
    Sketch(String),
}

impl Default for SectionRef {
    fn default() -> Self {
        SectionRef::Standard(section::STANDARD[0].key.into())
    }
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// 材 1 本だけの設定。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Own {
    #[serde(skip_serializing_if = "is_default")]
    pub section: Option<SectionRef>,
    /// フレームの角度に足す角度（度）
    #[serde(skip_serializing_if = "is_default")]
    pub angle: f64,
}

const THROUGH: Choices = &[("y", "支柱"), ("x", "横材"), ("z", "奥行材")];
const BRACKETS: Choices = &[("0", "なし"), ("1", "1 か所に 1 つ"), ("2", "1 か所に 2 つ")];

/// 線のスケッチの代わりに、直前の立体の辺を線にするときの [`FrameFeature::path`]。
pub const SOLID: &str = "@body";

/// 3D スケッチ（か平面のスケッチ）の線、または直前の立体の辺に、断面を当てはめたもの。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameFeature {
    /// 線のスケッチの ID か、[`SOLID`]
    pub path: String,
    /// 立体の辺を線にするときの、線の ID → 辺の永続名。立体の形が変わっても、同じ辺は同じ ID のままにする。
    /// 無くなった辺も、また現れたときのために残す
    #[serde(skip_serializing_if = "is_default")]
    pub edges: IndexMap<String, String>,
    pub section: SectionRef,
    /// 断面を線のまわりに回す角度
    pub angle: f64,
    /// 溝と穴を省いて、外形だけにする。
    pub plain: bool,
    /// 接続部で先に通す材の向き
    pub through: String,
    pub brackets: String,
    /// 点の ID → その接続部だけの決まり
    #[serde(skip_serializing_if = "is_default")]
    pub joints: IndexMap<String, Joint>,
    /// 材を置かない線
    #[serde(skip_serializing_if = "is_default")]
    pub without: Vec<String>,
    /// 線の ID → その材だけの設定
    #[serde(skip_serializing_if = "is_default")]
    pub own: IndexMap<String, Own>,
}

impl Default for FrameFeature {
    fn default() -> Self {
        FrameFeature {
            path: String::new(),
            edges: IndexMap::new(),
            section: SectionRef::default(),
            angle: 0.0,
            plain: false,
            through: "y".into(),
            brackets: "1".into(),
            joints: IndexMap::new(),
            without: vec![],
            own: IndexMap::new(),
        }
    }
}

/// 断面の輪郭。原点は外形の中心。
struct Section {
    size: P2,
    profile: Profile,
}

/// 組んだ結果。
pub struct Laid {
    pub members: Vec<Member>,
    pub nodes: Vec<Node>,
    pub brackets: Vec<Bracket>,
    sections: IndexMap<String, Section>,
}

impl Laid {
    pub fn cut_list(&self) -> Vec<Row> {
        cut_list(&self.members)
    }
}

fn segment(tag: &str, curve: &section::Curve) -> Segment {
    use section::Curve::{Arc, Circle, Line};
    let (kind, points) = match (*curve, curve.ends()) {
        (Circle { center, radius }, _) => (SegmentKind::Circle { radius }, vec![center]),
        (Arc { center, .. }, Some([a, b])) => (SegmentKind::Arc, vec![center, a, b]),
        (Line { from, to }, _) => (SegmentKind::Line, vec![from, to]),
        (Arc { center, .. }, None) => (SegmentKind::Arc, vec![center; 3]),
    };
    Segment {
        kind,
        tag: tag.into(),
        points,
    }
}

/// 外形の箱。円弧のふくらみも入れる。
fn extent(profile: &Profile) -> (P2, P2) {
    let points = profile.segments().flat_map(|s| {
        let curve = s.curve();
        let mut points = curve.sample(256);
        if let Curve::Arc {
            center: [x, y],
            radius: r,
            ..
        } = curve
        {
            let tips = [[x + r, y], [x, y + r], [x - r, y], [x, y - r]];
            points.extend(
                tips.into_iter()
                    .filter(|&p| curve.distance_to(p) < 1e-9 * r.max(1.0)),
            );
        }
        points
    });
    let (lo, hi) = bounds(points.map(|[x, y]| [x, y, 0.0]));
    ([lo[0], lo[1]], [hi[0], hi[1]])
}

/// 立体の辺から作った線。
#[derive(Default)]
struct Traced {
    edges: IndexMap<String, String>,
    path: Path,
    /// 前からある線の辺が分かれてできた線 → 元の線
    parted: Vec<(String, String)>,
    /// 曲がっているので、線にしなかった辺の数
    curved: usize,
}

/// まっすぐなエッジの両端。
fn straight_ends(edge: &TopoEdge) -> Option<[P3; 2]> {
    let (on, d) = straight_edge(edge)?;
    let places = edge.segments.iter().flatten().map(|&p| dot(sub(p, on), d));
    let (lo, hi) = places.fold((0.0_f64, 0.0_f64), |(lo, hi), t| (lo.min(t), hi.max(t)));
    Some([lo, hi].map(|t| along(on, d, t)))
}

/// 立体のまっすぐな角を、全部線にする。`known` にある辺は、その ID で呼ぶ。
fn trace(body: &Body, known: &IndexMap<String, String>) -> Result<Traced> {
    let (shape, names) = (&body.shape, &body.names);
    let mut out = Traced {
        edges: known.clone(),
        ..Traced::default()
    };
    // エッジの番号 → 両端と、線の ID
    let mut found: IndexMap<usize, ([P3; 2], Option<String>)> = IndexMap::new();
    for (i, edge) in shape.edges().iter().enumerate() {
        if !shape.is_corner(i)? {
            continue;
        }
        match straight_ends(edge) {
            Some(ends) => {
                found.insert(i, (ends, None));
            }
            None => out.curved += 1,
        }
    }
    if found.is_empty() {
        fail!("立体に、まっすぐな辺がありません");
    }
    if found.len() > MOST {
        fail!(
            "立体の辺が多すぎます（まっすぐな辺が {} 本。{MOST} 本まで）",
            found.len()
        );
    }
    // 名前がそのまま残っているものを先に決め、名前の変わったもの（辺が分かれた・つながった）はそのあと
    let mut lost = vec![];
    for (id, name) in known {
        match found.iter_mut().find(|(i, _)| names.edge_label(**i) == name) {
            Some((_, (_, own))) => *own = Some(id.clone()),
            None => lost.push((id, names.find_edges(name).map(|f| f.items).unwrap_or_default())),
        }
    }
    for (id, items) in &lost {
        let free = |i: &&usize| matches!(found.get(*i), Some((_, None)));
        if let Some(i) = items.iter().find(free) {
            found[i].1 = Some((*id).clone());
        }
    }
    for (i, (_, own)) in &mut found {
        if own.is_none() {
            let id = format!("L{}", out.edges.len() + 1);
            if let Some((from, _)) = lost.iter().find(|(_, items)| items.contains(i)) {
                out.parted.push((id.clone(), (*from).clone()));
            }
            out.edges.insert(id.clone(), names.edge_label(*i).into());
            *own = Some(id);
        }
    }
    let mut lines: Vec<(String, [P3; 2])> = found
        .into_values()
        .filter_map(|(ends, id)| Some((id?, ends)))
        .collect();
    lines.sort_by_key(|(id, _)| out.edges.get_index_of(id));

    // 角は、そこに集まる線の ID をつないで呼ぶ
    let near = shape.flatness().max(SAME);
    let mut corners: Vec<(P3, Vec<&str>)> = vec![];
    let mut ends_at = vec![];
    for (id, ends) in &lines {
        ends_at.push(ends.map(|p| {
            let k = corners.iter().position(|(at, _)| norm(sub(*at, p)) < near);
            let k = k.unwrap_or_else(|| {
                corners.push((p, vec![]));
                corners.len() - 1
            });
            corners[k].1.push(id);
            k
        }));
    }
    let corner = |k: usize| corners[k].1.join("+");
    out.path.points = (0..corners.len()).map(|k| (corner(k), corners[k].0)).collect();
    let line = |((id, _), at): (&(String, _), [usize; 2])| (id.clone(), at.map(corner));
    out.path.lines = lines.iter().zip(ends_at).map(line).collect();
    Ok(out)
}

/// 線の一覧。3D スケッチと、平面のスケッチ（作図線でない直線）が使える。
fn drawn_path(ctx: &Context, id: &str) -> Result<Path> {
    let Some(feature) = ctx.feature(id) else {
        fail!("フレームの線のスケッチがありません");
    };
    if let Kind::Wire(w) = &feature.kind {
        return Ok(Path::from(&w.wire));
    }
    let (feature, data) = ctx.sketch(id, "線のスケッチ")?;
    let (sketch, plane) = (&feature.sketch, data.profile.plane);
    let mut path = Path::default();
    for (id, e) in &sketch.entities {
        match e {
            Entity::Line {
                p1,
                p2,
                construction: false,
            } => {
                for p in [p1, p2] {
                    path.points.insert(p.clone(), plane.to_world(sketch.xy(p)));
                }
                path.lines.insert(id.clone(), [p1.clone(), p2.clone()]);
            }
            e if e.is_point() || e.construction() => {}
            _ => fail!("フレームの線は、直線だけです（曲がった線は作図線にしてください）"),
        }
    }
    Ok(path)
}

impl FrameFeature {
    pub fn section_label(section: &SectionRef, ctx: &Context) -> String {
        match section {
            SectionRef::Standard(key) => standard(key).map_or(key.as_str(), |s| s.label).into(),
            SectionRef::Sketch(id) => ctx.feature(id).map_or(id, |f| &f.name).clone(),
        }
    }

    /// 直前の立体の辺に沿うもの。
    pub fn around() -> FrameFeature {
        FrameFeature {
            path: SOLID.into(),
            ..FrameFeature::default()
        }
    }

    /// 立体の辺を線にする。
    fn trace(&self, ctx: &Context) -> Result<Traced> {
        let Some(body) = &ctx.body else {
            fail!("フレームより前に、辺を線にする立体がありません");
        };
        let made_by = |face: &String| ctx.feature(face.split('/').next()?);
        let mut makers = body.names.face_labels().iter().filter_map(made_by);
        if makers.any(|f| matches!(f.kind, Kind::Frame(_))) {
            fail!("フレームの材の辺は、別のフレームの線にできません");
        }
        trace(body, &self.edges)
    }

    /// 材を置く線。
    pub fn lines(&self, ctx: &Context) -> Result<Path> {
        if self.path == SOLID {
            return Ok(self.trace(ctx)?.path);
        }
        if ctx.body.is_some() {
            fail!(
                "スケッチの線のフレームは、パートの最初のボディにしてください（ほかの部品とは、アセンブリで組み合わせます）"
            );
        }
        drawn_path(ctx, &self.path)
    }

    /// 立体の今の辺に合わせて、線の ID を決め直す。
    fn follow(&mut self, ctx: &Context) -> Result<()> {
        if self.path != SOLID {
            self.edges.clear();
            return Ok(());
        }
        let traced = self.trace(ctx)?;
        // 1 本の辺が分かれたら、どちらも元の辺の設定のまま
        for (id, from) in traced.parted {
            if self.without.contains(&from) {
                self.without.push(id.clone());
            }
            if let Some(own) = self.own.get(&from).cloned() {
                self.own.insert(id, own);
            }
        }
        self.edges = traced.edges;
        if traced.curved > 0 {
            ctx.note(format!("曲がった辺 {} 本には、材を置いていません", traced.curved));
        }
        let Path { points, lines } = traced.path;
        let joints = self.joints.keys().filter(|id| !points.contains_key(*id));
        let members = self.own.keys().chain(&self.without);
        let unused = joints.count() + members.filter(|id| !lines.contains_key(*id)).count();
        if unused > 0 {
            ctx.note(format!(
                "立体の辺や角が変わったので、材・接続部の設定のうち {unused} 個を使っていません"
            ));
        }
        Ok(())
    }

    pub fn along(d: &PartDocument, path: &str) -> Result<FrameFeature> {
        match &d.get(path)?.kind {
            Kind::Wire(_) | Kind::Sketch(_) => Ok(FrameFeature {
                path: path.into(),
                ..FrameFeature::default()
            }),
            _ => fail!("{path} はスケッチではありません"),
        }
    }

    /// 材の断面と角度。
    pub fn section_of(&self, line: &str) -> (&SectionRef, f64) {
        let own = self.own.get(line);
        let section = own.and_then(|o| o.section.as_ref()).unwrap_or(&self.section);
        (section, self.angle + own.map_or(0.0, |o| o.angle))
    }

    fn load(&self, section: &SectionRef, ctx: &Context) -> Result<Section> {
        let flat = Plane {
            origin: [0.0; 3],
            x_dir: [1.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
        };
        let profile = match section {
            SectionRef::Standard(key) => {
                let Some(found) = standard(key) else {
                    fail!("断面 {key} はありません");
                };
                let own = |l: &section::Loop| l.iter().map(|(tag, c)| segment(tag, c)).collect();
                let loops = found.loops(self.plain).iter().map(own).collect();
                Profile { plane: flat, loops }
            }
            SectionRef::Sketch(id) => {
                let drawn = ctx
                    .profile(id)
                    .map_err(|e| Error(format!("断面のスケッチ {id}: {e}")))?;
                let (lo, hi) = extent(drawn);
                let middle = [0, 1].map(|k| (lo[k] + hi[k]) / 2.0);
                let mut loops = drawn.loops.clone();
                for p in loops.iter_mut().flatten().flat_map(|s| &mut s.points) {
                    *p = [p[0] - middle[0], p[1] - middle[1]];
                }
                Profile { plane: flat, loops }
            }
        };
        let (lo, hi) = extent(&profile);
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        Ok(Section { size, profile })
    }

    /// 材と金具の位置を決める。
    pub fn lay(&self, ctx: &Context) -> Result<Laid> {
        let mut sections = IndexMap::new();
        let used = std::iter::once(&self.section).chain(self.own.values().filter_map(|o| o.section.as_ref()));
        for section in used {
            let key = serde_json::to_string(section).unwrap_or_default();
            if !sections.contains_key(&key) {
                sections.insert(key, self.load(section, ctx)?);
            }
        }
        let bar = |id: &str| {
            let (section, angle) = self.section_of(id);
            let key = serde_json::to_string(section).unwrap_or_default();
            let size = sections[&key].size;
            Bar { key, size, angle }
        };
        let Some(first) = Axis::of(&self.through) else {
            fail!("通す材 {} はありません（x / y / z）", self.through);
        };
        let rules = Rules {
            first,
            joints: self.joints.clone(),
        };
        let path = self.lines(ctx)?;
        let laid = lay(&path, &self.without, &rules, bar).map_err(Error)?;
        let brackets = brackets(&laid.members, self.brackets.parse().unwrap_or(0));
        Ok(Laid {
            members: laid.members,
            nodes: laid.nodes,
            brackets,
            sections,
        })
    }
}

/// 材 1 本の形。直角の端は押し出しの端のまま、斜めの端は長めに押し出してから切る。
fn raised(kernel: Kernel, m: &Member, section: &Section) -> Result<Made> {
    let is_square = |cuts: &[Cut]| matches!(cuts, [c] if dot(c.out, m.along).abs() > 1.0 - 1e-9);
    let square = m.ends.each_ref().map(|e| is_square(&e.cuts));
    let [mut start, mut end] = m.span();
    if !square[0] {
        start -= 1.0;
    }
    if !square[1] {
        end += 1.0;
    }
    let plane = Plane {
        origin: along(m.from, m.along, start),
        x_dir: m.wide,
        normal: m.along,
    };
    let outside = |s: &Segment| {
        let [a, b] = s.ends().filter(|_| s.kind == SegmentKind::Line)?;
        [("w", 0), ("h", 1)].into_iter().find_map(|(name, i)| {
            let edge = section.size[i] / 2.0;
            let is_on = (a[i] - b[i]).abs() < 1e-9 && (a[i].abs() - edge).abs() < 1e-7;
            is_on.then(|| format!("{name}{}", if a[i] > 0.0 { "+" } else { "-" }))
        })
    };
    let mut loops = section.profile.loops.clone();
    for s in loops.iter_mut().flatten() {
        s.tag = format!("{}.{}", m.id, outside(s).unwrap_or_else(|| s.tag.clone()));
    }
    let mut made = kernel.extrude(&Profile { plane, loops }, end - start)?;
    for origin in &mut made.history {
        if let Origin::Cap(end) = origin {
            *origin = Origin::Side(format!("{}.{end}", m.id));
        }
    }
    if kernel == Kernel::Prism {
        return Ok(made);
    }
    let [w, h] = section.size.map(|v| v / 2.0);
    let reach: Vec<P3> = [start, end]
        .into_iter()
        .flat_map(|t| {
            let corner =
                move |(a, b): (f64, f64)| plane.translated(scale(m.along, t - start)).to_world([a, b]);
            [(w, h), (w, -h), (-w, h), (-w, -h)].map(corner)
        })
        .collect();
    for (k, name) in ["start", "end"]
        .into_iter()
        .enumerate()
        .filter(|(k, _)| !square[*k])
    {
        for (i, cut) in m.ends[k].cuts.iter().enumerate() {
            let tag = match i {
                0 => format!("{}.{name}", m.id),
                _ => format!("{}.{name}{}", m.id, i + 1),
            };
            let tool = beyond(kernel, cut, &reach, tag)?;
            let mut left = kernel.boolean(Boolean::Cut, &[&made.shape, &tool.shape])?;
            left.history = traced_through(&left.history, &[&made, &tool]);
            left.absorbed.clear();
            made = left;
        }
    }
    Ok(made)
}

/// 平面 `cut` の外側にある `points` を、全部含む箱。切り口になる面は `tag` と呼ぶ。
fn beyond(kernel: Kernel, cut: &Cut, points: &[P3], tag: String) -> Result<Made> {
    let mut plane = Plane::on_face(cut.at, cut.out);
    let flat = points.iter().map(|&p| {
        let [x, y] = plane.to_local(p);
        [x, y, plane.height(p)]
    });
    let (lo, hi) = bounds(flat);
    plane.origin = plane.to_world([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
    let [x, y] = [0, 1].map(|k| (hi[k] - lo[k]) / 2.0 + 1.0);
    let corners = [[-x, -y], [x, -y], [x, y], [-x, y]];
    let side = |i: usize| Segment::line("", corners[i], corners[(i + 1) % 4]);
    let loops = vec![(0..4).map(side).collect()];
    let mut made = kernel.extrude(&Profile { plane, loops }, hi[2].max(0.0) + 1.0)?;
    for origin in &mut made.history {
        *origin = match origin {
            Origin::Cap("start") => Origin::Side(tag.clone()),
            _ => Origin::New,
        };
    }
    Ok(made)
}

/// 金具 1 つの形: L 形の板と、両側の三角のリブ。
fn bent(kernel: Kernel, b: &Bracket) -> Result<Made> {
    let (l, t) = (b.leg, PLATE * b.leg);
    let rib = RIB * b.leg;
    let normal = cross(b.arms[0], b.arms[1]);
    let slab = |name: &str, corners: &[P2], from: f64, to: f64| -> Result<Made> {
        let origin = along(b.corner, normal, from - b.width / 2.0);
        let plane = Plane {
            origin,
            x_dir: b.arms[0],
            normal,
        };
        let side = |(i, &p): (usize, &P2)| {
            Segment::line(
                &format!("brk.{}.{name}{i}", b.id),
                p,
                corners[(i + 1) % corners.len()],
            )
        };
        let loops = vec![corners.iter().enumerate().map(side).collect()];
        let mut made = kernel.extrude(&Profile { plane, loops }, to - from)?;
        for origin in &mut made.history {
            if let Origin::Cap(end) = origin {
                *origin = Origin::Side(format!("brk.{}.{name}.{end}", b.id));
            }
        }
        Ok(made)
    };
    let web = [[0.0, 0.0], [l, 0.0], [l, t], [t, l], [0.0, l]];
    let plate = [[0.0, 0.0], [l, 0.0], [l, t], [t, t], [t, l], [0.0, l]];
    let parts = [
        slab("l", &plate, 0.0, b.width)?,
        slab("a", &web, 0.0, rib)?,
        slab("b", &web, b.width - rib, b.width)?,
    ];
    if kernel == Kernel::Prism {
        return Ok(parts[0].clone());
    }
    let mut made = kernel.boolean(Boolean::Union, &parts.each_ref().map(|p| &*p.shape))?;
    made.history = traced_through(&made.history, &parts.each_ref());
    made.absorbed.clear();
    Ok(made)
}

impl Behavior for FrameFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("through", OptionKind::Choice(THROUGH)),
                ("brackets", OptionKind::Choice(BRACKETS)),
                ("plain", OptionKind::Bool),
            ],
            option_labels: &[
                ("through", "接続部で先に通す材"),
                ("brackets", "L 形の金具"),
                ("plain", "溝を省いて表示を軽くする"),
                ("angle", "断面の角度"),
            ],
            ..Info::new("フレーム", "Frame")
        };
        &INFO
    }

    dims!(angle);

    fn deps(&self) -> BTreeSet<&str> {
        let own = self.own.values().filter_map(|o| o.section.as_ref());
        let used = own.chain([&self.section]).filter_map(|s| match s {
            SectionRef::Sketch(id) => Some(id.as_str()),
            SectionRef::Standard(_) => None,
        });
        used.chain(Some(self.path.as_str()).filter(|path| *path != SOLID))
            .collect()
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        self.follow(ctx)?;
        let laid = self.lay(ctx)?;
        let mut parts = Vec::with_capacity(laid.members.len() + laid.brackets.len());
        for m in &laid.members {
            parts.push(raised(ctx.kernel, m, &laid.sections[&m.bar.key])?);
        }
        for b in &laid.brackets {
            parts.push(bent(ctx.kernel, b)?);
        }
        let made = ctx.kernel.gathered(&parts)?;
        let names = name_result(id, &made, &[]);
        Ok(Output::body(made.shape, names))
    }
}
