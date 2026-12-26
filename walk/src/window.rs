//! ウォークスルーのウィンドウ。画面のファイルと部屋のデータは、メモリから直接渡す（ポートは開けない）。

use tauri::http::{Response, StatusCode};
use tauri::{Context, WebviewUrl, WebviewWindowBuilder, Wry};

use crate::{pack, page};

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

/// 閉じるまで、部屋の中を見せる。
pub fn show(room: Vec<u8>, context: Context<Wry>) {
    // 題名は exe の名前（書き出した人が付けたもの）
    let exe = std::env::current_exe().unwrap_or_default();
    let title = exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    tauri::Builder::default()
        .register_uri_scheme_protocol("walk", move |_, request| {
            let (status, kind, body) = match page::file(request.uri().path(), &room) {
                Some((kind, body)) => (StatusCode::OK, kind, body.to_vec()),
                None => (StatusCode::NOT_FOUND, "text/plain", Vec::new()),
            };
            let mut response = Response::new(body);
            *response.status_mut() = status;
            if let Ok(kind) = kind.parse() {
                response.headers_mut().insert("Content-Type", kind);
            }
            response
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
