//! フィーチャー: 作る（`feature.add`）、寸法・設定の編集、ツリーの操作（移動・削除・抑制・名前・ロールバック）、外観。
//!
//! 種類ごとの違いはフィーチャーの側が持つ（`part::features`）。ここにあるのは、作るときの既定値と検査、画面に出す名前の表だけ。

use std::collections::BTreeSet;

use indexmap::{IndexMap, IndexSet};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::sketch::{ConstraintRow, EntityRow};
use super::state::{entity_rows, Axes, Reply};
use super::{one_of, Api, Item};
use crate::error::{fail, Error, Result};
use crate::expr::references;
use crate::frame::{FrameFeature, SOLID};
use crate::geom::P3;
use crate::history::Undoable;
use crate::naming::Topo;
use crate::part::appearance::normalized_paint;
use crate::part::features::{
    ChamferFeature, CircularPatternFeature, DraftFeature, ExtrudeFeature, FilletFeature, HoleEnd,
    HoleFeature, LinearPatternFeature, LoftFeature, MirrorFeature, PlaneFeature, RevolveFeature, RibFeature,
    ShellFeature, SketchFeature, SweepFeature,
};
use crate::part::holes::{CUSTOM, SIZES};
use crate::part::{DirRef, Feature, Kind, Op, OptionKind, PartDocument, PlaneRef};
use crate::sketch::Entity;
use crate::wire::WireFeature;

/// 参照の設定で使える参照の形。
pub(super) const PLANE_KEYS: &[&str] = &["plane", "face", "feature"];
const DIR_KEYS: &[&str] = &["axis", "edge"];
const AXIS_KEYS: &[&str] = &["axis", "edge", "face"];

/// 寸法の拘束の画面の名前。
fn constraint_label(kind: &str) -> &str {
    match kind {
        "distance" => "距離",
        "hdistance" => "水平距離",
        "vdistance" => "垂直距離",
        "length" => "長さ",
        "radius" => "半径",
        "angle" => "角度",
        other => other,
    }
}

/// 寸法の画面の名前と単位。
fn dim_label(key: &str) -> (&str, &'static str) {
    match key {
        "distance" => ("距離", "mm"),
        "radius" => ("半径", "mm"),
        "angle" => ("角度", "°"),
        "draft" => ("勾配", "°"),
        "offset" => ("オフセット", "mm"),
        "spacing" => ("間隔", "mm"),
        "count" => ("個数", "個"),
        "spacing2" => ("間隔（方向 2）", "mm"),
        "count2" => ("個数（方向 2）", "個"),
        "thickness" => ("厚さ", "mm"),
        "depth" => ("深さ", "mm"),
        "diameter" => ("穴の直径", "mm"),
        "cbore_diameter" => ("ザグリの直径", "mm"),
        "cbore_depth" => ("ザグリの深さ", "mm"),
        "csink_diameter" => ("皿の直径", "mm"),
        "csink_angle" => ("皿の角度", "°"),
        "tip_angle" => ("ドリルの先端角", "°"),
        other => (other, "mm"),
    }
}

/// 設定の画面の名前。
fn option_label(key: &'static str) -> &'static str {
    match key {
        "end" => "押し出し状態",
        "op" => "操作",
        "reverse" => "向きを反転",
        "base" => "基準の平面",
        "seeds" => "元のフィーチャー",
        "direction" => "方向",
        "direction2" => "方向 2",
        "reverse2" => "方向 2 を反転",
        "axis" => "回転軸",
        "plane" => "ミラーの平面",
        "faces" => "取り除く面",
        "edges" => "対象のエッジ",
        "outward" => "外側に厚みを付ける",
        "kind" => "穴の種類",
        "size" => "サイズ（メートル並目）",
        "profile" => "断面（スケッチ）",
        "path" => "経路（スケッチ）",
        "sections" => "断面（つなぐ順）",
        "straight" => "断面どうしを直線でつなぐ",
        "neutral" => "中立面",
        "draft_outward" => "勾配で外側へ広げる",
        other => other,
    }
}

/// 参照（`{"face": 名前}` など）を読む。
pub(super) fn reference<T: DeserializeOwned>(value: &Value, keys: &[&str]) -> Result<T> {
    let known = value
        .as_object()
        .is_some_and(|o| o.len() == 1 && o.keys().all(|k| keys.contains(&k.as_str())));
    match serde_json::from_value(value.clone()) {
        Ok(found) if known => Ok(found),
        _ => fail!(
            "参照の形が不正です（{} のどれか 1 つ）: {value}",
            keys.join(" / ")
        ),
    }
}

// ---------------------------------------------------------------- 作る

/// `feature.add` の引数。使うものは種類による。関係ない引数は無視する（画面は「スケッチから作る」ボタンで同じ引数を送る）。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewFeature {
    doc: String,
    #[serde(rename = "type")]
    feature: String,
    sketch: Option<String>,
    distance: Option<f64>,
    op: Option<String>,
    reverse: Option<bool>,
    end: Option<String>,
    angle: Option<f64>,
    axis_line: Option<String>,
    path: Option<String>,
    size: Option<String>,
    /// 穴の種類
    kind: Option<String>,
    depth: Option<f64>,
    edges: Option<Vec<String>>,
    radius: Option<f64>,
    faces: Option<Vec<String>>,
    thickness: Option<f64>,
    base: Option<Value>,
    offset: Option<f64>,
    seeds: Option<Vec<String>>,
    direction: Option<Value>,
    spacing: Option<f64>,
    count: Option<f64>,
    axis: Option<Value>,
    plane: Option<Value>,
    draft: Option<f64>,
    draft_outward: Option<bool>,
    /// ロフトの断面のスケッチ（つなぐ順）
    sections: Option<Vec<String>>,
    straight: Option<bool>,
    /// 抜き勾配の中立面
    neutral: Option<Value>,
}

