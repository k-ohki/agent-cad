//! ウォークスルーのウィンドウ。画面のファイルと部屋のデータは、メモリから直接渡す（ポートは開けない）。

use std::path::Path;

use agentcad_app::error::Error;
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use tauri::http::{HeaderValue, Method, Response, StatusCode};
use tauri::{Context, WebviewUrl, WebviewWindowBuilder, Wry};

use crate::{layout, pack, page};

/// この exe の後ろに付いている部屋のデータ（付いていなければ、普通のデスクトップ版として動く）。
pub fn attached() -> Option<Vec<u8>> {
    let exe = std::env::current_exe().ok()?;
    match pack::read(&exe) {
        Ok(room) => room,
        Err(e) => {
            // 空のデータを渡し、画面に「読めません」と出す
            eprintln!("{e}");
            Some(Vec::new())
        }
    }
}

fn answer(status: StatusCode, kind: &'static str, body: Vec<u8>) -> Response<Vec<u8>> {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let kind = HeaderValue::from_static(kind);
    response.headers_mut().insert("Content-Type", kind);
    response
}

/// 画面から届く、保存する配置。
#[derive(Deserialize)]
struct Saving<'a> {
    name: String,
    #[serde(borrow)]
    layout: &'a RawValue,
}

/// 配置を保存する。返事は `{path}`（取り消しは null）か `{error}`。
fn save(body: &[u8], folder: &Path) -> Response<Vec<u8>> {
    let done = serde_json::from_slice::<Saving>(body)
        .map_err(|e| Error(format!("配置を受け取れません: {e}")))
        .and_then(|s| layout::save(s.layout.get().as_bytes(), &s.name, folder));
    let reply = match done {
        Ok(path) => json!({ "path": path }),
        Err(e) => json!({ "error": e.0 }),
    };
    answer(StatusCode::OK, "application/json", reply.to_string().into_bytes())
}

/// 閉じるまで、部屋の中を見せる。
pub fn show(room: Vec<u8>, context: Context<Wry>) {
    // 題名は exe の名前（書き出した人が付けたもの）
    let exe = std::env::current_exe().unwrap_or_default();
    let title = exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let folder = exe.parent().unwrap_or(Path::new("")).to_owned();
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("walk", move |_, request, responder| {
            if request.method() == Method::POST {
                // 保存する場所を選んでいる間も、画面を止めない
                let folder = folder.clone();
                std::thread::spawn(move || responder.respond(save(request.body(), &folder)));
                return;
            }
            responder.respond(match page::file(request.uri().path(), &room) {
                Some((kind, body)) => answer(StatusCode::OK, kind, body.to_vec()),
                None => answer(StatusCode::NOT_FOUND, "text/plain", Vec::new()),
            });
        })
        .setup(move |app| {
            let page = WebviewUrl::CustomProtocol("walk://localhost/index.html".parse()?);
            WebviewWindowBuilder::new(app, "walk", page)
                .title(title)
                .inner_size(1280.0, 800.0)
                .min_inner_size(640.0, 480.0)
                .build()?;
            Ok(())
        })
        .run(context)
        .expect("ウォークスルーを始められません");
}
