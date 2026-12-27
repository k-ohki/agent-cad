//! アセンブリと合致。
//!
//! - 部品の姿勢 = 位置 (3) + 四元数 (4)。長さ 1 を拘束に入れるので、自由度は 6
//! - 合致はスケッチと同じソルバで解く（診断・ドラッグも共通）
//! - 合致の参照は (部品の ID, 形の名前)。名前はパートの永続名なので、パートを再生成しても維持される
//! - 向き（法線・軸が同じ向きか逆向きか）は 2 つの解の枝になる。解く前に部品を正しい側へ回しておき、解いた後に確かめて、
//!   違っていれば `flipped` として知らせる

mod geometry;
mod mates;
mod motion;
mod sequence;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use agentcad_core::kinds::{self, KindDef};
use agentcad_core::system::System;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use geometry::Geometry;
pub use mates::{Mate, MateKind, Ref};
pub use motion::{Lamp, Motion, MotionKind};
pub use sequence::Step;

use crate::error::{fail, Error, Result};
use crate::expr::{evaluate, evaluate_all, Values, Variables};
use crate::geom::{add, along, cross, distance, dot, norm, sub, unit, P3};
use crate::history::{History, Undoable};
use crate::kernel::Pose;
use crate::part::Body;
use crate::quat::{self, Quat};
use crate::tape::Tape;
use geometry::{perpendicular, unit_or_zero};
use mates::Residual;

/// 版は、面・エッジの名前の付け方を表す（パートと同じ。D154）。
pub const FORMAT: &str = "agentcad.assembly/2";

fn no_turn() -> Quat {
    quat::IDENTITY
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    /// 使っているパートかアセンブリ（開いている間は CAD データの ID、ファイルの中ではファイルの相対パス）。
    pub source: String,
    #[serde(default)]
    pub position: P3,
    #[serde(default = "no_turn")]
    pub rotation: Quat,
    #[serde(default)]
    pub fixed: bool,
    /// 画面に出さない（合致・干渉チェック・書き出しには入る）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// プーリーに掛けたテープなら、その通り道（D168）。形は [`crate::tape`] が作る。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tape: Option<Tape>,
}

impl Component {
    /// 姿勢の違いが、計算の丸めの分だけか。
    fn is_near(&self, other: &Component) -> bool {
        let size = other.position.iter().fold(1.0, |m: f64, v| m.max(v.abs()));
        let turns = self.rotation.iter().zip(&other.rotation);
        distance(self.position, other.position) <= 1e-9 * size
            && turns.into_iter().all(|(a, b)| (a - b).abs() <= 1e-9)
    }

    /// この部品の中の部品 `inner` を、この部品の外から見たもの（名前は `<この部品>/<中の部品>`）。
    pub fn within(&self, inner: &Component) -> Component {
        Component {
            id: format!("{}/{}", self.id, inner.id),
            source: inner.source.clone(),
            position: self.place(inner.position),
            rotation: quat::product(self.rotation, inner.rotation),
            fixed: self.fixed,
            hidden: self.hidden || inner.hidden,
            tape: None,
        }
    }

    /// 行ごとの 4×4 の姿勢。
    pub fn matrix(&self) -> Pose {
        let columns =
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| quat::rotate(self.rotation, e));
        let mut m = [[0.0, 0.0, 0.0, 1.0]; 4];
        for i in 0..3 {
            m[i] = [columns[0][i], columns[1][i], columns[2][i], self.position[i]];
        }
        m
    }

    /// 部品の座標の点をワールドの座標へ。
    pub fn place(&self, p: P3) -> P3 {
        add(self.position, quat::rotate(self.rotation, p))
    }

    /// 回転 `turn` を、点 `about` のまわりに加える。
    fn turn(&mut self, turn: Quat, about: P3) {
        self.position = add(about, quat::rotate(turn, sub(self.position, about)));
        self.rotation = quat::product(turn, self.rotation);
    }
}

/// 保存する内容。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    /// 最後に付けた合致の番号。
    pub seq: u64,
    #[serde(default)]
    pub variables: Variables,
    pub components: IndexMap<String, Component>,
    pub mates: IndexMap<String, Mate>,
    /// 手で動かすときの動き（D173）。
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub motions: IndexMap<String, Motion>,
    /// 手で動かすときの手順（D175）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sequence: Vec<Step>,
    /// 自由に動く部品と、その密度（g/cm³。D175）。
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub loose: IndexMap<String, f64>,
}

