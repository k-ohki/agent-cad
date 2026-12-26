//! スケッチの編集。
//!
//! - `sketch.new` / `sketch.begin` で始める。CAD データごとに 1 つ。編集中は、表示用の一時的なロールバック（`view_rollback`）で
//!   スケッチの直後までに戻し、モデルは「スケッチを作ったときの形」で見せる（一般的な 3D CAD と同じ）
//! - 編集は 1 回 = 元に戻す 1 回分。ただしドラッグは途中を記録せず、最後（`final`）に 1 つの操作として記録する
//! - `sketch.end` で一時的なロールバックを外して、全体を再生成する

use std::borrow::Cow;
use std::collections::HashMap;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::features::{reference, PLANE_KEYS};
use super::state::{entity_rows, Axes, Reply};
use super::{one_of, Api, Doc, Item};
use crate::curves2::{distance, Curve, P2};
use crate::drawing::document as drawing;
use crate::drawing::draft::{DimText, DraftDim, DraftLook, Hatch};
use crate::drawing::Drawing;
use crate::error::{fail, Error, Result};
use crate::expr;
use crate::geom::{OtherEnd, Plane, STANDARD_PLANES};
use crate::history::Undoable;
use crate::lettering::{families, letter};
use crate::part::document::Definition;
use crate::part::features::{external_geometry, projected_edge, ExternalRef, SketchFeature};
use crate::part::{Context, Feature, PartDocument};
use crate::sketch::{
    corner_lines, drawing as draw_tool, Align, Constraint, DrawOptions, Entity, Lettering, LineStyle,
    PatternKind, PointRef, Sketch, Solved,
};

/// 画面で原点をクリックしたときの参照。原点の固定点に置き換える。
const ORIGIN: &str = "ORIGIN";

/// 編集中のスケッチ。
pub(super) struct Session {
    pub feature: String,
}

/// ドラッグの途中（CAD データごとに 1 つ）。
pub(super) struct Drag {
    before: Before,
    /// 始めたときの点の座標（線の平行移動に使う）。
    points: HashMap<String, P2>,
}

/// ドラッグの前の定義。
enum Before {
    Part(Box<Definition>),
    Drawing(Box<drawing::Definition>),
}

/// 図面の作図の、画面での ID（パートのスケッチのフィーチャー ID に当たる）。
const DRAFT: &str = "draft";

// ---------------------------------------------------------------- 返事

#[derive(Serialize)]
pub(super) struct EntityRow<'a> {
    pub id: &'a str,
    #[serde(flatten)]
    pub entity: Cow<'a, Entity>,
    /// 線の種類（図面の作図だけ。外形線は省く）。
    #[serde(skip_serializing_if = "Option::is_none")]
    style: Option<LineStyle>,
    /// 点だけでは形の決まらない要素（スプライン・楕円・文字）の曲線: 線 = 2 点、曲線 = ベジェの制御点。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    paths: Vec<Vec<P2>>,
}

