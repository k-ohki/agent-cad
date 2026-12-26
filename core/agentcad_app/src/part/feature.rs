//! フィーチャーの定義: 保存できるパラメータだけを持ち、[`Behavior::build`] で結果を作る。
//! 依存関係は [`Behavior::deps`] で宣言する。再生成（document.rs）はこれを使って、作り直すものを決める。
//!
//! 数値のパラメータ（寸法）は式で書け、ほかから `<ID>.<名前>` で参照できる。それ以外の設定は [`Info::options`] に書く。

use std::collections::BTreeSet;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::context::{Context, Output};
use super::features::{
    ChamferFeature, CircularPatternFeature, DraftFeature, ExtrudeFeature, FilletFeature, HoleFeature,
    ImportFeature, LinearPatternFeature, LoftFeature, MirrorFeature, PlaneFeature, RevolveFeature,
    RibFeature, ShellFeature, SketchFeature, SweepFeature,
};
use crate::error::{fail, Error, Result};
use crate::expr::evaluate;
use crate::frame::FrameFeature;
use crate::geom::{Placement, P3};
use crate::kernel::Made;
use crate::naming::Topo;
use crate::wire::WireFeature;

/// 平面の参照（保存する形は `{"plane": "Front"}` など）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaneRef {
    /// 標準の平面
    Plane(String),
    /// 平らな面の永続名
    Face(String),
    /// 参照平面のフィーチャーの ID
    Feature(String),
}

impl PlaneRef {
    pub fn feature(&self) -> Option<&str> {
        match self {
            PlaneRef::Feature(id) => Some(id),
            _ => None,
        }
    }

    pub fn is_face(&self) -> bool {
        matches!(self, PlaneRef::Face(_))
    }
}

/// 向き・軸の参照。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirRef {
    /// X / Y / Z
    Axis(String),
    /// 直線のエッジの永続名
    Edge(String),
    /// 円筒面の永続名（軸だけ）
    Face(String),
}

/// 直前のボディとの合わせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Add,
    Cut,
    /// 重なった所だけを残す（D116）。
    Common,
    New,
}

impl Op {
    /// パターン・ミラーで繰り返せる操作か。共通部分は、元の範囲しか残っていないので繰り返せない。
    pub fn repeatable(self) -> Option<Op> {
        (self != Op::Common).then_some(self)
    }
}

pub type Choices = &'static [(&'static str, &'static str)];

pub const OPS: Choices = &[
    ("add", "追加（和）"),
    ("cut", "カット（差）"),
    ("common", "共通部分（積）"),
    ("new", "新しいボディ"),
];

/// 数値以外の設定の種類。画面の出し方と、値の検査に使う。
#[derive(Clone, Copy, Debug)]
pub enum OptionKind {
    /// 選択肢（値, 画面の名前）
    Choice(Choices),
    Bool,
    Plane,
    Dir,
    /// 省略できる向き
    DirOptional,
    /// 回転軸
    Axis,
    /// 元のフィーチャー
    Seeds,
    Faces,
    Edges,
    /// ツリーで前にあるスケッチ
    Sketch,
    /// ツリーで前にあるスケッチのいくつか（順に意味がある）
    Sketches,
}

impl OptionKind {
    /// 画面での入力のしかた。
    pub fn name(self) -> &'static str {
        match self {
            OptionKind::Choice(_) | OptionKind::Sketch => "choice",
            OptionKind::Bool => "bool",
            OptionKind::Plane => "plane",
            OptionKind::Dir => "dir",
            OptionKind::DirOptional => "dir?",
            OptionKind::Axis => "axis",
            OptionKind::Seeds => "seeds",
            OptionKind::Sketches => "sketches",
            OptionKind::Faces => "faces",
            OptionKind::Edges => "edges",
        }
    }
}

