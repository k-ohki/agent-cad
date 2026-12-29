//! CAD データの状態（`doc.state` と、編集するメソッドの返事）。画面はこれをそのまま描く。
//!
//! メッシュは、リトルエンディアンの float32 / uint32 の並びを base64 にして送る。

use std::collections::HashSet;
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use serde::Serialize;

use super::assembly::AssemblyState;
use super::drawing::DrawingState;
use super::photo::PhotosState;
use super::sketch::{EntityRow, SketchState};
use super::Api;
use crate::curves2::{Curve, P2};
use crate::display::DisplayMesh;
use crate::error::Result;
use crate::expr::{Values, Variables};
use crate::geom::{Plane, P3, STANDARD_PLANES};
use crate::part::appearance::Appearance;
use crate::part::document::Row;
use crate::part::{Data, Kind, PartDocument, PlaneRef};
use crate::sketch::{Entity, Sketch};
use crate::wire::WireFeature;
use crate::workspace::Entry;

/// 編集するメソッドの返事: CAD データの状態と、作ったもの・注意。
#[derive(Serialize)]
pub(super) struct Reply<'a> {
    #[serde(flatten)]
    state: State<'a>,
    /// 作ったものの ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warnings: Option<Vec<String>>,
}

impl Reply<'_> {
    pub fn created(mut self, ids: Vec<String>) -> Self {
        self.created = Some(ids);
        self
    }

    pub fn warned(mut self, warnings: Vec<String>) -> Self {
        self.warnings = Some(warnings);
        self
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum State<'a> {
    Part(Box<PartState<'a>>),
    Assembly(Box<AssemblyState<'a>>),
    Drawing(Box<DrawingState<'a>>),
}

/// どの CAD データにもあるもの。
#[derive(Serialize)]
pub(super) struct Header<'a> {
    doc: String,
    name: &'a str,
    path: Option<&'a str>,
    kernel: &'static str,
    modified: bool,
    unsaved: bool,
    /// 次に元に戻す・やり直す操作の名前。
    undo: Option<&'a str>,
    redo: Option<&'a str>,
}

impl<'a> Header<'a> {
    pub fn of(id: &str, entry: &'a Entry, kernel: &'static str) -> Header<'a> {
        let [undo, redo] = entry.doc.history_labels();
        Header {
            doc: id.into(),
            name: &entry.name,
            path: entry.path.as_deref(),
            kernel,
            modified: entry.is_modified(),
            unsaved: entry.is_unsaved(),
            undo,
            redo,
        }
    }
}

#[derive(Serialize)]
struct PartState<'a> {
    #[serde(flatten)]
    header: Header<'a>,
    tree: Vec<Row<'a>>,
    rollback: Option<usize>,
    variables: Vec<VariableRow<'a>>,
    appearance: &'a Appearance,
    planes: Vec<PlaneRow<'a>>,
    sketches: Vec<ShownSketch<'a>>,
    /// 頼まれたとき（表示の設定で出すことにしたときなど）だけ計算する（D66）。
    volume: Option<f64>,
    has_body: bool,
    /// 外側の `None` = 送らない（画面は前のメッシュを使い続ける）。
    #[serde(skip_serializing_if = "Option::is_none")]
    mesh: Option<Option<Mesh<'a>>>,
    /// 写真の下絵（D181）。無ければ省く。
    #[serde(skip_serializing_if = "Option::is_none")]
    photos: Option<PhotosState<'a>>,
    /// 編集中のスケッチ。
    sketch: Option<SketchState<'a>>,
}

#[derive(Serialize)]
pub(super) struct VariableRow<'a> {
    name: &'a str,
    expr: &'a str,
    value: Option<f64>,
    error: Option<&'a str>,
}

impl VariableRow<'_> {
    pub fn all<'a>(variables: &'a Variables, found: &'a Values) -> Vec<VariableRow<'a>> {
        let row = |(name, expr): (&'a String, &'a String)| VariableRow {
            name,
            expr,
            value: found.values.get(name).copied(),
            error: found.errors.get(name).map(String::as_str),
        };
        variables.iter().map(row).collect()
    }
}

/// 平面の座標系。
#[derive(Serialize)]
pub(super) struct Axes {
    origin: P3,
    x: P3,
    y: P3,
    normal: P3,
}

impl From<&Plane> for Axes {
    fn from(p: &Plane) -> Axes {
        Axes {
            origin: p.origin,
            x: p.x_dir,
            y: p.y_dir(),
            normal: p.normal,
        }
    }
}

/// 標準平面と参照平面（画面がツリーに並べ、選んだものを 3D に描く）。
#[derive(Serialize)]
struct PlaneRow<'a> {
    #[serde(rename = "ref")]
    reference: PlaneRef,
    name: &'a str,
    #[serde(flatten)]
    axes: Axes,
}