/// 解いた結果と診断。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Solved {
    /// ok / inconsistent
    pub status: &'static str,
    pub dof: usize,
    /// under / full / over
    pub state: &'static str,
    pub redundant: Vec<String>,
    pub conflicting: Vec<String>,
    /// 向きが指定と逆に収束した合致。
    pub flipped: Vec<String>,
    /// 部品ごとの残りの自由度（0〜6）。
    pub component_dof: IndexMap<String, usize>,
    /// 合致の ID / 変数の名前 → 式のエラー。
    pub expr_errors: IndexMap<String, String>,
}

/// 部品の元の CAD データの、今の形。
#[derive(Clone)]
pub enum Model {
    Part(Option<Body>),
    /// サブアセンブリ（D109）: 中の部品と、今の姿勢。
    Assembly(Vec<Component>),
}

impl Model {
    fn same(&self, other: &Model) -> bool {
        match (self, other) {
            (Model::Part(Some(a)), Model::Part(Some(b))) => Arc::ptr_eq(&a.shape, &b.shape),
            (Model::Part(None), Model::Part(None)) => true,
            (Model::Assembly(a), Model::Assembly(b)) => a == b,
            _ => false,
        }
    }
}

/// CAD データの ID → 今の形。
pub type Models = HashMap<String, Model>;

#[derive(Default)]
pub struct Assembly {
    pub definition: Definition,
    /// 部品の元の CAD データの今の形。作業場（`Workspace::assembly`）が、使う前に新しくする。
    pub models: Models,
    /// 合致の相手が以前の名前（書式の版が 1）のまま。作業場が、部品を開いたあとで書き換える。
    pub outdated: bool,
    /// 最後に落ち着かせた（[`Assembly::settle`]）ときの内容と形。
    settled: Option<(Definition, Models)>,
    variables: Values,
    expr_errors: IndexMap<String, String>,
    history: History<Definition>,
}

struct Build {
    system: System,
    /// 部品 → 位置・四元数の変数の始まり
    index: HashMap<String, usize>,
    /// 四元数の長さの拘束の数。この後に、`mates` の合致が並ぶ
    implicit: usize,
    mates: Vec<String>,
}

/// 「動かしてみる」の動き 1 つ（ワールドの座標）。
pub struct Joint {
    pub comp: String,
    pub origin: P3,
    pub direction: P3,
    /// 向きに沿って動く。でなければ、軸のまわりに回る。
    pub slides: bool,
}

/// 向きを合わせるために回す部品。
struct Movable {
    comp: String,
    /// 部品の側の向きと、相手の側の向き。
    direction: P3,
    other: P3,
    /// 回す中心。
    about: P3,
}

fn residual(name: &str) -> Result<&'static KindDef> {
    kinds::find(name).ok_or_else(|| Error(format!("合致の式 {name} がありません")))
}

/// 向きを `aligned` に合わせて比べる符号。
fn sense(m: &Mate) -> f64 {
    if m.aligned {
        1.0
    } else {
        -1.0
    }
}

/// 平面の合致（種類と法線）が残す、直線の動きの向き。
fn left_free(planes: &[(MateKind, P3)]) -> Option<P3> {
    let turned = |a: P3, b: P3| Some(cross(a, b)).filter(|n| norm(*n) > 0.05).map(unit);
    let first = planes.first()?.1;
    let along = planes.iter().find_map(|(_, n)| turned(first, *n))?;
    if planes.iter().all(|(_, n)| dot(*n, along).abs() < 0.05) {
        return Some(along);
    }
    let mut distances = planes
        .iter()
        .rev()
        .filter(|(kind, _)| *kind == MateKind::Distance);
    distances.next().map(|(_, n)| *n)
}

fn cos_between(a: P3, b: P3) -> f64 {
    dot(unit_or_zero(a), unit_or_zero(b)).clamp(-1.0, 1.0)
}

impl Assembly {
    // ------------------------------------------------------------ 見る
    pub fn component(&self, id: &str) -> Result<&Component> {
        let found = self.definition.components.get(id);
        found.ok_or_else(|| Error(format!("部品 {id} がありません")))
    }

