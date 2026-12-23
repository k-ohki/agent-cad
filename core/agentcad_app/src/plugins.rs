//! プラグイン（D98）: 本体に機能を足す、別のプロセスのプログラム。
//!
//! `plugins/<ID>/plugin.json` に、起動のしかたと受け持つ API のメソッドを書く:
//!
//! ```json
//! {
//!   "name": "AI アシスタント",
//!   "command": ["{python}", "main.py"],
//!   "methods": ["agent.chat", "agent.poll"],
//!   "panel": "panel.js"
//! }
//! ```
//!
//! - プロセスは、受け持つメソッドが初めて呼ばれたときに起動する（使わなければ、Python などは要らない）
//! - 本体は標準入力に 1 行 1 つの依頼 `{"id", "method", "params"}` を書き、プラグインは標準出力に 1 行 1 つの返事
//!   `{"id", "result"}` か `{"id", "error": {"message"}}` を書く。返事の順は問わない
//! - 標準入力が閉じたら（本体が終わったら）、プラグインも終わる
//! - CAD の操作は、画面と同じ API（環境変数 `AGENTCAD_URL` の `/rpc`）で行う
//! - `panel` は画面に足す JavaScript のモジュール（`web/` フォルダの中のファイル）。起動時に読まれ、`init(host)` が呼ばれる

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{fail, Error, Result};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    name: String,
    /// 起動するプログラムと引数。`{python}` は、設定された Python になる。作業フォルダはプラグインのフォルダ。
    command: Vec<String>,
    methods: Vec<String>,
    #[serde(default)]
    panel: Option<String>,
}

/// リポジトリの直下の `agentcad.config.json`（PC ごとの設定）。
#[derive(Default, Deserialize)]
struct Config {
    python: Option<String>,
}

/// 画面に渡す、プラグインの一覧の 1 つ。
#[derive(Serialize)]
pub struct Listed<'a> {
    id: &'a str,
    name: &'a str,
    /// 画面に足すモジュールの URL。
    panel: Option<String>,
    /// プロセスが動いているか。
    running: bool,
}

struct Plugin {
    id: String,
    folder: PathBuf,
    manifest: Manifest,
    process: Mutex<Option<Arc<Process>>>,
}

pub struct Plugins {
    plugins: Vec<Plugin>,
    python: OsString,
    /// 本体の URL。
    url: OnceLock<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// 使う Python: 環境変数 AGENTCAD_PYTHON → agentcad.config.json の `python` → PATH の Python。
fn python(root: &Path) -> OsString {
    let configured = || {
        let text = std::fs::read(root.join("agentcad.config.json")).ok()?;
        serde_json::from_slice::<Config>(&text).ok()?.python
    };
    std::env::var_os("AGENTCAD_PYTHON")
        .or_else(|| configured().map(Into::into))
        .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into())
}

impl Plugins {
    /// `root`（リポジトリ）の `plugins/` にあるプラグイン。読めないものは、理由を出して飛ばす。
    pub fn find(root: &Path) -> Plugins {
        let folders = std::fs::read_dir(root.join("plugins"));
        let mut plugins = Vec::new();
        for folder in folders.into_iter().flatten().flatten().map(|f| f.path()) {
            let file = folder.join("plugin.json");
            let Ok(text) = std::fs::read(&file) else {
                continue;
            };
            match serde_json::from_slice::<Manifest>(&text) {
                Ok(manifest) if !manifest.command.is_empty() => plugins.push(Plugin {
                    id: folder.file_name().unwrap_or_default().to_string_lossy().into(),
                    folder,
                    manifest,
                    process: Mutex::default(),
                }),
                Ok(_) => eprintln!("プラグインを読めません（{}）: command が空です", file.display()),
                Err(e) => eprintln!("プラグインを読めません（{}）: {e}", file.display()),
            }
        }
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        Plugins {
            plugins,
            python: python(root),
            url: OnceLock::new(),
        }
    }

    /// 本体の URL を決める（待ち受けを始めてから）。
    pub fn set_url(&self, url: String) {
        let _ = self.url.set(url);
    }

    pub fn list(&self) -> Vec<Listed<'_>> {
        let mut rows = Vec::new();
        for p in &self.plugins {
            rows.push(Listed {
                id: &p.id,
                name: &p.manifest.name,
                panel: p
                    .manifest
                    .panel
                    .as_ref()
                    .map(|f| format!("/plugins/{}/{f}", p.id)),
                running: lock(&p.process).as_ref().is_some_and(|p| p.is_running()),
            });
        }
        rows
    }

    /// 画面のファイル `/plugins/<ID>/<ファイル>` のあるフォルダと、その中のパス。
    pub fn web_file<'a>(&self, path: &'a str) -> Option<(PathBuf, &'a str)> {
        let (id, file) = path.strip_prefix("/plugins/")?.split_once('/')?;
        let plugin = self.plugins.iter().find(|p| p.id == id)?;
        Some((plugin.folder.join("web"), file))
    }

    /// メソッドを受け持つプラグインに頼む。受け持つものが無ければ `None`。
    pub fn call(&self, method: &str, params: &Value) -> Option<Result<String>> {
        let handles = |p: &&Plugin| p.manifest.methods.iter().any(|m| m == method);
        let plugin = self.plugins.iter().find(handles)?;
        let process = plugin.process(&self.python, self.url.get().map_or("", String::as_str));
        Some(process.and_then(|p| p.call(&plugin.manifest.name, method, params)))
    }
}

