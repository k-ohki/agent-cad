//! パートの CAD データ: フィーチャーツリーと再生成。
//!
//! 再生成の規則（一般的な 3D CAD に準拠）
//! - フィーチャーは上から順に評価。ロールバックバーより下は評価しない
//! - 抑制されたフィーチャーは飛ばす（ボディはそのまま次へ）
//! - 失敗したフィーチャーはエラーを記録し、ボディは素通しにして続行する（ツリー全体は壊れない）
//! - 差分の再生成: 定義と、依存先の結果の版が前回と同じなら、結果を再利用する

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::appearance::Appearance;
use super::context::{Body, Context, Output, Results};
use super::feature::{Feature, Kind, Op};
use crate::error::{fail, Error, Result};
use crate::expr::{evaluate_all, Values, Variables};
use crate::history::{History, Undoable};
use crate::kernel::Kernel;
use crate::naming::Topo;
use crate::photo::Photos;

/// 版は、面・エッジの名前の付け方を表す。1 は番号（`#2`）、2 は条件で見分ける（D154）。
pub const FORMAT: &str = "agentcad.part/2";

/// 保存する内容。元に戻す操作のために、変えるたびに写しを取る（フィーチャーは変えたものだけ複製される）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Definition {
    pub features: Vec<Arc<Feature>>,
    /// ロールバックバーの位置（この数だけ評価する）。`None` = 末尾。
    pub rollback: Option<usize>,
    /// グローバル変数（名前 → 式）。
    pub variables: Variables,
    pub appearance: Appearance,
    /// 形を合わせるための写真（D181）。
    pub photos: Photos,
}

/// フィーチャーの状態。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    /// ok / warning / error / suppressed / rolled_back
    pub state: &'static str,
    pub message: Option<String>,
    pub rebuilt: bool,
}

impl Status {
    fn skipped(state: &'static str) -> Status {
        Status {
            state,
            message: None,
            rebuilt: false,
        }
    }

    fn of(output: &Output, rebuilt: bool) -> Status {
        let state = match output {
            Output { error: Some(_), .. } => "error",
            Output { warning: Some(_), .. } => "warning",
            _ => "ok",
        };
        Status {
            state,
            message: output.error.clone().or_else(|| output.warning.clone()),
            rebuilt,
        }
    }
}

/// 画面のツリーの行。
#[derive(Clone, Debug, Serialize)]
pub struct Row<'a> {
    pub id: &'a str,
    pub name: &'a str,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub type_label: &'static str,
    pub state: &'static str,
    pub message: Option<&'a str>,
    pub index: usize,
    /// 押し出しの操作（追加かカットかで、画面の印が違う）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<Op>,
    /// パターン・ミラーの元のフィーチャー。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seeds: Option<&'a [String]>,
    /// 使っているほかのフィーチャー（ツリーの入れ子と、並べ替えてよい範囲に使う）。
    pub uses: BTreeSet<&'a str>,
}

/// 依存先のフィーチャー → 結果の版。`None` = 使えない。
type Inputs = BTreeMap<String, Option<u64>>;

struct Cached {
    feature: Arc<Feature>,
    inputs: Inputs,
    output: Arc<Output>,
    version: u64,
}

/// 再生成の進み具合を受け取る関数 (済んだ数, 全体, いまのフィーチャーの名前)（D69）。
pub type Progress = Arc<dyn Fn(usize, usize, &str) + Send + Sync>;

pub struct PartDocument {
    pub kernel: Kernel,
    pub definition: Definition,
    /// 表示用の一時的なロールバック（スケッチの編集中など）。保存・元に戻す操作の対象外。
    pub view_rollback: Option<usize>,
    pub progress: Option<Progress>,
    /// 参照が以前の名前（書式の版が 1）のまま。最初の再生成で、今の名前に書き換える。
    outdated: bool,
    history: History<Definition>,
    cache: HashMap<String, Cached>,
    version: u64,
    // 再生成の結果
    pub body: Option<Body>,
    pub results: Results,
    pub status: HashMap<String, Status>,
    pub variables: Values,
}

