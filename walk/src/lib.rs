//! 部屋のウォークスルー（D164）。アセンブリを、開くだけで中を歩けて家具を動かせる 1 つの exe に書き出す。
//!
//! 書き出した exe は、デスクトップ版の exe の後ろに部屋のデータを付けたもの。デスクトップ版は、起動したときに自分の後ろを見て、
//! データが付いていれば、CAD でなくウォークスルーの画面を出す。
//!
//! 本体（`agentcad_app`）は、このクレートを知らない。つなぐのはデスクトップ版の殻（`app/src-tauri/src/main.rs`）だけ。
//!
//! - [`scene`] … アセンブリから、画面に渡すデータを作る
//! - [`light`] … 部屋の光を計算する
//! - [`layout`] … 家具の配置のファイル（保存と、AgentCAD への読み込み）
//! - [`pack`] … exe の後ろにデータを付ける・取り出す
//! - [`page`] … 画面のファイル（`web/`。ビルドのときに実行ファイルへ入れる）
//! - [`window`] … ウィンドウに画面を出す

pub mod layout;
pub mod light;
pub mod pack;
pub mod page;
pub mod scene;
pub mod window;

use agentcad_app::error::{Error, Result};
use agentcad_app::exchange::Exported;
use agentcad_app::usd::write_file;
use agentcad_app::workspace::Workspace;

/// アセンブリを、今動いているデスクトップ版の exe を土台にして、`path` に書き出す。
pub fn export(ws: &mut Workspace, doc: &str, path: &str) -> Result<Exported> {
    let shell = std::env::current_exe().and_then(std::fs::read);
    let shell = shell.map_err(|e| Error(format!("AgentCAD の実行ファイルを読めません: {e}")))?;
    let scene = scene::of_assembly(ws, doc)?;
    write_file(path, pack::attached(&shell, &scene.bytes)?)?;
    Ok(Exported {
        path: path.into(),
        files: vec![path.into()],
        objects: scene.objects,
        triangles: scene.triangles,
        movable: 0,
    })
}