/// スケッチの 3D 表示（ワールドの座標）。点・線は、ほかのスケッチを描くときのスナップ先にもなる。
#[derive(Serialize)]
pub(super) struct ShownSketch<'a> {
    id: &'a str,
    name: &'a str,
    index: usize,
    /// ほかのフィーチャーに使われているか。
    used: bool,
    visible: Option<bool>,
    /// 表示するか。決めていなければ、使われていないものだけ表示する（一般的な 3D CAD と同じ）。
    pub shown: bool,
    /// 3D スケッチには無い。
    #[serde(skip_serializing_if = "Option::is_none")]
    plane: Option<Axes>,
    points: Vec<ShownPoint<'a>>,
    pub curves: Vec<ShownCurve<'a>>,
}

#[derive(Serialize)]
struct ShownPoint<'a> {
    id: &'a str,
    p: P3,
}

#[derive(Serialize)]
pub(super) struct ShownCurve<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    construction: bool,
    pub pts: Vec<P3>,
}

#[derive(Serialize)]
pub(super) struct Mesh<'a> {
    /// 形の番号。同じ番号なら、形も名前も同じ（色は別）
    id: u64,
    positions: String,
    indices: String,
    face_of_triangle: String,
    face_names: Vec<String>,
    edges: String,
    edge_of_segment: String,
    edge_names: Vec<String>,
    edge_faces: Vec<[u32; 2]>,
    bbox: [P3; 2],
    /// 隙間の無い立体か（画面は、裏を向いた面を描かないで済ませる）
    closed: bool,
    /// 外観（D69）
    part_color: &'a str,
    face_colors: Vec<String>,
}

fn floats<'a>(values: impl IntoIterator<Item = &'a f64>) -> String {
    let bytes = values.into_iter().flat_map(|v| (*v as f32).to_le_bytes());
    BASE64_STANDARD.encode(bytes.collect::<Vec<u8>>())
}

fn integers<'a>(values: impl IntoIterator<Item = &'a u32>) -> String {
    let bytes = values.into_iter().flat_map(|v| v.to_le_bytes());
    BASE64_STANDARD.encode(bytes.collect::<Vec<u8>>())
}

impl<'a> Mesh<'a> {
    pub fn of(mesh: &DisplayMesh, part_color: &'a str, face_colors: Vec<String>) -> Mesh<'a> {
        let (low, high) = match mesh.positions.is_empty() {
            true => Default::default(),
            false => mesh.bounds(),
        };
        Mesh {
            id: mesh.id,
            positions: floats(mesh.positions.iter().flatten()),
            indices: integers(mesh.indices.iter().flatten()),
            face_of_triangle: integers(&mesh.face_of_triangle),
            edges: floats(mesh.edges.iter().flatten().flatten()),
            edge_of_segment: integers(&mesh.edge_of_segment),
            edge_names: mesh.edge_names.clone(),
            edge_faces: mesh.edge_faces.clone(),
            bbox: [low, high],
            closed: mesh.closed,
            part_color,
            face_colors,
            face_names: mesh.face_names.clone(),
        }
    }
}

fn plane_rows(d: &PartDocument) -> Vec<PlaneRow<'_>> {
    let labels = ["正面", "平面", "右側面"];
    let standard = STANDARD_PLANES
        .iter()
        .zip(labels)
        .map(|((id, plane), name)| PlaneRow {
            reference: PlaneRef::Plane((*id).into()),
            name,
            axes: plane.into(),
        });
    let own = d
        .features()
        .iter()
        .filter_map(|f| match &d.results.get(&f.id)?.data {
            Some(Data::Plane(plane)) => Some(PlaneRow {
                reference: PlaneRef::Feature(f.id.clone()),
                name: &f.name,
                axes: plane.into(),
            }),
            _ => None,
        });
    standard.chain(own).collect()
}

/// つながった曲線の列の折れ線。
fn joined(curves: &[Curve]) -> Vec<P2> {
    let mut points: Vec<P2> = Vec::new();
    for curve in curves {
        let skip = usize::from(!points.is_empty());
        points.extend(curve.sample(48).into_iter().skip(skip));
    }
    points
}