/// 種類ごとに決まっていること。
pub struct Info {
    /// 画面に出す種類の名前。
    pub label: &'static str,
    /// ID・名前の頭（"Extrude" → Extrude1, Extrude2, …）。
    pub default_name: &'static str,
    pub options: &'static [(&'static str, OptionKind)],
    /// 設定・寸法の画面の名前を、この種類だけ変えるとき。
    pub option_labels: &'static [(&'static str, &'static str)],
    /// ボディを出力するか。
    pub makes_body: bool,
}

impl Info {
    pub const fn new(label: &'static str, default_name: &'static str) -> Info {
        Info {
            label,
            default_name,
            options: &[],
            option_labels: &[],
            makes_body: true,
        }
    }

    pub fn option(&self, key: &str) -> Option<OptionKind> {
        self.options
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, kind)| *kind)
    }
}

/// 種類ごとの実装。`id` はこのフィーチャーの ID（面の名前の頭になる）。
pub trait Behavior {
    fn info(&self) -> &'static Info;

    /// 寸法（数値のパラメータ）。[`dims!`] で書く。
    fn dims(&self) -> Vec<(&str, f64)> {
        vec![]
    }

    fn dim_mut(&mut self, _key: &str) -> Option<&mut f64> {
        None
    }

    /// 名前で参照しているほかのフィーチャーの ID。
    fn deps(&self) -> BTreeSet<&str> {
        BTreeSet::new()
    }

    /// 直前のボディを使うか（使うなら、ボディが変わったときに作り直す）。
    fn uses_body(&self) -> bool {
        self.info().makes_body
    }

    /// 今の設定では使わない寸法（画面に出さない）。
    fn hidden_dims(&self) -> Vec<&'static str> {
        vec![]
    }

    /// 設定 `key` を変えた後に呼ばれる。連動して書き換えた寸法の名前（式は外れる）を返す。
    fn option_changed(&mut self, _key: &str) -> Vec<&'static str> {
        vec![]
    }

    /// 寸法 `key` を画面から直した後に呼ばれる。
    fn dim_edited(&mut self, _key: &str) {}

    /// 結果を作る。スケッチだけは、解いた形を自分の定義に書き戻す。
    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output>;

    /// 寸法の名前と、3D で測っている 2 点（画面で寸法線にする。D88）。入れないものは文字だけになる。
    /// `ctx` は直前の形、`own` は自分の結果。
    fn dimension_lines(&self, _ctx: &Context, _own: &Output) -> Result<Vec<(&str, [P3; 2])>> {
        Ok(vec![])
    }

    /// パターン・ミラーの元になれるものは、ボディとの合わせ方。
    fn tool_op(&self) -> Option<Op> {
        None
    }

    /// ボディに合わせる前の形（置き直したもの）。穴は位置ごとに 1 つ。
    fn tools(&self, _ctx: &Context, _placement: Option<&Placement>) -> Result<Vec<Made>> {
        fail!("パターンにできない種類です")
    }

    /// パターン・ミラーの元のフィーチャーの ID。
    fn seeds(&self) -> &[String] {
        &[]
    }
}

/// [`Behavior::dims`] と [`Behavior::dim_mut`] を、フィールドの名前から書く。
macro_rules! dims {
    ($($field:ident),+) => {
        fn dims(&self) -> Vec<(&str, f64)> {
            vec![$((stringify!($field), self.$field)),+]
        }

        fn dim_mut(&mut self, key: &str) -> Option<&mut f64> {
            $(if key == stringify!($field) {
                return Some(&mut self.$field);
            })+
            None
        }
    };
}
pub(crate) use dims;

macro_rules! kinds {
    ($($name:ident($feature:ident)),+ $(,)?) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "type", content = "params", rename_all = "lowercase")]
        pub enum Kind {
            $($name($feature)),+
        }

        impl Kind {
            fn behavior(&self) -> &(dyn Behavior + 'static) {
                match self { $(Kind::$name(f) => f),+ }
            }

            fn behavior_mut(&mut self) -> &mut (dyn Behavior + 'static) {
                match self { $(Kind::$name(f) => f),+ }
            }
        }

        $(impl From<$feature> for Kind {
            fn from(f: $feature) -> Kind {
                Kind::$name(f)
            }
        })+
    };
}

