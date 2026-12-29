//! 作業場: 開いている CAD データとカーネルの管理。API はここを通して CAD データを扱う。
//!
//! 保存は USD（.usda、[`crate::usd`]）。旧形式（.ucpart / .ucasm の JSON）は開くことだけできる（D32）。
//! メッシュ・STEP のファイルは「開く」で取り込み、`export` で書き出す（[`crate::exchange`]）。

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use indexmap::{IndexMap, IndexSet};
use serde::Serialize;
use serde_json::Value;

use crate::assembly::{self, Assembly, Component, Model, Models};
use crate::display::DisplayMesh;
use crate::drawing::{self, Drawing};
use crate::error::{fail, Error, Result};
use crate::exchange::is_step_file;
use crate::history::Undoable;
use crate::kernel::{Detail, Kernel, Shape};
use crate::meshio::is_mesh_file;
use crate::naming::Topo;
use crate::part::{self, Body, PartDocument};
use crate::paths::{
    absolute_path, extension, file_name, folder, is_same, join, relative, stem, without_extension,
};
use crate::recovery::Copy;
use crate::screen::ScreenBoard;
use crate::usd;

const USD: &str = "usda";
/// 並列に再生成するパートの数の上限（多いほどメモリを使う）。
const MAX_WORKERS: usize = 8;

pub enum Document {
    Part(Box<PartDocument>),
    Assembly(Box<Assembly>),
    Drawing(Box<Drawing>),
}

/// 保存する内容の写し（変更の判定用）。
#[derive(Clone, Debug, PartialEq)]
enum Definition {
    Part(part::document::Definition),
    Assembly(assembly::Definition),
    Drawing(Box<drawing::document::Definition>),
}

impl Document {
    /// CAD データの種類の名前（API で使う）。
    pub fn kind(&self) -> &'static str {
        match self {
            Document::Part(_) => "part",
            Document::Assembly(_) => "assembly",
            Document::Drawing(_) => "drawing",
        }
    }

    /// 次に元に戻す・やり直す操作の名前。
    pub fn history_labels(&self) -> [Option<&str>; 2] {
        match self {
            Document::Part(p) => p.past().labels(),
            Document::Assembly(a) => a.past().labels(),
            Document::Drawing(d) => d.past().labels(),
        }
    }

    fn definition(&self) -> Definition {
        match self {
            Document::Part(p) => Definition::Part(p.definition.clone()),
            Document::Assembly(a) => Definition::Assembly(a.definition.clone()),
            Document::Drawing(d) => Definition::Drawing(Box::new(d.definition.clone())),
        }
    }

    fn is(&self, saved: &Option<Definition>) -> bool {
        match (self, saved) {
            (Document::Part(p), Some(Definition::Part(d))) => &p.definition == d,
            (Document::Assembly(a), Some(Definition::Assembly(d))) => &a.definition == d,
            (Document::Drawing(a), Some(Definition::Drawing(d))) => a.definition == **d,
            _ => false,
        }
    }
}

/// 開いている CAD データ 1 つ。
pub struct Entry {
    pub doc: Document,
    pub name: String,
    pub path: Option<String>,
    /// 保存した（読み込んだ）ときの内容。
    saved: Option<Definition>,
    /// 閉じるときに保存を聞かない内容: 作ったばかりの状態と、「保存しない」と答えた状態（D86）。
    no_ask: Option<Definition>,
}

impl Entry {
    /// 最後に保存（読み込み）してから変わったか。未保存の CAD データは、いつも変わっている。
    pub fn is_modified(&self) -> bool {
        !self.doc.is(&self.saved)
    }

    /// 閉じる前に保存するか聞くべき変更があるか。作ったまま何もしていない CAD データは、未保存でも聞かない。
    pub fn is_unsaved(&self) -> bool {
        self.is_modified() && !self.doc.is(&self.no_ask)
    }
}

/// 時間のかかる処理（ファイルを開く）の進み具合。
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Progress {
    pub title: String,
    pub step: String,
    pub done: usize,
    pub total: usize,
}

/// 進み具合の置き場所。作業場のロックの外から見られる（D69）。
#[derive(Clone, Default)]
pub struct ProgressBoard(Arc<Mutex<Option<Progress>>>);

impl ProgressBoard {
    fn lock(&self) -> MutexGuard<'_, Option<Progress>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Option<Progress> {
        self.lock().clone()
    }

    pub fn set(&self, progress: Option<Progress>) {
        *self.lock() = progress;
    }

    /// 進み具合を出している間だけ書き換える。
    fn update(&self, change: impl FnOnce(&mut Progress)) {
        if let Some(p) = self.lock().as_mut() {
            change(p);
        }
    }
}

/// 保存したファイル。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Saved {
    pub path: String,
    /// 書いたファイル（頼まれた CAD データが先頭。一緒に保存した部品が続く）。
    pub saved: Vec<String>,
}

pub struct Workspace {
    pub kernel: Kernel,
    docs: IndexMap<String, Entry>,
    pub progress: ProgressBoard,
    /// 画面を AI と共有しているか（D182）。
    pub screen: ScreenBoard,
    /// 最後に開いたファイルで、読めなかったもの（STEP の一部の立体など）。
    pub open_notes: Vec<String>,
    /// パートの CAD データ → 表示メッシュ（形が同じ間は使い回す）。
    meshes: HashMap<String, (Arc<Shape>, Arc<DisplayMesh>)>,
    /// アセンブリの CAD データ → 部品の形と姿勢、まとめた表示メッシュ。
    assembly_meshes: HashMap<String, (Vec<Placed>, Arc<DisplayMesh>)>,
    /// 開いている途中のアセンブリのファイル（自分を部品に使うファイルで、終わらなくなるのを防ぐ）。
    opening: Vec<String>,
}