impl<'a> EntityRow<'a> {
    pub fn of(sketch: &Sketch, id: &'a str, entity: &'a Entity, shapes: bool) -> EntityRow<'a> {
        let mut entity = Cow::Borrowed(entity);
        if matches!(*entity, Entity::Text { .. }) {
            // 輪郭は paths で渡す
            if let Entity::Text { lettering, .. } = entity.to_mut() {
                lettering.outline.clear();
            }
        }
        let shown = shapes && entity.is_free();
        let path = |c: Curve| match c {
            Curve::Spline(points) => points.to_vec(),
            line => vec![line.start(), line.end()],
        };
        let curves = if shown { sketch.curves(id) } else { vec![] };
        EntityRow {
            id,
            entity,
            style: sketch.styles.get(id).copied(),
            paths: curves.into_iter().map(path).collect(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct ConstraintRow<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    refs: &'a [String],
    value: Option<f64>,
    expr: Option<&'a str>,
    label: Option<P2>,
    source: Option<&'a str>,
    /// 参照寸法か。
    driven: bool,
    /// 図面の作図: 紙に出る見た目（用紙の mm）と、値の前後の文字。
    #[serde(skip_serializing_if = "Option::is_none")]
    look: Option<DraftDim>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mark: Option<&'a DimText>,
}

impl<'a> From<(&'a String, &'a Constraint)> for ConstraintRow<'a> {
    fn from((id, c): (&'a String, &'a Constraint)) -> Self {
        ConstraintRow {
            id,
            kind: &c.kind,
            refs: &c.refs,
            value: c.value,
            expr: c.expr.as_deref(),
            label: c.label,
            source: c.source.as_deref(),
            driven: c.driven,
            look: None,
            mark: None,
        }
    }
}

/// `doc.state` に載せる、編集中のスケッチの状態。
#[derive(Serialize)]
pub(super) struct SketchState<'a> {
    id: &'a str,
    name: &'a str,
    plane: Option<Axes>,
    plane_error: Option<String>,
    entities: Vec<EntityRow<'a>>,
    constraints: Vec<ConstraintRow<'a>>,
    solve: Solved,
    /// 閉じた輪の数。
    profiles: usize,
    /// ハッチング（図面の作図だけ。線は作図の座標）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hatches: Vec<HatchRow>,
}

#[derive(Serialize)]
struct HatchRow {
    id: String,
    angle: f64,
    pitch: f64,
    segs: Vec<[f64; 4]>,
}

impl<'a> SketchState<'a> {
    pub fn of(d: &'a PartDocument, id: &str, solve: Solved) -> Result<SketchState<'a>> {
        let f = d.get(id)?;
        let own = sketch_feature(f)?;
        let (plane, plane_error) = match d.context().plane(&own.plane) {
            Ok(plane) => (Some((&plane).into()), None),
            Err(e) => (None, Some(e.0)),
        };
        Ok(SketchState {
            id: &f.id,
            name: &f.name,
            plane,
            plane_error,
            entities: entity_rows(&own.sketch, true),
            constraints: own.sketch.constraints.iter().map(ConstraintRow::from).collect(),
            solve,
            profiles: own.sketch.profiles().len(),
            hatches: vec![],
        })
    }

    /// 図面の用紙に描いた線。`look` は、描いたもの。
    pub fn of_drawing(d: &'a Drawing, look: &DraftLook, solve: Solved) -> SketchState<'a> {
        let draft = &d.definition.draft;
        let mut looks: HashMap<&str, &DraftDim> = look.dims.iter().map(|d| (d.id.as_str(), d)).collect();
        let row = |(id, c): (&'a String, &'a Constraint)| ConstraintRow {
            look: looks.remove(id.as_str()).cloned(),
            mark: draft.texts.get(id),
            ..ConstraintRow::from((id, c))
        };
        let [x, y] = look.origin;
        let flat = |[a, b, c, d]: [f64; 4]| [a - x, b - y, c - x, d - y].map(|v| v / look.k);
        SketchState {
            id: DRAFT,
            name: "作図",
            plane: Some((&STANDARD_PLANES[0].1).into()),
            plane_error: None,
            entities: entity_rows(&draft.sketch, true),
            constraints: draft.sketch.constraints.iter().map(row).collect(),
            solve,
            profiles: 0,
            hatches: look
                .hatches
                .iter()
                .map(|h| HatchRow {
                    id: h.id.clone(),
                    angle: h.angle,
                    pitch: h.pitch,
                    segs: h.segs.iter().map(|&s| flat(s)).collect(),
                })
                .collect(),
        }
    }
}

/// ドラッグの途中の返事: 形だけ。
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Dragged<'a> {
    Moving { entities: Vec<EntityRow<'a>> },
    Done(Box<Reply<'a>>),
}

// ---------------------------------------------------------------- 引数

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct New {
    doc: String,
    plane: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Visible {
    doc: String,
    feature: String,
    /// `null` で自動に戻す。
    #[serde(default)]
    visible: Option<bool>,
}

/// 作図のクリック 1 回。
#[derive(Deserialize)]
#[serde(untagged)]
enum Click {
    At(P2),
    /// 既にある点（共有する）か、原点
    Point(String),
    /// 線・円の上 / 線の中点 / ほかのスケッチ・モデルの要素
    Snap(Snap),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snap {
    on: Option<String>,
    mid: Option<String>,
    ext: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
}

impl Snap {
    fn at(&self) -> Option<P2> {
        Some([self.x?, self.y?])
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Add {
    doc: String,
    kind: String,
    points: Vec<Click>,
    radius: Option<f64>,
    construction: Option<bool>,
    sides: Option<usize>,
    relations: Option<Vec<(String, String)>>,
    closed: Option<bool>,
    /// 作った要素に付ける寸法（作図中に打った値）。線 = [長さ]、円 = [直径]、矩形 = [横, 縦]。
    dims: Option<Vec<f64>>,
    /// 図面の作図の、線の種類。
    style: Option<LineStyle>,
    // 文字（kind が text のとき）
    text: Option<String>,
    font: Option<String>,
    height: Option<f64>,
    angle: Option<f64>,
    align: Option<String>,
}

/// 文字の中身と見た目。省いたものは、変えないか既定の値。
struct TextStyle {
    text: Option<String>,
    font: Option<String>,
    height: Option<f64>,
    angle: Option<f64>,
    align: Option<String>,
}

impl TextStyle {
    fn lettering(self, now: Option<&Lettering>) -> Result<Lettering> {
        let align = match self.align {
            Some(name) => one_of("そろえ方（left / center / right）", &name)?,
            None => now.map_or(Align::Left, |n| n.align),
        };
        let text = self
            .text
            .or_else(|| now.map(|n| n.text.clone()))
            .unwrap_or_default();
        let font = self
            .font
            .or_else(|| now.map(|n| n.font.clone()))
            .unwrap_or_default();
        let height = self.height.or(now.map(|n| n.height)).unwrap_or(10.0);
        let angle = self.angle.or(now.map(|n| n.angle)).unwrap_or(0.0);
        // 輪郭に関わらない変更なら、フォントを読み直さない（そのフォントの無い PC でも大きさを変えられる）
        if let Some(now) = now.filter(|n| (&n.text, &n.font, n.align) == (&text, &font, align)) {
            if !(height.is_finite() && height > 0.0 && angle.is_finite()) {
                fail!("文字の高さは正の値にしてください");
            }
            let outline = now.outline.clone();
            return Ok(Lettering {
                text,
                font,
                height,
                angle,
                align,
                outline,
            });
        }
        letter(&text, &font, height, angle, align)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditText {
    doc: String,
    id: String,
    text: Option<String>,
    font: Option<String>,
    height: Option<f64>,
    angle: Option<f64>,
    align: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Constrain {
    doc: String,
    #[serde(rename = "type")]
    kind: String,
    refs: Vec<String>,
    value: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Dimension {
    doc: String,
    refs: Vec<String>,
    value: Option<f64>,
    #[serde(rename = "type")]
    kind: Option<String>,
    /// 寸法の文字の位置（既定の位置からのずれ、スケッチの座標）。
    label: Option<P2>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MoveLabel {
    doc: String,
    id: String,
    label: Option<P2>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DragTo {
    doc: String,
    x: f64,
    y: f64,
    point: Option<String>,
    entity: Option<String>,
    /// 線をつかんだ位置。
    grab: Option<P2>,
    r#final: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Items {
    doc: String,
    ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Construction {
    doc: String,
    ids: Vec<String>,
    /// 省くと切り替える。
    value: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetStyle {
    doc: String,
    ids: Vec<String>,
    style: LineStyle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetValue {
    doc: String,
    id: String,
    value: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetHatch {
    doc: String,
    /// 変えるハッチング。省くと、(x, y) を囲む領域に新しく付ける。
    id: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    angle: Option<f64>,
    pitch: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ItemAt {
    doc: String,
    id: String,
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mirror {
    doc: String,
    ids: Vec<String>,
    axis: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Center {
    At(P2),
    Point(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pattern {
    doc: String,
    ids: Vec<String>,
    /// linear（spacing・angle）/ circular（center・total）
    kind: String,
    count: f64,
    spacing: Option<f64>,
    angle: Option<f64>,
    /// 省くと原点。
    center: Option<Center>,
    total: Option<f64>,
}

/// 角: 線 2 本か、角の点。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fillet {
    doc: String,
    radius: f64,
    l1: Option<String>,
    l2: Option<String>,
    point: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Chamfer {
    doc: String,
    distance: f64,
    /// 省くと等距離。
    distance2: Option<f64>,
    l1: Option<String>,
    l2: Option<String>,
    point: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Offset {
    doc: String,
    ids: Vec<String>,
    distance: f64,
    // オフセットする側の点
    x: Option<f64>,
    y: Option<f64>,
    reverse: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Convert {
    doc: String,
    edges: Vec<String>,
    construction: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Refer {
    doc: String,
    source: String,
    x: Option<f64>,
    y: Option<f64>,
}

// ---------------------------------------------------------------- 計算

fn sketch_feature(f: &Feature) -> Result<&SketchFeature> {
    match f.sketch() {
        Some(s) => Ok(s),
        None => fail!("{} はスケッチではありません", f.id),
    }
}

fn with_origin(sk: &mut Sketch, refs: Vec<String>) -> Vec<String> {
    let real = |r: String| if r == ORIGIN { sk.origin() } else { r };
    refs.into_iter().map(real).collect()
}

fn corner(
    sk: &Sketch,
    point: Option<String>,
    l1: Option<String>,
    l2: Option<String>,
) -> Result<(String, String)> {
    match (point, l1, l2) {
        (Some(point), ..) => corner_lines(sk, &point),
        (None, Some(a), Some(b)) => Ok((a, b)),
        _ => fail!("線 2 本か角の点を選んでください"),
    }
}

/// 図面の作図には、スケッチの外（ほかのスケッチ・モデル）が無い。
fn part_only(d: Option<&PartDocument>) -> Result<&PartDocument> {
    match d {
        Some(d) => Ok(d),
        None => fail!("図面の作図では使えません"),
    }
}

/// 編集中のスケッチから、外（ほかのスケッチ・モデル）を見るもの。
struct Outside<'a> {
    d: &'a PartDocument,
    /// 編集中のスケッチのツリーでの位置
    index: usize,
    ctx: Context<'a>,
    plane: Plane,
}

impl<'a> Outside<'a> {
    fn of(d: &'a PartDocument, feature: &str) -> Result<Outside<'a>> {
        let ctx = d.context();
        Ok(Outside {
            plane: ctx.plane(&sketch_feature(d.get(feature)?)?.plane)?,
            index: d.index(feature)?,
            ctx,
            d,
        })
    }

    /// 参照先のスケッチの要素。モデルのエッジ・見つからないものは `None`。
    fn entity(&self, r: &ExternalRef) -> Option<&'a Entity> {
        self.d.get(r.sketch?).ok()?.sketch()?.sketch.entities.get(r.name)
    }

    /// 外部参照の点を作る: ほかのスケッチ・モデルの点（端点・中点・中心）に一致する点か、線の上の点（D52・D54）。
    /// 座標は、参照先の今の位置から計算する。
    fn point(&self, sk: &mut Sketch, source: &str, near: Option<P2>) -> Result<String> {
        let r = ExternalRef::parse(source);
        if let Some(sketch) = r.sketch {
            if self.d.index(sketch).ok().is_none_or(|i| i >= self.index) {
                fail!("参照できるのは、ツリーで今のスケッチより前にあるスケッチだけです");
            }
        }
        let kind = r.constraint(self.entity(&r));
        let known = near.map(|p| (p, OtherEnd(None)));
        let (g, other) = external_geometry(&self.ctx, source, &self.plane, kind, known)?;
        let at = match *g.as_slice() {
            [ax, ay, bx, by] => {
                // 線の上: 渡された位置を、線に下ろした点
                let (dx, dy) = (bx - ax, by - ay);
                let t = near.map_or(0.5, |[x, y]| {
                    ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)
                });
                [ax + t * dx, ay + t * dy]
            }
            _ => {
                let at = [g[0], g[1]];
                let same = |c: &&Constraint| {
                    let there = matches!(c.data.as_deref(), Some(&[x, y, ..]) if distance([x, y], at) < 1e-9);
                    c.kind == kind && c.source.as_deref() == Some(source) && there
                };
                if let Some(c) = sk.constraints.values().find(same) {
                    return Ok(c.refs[0].clone()); // 同じ参照の点を使い回す
                }
                at
            }
        };
        let point = sk.point(at);
        let id = sk.constrain(kind, &[&point], None)?;
        let c = &mut sk.constraints[&id];
        (c.source, c.data, c.other) = (Some(source.into()), Some(g), other);
        Ok(point)
    }

    /// 作図中のスナップ先に合わせた点。`keep` なら点を作って相手に拘束し、そうでなければ座標だけを返す。
    fn snapped(
        d: Option<&PartDocument>,
        id: &str,
        sk: &mut Sketch,
        snap: &Snap,
        keep: bool,
    ) -> Result<PointRef> {
        if let Some(source) = &snap.ext {
            return Ok(PointRef::Id(Outside::of(part_only(d)?, id)?.point(
                sk,
                source,
                snap.at(),
            )?));
        }
        let (target, at, relation) = match (&snap.mid, &snap.on) {
            (Some(line), _) => {
                if !sk.entities.get(line).is_some_and(Entity::is_line) {
                    fail!("線 {line} がありません");
                }
                (line, sk.curve(line).point_at(0.5), "midpoint")
            }
            (None, Some(curve)) => {
                let relation = match sk.entities.get(curve) {
                    Some(e) if e.is_line() => "point_on_line",
                    Some(e) if e.is_round() => "point_on_circle",
                    _ => fail!("線・円 {curve} がありません"),
                };
                match snap.at() {
                    Some(at) => (curve, at, relation),
                    None => fail!("{curve} の上の位置（x・y）を指定してください"),
                }
            }
            (None, None) => fail!("スナップの相手（on / mid / ext）を指定してください"),
        };
        if !keep {
            return Ok(PointRef::At(at));
        }
        let point = sk.point(at);
        sk.constrain(relation, &[&point, target], None)?;
        Ok(PointRef::Id(point))
    }

    /// 寸法の相手にする、スケッチの外の要素（同じ参照があれば使い回す）。
    fn dimension_target(&self, sk: &mut Sketch, source: &str, near: Option<P2>) -> Result<String> {
        let r = ExternalRef::parse(source);
        let (sketch, target) = match (r.sketch, self.entity(&r)) {
            (Some(_), None) => fail!("{source} がありません"),
            (Some(sketch), Some(target)) if r.at.is_empty() && !target.is_point() => (sketch, target),
            _ => return self.point(sk, source, near),
        };
        if target.is_free() {
            fail!("スプライン・楕円・文字には、点を選んで寸法を付けてください");
        }
        if let Some(center) = target.center() {
            return self.point(sk, &format!("{sketch}:{center}"), None);
        }
        let ends = target.ends().unwrap_or_default();
        let a = self.point(sk, &format!("{sketch}:{}", ends[0]), None)?;
        let b = self.point(sk, &format!("{sketch}:{}", ends[1]), None)?;
        let same = |e: &Entity| e.is_line() && e.has_end(&a) && e.has_end(&b);
        let found = sk
            .entities
            .iter()
            .find(|(_, e)| same(e))
            .map(|(id, _)| id.clone());
        Ok(found.unwrap_or_else(|| sk.line(&a, &b, true)))
    }
}

/// 消えた寸法を式で参照していた寸法（オフセットの子など）は、今の値のまま式を外す。
fn drop_dead_exprs(sk: &mut Sketch, feature: &str) {
    let alive: Vec<String> = sk
        .constraints
        .keys()
        .map(|id| format!("{feature}.{id}"))
        .collect();
    let own = format!("{feature}.");
    for c in sk.constraints.values_mut() {
        let names = c.expr.as_deref().and_then(|e| expr::references(e).ok());
        let mut names = names.into_iter().flatten();
        if names.any(|n| n.starts_with(&own) && !alive.contains(&n)) {
            c.expr = None;
        }
    }
}

impl Api {
    // ------------------------------------------------------------ 始める・終える
    fn open_session(&mut self, doc: &str, feature: &str) -> Result<()> {
        let d = self.ws.part_mut(doc)?;
        d.view_rollback = Some(d.index(feature)? + 1);
        d.regenerate();
        let session = Session {
            feature: feature.into(),
        };
        self.drags.remove(doc);
        self.sessions.insert(doc.into(), session);
        Ok(())
    }

    /// 編集を終える。編集していなければ何もしない。
    pub(super) fn close_session(&mut self, doc: &str) -> Result<()> {
        self.drags.remove(doc);
        if self.sessions.remove(doc).is_some() {
            let d = self.ws.part_mut(doc)?;
            d.view_rollback = None;
            d.regenerate();
        }
        Ok(())
    }

    /// 編集中のスケッチの ID と診断。元に戻す操作などでスケッチが消えていれば、編集を終える。
    pub(super) fn refresh_session(&mut self, doc: &str) -> Result<Option<(String, Solved)>> {
        let Some(Session { feature, .. }) = self.sessions.get(doc) else {
            return Ok(None);
        };
        let feature = feature.clone();
        let d = self.ws.part_mut(doc)?;
        let Ok(index) = d.index(&feature) else {
            self.close_session(doc)?;
            return Ok(None);
        };
        if d.view_rollback != Some(index + 1) {
            // 元に戻す操作などで位置が変わった
            d.view_rollback = Some(index + 1);
            d.regenerate();
        }
        let solved = d.results.get(&feature).and_then(|r| r.sketch());
        let solved = match solved {
            Some(data) => data.solve.clone(),
            None => {
                // 平面が無いなどで再生成できなくても、描いたものは解いて見せる
                let mut sketch = sketch_feature(d.get(&feature)?)?.sketch.clone();
                let solved = sketch.solve()?;
                if let Some(own) = d.edit(&feature)?.sketch_mut() {
                    own.sketch = sketch;
                }
                solved
            }
        };
        Ok(Some((feature, solved)))
    }

    /// 編集中のパートと、スケッチの ID。
    fn session(&mut self, doc: &str) -> Result<(&mut PartDocument, String)> {
        let Some(session) = self.sessions.get(doc) else {
            fail!("スケッチを編集していません");
        };
        let feature = session.feature.clone();
        if self.ws.part(doc)?.index(&feature).is_err() {
            self.close_session(doc)?;
            fail!("編集中のスケッチがなくなりました");
        }
        Ok((self.ws.part_mut(doc)?, feature))
    }

    /// 平面（`{"plane": "Front"}`・`{"face": 面}`・`{"feature": 参照平面}`）に新しいスケッチを作り、編集を始める。
    pub(super) fn sketch_new(&mut self, p: New) -> Result<Reply<'_>> {
        if self.sessions.contains_key(&p.doc) {
            fail!("先に今のスケッチを終了してください");
        }
        let plane = reference(&p.plane, PLANE_KEYS)?;
        let d = self.ws.part_mut(&p.doc)?;
        d.context().plane(&plane)?; // 使える平面か、先に確かめる
        let id = d.transaction("スケッチを作成", |d| {
            Ok(d.add(Feature::new(SketchFeature::on(plane))))
        })?;
        self.open_session(&p.doc, &id)?;
        self.state(&p.doc)
    }

    pub(super) fn sketch_begin(&mut self, p: Item) -> Result<Reply<'_>> {
        sketch_feature(self.ws.part(&p.doc)?.get(&p.id)?)?;
        self.close_session(&p.doc)?;
        self.open_session(&p.doc, &p.id)?;
        self.state(&p.doc)
    }

    pub(super) fn sketch_end(&mut self, p: Doc) -> Result<Reply<'_>> {
        self.close_session(&p.doc)?;
        self.state(&p.doc)
    }

    /// スケッチの 3D 表示を切り替える。
    pub(super) fn sketch_visible(&mut self, p: Visible) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(&p.doc)?;
        sketch_feature(d.get(&p.feature)?)?;
        let shown = p.visible.unwrap_or(false);
        let label = if shown {
            "スケッチを表示"
        } else {
            "スケッチを非表示"
        };
        d.transaction(label, |d| {
            if let Some(s) = d.edit(&p.feature)?.sketch_mut() {
                s.visible = p.visible;
            }
            Ok(())
        })?;
        self.state_with(&p.doc, false)
    }

    // ------------------------------------------------------------ 編集
    fn is_drawing(&self, doc: &str) -> Result<bool> {
        Ok(self.ws.kind(doc)? == "drawing")
    }

    /// 編集中のスケッチの ID（図面なら [`DRAFT`]）。
    fn editing(&mut self, doc: &str) -> Result<String> {
        if self.is_drawing(doc)? {
            return Ok(DRAFT.into());
        }
        Ok(self.session(doc)?.1)
    }

    /// スケッチを書き換えて 1 つの操作として記録する。`change` は、書き換える前のパートと、書き換えるスケッチを受け取り、
    /// 作ったものの ID を返す。
    fn change_sketch(
        &mut self,
        doc: &str,
        label: &str,
        change: impl FnOnce(Option<&PartDocument>, &mut Sketch) -> Result<Vec<String>>,
    ) -> Result<Reply<'_>> {
        self.drags.remove(doc);
        if self.is_drawing(doc)? {
            let created = self.ws.drawing(doc)?.transaction(label, |d| {
                let mut sketch = d.definition.draft.sketch.clone();
                let created = change(None, &mut sketch)?;
                d.set_draft(sketch)?;
                Ok(created)
            })?;
            return Ok(self.state(doc)?.created(created));
        }
        let (d, id) = self.session(doc)?;
        let created = d.transaction(label, |d| {
            let mut sketch = sketch_feature(d.get(&id)?)?.sketch.clone();
            let created = change(Some(d), &mut sketch)?;
            if let Some(own) = d.edit(&id)?.sketch_mut() {
                own.sketch = sketch;
            }
            Ok(created)
        })?;
        Ok(self.state(doc)?.created(created))
    }

    /// 要素を足す。種類と点の並びは `sketch::ops::draw`。線は、ちょうど水平・垂直ならその拘束を付ける（画面が吸い付けた結果）。
    pub(super) fn sketch_add(&mut self, p: Add) -> Result<Reply<'_>> {
        let Some(tool) = draw_tool(&p.kind) else {
            fail!("未知の要素: {}", p.kind);
        };
        let construction = p.construction.unwrap_or(false);
        let options = DrawOptions {
            radius: p.radius,
            construction,
            sides: p.sides.unwrap_or(6),
            closed: p.closed.unwrap_or(p.kind != "spline"),
            relations: p.relations.unwrap_or_default(),
            lettering: match p.kind.as_str() {
                "text" => Some(
                    TextStyle {
                        text: p.text,
                        font: p.font,
                        height: p.height,
                        angle: p.angle,
                        align: p.align,
                    }
                    .lettering(None)?,
                ),
                _ => None,
            },
        };
        let name = match (p.kind.as_str(), construction) {
            ("line", true) => "中心線",
            _ => tool.label(),
        };
        let id = self.editing(&p.doc)?;
        let is_drawing = self.is_drawing(&p.doc)?;
        if p.style.is_some() && !is_drawing {
            fail!("線の種類は、図面の作図だけで使えます");
        }
        self.change_sketch(&p.doc, &format!("{name}を追加"), |d, sk| {
            let has_origin = p
                .points
                .iter()
                .any(|c| matches!(c, Click::Point(id) if id == ORIGIN));
            let origin = if has_origin { sk.origin() } else { String::new() };
            let mut snapped = Vec::new();
            let mut points = Vec::with_capacity(p.points.len());
            for (i, click) in p.points.iter().enumerate() {
                points.push(match click {
                    Click::At(at) => PointRef::At(*at),
                    Click::Point(id) if id == ORIGIN => PointRef::Id(origin.clone()),
                    Click::Point(id) => PointRef::Id(id.clone()),
                    Click::Snap(snap) => {
                        let point = Outside::snapped(d, &id, sk, snap, tool.keeps_point(i))?;
                        if let PointRef::Id(id) = &point {
                            snapped.push(id.clone());
                        }
                        point
                    }
                });
            }
            let before = sk.entities.len();
            let made = sk.draw(&p.kind, &points, &options)?;
            if is_drawing && construction {
                // 矩形なども、全体を作図線にする
                let new = sk.entities.values_mut().skip(before).filter(|e| !e.is_point());
                new.for_each(|e| e.set_construction(true));
            }
            if let Some(style) = p.style {
                let new = sk
                    .entities
                    .iter()
                    .skip(before)
                    .filter(|(_, e)| !e.is_point() && !e.construction());
                for id in new.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
                    sk.set_style(&id, style);
                }
            }
            let dims = p.dims.unwrap_or_default();
            let most = match p.kind.as_str() {
                "line" | "circle" => 1,
                "rect" | "crect" => 2,
                _ => 0,
            };
            if dims.len() > most || dims.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
                fail!("寸法は正の値で、{name}には {most} 個まで付けられます");
            }
            for (id, value) in made.iter().zip(dims) {
                sk.dimension(std::slice::from_ref(id), Some(value), None)?;
            }
            Ok(if made.is_empty() { snapped } else { made })
        })
    }

    /// 文字の中身・書体・高さ・角度・そろえ方を変える。渡したものだけが変わる。
    pub(super) fn sketch_text(&mut self, p: EditText) -> Result<Reply<'_>> {
        let style = TextStyle {
            text: p.text,
            font: p.font,
            height: p.height,
            angle: p.angle,
            align: p.align,
        };
        self.change_sketch(&p.doc, "文字を変更", |_, sk| {
            match sk.entities.get_mut(&p.id) {
                Some(Entity::Text { lettering, .. }) => *lettering = style.lettering(Some(lettering))?,
                _ => fail!("文字 {} がありません", p.id),
            }
            Ok(vec![p.id])
        })
    }

    /// 文字に使える書体の名前。
    pub(super) fn sketch_fonts(&mut self, _: Nothing) -> Result<Vec<String>> {
        Ok(families())
    }

    /// 拘束を付ける。参照の順は問わない。一致・固定は、相手に合わせた種類にする。
    pub(super) fn sketch_constrain(&mut self, p: Constrain) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, &format!("拘束（{}）", p.kind), |_, sk| {
            let refs = with_origin(sk, p.refs);
            sk.relate(&p.kind, &refs, p.value)
        })
    }

    /// スマート寸法: 選んだ要素から、寸法の種類を決める。値を省くと今の値で作る。
    pub(super) fn sketch_dimension(&mut self, p: Dimension) -> Result<Reply<'_>> {
        let is_drawing = self.is_drawing(&p.doc)?;
        self.change_sketch(&p.doc, "寸法を追加", |_, sk| {
            let refs = with_origin(sk, p.refs);
            let id = sk.dimension(&refs, p.value, p.kind.as_deref())?;
            sk.constraints[&id].label = p.label;
            if is_drawing && p.value.is_none() {
                // 図面では、もう決まっている所にも寸法を書く: 形を決めない参照寸法にする
                let solved = sk.clone().solve()?;
                sk.constraints[&id].driven =
                    solved.redundant.contains(&id) || solved.conflicting.contains(&id);
            }
            Ok(vec![id])
        })
    }

    /// 寸法の値を変える（図面の作図用。パートのスケッチは `feature.edit`）。
    pub(super) fn sketch_dim_set(&mut self, p: SetValue) -> Result<Reply<'_>> {
        let value = match self.is_drawing(&p.doc)? {
            true => self
                .ws
                .drawing(&p.doc)?
                .definition
                .draft
                .typed_value(&p.id, p.value),
            false => p.value,
        };
        self.change_sketch(&p.doc, "寸法の値を変更", |_, sk| {
            let Some(c) = sk.constraints.get_mut(&p.id).filter(|c| c.value.is_some()) else {
                fail!("寸法 {} がありません", p.id);
            };
            if c.driven {
                fail!("参照寸法（ほかの寸法・拘束で決まっている）の値は変えられません");
            }
            if !value.is_finite() {
                fail!("寸法の値が不正です");
            }
            (c.value, c.expr) = (Some(value), None);
            let solved = sk.solve()?;
            if solved.status != "ok" {
                fail!("この値では形が成り立ちません");
            }
            Ok(vec![])
        })
    }

    /// 線の種類（図面の作図）。作図線だったものは、紙に出る線になる。
    pub(super) fn sketch_style(&mut self, p: SetStyle) -> Result<Reply<'_>> {
        if !self.is_drawing(&p.doc)? {
            fail!("線の種類は、図面の作図だけで使えます");
        }
        self.change_sketch(&p.doc, "線の種類を変更", |_, sk| {
            for id in &p.ids {
                if let Some(e) = sk.entities.get_mut(id).filter(|e| !e.is_point()) {
                    e.set_construction(false);
                    sk.set_style(id, p.style);
                }
            }
            Ok(vec![])
        })
    }

    /// 囲まれた領域のハッチング（図面の作図）。`id` を渡すと、向き・間隔を変える。
    pub(super) fn sketch_hatch(&mut self, p: SetHatch) -> Result<Reply<'_>> {
        if !self.is_drawing(&p.doc)? {
            fail!("ハッチングは、図面の作図だけで使えます");
        }
        let label = if p.id.is_some() {
            "ハッチングを変更"
        } else {
            "ハッチングを追加"
        };
        let made = self.ws.drawing(&p.doc)?.transaction(label, |d| {
            let found =
                p.id.as_ref()
                    .map(|id| d.definition.draft.hatches.get(id).copied());
            let mut hatch = match (found, p.x.zip(p.y)) {
                (Some(Some(hatch)), _) => hatch,
                (Some(None), _) => fail!("ハッチングがありません"),
                (None, Some((x, y))) => Hatch {
                    at: [x, y],
                    angle: 45.0,
                    pitch: 2.5,
                },
                (None, None) => fail!("塗る領域の中の点（x・y）を指定してください"),
            };
            hatch.angle = p.angle.unwrap_or(hatch.angle);
            hatch.pitch = p.pitch.unwrap_or(hatch.pitch);
            match &p.id {
                Some(id) => {
                    d.check_hatch(&hatch)?;
                    d.definition.draft.hatches.insert(id.clone(), hatch);
                    Ok(id.clone())
                }
                None => d.add_hatch(hatch),
            }
        })?;
        Ok(self.state(&p.doc)?.created(vec![made]))
    }

    /// 寸法の文字の位置を変える（`null` で既定の位置）。
    pub(super) fn sketch_dim_label(&mut self, p: MoveLabel) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "寸法を移動", |_, sk| {
            match sk.constraints.get_mut(&p.id).filter(|c| c.value.is_some()) {
                Some(c) => c.label = p.label,
                None => fail!("寸法 {} がありません", p.id),
            }
            Ok(vec![])
        })
    }

    /// 点は (x, y) へ、線・スプライン・楕円・文字はつかんだ位置からの移動量だけ平行に、円・円弧は (x, y) を通る大きさにする。
    pub(super) fn sketch_drag(&mut self, p: DragTo) -> Result<Dragged<'_>> {
        let to = [p.x, p.y];
        let is_drawing = self.is_drawing(&p.doc)?;
        let feature = self.editing(&p.doc)?;
        let (sketch, before) = if is_drawing {
            let d = self.ws.drawing(&p.doc)?;
            (
                &d.definition.draft.sketch,
                Before::Drawing(Box::new(d.snapshot())),
            )
        } else {
            let d = self.ws.part(&p.doc)?;
            (
                &sketch_feature(d.get(&feature)?)?.sketch,
                Before::Part(Box::new(d.snapshot())),
            )
        };
        let (what, target) = match (&p.point, &p.entity) {
            (Some(point), _) => ("点", point.clone()),
            (None, Some(entity)) => ("要素", entity.clone()),
            (None, None) => fail!("動かす点か要素を指定してください"),
        };
        let entity = sketch.entities.get(&target).cloned();
        let Some(entity) = entity.filter(|e| p.point.is_none() || e.is_point()) else {
            fail!("{what} {target} がありません");
        };
        let started = Drag {
            before,
            points: sketch
                .entities
                .iter()
                .filter(|(_, e)| e.is_point())
                .map(|(id, _)| (id.clone(), sketch.xy(id)))
                .collect(),
        };
        let center = entity
            .center()
            .filter(|_| entity.is_round())
            .map(|c| sketch.xy(c));
        let drag = self.drags.entry(p.doc.clone()).or_insert(started);
        let (mut points, mut radii) = (vec![], vec![]);
        if entity.is_point() {
            points.push((target, to));
        } else if let Some(center) = center {
            radii.push((target, distance(to, center).max(1e-6)));
        } else {
            let grab = p.grab.unwrap_or(to);
            let by = [to[0] - grab[0], to[1] - grab[1]];
            let ends = entity.points().into_iter();
            for (end, [x, y]) in ends.filter_map(|e| Some((e, *drag.points.get(e)?))) {
                points.push((end.into(), [x + by[0], y + by[1]]));
            }
        }
        let sketch = if is_drawing {
            Some(&mut self.ws.drawing(&p.doc)?.definition.draft.sketch)
        } else {
            self.ws
                .part_mut(&p.doc)?
                .edit(&feature)?
                .sketch_mut()
                .map(|s| &mut s.sketch)
        };
        if let Some(sketch) = sketch {
            sketch.drag(&points, &radii)?;
        }
        if !p.r#final.unwrap_or(false) {
            let sketch = if is_drawing {
                &self.ws.drawing(&p.doc)?.definition.draft.sketch
            } else {
                &sketch_feature(self.ws.part(&p.doc)?.get(&feature)?)?.sketch
            };
            return Ok(Dragged::Moving {
                entities: entity_rows(sketch, true),
            });
        }
        if let Some(drag) = self.drags.remove(&p.doc) {
            let label = format!(
                "{}をドラッグ",
                draw_tool(entity.type_name()).map_or("要素", |t| t.label())
            );
            match drag.before {
                Before::Part(before) => self.ws.part_mut(&p.doc)?.commit(&label, *before),
                Before::Drawing(before) => self.ws.drawing(&p.doc)?.commit(&label, *before),
            }
        }
        Ok(Dragged::Done(Box::new(self.state(&p.doc)?)))
    }

    pub(super) fn sketch_delete(&mut self, p: Items) -> Result<Reply<'_>> {
        if self.is_drawing(&p.doc)? {
            return self.delete_draft(p);
        }
        let feature = self.session(&p.doc)?.1;
        self.change_sketch(&p.doc, "削除", |_, sk| {
            for id in &p.ids {
                if sk.entities.contains_key(id) || sk.constraints.contains_key(id) {
                    sk.delete(id)?;
                }
            }
            drop_dead_exprs(sk, &feature);
            Ok(vec![])
        })
    }

    /// 図面の作図の要素・拘束・ハッチングと、用紙に付いた注記を消す。
    fn delete_draft(&mut self, p: Items) -> Result<Reply<'_>> {
        self.ws.drawing(&p.doc)?.transaction("削除", |d| {
            let mut sketch = d.definition.draft.sketch.clone();
            for id in &p.ids {
                if sketch.entities.contains_key(id) || sketch.constraints.contains_key(id) {
                    sketch.delete(id)?;
                }
                d.definition.draft.hatches.shift_remove(id);
            }
            d.set_draft(sketch)
        })?;
        self.state(&p.doc)
    }

    pub(super) fn sketch_construction(&mut self, p: Construction) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "作図線の切り替え", |_, sk| {
            let mut ids = p.ids;
            ids.retain(|id| sk.entities.get(id).is_some_and(|e| !e.is_point()));
            let all = ids.iter().all(|id| sk.entities[id].construction());
            let value = p.value.unwrap_or(!all);
            ids.iter().for_each(|id| sk.entities[id].set_construction(value));
            Ok(vec![])
        })
    }

