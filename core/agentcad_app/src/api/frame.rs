//! フレーム（D170・D171）の API。作るのは `feature.add`（type = "frame"）。ここにあるのは、材ごと・接続部ごとの設定と切断リスト。

use std::fmt::Write;

use agentcad_frame::layout::{Joint, Member, Node};
use agentcad_frame::section::STANDARD;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::features::{wire_dims, DimRow};
use super::state::Reply;
use super::{Api, Item};
use crate::error::{fail, Error, Result};
use crate::frame::{FrameFeature, Laid, Own, SectionRef, SOLID};
use crate::geom::{bounds, P3};
use crate::history::Undoable;
use crate::part::context::Context;
use crate::part::{Feature, Kind, PartDocument};
use crate::paths;
use crate::wire::WireFeature;

/// 渡したものだけを、丸ごと置き換える。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetFrame {
    doc: String,
    id: String,
    path: Option<String>,
    section: Option<SectionRef>,
    joints: Option<IndexMap<String, Joint>>,
    without: Option<Vec<String>>,
    own: Option<IndexMap<String, Own>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportList {
    doc: String,
    id: String,
    path: String,
}

#[derive(Serialize)]
pub(super) struct ListSaved {
    path: String,
}

#[derive(Serialize)]
struct SectionRow {
    value: SectionRef,
    label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BoxFrame {
    doc: String,
    #[serde(default = "usual_size")]
    size: P3,
}

/// 箱の、初めの幅・高さ・奥行。
fn usual_size() -> P3 {
    [600.0, 800.0, 400.0]
}

#[derive(Serialize)]
struct MemberRow {
    id: String,
    label: String,
    length: f64,
    /// 両端の切り口の、直角からの傾き（度）
    slants: [f64; 2],
    section: String,
    /// 両端の接続部
    nodes: [String; 2],
    /// 外形の線（画面で囲むのに使う）
    edges: Vec<[P3; 2]>,
}

#[derive(Serialize)]
struct NodeRow {
    id: String,
    at: P3,
    /// ここを途中で通り抜ける材
    passing: Vec<String>,
    /// ここに端がある材（通す順）
    members: Vec<String>,
    miter: bool,
    can_miter: bool,
}

#[derive(Serialize)]
struct ListRow {
    section: String,
    length: f64,
    slants: [f64; 2],
    count: usize,
    members: Vec<String>,
}

#[derive(Serialize)]
struct BracketRow {
    label: String,
    count: usize,
}

#[derive(Serialize)]
struct LineRow {
    id: String,
    ends: [P3; 2],
}

#[derive(Serialize)]
struct PathRow {
    id: String,
    name: String,
}

#[derive(Serialize)]
pub(super) struct FrameState {
    /// 組めない理由（そのときは members・nodes・list が空）
    error: Option<String>,
    /// 線の寸法（3D スケッチのもの）
    dims: Vec<DimRow>,
    /// 材を置ける線の全部（組めないときも、線が決まればある）
    lines: Vec<LineRow>,
    /// 選べる線: 立体があればその辺、無ければスケッチ
    paths: Vec<PathRow>,
    path: String,
    sections: Vec<SectionRow>,
    section: SectionRef,
    joints: IndexMap<String, Joint>,
    without: Vec<String>,
    own: IndexMap<String, Own>,
    members: Vec<MemberRow>,
    nodes: Vec<NodeRow>,
    list: Vec<ListRow>,
    brackets: Vec<BracketRow>,
    /// 切った材の長さの合計（mm）
    total: f64,
    /// 全体の外形
    size: Option<P3>,
}

fn frame_of<'a>(d: &'a PartDocument, id: &str) -> Result<&'a FrameFeature> {
    match &d.get(id)?.kind {
        Kind::Frame(f) => Ok(f),
        _ => fail!("{id} はフレームではありません"),
    }
}

fn section_label(ctx: &Context, key: &str) -> String {
    let section = serde_json::from_str(key).unwrap_or_default();
    FrameFeature::section_label(&section, ctx)
}

fn list_rows(ctx: &Context, laid: &Laid) -> Vec<ListRow> {
    let row = |r: agentcad_frame::list::Row| ListRow {
        section: section_label(ctx, &r.key),
        length: r.length,
        slants: r.slants,
        count: r.members.len(),
        members: r.members,
    };
    laid.cut_list().into_iter().map(row).collect()
}

