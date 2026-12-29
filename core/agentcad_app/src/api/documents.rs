//! CAD データ（作る・開く・保存・書き出す）、元に戻す、変数、ウィンドウと表示の設定。

use base64::prelude::{Engine, BASE64_STANDARD};
use indexmap::IndexSet;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::state::{Mesh, Reply};
use super::{dialogs, Api, Change, Doc, Done, Imported, Nothing, Settings};
use crate::error::{fail, Error, Result};
use crate::exchange::Exported;
use crate::expr::{is_identifier, references, Variables};
use crate::geom::P3;
use crate::history::Undoable;
use crate::kernel::{Detail, Kernel};
use crate::part::PartDocument;
use crate::paths;
use crate::preferences::Values;
use crate::recovery::{Found, Recovery};
use crate::workspace::{Progress, Saved};

/// デモ部品: 板（板 + ボス + 穴 + フィレット。幅は変数 width）と車（D63。変数 width・wheel_r）。
const DEMOS: [(&str, &str, &str); 2] = [
    ("plate", "Demo", include_str!("../../demos/plate.json")),
    ("car", "Car", include_str!("../../demos/car.json")),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Detailed {
    doc: String,
    detail: Detail,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Named {
    pub name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Group {
    doc: String,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Demo {
    kind: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Open {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Save {
    doc: String,
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Import {
    doc: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Export {
    doc: String,
    path: String,
    /// coarse / standard / fine（STEP は曲面のまま書くので関係ない）
    quality: Option<String>,
}

/// 戻した CAD データ（使われるものが先）と、戻せなかったものの説明。
#[derive(Serialize)]
pub(super) struct Restored {
    docs: Vec<String>,
    notes: Vec<String>,
}

/// 面の形。平らな面なら原点と法線、円筒なら軸の上の点・向き・半径。
#[derive(Serialize)]
pub(super) struct FaceShape {
    name: String,
    /// plane / cylinder / other
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<P3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    direction: Option<P3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StateOf {
    doc: String,
    /// `false` なら、メッシュを省く（画面は前のメッシュを使い続ける）。
    mesh: Option<bool>,
    /// 体積を載せるか。省くと、表示の設定に従う。
    volume: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Unsaved {
    doc: Option<String>,
    /// 画面に出したままの CAD データ。あれば、`doc` と一緒に閉じる CAD データ（[`Closing`]）も調べる。
    keep: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Closing {
    doc: String,
    /// 画面に出したままの CAD データ。あれば、`doc` だけが使っていた部品も一緒に閉じ、ほかの CAD データが使っている間は `doc` も閉じない。
    keep: Option<Vec<String>>,
}

#[derive(Serialize)]
pub(super) struct Closed {
    closed: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Docs {
    docs: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Variable {
    doc: String,
    name: String,
    /// 式か数。空なら変数を消す。
    expr: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsChange {
    show_volume: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreferencesChange {
    #[serde(default)]
    change: Values,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Since {
    since: Option<u64>,
    me: Option<String>,
    /// 画面に出している CAD データ
    doc: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PickPath {
    /// open / save
    mode: String,
    doc: Option<String>,
    /// 書き出す形式の拡張子
    ext: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Picture {
    path: String,
    /// PNG の中身（base64）
    png: String,
}

#[derive(Serialize)]
pub(super) struct SavedPicture {
    path: String,
}

#[derive(Serialize)]
pub(super) struct KernelInfo {
    name: &'static str,
    available: Vec<&'static str>,
    /// CAD データのウィンドウを殻が作るか。
    shell_windows: bool,
    /// 殻が足した書き出しの拡張子。
    exporters: Vec<&'static str>,
    importers: Vec<&'static str>,
}

#[derive(Serialize)]
pub(super) struct Listed<'a> {
    doc: &'a str,
    name: &'a str,
    path: Option<&'a str>,
    kind: &'static str,
    modified: bool,
    /// 直接使っている CAD データ（アセンブリの部品、図面のモデル）
    uses: IndexSet<String>,
}

#[derive(Serialize)]
pub(super) struct Revision {
    rev: u64,
    /// 自分以外が何か変えた
    others: bool,
    /// そのうち、画面に出している CAD データそのもの（かもしれない）
    own: bool,
    /// そのうち、画面に出している CAD データが中で使っている CAD データ
    parts: bool,
    /// 画面を AI と共有しているか（D182）
    sharing: bool,
}

#[derive(Serialize)]
pub(super) struct Opened {
    opened: bool,
}

#[derive(Serialize)]
pub(super) struct Picked {
    /// 取り消しは `None`。
    path: Option<String>,
    /// ダイアログを出せたか。出せなければ、画面はパスの入力欄に切り替える。
    available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

impl Api {
    pub(super) fn kernel_info(&mut self, _: Nothing) -> Result<KernelInfo> {
        Ok(KernelInfo {
            name: self.ws.kernel.name(),
            available: Kernel::names(),
            shell_windows: self.window_opener.is_some(),
            exporters: self.extras.exporters.iter().map(|e| e.0).collect(),
            importers: self.extras.importers.iter().map(|e| e.0).collect(),
        })
    }

    fn listed(&self) -> impl Iterator<Item = (Listed<'_>, bool)> {
        self.ws.entries().map(|(doc, e)| {
            let row = Listed {
                doc,
                name: &e.name,
                path: e.path.as_deref(),
                kind: e.doc.kind(),
                modified: e.is_modified(),
                uses: self.ws.sources(doc),
            };
            (row, e.is_unsaved())
        })
    }

    pub(super) fn doc_list(&mut self, _: Nothing) -> Result<Vec<Listed<'_>>> {
        Ok(self.listed().map(|(row, _)| row).collect())
    }

    /// 閉じる前に保存を聞く CAD データ（`doc` を省くと、開いている全部）。部品も一緒に保存するアセンブリ・図面を先に並べる（D86）。
    pub(super) fn doc_unsaved(&mut self, p: Unsaved) -> Result<Vec<Listed<'_>>> {
        if let Some(doc) = &p.doc {
            self.ws.entry(doc)?;
        }
        let closing = match (&p.doc, &p.keep) {
            (Some(doc), Some(keep)) => Some(self.ws.closed_with(doc, keep)),
            (Some(doc), None) => Some(vec![doc.clone()]),
            (None, _) => None,
        };
        let wanted = |row: &Listed| closing.as_ref().is_none_or(|c| c.iter().any(|d| d == row.doc));
        let asked = self.listed().filter(|(row, unsaved)| *unsaved && wanted(row));
        let mut rows: Vec<Listed> = asked.map(|(row, _)| row).collect();
        rows.sort_by_key(|row| {
            ["assembly", "drawing", "part"]
                .iter()
                .position(|k| *k == row.kind)
        });
        Ok(rows)
    }

    /// 「保存しない」と答えた CAD データ。このあと変えなければ、閉じるときにもう聞かない。
    pub(super) fn doc_dont_ask(&mut self, p: Docs) -> Result<Done> {
        p.docs.iter().try_for_each(|doc| self.ws.dont_ask(doc))?;
        Ok(Done {})
    }

    /// 前に保存されずに終わった CAD データ（D114）。
    pub(super) fn recovery_list(&mut self, _: Nothing) -> Result<Vec<Found>> {
        Ok(self.recovery.as_ref().map(Recovery::found).unwrap_or_default())
    }

    pub(super) fn recovery_restore(&mut self, _: Nothing) -> Result<Restored> {
        let Some(recovery) = &mut self.recovery else {
            fail!("回復用の保存をしていません");
        };
        let (docs, notes) = recovery.restore(&mut self.ws)?;
        Ok(Restored { docs, notes })
    }

    pub(super) fn recovery_discard(&mut self, _: Nothing) -> Result<Done> {
        if let Some(recovery) = &self.recovery {
            recovery.discard();
        }
        Ok(Done {})
    }

    pub(super) fn doc_new(&mut self, p: Named) -> Result<Reply<'_>> {
        let doc = self.ws.new_part(p.name.as_deref().unwrap_or("Part"));
        self.state(&doc)
    }

    /// 動作確認用の部品。
    pub(super) fn doc_demo(&mut self, p: Demo) -> Result<Reply<'_>> {
        let kind = p.kind.as_deref().unwrap_or("plate");
        let Some((_, name, definition)) = DEMOS.iter().find(|(k, ..)| *k == kind) else {
            fail!("未知のデモ: {kind}");
        };
        let definition = serde_json::from_str(definition).map_err(|e| Error(e.to_string()))?;
        let part = PartDocument::from_value(self.ws.kernel, definition)?;
        let doc = self.ws.regenerate_and_insert(part, name, None);
        self.ws.progress.set(None);
        self.state(&doc)
    }

    pub(super) fn doc_open(&mut self, p: Open) -> Result<Reply<'_>> {
        let doc = self.ws.open(&p.path)?;
        // 表示のメッシュを作るのも時間がかかるので、進み具合を「表示の準備」にしておく
        let board = self.ws.progress.clone();
        board.set(Some(Progress {
            title: format!("{} を開いています", self.ws.entry(&doc)?.name),
            step: "表示の準備".into(),
            done: 1,
            total: 1,
        }));
        let notes = self.ws.open_notes.clone(); // STEP で読めなかった立体など
        let state = self.state(&doc);
        board.set(None);
        Ok(state?.warned(notes))
    }

    /// CAD データの状態。
    pub(super) fn doc_state(&mut self, p: StateOf) -> Result<Reply<'_>> {
        let volume = p.volume.unwrap_or(self.settings.show_volume);
        self.state_showing(&p.doc, p.mesh.unwrap_or(true), volume)
    }

    /// 細かさを替えた表示メッシュ（D161）。替えられない形は `None`。
    pub(super) fn doc_mesh(&mut self, p: Detailed) -> Result<Option<Mesh<'_>>> {
        self.ws.entry(&p.doc)?;
        let Some(mesh) = self.ws.detailed_mesh(&p.doc, p.detail) else {
            return Ok(None);
        };
        let colors = self.ws.face_colors(&p.doc);
        let part = self.ws.part(&p.doc).ok();
        let own = part.map_or("", |d| d.definition.appearance.part_color());
        Ok(Some(Mesh::of(&mesh, own, colors)))
    }

    /// パートの面の形の一覧（メッシュからの推定ではなく、カーネルの答え）。
    pub(super) fn doc_faces(&mut self, p: Doc) -> Result<Vec<FaceShape>> {
        let Some(body) = &self.ws.part(&p.doc)?.body else {
            return Ok(vec![]);
        };
        let labels = body.names.face_labels();
        let faces = labels.iter().enumerate().map(|(i, name)| {
            let cylinder = body.shape.face_cylinder(i);
            let plane = body.shape.face_plane(i).filter(|_| cylinder.is_none());
            let (kind, origin, direction) = match (cylinder, plane) {
                (Some(c), _) => ("cylinder", Some(c.point), Some(c.direction)),
                (None, Some(p)) => ("plane", Some(p.origin), Some(p.normal)),
                (None, None) => ("other", None, None),
            };
            FaceShape {
                name: name.clone(),
                kind,
                origin,
                direction,
                radius: cylinder.map(|c| c.radius),
            }
        });
        Ok(faces.collect())
    }

    pub(super) fn doc_save(&mut self, p: Save) -> Result<Saved> {
        self.ws.save(&p.doc, p.path.as_deref())
    }

    /// パート・アセンブリを STEP・STL・3MF・OBJ・GLB に書き出す（拡張子で形式を決める。D71・D74・D89）。
    pub(super) fn doc_export(&mut self, p: Export) -> Result<Exported> {
        let ext = paths::extension(&p.path);
        if let Some((_, export)) = self.extras.exporters.iter().find(|e| e.0 == ext) {
            return export(&mut self.ws, &p.doc, &paths::absolute_path(&p.path));
        }
        let quality = p.quality.as_deref().unwrap_or("standard");
        self.ws.export(&p.doc, &p.path, quality)
    }

    /// 本体の知らない形式のファイルを、開いている CAD データに読み込む（形式は殻が足す。D166）。
    pub(super) fn doc_import(&mut self, p: Import) -> Result<Imported> {
        let ext = paths::extension(&p.path);
        let Some((_, import)) = self.extras.importers.iter().find(|e| e.0 == ext) else {
            fail!(".{ext} は読み込めません（ウォークスルーの配置は、デスクトップ版で読み込めます）");
        };
        import(&mut self.ws, &p.doc, &paths::absolute_path(&p.path))
    }

    pub(super) fn doc_close(&mut self, p: Closing) -> Result<Closed> {
        let closed = match &p.keep {
            Some(keep) => self.ws.closed_with(&p.doc, keep),
            None => vec![p.doc],
        };
        for doc in &closed {
            self.sessions.remove(doc);
            self.drags.remove(doc);
            self.pending_mates.remove(doc);
            self.dragged.remove(doc);
            self.ws.close(doc);
        }
        Ok(Closed { closed })
    }

    pub(super) fn undo(&mut self, p: Doc) -> Result<Reply<'_>> {
        self.ws.undo(&p.doc)?;
        self.state(&p.doc)
    }

    /// 元に戻すときの 1 回分にまとめ始める（`label` あり）・終わる（なし）。
    pub(super) fn edit_group(&mut self, p: Group) -> Result<Done> {
        self.ws.group_edits(&p.doc, p.label)?;
        Ok(Done {})
    }

    pub(super) fn doc_clear(&mut self, p: Doc) -> Result<Reply<'_>> {
        if self.ws.kind(&p.doc)? == "part" {
            self.close_session(&p.doc)?;
        }
        self.ws.clear(&p.doc)?;
        self.state(&p.doc)
    }

    pub(super) fn redo(&mut self, p: Doc) -> Result<Reply<'_>> {
        self.ws.redo(&p.doc)?;
        self.state(&p.doc)
    }

    pub(super) fn variable_set(&mut self, p: Variable) -> Result<Reply<'_>> {
        let name = p.name;
        if !is_identifier(&name) {
            fail!("変数名に使えません: {name}");
        }
        let expr = match &p.expr {
            Value::Null => String::new(),
            Value::String(s) => s.trim().into(),
            other => other.to_string(),
        };
        if !expr.is_empty() {
            references(&expr)?; // 読めない式は、変える前に断る
        }
        let label = format!("変数 {name}");
        let set = |variables: &mut Variables| {
            if expr.is_empty() {
                variables.shift_remove(&name);
            } else {
                variables.insert(name, expr);
            }
            Ok(())
        };
        if self.ws.entry(&p.doc)?.doc.kind() == "assembly" {
            let assembly = self.ws.assembly(&p.doc)?;
            assembly.transaction(&label, |a| set(&mut a.definition.variables))?;
        } else {
            let part = self.ws.part_mut(&p.doc)?;
            part.transaction(&label, |d| set(&mut d.definition.variables))?;
        }
        self.state(&p.doc)
    }

    // ------------------------------------------------------------ 画面
    /// 表示の設定を変えて、全部の設定を返す（引数なしなら読むだけ）。
    pub(super) fn ui_settings(&mut self, p: SettingsChange) -> Result<Settings> {
        if let Some(show) = p.show_volume {
            self.settings.show_volume = show;
        }
        Ok(self.settings)
    }

    /// 画面の設定を変えて、全部を返す（引数なしなら読むだけ）。
    pub(super) fn ui_preferences(&mut self, p: PreferencesChange) -> Result<Values> {
        if !p.change.is_empty() {
            self.preferences.change(p.change)?;
        }
        Ok(self.preferences.values().clone())
    }

    pub(super) fn ws_rev(&mut self, p: Since) -> Result<Revision> {
        let since = p.since.unwrap_or(0);
        let rev = self.revisions.last;
        let sharing = self.ws.screen.sharing();
        let Some(changed) = self.revisions.changed_by_others(since, p.me.as_deref()) else {
            return Ok(Revision {
                rev,
                others: true,
                own: true,
                parts: true,
                sharing,
            });
        };
        let shown = p.doc.as_deref().unwrap_or_default();
        let own = |c: &&Change| c.doc == shown || (c.saved && self.ws.uses(&c.doc, shown));
        let parts = |c: &&Change| c.doc != shown && self.ws.uses(shown, &c.doc);
        Ok(Revision {
            rev,
            others: !changed.is_empty(),
            own: changed.iter().any(own),
            parts: changed.iter().any(parts),
            sharing,
        })
    }

    /// CAD データを新しいウィンドウで開く（一般的な 3D CAD のように、CAD データごとのウィンドウ）。殻が無ければ `opened: false` を返し、
    /// ブラウザが開く。
    pub(super) fn ui_open_window(&mut self, p: Doc) -> Result<Opened> {
        let name = &self.ws.entry(&p.doc)?.name;
        if let Some(open) = &self.window_opener {
            open(&p.doc, name);
        }
        Ok(Opened {
            opened: self.window_opener.is_some(),
        })
    }

    /// 時間のかかる処理の進み具合。サーバは、処理の途中でも返せるように、ロックの外で答える（D69）。
    pub(super) fn ui_progress(&mut self, _: Nothing) -> Result<Option<Progress>> {
        Ok(self.ws.progress.get())
    }

    /// 画面で描いた絵を PNG に保存する（D165）。
    pub(super) fn ui_save_picture(&mut self, p: Picture) -> Result<SavedPicture> {
        let mut path = paths::absolute_path(&p.path);
        if paths::extension(&path) != "png" {
            path.push_str(".png");
        }
        let png = BASE64_STANDARD.decode(&p.png).unwrap_or_default();
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            fail!("PNG の画像ではありません");
        }
        std::fs::write(&path, png).map_err(|e| Error::new(format!("保存できません: {path}（{e}）")))?;
        Ok(SavedPicture { path })
    }

    /// OS のファイルのダイアログでパスを選ぶ。
    pub(super) fn ui_pick_path(&mut self, p: PickPath) -> Result<Picked> {
        let ext = p.ext.as_deref().unwrap_or("usda");
        let entry = p.doc.as_ref().and_then(|doc| self.ws.entry(doc).ok());
        let (folder, name) = match entry.map(|e| (e, &e.path)) {
            Some((_, Some(path))) => (paths::folder(path), paths::stem(path)),
            Some((e, None)) => (self.last_folder.clone(), e.name.as_str()),
            None => (self.last_folder.clone(), ""),
        };
        let name = match name {
            "" => String::new(),
            name => format!("{name}.{ext}"),
        };
        Ok(match dialogs::pick(&p.mode, &folder, &name, ext)? {
            Ok(path) => {
                if let Some(path) = &path {
                    self.last_folder = paths::folder(path);
                }
                Picked {
                    path,
                    available: true,
                    reason: None,
                }
            }
            Err(reason) => Picked {
                path: None,
                available: false,
                reason: Some(reason),
            },
        })
    }
}