/// 1 つを作る。失敗はエラーの結果にする（ツリー全体は止めない）。
fn build(feature: &mut Feature, ctx: &Context) -> Output {
    let id = feature.id.clone();
    let built = catch_unwind(AssertUnwindSafe(|| feature.build(&id, ctx)));
    let mut output = match built {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Output::failed(e.0),
        Err(panic) => {
            let text = panic.downcast_ref::<String>().map(String::as_str);
            let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
            return Output::failed(format!("内部エラー: {}", text.unwrap_or("原因不明")));
        }
    };
    let warnings: Vec<String> = output
        .warning
        .take()
        .into_iter()
        .chain(ctx.take_notes())
        .collect();
    output.warning = (!warnings.is_empty()).then(|| warnings.join(" / "));
    output
}

impl PartDocument {
    pub fn new(kernel: Kernel) -> PartDocument {
        PartDocument {
            kernel,
            definition: Definition::default(),
            view_rollback: None,
            progress: None,
            outdated: false,
            history: History::default(),
            cache: HashMap::new(),
            version: 0,
            body: None,
            results: Results::new(),
            status: HashMap::new(),
            variables: Values::default(),
        }
    }

    pub fn features(&self) -> &[Arc<Feature>] {
        &self.definition.features
    }

    // ------------------------------------------------------------ 編集
    fn new_id(&self, base: &str) -> String {
        let taken = |id: &String| self.features().iter().any(|f| &f.id == id);
        let mut names = (1..).map(|n| format!("{base}{n}"));
        names.find(|id| !taken(id)).unwrap_or_default()
    }

    /// ロールバックバーの位置に入れる。返り値は ID。
    pub fn add(&mut self, mut feature: Feature) -> String {
        if feature.id.is_empty() {
            feature.id = self.new_id(feature.info().default_name);
        }
        if feature.name.is_empty() {
            feature.name = feature.id.clone();
        }
        let id = feature.id.clone();
        let d = &mut self.definition;
        let at = d.rollback.unwrap_or(d.features.len());
        d.features.insert(at, Arc::new(feature));
        d.rollback = d.rollback.map(|n| n + 1);
        id
    }

    /// ツリーでの位置。
    pub fn index(&self, id: &str) -> Result<usize> {
        match self.features().iter().position(|f| f.id == id) {
            Some(i) => Ok(i),
            None => fail!("フィーチャー {id} がありません"),
        }
    }

    pub fn get(&self, id: &str) -> Result<&Feature> {
        Ok(&self.features()[self.index(id)?])
    }

    /// 書き換えるために取り出す。
    pub fn edit(&mut self, id: &str) -> Result<&mut Feature> {
        let i = self.index(id)?;
        Ok(Arc::make_mut(&mut self.definition.features[i]))
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        let i = self.index(id)?;
        let d = &mut self.definition;
        d.features.remove(i);
        d.rollback = d.rollback.map(|n| if i < n { n - 1 } else { n });
        Ok(())
    }

    /// フィーチャーを `to` の位置へ移す（依存関係が逆転したものは、再生成でエラー表示になる）。
    pub fn move_to(&mut self, id: &str, to: usize) -> Result<()> {
        let i = self.index(id)?;
        let features = &mut self.definition.features;
        if to >= features.len() {
            fail!("移動先が範囲外です");
        }
        let feature = features.remove(i);
        features.insert(to, feature);
        Ok(())
    }

