//! 起動のしかた。ブラウザ版（`main.rs`）とデスクトップ版の殻（`app/src-tauri`）で共用する。

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::api::{Api, Extras, WindowOpener};
use crate::error::{Error, Result};
use crate::kernel::Kernel;
use crate::preferences::Preferences;
use crate::recovery::Recovery;
use crate::server::Server;
use crate::workspace::Workspace;

const USAGE: &str = "使い方: agentcad [オプション]
  --port 番号          待ち受けるポート（既定 8710。0 なら空いているポート）
  --kernel 名前        形状カーネル（auto / brep / prism）
  --demo [plate|car]   デモ部品を開いて始める
  --no-browser         ブラウザを開かない
  --exit-with-stdin    標準入力が閉じたら終わる（スクリプトから起動したとき、スクリプトが落ちても残さないため）";

pub struct Options {
    pub port: u16,
    pub kernel: String,
    pub demo: Option<String>,
    pub browser: bool,
    pub exit_with_stdin: bool,
}

impl Options {
    pub fn parse(args: impl Iterator<Item = String>) -> Result<Options> {
        let mut options = Options {
            port: 8710,
            kernel: "auto".into(),
            demo: None,
            browser: true,
            exit_with_stdin: false,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| Error(format!("{arg} の値がありません")))
            };
            match arg.as_str() {
                "--port" => {
                    let text = value()?;
                    let port = text.parse();
                    options.port = port.map_err(|_| Error(format!("ポートが不正です: {text}")))?;
                }
                "--kernel" => options.kernel = value()?,
                "--demo" => {
                    let kind = args.next_if(|a| !a.starts_with("--"));
                    options.demo = Some(kind.unwrap_or_else(|| "plate".into()));
                }
                "--no-browser" => options.browser = false,
                "--exit-with-stdin" => options.exit_with_stdin = true,
                _ => return Err(Error(format!("知らないオプションです: {arg}\n\n{USAGE}"))),
            }
        }
        Ok(options)
    }

    /// データのフォルダの中の `name` の場所。環境変数 `variable` で変えられる。スクリプトから起動したときは、残さない。
    fn kept(&self, variable: &str, name: &str) -> Option<PathBuf> {
        let configured = std::env::var_os(variable).map(PathBuf::from);
        let usual = || data_folder().filter(|_| !self.exit_with_stdin);
        configured.or_else(|| Some(usual()?.join(name)))
    }

    /// 待ち受けを始める（答え始めるのは [`Server::run`]）。
    /// `open_window` は、CAD データのウィンドウを作るもの（デスクトップ版だけ。無ければブラウザのタブになる）。
    /// `extras` は、殻が足す書き出しと読み込み。
    pub fn start(&self, open_window: Option<WindowOpener>, extras: Extras) -> Result<Server> {
        let mut api = Api::new(Workspace::new(Kernel::by_name(&self.kernel)?));
        api.window_opener = open_window;
        api.extras = extras;
        if let Some(file) = self.kept("AGENTCAD_PREFERENCES", "preferences.json") {
            api.preferences = Preferences::kept_in(file);
        }
        if let Some(folder) = self.kept("AGENTCAD_RECOVERY", "recovery") {
            match Recovery::start(&folder) {
                Ok(recovery) => api.recovery = Some(recovery),
                Err(e) => eprintln!("{e}"), // 無くても使える
            }
        }
        if let Some(kind) = &self.demo {
            api.call("doc.demo", json!({ "kind": kind }))?;
        }
        Server::start(api, self.port, &find_root()?)
    }
}

/// 利用者ごとの、アプリのデータのフォルダ。
fn data_folder() -> Option<PathBuf> {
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
    Some(data?.join("AgentCAD"))
}

/// 画面とプラグインのあるフォルダ（リポジトリ）: 環境変数 AGENTCAD_ROOT → 実行ファイル・作業フォルダから上へ順に探す。
fn find_root() -> Result<PathBuf> {
    let is_root = |folder: &Path| folder.join("app/web/index.html").is_file();
    let above = |start: PathBuf| start.ancestors().find(|f| is_root(f)).map(Path::to_owned);
    let configured = std::env::var_os("AGENTCAD_ROOT").map(PathBuf::from);
    let starts = [std::env::current_exe(), std::env::current_dir()];
    let mut starts = starts.into_iter().flatten();
    configured
        .filter(|root| is_root(root))
        .or_else(|| starts.find_map(above))
        .ok_or_else(|| Error::new("画面のファイル（app/web）が見つかりません。環境変数 AGENTCAD_ROOT にリポジトリの場所を設定してください"))
}
