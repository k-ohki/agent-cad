//! アセンブリ: 部品の追加・複製・パターン、合致、ドラッグ、干渉チェック。
//!
//! 部品は、同じ作業場で開いているパートの CAD データを参照する。合致の参照は [部品の ID, 面の永続名]。
//! 状態を返すたびに解き直すので、パートを編集すると部品が追従する。

use agentcad_core::interference::interference;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::documents::Named;
use super::motion::{self, MotionRow};
use super::state::{Header, Mesh, Reply, VariableRow};
use super::tape::TapeRow;
use super::{Api, Doc, Item};
use crate::assembly::{Assembly, Component, Geometry, Mate, MateKind, Ref, Solved, Step};
use crate::error::{fail, Error, Result};
use crate::expr::references;
use crate::geom::{add, along, norm, scale, sub, unit, P3};
use crate::history::Undoable;
use crate::kernel::Pose;
use crate::quat::{self, Quat};
use crate::workspace::{Document, Entry};

/// 干渉を調べる格子: いちばん長い辺の分割数と、点の数の上限。
const GRID: (f64, f64) = (28.0, 60_000.0);

// ---------------------------------------------------------------- 状態

#[derive(Serialize)]
pub(super) struct AssemblyState<'a> {
    #[serde(flatten)]
    header: Header<'a>,
    components: Vec<ComponentRow<'a>>,
    mates: Vec<MateRow<'a>>,
    motions: Vec<MotionRow<'a>>,
    sequence: &'a [Step],
    loose: &'a IndexMap<String, f64>,
    variables: Vec<VariableRow<'a>>,
    /// 解けない理由（参照が無いなど）。
    error: Option<String>,
    solve: Option<SolveRow>,
    /// 部品にできる、開いているパートとアセンブリ。
    part_docs: Vec<PartDoc<'a>>,
    /// 部品の元の CAD データ → メッシュ。
    #[serde(skip_serializing_if = "Option::is_none")]
    parts: Option<IndexMap<String, Option<Mesh<'a>>>>,
}

#[derive(Serialize)]
struct SolveRow {
    status: &'static str,
    dof: usize,
    state: &'static str,
}

#[derive(Serialize)]
struct PartDoc<'a> {
    doc: &'a str,
    kind: &'static str,
    name: &'a str,
}

#[derive(Serialize)]
struct ComponentRow<'a> {
    id: &'a str,
    source: &'a str,
    part_name: &'a str,
    /// 元の CAD データの種類（part / assembly）。
    kind: &'static str,
    fixed: bool,
    hidden: bool,
    position: P3,
    matrix: Vec<f64>,
    dof: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tape: Option<TapeRow<'a>>,
}

#[derive(Serialize)]
struct MateRow<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: MateKind,
    label: &'static str,
    refs: &'a [Ref; 2],
    value: Option<f64>,
    expr: Option<&'a str>,
    /// 式のエラー。
    error: Option<String>,
    aligned: bool,
    suppressed: bool,
    /// ok / suppressed / conflict / redundant / flipped
    state: &'static str,
}

fn mate_state(id: &String, m: &Mate, solved: Option<&Solved>) -> &'static str {
    match solved {
        _ if m.suppressed => "suppressed",
        Some(s) if s.conflicting.contains(id) => "conflict",
        Some(s) if s.redundant.contains(id) => "redundant",
        Some(s) if s.flipped.contains(id) => "flipped",
        _ => "ok",
    }
}

/// 行ごとに並べた 16 個の数。
fn flat(m: Pose) -> Vec<f64> {
    m.concat()
}

#[derive(Serialize)]
pub(super) struct Placed<'a> {
    id: &'a str,
    matrix: Vec<f64>,
}

