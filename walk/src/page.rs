//! 画面のファイル。書き出した exe だけで動くように、ビルドのときに実行ファイルへ入れる。

/// 部屋のデータの名前（画面が読む）。
pub const DATA: &str = "room.bin";

macro_rules! files {
    ($($name:literal: $kind:literal),* $(,)?) => {
        /// 名前・種類・中身。
        pub const FILES: &[(&str, &str, &[u8])] = &[$(($name, $kind, include_bytes!(concat!("../web/", $name)))),*];
    };
}

files! {
    "index.html": "text/html; charset=utf-8",
    "walk.css": "text/css; charset=utf-8",
    "walk.js": "text/javascript; charset=utf-8",
    "room.js": "text/javascript; charset=utf-8",
    "body.js": "text/javascript; charset=utf-8",
    "layout.js": "text/javascript; charset=utf-8",
    "draw.js": "text/javascript; charset=utf-8",
    "shaders.js": "text/javascript; charset=utf-8",
}

/// 画面の求めるファイル（種類, 中身）。`room` は部屋のデータ。
pub fn file<'a>(path: &str, room: &'a [u8]) -> Option<(&'static str, &'a [u8])> {
    let name = match path.trim_start_matches('/') {
        "" => "index.html",
        name => name,
    };
    if name == DATA {
        return Some(("application/octet-stream", room));
    }
    let found = FILES.iter().find(|(n, _, _)| *n == name);
    found.map(|&(_, kind, body)| (kind, body))
}