/// ロフトの断面にできるスケッチか確かめる。
fn sections_of(before: &[std::sync::Arc<Feature>], ids: &[String]) -> Result<Vec<String>> {
    for id in ids {
        if !before.iter().any(|f| f.id == *id && f.sketch().is_some()) {
            fail!("{id} はロフトの断面にできません（ツリーで前にあるスケッチを選んでください）");
        }
    }
    Ok(unique(ids))
}

fn sketch_of<'a>(d: &'a PartDocument, id: Option<&str>, what: &str) -> Result<(String, &'a SketchFeature)> {
    let found = id.and_then(|id| d.get(id).ok());
    match found.and_then(|f| Some((f.id.clone(), f.sketch()?))) {
        Some(found) => Ok(found),
        None => fail!("{what}を選んでください"),
    }
}

/// パターン・ミラーの元にできるフィーチャーか確かめ、重複を除く。
fn seeds_of(d: &PartDocument, ids: &[String], own: Option<&str>) -> Result<Vec<String>> {
    if ids.is_empty() {
        fail!("元にするフィーチャー（押し出し・カット・回転）を選んでください");
    }
    for id in ids {
        let usable = d.get(id).is_ok_and(|f| f.tool_op().is_some());
        if !usable || own == Some(id) {
            fail!("{id} はパターン・ミラーの元にできません（押し出し・カット・回転を選んでください。共通部分は繰り返せません）");
        }
    }
    Ok(unique(ids))
}

fn unique(names: &[String]) -> Vec<String> {
    names
        .iter()
        .cloned()
        .collect::<IndexSet<_>>()
        .into_iter()
        .collect()
}