/// 金具を、大きさごとに数える。
fn bracket_rows(laid: &Laid) -> Vec<BracketRow> {
    let mut count: IndexMap<String, usize> = IndexMap::new();
    for b in &laid.brackets {
        *count
            .entry(format!("L 形の金具 {}×{}", b.leg, b.leg))
            .or_default() += 1;
    }
    let row = |(label, count)| BracketRow { label, count };
    count.into_iter().map(row).collect()
}

fn is_drawn(f: &Feature) -> bool {
    matches!(f.kind, Kind::Wire(_) | Kind::Sketch(_))
}

impl Api {
    /// 箱の 12 本の線の 3D スケッチと、その線に断面を当てはめたフレームを、1 つの操作で作る。
    pub(super) fn frame_box(&mut self, p: BoxFrame) -> Result<Reply<'_>> {
        self.close_session(&p.doc)?;
        let d = self.ws.part_mut(&p.doc)?;
        let mut wire = WireFeature::default();
        wire.wire.draw_box([0.0; 3], p.size).map_err(Error)?;
        let made = d.transaction("箱のフレームを作成", |d| {
            let lines = d.add(Feature::new(wire));
            let frame = FrameFeature::along(d, &lines)?;
            Ok(vec![d.add(Feature::new(frame)), lines])
        })?;
        Ok(self.state(&p.doc)?.created(made))
    }

    /// 材ごと・接続部ごとの設定を変える。組めない設定は断り、何も変えない。
    pub(super) fn frame_set(&mut self, p: SetFrame) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(&p.doc)?;
        let name = d.get(&p.id)?.name.clone();
        let mut frame = frame_of(d, &p.id)?.clone();
        let before = &d.features()[..d.index(&p.id)?];
        let own = p.own.iter().flat_map(IndexMap::values);
        for section in own.filter_map(|o| o.section.as_ref()).chain(&p.section) {
            if let SectionRef::Sketch(id) = section {
                if !before.iter().any(|f| f.id == *id && f.sketch().is_some()) {
                    fail!("断面にするスケッチは、ツリーでフレームより前のものを選んでください");
                }
            }
        }
        if let Some(path) = &p.path {
            if path != SOLID && !before.iter().any(|f| f.id == *path && is_drawn(f)) {
                fail!("線のスケッチは、ツリーでフレームより前のものを選んでください");
            }
        }
        let ctx = d.context_before(&p.id)?;
        // 今も組めないなら（線を直した直後など）、1 つずつ直せるように、組めない途中の設定も受け付ける
        let was_good = frame.lay(&ctx).is_ok();
        frame.path = p.path.unwrap_or(frame.path);
        let path = frame.lines(&ctx)?;
        let (line, point) = (
            |id: &String| path.lines.contains_key(id),
            |id: &String| path.points.contains_key(id),
        );
        let named = p
            .own
            .iter()
            .flat_map(IndexMap::keys)
            .chain(p.without.iter().flatten());
        let listed = p.joints.iter().flat_map(IndexMap::values).flat_map(|j| &j.order);
        if let Some(id) = named.chain(listed).find(|id| !line(id)) {
            fail!("線 {id} はありません");
        }
        if let Some(id) = p.joints.iter().flat_map(IndexMap::keys).find(|id| !point(id)) {
            fail!("接続部 {id} はありません");
        }
        frame.section = p.section.unwrap_or(frame.section);
        frame.joints = p.joints.unwrap_or(frame.joints);
        frame.without = p.without.unwrap_or(frame.without);
        frame.own = p.own.unwrap_or(frame.own);
        // 既定のままの設定と、もう無い線・点の設定は残さない
        frame.own.retain(|id, o| line(id) && *o != Own::default());
        frame.without.retain(|id| line(id));
        for j in frame.joints.values_mut() {
            j.order.retain(|id| line(id));
        }
        frame.joints.retain(|id, j| point(id) && *j != Joint::default());
        if was_good {
            frame.lay(&ctx)?;
        }
        drop(ctx);
        d.transaction(&format!("{name} の設定を変更"), |d| {
            d.edit(&p.id)?.kind = Kind::Frame(frame);
            Ok(())
        })?;
        self.state(&p.doc)
    }

    /// 材と接続部の一覧・切断リスト・選べる断面。
    pub(super) fn frame_state(&mut self, p: Item) -> Result<FrameState> {
        let d = self.ws.part(&p.doc)?;
        let f = frame_of(d, &p.id)?;
        let ctx = d.context_before(&p.id)?;
        let before = &d.features()[..d.index(&p.id)?];
        let standard = STANDARD.iter().map(|s| SectionRow {
            value: SectionRef::Standard(s.key.into()),
            label: s.label.into(),
        });
        let flat = before.iter().filter(|x| x.sketch().is_some() && x.id != f.path);
        let drawn = flat.map(|x| SectionRow {
            value: SectionRef::Sketch(x.id.clone()),
            label: format!("スケッチ: {}", x.name),
        });
        let sketches = before.iter().filter(|x| is_drawn(x)).map(|x| PathRow {
            id: x.id.clone(),
            name: x.name.clone(),
        });
        let solid = || PathRow {
            id: SOLID.into(),
            name: "立体の辺".into(),
        };
        let paths = match ctx.body {
            Some(_) => vec![solid()],
            None => sketches.collect(),
        };
        let path = f.lines(&ctx).unwrap_or_default();
        let line = |(id, ends): (&String, &[String; 2])| LineRow {
            id: id.clone(),
            ends: ends.each_ref().map(|p| path.points[p]),
        };
        let (laid, error) = match f.lay(&ctx) {
            Ok(laid) => (Some(laid), None),
            Err(e) => (None, Some(e.0)),
        };
        let member = |m: &Member| MemberRow {
            id: m.id.clone(),
            label: m.label.clone(),
            length: m.length(),
            slants: m.slants(),
            section: section_label(&ctx, &m.bar.key),
            nodes: m.ends.each_ref().map(|e| e.node.clone()),
            edges: m.solid.edges.clone(),
        };
        let node = |n: &Node| NodeRow {
            id: n.id.clone(),
            at: n.at,
            passing: n.passing.clone(),
            members: n.members.clone(),
            miter: n.miter,
            can_miter: n.can_miter,
        };
        let size = laid.as_ref().map(|l| {
            let (lo, hi) = bounds(l.members.iter().flat_map(|m| m.solid.corners.iter().copied()));
            [0, 1, 2].map(|k| hi[k] - lo[k])
        });
        Ok(FrameState {
            dims: wire_dims(d, d.get(&p.id)?)?,
            lines: path.lines.iter().map(line).collect(),
            paths,
            path: f.path.clone(),
            sections: standard.chain(drawn).collect(),
            section: f.section.clone(),
            joints: f.joints.clone(),
            without: f.without.clone(),
            own: f.own.clone(),
            members: laid.iter().flat_map(|l| l.members.iter().map(member)).collect(),
            nodes: laid.iter().flat_map(|l| l.nodes.iter().map(node)).collect(),
            list: laid.as_ref().map(|l| list_rows(&ctx, l)).unwrap_or_default(),
            brackets: laid.as_ref().map(bracket_rows).unwrap_or_default(),
            total: laid.iter().flat_map(|l| &l.members).map(Member::length).sum(),
            size,
            error,
        })
    }

    /// 切断リストを CSV に書き出す（表計算ソフトで開けるように、BOM 付きの UTF-8）。
    pub(super) fn frame_export(&mut self, p: ExportList) -> Result<ListSaved> {
        let d = self.ws.part(&p.doc)?;
        let ctx = d.context_before(&p.id)?;
        let laid = frame_of(d, &p.id)?.lay(&ctx)?;
        let mut text = String::from("\u{feff}品名,長さ (mm),切り口 1 (°),切り口 2 (°),本数,材\r\n");
        // スケッチの名前は自由に付けられるので、引用符で囲む
        let quoted = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let label = |id: &String| {
            laid.members
                .iter()
                .find(|m| m.id == *id)
                .map_or("", |m| m.label.as_str())
        };
        for r in list_rows(&ctx, &laid) {
            let members: Vec<&str> = r.members.iter().map(label).collect();
            let _ = write!(
                text,
                "{},{},{},{},{},{}\r\n",
                quoted(&r.section),
                r.length,
                r.slants[0],
                r.slants[1],
                r.count,
                quoted(&members.join("・"))
            );
        }
        for b in bracket_rows(&laid) {
            let _ = write!(text, "{},,,,{},\r\n", quoted(&b.label), b.count);
        }
        let mut path = paths::absolute_path(&p.path);
        if paths::extension(&path) != "csv" {
            path.push_str(".csv");
        }
        std::fs::write(&path, text).map_err(|e| Error(format!("保存できません: {path}（{e}）")))?;
        Ok(ListSaved { path })
    }
}