kinds! {
    Sketch(SketchFeature),
    Extrude(ExtrudeFeature),
    Revolve(RevolveFeature),
    Sweep(SweepFeature),
    Loft(LoftFeature),
    Rib(RibFeature),
    Hole(HoleFeature),
    Fillet(FilletFeature),
    Chamfer(ChamferFeature),
    Shell(ShellFeature),
    Draft(DraftFeature),
    Plane(PlaneFeature),
    LPattern(LinearPatternFeature),
    CPattern(CircularPatternFeature),
    Mirror(MirrorFeature),
    Import(ImportFeature),
    Wire(WireFeature),
    Frame(FrameFeature),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub id: String,
    pub name: String,
    pub suppressed: bool,
    /// 寸法の名前 → 式。再生成のときに評価して、寸法を上書きする。スケッチの寸法の式は拘束が持つ。
    pub exprs: IndexMap<String, String>,
    pub kind: Kind,
}

/// 種類ごとの実装をそのまま呼べるようにする（`feature.deps()` など）。
impl std::ops::Deref for Feature {
    type Target = dyn Behavior;

    fn deref(&self) -> &(dyn Behavior + 'static) {
        self.kind.behavior()
    }
}

impl std::ops::DerefMut for Feature {
    fn deref_mut(&mut self) -> &mut (dyn Behavior + 'static) {
        self.kind.behavior_mut()
    }
}

impl Feature {
    /// ID・名前は、CAD データに入れるとき（`PartDocument::add`）に決まる。
    pub fn new(kind: impl Into<Kind>) -> Feature {
        Feature {
            id: String::new(),
            name: String::new(),
            suppressed: false,
            exprs: IndexMap::new(),
            kind: kind.into(),
        }
    }

