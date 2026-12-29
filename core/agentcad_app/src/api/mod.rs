//! 画面・スクリプト・AI から呼ぶ API（JSON-RPC のメソッド本体。SPEC 9 章）。HTTP には依存しない（[`crate::server`] が包む）。
//!
//! - 編集するメソッドは 1 回 = 元に戻す 1 回分で、結果として CAD データの状態（[`state`]）を返す
//! - 画面は状態を持たない。返ってきた状態をそのまま描く
//! - 引数は、メソッドごとの型（`Deserialize`）で受け取る。知らない引数は断る

mod assembly;
pub mod dialogs;
mod documents;
mod drawing;
mod features;
mod frame;
mod help;
mod motion;
mod photo;
mod sketch;
mod state;
mod tape;
mod wire;

use std::collections::{HashMap, VecDeque};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{fail, Error, Result};
use crate::exchange::Exported;
use crate::preferences::Preferences;
use crate::recovery::Recovery;
use crate::workspace::Workspace;

/// CAD データを新しいウィンドウで開く関数 (CAD データの ID, 名前)。
pub type WindowOpener = Box<dyn Fn(&str, &str) + Send>;

/// 本体の知らない形式に書き出す関数 (作業場, CAD データの ID, パス)。殻が足す。
pub type Exporter = fn(&mut Workspace, &str, &str) -> Result<Exported>;

/// 本体の知らない形式のファイルを、開いている CAD データに読み込む関数 (作業場, CAD データの ID, パス)。殻が足す。
pub type Importer = fn(&mut Workspace, &str, &str) -> Result<Imported>;

/// 読み込んだ結果（画面に出す文）。
#[derive(Debug, Serialize)]
pub struct Imported {
    pub summary: String,
    /// 読み込めなかったもの
    pub notes: Vec<String>,
}

/// 殻が足す書き出しと読み込み（拡張子と関数）。
#[derive(Default)]
pub struct Extras {
    pub exporters: Vec<(&'static str, Exporter)>,
    pub importers: Vec<(&'static str, Importer)>,
}

pub struct Api {
    pub ws: Workspace,
    settings: Settings,
    /// 今の呼び出しの返事に、メッシュを載せない（`_mesh: false`）。
    no_mesh: bool,
    revisions: Revisions,
    /// ウィンドウを作れる殻（デスクトップ版）から起動したとき。`None` ならブラウザが開く。
    pub window_opener: Option<WindowOpener>,
    pub extras: Extras,
    /// 回復用の保存（しないときは `None`）。
    pub recovery: Option<Recovery>,
    /// 画面の設定（D176）。
    pub preferences: Preferences,
    /// 最後にファイルのダイアログで選んだフォルダ。
    last_folder: String,
    /// CAD データ → 編集中のスケッチ。
    sessions: HashMap<String, sketch::Session>,
    drags: HashMap<String, sketch::Drag>,
    /// CAD データ → 付けたばかりで、まだ決定を押していない合致 (ID, そのときの元に戻せる操作の数)。
    pending_mates: HashMap<String, (String, usize)>,
    pictures: photo::Pictures,
    /// CAD データ → 部品のドラッグを始める前の内容。
    dragged: HashMap<String, crate::assembly::Definition>,
}

/// 表示の設定（D66）。一般的な 3D CAD が普段は出さないものは、既定では計算しない。
#[derive(Clone, Copy, Debug, Default, Serialize)]
struct Settings {
    /// 状態に体積を載せるか。
    show_volume: bool,
}

/// 変更の通し番号と、だれ（どのウィンドウ）がどの CAD データを変えたか。ほかのウィンドウは、これを見て表示を新しくする。
#[derive(Default)]
struct Revisions {
    last: u64,
    /// 最近の変更（最後が `last`）。
    recent: VecDeque<Change>,
}

struct Change {
    client: Option<String>,
    /// 変えた CAD データ。新しく作る・開くだけなら空（今ある CAD データは変わらない）。
    doc: String,
    /// 保存したか。中で使っている部品も保存されて、「変更あり」の印が変わる。
    saved: bool,
}

impl Revisions {
    const KEPT: usize = 256;

    fn add(&mut self, change: Change) {
        self.last += 1;
        self.recent.push_back(change);
        if self.recent.len() > Self::KEPT {
            self.recent.pop_front();
        }
    }

    /// `since` より後の、`me` 以外の変更。記録より古くて分からなければ `None`。
    fn changed_by_others(&self, since: u64, me: Option<&str>) -> Option<Vec<&Change>> {
        let newer = self.last.saturating_sub(since) as usize;
        let recent = self.recent.iter().rev().take(newer);
        let others = recent.filter(|c| c.client.as_deref() != me);
        (newer <= self.recent.len()).then(|| others.collect())
    }
}

/// 引数の無いメソッド。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

/// CAD データだけを取るメソッド。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Doc {
    doc: String,
}

/// CAD データと、その中のもの 1 つを取るメソッド。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    doc: String,
    id: String,
}

