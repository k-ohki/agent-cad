//! 自動の回復用の保存（D114）。落ちたり、保存せずに終わったりしたときに、次の起動で作業を戻す。
//!
//! 動いている本体ごとに 1 つのフォルダを持ち、保存していない変更のある CAD データの定義を 1 つのファイル（`recovery.json`）に書く。
//! 書くのは [`crate::server`] で、変わったときだけ。保存していない変更が無くなれば、ファイルを消す。
//! フォルダの `lock` を開いたままロックしておくので、ロックできるフォルダは、もう動いていない本体のもの。

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::workspace::Workspace;

const FORMAT: &str = "agentcad.recovery/1";
const FILE: &str = "recovery.json";
const LOCK: &str = "lock";

/// CAD データの写し。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Copy {
    /// 書いたときの CAD データの ID（アセンブリの部品・図面のモデルを指すのに使う）。
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub kind: String,
    /// `None` は、ファイルのまま変わっていない CAD データ。
    pub definition: Option<serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    format: String,
    /// 書いた時刻。
    time: String,
    /// 使われる CAD データが先。
    docs: Vec<Copy>,
}

/// 戻せる CAD データ。
#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub time: String,
    pub name: String,
    pub path: Option<String>,
    pub kind: String,
}

pub struct Recovery {
    base: PathBuf,
    own: PathBuf,
    /// 開いている間、このフォルダが使われていることを示す。
    _lock: File,
    /// 最後に書いた CAD データ。
    written: String,
}

/// 置き場所: 利用者ごとの、アプリのデータのフォルダ。
pub fn default_folder() -> Option<PathBuf> {
    let from = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let home = || from("HOME");
    let data = if cfg!(windows) {
        from("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else {
        from("XDG_STATE_HOME").or_else(|| home().map(|h| h.join(".local/state")))
    };
    Some(data?.join("AgentCAD").join("recovery"))
}

fn problem(e: std::io::Error) -> Error {
    Error(format!("回復用の保存ができません: {e}"))
}

fn json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| Error(e.to_string()))
}

