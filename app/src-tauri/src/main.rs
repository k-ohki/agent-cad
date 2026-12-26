//! AgentCAD のデスクトップ版の殻（D41・D98）。
//!
//! 本体（`agentcad_app`）のサーバをこのプロセスの中で動かし、ウィンドウに画面を出す。画面と本体の間は HTTP のまま
//! （ブラウザで開くときと同じ）で、Tauri の IPC は使わない。
//! ほかに、部品・アセンブリごとのウィンドウを作り（D50）、閉じる前に未保存の変更を画面に確かめさせる（D86）。
//! 本体が始められなければ、起動画面（dist/index.html）に理由を出す。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod close;

use std::sync::OnceLock;

use agentcad_app::api::{Extras, WindowOpener};
use agentcad_app::error::Result;
use agentcad_app::launch::Options;
use agentcad_app::server::Server;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// 本体から、CAD データのウィンドウを作るために使う。本体はアプリより先に始めるので、後から入れる。
static APP: OnceLock<AppHandle> = OnceLock::new();

/// 画面の URL。
struct Home(String);

/// 本体を始める。引数はブラウザ版と同じ（`--demo` など）。ポートは、決めなければ空いているもの。
fn start() -> Result<Server> {
    let mut options = Options::parse(std::env::args().skip(1))?;
    if !std::env::args().any(|a| a == "--port") {
        options.port = 0;
    }
    let open: WindowOpener = Box::new(|doc, name| {
        let (doc, name) = (doc.to_owned(), name.to_owned());
        // 本体は CAD データをロックしたまま呼ぶので、待たせないように別のスレッドで作る
        std::thread::spawn(move || {
            if let Some(app) = APP.get() {
                open_document(app, &doc, &name);
            }
        });
    });
    // 部屋のウォークスルー（walk/）。書き出すのは Windows の exe だけ
    let mut extras = Extras::default();
    if cfg!(windows) {
        extras.exporters.push(("exe", agentcad_walk::export));
    }
    let layout = agentcad_walk::layout::EXTENSION;
    extras.importers.push((layout, agentcad_walk::layout::import));
    options.start(Some(open), extras)
}

fn main() {
    let context = tauri::generate_context!();
    if let Some(room) = agentcad_walk::window::attached() {
        return agentcad_walk::window::show(room, context);
    }
    let started = start();
    tauri::Builder::default()
        .manage(close::Closing::default())
        .on_window_event(close::on_window_event)
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            close::install_menu(app.handle())?;
            let _ = APP.set(app.handle().clone());
            let (page, script) = match started {
                Ok(server) => {
                    let home = server.url();
                    let page = WebviewUrl::External(format!("{home}desk.html").parse()?);
                    app.manage(Home(home));
                    std::thread::spawn(move || server.run());
                    (page, String::new())
                }
                Err(e) => {
                    let error = serde_json::Value::from(e.0);
                    let script = format!("window.__AGENTCAD_ERROR__ = {error};");
                    (WebviewUrl::App("index.html".into()), script)
                }
            };
            WebviewWindowBuilder::new(app, "main", page)
                .title("AgentCAD")
                .inner_size(1440.0, 900.0)
                .min_inner_size(900.0, 600.0)
                .on_navigation(close::replies(app.handle(), "main"))
                .initialization_script(script)
                .build()?;
            Ok(())
        })
        .run(context)
        .expect("AgentCAD を起動できません");
}

/// CAD データのウィンドウを出す。すでにあれば前に出す。
fn open_document(app: &AppHandle, doc: &str, name: &str) {
    let id: String = doc
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    let label = format!("doc-{id}");
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let Some(home) = app.try_state::<Home>() else {
        return;
    };
    let Ok(url) = format!("{}?doc={id}", home.0).parse() else {
        return;
    };
    let replies = close::replies(app, &label);
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .on_navigation(replies)
        .title(format!("AgentCAD - {name}"))
        .inner_size(1280.0, 820.0)
        .min_inner_size(900.0, 600.0)
        .build();
    if let Err(e) = built {
        eprintln!("ウィンドウを作れません: {e}");
    }
}