/// 保存先のパス: 拡張子が無ければ .usda を付け、旧形式の拡張子なら .usda に替える。
fn usd_path(path: &str) -> String {
    match extension(path).as_str() {
        USD => path.into(),
        "ucpart" | "ucasm" => format!("{}.{USD}", without_extension(path)),
        _ => format!("{path}.{USD}"),
    }
}

fn is_native(path: &str) -> bool {
    matches!(extension(path).as_str(), USD | "ucpart" | "ucasm")
}

/// 面ごとの色。形が無ければ空。
fn part_colors(part: &PartDocument) -> Vec<&str> {
    let body = part.body.as_ref();
    let look = &part.definition.appearance;
    body.map(|b| look.face_colors(&b.names, part.features()))
        .unwrap_or_default()
}

fn read_definition(path: &str) -> Result<Value> {
    if extension(path) == USD {
        return usd::read_definition(path);
    }
    let text = usd::read_file(path)?;
    serde_json::from_str(&text).map_err(|e| Error(format!("{} を読めません: {e}", file_name(path))))
}

fn format_of(definition: &Value) -> &str {
    definition["format"].as_str().unwrap_or_default()
}

/// 部品の表示メッシュと姿勢。
type Placed = (Component, Arc<DisplayMesh>);

/// 開く途中のパート。
pub(crate) struct Loading {
    pub name: String,
    pub path: Option<String>,
    pub doc: Box<PartDocument>,
}

impl Workspace {
    pub fn new(kernel: Kernel) -> Workspace {
        Workspace {
            kernel,
            docs: IndexMap::new(),
            progress: ProgressBoard::default(),
            screen: ScreenBoard::default(),
            open_notes: vec![],
            meshes: HashMap::new(),
            assembly_meshes: HashMap::new(),
            opening: vec![],
        }
    }

    // ------------------------------------------------------------ CAD データ
    pub fn entries(&self) -> impl Iterator<Item = (&str, &Entry)> {
        self.docs.iter().map(|(id, e)| (id.as_str(), e))
    }

    pub fn entry(&self, id: &str) -> Result<&Entry> {
        let found = self.docs.get(id);
        found.ok_or_else(|| Error(format!("CAD データ {id} は開かれていません")))
    }

    fn entry_mut(&mut self, id: &str) -> Result<&mut Entry> {
        let found = self.docs.get_mut(id);
        found.ok_or_else(|| Error(format!("CAD データ {id} は開かれていません")))
    }

    pub fn part(&self, id: &str) -> Result<&PartDocument> {
        match &self.entry(id)?.doc {
            Document::Part(p) => Ok(p),
            _ => fail!("パートではありません"),
        }
    }

    pub fn part_mut(&mut self, id: &str) -> Result<&mut PartDocument> {
        match &mut self.entry_mut(id)?.doc {
            Document::Part(p) => Ok(p),
            _ => fail!("パートではありません"),
        }
    }

    /// アセンブリ。使っている CAD データの今の形を渡しておく（部品を編集すると、次に解くときに追従する）。
    /// 中のサブアセンブリは、先に解いておく。
    pub fn assembly(&mut self, id: &str) -> Result<&mut Assembly> {
        if !matches!(self.entry(id)?.doc, Document::Assembly(_)) {
            fail!("アセンブリではありません");
        }
        for inner in self.sources(id) {
            if self.kind(&inner).is_ok_and(|kind| kind == "assembly") {
                self.assembly(&inner)?.settle();
                self.follow_tapes(&inner);
            }
        }
        let model = |e: &Entry| match &e.doc {
            Document::Part(p) => Some(Model::Part(p.body.clone())),
            Document::Assembly(a) => Some(Model::Assembly(
                a.definition.components.values().cloned().collect(),
            )),
            Document::Drawing(_) => None,
        };
        let models: Models = self
            .docs
            .iter()
            .filter_map(|(id, e)| Some((id.clone(), model(e)?)))
            .collect();
        match &mut self.entry_mut(id)?.doc {
            Document::Assembly(a) => {
                a.models = models;
                Ok(a)
            }
            _ => fail!("アセンブリではありません"),
        }
    }

    /// CAD データが直接使っている CAD データ（アセンブリの部品、図面のモデル）。
    pub fn sources(&self, id: &str) -> IndexSet<String> {
        match self.docs.get(id).map(|e| &e.doc) {
            Some(Document::Assembly(a)) => a
                .definition
                .components
                .values()
                .map(|c| c.source.clone())
                .collect(),
            Some(Document::Drawing(d)) if d.has_model() => [d.definition.model.clone()].into(),
            _ => IndexSet::new(),
        }
    }

    /// CAD データ `id` が `other` そのものか、中のどこかで使っているか。
    pub fn uses(&self, id: &str, other: &str) -> bool {
        id == other || self.sources(id).iter().any(|s| self.uses(s, other))
    }

    /// アセンブリの部品を、サブアセンブリの中まで開いて並べる。どれもパートの部品で、名前は `<外の部品>/<中の部品>`。
    pub fn leaves(&self, id: &str) -> Vec<Component> {
        let Some(Document::Assembly(a)) = self.docs.get(id).map(|e| &e.doc) else {
            return vec![];
        };
        let components = a.definition.components.values();
        let opened = components.flat_map(|c| match self.kind(&c.source) {
            Ok("assembly") => self
                .leaves(&c.source)
                .iter()
                .map(|inner| c.within(inner))
                .collect(),
            _ => vec![c.clone()],
        });
        opened.collect()
    }

    /// 表示メッシュの面ごとの色（[`Workspace::mesh`] の面の順）。
    pub fn face_colors(&mut self, id: &str) -> Vec<String> {
        if let Ok(part) = self.part(id) {
            return part_colors(part).into_iter().map(String::from).collect();
        }
        let sources = self.docs.get(id).map(|e| match &e.doc {
            Document::Assembly(a) => a
                .definition
                .components
                .values()
                .map(|c| c.source.clone())
                .collect(),
            _ => vec![],
        });
        let sources: Vec<String> = sources.unwrap_or_default();
        sources.iter().flat_map(|s| self.face_colors(s)).collect()
    }