/// 動いていない本体のフォルダなら、ロックして返す。
fn claim(folder: &Path) -> Option<File> {
    let lock = File::options().write(true).open(folder.join(LOCK)).ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

/// 自分たちの書いたものだけを消す（ほかのものが入っていれば、フォルダは残る）。
fn remove(folder: &Path, lock: File) {
    let _ = fs::remove_file(folder.join(FILE));
    drop(lock); // Windows では、開いたままのファイルを消せない
    let _ = fs::remove_file(folder.join(LOCK));
    let _ = fs::remove_dir(folder);
}

fn read(folder: &Path) -> Option<Snapshot> {
    let text = fs::read(folder.join(FILE)).ok()?;
    let snapshot: Snapshot = serde_json::from_slice(&text).ok()?;
    (snapshot.format == FORMAT).then_some(snapshot)
}

impl Recovery {
    pub fn start(base: &Path) -> Result<Recovery> {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let own = base.join(format!("{}-{}", time.as_nanos(), std::process::id()));
        fs::create_dir_all(&own).map_err(problem)?;
        let lock = File::create(own.join(LOCK)).map_err(problem)?;
        lock.lock().map_err(problem)?;
        Ok(Recovery {
            base: base.into(),
            own,
            _lock: lock,
            written: String::new(),
        })
    }

    /// 保存していない変更を書く。前と同じなら何もしない。
    pub fn keep(&mut self, ws: &Workspace) -> Result<()> {
        let docs = ws.unsaved_copies();
        let file = self.own.join(FILE);
        if docs.is_empty() {
            if !self.written.is_empty() {
                fs::remove_file(&file).map_err(problem)?;
                self.written.clear();
            }
            return Ok(());
        }
        let now = json(&docs)?;
        if now == self.written {
            return Ok(());
        }
        let snapshot = Snapshot {
            format: FORMAT.into(),
            time: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            docs,
        };
        // 途中で落ちても前のものが残るように、別の名前で書いてから替える
        let new = self.own.join("recovery.new");
        fs::write(&new, json(&snapshot)?).map_err(problem)?;
        fs::rename(&new, &file).map_err(problem)?;
        self.written = now;
        Ok(())
    }

    /// 動いていない本体のフォルダ（古い順）。戻すものの無いフォルダは片づける。
    fn left(&self) -> Vec<(PathBuf, File, Snapshot)> {
        let Ok(folders) = fs::read_dir(&self.base) else {
            return vec![];
        };
        let folders = folders.flatten().map(|f| f.path());
        let mut folders: Vec<PathBuf> = folders.filter(|f| f.is_dir() && *f != self.own).collect();
        folders.sort();
        let mut left = vec![];
        for folder in folders {
            let Some(lock) = claim(&folder) else { continue };
            if !folder.join(FILE).exists() {
                remove(&folder, lock);
            } else if let Some(snapshot) = read(&folder) {
                left.push((folder, lock, snapshot));
            }
        }
        left
    }

    /// 前に保存されずに終わった CAD データ。
    pub fn found(&self) -> Vec<Found> {
        let left = self.left();
        let of = |s: &Snapshot| {
            let changed = s.docs.iter().filter(|d| d.definition.is_some());
            let rows = changed.map(|d| Found {
                time: s.time.clone(),
                name: d.name.clone(),
                path: d.path.clone(),
                kind: d.kind.clone(),
            });
            rows.rev().collect::<Vec<_>>()
        };
        left.iter().flat_map(|(_, _, s)| of(s)).collect()
    }

    /// 全部戻す。返り値は、戻した CAD データの ID と、戻せなかったものの説明。戻せなかったものがあれば、写しは残す。
    pub fn restore(&mut self, ws: &mut Workspace) -> Result<(Vec<String>, Vec<String>)> {
        let (mut ids, mut notes) = (vec![], vec![]);
        for (folder, lock, snapshot) in self.left() {
            let (made, failed) = ws.restore(snapshot.docs);
            ids.extend(made);
            if failed.is_empty() {
                self.keep(ws)?; // 前の写しは、こちらに書いてから消す
                remove(&folder, lock);
            }
            notes.extend(failed);
        }
        Ok((ids, notes))
    }

    /// 戻さずに捨てる。
    pub fn discard(&self) {
        for (folder, lock, _) in self.left() {
            remove(&folder, lock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Kernel;
    use crate::part::features::SketchFeature;
    use crate::part::{Feature, PlaneRef};
    use crate::quat;

    fn sketch(ws: &mut Workspace, id: &str) {
        let part = ws.part_mut(id).unwrap();
        part.add(Feature::new(SketchFeature::on(PlaneRef::Plane("Front".into()))));
    }

    #[test]
    fn unsaved_work_comes_back_after_a_crash() {
        let base = std::env::temp_dir().join(format!("agentcad-recovery-{}", std::process::id()));
        let mut ws = Workspace::new(Kernel::Prism);
        let mut first = Recovery::start(&base).unwrap();
        let part = ws.new_part("箱");
        first.keep(&ws).unwrap();
        assert!(!first.own.join(FILE).exists()); // 作っただけの CAD データは残さない
        sketch(&mut ws, &part);
        let asm = ws.new_assembly("組");
        let a = ws.assembly(&asm).unwrap();
        a.add("箱<1>", &part, [1.0, 2.0, 3.0], quat::IDENTITY, None);
        first.keep(&ws).unwrap();

        // 動いている間は、ほかの本体からは見えない
        let mut second = Recovery::start(&base).unwrap();
        assert!(second.found().is_empty());
        drop(first); // 落ちた
        let names: Vec<String> = second.found().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["組", "箱"]);

        let mut again = Workspace::new(Kernel::Prism);
        let (ids, notes) = second.restore(&mut again).unwrap();
        assert!(notes.is_empty() && ids.len() == 2);
        assert!(again.entries().all(|(_, e)| e.is_unsaved()));
        let c = again
            .assembly(&ids[1])
            .unwrap()
            .component("箱<1>")
            .unwrap()
            .clone();
        assert_eq!((c.position, &c.source), ([1.0, 2.0, 3.0], &ids[0]));
        assert_eq!(again.part(&ids[0]).unwrap().features().len(), 1);
        assert!(second.found().is_empty() && second.own.join(FILE).exists());

        // 「保存しない」と答えたら、残さない
        ids.iter().for_each(|id| again.dont_ask(id).unwrap());
        second.keep(&again).unwrap();
        assert!(!second.own.join(FILE).exists());
        drop(second);
        let third = Recovery::start(&base).unwrap();
        third.discard();
        assert_eq!(fs::read_dir(&base).unwrap().count(), 1); // 空のフォルダは片づいている
        drop(third);
        fs::remove_dir_all(&base).unwrap();
    }
}