    /// `ids` を、今の並びのまま `before` の直前（省けば最後）へ移す。
    pub fn move_before(&mut self, ids: &[String], before: Option<&str>) -> Result<()> {
        for id in ids.iter().map(String::as_str).chain(before) {
            self.index(id)?;
        }
        if before.is_some_and(|b| ids.iter().any(|id| id == b)) {
            fail!("移すもの自身の前へは動かせません");
        }
        let features = &mut self.definition.features;
        let (moved, mut rest): (Vec<_>, Vec<_>) = features.drain(..).partition(|f| ids.contains(&f.id));
        let at = rest
            .iter()
            .position(|f| Some(f.id.as_str()) == before)
            .unwrap_or(rest.len());
        rest.splice(at..at, moved);
        *features = rest;
        Ok(())
    }

    // ------------------------------------------------------------ 結果を見る
    /// 今の結果（最後のボディ・各フィーチャーの結果）を見る文脈。再生成の外で参照を解決するのに使う
    /// （スケッチ平面の解決、エンティティ変換、外部参照など）。
    pub fn context(&self) -> Context<'_> {
        Context::new(self.kernel, self.body.clone(), &self.results, self.features())
    }

    /// フィーチャー `id` の直前の形を見る文脈。
    pub fn context_before(&self, id: &str) -> Result<Context<'_>> {
        let before = &self.features()[..self.index(id)?];
        let usable = |f: &Arc<Feature>| {
            self.results
                .get(&f.id)
                .filter(|r| r.error.is_none())?
                .body
                .clone()
        };
        let body = before.iter().rev().find_map(usable);
        Ok(Context::new(self.kernel, body, &self.results, self.features()))
    }

    // ------------------------------------------------------------ 再生成
    /// 上から順に評価し直す。
    pub fn regenerate(&mut self) {
        if std::mem::take(&mut self.outdated) {
            // ロールバックバーより下のフィーチャーの名前も書き換えるために、いったん最後まで作る
            let rollback = self.definition.rollback.take();
            self.evaluate_all(true);
            self.rename_colors();
            self.definition.rollback = rollback;
            if rollback.is_none() {
                return;
            }
        }
        self.evaluate_all(false);
    }

    /// 覚えている以前の名前を、直前のボディで今の名前に読み替える。見つからない名前は、そのまま残す。
    fn rename_references(&mut self, i: usize, body: &Option<Body>) {
        let Some(body) = body else { return };
        let slot = &mut self.definition.features[i];
        let mut renamed = (**slot).clone();
        let done = renamed.rename_references(|topo, old| Some(body.names.renamed(topo, old)?.into()));
        if done.is_ok() && renamed != **slot {
            *slot = Arc::new(renamed);
        }
    }

    /// 面の色の名前。番号の無い名前は、分かれた面の全部の色なので、そのまま。
    fn rename_colors(&mut self) {
        let Some(body) = &self.body else { return };
        let faces = std::mem::take(&mut self.definition.appearance.faces);
        let renamed = faces.into_iter().map(|(old, color)| {
            let new = Some(&old).filter(|old| old.contains('#'));
            let new = new.and_then(|old| body.names.renamed(Topo::Face, old));
            (new.map(String::from).unwrap_or(old), color)
        });
        self.definition.appearance.faces = renamed.collect();
    }

    fn evaluate_all(&mut self, rename: bool) {
        self.variables = evaluate_all(&self.definition.variables);
        self.results.clear();
        self.status.clear();
        let mut body: Option<Body> = None;
        let mut dims: HashMap<String, f64> = HashMap::new(); // "<ID>.<寸法>" → 値（上から順に確定）
        let mut versions: HashMap<String, u64> = HashMap::new(); // 使える結果のあるフィーチャー → 版
        let mut last_body: Option<String> = None; // 最後にボディを出したフィーチャー
        let count = self.features().len();
        let stops = [self.definition.rollback, self.view_rollback];
        let stop = stops.into_iter().flatten().fold(count, usize::min);
        for i in 0..count {
            let id = self.features()[i].id.clone();
            if i >= stop {
                self.status.insert(id, Status::skipped("rolled_back"));
                continue;
            }
            if rename {
                self.rename_references(i, &body);
            }
            let applied = self.apply_exprs(i, &mut dims);
            let feature = self.features()[i].clone();
            if feature.suppressed {
                self.status.insert(id, Status::skipped("suppressed"));
                continue;
            }
            let (output, version, rebuilt) = match applied {
                Err(e) => {
                    self.cache.remove(&id);
                    (Arc::new(Output::failed(format!("式エラー: {e}"))), 0, true)
                }
                Ok(()) => {
                    let body_dep = last_body.as_deref().filter(|_| feature.uses_body());
                    let deps = feature.deps().into_iter().chain(body_dep);
                    let inputs = deps.map(|d| (d.to_owned(), versions.get(d).copied())).collect();
                    self.evaluate(i, inputs, &body)
                }
            };
            self.status.insert(id.clone(), Status::of(&output, rebuilt));
            self.results.insert(id.clone(), output.clone());
            if output.error.is_some() {
                continue;
            }
            versions.insert(id.clone(), version);
            if feature.info().makes_body {
                body = output.body.clone();
                last_body = Some(id);
            }
        }
        let features = &self.definition.features;
        self.cache.retain(|id, _| features.iter().any(|f| &f.id == id));
        self.body = body;
    }

    /// 寸法の式を評価し、フィーチャーの寸法を `dims` に足す。
    fn apply_exprs(&mut self, i: usize, dims: &mut HashMap<String, f64>) -> Result<()> {
        let Values { values, errors } = &self.variables;
        let mut lookup = |name: &str| {
            if let Some(&value) = values.get(name).or_else(|| dims.get(name)) {
                return Ok(value);
            }
            if let Some(e) = errors.get(name) {
                fail!("変数 {name} がエラーです: {e}");
            }
            fail!("{name} は未定義です（寸法は自分より上のフィーチャーのものだけ参照できます）")
        };
        let slot = &mut self.definition.features[i];
        let mut applied = (**slot).clone();
        let done = applied.apply_exprs(&mut lookup);
        if applied != **slot {
            *slot = Arc::new(applied);
        }
        for (key, value) in slot.dims() {
            dims.insert(format!("{}.{key}", slot.id), value);
        }
        done
    }

    /// 結果と版、作り直したか。定義と依存先の版が前回と同じなら、前の結果を使う。
    fn evaluate(&mut self, i: usize, inputs: Inputs, body: &Option<Body>) -> (Arc<Output>, u64, bool) {
        let feature = &self.definition.features[i];
        if let Some(c) = self.cache.get(&feature.id) {
            let same = Arc::ptr_eq(&c.feature, feature) || c.feature.builds_like(feature);
            if same && c.inputs == inputs {
                return (c.output.clone(), c.version, false);
            }
        }
        if let Some(progress) = &self.progress {
            progress(i, self.features().len(), &feature.name);
        }
        let missing: Vec<&str> = inputs
            .iter()
            .filter(|(_, version)| version.is_none())
            .map(|(id, _)| id.as_str())
            .collect();
        let output = if missing.is_empty() {
            let mut built = (**feature).clone();
            let ctx = Context::new(self.kernel, body.clone(), &self.results, &self.features()[..i]);
            let output = build(&mut built, &ctx);
            drop(ctx);
            // スケッチは、点の座標が解に更新される。作った後の定義を、前回との比較に使う
            if built != *self.definition.features[i] {
                self.definition.features[i] = Arc::new(built);
            }
            output
        } else {
            Output::failed(format!("参照先が無効です: {}", missing.join(", ")))
        };
        self.version += 1;
        let feature = self.definition.features[i].clone();
        let entry = Cached {
            feature: feature.clone(),
            inputs,
            output: Arc::new(output),
            version: self.version,
        };
        let output = entry.output.clone();
        self.cache.insert(feature.id.clone(), entry);
        (output, self.version, true)
    }

    // ------------------------------------------------------------ 保存
    pub fn to_value(&self) -> Value {
        let d = &self.definition;
        let mut value = json!({
            "format": FORMAT,
            "rollback": d.rollback,
            "variables": d.variables,
            "features": d.features.iter().map(|f| f.to_value()).collect::<Vec<_>>(),
            "appearance": d.appearance,
        });
        if !d.photos.is_empty() {
            value["photos"] = json!(d.photos);
        }
        value
    }

    /// 保存した定義から。再生成はまだしない。
    pub fn from_value(kernel: Kernel, value: Value) -> Result<PartDocument> {
        #[derive(Deserialize)]
        struct Saved {
            features: Vec<Value>,
            rollback: Option<usize>,
            variables: Option<Variables>,
            appearance: Option<Appearance>,
            photos: Option<Photos>,
        }
        let outdated = value["format"] != FORMAT;
        let saved: Saved =
            serde_json::from_value(value).map_err(|e| Error(format!("パートの定義が読めません: {e}")))?;
        let features = saved
            .features
            .into_iter()
            .map(|f| Feature::from_value(f).map(Arc::new));
        let mut doc = PartDocument::new(kernel);
        doc.outdated = outdated;
        doc.definition = Definition {
            features: features.collect::<Result<_>>()?,
            rollback: saved.rollback,
            variables: saved.variables.unwrap_or_default(),
            appearance: saved.appearance.unwrap_or_default(),
            photos: saved.photos.unwrap_or_default(),
        };
        Ok(doc)
    }

    /// 画面のツリーの行。
    pub fn tree(&self) -> Vec<Row<'_>> {
        let rows = self.features().iter().enumerate().map(|(index, f)| {
            let status = self.status.get(&f.id);
            Row {
                id: &f.id,
                name: &f.name,
                kind: f.type_name(),
                type_label: f.info().label,
                state: status.map_or("ok", |s| s.state),
                message: status.and_then(|s| s.message.as_deref()),
                index,
                op: match &f.kind {
                    Kind::Extrude(e) => Some(e.op),
                    _ => None,
                },
                seeds: f.info().option("seeds").map(|_| f.seeds()),
                uses: f.deps(),
            }
        });
        rows.collect()
    }
}

