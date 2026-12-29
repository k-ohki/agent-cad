//! OS のファイルのダイアログ（開く / 名前を付けて保存）。
//!
//! OS に付いている道具（Windows は PowerShell、macOS は osascript）を別のプロセスで動かして出す（D40）。ブラウザでも
//! デスクトップ版でも同じに動き、サーバのスレッドで GUI を扱わずに済む。出せない環境では、画面がパスの入力欄に切り替える。

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{fail, Result};
use crate::paths::{absolute_path, extension};

const NATIVE: [&str; 3] = ["usda", "ucpart", "ucasm"];
const STEP: [&str; 2] = ["step", "stp"];
const MESH: [&str; 3] = ["stl", "3mf", "obj"];
/// 下絵にする写真（`ext` が png のときに開くもの）。
const PHOTO: [&str; 3] = ["jpg", "jpeg", "png"];
/// ウォークスルーの配置（`walk/`）。
const LAYOUT: [&str; 1] = ["layout"];
const WRITABLE: [&str; 14] = [
    "usda", "pdf", "dxf", "step", "stl", "3mf", "obj", "glb", "usdz", "cadscene", "exe", "png", "layout",
    "csv",
];

/// ダイアログの中身。
struct Dialog<'a> {
    save: bool,
    title: &'a str,
    folder: &'a str,
    name: &'a str,
    /// 書き出す形式か、開くものの種類
    #[cfg(any(windows, target_os = "macos"))]
    ext: &'a str,
}

/// パスを選んでもらう。`mode` は open / save、`folder`・`name` は最初に見せるフォルダとファイルの名前（空でもよい）。
/// 取り消しは `Ok(None)`、ダイアログを出せなければ内側の `Err`（理由）。
pub fn pick(
    mode: &str,
    folder: &str,
    name: &str,
    ext: &str,
) -> Result<std::result::Result<Option<String>, String>> {
    let save = match mode {
        "open" => false,
        "save" => true,
        _ => fail!("未知の mode: {mode}"),
    };
    if !WRITABLE.contains(&ext) {
        fail!("未知の拡張子: {ext}");
    }
    if std::env::var_os("AGENTCAD_NO_DIALOG").is_some_and(|v| !v.is_empty()) {
        return Ok(Err("ファイルダイアログは無効です（AGENTCAD_NO_DIALOG）".into()));
    }
    let dialog = Dialog {
        save,
        title: match (save, ext) {
            (false, _) => "開く",
            (true, "layout") => "配置を保存",
            (true, "usda") => "名前を付けて保存",
            (true, _) => "書き出し",
        },
        folder: if Path::new(folder).is_dir() { folder } else { "" },
        name: if save { name } else { "" },
        #[cfg(any(windows, target_os = "macos"))]
        ext,
    };
    Ok(run(&dialog).map(|path| {
        let path = path.filter(|p| !p.is_empty())?;
        let named = !save || extension(&path) == ext;
        Some(absolute_path(&if named { path } else { format!("{path}.{ext}") }))
    }))
}

fn output(mut command: Command) -> std::result::Result<String, String> {
    // 標準入力は渡さない: デスクトップ版では、殻とのパイプで、終わりの合図を待っている
    let failed = |e: String| format!("ファイルダイアログを開けません: {e}");
    let done = command.stdin(Stdio::null()).output();
    let done = done.map_err(|e| failed(e.to_string()))?;
    if !done.status.success() {
        let text = String::from_utf8_lossy(&done.stderr);
        return Err(failed(text.trim().lines().last().unwrap_or("?").into()));
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim().into())
}

#[cfg(windows)]
fn run(d: &Dialog) -> std::result::Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // 文字は環境変数で渡す（引用符の心配をなくす）。持ち主の窓をいちばん手前にして、画面の後ろに隠れないようにする
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
Add-Type -AssemblyName System.Windows.Forms
$owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
$d = New-Object "System.Windows.Forms.$env:AGENTCAD_DIALOG"
$d.Title = $env:AGENTCAD_TITLE
$d.Filter = $env:AGENTCAD_FILTER
$d.InitialDirectory = $env:AGENTCAD_FOLDER
$d.FileName = $env:AGENTCAD_NAME
$d.DefaultExt = $env:AGENTCAD_EXT
if ($d.ShowDialog($owner) -eq 'OK') { [Console]::Write($d.FileName) }
"#;
    let pattern = |exts: &[&str]| {
        exts.iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(";")
    };
    let filter = if d.save {
        format!("{}|*.{}", d.ext.to_uppercase(), d.ext)
    } else if d.ext == "png" {
        format!("写真|{}", pattern(&PHOTO))
    } else {
        let all = [NATIVE.as_slice(), &STEP, &MESH, &LAYOUT].concat();
        let kinds = [
            ("開けるファイル", pattern(&all)),
            ("AgentCAD", pattern(&NATIVE)),
            ("STEP", pattern(&STEP)),
            ("メッシュ", pattern(&MESH)),
            ("ウォークスルーの配置", pattern(&LAYOUT)),
            ("すべて", "*.*".into()),
        ];
        kinds.map(|(name, p)| format!("{name}|{p}")).join("|")
    };
    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-STA",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT,
        ])
        .env(
            "AGENTCAD_DIALOG",
            if d.save {
                "SaveFileDialog"
            } else {
                "OpenFileDialog"
            },
        )
        .env("AGENTCAD_TITLE", d.title)
        .env("AGENTCAD_FILTER", filter)
        .env("AGENTCAD_FOLDER", d.folder)
        .env("AGENTCAD_NAME", d.name)
        .env("AGENTCAD_EXT", d.ext)
        .creation_flags(CREATE_NO_WINDOW);
    output(command).map(Some)
}

#[cfg(target_os = "macos")]
fn run(d: &Dialog) -> std::result::Result<Option<String>, String> {
    // 引数: 題名、フォルダ、名前、選べる拡張子…（保存なら無し）。取り消しは空の文字を返す
    const SCRIPT: &str = r#"
on run argv
  set {theTitle, theFolder, theName} to {item 1 of argv, item 2 of argv, item 3 of argv}
  set start to path to documents folder
  if theFolder is not "" then set start to POSIX file theFolder as alias
  try
    tell me to activate
    if (count of argv) > 3 then
      return POSIX path of (choose file with prompt theTitle of type (items 4 thru -1 of argv) default location start)
    end if
    return POSIX path of (choose file name with prompt theTitle default name theName default location start)
  on error number -128
    return ""
  end try
end run
"#;
    let mut command = Command::new("osascript");
    command.args(["-e", SCRIPT, d.title, d.folder, d.name]);
    if !d.save {
        command.args(match d.ext {
            "png" => PHOTO.to_vec(),
            _ => [NATIVE.as_slice(), &STEP, &MESH, &LAYOUT].concat(),
        });
    }
    output(command).map(Some)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn run(_: &Dialog) -> std::result::Result<Option<String>, String> {
    Err("この OS のファイルダイアログには対応していません".into())
}