/// 値の無い返事（`{}`）。
#[derive(Serialize)]
struct Done {}

/// 書いたファイル。
#[derive(Serialize)]
struct Written {
    path: String,
}

/// 1 回の呼び出し。
struct Call<'a> {
    api: &'a mut Api,
    method: &'a str,
    params: Value,
    client: Option<String>,
}

impl<'a> Call<'a> {
    /// CAD データを変えないメソッド。返り値は JSON の文字列。
    fn read<P: DeserializeOwned, R: Serialize>(
        self,
        run: impl FnOnce(&'a mut Api, P) -> Result<R>,
    ) -> Result<String> {
        let params = serde_json::from_value(self.params)
            .map_err(|e| Error(format!("{} の引数が不正です: {e}", self.method)))?;
        let result = run(self.api, params)?;
        serde_json::to_string(&result).map_err(|e| Error(e.to_string()))
    }

    /// CAD データを変えるメソッド。ほかのウィンドウに知らせる。
    fn edit<P: DeserializeOwned, R: Serialize>(
        self,
        run: impl FnOnce(&'a mut Api, P) -> Result<R>,
    ) -> Result<String> {
        self.api.revisions.add(Change {
            client: self.client.clone(),
            doc: self.params["doc"].as_str().unwrap_or_default().into(),
            saved: self.method == "doc.save",
        });
        self.read(run)
    }
}

impl Api {
    pub fn new(ws: Workspace) -> Api {
        Api {
            ws,
            settings: Settings::default(),
            no_mesh: false,
            revisions: Revisions::default(),
            window_opener: None,
            extras: Extras::default(),
            recovery: None,
            preferences: Preferences::default(),
            last_folder: String::new(),
            sessions: HashMap::new(),
            drags: HashMap::new(),
            pending_mates: HashMap::new(),
            pictures: Default::default(),
            dragged: HashMap::new(),
        }
    }

    /// 保存していない変更を、回復用に書いておく。
    pub fn keep_recovery(&mut self) {
        if let Some(Err(e)) = self.recovery.as_mut().map(|r| r.keep(&self.ws)) {
            eprintln!("{e}");
        }
    }

    /// メソッドを呼ぶ。返り値は、結果の JSON の文字列。
    pub fn call(&mut self, method: &str, mut params: Value) -> Result<String> {
        if params.is_null() {
            params = Value::Object(Default::default());
        }
        let mut common = |name| params.as_object_mut().and_then(|p| p.shift_remove(name));
        let client = common("_client");
        self.no_mesh = common("_mesh") == Some(Value::Bool(false));
        let call = Call {
            api: self,
            method,
            params,
            client: client.and_then(|c| c.as_str().map(String::from)),
        };
        match method {
            "kernel.info" => call.read(Api::kernel_info),
            "api.help" => call.read(Api::api_help),
            "doc.list" => call.read(Api::doc_list),
            "doc.new" => call.edit(Api::doc_new),
            "doc.demo" => call.edit(Api::doc_demo),
            "doc.open" => call.edit(Api::doc_open),
            "doc.save" => call.edit(Api::doc_save),
            "doc.clear" => call.edit(Api::doc_clear),
            "doc.close" => call.edit(Api::doc_close),
            "doc.export" => call.read(Api::doc_export),
            "doc.import" => call.edit(Api::doc_import),
            "doc.state" => call.read(Api::doc_state),
            "doc.mesh" => call.read(Api::doc_mesh),
            "doc.faces" => call.read(Api::doc_faces),
            "doc.unsaved" => call.read(Api::doc_unsaved),
            "doc.dont_ask" => call.read(Api::doc_dont_ask),
            "recovery.list" => call.read(Api::recovery_list),
            "recovery.restore" => call.edit(Api::recovery_restore),
            "recovery.discard" => call.read(Api::recovery_discard),
            "ui.pick_path" => call.read(Api::ui_pick_path),
            "ui.save_picture" => call.read(Api::ui_save_picture),
            "ui.settings" => call.read(Api::ui_settings),
            "ui.preferences" => call.read(Api::ui_preferences),
            "ui.open_window" => call.read(Api::ui_open_window),
            "ui.progress" => call.read(Api::ui_progress),
            "ws.rev" => call.read(Api::ws_rev),
            "variable.set" => call.edit(Api::variable_set),
            "edit.undo" => call.edit(Api::undo),
            "edit.redo" => call.edit(Api::redo),
            "edit.group" => call.read(Api::edit_group),

            "feature.add" => call.edit(Api::feature_add),
            "feature.params" => call.read(Api::feature_params),
            "feature.dims" => call.read(Api::feature_dims),
            "feature.edit" => call.edit(Api::feature_edit),
            "feature.set" => call.edit(Api::feature_set),
            "feature.suppress" => call.edit(Api::feature_suppress),
            "feature.rename" => call.edit(Api::feature_rename),
            "feature.delete" => call.edit(Api::feature_delete),
            "feature.move" => call.edit(Api::feature_move),
            "feature.reorder" => call.edit(Api::feature_reorder),
            "rollback.set" => call.edit(Api::rollback_set),
            "view.rollback" => call.edit(Api::view_rollback),
            "appearance.set" => call.edit(Api::appearance_set),

            "wire.state" => call.read(Api::wire_state),
            "wire.draw" => call.edit(Api::wire_draw),
            "wire.box" => call.edit(Api::wire_box),
            "wire.measure" => call.edit(Api::wire_measure),
            "wire.align" => call.edit(Api::wire_align),
            "wire.try_drag" => call.read(Api::wire_try_drag),
            "wire.drag" => call.edit(Api::wire_drag),
            "wire.delete" => call.edit(Api::wire_delete),

            "frame.box" => call.edit(Api::frame_box),
            "frame.set" => call.edit(Api::frame_set),
            "frame.state" => call.read(Api::frame_state),
            "frame.export" => call.read(Api::frame_export),

            "photo.add" => call.edit(Api::photo_add),
            "photo.look" => call.read(Api::photo_look),
            "photo.align" => call.edit(Api::photo_align),
            "photo.match" => call.edit(Api::photo_match),
            "photo.locate" => call.read(Api::photo_locate),
            "photo.underlay" => call.edit(Api::photo_underlay),
            "photo.data" => call.read(Api::photo_data),
            "photo.delete" => call.edit(Api::photo_delete),

            "sketch.new" => call.edit(Api::sketch_new),
            "sketch.begin" => call.edit(Api::sketch_begin),
            "sketch.end" => call.edit(Api::sketch_end),
            "sketch.visible" => call.edit(Api::sketch_visible),
            "sketch.add" => call.edit(Api::sketch_add),
            "sketch.text" => call.edit(Api::sketch_text),
            "sketch.fonts" => call.read(Api::sketch_fonts),
            "sketch.constrain" => call.edit(Api::sketch_constrain),
            "sketch.dimension" => call.edit(Api::sketch_dimension),
            "sketch.dim_set" => call.edit(Api::sketch_dim_set),
            "sketch.style" => call.edit(Api::sketch_style),
            "sketch.hatch" => call.edit(Api::sketch_hatch),
            "sketch.dim_label" => call.edit(Api::sketch_dim_label),
            "sketch.drag" => call.edit(Api::sketch_drag),
            "sketch.delete" => call.edit(Api::sketch_delete),
            "sketch.construction" => call.edit(Api::sketch_construction),
            "sketch.trim" => call.edit(Api::sketch_trim),
            "sketch.extend" => call.edit(Api::sketch_extend),
            "sketch.fillet" => call.edit(Api::sketch_fillet),
            "sketch.chamfer" => call.edit(Api::sketch_chamfer),
            "sketch.offset" => call.edit(Api::sketch_offset),
            "sketch.mirror" => call.edit(Api::sketch_mirror),
            "sketch.pattern" => call.edit(Api::sketch_pattern),
            "sketch.convert" => call.edit(Api::sketch_convert),
            "sketch.reference" => call.edit(Api::sketch_reference),

            "asm.new" => call.edit(Api::asm_new),
            "asm.add" => call.edit(Api::asm_add),
            "asm.mate" => call.edit(Api::asm_mate),
            "asm.mate_options" => call.read(Api::asm_mate_options),
            "asm.mate_set" => call.edit(Api::asm_mate_set),
            "asm.mate_cancel" => call.edit(Api::asm_mate_cancel),
            "asm.edit" => call.edit(Api::asm_edit),
            "asm.fix" => call.edit(Api::asm_fix),
            "asm.hide" => call.edit(Api::asm_hide),
            "asm.delete" => call.edit(Api::asm_delete),
            "asm.drag" => call.edit(Api::asm_drag),
            "asm.place" => call.edit(Api::asm_place),
            "asm.group" => call.read(Api::asm_group),
            "asm.joints" => call.read(Api::asm_joints),
            "asm.interference" => call.edit(Api::asm_interference),
            "asm.copy" => call.edit(Api::asm_copy),
            "asm.tape" => call.edit(Api::asm_tape),
            "asm.tape_try" => call.read(Api::asm_tape_try),
            "asm.tape_run" => call.read(Api::asm_tape_run),
            "asm.motion" => call.edit(Api::asm_motion),
            "asm.sequence" => call.edit(Api::asm_sequence),
            "asm.loose" => call.edit(Api::asm_loose),
            "asm.motion_try" => call.read(Api::asm_motion_try),
            "asm.pattern" => call.edit(Api::asm_pattern),

            "drw.new" => call.edit(Api::drw_new),
            "drw.sheet" => call.edit(Api::drw_sheet),
            "drw.view_add" => call.edit(Api::drw_view_add),
            "drw.view_set" => call.edit(Api::drw_view_set),
            "drw.dim_add" => call.edit(Api::drw_dim_add),
            "drw.dim_set" => call.edit(Api::drw_dim_set),
            "drw.dim_text" => call.edit(Api::drw_dim_text),
            "drw.note_add" => call.edit(Api::drw_note_add),
            "drw.note_set" => call.edit(Api::drw_note_set),
            "drw.delete" => call.edit(Api::drw_delete),
            "drw.export" => call.read(Api::drw_export),
            _ => fail!("未知のメソッド: {method}"),
        }
    }
}

/// 名前（文字列）を、決まった種類の値にする。
fn one_of<T: DeserializeOwned>(what: &str, name: &str) -> Result<T> {
    serde_json::from_value(name.into()).map_err(|_| Error(format!("未知の{what}: {name}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Kernel;
    use serde_json::json;

    fn call(api: &mut Api, method: &str, params: Value) -> Value {
        serde_json::from_str(&api.call(method, params).unwrap()).unwrap()
    }

    #[test]
    fn a_part_is_built_and_undone_through_the_api() {
        let mut api = Api::new(Workspace::new(Kernel::Prism));
        let doc = call(&mut api, "doc.new", json!({}))["doc"].clone();
        for (method, params) in [
            ("ui.settings", json!({"show_volume": true})),
            ("sketch.new", json!({"doc": doc, "plane": {"plane": "Front"}})),
            (
                "sketch.add",
                json!({"doc": doc, "kind": "rect", "points": [[0, 0], [60, 30]]}),
            ),
            ("sketch.end", json!({"doc": doc})),
        ] {
            call(&mut api, method, params);
        }
        let extrude = json!({"doc": doc, "type": "extrude", "sketch": "Sketch1", "distance": 10});
        let state = call(&mut api, "feature.add", extrude);
        assert_eq!(state["created"], json!(["Extrude1"]));
        assert!((state["volume"].as_f64().unwrap() - 18000.0).abs() < 1e-6);
        let state = call(&mut api, "edit.undo", json!({"doc": doc}));
        assert_eq!(state["tree"].as_array().unwrap().len(), 1);

        assert!(api.call("doc.state", json!({"doc": "none"})).is_err());
        assert!(api.call("doc.state", json!({"doc": doc, "bogus": 1})).is_err());
    }

    #[test]
    fn parts_and_assemblies_have_variables() {
        let mut api = Api::new(Workspace::new(Kernel::Prism));
        for new in ["doc.new", "asm.new"] {
            let doc = call(&mut api, new, json!({}))["doc"].clone();
            let set = json!({"doc": doc, "name": "gap", "expr": "1 + 2"});
            assert_eq!(call(&mut api, "variable.set", set)["undo"], "変数 gap");
            let bad = json!({"doc": doc, "name": "gap", "expr": "1 +"});
            assert!(api.call("variable.set", bad).is_err());
        }
    }

    #[test]
    fn a_window_hears_about_the_changes_of_others() {
        let mut r = Revisions::default();
        let change = |client: &str, doc: &str| Change {
            client: Some(client.into()),
            doc: doc.into(),
            saved: false,
        };
        let docs = |r: &Revisions, since, me| -> Option<Vec<String>> {
            let changed = r.changed_by_others(since, me)?;
            Some(changed.iter().map(|c| c.doc.clone()).collect())
        };
        r.add(change("a", "part"));
        r.add(change("b", "asm"));
        assert_eq!(docs(&r, 0, Some("a")).unwrap(), ["asm"]);
        assert_eq!(docs(&r, 0, Some("b")).unwrap(), ["part"]);
        assert!(docs(&r, 1, Some("b")).unwrap().is_empty());
        assert!(docs(&r, 2, None).unwrap().is_empty());
        (0..Revisions::KEPT).for_each(|_| r.add(change("a", "part")));
        assert!(docs(&r, 2, Some("a")).unwrap().is_empty());
        assert!(docs(&r, 1, Some("a")).is_none()); // もう記録が無い
    }

    #[test]
    fn a_window_learns_whether_its_document_or_its_parts_changed() {
        let mut api = Api::new(Workspace::new(Kernel::by_name("prism").unwrap()));
        let part = call(&mut api, "doc.demo", json!({}))["doc"].clone();
        let other = call(&mut api, "doc.new", json!({}))["doc"].clone();
        let asm = call(&mut api, "asm.new", json!({}))["doc"].clone();
        call(&mut api, "asm.add", json!({ "doc": asm, "part": part }));
        let mut heard = |method: &str, params: Value, shown: &Value| {
            let since = call(&mut api, "ws.rev", json!({}))["rev"].clone();
            call(&mut api, method, params);
            let r = call(
                &mut api,
                "ws.rev",
                json!({ "since": since, "me": "me", "doc": shown }),
            );
            assert_eq!(r["others"], true);
            (r["own"] == true, r["parts"] == true)
        };
        let set = |doc: &Value| json!({ "doc": doc, "name": "w", "expr": "1" });
        assert_eq!(heard("variable.set", set(&part), &asm), (false, true));
        assert_eq!(heard("variable.set", set(&part), &part), (true, false));
        assert_eq!(heard("variable.set", set(&other), &asm), (false, false));
        assert_eq!(heard("variable.set", set(&asm), &part), (false, false));
        assert_eq!(heard("doc.new", json!({}), &asm), (false, false));
    }
}