/// ドラッグの途中の返事: 姿勢だけ。
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Dragged<'a> {
    Moving { components: Vec<Placed<'a>> },
    Done(Box<Reply<'a>>),
}

/// 「動かしてみる」の動き（ワールドの座標。D70・D111）。
#[derive(Serialize)]
pub(super) struct Joint {
    comp: String,
    origin: P3,
    dir: P3,
    slides: bool,
}

/// 選んだ 2 つに付けられる合致と既定の種類、今の距離・角度（ポップアップに出す）。
#[derive(Serialize)]
pub(super) struct MateOptions {
    types: Vec<MateType>,
    default: MateKind,
    distance: f64,
    angle: Option<f64>,
}

#[derive(Serialize)]
struct MateType {
    #[serde(rename = "type")]
    kind: MateKind,
    label: &'static str,
}

#[derive(Serialize)]
pub(super) struct Interferences {
    /// 体積の大きい順。
    interferences: Vec<Interference>,
    /// 調べた部品の数。
    checked: usize,
}

#[derive(Serialize)]
struct Interference {
    a: String,
    b: String,
    volume: f64,
    bbox: [P3; 2],
}

// ---------------------------------------------------------------- 引数

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddPart {
    doc: String,
    part: Option<String>,
    /// 開いて置くファイル（`part` の代わり）。
    path: Option<String>,
    /// 省くと、既にある部品の右隣。
    position: Option<P3>,
    /// 向きの四元数 (w, x, y, z)。
    rotation: Option<Quat>,
    /// 固定するか。省くと、最初の部品だけ固定する。
    fixed: Option<bool>,
    /// 部品の名前。省くとパートの名前。
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewMate {
    doc: String,
    #[serde(rename = "type")]
    kind: String,
    a: Ref,
    b: Ref,
    value: Option<f64>,
    expr: Option<String>,
    aligned: Option<bool>,
    /// 合致のパネルから: 付けて部品を動かして見せ、決定か取り消しを待つ。
    pending: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetMate {
    doc: String,
    id: String,
    #[serde(rename = "type")]
    kind: String,
    a: Ref,
    b: Ref,
    value: Option<f64>,
    expr: Option<String>,
    aligned: Option<bool>,
    pending: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pair {
    doc: String,
    a: Ref,
    b: Ref,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditMate {
    doc: String,
    id: String,
    value: Option<f64>,
    expr: Option<String>,
    /// 向きを反転する。
    flip: Option<bool>,
    suppressed: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fix {
    doc: String,
    comp: String,
    value: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hide {
    doc: String,
    comps: Vec<String>,
    value: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Delete {
    doc: String,
    /// 部品・合致・動き。
    ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DragTo {
    doc: String,
    comp: String,
    position: P3,
    r#final: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Place {
    doc: String,
    comp: String,
    shift: Option<P3>,
    axis: Option<P3>,
    /// 度。
    angle: Option<f64>,
    about: Option<P3>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfComponent {
    doc: String,
    comp: String,
}

#[derive(Serialize)]
pub(super) struct Group {
    comps: Vec<String>,
    fixed: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Copy {
    doc: String,
    comp: String,
    /// 省くと、部品の大きさだけ右。
    offset: Option<P3>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pattern {
    doc: String,
    comp: String,
    /// linear（spacing）/ circular（angle を等分）
    kind: String,
    /// 方向・軸にする面: 平面なら法線、円筒・直線なら軸
    #[serde(rename = "ref")]
    reference: Option<Ref>,
    /// 面の代わりに、原点を通る座標軸（x / y / z）
    axis: Option<String>,
    count: Option<f64>,
    spacing: Option<f64>,
    angle: Option<f64>,
    flip: Option<bool>,
}

/// 合致の値の既定: 距離は今の距離。
fn default_value(a: &Assembly, kind: MateKind, refs: [&Ref; 2]) -> Result<Option<f64>> {
    Ok(match kind {
        MateKind::Distance => Some(a.measure(refs[0], refs[1])?.0),
        _ => None,
    })
}

/// 合致に付ける式。読めない式と、値の無い種類の合致は断る。
fn mate_expr(kind: MateKind, expr: Option<&str>) -> Result<Option<String>> {
    let Some(text) = expr.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if !matches!(kind, MateKind::Distance | MateKind::Angle) {
        fail!("式を付けられるのは、距離と角度の合致だけです");
    }
    references(text)?;
    Ok(Some(text.into()))
}

impl Api {
    pub(super) fn assembly_state(&mut self, doc: &str, with_mesh: bool) -> Result<AssemblyState<'_>> {
        let assembly = self.ws.assembly(doc)?;
        let (solved, error) = match assembly.solve() {
            Ok(solved) => (Some(solved), None),
            Err(e) => (None, Some(e.0)),
        };
        let tapes = self.ws.follow_tapes(doc);
        let mut meshes = IndexMap::new();
        if with_mesh {
            let components = &self.ws.assembly(doc)?.definition.components;
            let sources: Vec<String> = components.values().map(|c| c.source.clone()).collect();
            for source in sources {
                if !meshes.contains_key(&source) {
                    let mesh = self.ws.mesh(&source);
                    let colors = self.ws.face_colors(&source);
                    meshes.insert(source, mesh.map(|m| (m, colors)));
                }
            }
        }
        let ws = &self.ws;
        let entry = ws.entry(doc)?;
        let Document::Assembly(assembly) = &entry.doc else {
            fail!("アセンブリではありません");
        };
        let solved = solved.as_ref();
        let components = assembly.definition.components.iter().map(|(id, c)| ComponentRow {
            id,
            source: &c.source,
            part_name: ws.entry(&c.source).map_or("?", |e| &e.name),
            kind: ws.kind(&c.source).unwrap_or("part"),
            fixed: c.fixed,
            hidden: c.hidden,
            position: c.position,
            matrix: flat(c.matrix()),
            dof: solved.and_then(|s| s.component_dof.get(id).copied()),
            tape: c.tape.as_ref().map(|t| TapeRow::of(t, tapes.get(id))),
        });
        let mates = assembly.definition.mates.iter().map(|(id, m)| MateRow {
            id,
            kind: m.kind,
            label: m.kind.label(),
            refs: &m.refs,
            value: m.value,
            expr: m.expr.as_deref(),
            error: solved.and_then(|s| s.expr_errors.get(id).cloned()),
            aligned: m.aligned,
            suppressed: m.suppressed,
            state: mate_state(id, m, solved),
        });
        let parts = meshes.into_iter().map(|(source, mesh)| {
            let part = ws.part(&source).ok();
            let color = part.map_or("", |p| p.definition.appearance.part_color());
            (source, mesh.map(|(mesh, colors)| Mesh::of(&mesh, color, colors)))
        });
        let usable = |(id, e): &(&str, &Entry)| match e.doc {
            Document::Part(_) => true,
            Document::Assembly(_) => !ws.uses(id, doc),
            Document::Drawing(_) => false,
        };
        let open_parts = ws.entries().filter(usable);
        Ok(AssemblyState {
            header: Header::of(doc, entry, ws.kernel.name()),
            components: components.collect(),
            mates: mates.collect(),
            motions: motion::rows(assembly),
            sequence: &assembly.definition.sequence,
            loose: &assembly.definition.loose,
            variables: VariableRow::all(&assembly.definition.variables, assembly.variables()),
            error,
            solve: solved.map(|s| SolveRow {
                status: s.status,
                dof: s.dof,
                state: s.state,
            }),
            part_docs: open_parts
                .map(|(doc, e)| PartDoc {
                    doc,
                    kind: e.doc.kind(),
                    name: &e.name,
                })
                .collect(),
            parts: with_mesh.then(|| parts.collect()),
        })
    }

    // ------------------------------------------------------------ 部品
    pub(super) fn asm_new(&mut self, p: Named) -> Result<Reply<'_>> {
        let doc = self.ws.new_assembly(p.name.as_deref().unwrap_or("Assembly"));
        self.state(&doc)
    }

    /// パートの大きさ（いちばん長い辺）。
    fn part_size(&mut self, part: &str) -> f64 {
        let size = self.ws.mesh(part).filter(|m| !m.positions.is_empty()).map(|m| {
            let (low, high) = m.bounds();
            sub(high, low).into_iter().fold(0.0, f64::max)
        });
        size.unwrap_or(10.0)
    }

    pub(super) fn asm_add(&mut self, p: AddPart) -> Result<Reply<'_>> {
        self.ws.assembly(&p.doc)?;
        let part = match (p.part, &p.path) {
            (Some(part), _) => part,
            (None, Some(path)) => self.ws.open(path)?,
            _ => fail!("置く部品（part）かファイル（path）を指定してください"),
        };
        match self.ws.kind(&part)? {
            "drawing" => fail!("部品にできるのはパートとアセンブリだけです"),
            "assembly" if self.ws.uses(&part, &p.doc) => {
                fail!("自分自身を使っているアセンブリは、部品にできません")
            }
            "assembly" => self.ws.assembly(&part)?.settle(),
            _ => {}
        }
        if self.ws.mesh(&part).is_none() {
            fail!("{} にはまだ形状がありません", self.ws.entry(&part)?.name);
        }
        let name = p.name.unwrap_or(self.ws.entry(&part)?.name.clone());
        let rotation = p.rotation.map_or(Ok(quat::IDENTITY), |q| {
            let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
            match length > 1e-9 {
                true => Ok(q.map(|v| v / length)),
                false => Err(Error("向きの四元数が 0 です".into())),
            }
        })?;
        let size = match p.position {
            Some(_) => 0.0,
            None => self.part_size(&part),
        };
        let a = self.ws.assembly(&p.doc)?;
        let right = a
            .definition
            .components
            .values()
            .map(|c| c.position[0])
            .reduce(f64::max);
        let beside = right.map_or([0.0; 3], |x| [x + 1.5 * size, 0.0, 0.0]);
        a.transaction("部品を追加", |a| {
            let id = a.free_id(&name);
            a.add(&id, &part, p.position.unwrap_or(beside), rotation, p.fixed);
            Ok(())
        })?;
        self.state(&p.doc)
    }

    pub(super) fn asm_fix(&mut self, p: Fix) -> Result<Reply<'_>> {
        self.ws.assembly(&p.doc)?.transaction("固定の切り替え", |a| {
            a.component_mut(&p.comp)?.fixed = p.value.unwrap_or(true);
            Ok(())
        })?;
        self.state(&p.doc)
    }

    pub(super) fn asm_hide(&mut self, p: Hide) -> Result<Reply<'_>> {
        let hidden = p.value.unwrap_or(true);
        let label = if hidden {
            "部品を隠す"
        } else {
            "部品を表示"
        };
        self.ws.assembly(&p.doc)?.transaction(label, |a| {
            for comp in &p.comps {
                a.component_mut(comp)?.hidden = hidden;
            }
            Ok(())
        })?;
        self.state(&p.doc)
    }

    pub(super) fn asm_delete(&mut self, p: Delete) -> Result<Reply<'_>> {
        self.ws.assembly(&p.doc)?.transaction("削除", |a| {
            p.ids.iter().for_each(|id| a.delete(id));
            Ok(())
        })?;
        self.state(&p.doc)
    }

    /// 部品のドラッグ。途中は姿勢だけを返し、最後に 1 つの操作として記録する。
    pub(super) fn asm_drag(&mut self, p: DragTo) -> Result<Dragged<'_>> {
        let a = self.ws.assembly(&p.doc)?;
        let fixed = a.component(&p.comp)?.fixed;
        let before = self.dragged.remove(&p.doc).unwrap_or_else(|| a.snapshot());
        if !fixed {
            a.drag(&p.comp, p.position)?;
        }
        if p.r#final.unwrap_or(false) {
            a.commit("部品をドラッグ", before);
            return Ok(Dragged::Done(Box::new(self.state(&p.doc)?)));
        }
        self.dragged.insert(p.doc.clone(), before);
        let components = &self.ws.assembly(&p.doc)?.definition.components;
        let placed = components.iter().map(|(id, c)| Placed {
            id,
            matrix: flat(c.matrix()),
        });
        Ok(Dragged::Moving {
            components: placed.collect(),
        })
    }

    /// 部品を配置する（D162）。つながっている部品もまとめて動く。
    pub(super) fn asm_place(&mut self, p: Place) -> Result<Reply<'_>> {
        let axis = p.axis.unwrap_or([0.0, 1.0, 0.0]);
        let angle = p.angle.unwrap_or(0.0);
        let shift = p.shift.unwrap_or_default();
        let numbers = axis.iter().chain(&shift).chain(p.about.iter().flatten());
        if numbers.chain([&angle]).any(|v| !v.is_finite()) || norm(axis) < 1e-9 {
            fail!("動かす量と回す軸には、0 でない向きと有限の数を指定してください");
        }
        let a = self.ws.assembly(&p.doc)?;
        let about = match p.about {
            Some(about) => about,
            None => a.component(&p.comp)?.position,
        };
        a.transaction("部品を配置", |a| {
            a.place(&p.comp, quat::about(axis, angle), about, shift)
        })?;
        self.state(&p.doc)
    }

    /// 配置でいっしょに動く部品と、動かせないときのわけになる固定の部品。
    pub(super) fn asm_group(&mut self, p: OfComponent) -> Result<Group> {
        let a = self.ws.assembly(&p.doc)?;
        let comps = a.connected(&p.comp)?;
        let fixed = comps.iter().find(|id| a.component(id).is_ok_and(|c| c.fixed));
        Ok(Group {
            fixed: fixed.cloned(),
            comps,
        })
    }

    pub(super) fn asm_joints(&mut self, p: Doc) -> Result<Vec<Joint>> {
        let joints = self.ws.assembly(&p.doc)?.joints()?.into_iter();
        Ok(joints
            .map(|j| Joint {
                comp: j.comp,
                origin: j.origin,
                dir: j.direction,
                slides: j.slides,
            })
            .collect())
    }

    /// 部品を複製する（同じパートをもう 1 つ、少しずらして置く。合致は付けない）。
    pub(super) fn asm_copy(&mut self, p: Copy) -> Result<Reply<'_>> {
        let c = self.ws.assembly(&p.doc)?.component(&p.comp)?.clone();
        let name = self.ws.entry(&c.source)?.name.clone();
        let beside = [self.part_size(&c.source) * 1.2, 0.0, 0.0];
        let at = add(c.position, p.offset.unwrap_or(beside));
        let id = self.ws.assembly(&p.doc)?.transaction("部品を複製", |a| {
            let id = a.free_id(&name);
            a.add(&id, &c.source, at, c.rotation, Some(false));
            Ok(id)
        })?;
        Ok(self.state(&p.doc)?.created(vec![id]))
    }

    /// 部品のパターン（D56）。種の部品と同じパートを並べ、種に「ロック」の合致でつなぐ（種を動かすとついてくる）。
    /// 円形で `angle` が 360 なら 1 周を等分、それ以外は両端を含めて等分する。
    pub(super) fn asm_pattern(&mut self, p: Pattern) -> Result<Reply<'_>> {
        let linear = p.kind == "linear";
        if !linear && p.kind != "circular" {
            fail!("未知のパターン: {}", p.kind);
        }
        let a = self.ws.assembly(&p.doc)?;
        let c = a.component(&p.comp)?.clone();
        let count = p.count.unwrap_or(3.0) as usize;
        if count < 2 {
            fail!("個数は 2 以上にしてください");
        }
        let (axis, origin) = match (&p.reference, p.axis.as_deref()) {
            (Some(r), _) => {
                let g = a.world(r)?;
                let Some(direction) = g.direction() else {
                    fail!("方向・軸にできない面です");
                };
                if !linear && !matches!(g, Geometry::Axis { .. }) {
                    fail!("円形パターンの軸には円筒の面を選んでください");
                }
                (unit(direction), g.origin())
            }
            (None, Some("x")) => ([1.0, 0.0, 0.0], [0.0; 3]),
            (None, Some("y")) => ([0.0, 1.0, 0.0], [0.0; 3]),
            (None, Some("z")) => ([0.0, 0.0, 1.0], [0.0; 3]),
            _ => fail!("方向（面）か軸（x / y / z）を指定してください"),
        };
        let axis = scale(axis, if p.flip.unwrap_or(false) { -1.0 } else { 1.0 });
        let (spacing, angle) = (p.spacing.unwrap_or(20.0), p.angle.unwrap_or(360.0));
        let steps = if (angle - 360.0).abs() < 1e-9 {
            count
        } else {
            count - 1
        };
        let place = |i: usize| -> (P3, quat::Quat) {
            if linear {
                return (along(c.position, axis, spacing * i as f64), c.rotation);
            }
            let turn = quat::about(axis, angle / steps as f64 * i as f64);
            let at = add(origin, quat::rotate(turn, sub(c.position, origin)));
            (at, quat::product(turn, c.rotation))
        };
        let name = self.ws.entry(&c.source)?.name.clone();
        let label = match linear {
            true => "直線パターン（部品）",
            false => "円形パターン（部品）",
        };
        let whole = |id: &str| (id.to_owned(), String::new());
        let made = self.ws.assembly(&p.doc)?.transaction(label, |a| {
            let mut made = Vec::new();
            for i in 1..count {
                let ((at, rotation), id) = (place(i), a.free_id(&name));
                a.add(&id, &c.source, at, rotation, Some(false));
                let lock = a.new_mate(MateKind::Lock, &whole(&p.comp), &whole(&id), None, None)?;
                a.insert_mate(lock);
                made.push(id);
            }
            Ok(made)
        })?;
        Ok(self.state(&p.doc)?.created(made))
    }

    // ------------------------------------------------------------ 合致
    /// 合致を付ける。
    pub(super) fn asm_mate(&mut self, p: NewMate) -> Result<Reply<'_>> {
        let kind = MateKind::by_name(&p.kind)?;
        let expr = mate_expr(kind, p.expr.as_deref())?;
        let a = self.ws.assembly(&p.doc)?;
        let value = match p.value {
            None => default_value(a, kind, [&p.a, &p.b])?,
            given => given,
        };
        let id = a.transaction(&format!("合致（{}）", kind.label()), |a| {
            let mut mate = a.new_mate(kind, &p.a, &p.b, value, p.aligned)?;
            mate.expr = expr;
            Ok(a.insert_mate(mate))
        })?;
        let count = a.past().len();
        self.pending_mates.remove(&p.doc);
        if p.pending.unwrap_or(false) {
            self.pending_mates.insert(p.doc.clone(), (id.clone(), count));
        }
        Ok(self.state(&p.doc)?.created(vec![id]))
    }

    pub(super) fn asm_mate_options(&mut self, p: Pair) -> Result<MateOptions> {
        let a = self.ws.assembly(&p.doc)?;
        let (kinds, default) = a.mate_options(&p.a, &p.b)?;
        let (distance, angle) = a.measure(&p.a, &p.b)?;
        let types = kinds.into_iter().map(|kind| MateType {
            kind,
            label: kind.label(),
        });
        Ok(MateOptions {
            types: types.collect(),
            default,
            distance,
            angle,
        })
    }

    /// 合致 `id` が付けたばかりで、その後に何もしていないか。
    fn is_pending(&mut self, doc: &str, id: &str) -> Result<bool> {
        let now = self.ws.assembly(doc)?.past().len();
        let pending = self.pending_mates.get(doc);
        Ok(pending.is_some_and(|(mate, count)| mate == id && *count == now))
    }

    /// 合致の種類・値・向きを変える（ID はそのまま）。付けたばかり（`pending`）なら、付けた操作と合わせて 1 つにする。
    pub(super) fn asm_mate_set(&mut self, p: SetMate) -> Result<Reply<'_>> {
        let kind = MateKind::by_name(&p.kind)?;
        let expr = mate_expr(kind, p.expr.as_deref())?;
        let amend = p.pending.unwrap_or(false) && self.is_pending(&p.doc, &p.id)?;
        let a = self.ws.assembly(&p.doc)?;
        let old = a.mate_mut(&p.id)?.clone();
        a.transaction(&format!("合致（{}）", kind.label()), |a| {
            let keeps = old.kind == kind && matches!(kind, MateKind::Distance | MateKind::Angle);
            let value = match p.value {
                None if keeps => old.value,
                None => default_value(a, kind, [&p.a, &p.b])?,
                given => given,
            };
            let mut mate = a.new_mate(kind, &p.a, &p.b, value, p.aligned)?;
            mate.suppressed = old.suppressed;
            mate.expr = expr;
            *a.mate_mut(&p.id)? = mate;
            Ok(())
        })?;
        if amend {
            a.history().merge_last();
        }
        self.state(&p.doc)
    }

    /// 付けたばかりの合致を取り消す。部品も、付ける前の位置に戻る。
    pub(super) fn asm_mate_cancel(&mut self, p: Item) -> Result<Reply<'_>> {
        let pending = self.is_pending(&p.doc, &p.id)?;
        self.pending_mates.remove(&p.doc);
        let a = self.ws.assembly(&p.doc)?;
        if pending {
            a.undo();
            a.history().drop_redo();
        } else if a.definition.mates.contains_key(&p.id) {
            a.transaction("合致を削除", |a| {
                a.delete(&p.id);
                Ok(())
            })?;
        }
        self.state(&p.doc)
    }

    pub(super) fn asm_edit(&mut self, p: EditMate) -> Result<Reply<'_>> {
        self.ws.assembly(&p.doc)?.transaction("合致を変更", |a| {
            let m = a.mate_mut(&p.id)?;
            if let Some(value) = p.value {
                (m.value, m.expr) = (Some(value), None);
            }
            if p.expr.is_some() {
                m.expr = mate_expr(m.kind, p.expr.as_deref())?;
            }
            m.aligned ^= p.flip.unwrap_or(false);
            m.suppressed = p.suppressed.unwrap_or(m.suppressed);
            Ok(())
        })?;
        self.state(&p.doc)
    }

    // ------------------------------------------------------------ 干渉チェック
    /// 部品どうしの干渉（食い込み。D56）。表示用のメッシュで調べる近似。
    pub(super) fn asm_interference(&mut self, p: Doc) -> Result<Interferences> {
        let a = self.ws.assembly(&p.doc)?;
        a.solve()?;
        let components: Vec<Component> = self.ws.leaves(&p.doc);
        let (mut checked, mut names, mut solids) = (0, Vec::new(), Vec::new());
        for c in components {
            let Some(mesh) = self.ws.mesh(&c.source) else {
                continue;
            };
            checked += 1;
            if !mesh.is_empty() {
                solids.push(mesh.triangles().map(|t| t.map(|p| c.place(p))).collect());
                names.push(c.id);
            }
        }
        let found = interference(&solids, GRID.0, GRID.1).into_iter();
        let mut interferences: Vec<Interference> = found
            .map(|(i, j, volume, (low, high))| Interference {
                a: names[i].clone(),
                b: names[j].clone(),
                volume,
                bbox: [low, high],
            })
            .collect();
        interferences.sort_by(|a, b| b.volume.total_cmp(&a.volume));
        Ok(Interferences {
            interferences,
            checked,
        })
    }
}