    fn body(&self, id: &str) -> Option<&Body> {
        self.part(id).ok()?.body.as_ref()
    }

    /// パートかアセンブリの表示メッシュ。形が同じ間は作り直さない。形が無ければ `None`。
    pub fn mesh(&mut self, id: &str) -> Option<Arc<DisplayMesh>> {
        if let Document::Assembly(_) = self.docs.get(id)?.doc {
            return self.assembly_mesh(id);
        }
        let body = self.body(id)?;
        if let Some((shape, mesh)) = self.meshes.get(id) {
            if Arc::ptr_eq(shape, &body.shape) {
                return Some(mesh.clone());
            }
        }
        let mesh = Arc::new(DisplayMesh::of_body(body));
        let made = (body.shape.clone(), mesh.clone());
        self.meshes.insert(id.into(), made);
        Some(mesh)
    }

    /// 細かさを替えた表示メッシュ（D161）。面・エッジの番号は [`Workspace::mesh`] と同じ。どの部品も替えられなければ `None`。
    pub fn detailed_mesh(&mut self, id: &str, detail: Detail) -> Option<DisplayMesh> {
        let Document::Assembly(a) = &self.docs.get(id)?.doc else {
            return DisplayMesh::detailed(self.body(id)?, detail);
        };
        let components: Vec<Component> = a.definition.components.values().cloned().collect();
        // 同じ部品を何度も使っていても、1 回だけ作る。替えられない部品は、普段の細かさのまま
        let mut made: HashMap<&str, Option<Arc<DisplayMesh>>> = HashMap::new();
        for c in &components {
            if !made.contains_key(c.source.as_str()) {
                let mesh = self.detailed_mesh(&c.source, detail).map(Arc::new);
                made.insert(&c.source, mesh);
            }
        }
        made.values().find(|m| m.is_some())?;
        let mut parts = Vec::new();
        for c in &components {
            let mesh = made[c.source.as_str()].clone().or_else(|| self.mesh(&c.source));
            parts.extend(mesh.map(|m| (c, m)));
        }
        Some(DisplayMesh::of_components(parts.iter().map(|(c, m)| (*c, &**m))))
    }

    /// アセンブリの表示メッシュ（D72）。部品の姿勢・パートの形が同じ間は作り直さない。形のある部品が無ければ `None`。
    fn assembly_mesh(&mut self, id: &str) -> Option<Arc<DisplayMesh>> {
        let Document::Assembly(a) = &self.docs.get(id)?.doc else {
            return None;
        };
        let components: Vec<Component> = a.definition.components.values().cloned().collect();
        let placed = components.into_iter().filter_map(|c| {
            let mesh = self.mesh(&c.source)?;
            Some((c, mesh))
        });
        let placed: Vec<Placed> = placed.collect();
        if placed.is_empty() {
            return None;
        }
        let same = |(a, m): &Placed, (b, n): &Placed| {
            Arc::ptr_eq(m, n) && (&a.id, a.position, a.rotation) == (&b.id, b.position, b.rotation)
        };
        if let Some((before, mesh)) = self.assembly_meshes.get(id) {
            if before.len() == placed.len() && before.iter().zip(&placed).all(|(a, b)| same(a, b)) {
                return Some(mesh.clone());
            }
        }
        let parts = placed.iter().map(|(c, m)| (c, &**m));
        let mesh = Arc::new(DisplayMesh::of_components(parts));
        self.assembly_meshes.insert(id.into(), (placed, mesh.clone()));
        Some(mesh)
    }

    /// 図面にするパートかアセンブリの、今の表示メッシュ。
    fn model_mesh(&mut self, id: &str) -> Result<Arc<DisplayMesh>> {
        let mesh = match self.docs.get(id).map(|e| &e.doc) {
            Some(Document::Part(_) | Document::Assembly(_)) => self.mesh(id),
            _ => fail!("図面のモデル（パート・アセンブリ）が開かれていません"),
        };
        mesh.ok_or_else(|| Error::new("モデルにボディがありません"))
    }

    /// 図面。モデルの今の形を渡しておく。
    pub fn drawing(&mut self, id: &str) -> Result<&mut Drawing> {
        let Document::Drawing(d) = &self.entry(id)?.doc else {
            fail!("図面ではありません");
        };
        let model = d.definition.model.clone();
        let mesh = match model.as_str() {
            "" => Err(Error::new("モデルの無い図面です")),
            model => self.model_mesh(model),
        };
        match &mut self.entry_mut(id)?.doc {
            Document::Drawing(d) => {
                d.mesh = mesh;
                Ok(d)
            }
            _ => fail!("図面ではありません"),
        }
    }

    /// 元に戻す。
    pub fn undo(&mut self, id: &str) -> Result<()> {
        match self.kind(id)? {
            "part" => self.part_mut(id)?.undo(),
            "assembly" => self.assembly(id)?.undo(),
            _ => self.drawing(id)?.undo(),
        };
        Ok(())
    }

    pub fn redo(&mut self, id: &str) -> Result<()> {
        match self.kind(id)? {
            "part" => self.part_mut(id)?.redo(),
            "assembly" => self.assembly(id)?.redo(),
            _ => self.drawing(id)?.redo(),
        };
        Ok(())
    }

    /// ここから先の操作を、元に戻すときの 1 回分にまとめる。`None` で終わる。
    pub fn group_edits(&mut self, id: &str, label: Option<String>) -> Result<()> {
        match self.kind(id)? {
            "part" => self.part_mut(id)?.history().set_group(label),
            "assembly" => self.assembly(id)?.history().set_group(label),
            _ => self.drawing(id)?.history().set_group(label),
        };
        Ok(())
    }