impl Plugin {
    /// 動いているプロセス。動いていなければ起動する。
    fn process(&self, python: &OsString, url: &str) -> Result<Arc<Process>> {
        let mut process = lock(&self.process);
        if let Some(running) = process.as_ref().filter(|p| p.is_running()) {
            return Ok(running.clone());
        }
        let mut words = self.manifest.command.iter().map(|word| match word.as_str() {
            "{python}" => python.clone(),
            word => word.into(),
        });
        let program = words.next().unwrap_or_default();
        let mut command = Command::new(&program);
        command
            .args(words)
            .current_dir(&self.folder)
            .env("AGENTCAD_URL", url)
            .env("PYTHONUTF8", "1");
        let started = Process::start(command).map_err(|e| {
            let name = &self.manifest.name;
            let program = program.to_string_lossy();
            Error(format!(
                "「{name}」を起動できません（{program}）: {e}。Python の場所は agentcad.config.json の python に書きます"
            ))
        })?;
        Ok(process.insert(Arc::new(started)).clone())
    }
}

/// 返事を待っている依頼（番号 → 返事の渡し先）。プロセスが終わったら `None`。
type Waiting = Arc<Mutex<Option<HashMap<u64, Sender<Answer>>>>>;

#[derive(Deserialize)]
struct Answer {
    id: u64,
    #[serde(default)]
    result: Value,
    error: Option<Failure>,
}

#[derive(Deserialize)]
struct Failure {
    message: String,
}

struct Process {
    child: Mutex<Child>,
    input: Mutex<ChildStdin>,
    waiting: Waiting,
    last_id: Mutex<u64>,
    /// 標準エラーの最後の行（すぐに終わってしまったときの理由になる）。
    last_error: Arc<Mutex<String>>,
}

impl Process {
    fn start(mut command: Command) -> std::io::Result<Process> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let missing = || std::io::Error::other("標準入出力がありません");
        let input = child.stdin.take().ok_or_else(missing)?;
        let output = child.stdout.take().ok_or_else(missing)?;
        let errors = child.stderr.take().ok_or_else(missing)?;

        let last_error = Arc::new(Mutex::new(String::new()));
        let last = last_error.clone();
        let log = thread::spawn(move || {
            for line in BufReader::new(errors).lines().map_while(std::result::Result::ok) {
                eprintln!("{line}");
                if !line.trim().is_empty() {
                    *lock(&last) = line;
                }
            }
        });
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let answers = waiting.clone();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(std::result::Result::ok) {
                let Ok(answer) = serde_json::from_str::<Answer>(&line) else {
                    eprintln!("{line}");
                    continue;
                };
                let asked = lock(&answers).as_mut().and_then(|w| w.remove(&answer.id));
                if let Some(asked) = asked {
                    let _ = asked.send(answer);
                }
            }
            let _ = log.join(); // 終わった理由を読み終えてから、待っている依頼に知らせる
            *lock(&answers) = None;
        });
        Ok(Process {
            child: Mutex::new(child),
            input: Mutex::new(input),
            waiting,
            last_id: Mutex::new(0),
            last_error,
        })
    }

    fn is_running(&self) -> bool {
        lock(&self.waiting).is_some()
    }

    fn call(&self, name: &str, method: &str, params: &Value) -> Result<String> {
        let id = {
            let mut last = lock(&self.last_id);
            *last += 1;
            *last
        };
        let (sender, receiver) = channel();
        match lock(&self.waiting).as_mut() {
            Some(waiting) => drop(waiting.insert(id, sender)),
            None => drop(sender),
        }
        let line = format!("{}\n", json!({"id": id, "method": method, "params": params}));
        let sent = lock(&self.input).write_all(line.as_bytes());
        // 送れなくても、終わった理由を読み終えるまで待つ（渡し先が消えると、受け取りは失敗する）
        match receiver.recv() {
            Ok(Answer { error: Some(e), .. }) => Err(Error(e.message)),
            Ok(Answer { result, .. }) if sent.is_ok() => Ok(result.to_string()),
            _ => {
                let why = lock(&self.last_error).clone();
                fail!(
                    "「{name}」が終了しました: {}",
                    if why.is_empty() {
                        "理由は不明です"
                    } else {
                        &why
                    }
                )
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let mut child = lock(&self.child);
        let _ = child.kill();
        let _ = child.wait();
    }
}