impl Undoable for PartDocument {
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

    fn changed(&mut self) {
        self.regenerate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::features::{ExtrudeFeature, LinearPatternFeature, SketchFeature};
    use crate::part::{Op, PlaneRef};

    fn rectangle(from: [f64; 2], to: [f64; 2]) -> Feature {
        let mut f = SketchFeature::on(PlaneRef::Plane("Front".into()));
        let corners = [from, [to[0], from[1]], to, [from[0], to[1]]].map(|p| f.sketch.point(p));
        for i in 0..4 {
            f.sketch.line(&corners[i], &corners[(i + 1) % 4], false);
        }
        Feature::new(f)
    }

    fn extrude(sketch: &str, distance: f64) -> Feature {
        Feature::new(ExtrudeFeature {
            sketch: sketch.into(),
            distance,
            ..ExtrudeFeature::default()
        })
    }

    /// 40 × 20 × 10 の板と、離れた 5 × 5 × 4 の柱。
    fn plate() -> PartDocument {
        let mut doc = PartDocument::new(Kernel::Prism);
        for f in [
            rectangle([0.0, 0.0], [40.0, 20.0]),
            extrude("Sketch1", 10.0),
            rectangle([50.0, 0.0], [55.0, 5.0]),
            extrude("Sketch2", 4.0),
        ] {
            doc.add(f);
        }
        doc.regenerate();
        doc
    }

    fn volume(doc: &PartDocument) -> f64 {
        doc.body.as_ref().unwrap().shape.volume().unwrap()
    }

    fn rebuilt(doc: &PartDocument) -> Vec<&str> {
        let features = doc.features().iter().map(|f| f.id.as_str());
        features.filter(|id| doc.status[*id].rebuilt).collect()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn only_what_depends_on_a_change_is_rebuilt() {
        let mut doc = plate();
        assert!(near(volume(&doc), 8100.0));
        doc.regenerate();
        assert!(rebuilt(&doc).is_empty());
        *doc.edit("Extrude2").unwrap().dim_mut("distance").unwrap() = 8.0;
        doc.regenerate();
        assert_eq!(rebuilt(&doc), ["Extrude2"]);
        assert!(near(volume(&doc), 8200.0));
        doc.edit("Extrude1").unwrap().name = "板".into();
        doc.regenerate();
        assert!(rebuilt(&doc).is_empty());
    }

    #[test]
    fn a_failure_does_not_stop_the_rest() {
        let mut doc = plate();
        *doc.edit("Extrude1").unwrap().dim_mut("distance").unwrap() = -1.0;
        doc.regenerate();
        assert_eq!(doc.status["Extrude1"].state, "error");
        assert_eq!(
            doc.status["Extrude1"].message.as_deref(),
            Some("距離は正の値にしてください")
        );
        assert!(near(volume(&doc), 100.0));
        doc.delete("Sketch2").unwrap();
        doc.regenerate();
        let message = doc.status["Extrude2"].message.as_deref();
        assert_eq!(message, Some("参照先が無効です: Sketch2"));
    }

    #[test]
    fn expressions_follow_the_features_above() {
        let mut doc = plate();
        doc.definition.variables.insert("t".into(), "3".into());
        let f = doc.edit("Extrude2").unwrap();
        f.exprs.insert("distance".into(), "Extrude1.distance + t".into());
        doc.regenerate();
        assert_eq!(doc.get("Extrude2").unwrap().dims()[0], ("distance", 13.0));
        let f = doc.edit("Extrude1").unwrap();
        f.exprs.insert("distance".into(), "Extrude2.distance".into());
        doc.regenerate();
        let message = doc.status["Extrude1"].message.as_deref().unwrap();
        assert!(message.starts_with("式エラー: Extrude2.distance は未定義です"));
    }

    #[test]
    fn rollback_and_undo() {
        let mut doc = plate();
        let done = doc.transaction("ロールバック", |d| {
            d.definition.rollback = Some(2);
            Ok(())
        });
        assert_eq!(done, Ok(()));
        assert_eq!(
            (volume(&doc), doc.status["Sketch2"].state),
            (8000.0, "rolled_back")
        );
        // バーの位置に入る
        assert_eq!(doc.add(extrude("Sketch1", 1.0)), "Extrude3");
        assert_eq!((doc.index("Extrude3"), doc.definition.rollback), (Ok(2), Some(3)));
        doc.undo();
        assert_eq!((doc.features().len(), doc.definition.rollback), (4, None));
    }

    #[test]
    fn patterns_repeat_the_shape_and_keep_their_names() {
        let mut doc = plate();
        doc.add(Feature::new(LinearPatternFeature {
            seeds: vec!["Extrude2".into()],
            spacing: 10.0,
            count: 3.0,
            ..LinearPatternFeature::default()
        }));
        doc.regenerate();
        assert!(near(volume(&doc), 8300.0));
        let names = &doc.body.as_ref().unwrap().names;
        assert!(names.has_faces_of("LPattern1~2"));
    }

    #[test]
    fn a_saved_document_reads_back() {
        let mut doc = plate();
        doc.edit("Extrude1")
            .unwrap()
            .set_option("op", json!("new"))
            .unwrap();
        doc.regenerate();
        let saved = doc.to_value();
        let mut again = PartDocument::from_value(Kernel::Prism, saved.clone()).unwrap();
        again.regenerate();
        assert_eq!(again.to_value(), saved);
        assert_eq!(volume(&again), volume(&doc));
        let Feature { kind, .. } = again.get("Extrude1").unwrap();
        assert!(matches!(kind, crate::part::Kind::Extrude(f) if f.op == Op::New));
        assert!(doc
            .edit("Extrude1")
            .unwrap()
            .set_option("op", json!("x"))
            .is_err());
    }
}