    pub fn component_mut(&mut self, id: &str) -> Result<&mut Component> {
        let found = self.definition.components.get_mut(id);
        found.ok_or_else(|| Error(format!("部品 {id} がありません")))
    }

    pub fn mate_mut(&mut self, id: &str) -> Result<&mut Mate> {
        let found = self.definition.mates.get_mut(id);
        found.ok_or_else(|| Error(format!("合致 {id} がありません")))
    }

    /// 部品の座標での形。
    fn local(&self, (comp, name): &Ref) -> Result<Geometry> {
        self.find(&self.component(comp)?.source, name)
    }

    /// CAD データ `source` の中の形。サブアセンブリの中の部品の形は `<部品の ID>/<形の名前>`。
    fn find(&self, source: &str, name: &str) -> Result<Geometry> {
        let components = match self.models.get(source) {
            Some(Model::Part(body)) => return geometry::find(body.as_ref(), name),
            Some(Model::Assembly(components)) => components,
            None => fail!("CAD データ {source} は開かれていません"),
        };
        if let Some(own) = geometry::of_document(name) {
            return Ok(own);
        }
        let inside = |c: &Component| -> Option<usize> {
            name.strip_prefix(&c.id)?
                .starts_with('/')
                .then_some(c.id.len() + 1)
        };
        match components.iter().find_map(|c| Some((c, inside(c)?))) {
            Some((c, at)) => Ok(self.find(&c.source, &name[at..])?.placed(c.position, c.rotation)),
            None => fail!("{name} がサブアセンブリの中に見つかりません"),
        }
    }

    pub fn world(&self, r: &Ref) -> Result<Geometry> {
        let c = self.component(&r.0)?;
        Ok(self.local(r)?.placed(c.position, c.rotation))
    }