    /// 種類の名前（保存・API で使う）。
    pub fn type_name(&self) -> &'static str {
        match &self.kind {
            Kind::Sketch(_) => "sketch",
            Kind::Extrude(_) => "extrude",
            Kind::Revolve(_) => "revolve",
            Kind::Sweep(_) => "sweep",
            Kind::Loft(_) => "loft",
            Kind::Rib(_) => "rib",
            Kind::Hole(_) => "hole",
            Kind::Fillet(_) => "fillet",
            Kind::Chamfer(_) => "chamfer",
            Kind::Shell(_) => "shell",
            Kind::Draft(_) => "draft",
            Kind::Plane(_) => "plane",
            Kind::LPattern(_) => "lpattern",
            Kind::CPattern(_) => "cpattern",
            Kind::Mirror(_) => "mirror",
            Kind::Import(_) => "import",
            Kind::Wire(_) => "wire",
            Kind::Frame(_) => "frame",
        }
    }

    pub fn sketch(&self) -> Option<&SketchFeature> {
        match &self.kind {
            Kind::Sketch(s) => Some(s),
            _ => None,
        }
    }

    pub fn sketch_mut(&mut self) -> Option<&mut SketchFeature> {
        match &mut self.kind {
            Kind::Sketch(s) => Some(s),
            _ => None,
        }
    }

    /// 名前のほかは同じか（名前を変えても作り直さない）。
    pub(super) fn builds_like(&self, other: &Feature) -> bool {
        (&self.id, self.suppressed, &self.exprs) == (&other.id, other.suppressed, &other.exprs)
            && self.kind == other.kind
    }

    /// 寸法の式を評価して、寸法を上書きする。`lookup` は変数と、前のフィーチャーの寸法を引く。
    pub(super) fn apply_exprs(&mut self, lookup: &mut dyn FnMut(&str) -> Result<f64>) -> Result<()> {
        if let Kind::Sketch(sketch) = &mut self.kind {
            return sketch.apply_exprs(&self.id, lookup);
        }
        for (key, text) in &self.exprs {
            let Some(dim) = self.kind.behavior_mut().dim_mut(key) else {
                fail!("パラメータ {key} がありません");
            };
            *dim = evaluate(text, lookup)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------ 設定
    fn params(&self) -> Value {
        let mut whole = serde_json::to_value(&self.kind).unwrap_or_default();
        whole["params"].take()
    }

    /// 設定（[`Info::options`] の名前）の値。
    pub fn option(&self, key: &str) -> Value {
        match (self.params()[key].take(), self.info().option(key)) {
            // 既定のままの設定は、書き出しで省くことがある
            (Value::Null, Some(OptionKind::Bool)) => json!(false),
            (value, _) => value,
        }
    }

    /// 設定を変える。形の合わない値は断る。
    pub fn set_option(&mut self, key: &str, value: Value) -> Result<()> {
        let mut params = self.params();
        params[key] = value;
        self.kind = kind_from(self.type_name(), params)?;
        for dim in self.option_changed(key) {
            self.exprs.shift_remove(dim);
        }
        Ok(())
    }

    /// 覚えている面・エッジの名前（スケッチの中の参照も）を `rename` で書き換える。`None` ならそのまま。
    pub(super) fn rename_references(&mut self, rename: impl Fn(Topo, &str) -> Option<String>) -> Result<()> {
        if let Kind::Sketch(sketch) = &mut self.kind {
            sketch.rename_references(rename);
            return Ok(());
        }
        let change = |topo: Topo, value: &mut Value| {
            if let Some(new) = value.as_str().and_then(|old| rename(topo, old)) {
                *value = new.into();
            }
        };
        let mut params = self.params();
        for (key, kind) in self.info().options {
            let value = &mut params[*key];
            match kind {
                OptionKind::Faces | OptionKind::Edges => {
                    let topo = match kind {
                        OptionKind::Faces => Topo::Face,
                        _ => Topo::Edge,
                    };
                    let list = value.as_array_mut().into_iter().flatten();
                    list.for_each(|name| change(topo, name));
                }
                OptionKind::Plane | OptionKind::Dir | OptionKind::DirOptional | OptionKind::Axis => {
                    for (field, topo) in [("face", Topo::Face), ("edge", Topo::Edge)] {
                        if let Some(name) = value.get_mut(field) {
                            change(topo, name);
                        }
                    }
                }
                _ => {}
            }
        }
        self.kind = kind_from(self.type_name(), params)?;
        Ok(())
    }

    // ------------------------------------------------------------ 保存
    pub fn to_value(&self) -> Value {
        let mut params = serde_json::Map::new();
        params.insert("exprs".into(), json!(self.exprs));
        if let Value::Object(own) = self.params() {
            params.extend(own);
        }
        json!({
            "type": self.type_name(),
            "id": self.id,
            "name": self.name,
            "suppressed": self.suppressed,
            "params": params,
        })
    }

    pub fn from_value(value: Value) -> Result<Feature> {
        #[derive(Deserialize)]
        struct Saved {
            r#type: String,
            id: String,
            name: String,
            #[serde(default)]
            suppressed: bool,
            params: Value,
        }
        let unreadable = |e| Error(format!("フィーチャーの定義が読めません: {e}"));
        let mut saved: Saved = serde_json::from_value(value).map_err(unreadable)?;
        let exprs = match saved.params.as_object_mut().and_then(|p| p.shift_remove("exprs")) {
            Some(exprs) => serde_json::from_value(exprs).map_err(unreadable)?,
            None => IndexMap::new(),
        };
        Ok(Feature {
            kind: kind_from(&saved.r#type, saved.params)?,
            id: saved.id,
            name: saved.name,
            suppressed: saved.suppressed,
            exprs,
        })
    }
}

fn kind_from(kind: &str, params: Value) -> Result<Kind> {
    let whole = json!({"type": kind, "params": params});
    let kind = serde_json::from_value(whole).map_err(|e| Error(format!("{kind} の設定が読めません: {e}")))?;
    if let Kind::Sketch(s) = &kind {
        s.sketch.check()?;
    }
    if let Kind::Wire(w) = &kind {
        w.wire.check().map_err(Error)?;
    }
    Ok(kind)
}