    pub(super) fn sketch_trim(&mut self, p: ItemAt) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "トリム", |_, sk| sk.trim(&p.id, [p.x, p.y]))
    }

    pub(super) fn sketch_extend(&mut self, p: ItemAt) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "延長", |_, sk| Ok(vec![sk.extend(&p.id, [p.x, p.y])?]))
    }

    pub(super) fn sketch_fillet(&mut self, p: Fillet) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "スケッチフィレット", |_, sk| {
            let (a, b) = corner(sk, p.point, p.l1, p.l2)?;
            Ok(vec![sk.fillet(&a, &b, p.radius)?])
        })
    }

    pub(super) fn sketch_chamfer(&mut self, p: Chamfer) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "スケッチ面取り", |_, sk| {
            let (a, b) = corner(sk, p.point, p.l1, p.l2)?;
            Ok(vec![sk.chamfer(&a, &b, p.distance, p.distance2)?])
        })
    }

    /// エンティティ オフセット。(x, y) を渡すと、その点の側へ。寸法は 1 つを親にして、残りが式で従う。
    pub(super) fn sketch_offset(&mut self, p: Offset) -> Result<Reply<'_>> {
        // 図面には式が無いので、寸法は 1 つずつ独立にする
        let link = format!("{}.", self.editing(&p.doc)?);
        let link = (!self.is_drawing(&p.doc)?).then_some(link);
        let side = p.x.zip(p.y).map(|(x, y)| [x, y]);
        self.change_sketch(&p.doc, "オフセット", |_, sk| {
            sk.offset(
                &p.ids,
                p.distance,
                side,
                p.reverse.unwrap_or(false),
                link.as_deref(),
            )
        })
    }

    /// エンティティのミラー。軸を省くと、選んだ中の作図線（1 本だけのとき）を軸にする。
    pub(super) fn sketch_mirror(&mut self, p: Mirror) -> Result<Reply<'_>> {
        self.change_sketch(&p.doc, "ミラー", |_, sk| {
            let is_axis = |id: &&String| {
                let entity = sk.entities.get(*id);
                entity.is_some_and(|e| e.is_line() && (e.construction() || sk.style(id) == LineStyle::Center))
            };
            let axis = match (
                &p.axis,
                p.ids.iter().filter(is_axis).collect::<Vec<_>>().as_slice(),
            ) {
                (Some(axis), _) => axis.clone(),
                (None, [only]) => (*only).clone(),
                _ => fail!("ミラーの軸にする作図線を 1 本含めて選んでください"),
            };
            let ids: Vec<String> = p.ids.iter().filter(|id| **id != axis).cloned().collect();
            sk.mirror(&ids, &axis)
        })
    }

    /// スケッチの直線パターン / 円形パターン。
    pub(super) fn sketch_pattern(&mut self, p: Pattern) -> Result<Reply<'_>> {
        let linear = p.kind == "linear";
        if !linear && p.kind != "circular" {
            fail!("未知のパターン: {}", p.kind);
        }
        let label = if linear {
            "直線パターン"
        } else {
            "円形パターン"
        };
        self.change_sketch(&p.doc, label, |_, sk| {
            let mut ids = p.ids;
            let center = match &p.center {
                Some(Center::At(at)) => *at,
                Some(Center::Point(id)) => {
                    ids.retain(|i| i != id);
                    match sk.entities.get(id) {
                        _ if id == ORIGIN => [0.0; 2],
                        Some(e) if e.is_point() => sk.xy(id),
                        _ => fail!("中心の点 {id} がありません"),
                    }
                }
                None => [0.0; 2],
            };
            let kind = match linear {
                true => PatternKind::Linear {
                    spacing: p.spacing.unwrap_or(10.0),
                    angle: p.angle.unwrap_or(0.0),
                },
                false => PatternKind::Circular {
                    center,
                    total: p.total.unwrap_or(360.0),
                },
            };
            sk.pattern(&ids, kind, p.count.max(0.0) as usize)
        })
    }

    // ------------------------------------------------------------ スケッチの外への参照
    /// 寸法の相手に、スケッチの外（ほかのスケッチ・モデル）を使う（D54）。参照を表す要素を作って返す。
    /// - 点（"S:P"・"S:L@mid"・"edge:…@vertex|mid|center"）→ その位置に固定された点
    /// - ほかのスケッチの線（"S:L"）→ 両端をその線の両端に固定した作図線。円・円弧 → その中心の点
    /// - モデルのエッジ（"edge:名前"）→ エンティティ変換と同じく、投影して固定した作図線・作図円
    pub(super) fn sketch_reference(&mut self, p: Refer) -> Result<Reply<'_>> {
        let r = ExternalRef::parse(&p.source);
        if r.sketch.is_none() && r.at.is_empty() {
            let edges = vec![r.name.into()];
            return self.convert(&p.doc, &edges, true);
        }
        let id = self.editing(&p.doc)?;
        self.change_sketch(&p.doc, "参照（寸法の相手）", |d, sk| {
            let near = p.x.zip(p.y).map(|(x, y)| [x, y]);
            Ok(vec![
                Outside::of(part_only(d)?, &id)?.dimension_target(sk, &p.source, near)?
            ])
        })
    }

    /// エンティティ変換: モデルのエッジをスケッチ平面に投影して線・円・円弧を作り、エッジの上に固定する
    /// （モデルが変わると、再生成で追従する）。変換できないエッジは、注意として返す。
    pub(super) fn sketch_convert(&mut self, p: Convert) -> Result<Reply<'_>> {
        self.convert(&p.doc, &p.edges, p.construction.unwrap_or(false))
    }

    fn convert(&mut self, doc: &str, edges: &[String], construction: bool) -> Result<Reply<'_>> {
        let (d, id) = self.session(doc)?;
        if edges.is_empty() {
            fail!("モデルのエッジか面を選んでください");
        }
        let own = sketch_feature(d.get(&id)?)?;
        let ctx = d.context();
        let plane = ctx.plane(&own.plane)?;
        if ctx.body.is_none() {
            fail!("投影するモデルがありません");
        }
        let converted = |edge: &String| {
            let mut constraints = own.sketch.constraints.values();
            let found = constraints.find(|c| c.kind == "on_edge" && c.source.as_ref() == Some(edge));
            found.map(|c| c.refs[0].clone())
        };
        if let (true, [only]) = (construction, edges) {
            if let Some(found) = converted(only) {
                // 寸法の相手: 変換済みなら、それを使う
                return Ok(self.state_with(doc, false)?.created(vec![found]));
            }
        }
        let (mut shapes, mut warnings) = (IndexMap::new(), Vec::new());
        for edge in edges.iter().filter(|e| converted(e).is_none()) {
            if shapes.contains_key(edge) {
                continue;
            }
            match projected_edge(&ctx, edge, &plane) {
                Ok(shape) => drop(shapes.insert(edge.clone(), shape)),
                Err(e) => warnings.push(format!("{edge}: {e}")),
            }
        }
        if shapes.is_empty() {
            let why = match warnings.is_empty() {
                true => "すべて変換済み".into(),
                false => warnings.join(" / "),
            };
            fail!("変換できるエッジがありません（{why}）");
        }
        let label = match construction {
            true => "参照（寸法の相手）",
            false => "エンティティ変換",
        };
        let reply = self.change_sketch(doc, label, |_, sk| {
            let mut created = Vec::new();
            for (edge, (_, shape)) in &shapes {
                let id = match *shape.as_slice() {
                    [ax, ay, bx, by] => sk.line([ax, ay], [bx, by], construction),
                    [x, y, radius] => sk.circle([x, y], radius, construction),
                    [cx, cy, sx, sy, ex, ey] => sk.arc([cx, cy], [sx, sy], [ex, ey], construction),
                    _ => return Err(Error(format!("エッジ {edge} の形が取れません"))),
                };
                let constraint = sk.constrain("on_edge", &[&id], None)?;
                sk.constraints[&constraint].source = Some(edge.clone());
                created.push(id);
            }
            Ok(created)
        })?;
        Ok(reply.warned(warnings))
    }
}