/// パターンの向き・軸の既定: 元のフィーチャーのスケッチ平面の x 方向 / 法線に、いちばん近い世界の軸
/// （正面のスケッチから作った穴なら、直線パターンは X、円形パターンは Z のまわりになる）。
fn seed_axis(d: &PartDocument, seeds: &[String], normal: bool) -> DirRef {
    let direction = || -> Option<P3> {
        let sketch = match &d.get(seeds.first()?).ok()?.kind {
            Kind::Extrude(f) => &f.sketch,
            Kind::Revolve(f) => &f.sketch,
            Kind::Hole(f) => &f.sketch,
            _ => return None,
        };
        let plane = d.results.get(sketch)?.sketch()?.profile.plane;
        Some(if normal { plane.normal } else { plane.x_dir })
    };
    let fallback = if normal { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let v = direction().unwrap_or(fallback).map(f64::abs);
    let name = if v[0] >= v[1] && v[0] >= v[2] {
        "X"
    } else if v[1] >= v[2] {
        "Y"
    } else {
        "Z"
    };
    DirRef::Axis(name.into())
}

/// スイープの経路の既定: 断面でないスケッチのうち、いちばん新しい「閉じていない線」（無ければ、線のあるもの）。
fn default_path(d: &PartDocument, profile: &str) -> Result<String> {
    let has_curves = |f: &Feature, all: bool| {
        f.sketch().is_some_and(|s| {
            let mut entities = s.sketch.entities.values();
            entities.any(|e| !e.is_point() && (all || !e.construction()))
        })
    };
    let is_closed = |f: &Feature| {
        let data = d.results.get(&f.id).and_then(|r| r.sketch());
        data.is_some_and(|s| !s.profile.loops.is_empty())
    };
    let others = || d.features().iter().rev().filter(|f| f.id != profile);
    let open = others().find(|f| has_curves(f, false) && !is_closed(f));
    match open.or_else(|| others().find(|f| has_curves(f, true))) {
        Some(f) => Ok(f.id.clone()),
        None => fail!("経路のスケッチがありません（断面とは別のスケッチに、経路の線・円弧を描いてください）"),
    }
}

impl NewFeature {
    fn op(&self) -> Result<Op> {
        one_of("操作", self.op.as_deref().unwrap_or("add"))
    }

    fn count(&self, default: f64) -> f64 {
        self.count
            .map(f64::trunc)
            .filter(|&n| n != 0.0)
            .unwrap_or(default)
    }

    fn reversed(&self) -> bool {
        self.reverse.unwrap_or(false)
    }

    fn seeds(&self, d: &PartDocument) -> Result<Vec<String>> {
        seeds_of(d, self.seeds.as_deref().unwrap_or_default(), None)
    }

    fn make(&self, d: &PartDocument) -> Result<Feature> {
        let sketch = |what: &str| sketch_of(d, self.sketch.as_deref(), what);
        Ok(match self.feature.as_str() {
            "extrude" => Feature::new(ExtrudeFeature {
                end: one_of("押し出し状態", self.end.as_deref().unwrap_or("blind"))?,
                sketch: sketch("スケッチ")?.0,
                distance: self.distance.unwrap_or(10.0),
                op: self.op()?,
                reverse: self.reversed(),
                draft: self.draft.unwrap_or(0.0),
                draft_outward: self.draft_outward.unwrap_or(false),
            }),
            // 断面が足りないままでも作れる（画面で、先にボタンを押したとき）
            "loft" => Feature::new(LoftFeature {
                sections: sections_of(d.features(), self.sections.as_deref().unwrap_or_default())?,
                straight: self.straight.unwrap_or(false),
                op: self.op()?,
            }),
            "rib" => {
                if d.body.is_none() {
                    fail!("リブを付けるボディがありません");
                }
                Feature::new(RibFeature {
                    sketch: sketch("リブの線のスケッチ")?.0,
                    thickness: self.thickness.unwrap_or(3.0),
                    reverse: self.reversed(),
                })
            }
            "draft" => {
                if d.body.is_none() {
                    fail!("勾配を付けるボディがありません");
                }
                Feature::new(DraftFeature {
                    faces: self.faces.clone().unwrap_or_default(),
                    neutral: match &self.neutral {
                        Some(plane) => reference(plane, PLANE_KEYS)?,
                        None => DraftFeature::default().neutral,
                    },
                    angle: self.angle.unwrap_or(3.0),
                    reverse: self.reversed(),
                })
            }
            "revolve" => {
                let (id, feature) = sketch("スケッチ")?;
                let op = self.op()?;
                let center_line = |(id, e): (&String, &Entity)| {
                    let is_axis = e.is_line() && e.construction();
                    is_axis.then(|| id.clone())
                };
                let axis_line = match &self.axis_line {
                    Some(line) => line.clone(),
                    None => {
                        let entities = &feature.sketch.entities;
                        let mut lines: Vec<String> = entities.iter().filter_map(center_line).collect();
                        match (lines.pop(), lines.is_empty()) {
                            (Some(line), true) => line,
                            _ => fail!("回転軸にする作図線（中心線）を 1 本だけ用意してください"),
                        }
                    }
                };
                Feature::new(RevolveFeature {
                    sketch: id,
                    axis_line,
                    angle: self.angle.unwrap_or(360.0),
                    op,
                })
            }
            "sweep" => {
                let (profile, _) = sketch("断面のスケッチ")?;
                let path = match &self.path {
                    Some(path) => path.clone(),
                    None => default_path(d, &profile)?,
                };
                if path == profile {
                    fail!("経路のスケッチを選んでください");
                }
                sketch_of(d, Some(&path), "経路のスケッチ")?;
                Feature::new(SweepFeature {
                    profile,
                    path,
                    op: self.op()?,
                })
            }
            "hole" => {
                let (id, _) = sketch("穴の位置のスケッチ")?;
                let size = self.size.as_deref().unwrap_or("M6");
                if size != CUSTOM && !SIZES.iter().any(|(s, _)| *s == size) {
                    fail!("未知の穴のサイズ: {size}");
                }
                let mut hole = HoleFeature {
                    sketch: id,
                    kind: one_of("穴", self.kind.as_deref().unwrap_or("cbore"))?,
                    size: size.into(),
                    depth: self.depth.unwrap_or(15.0),
                    end: match self.end.as_deref() {
                        Some("through") => HoleEnd::Through,
                        _ => HoleEnd::Blind,
                    },
                    reverse: self.reversed(),
                    ..HoleFeature::default()
                };
                hole.apply_standard();
                Feature::new(hole)
            }
            // エッジ・面が空の一覧なのはよい（画面で、先にボタンを押したとき。D87）
            "fillet" => match &self.edges {
                Some(edges) => Feature::new(FilletFeature {
                    edges: edges.clone(),
                    radius: self.radius.unwrap_or(1.0),
                }),
                None => fail!("フィレットするエッジを選んでください"),
            },
            "chamfer" => match &self.edges {
                Some(edges) => Feature::new(ChamferFeature {
                    edges: edges.clone(),
                    distance: self.distance.unwrap_or(1.0),
                }),
                None => fail!("面取りするエッジを選んでください"),
            },
            "shell" => {
                if d.body.is_none() {
                    fail!("シェルにするボディがありません");
                }
                Feature::new(ShellFeature {
                    faces: self.faces.clone().unwrap_or_default(),
                    thickness: self.thickness.unwrap_or(2.0),
                    ..ShellFeature::default()
                })
            }
            "plane" => Feature::new(PlaneFeature {
                base: match &self.base {
                    Some(base) => reference(base, PLANE_KEYS)?,
                    None => PlaneRef::Plane("Front".into()),
                },
                offset: self.offset.unwrap_or(10.0),
                reverse: self.reversed(),
            }),
            "lpattern" => {
                let seeds = self.seeds(d)?;
                Feature::new(LinearPatternFeature {
                    direction: match &self.direction {
                        Some(direction) => reference(direction, DIR_KEYS)?,
                        None => seed_axis(d, &seeds, false),
                    },
                    seeds,
                    spacing: self.spacing.unwrap_or(20.0),
                    count: self.count(2.0),
                    reverse: self.reversed(),
                    ..LinearPatternFeature::default()
                })
            }
            "cpattern" => {
                let seeds = self.seeds(d)?;
                Feature::new(CircularPatternFeature {
                    axis: match &self.axis {
                        Some(axis) => reference(axis, AXIS_KEYS)?,
                        None => seed_axis(d, &seeds, true),
                    },
                    seeds,
                    count: self.count(4.0),
                    angle: self.angle.unwrap_or(360.0),
                    reverse: self.reversed(),
                })
            }
            "mirror" => Feature::new(MirrorFeature {
                seeds: self.seeds(d)?,
                plane: match &self.plane {
                    Some(plane) => reference(plane, PLANE_KEYS)?,
                    None => PlaneRef::Plane("Right".into()),
                },
            }),
            "wire" => Feature::new(WireFeature::default()),
            "frame" => match &self.sketch {
                Some(path) => Feature::new(FrameFeature::along(d, path)?),
                None if d.body.is_some() => Feature::new(FrameFeature::around()),
                None => fail!("線にする立体がありません。sketch に線のスケッチを指定してください（箱から始めるなら frame.box）"),
            },
            other => fail!("未知のフィーチャー: {other}"),
        })
    }
}

// ---------------------------------------------------------------- 引数と返事

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditDim {
    doc: String,
    id: String,
    key: String,
    value: Option<f64>,
    /// 式。空なら式を外す。
    expr: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetOption {
    doc: String,
    id: String,
    key: String,
    value: Value,
    /// `view.rollback` の表示のまま変える（面・エッジを続けて選ぶとき）。
    keep_view: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RollView {
    doc: String,
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Move {
    doc: String,
    id: String,
    index: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reorder {
    doc: String,
    ids: Vec<String>,
    /// この前に入れる。省くと最後。
    before: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Suppress {
    doc: String,
    id: String,
    value: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rename {
    doc: String,
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetRollback {
    doc: String,
    index: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetColor {
    doc: String,
    /// "#rrggbb"。`null` で外す。
    #[serde(default)]
    color: Value,
    // 対象: 面 > フィーチャー > （どちらも無ければ）パート全体
    face: Option<String>,
    faces: Option<Vec<String>>,
    feature: Option<String>,
    features: Option<Vec<String>>,
}

/// 右のパネルに出す寸法。
#[derive(Serialize)]
pub(super) struct DimRow {
    key: String,
    label: String,
    value: f64,
    expr: Option<String>,
    unit: &'static str,
    /// この寸法を持つフィーチャー（使っている 3D スケッチの寸法を、いっしょに出すとき）。
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    /// 3D で測っている 2 点（`feature.dims` だけ。無ければ文字だけを出す）。
    #[serde(flatten)]
    line: Option<DimLine>,
}

#[derive(Serialize)]
struct DimLine {
    a: P3,
    b: P3,
}

/// 右のパネルに出す設定。
#[derive(Serialize)]
struct OptionRow {
    key: &'static str,
    label: &'static str,
    value: Value,
    kind: &'static str,
    /// 選択肢 (値, 画面の名前)
    #[serde(skip_serializing_if = "Option::is_none")]
    choices: Option<Vec<[String; 2]>>,
}

#[derive(Serialize)]
pub(super) struct Params<'a> {
    id: &'a str,
    name: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    type_label: &'static str,
    suppressed: bool,
    params: Vec<DimRow>,
    options: IndexMap<&'static str, Value>,
    option_meta: Vec<OptionRow>,
    state: Option<&'static str>,
    message: Option<&'a str>,
}

#[derive(Serialize)]
pub(super) struct Dims<'a> {
    id: &'a str,
    name: &'a str,
    dims: Vec<DimRow>,
    /// 使っているスケッチと、その寸法。
    sketches: Vec<DimSketch<'a>>,
}

#[derive(Serialize)]
struct DimSketch<'a> {
    id: &'a str,
    name: &'a str,
    plane: Axes,
    entities: Vec<EntityRow<'a>>,
    constraints: Vec<ConstraintRow<'a>>,
}

fn dim_rows(f: &Feature) -> Vec<DimRow> {
    let own = f.sketch().map(|s| &s.sketch.constraints);
    let hidden = f.hidden_dims();
    let dims = f.dims().into_iter().filter(|(key, _)| !hidden.contains(key));
    dims.map(|(key, value)| {
        let (label, expr, unit) = match own.and_then(|c| c.get(key)) {
            Some(c) => {
                let label = format!("{} ({key})", constraint_label(&c.kind));
                (label, &c.expr, if c.kind == "angle" { "°" } else { "mm" })
            }
            None => {
                let (label, unit) = dim_label(key);
                let own = f.info().option_labels.iter().find(|(k, _)| *k == key);
                let label = own.map_or(label, |(_, label)| label);
                let label = match &f.kind {
                    Kind::Wire(w) => super::wire::dim_name(&w.wire, key),
                    _ => label.into(),
                };
                return DimRow {
                    key: key.into(),
                    label,
                    value,
                    expr: f.exprs.get(key).cloned(),
                    unit,
                    owner: None,
                    line: None,
                };
            }
        };
        DimRow {
            key: key.into(),
            label,
            value,
            expr: expr.clone(),
            unit,
            owner: None,
            line: None,
        }
    })
    .collect()
}

/// 寸法と、3D で測っている 2 点。位置が決まらなくても、値は直せるように文字で出す。
fn placed_dims(d: &PartDocument, f: &Feature) -> Result<Vec<DimRow>> {
    let mut dims = dim_rows(f);
    if let Some(own) = d.results.get(&f.id).filter(|r| r.error.is_none()) {
        let lines = f.dimension_lines(&d.context_before(&f.id)?, own);
        for (key, [a, b]) in lines.unwrap_or_default() {
            if let Some(dim) = dims.iter_mut().find(|dim| dim.key == key) {
                dim.line = Some(DimLine { a, b });
            }
        }
    }
    Ok(dims)
}

/// 立体の辺を線にしたフレームなら、その立体を作っているフィーチャー（寸法をフレームからも直せるようにする）。
fn solid_under<'a>(d: &'a PartDocument, f: &Feature) -> Result<Vec<&'a Feature>> {
    if !matches!(&f.kind, Kind::Frame(frame) if frame.path == SOLID) {
        return Ok(vec![]);
    }
    let before = d.features()[..d.index(&f.id)?].iter().map(|x| &**x);
    Ok(before.filter(|x| x.info().makes_body && !x.suppressed).collect())
}

/// フィーチャー `f` が使っている 3D スケッチの寸法。
pub(super) fn wire_dims(d: &PartDocument, f: &Feature) -> Result<Vec<DimRow>> {
    let used = f.deps();
    let is_used =
        |x: &&std::sync::Arc<Feature>| matches!(x.kind, Kind::Wire(_)) && used.contains(x.id.as_str());
    let mut rows = vec![];
    for wire in d.features().iter().filter(is_used) {
        let owner = Some(wire.id.clone());
        rows.extend(placed_dims(d, wire)?.into_iter().map(|row| DimRow {
            owner: owner.clone(),
            ..row
        }));
    }
    Ok(rows)
}

fn option_rows(d: &PartDocument, f: &Feature) -> Result<Vec<OptionRow>> {
    let before = &d.features()[..d.index(&f.id)?];
    let info = f.info();
    let body = d.context_before(&f.id)?.body;
    // 面・エッジの一覧は、画面で選び直せるように、直前の形での今の名前にする
    let value = |key: &str, kind: OptionKind| {
        let value = f.option(key);
        let topo = match kind {
            OptionKind::Faces => Topo::Face,
            OptionKind::Edges => Topo::Edge,
            _ => return value,
        };
        let names: Option<Vec<String>> = serde_json::from_value(value.clone()).ok();
        match (&body, names) {
            (Some(body), Some(names)) => json!(body.names.current(topo, &names)),
            _ => value,
        }
    };
    let row = |&(key, kind): &(&'static str, OptionKind)| {
        let own = info.option_labels.iter().find(|(k, _)| *k == key);
        let choices = match kind {
            OptionKind::Choice(choices) => Some(
                choices
                    .iter()
                    .map(|&(v, name)| [v, name].map(String::from))
                    .collect(),
            ),
            // ツリーで、このフィーチャーより前のスケッチから選ぶ
            OptionKind::Sketch => {
                let sketches = before.iter().filter(|x| x.sketch().is_some());
                Some(sketches.map(|x| [x.id.clone(), x.name.clone()]).collect())
            }
            OptionKind::Sketches => {
                let sketches = before.iter().filter(|x| x.sketch().is_some());
                Some(sketches.map(|x| [x.id.clone(), x.name.clone()]).collect())
            }
            _ => None,
        };
        OptionRow {
            key,
            label: own.map_or_else(|| option_label(key), |(_, label)| label),
            value: value(key, kind),
            kind: kind.name(),
            choices,
        }
    };
    Ok(info.options.iter().map(row).collect())
}

impl Api {
    /// フィーチャーを作る。編集中のスケッチは終了する。
    pub(super) fn feature_add(&mut self, p: NewFeature) -> Result<Reply<'_>> {
        self.close_session(&p.doc)?;
        let d = self.ws.part_mut(&p.doc)?;
        let feature = p.make(d)?;
        let label = match &feature.kind {
            Kind::Extrude(f) if f.op == Op::Cut => "カット",
            Kind::Hole(_) => "穴",
            _ => feature.info().label,
        };
        let id = d.transaction(&format!("{label}を作成"), |d| Ok(d.add(feature)))?;
        Ok(self.state(&p.doc)?.created(vec![id]))
    }

    // ------------------------------------------------------------ 寸法・設定
    pub(super) fn feature_params(&mut self, p: Item) -> Result<Params<'_>> {
        let d = self.ws.part(&p.doc)?;
        let f = d.get(&p.id)?;
        let status = d.status.get(&f.id);
        let options = option_rows(d, f)?;
        Ok(Params {
            id: &f.id,
            name: &f.name,
            kind: f.type_name(),
            type_label: f.info().label,
            suppressed: f.suppressed,
            params: dim_rows(f),
            options: options.iter().map(|o| (o.key, o.value.clone())).collect(),
            option_meta: options,
            state: status.map(|s| s.state),
            message: status.and_then(|s| s.message.as_deref()),
        })
    }

    /// 3D に出す寸法（D88）: フィーチャー自身の寸法と、使っているスケッチの寸法。
    pub(super) fn feature_dims(&mut self, p: Item) -> Result<Dims<'_>> {
        let d = self.ws.part(&p.doc)?;
        let f = d.get(&p.id)?;
        let is_sketch = f.sketch().is_some();
        let mut dims = if is_sketch { vec![] } else { placed_dims(d, f)? };
        // 傾けていない角度は、3D には出さない（右のパネルにはある）
        let is_tilt = |key: &str| key == "draft" || (key == "angle" && matches!(f.kind, Kind::Frame(_)));
        let mut used: BTreeSet<&str> = if is_sketch {
            [f.id.as_str()].into()
        } else {
            f.deps()
        };
        for base in solid_under(d, f)? {
            let owner = Some(base.id.clone());
            dims.extend(placed_dims(d, base)?.into_iter().map(|row| DimRow {
                owner: owner.clone(),
                ..row
            }));
            used.extend(base.deps());
        }
        dims.retain(|dim| !is_tilt(&dim.key) || dim.value != 0.0 || dim.expr.is_some());
        dims.extend(wire_dims(d, f)?);
        let sketch = |s: &'_ std::sync::Arc<Feature>| -> Option<Axes> {
            let result = d.results.get(&s.id).filter(|_| used.contains(s.id.as_str()))?;
            Some((&result.sketch()?.profile.plane).into())
        };
        let shown = d.features().iter().filter_map(|s| {
            let (plane, own) = (sketch(s)?, &s.sketch()?.sketch);
            let constraints = own.constraints.iter().filter(|(_, c)| c.value.is_some());
            Some(DimSketch {
                id: &s.id,
                name: &s.name,
                plane,
                entities: entity_rows(own, true),
                constraints: constraints.map(ConstraintRow::from).collect(),
            })
        });
        Ok(Dims {
            id: &f.id,
            name: &f.name,
            dims,
            sketches: shown.collect(),
        })
    }

    /// 寸法を、数か式で変える。
    pub(super) fn feature_edit(&mut self, p: EditDim) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(&p.doc)?;
        let name = d.get(&p.id)?.name.clone();
        if p.value.is_none() && p.expr.is_none() {
            fail!("value か expr を指定してください");
        }
        let expr = p.expr.as_deref().map(str::trim).filter(|e| !e.is_empty());
        if let Some(expr) = expr {
            references(expr)?; // 読めない式だけ先に断る（知らない名前は、再生成のときにエラー表示になる）
        }
        let expr = expr.filter(|_| p.value.is_none()).map(String::from);
        let key = p.key.as_str();
        d.transaction(&format!("{name} の {key} を変更"), |d| {
            let f = d.edit(&p.id)?;
            let is_sketch = f.sketch().is_some();
            let Some(dim) = f.dim_mut(key) else {
                fail!(
                    "{} {key} がありません",
                    if is_sketch { "寸法" } else { "パラメータ" }
                );
            };
            if let Some(value) = p.value {
                *dim = value;
                f.dim_edited(key);
            }
            match f.sketch_mut() {
                Some(s) => s.sketch.constraints[key].expr = expr,
                None => match expr {
                    Some(expr) => drop(f.exprs.insert(key.into(), expr)),
                    None => drop(f.exprs.shift_remove(key)),
                },
            }
            Ok(())
        })?;
        self.state(&p.doc)
    }

    /// 数値以外の設定（`Info::options`）を変える。参照は `{"plane"|"face"|"feature"|"axis"|"edge": 名前}`。
    pub(super) fn feature_set(&mut self, p: SetOption) -> Result<Reply<'_>> {
        let editing = self.sessions.contains_key(&p.doc);
        let d = self.ws.part_mut(&p.doc)?;
        let f = d.get(&p.id)?;
        let (name, key) = (f.name.clone(), p.key.as_str());
        let Some(kind) = f.info().option(key) else {
            fail!("{name} に設定 {key} はありません");
        };
        let value = checked_option(d, &p.id, key, kind, p.value)?;
        if !editing && !p.keep_view.unwrap_or(false) {
            d.view_rollback = None; // 参照を選ぶための一時的な巻き戻し（view.rollback）を外す
        }
        d.transaction(&format!("{name} の設定を変更"), |d| {
            d.edit(&p.id)?.set_option(key, value)
        })?;
        self.state(&p.doc)
    }

    /// 表示だけを、フィーチャー `id` の直前まで巻き戻す（省くと元に戻す）。保存・元に戻す操作の対象外。
    /// 既にあるフィーチャーの参照（面・エッジ）を選び直すとき、そのフィーチャーから見える形で選べるようにする
    /// （後のフィーチャーが面を分けると名前が変わるため。一般的な 3D CAD のフィーチャー編集と同じ見せ方）。
    pub(super) fn view_rollback(&mut self, p: RollView) -> Result<Reply<'_>> {
        if self.sessions.contains_key(&p.doc) {
            fail!("スケッチの編集中は使えません");
        }
        let d = self.ws.part_mut(&p.doc)?;
        d.view_rollback = match &p.id {
            Some(id) => Some(d.index(id)?),
            None => None,
        };
        d.regenerate();
        self.state(&p.doc)
    }

    // ------------------------------------------------------------ ツリー
    /// フィーチャーを `index` の位置へ移す。依存が逆転したものは、エラー表示になる。
    pub(super) fn feature_move(&mut self, p: Move) -> Result<Reply<'_>> {
        let label = format!("{} を移動", self.ws.part(&p.doc)?.get(&p.id)?.name);
        self.close_session(&p.doc)?;
        let d = self.ws.part_mut(&p.doc)?;
        d.transaction(&label, |d| d.move_to(&p.id, p.index))?;
        self.state(&p.doc)
    }

    /// いくつかのフィーチャーを、並びを保ったまま `before` の前へまとめて移す（ツリーのドラッグ）。
    pub(super) fn feature_reorder(&mut self, p: Reorder) -> Result<Reply<'_>> {
        let Some(last) = p.ids.last() else {
            fail!("移すフィーチャーを指定してください");
        };
        let label = format!("{} を移動", self.ws.part(&p.doc)?.get(last)?.name);
        self.close_session(&p.doc)?;
        let d = self.ws.part_mut(&p.doc)?;
        d.transaction(&label, |d| d.move_before(&p.ids, p.before.as_deref()))?;
        self.state(&p.doc)
    }

    pub(super) fn feature_delete(&mut self, p: Item) -> Result<Reply<'_>> {
        let label = format!("{} を削除", self.ws.part(&p.doc)?.get(&p.id)?.name);
        if self.sessions.get(&p.doc).is_some_and(|s| s.feature == p.id) {
            self.close_session(&p.doc)?;
        }
        let d = self.ws.part_mut(&p.doc)?;
        d.transaction(&label, |d| d.delete(&p.id))?;
        self.state(&p.doc)
    }

    pub(super) fn feature_suppress(&mut self, p: Suppress) -> Result<Reply<'_>> {
        let suppressed = p.value.unwrap_or(true);
        let d = self.ws.part_mut(&p.doc)?;
        let what = if suppressed { "抑制" } else { "抑制解除" };
        let label = format!("{} を{what}", d.get(&p.id)?.name);
        d.transaction(&label, |d| {
            d.edit(&p.id)?.suppressed = suppressed;
            Ok(())
        })?;
        self.state(&p.doc)
    }

    pub(super) fn feature_rename(&mut self, p: Rename) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(&p.doc)?;
        let label = format!("{} の名前を変更", d.get(&p.id)?.name);
        let name = p.name.trim();
        if name.is_empty() {
            fail!("名前が空です");
        }
        d.transaction(&label, |d| {
            d.edit(&p.id)?.name = name.into();
            Ok(())
        })?;
        self.state_with(&p.doc, false)
    }

    pub(super) fn rollback_set(&mut self, p: SetRollback) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(&p.doc)?;
        let count = d.features().len();
        if p.index.is_some_and(|i| i > count) {
            fail!("ロールバック位置が範囲外です");
        }
        d.transaction("ロールバック", |d| {
            d.definition.rollback = p.index.filter(|&i| i < count);
            Ok(())
        })?;
        self.state(&p.doc)
    }

    // ------------------------------------------------------------ 外観
    /// 外観（色と仕上げ。D69・D174）。優先は 面 > フィーチャー > パート。
    pub(super) fn appearance_set(&mut self, p: SetColor) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(&p.doc)?;
        let color = normalized_paint(&p.color)?;
        let faces: Vec<String> = p.faces.into_iter().flatten().chain(p.face).collect();
        let features: Vec<String> = p.features.into_iter().flatten().chain(p.feature).collect();
        features.iter().try_for_each(|id| d.index(id).map(|_| ()))?;
        let what = match (faces.is_empty(), features.is_empty()) {
            (false, _) => "面",
            (true, false) => "フィーチャー",
            (true, true) => "パート",
        };
        let done = if color.is_some() { "変更" } else { "解除" };
        d.transaction(&format!("{what}の外観を{done}"), |d| {
            let look = &mut d.definition.appearance;
            let (table, names) = match (faces.is_empty(), features.is_empty()) {
                (false, _) => (&mut look.faces, faces),
                (true, false) => (&mut look.features, features),
                (true, true) => {
                    look.part = color;
                    return Ok(());
                }
            };
            for name in names {
                match &color {
                    Some(color) => drop(table.insert(name, color.clone())),
                    None => drop(table.shift_remove(&name)),
                }
            }
            Ok(())
        })?;
        self.state(&p.doc)
    }
}