    /// 残差の種類と、その順に並べた参照。
    fn ordered<'a>(&self, m: &'a Mate) -> Result<(Residual, [&'a Ref; 2])> {
        let [a, b] = &m.refs;
        let (kind, swap) = Residual::plan(m.kind, &self.local(a)?, &self.local(b)?)?;
        Ok((kind, if swap { [b, a] } else { [a, b] }))
    }

    // ------------------------------------------------------------ 編集
    /// 部品の ID（`名前<番号>`）のうち、使われていないもの。
    pub fn free_id(&self, name: &str) -> String {
        let mut ids = (1..).map(|n| format!("{name}<{n}>"));
        let free = |id: &String| !self.definition.components.contains_key(id);
        ids.find(free).unwrap_or_default()
    }

    /// 部品を足す。一般的な 3D CAD と同じく、最初の部品は固定する（`fixed` で決めることもできる）。
    pub fn add(&mut self, id: &str, source: &str, position: P3, rotation: Quat, fixed: Option<bool>) {
        let components = &mut self.definition.components;
        let component = Component {
            id: id.into(),
            source: source.into(),
            position,
            rotation,
            fixed: fixed.unwrap_or(components.is_empty()),
            hidden: false,
            tape: None,
        };
        components.insert(id.into(), component);
    }

    /// 部品と、それに付いている合致を消す。合致・動きの ID なら、それだけ。
    pub fn delete(&mut self, id: &str) {
        let d = &mut self.definition;
        if d.mates.shift_remove(id).is_none() && d.components.shift_remove(id).is_some() {
            d.mates.retain(|_, m| !m.touches(id));
        }
        d.motions.shift_remove(id);
        self.prune_motions();
        self.prune_sequence();
    }

    /// 合致を作る（まだ入れない）。距離の側・角度の既定値は、今の配置から決める。
    pub fn new_mate(
        &self,
        kind: MateKind,
        a: &Ref,
        b: &Ref,
        value: Option<f64>,
        aligned: Option<bool>,
    ) -> Result<Mate> {
        if a.0 == b.0 {
            fail!("同じ部品同士は合致できません");
        }
        let mut m = Mate::new(kind, a.clone(), b.clone(), value);
        if kind == MateKind::Lock {
            let (ca, cb) = (self.component(&a.0)?, self.component(&b.0)?);
            let back = quat::inverse(ca.rotation);
            let relative = quat::product(back, cb.rotation);
            let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| quat::rotate(relative, e));
            let shift = quat::rotate(back, sub(cb.position, ca.position));
            m.refs = [(a.0.clone(), String::new()), (b.0.clone(), String::new())];
            m.data = Some([[shift].as_slice(), &axes].concat().concat());
            return Ok(m);
        }
        let (residual, [ra, rb]) = self.ordered(&m)?;
        let (ga, gb) = (self.world(ra)?, self.world(rb)?);
        let directions = ga.direction().zip(gb.direction());
        let along_same = directions.is_none_or(|(da, db)| dot(da, db) >= 0.0);
        m.aligned = match aligned {
            Some(aligned) => aligned,
            None if residual.is_oriented() => kind != MateKind::Coincident && along_same, // 面どうしは突き合わせる
            None => true,
        };
        if kind == MateKind::Distance && value.is_none() {
            fail!("distance には値が必要です");
        }
        if kind == MateKind::Tangent && gb.radius().is_none() {
            fail!("正接には円筒面が必要です");
        }
        if matches!(kind, MateKind::Distance | MateKind::Tangent) && residual.is_signed() {
            let height = dot(sub(gb.origin(), ga.origin()), ga.direction().unwrap_or_default());
            m.sign = if height >= 0.0 { 1.0 } else { -1.0 };
        }
        if let (MateKind::Angle, None, Some((da, db))) = (kind, value, directions) {
            m.value = Some(dot(da, db).clamp(-1.0, 1.0).acos().to_degrees());
        }
        Ok(m)
    }

    /// 合致を入れて、ID を返す。
    pub fn insert_mate(&mut self, mate: Mate) -> String {
        self.definition.seq += 1;
        let id = format!("Mate{}", self.definition.seq);
        self.definition.mates.insert(id.clone(), mate);
        id
    }

    /// 2 つの形に付けられる合致の種類と、既定の種類（一般的な 3D CAD の合致のポップアップ）。
    /// 既定: 円筒どうし → 同心、平面と円筒 → 正接、ほか → 一致（付けられなければ最初のもの）。
    pub fn mate_options(&self, a: &Ref, b: &Ref) -> Result<(Vec<MateKind>, MateKind)> {
        if a.0 == b.0 {
            fail!("同じ部品同士は合致できません");
        }
        let (ga, gb) = (self.local(a)?, self.local(b)?);
        let round = ga.radius().or(gb.radius()).is_some();
        let usable = |&k: &MateKind| match k {
            MateKind::Lock => true,
            MateKind::Tangent if !round => false,
            _ => Residual::plan(k, &ga, &gb).is_ok(),
        };
        let kinds: Vec<MateKind> = MateKind::ALL.into_iter().filter(usable).collect();
        let wanted = match (ga, gb) {
            (Geometry::Axis { .. }, Geometry::Axis { .. }) => MateKind::Concentric,
            _ if kinds.contains(&MateKind::Tangent) => MateKind::Tangent,
            _ => MateKind::Coincident,
        };
        let default = if kinds.contains(&wanted) { wanted } else { kinds[0] };
        Ok((kinds, default))
    }

    /// 今の配置での、2 つの形の距離と、角度（度。向きのある形どうしだけ）。距離・角度の合致の初期値。
    pub fn measure(&self, a: &Ref, b: &Ref) -> Result<(f64, Option<f64>)> {
        use Geometry::{Axis, Plane, Point};
        let (ga, gb) = (self.world(a)?, self.world(b)?);
        let between = sub(gb.origin(), ga.origin());
        let length = match (ga, gb) {
            (Plane { normal, .. }, _) | (_, Plane { normal, .. }) => dot(between, unit_or_zero(normal)).abs(),
            (Point(_), Point(_)) => norm(between),
            (Axis { direction, .. }, _) | (_, Axis { direction, .. }) => {
                let d = unit_or_zero(direction);
                norm(along(between, d, -dot(between, d)))
            }
        };
        let directions = ga.direction().zip(gb.direction());
        Ok((
            length,
            directions.map(|(a, b)| cos_between(a, b).acos().to_degrees()),
        ))
    }

    // ------------------------------------------------------------ 解く
    fn build(&self) -> Result<Build> {
        let mut system = System::new();
        let mut index = HashMap::new();
        for (id, c) in &self.definition.components {
            index.insert(id.clone(), system.x.len());
            for v in c.position.into_iter().chain(c.rotation) {
                system.add_param(v, c.fixed);
            }
        }
        let start = |id: &str| {
            index
                .get(id)
                .copied()
                .ok_or_else(|| Error(format!("部品 {id} がありません")))
        };
        let unit_length = residual("mate.quat_norm")?;
        for (id, c) in &self.definition.components {
            if !c.fixed {
                let i = start(id)?;
                system.add(unit_length, (i + 3..i + 7).collect(), vec![]);
            }
        }
        let implicit = system.n_constraints();
        let mut mates = Vec::new();
        for (id, m) in self.definition.mates.iter().filter(|(_, m)| !m.suppressed) {
            mates.push(id.clone());
            let pose = |comp: &str| start(comp).map(|i| i..i + 7);
            if m.kind == MateKind::Lock {
                let variables = pose(&m.refs[0].0)?.chain(pose(&m.refs[1].0)?).collect();
                system.add(
                    residual("mate.lock")?,
                    variables,
                    m.data.clone().unwrap_or_default(),
                );
                continue;
            }
            let (kind, [ra, rb]) = self.ordered(m)?;
            let (a, b) = (self.local(ra)?, self.local(rb)?);
            let (u, w) = a.direction().map(perpendicular).unwrap_or_default();
            let value = m.value.unwrap_or(0.0);
            let offset = match m.kind {
                MateKind::Distance if kind.is_signed() => m.sign * value,
                MateKind::Distance => value,
                MateKind::Tangent => m.sign * b.radius().unwrap_or(0.0),
                MateKind::Angle => value.to_radians().cos(),
                _ => 0.0,
            };
            let direction = |g: &Geometry| g.direction().map(unit).unwrap_or_default();
            let mut constants = [a.origin(), direction(&a), u, w, b.origin(), direction(&b)].concat();
            constants.extend([sense(m), offset]);
            let variables = pose(&ra.0)?.chain(pose(&rb.0)?).collect();
            system.add(residual(kind.name())?, variables, constants);
            // 部品が原点の近くでも形が大きいと、変数だけで決めた許容誤差は厳しすぎて解けない扱いになる（D70）
            let far = a.origin().into_iter().chain(b.origin());
            system.length_scale = far.fold(system.length_scale, |s, v| s.max(v.abs()));
        }
        let l = system.length_scale;
        system.param_scale = [l, l, l, 1.0, 1.0, 1.0, 1.0].repeat(self.definition.components.len());
        Ok(Build {
            system,
            index,
            implicit,
            mates,
        })
    }

    fn write_back(&mut self, b: &Build) {
        for (id, c) in &mut self.definition.components {
            let x = &b.system.x[b.index[id]..];
            c.position = [x[0], x[1], x[2]];
            c.rotation = quat::normalized([x[3], x[4], x[5], x[6]]);
        }
    }

    /// 向きが指定と逆になっている合致。
    fn misaligned(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for (id, m) in &self.definition.mates {
            if m.suppressed || m.kind == MateKind::Lock {
                continue;
            }
            let (kind, [a, b]) = self.ordered(m)?;
            if !kind.is_oriented() {
                continue;
            }
            let directions = self.world(a)?.direction().zip(self.world(b)?.direction());
            if directions.is_some_and(|(da, db)| dot(da, db) * sense(m) < 0.0) {
                out.push(id.clone());
            }
        }
        Ok(out)
    }

    /// 合致 `m` の向きを合わせるために回す部品。b を先に選び、どちらも固定なら None。
    fn movable(&self, m: &Mate) -> Result<Option<Movable>> {
        let (_, [ra, rb]) = self.ordered(m)?;
        let (a, b) = (self.world(ra)?, self.world(rb)?);
        let Some((da, db)) = a.direction().zip(b.direction()) else {
            return Ok(None);
        };
        let of = |r: &Ref, direction, other, about: &Geometry| Movable {
            comp: r.0.clone(),
            direction,
            other,
            about: about.origin(),
        };
        Ok(if !self.component(&rb.0)?.fixed {
            Some(of(rb, db, da, &b))
        } else if !self.component(&ra.0)?.fixed {
            Some(of(ra, da, db, &a))
        } else {
            None
        })
    }

    /// 向きが逆の合致について、動かせる側の部品を、最小の回転で正しい側へ回す（初期値づくり）。
    fn align_first(&mut self) -> Result<()> {
        for id in self.misaligned()? {
            let m = &self.definition.mates[&id];
            let Some(part) = self.movable(m)? else { continue };
            let (from, to) = (part.direction, part.other.map(|v| v * sense(m)));
            let axis = cross(from, to);
            let sin = norm(axis);
            let turn = match sin < 1e-9 {
                true => quat::about(perpendicular(from).0, 180.0), // 真逆: 垂直な軸のまわりに半回転
                false => quat::about(axis, sin.atan2(dot(from, to)).to_degrees()),
            };
            self.component_mut(&part.comp)?.turn(turn, part.about);
        }
        Ok(())
    }

    /// 残差の傾きがほぼ 0 の向き（平行にしたいのに直角、角度を付けたいのに平行など）にある部品を、求める向きへ回す。
    /// ソルバは傾きをたどるので、そこからは動けない。まっすぐ置いた部品どうしで、よく起きる。
    fn leave_flat_spots(&mut self) -> Result<bool> {
        const NEAR: f64 = 0.05;
        let mut turned = false;
        let ids: Vec<String> = self.definition.mates.keys().cloned().collect();
        for id in ids {
            let m = &self.definition.mates[&id];
            if m.suppressed || m.kind == MateKind::Lock {
                continue;
            }
            let Some(part) = self.movable(m)? else { continue };
            let cos = cos_between(part.other, part.direction);
            let Some(wanted) = self.ordered(m)?.0.wanted_cos(m, cos) else {
                continue;
            };
            let level = norm(cross(unit(part.other), unit(part.direction))) < NEAR; // 平行か真逆
            let stuck = if wanted.abs() == 1.0 {
                cos.abs() < NEAR
            } else {
                level
            };
            if !stuck || (cos - wanted).abs() < 1e-6 {
                continue;
            }
            let axis = match level {
                true => self.hinge(&id, &part)?,
                false => cross(part.other, part.direction),
            };
            let turn = quat::about(axis, (wanted.acos() - cos.acos()).to_degrees());
            self.component_mut(&part.comp)?.turn(turn, part.about);
            turned = true;
        }
        Ok(turned)
    }

    /// 平行な 2 つの向きに角度を付けるときの軸。部品がほかの合致で回れる軸（扉のヒンジ）があれば、それを選ぶ。
    fn hinge(&self, id: &str, part: &Movable) -> Result<P3> {
        let others = self.definition.mates.iter().filter(|(other, m)| {
            let directed = !m.suppressed && m.kind != MateKind::Lock;
            directed && *other != id && m.touches(&part.comp)
        });
        for (_, m) in others {
            let Some(found) = self.world(&m.refs[0])?.direction() else {
                continue;
            };
            if cos_between(found, part.other).abs() < 1e-3 {
                return Ok(found);
            }
        }
        Ok(perpendicular(part.other).0)
    }

    /// 前に落ち着かせてから内容か部品の形が変わっていれば、解き直す（ほかのアセンブリの部品として使うとき）。
    pub fn settle(&mut self) {
        let same = |(definition, models): &(Definition, Models)| {
            let used = self.definition.components.values().map(|c| &c.source);
            let mut pairs = used.map(|s| (self.models.get(s), models.get(s)));
            *definition == self.definition
                && pairs.all(|pair| matches!(pair, (Some(a), Some(b)) if a.same(b)))
        };
        if !self.settled.as_ref().is_some_and(same) {
            let _ = self.solve(); // 解けなければ、姿勢はそのまま
            self.settled = Some((self.definition.clone(), self.models.clone()));
        }
    }

    /// 変数の値とエラー。
    pub fn variables(&self) -> &Values {
        &self.variables
    }

    /// 合致を解いて部品の姿勢を新しくする。解けない・参照が無いときは、姿勢を変えない。
    pub fn solve(&mut self) -> Result<Solved> {
        self.apply_exprs();
        let before = self.definition.components.clone();
        let solved = self.solve_or_turn(&before);
        let ok = matches!(solved, Ok((_, true)));
        // 計算の丸めの分しか動いていないなら、元のまま（開いただけで「変更あり」になる）
        let still = |(a, b): (&Component, &Component)| a.is_near(b);
        if !ok
            || self
                .definition
                .components
                .values()
                .zip(before.values())
                .all(still)
        {
            self.definition.components = before;
        }
        self.diagnosed(solved?.0, ok)
    }

    /// 解く。解けないときに返すのは、解き始めの状態（診断に使う）。
    fn solve_or_turn(&mut self, before: &IndexMap<String, Component>) -> Result<(Build, bool)> {
        let first = self.try_solve()?;
        if first.1 {
            return Ok(first);
        }
        self.definition.components = before.clone();
        if self.leave_flat_spots()? {
            let start = self.definition.components.clone();
            let second = self.try_solve()?;
            if second.1 {
                return Ok(second);
            }
            self.definition.components = start;
        }
        Ok((self.build()?, false))
    }

    fn try_solve(&mut self) -> Result<(Build, bool)> {
        // 大きく回す（扉を一度に 90° 開く）と 300 回ほどかかる（D70）
        const MAX_ITERATIONS: usize = 500;
        self.align_first()?;
        let mut b = self.build()?;
        let ok = b.system.solve(MAX_ITERATIONS, &BTreeMap::new(), 1.0).ok;
        if ok {
            self.write_back(&b);
        }
        Ok((b, ok))
    }

    /// 部品を指定した位置へ引っ張る（合致で許される方向にだけ動く）。
    pub fn drag(&mut self, comp: &str, position: P3) -> Result<()> {
        self.component(comp)?;
        let mut b = self.build()?;
        let start = b.index[comp];
        let targets = position
            .into_iter()
            .enumerate()
            .map(|(k, v)| (start + k, v))
            .collect();
        b.system.drag(&targets, 100);
        self.write_back(&b);
        Ok(())
    }

    /// `comp` と、合致でたどってつながっている部品。配置では、いっしょに動く（D162）。
    pub fn connected(&self, comp: &str) -> Result<Vec<String>> {
        let mut found = vec![self.component(comp)?.id.clone()];
        let mut next = 0;
        while next < found.len() {
            let at = found[next].clone();
            let mates = self
                .definition
                .mates
                .values()
                .filter(|m| !m.suppressed && m.touches(&at));
            for (id, _) in mates.flat_map(|m| &m.refs) {
                if !found.contains(id) {
                    found.push(id.clone());
                }
            }
            next += 1;
        }
        Ok(found)
    }

    /// 部品を、点 `about` のまわりに `turn` だけ回してから `shift` だけ動かす。つながっている部品も、互いの位置を保って動くので、
    /// 合致は解き直さなくても成り立つ。固定した部品につながっていれば断る。
    pub fn place(&mut self, comp: &str, turn: Quat, about: P3, shift: P3) -> Result<()> {
        let group = self.connected(comp)?;
        for id in &group {
            if !self.component(id)?.fixed {
                continue;
            }
            if id == comp {
                fail!("{id} は固定されています。固定を外すと配置できます");
            }
            fail!("{comp} は、合致で固定の部品 {id} につながっているので配置できません");
        }
        for id in &group {
            let c = self.component_mut(id)?;
            c.turn(turn, about);
            c.position = add(c.position, shift);
        }
        Ok(())
    }

    fn apply_exprs(&mut self) {
        self.variables = evaluate_all(&self.definition.variables);
        let found = &self.variables;
        self.expr_errors = found.errors.clone();
        for (id, m) in &mut self.definition.mates {
            let Some(text) = &m.expr else { continue };
            let value = evaluate(text, &mut |name| match found.values.get(name) {
                Some(&value) => Ok(value),
                None if found.errors.contains_key(name) => fail!("変数 {name} がエラーです"),
                None => fail!("{name} は未定義です"),
            });
            match value {
                Ok(value) => m.value = Some(value),
                Err(e) => {
                    self.expr_errors.insert(id.clone(), e.0); // 値は前のまま
                }
            }
        }
    }

    fn diagnosed(&self, mut b: Build, ok: bool) -> Result<Solved> {
        let found = b.system.diagnose();
        let explicit = |numbers: &[usize]| -> Vec<String> {
            let mine = numbers.iter().filter_map(|i| i.checked_sub(b.implicit));
            mine.map(|i| b.mates[i].clone()).collect()
        };
        let free = |(id, c): (&String, &Component)| {
            let start = b.index[id];
            let variables: Vec<usize> = (start..start + 7).collect();
            (id.clone(), if c.fixed { 0 } else { found.dof_of(&variables) })
        };
        Ok(Solved {
            status: if ok { "ok" } else { "inconsistent" },
            dof: found.dof,
            state: found.state(),
            redundant: explicit(&found.redundant),
            conflicting: explicit(&found.conflicting),
            flipped: if ok { self.misaligned()? } else { vec![] },
            component_dof: self.definition.components.iter().map(free).collect(),
            expr_errors: self.expr_errors.clone(),
        })
    }

    /// 「動かしてみる」で動かせる向き（D70・D111）: 固定されていない部品ごとに、ありそうな動きから順に並べる。
    /// - 同心の合致があれば、相手の軸のまわりの回転と、軸に沿った動き。回り止め（軸と平行でない平面の合致）があれば沿った動きが先
    /// - 無ければ、平面の一致・距離の合致が残す直線の動き（引き出し）。3 方向とも止まっているなら、最後に付けた距離の向き
    pub fn joints(&self) -> Result<Vec<Joint>> {
        let mut out = Vec::new();
        for (id, _) in self.definition.components.iter().filter(|(_, c)| !c.fixed) {
            let mates = self.definition.mates.values();
            out.extend(self.joints_left(id, mates.filter(|m| !m.suppressed && m.touches(id)))?);
        }
        Ok(out)
    }

    /// 部品 `id` に付いた `mates` が残している動き。
    fn joints_left<'a>(&self, id: &str, mates: impl Iterator<Item = &'a Mate>) -> Result<Vec<Joint>> {
        let (mut axis, mut planes) = (None, Vec::new());
        for m in mates {
            let other = &m.refs[usize::from(m.refs[0].0 == id)];
            match (m.kind, self.world(other)) {
                (MateKind::Concentric, Ok(g)) if axis.is_none() => {
                    axis = Some((g.origin(), unit_or_zero(g.direction().unwrap_or_default())));
                }
                (
                    MateKind::Coincident | MateKind::Distance | MateKind::Parallel,
                    Ok(Geometry::Plane { normal, .. }),
                ) => planes.push((m.kind, unit_or_zero(normal))),
                (_, Err(e)) if m.kind != MateKind::Lock => return Err(e),
                _ => {}
            }
        }
        let joint = |origin, direction, slides| Joint {
            comp: id.into(),
            origin,
            direction,
            slides,
        };
        if let Some((origin, direction)) = axis {
            let held = planes.iter().any(|(_, n)| dot(*n, direction).abs() < 0.9);
            return Ok([held, !held]
                .map(|slides| joint(origin, direction, slides))
                .into());
        }
        planes.retain(|(kind, _)| *kind != MateKind::Parallel);
        let at = self.component(id)?.position;
        let free = left_free(&planes).map(|direction| joint(at, direction, true));
        Ok(free.into_iter().collect())
    }

    // ------------------------------------------------------------ 保存
    pub fn to_value(&self) -> Value {
        definition_value(&self.definition)
    }

    pub fn from_value(value: Value) -> Result<Assembly> {
        let outdated = value["format"] != FORMAT;
        let definition: Definition =
            serde_json::from_value(value).map_err(|e| Error(format!("アセンブリの定義が読めません: {e}")))?;
        for (id, m) in &definition.mates {
            if let Some((comp, _)) = m
                .refs
                .iter()
                .find(|(c, _)| !definition.components.contains_key(c))
            {
                fail!("アセンブリの定義が読めません: {id} の部品 {comp} がありません");
            }
        }
        Ok(Assembly {
            definition,
            outdated,
            ..Assembly::default()
        })
    }
}

/// 保存する形。
pub fn definition_value(d: &Definition) -> Value {
    let mut out = serde_json::json!({ "format": FORMAT });
    if let (Value::Object(out), Ok(Value::Object(own))) = (&mut out, serde_json::to_value(d)) {
        out.extend(own);
    }
    out
}

impl Undoable for Assembly {
    type Snapshot = Definition;

    fn past(&self) -> &History<Definition> {
        &self.history
    }

    fn history(&mut self) -> &mut History<Definition> {
        &mut self.history
    }

    fn snapshot(&self) -> Definition {
        self.definition.clone()
    }

    fn restore(&mut self, snapshot: Definition) {
        self.definition = snapshot;
    }

    /// 参照が無くて解けないときは、姿勢をそのままにする（理由は、状態を返すときにもう一度解いて知らせる）。
    fn changed(&mut self) {
        let _ = self.solve();
    }
}

#[cfg(test)]
mod tests;