pub(super) fn sketch_rows<'a>(d: &'a PartDocument) -> Vec<ShownSketch<'a>> {
    // ほかのスケッチからの参照（外部参照・平面）は「使われた」に入れない
    let users = d.features().iter().filter(|f| f.sketch().is_none());
    let used: HashSet<&str> = users.flat_map(|f| f.deps()).collect();
    let row = |(index, f): (usize, &'_ Arc<crate::part::Feature>)| -> Option<_> {
        let plane = d.results.get(&f.id)?.sketch()?.profile.plane;
        Some((index, plane))
    };
    let placed = d
        .features()
        .iter()
        .enumerate()
        .filter_map(|pair| Some((pair.1, row(pair)?)));
    // 3D スケッチも、同じ一覧で見せる
    let wires = d.features().iter().enumerate().filter_map(|(index, f)| {
        let Kind::Wire(WireFeature { wire }) = &f.kind else {
            return None;
        };
        d.results.get(&f.id)?;
        let used = used.contains(f.id.as_str());
        let points = wire.points.iter().map(|(id, p)| ShownPoint { id, p: p.at });
        let line = |(id, ends): (&'a String, &'a [String; 2])| ShownCurve {
            id,
            kind: "line",
            construction: false,
            pts: ends.iter().map(|p| wire.points[p].at).collect(),
        };
        Some(ShownSketch {
            id: &f.id,
            name: &f.name,
            index,
            used,
            visible: None,
            shown: !used,
            plane: None,
            points: points.collect(),
            curves: wire.lines.iter().map(line).collect(),
        })
    });
    let drawn = placed.filter_map(|(f, (index, plane))| {
        let feature = f.sketch()?;
        let sketch = &feature.sketch;
        let used = used.contains(f.id.as_str());
        let (points, curves): (Vec<_>, Vec<_>) = sketch.entities.iter().partition(|(_, e)| e.is_point());
        Some(ShownSketch {
            id: &f.id,
            name: &f.name,
            index,
            used,
            visible: feature.visible,
            shown: feature.visible.unwrap_or(!used),
            plane: Some((&plane).into()),
            points: points
                .into_iter()
                .map(|(id, _)| ShownPoint {
                    id,
                    p: plane.to_world(sketch.xy(id)),
                })
                .collect(),
            curves: curves
                .into_iter()
                .flat_map(|(id, e)| {
                    // 文字は、輪郭の輪ごとに 1 本
                    let lines = match matches!(e, Entity::Text { .. }) {
                        true => sketch.outlines(id),
                        false => vec![sketch.curves(id)],
                    };
                    lines.into_iter().map(move |curves| ShownCurve {
                        id,
                        kind: e.type_name(),
                        construction: e.construction(),
                        pts: joined(&curves).into_iter().map(|p| plane.to_world(p)).collect(),
                    })
                })
                .collect(),
        })
    });
    let mut rows: Vec<ShownSketch> = drawn.chain(wires).collect();
    rows.sort_by_key(|s| s.index);
    rows
}

/// 要素の一覧。`shapes` なら、点から形の決まらない要素（スプライン・楕円・文字）の曲線も付ける。
pub(super) fn entity_rows(sketch: &Sketch, shapes: bool) -> Vec<EntityRow<'_>> {
    let rows = sketch.entities.iter();
    rows.map(|(id, entity)| EntityRow::of(sketch, id, entity, shapes))
        .collect()
}

impl Api {
    pub(super) fn state(&mut self, doc: &str) -> Result<Reply<'_>> {
        self.state_with(doc, !self.no_mesh)
    }

    pub(super) fn state_with(&mut self, doc: &str, mesh: bool) -> Result<Reply<'_>> {
        self.state_showing(doc, mesh, self.settings.show_volume)
    }

    pub(super) fn state_showing(&mut self, doc: &str, mesh: bool, volume: bool) -> Result<Reply<'_>> {
        let state = match self.ws.kind(doc)? {
            "part" => State::Part(Box::new(self.part_state(doc, mesh, volume)?)),
            "assembly" => State::Assembly(Box::new(self.assembly_state(doc, mesh)?)),
            _ => State::Drawing(Box::new(self.drawing_state(doc)?)),
        };
        Ok(Reply {
            state,
            created: None,
            warnings: None,
        })
    }

    fn part_state(&mut self, doc: &str, with_mesh: bool, with_volume: bool) -> Result<PartState<'_>> {
        let editing = self.refresh_session(doc)?;
        let mesh = if with_mesh { self.ws.mesh(doc) } else { None };
        let colors = if mesh.is_some() {
            self.ws.face_colors(doc)
        } else {
            Default::default()
        };
        let (entry, d) = (self.ws.entry(doc)?, self.ws.part(doc)?);
        Ok(PartState {
            header: Header::of(doc, entry, self.ws.kernel.name()),
            tree: d.tree(),
            rollback: d.definition.rollback,
            variables: VariableRow::all(&d.definition.variables, &d.variables),
            appearance: &d.definition.appearance,
            planes: plane_rows(d),
            sketches: sketch_rows(d),
            volume: d
                .body
                .as_ref()
                .filter(|_| with_volume)
                .and_then(|b| b.shape.volume().ok()),
            has_body: d.body.is_some(),
            mesh: with_mesh.then(|| mesh.map(|m| Mesh::of(&m, d.definition.appearance.part_color(), colors))),
            photos: PhotosState::of(d),
            sketch: match editing {
                Some((id, solved)) => Some(SketchState::of(d, &id, solved)?),
                None => None,
            },
        })
    }
}