    /// 中身を空にする（作り直すため。ID・名前・図面のモデルと用紙は残る）。
    pub fn clear(&mut self, id: &str) -> Result<()> {
        const LABEL: &str = "中身を空にする";
        match self.kind(id)? {
            "part" => self.part_mut(id)?.transaction(LABEL, |d| {
                // 写真は、形を作り直す元なので残す
                let photos = std::mem::take(&mut d.definition.photos);
                d.definition = part::document::Definition {
                    photos,
                    ..Default::default()
                };
                Ok(())
            }),
            "assembly" => self.assembly(id)?.transaction(LABEL, |d| {
                d.definition = Default::default();
                Ok(())
            }),
            _ => self.drawing(id)?.transaction(LABEL, |d| {
                d.definition.views.clear();
                d.definition.dims.clear();
                d.definition.draft = Default::default();
                Ok(())
            }),
        }
    }

    /// CAD データの種類の名前（[`Document::kind`]）。
    pub fn kind(&self, id: &str) -> Result<&'static str> {
        Ok(self.entry(id)?.doc.kind())
    }

    fn new_id(&self) -> String {
        let random = || format!("{:08x}", RandomState::new().build_hasher().finish() as u32);
        let mut ids = std::iter::repeat_with(random);
        ids.find(|id| !self.docs.contains_key(id)).unwrap_or_default()
    }

    /// CAD データを加えて ID を返す。
    pub fn insert(&mut self, doc: Document, name: &str, path: Option<String>) -> String {
        let id = self.new_id();
        let now = Some(doc.definition());
        let (saved, no_ask) = if path.is_some() { (now, None) } else { (None, now) };
        let entry = Entry {
            doc,
            name: name.into(),
            path,
            saved,
            no_ask,
        };
        self.docs.insert(id.clone(), entry);
        id
    }

    pub fn new_part(&mut self, name: &str) -> String {
        let mut doc = PartDocument::new(self.kernel);
        doc.regenerate();
        self.insert(Document::Part(Box::new(doc)), name, None)
    }

    pub fn new_assembly(&mut self, name: &str) -> String {
        self.insert(Document::Assembly(Box::default()), name, None)
    }

    /// パートかアセンブリ `model` の、まだビューの無い図面。
    pub fn new_drawing(&mut self, model: &str) -> Result<String> {
        let entry = self.entry(model)?;
        if matches!(entry.doc, Document::Drawing(_)) {
            fail!("図面にするパートかアセンブリを選んでください");
        }
        let name = entry.name.clone();
        Ok(self.insert(Document::Drawing(Box::new(Drawing::new(model))), &name, None))
    }

    /// モデルの無い、用紙に直接描く図面（D115）。
    pub fn new_blank_drawing(&mut self) -> String {
        self.insert(Document::Drawing(Box::new(Drawing::new(""))), "図面", None)
    }

    /// `id` のウィンドウを閉じるとき、一緒に閉じる CAD データ: それ自身と、そのために開いていた部品。
    /// 画面に出したままの CAD データ（`keep`）と、残る CAD データが使っているものは閉じない（`id` が使われていれば、何も閉じない）。
    pub fn closed_with(&self, id: &str, keep: &[String]) -> Vec<String> {
        let stays = |doc: &String| !self.uses(id, doc) || (doc != id && keep.contains(doc));
        let (stay, go): (Vec<_>, Vec<_>) = self.docs.keys().partition(|&doc| stays(doc));
        let needed = |doc: &String| stay.iter().any(|s| self.uses(s, doc));
        if go.iter().any(|&doc| doc == id && needed(doc)) {
            return vec![];
        }
        go.into_iter().filter(|&doc| !needed(doc)).cloned().collect()
    }

    pub fn close(&mut self, id: &str) {
        self.docs.shift_remove(id);
        self.meshes.remove(id);
        self.assembly_meshes.remove(id);
    }

    /// 今の内容のままなら、閉じるときに保存を聞かない。
    pub fn dont_ask(&mut self, id: &str) -> Result<()> {
        let entry = self.entry_mut(id)?;
        entry.no_ask = Some(entry.doc.definition());
        Ok(())
    }

    fn find_open(&self, path: &str) -> Option<&str> {
        let same = |e: &Entry| e.path.as_deref().is_some_and(|p| is_same(p, path));
        self.entries().find(|(_, e)| same(e)).map(|(id, _)| id)
    }

    // ------------------------------------------------------------ 開く
    /// .usda（AgentCAD で保存したもの）か旧形式の JSON を開く。既に開いていれば、その CAD データを返す。
    /// メッシュ（STL・3MF・OBJ）と STEP は、取り込んだ新しい CAD データ（未保存）にする。
    pub fn open(&mut self, path: &str) -> Result<String> {
        let path = absolute_path(path);
        if !Path::new(&path).is_file() {
            fail!("ファイルがありません: {path}");
        }
        if let Some(id) = self.find_open(&path) {
            return Ok(id.into());
        }
        self.open_notes.clear();
        self.progress.set(Some(Progress {
            title: format!("{} を読んでいます", file_name(&path)),
            ..Progress::default()
        }));
        let opened = self.open_file(&path);
        self.progress.set(None);
        opened
    }

    fn open_file(&mut self, path: &str) -> Result<String> {
        if let Some(id) = self.find_open(path) {
            return Ok(id.into());
        }
        if is_mesh_file(path) {
            return self.open_mesh(path);
        }
        if is_step_file(path) {
            return self.open_step(path);
        }
        let mut definition = read_definition(path)?;
        let name = stem(path);
        let format = format_of(&definition);
        if format.starts_with("agentcad.assembly") {
            if self.opening.iter().any(|p| is_same(p, path)) {
                fail!("{} が、自分自身を部品に使っています", file_name(path));
            }
            self.opening.push(path.into());
            let opened = self.open_assembly(definition, name, path);
            self.opening.pop();
            return opened;
        }
        if format.starts_with("agentcad.drawing") {
            let model = definition["model"].as_str().unwrap_or_default();
            if model.is_empty() {
                let doc = Document::Drawing(Box::new(Drawing::from_value(definition)?));
                return Ok(self.insert(doc, name, Some(path.into())));
            }
            let file = join(&folder(path), model);
            if !Path::new(&file).is_file() {
                fail!("図面のモデルのファイルが見つかりません: {model}");
            }
            definition["model"] = self.open_file(&file)?.into();
            let mut drawing = Drawing::from_value(definition)?;
            self.rename_anchors(&mut drawing);
            let doc = Document::Drawing(Box::new(drawing));
            return Ok(self.insert(doc, name, Some(path.into())));
        }
        if !format.starts_with("agentcad.part") {
            let format = if format.is_empty() { "なし" } else { format };
            fail!(
                "{} は AgentCAD のファイルではありません（format: {format}）",
                file_name(path)
            );
        }
        let doc = self.part_from_file(definition, path)?;
        Ok(self.regenerate_and_insert(doc, name, Some(path.into())))
    }

    /// ファイル `path` の定義から。再生成はまだしない。
    fn part_from_file(&self, definition: Value, path: &str) -> Result<PartDocument> {
        let mut doc = PartDocument::from_value(self.kernel, definition)?;
        doc.definition.photos.absolute_from(&folder(path));
        Ok(doc)
    }

    /// パートを再生成して加える。開いている間は、フィーチャーごとに進み具合を知らせる。
    pub(crate) fn regenerate_and_insert(
        &mut self,
        mut doc: PartDocument,
        name: &str,
        path: Option<String>,
    ) -> String {
        let board = self.progress.clone();
        let title = format!("{name} を開いています");
        doc.progress = Some(Arc::new(move |done, total, step: &str| {
            board.set(Some(Progress {
                title: title.clone(),
                step: step.into(),
                done,
                total,
            }))
        }));
        doc.regenerate();
        doc.progress = None;
        self.insert(Document::Part(Box::new(doc)), name, path)
    }

    fn open_assembly(&mut self, mut definition: Value, name: &str, path: &str) -> Result<String> {
        let legacy = definition.as_object_mut().and_then(|d| d.shift_remove("parts"));
        let mut assembly = Assembly::from_value(definition)?;
        let components = &assembly.definition.components;
        let sources: HashSet<&str> = components.values().map(|c| c.source.as_str()).collect();
        let mut documents: HashMap<String, String> = HashMap::new(); // 定義の中の source → CAD データの ID
        if let Some(Value::Object(parts)) = legacy {
            // 旧形式（.ucasm）: パートの定義が中に入っている（D30）
            let mut loading = Vec::new();
            let mut keys = Vec::new();
            for (key, mut part) in parts {
                keys.push(key);
                loading.push(Loading {
                    name: part["name"].as_str().unwrap_or("Part").into(),
                    path: None,
                    doc: Box::new(PartDocument::from_value(self.kernel, part["data"].take())?),
                });
            }
            documents.extend(keys.into_iter().zip(self.insert_parts(loading, name)));
        } else {
            let mut files: Vec<(&str, String)> =
                sources.into_iter().map(|s| (s, join(&folder(path), s))).collect();
            files.sort();
            let missing: Vec<&str> = files
                .iter()
                .filter(|(_, full)| !Path::new(full).is_file())
                .map(|(source, _)| *source)
                .collect();
            if !missing.is_empty() {
                fail!("部品のファイルが見つかりません: {}", missing.join(", "));
            }
            self.open_parts(files.iter().map(|(_, full)| full.as_str()), name)?;
            for (source, full) in files {
                documents.insert(source.into(), self.open_file(&full)?);
            }
        }
        for c in assembly.definition.components.values_mut() {
            match documents.get(&c.source) {
                Some(id) => c.source = id.clone(),
                None => fail!("部品 {} のパートがありません", c.id),
            }
        }
        self.rename_mates(&mut assembly);
        Ok(self.insert(Document::Assembly(Box::new(assembly)), name, Some(path.into())))
    }

    /// 以前の名前で書かれた合致・寸法の相手を、今の名前に読み替える（古い書式の CAD データを開いたときだけ）。部品・モデルは、もう
    /// 開いてあること。
    fn rename_mates(&self, assembly: &mut Assembly) {
        if !std::mem::take(&mut assembly.outdated) {
            return;
        }
        let d = &mut assembly.definition;
        for (component, name) in d.mates.values_mut().flat_map(|m| &mut m.refs) {
            let source = d.components.get(component).map(|c| c.source.as_str());
            if let Some(new) = source.and_then(|s| self.renamed(s, Topo::Face, name)) {
                *name = new;
            }
        }
    }

    fn rename_anchors(&self, drawing: &mut Drawing) {
        if std::mem::take(&mut drawing.outdated) {
            let model = drawing.definition.model.clone();
            drawing.rename_edges(|old| self.renamed(&model, Topo::Edge, old));
        }
    }

    /// CAD データ `id`（パートかアセンブリ）の中の、以前の名前 → 今の名前。アセンブリの中の名前は `<部品の ID>/<部品の中での名前>`。
    fn renamed(&self, id: &str, topo: Topo, old: &str) -> Option<String> {
        if let Some(body) = self.body(id) {
            return body.names.renamed(topo, old).map(String::from);
        }
        let Document::Assembly(a) = &self.docs.get(id)?.doc else {
            return None;
        };
        a.definition.components.values().find_map(|c| {
            let inner = old.strip_prefix(&c.id)?.strip_prefix('/')?;
            Some(format!("{}/{}", c.id, self.renamed(&c.source, topo, inner)?))
        })
    }

    /// まだ開いていないパートのファイルを、まとめて開く。パートでないものは飛ばす。
    fn open_parts<'a>(&mut self, paths: impl Iterator<Item = &'a str>, title: &str) -> Result<()> {
        let mut parts: Vec<Loading> = Vec::new();
        for path in paths {
            let twice = parts.iter().any(|p| p.path.as_deref() == Some(path));
            if twice || !is_native(path) || self.find_open(path).is_some() {
                continue;
            }
            let definition = read_definition(path)?;
            if format_of(&definition).starts_with("agentcad.part") {
                parts.push(Loading {
                    name: stem(path).into(),
                    path: Some(path.into()),
                    doc: Box::new(self.part_from_file(definition, path)?),
                });
            }
        }
        self.insert_parts(parts, title);
        Ok(())
    }

    /// パートをまとめて再生成し（並列に。D95）、加える。返り値は、渡した順の CAD データの ID。
    pub(crate) fn insert_parts(&mut self, mut parts: Vec<Loading>, title: &str) -> Vec<String> {
        let count = parts.len();
        self.progress.update(|p| {
            *p = Progress {
                title: format!("{title} を開いています"),
                total: count,
                ..Progress::default()
            }
        });
        // 時間のかかりそうなものから始める（最後に大きいものが 1 つ残らないように）
        let mut queue: Vec<&mut Loading> = parts.iter_mut().collect();
        queue.sort_by_key(|p| p.doc.features().len());
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let (queue, done) = (Mutex::new(queue), AtomicUsize::new(0));
        let work = || {
            while let Some(part) = {
                let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
                queue.pop()
            } {
                part.doc.regenerate();
                let done = done.fetch_add(1, Ordering::Relaxed) + 1;
                self.progress.update(|p| {
                    p.step.clone_from(&part.name);
                    p.done = p.done.max(done);
                });
            }
        };
        std::thread::scope(|s| {
            for _ in 0..count.min(cores).min(MAX_WORKERS) {
                s.spawn(work);
            }
        });
        let insert = |p: Loading| self.insert(Document::Part(p.doc), &p.name, p.path);
        parts.into_iter().map(insert).collect()
    }

    // ------------------------------------------------------------ 保存
    /// USD（.usda）で保存する。アセンブリは、使っているパートのうち未保存・変更あり・旧形式のものも一緒に保存する（D34）。
    pub fn save(&mut self, id: &str, path: Option<&str>) -> Result<Saved> {
        let entry = self.entry(id)?;
        let Some(path) = path.filter(|p| !p.is_empty()).or(entry.path.as_deref()) else {
            fail!("保存先のパスを指定してください");
        };
        let path = absolute_path(&usd_path(path));
        if let Some(other) = self.find_open(&path).filter(|&other| other != id) {
            let name = &self.entry(other)?.name;
            fail!(
                "{} は別の CAD データ（{name}）として開いています",
                file_name(&path)
            );
        }
        let mut saved = Vec::new();
        self.save_to(id, &path, &mut saved)?;
        saved.rotate_right(1); // 頼まれた CAD データを先頭に
        Ok(Saved { path, saved })
    }

    fn save_to(&mut self, id: &str, path: &str, saved: &mut Vec<String>) -> Result<()> {
        if let Document::Part(part) = &mut self.entry_mut(id)?.doc {
            part.definition.photos.store(path)?;
        }
        let text = match &self.entry(id)?.doc {
            Document::Part(_) => self.part_text(id, path)?,
            Document::Assembly(_) => self.assembly_text(id, path, saved)?,
            Document::Drawing(_) => self.drawing_text(id, path, saved)?,
        };
        usd::write_file(path, text)?;
        let entry = self.entry_mut(id)?;
        entry.path = Some(path.into());
        entry.name = stem(path).into();
        entry.saved = Some(entry.doc.definition());
        entry.no_ask = None; // 保存した内容から前の状態に戻したら、それも変更
        saved.push(path.into());
        Ok(())
    }

    fn part_text(&mut self, id: &str, path: &str) -> Result<String> {
        let mesh = self.mesh(id);
        let part = self.part(id)?;
        let mut value = part.to_value();
        let photos = &part.definition.photos;
        if !photos.is_empty() {
            let photos = photos.relative_to(&folder(path));
            value["photos"] = serde_json::to_value(photos).map_err(|e| Error(e.to_string()))?;
        }
        let Some(mesh) = mesh else {
            return Ok(usd::part_text(&value, None));
        };
        let colors = part_colors(part);
        Ok(usd::part_text(&value, Some((&mesh, &colors))))
    }

    /// 使っている CAD データのファイルの、それを使うファイル `user` から見た相対パス。未保存・変更あり・旧形式なら、先に保存する。
    fn saved_reference(&mut self, id: &str, user: &str, saved: &mut Vec<String>) -> Result<String> {
        let base = &folder(user);
        let entry = self.entry(id)?;
        let path = match &entry.path {
            Some(path) => path.clone(),
            None => self.free_path(&join(base, &format!("{}.{USD}", entry.name)), user),
        };
        if extension(&path) != USD || self.needs_saving(id) {
            self.save_to(id, &absolute_path(&usd_path(&path)), saved)?;
        }
        let path = self.entry(id)?.path.as_deref().unwrap_or(&path);
        Ok(relative(path, base))
    }

    /// 自分か、中で使っている CAD データのどれかが、保存してから変わったか。
    fn needs_saving(&self, id: &str) -> bool {
        self.entry(id).is_ok_and(Entry::is_modified) || self.sources(id).iter().any(|s| self.needs_saving(s))
    }

    fn assembly_text(&mut self, id: &str, path: &str, saved: &mut Vec<String>) -> Result<String> {
        let mut definition = self.assembly(id)?.definition.clone();
        let mut files: HashMap<String, String> = HashMap::new();
        for c in definition.components.values_mut() {
            let file = match files.get(&c.source) {
                Some(file) => file.clone(),
                None => self.saved_reference(&c.source, path, saved)?,
            };
            files.insert(std::mem::replace(&mut c.source, file.clone()), file);
        }
        let components: Vec<_> = definition
            .components
            .iter()
            .map(|(id, c)| (id.as_str(), c.source.as_str(), c.matrix()))
            .collect();
        Ok(usd::assembly_text(
            &assembly::definition_value(&definition),
            &components,
        ))
    }

    fn drawing_text(&mut self, id: &str, path: &str, saved: &mut Vec<String>) -> Result<String> {
        let mut definition = self.drawing(id)?.definition.clone();
        if definition.model.is_empty() {
            let value = serde_json::to_value(&definition).map_err(|e| Error(e.to_string()))?;
            return Ok(usd::drawing_text(&value, ""));
        }
        let Ok(model) = self.entry(&definition.model) else {
            fail!("図面のモデル（パート・アセンブリ）が開かれていません");
        };
        let beside = join(&folder(path), &format!("{}.{USD}", model.name));
        if is_same(model.path.as_deref().unwrap_or(&beside), path) {
            fail!("図面はモデルと別の名前で保存してください");
        }
        definition.model = self.saved_reference(&definition.model, path, saved)?;
        let value = serde_json::to_value(&definition).map_err(|e| Error(e.to_string()))?;
        Ok(usd::drawing_text(&value, &definition.model))
    }

    // ------------------------------------------------------------ 回復用の写し
    /// 保存していない変更のある CAD データと、それが使っている CAD データの写し（使われるものが先）。
    pub fn unsaved_copies(&self) -> Vec<Copy> {
        let mut ids = IndexSet::new();
        for (id, _) in self.entries().filter(|(_, e)| e.is_unsaved()) {
            self.with_sources(id, &mut ids);
        }
        let copy = |id: String| {
            let e = self.docs.get(&id)?;
            let changed = e.path.is_none() || e.is_modified();
            Some(Copy {
                name: e.name.clone(),
                path: e.path.clone(),
                kind: e.doc.kind().into(),
                definition: changed.then(|| match &e.doc {
                    Document::Part(p) => p.to_value(),
                    Document::Assembly(a) => assembly::definition_value(&a.definition),
                    Document::Drawing(d) => serde_json::to_value(&d.definition).unwrap_or_default(),
                }),
                id,
            })
        };
        ids.into_iter().filter_map(copy).collect()
    }

    fn with_sources(&self, id: &str, into: &mut IndexSet<String>) {
        if !into.contains(id) {
            self.sources(id).iter().for_each(|s| self.with_sources(s, into));
            into.insert(id.into());
        }
    }

    /// 写しを、変更のある CAD データとして開く。返り値は、開いた CAD データの ID と、戻せなかったものの説明。
    pub fn restore(&mut self, copies: Vec<Copy>) -> (Vec<String>, Vec<String>) {
        let mut ids: HashMap<String, String> = HashMap::new(); // 写しの ID → CAD データの ID
        let (mut made, mut notes) = (vec![], vec![]);
        let (mut parts, mut part_ids, mut rest) = (vec![], vec![], vec![]);
        let title = copies.last().map(|c| c.name.clone()).unwrap_or_default();
        self.progress.set(Some(Progress {
            title: format!("{title} を戻しています"),
            ..Progress::default()
        }));
        for mut c in copies {
            // 同じファイルをもう開いていれば、別の新しい CAD データにする
            let taken = c.path.as_deref().is_some_and(|p| self.find_open(p).is_some());
            c.path = c.path.filter(|_| c.definition.is_none() || !taken);
            match c.definition.take() {
                Some(value) if c.kind == "part" => match PartDocument::from_value(self.kernel, value) {
                    Ok(doc) => {
                        part_ids.push(c.id);
                        parts.push(Loading {
                            name: c.name,
                            path: c.path,
                            doc: Box::new(doc),
                        });
                    }
                    Err(e) => notes.push(format!("{}: {e}", c.name)),
                },
                definition => {
                    c.definition = definition;
                    rest.push(c);
                }
            }
        }
        let opened = self.insert_parts(parts, &title);
        made.extend(opened.iter().cloned());
        ids.extend(part_ids.into_iter().zip(opened));
        for c in rest {
            let (id, name) = (c.id.clone(), c.name.clone());
            let changed = c.definition.is_some();
            match self.restore_one(c, &ids) {
                Ok(doc) => {
                    if changed {
                        made.push(doc.clone());
                    }
                    ids.insert(id, doc);
                }
                Err(e) => notes.push(format!("{name}: {e}")),
            }
        }
        for id in &made {
            if let Some(e) = self.docs.get_mut(id) {
                (e.saved, e.no_ask) = (None, None);
            }
        }
        self.progress.set(None);
        (made, notes)
    }

    fn restore_one(&mut self, c: Copy, ids: &HashMap<String, String>) -> Result<String> {
        let known = |old: &str| {
            let id = ids.get(old).cloned();
            id.ok_or_else(|| Error::new("使っている CAD データを戻せませんでした"))
        };
        let doc = match (c.definition, &c.path) {
            (None, Some(path)) => return self.open(path),
            (None, None) => fail!("中身がありません"),
            (Some(value), _) if c.kind == "assembly" => {
                let mut assembly = Assembly::from_value(value)?;
                for component in assembly.definition.components.values_mut() {
                    component.source = known(&component.source)?;
                }
                self.rename_mates(&mut assembly);
                Document::Assembly(Box::new(assembly))
            }
            (Some(value), _) => {
                let mut drawing = Drawing::from_value(value)?;
                if drawing.has_model() {
                    drawing.definition.model = known(&drawing.definition.model)?;
                }
                self.rename_anchors(&mut drawing);
                Document::Drawing(Box::new(drawing))
            }
        };
        Ok(self.insert(doc, &c.name, c.path))
    }

    /// 既にあるファイル・開いている CAD データ・これから書く `reserved` と重ならないパス（名前_2.usda…）。
    fn free_path(&self, path: &str, reserved: &str) -> String {
        let (root, ext) = (without_extension(path), extension(path));
        let numbered = (2..).map(|n| format!("{root}_{n}.{ext}"));
        let mut paths = std::iter::once(path.to_owned()).chain(numbered);
        let free =
            |p: &String| !Path::new(p).exists() && !is_same(p, reserved) && self.find_open(p).is_none();
        paths.find(free).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::MateKind;
    use crate::part::features::{ExtrudeFeature, SketchFeature};
    use crate::part::{Feature, PlaneRef};
    use crate::quat;

    /// 1 辺 `size` の立方体のパート。
    fn cube(ws: &mut Workspace, name: &str, size: f64) -> String {
        let id = ws.new_part(name);
        let part = ws.part_mut(&id).unwrap();
        let mut f = SketchFeature::on(PlaneRef::Plane("Front".into()));
        let corners = [[0.0, 0.0], [size, 0.0], [size, size], [0.0, size]].map(|p| f.sketch.point(p));
        for i in 0..4 {
            f.sketch.line(&corners[i], &corners[(i + 1) % 4], false);
        }
        let sketch = part.add(Feature::new(f));
        part.add(Feature::new(ExtrudeFeature {
            sketch,
            distance: size,
            ..ExtrudeFeature::default()
        }));
        part.regenerate();
        id
    }

    fn face(comp: &str, name: &str) -> (String, String) {
        (comp.into(), name.into())
    }

    #[test]
    fn closing_a_document_takes_its_own_parts_along() {
        let mut ws = Workspace::new(Kernel::by_name("prism").unwrap());
        let [own, shared, shown] = ["own", "shared", "shown"].map(|n| ws.new_part(n));
        let [first, second] = ["first", "second"].map(|n| ws.new_assembly(n));
        for (asm, parts) in [(&first, vec![&own, &shared, &shown]), (&second, vec![&shared])] {
            for part in parts {
                let asm = ws.assembly(asm).unwrap();
                asm.add(part, part, [0.0; 3], quat::IDENTITY, None);
            }
        }
        let keep = [second.clone(), shown.clone()];
        assert_eq!(ws.closed_with(&first, &keep), [own.clone(), first.clone()]);
        // 使っているアセンブリが残る間は、部品を閉じない
        assert!(ws.closed_with(&own, std::slice::from_ref(&first)).is_empty());
        assert_eq!(ws.closed_with(&second, &[]), [second]);
    }

    /// 台（10）の上に、小さい箱（4）を載せたアセンブリ。
    fn stack(ws: &mut Workspace) -> String {
        let (base, top) = (cube(ws, "台", 10.0), cube(ws, "箱", 4.0));
        let id = ws.new_assembly("組");
        let a = ws.assembly(&id).unwrap();
        a.add("台<1>", &base, [0.0; 3], quat::IDENTITY, None);
        a.add("箱<1>", &top, [30.0, 0.0, 5.0], quat::IDENTITY, None);
        let (lower, upper) = (face("台<1>", "Extrude1/end"), face("箱<1>", "Extrude1/start"));
        a.transaction("合致", |a| {
            let mate = a.new_mate(MateKind::Coincident, &lower, &upper, None, None)?;
            Ok(a.insert_mate(mate))
        })
        .unwrap();
        id
    }

    #[test]
    fn a_mate_moves_the_loose_part_and_follows_the_shape() {
        let mut ws = Workspace::new(Kernel::Prism);
        let id = stack(&mut ws);
        let a = ws.assembly(&id).unwrap();
        assert!((a.component("箱<1>").unwrap().position[2] - 10.0).abs() < 1e-9);
        let solved = a.solve().unwrap();
        assert_eq!((solved.status, solved.state, solved.dof), ("ok", "under", 3));
        assert_eq!(a.component("台<1>").unwrap().position, [0.0; 3]);
        // 台を厚くすると、箱も上がる
        let base = a.component("台<1>").unwrap().source.clone();
        let part = ws.part_mut(&base).unwrap();
        *part.edit("Extrude1").unwrap().dim_mut("distance").unwrap() = 12.0;
        part.regenerate();
        let a = ws.assembly(&id).unwrap();
        a.solve().unwrap();
        assert!((a.component("箱<1>").unwrap().position[2] - 12.0).abs() < 1e-9);
        a.drag("箱<1>", [3.0, 4.0, 50.0]).unwrap();
        let p = a.component("箱<1>").unwrap().position;
        assert!((p[0] - 3.0).abs() < 1e-6 && (p[1] - 4.0).abs() < 1e-6 && (p[2] - 12.0).abs() < 1e-6);
    }

    #[test]
    fn saving_an_assembly_saves_its_parts_and_opens_again() {
        let dir = std::env::temp_dir().join(format!("agentcad-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ws = Workspace::new(Kernel::Prism);
        let id = stack(&mut ws);
        assert!(ws.entry(&id).unwrap().is_unsaved());
        let path = dir.join("組").to_string_lossy().into_owned();
        let saved = ws.save(&id, Some(&path)).unwrap();
        assert_eq!(saved.saved.len(), 3);
        assert_eq!(saved.saved[0], saved.path);
        assert!(!ws.entry(&id).unwrap().is_modified());
        // 変えていない部品は、もう書かない
        assert_eq!(ws.save(&id, None).unwrap().saved.len(), 1);

        let mut again = Workspace::new(Kernel::Prism);
        let copy = again.open(&saved.path).unwrap();
        assert_eq!(again.entries().count(), 3);
        assert_eq!(again.open(&saved.path).unwrap(), copy);
        let a = again.assembly(&copy).unwrap();
        assert_eq!(a.solve().unwrap().status, "ok");
        assert!((a.component("箱<1>").unwrap().position[2] - 10.0).abs() < 1e-9);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_document_is_not_asked_about_until_it_changes() {
        let mut ws = Workspace::new(Kernel::Prism);
        let id = ws.new_part("Part");
        let entry = ws.entry(&id).unwrap();
        assert!(entry.is_modified() && !entry.is_unsaved());
        let part = ws.part_mut(&id).unwrap();
        part.add(Feature::new(SketchFeature::on(PlaneRef::Plane("Top".into()))));
        assert!(ws.entry(&id).unwrap().is_unsaved());
        ws.dont_ask(&id).unwrap();
        assert!(!ws.entry(&id).unwrap().is_unsaved());
    }
}