/// 設定の値を確かめる。
fn checked_option(d: &PartDocument, id: &str, key: &str, kind: OptionKind, value: Value) -> Result<Value> {
    let names = |what: &str| -> Result<Vec<String>> {
        serde_json::from_value(value.clone())
            .map_err(|_| Error(format!("{what}の名前の一覧を渡してください")))
    };
    Ok(match kind {
        OptionKind::Choice(choices) if !choices.iter().any(|(v, _)| value == *v) => {
            fail!("{key} に使えない値です: {value}")
        }
        OptionKind::Seeds => json!(seeds_of(d, &names("フィーチャー")?, Some(id))?),
        OptionKind::Sketches => {
            json!(sections_of(&d.features()[..d.index(id)?], &names("スケッチ")?)?)
        }
        OptionKind::Faces => json!(unique(&names("面")?)),
        OptionKind::Edges => json!(unique(&names("エッジ")?)),
        OptionKind::Sketch => {
            let mut before = d.features()[..d.index(id)?].iter();
            if !before.any(|x| x.sketch().is_some() && value == *x.id) {
                fail!("ツリーでこのフィーチャーより前のスケッチを選んでください");
            }
            value
        }
        OptionKind::Plane => json!(reference::<PlaneRef>(&value, PLANE_KEYS)?),
        OptionKind::Dir => json!(reference::<DirRef>(&value, DIR_KEYS)?),
        OptionKind::DirOptional if !value.is_null() => json!(reference::<DirRef>(&value, DIR_KEYS)?),
        OptionKind::Axis => json!(reference::<DirRef>(&value, AXIS_KEYS)?),
        OptionKind::Choice(_) | OptionKind::Bool | OptionKind::DirOptional => value,
    })
}
