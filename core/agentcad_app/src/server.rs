//! HTTP サーバ: 画面の静的ファイルと JSON-RPC（POST /rpc）。
//!
//! 1 人で使う前提なので、API の呼び出しは 1 つずつ処理する（CAD データをロックで守る）。待ち受けるのは 127.0.0.1 だけ。
//! `/rpc` は自分の画面からの呼び出しだけを受ける（D75）: 閲覧中のほかのサイトから、API（ファイルの書き込みなど）を
//! 呼ばせないため。
//!
//! 受け持つプラグインのあるメソッドは、CAD データのロックの外でプラグインに頼む（プラグインが API を呼び返すため）。
//!
//! HTTP は標準ライブラリだけで話す。1 つの接続で 1 つの依頼に答えて閉じる（接続ごとに 1 スレッド）。

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::Api;
use crate::error::{Error, Result};
use crate::plugins::Plugins;
use crate::screen::ScreenBoard;
use crate::workspace::ProgressBoard;

/// 回復用に書く間隔（変わっていなければ書かない。D114）。
const KEEP_EVERY: Duration = Duration::from_secs(10);

pub struct Server {
    listener: TcpListener,
    shared: Arc<Shared>,
}

struct Shared {
    api: Mutex<Api>,
    /// 時間のかかる処理の進み具合。API が忙しい間も答える（D69）。
    progress: ProgressBoard,
    /// 画面の共有（D182）。画面の返事を待つので、API の外で答える。
    screen: ScreenBoard,
    port: u16,
    plugins: Plugins,
    /// 画面のファイルのフォルダ（app/web）。
    web: PathBuf,
}

/// JSON-RPC の依頼。
#[derive(Deserialize)]
struct Rpc {
    #[serde(default)]
    id: Value,
    #[serde(default)]
    method: String,
    #[serde(default)]
    params: Value,
}

/// 依頼の 1 行目とヘッダの長さの上限。
const MAX_HEAD: u64 = 64 * 1024;

struct Request {
    method: String,
    /// `?` より前。
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    /// 接続だけして何も送ってこなければ `None`（ブラウザは先回りして接続を開いておくことがある）。
    fn read(stream: &TcpStream) -> io::Result<Option<Request>> {
        let bad = || io::Error::from(io::ErrorKind::InvalidData);
        let mut head = BufReader::new(stream).take(MAX_HEAD);
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let mut words = line.split_whitespace();
        let (method, url) = words.next().zip(words.next()).ok_or_else(bad)?;
        let mut request = Request {
            method: method.into(),
            path: url.split('?').next().unwrap_or_default().into(),
            headers: Vec::new(),
            body: Vec::new(),
        };
        loop {
            line.clear();
            if head.read_line(&mut line)? == 0 {
                return Err(bad());
            }
            let text = line.trim_end();
            if text.is_empty() {
                break;
            }
            let (name, value) = text.split_once(':').ok_or_else(bad)?;
            request.headers.push((name.into(), value.trim().into()));
        }
        let length = request.header("Content-Length").map(str::parse::<u64>);
        let length = length.transpose().map_err(|_| bad())?.unwrap_or(0);
        head.into_inner().take(length).read_to_end(&mut request.body)?;
        if (request.body.len() as u64) < length {
            return Err(bad());
        }
        Ok(Some(request))
    }

    fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        headers
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

struct Answer {
    status: u16,
    kind: &'static str,
    body: Vec<u8>,
}

fn plain(status: u16, text: impl Into<Vec<u8>>) -> Answer {
    Answer {
        status,
        kind: "text/plain; charset=utf-8",
        body: text.into(),
    }
}

fn json_answer(status: u16, body: String) -> Answer {
    Answer {
        status,
        kind: "application/json; charset=utf-8",
        body: body.into(),
    }
}

fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

impl Answer {
    fn write(&self, mut stream: &TcpStream) -> io::Result<()> {
        let reason = match self.status {
            200 => "OK",
            400 => "Bad Request",
            403 => "Forbidden",
            _ => "Not Found",
        };
        let head = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n",
            self.status,
            self.kind,
            self.body.len()
        );
        stream.write_all(head.as_bytes())?;
        stream.write_all(&self.body)
    }
}

impl Shared {
    fn serve(&self, stream: &TcpStream) -> io::Result<()> {
        match Request::read(stream) {
            Ok(None) => Ok(()),
            Ok(Some(request)) => self.answer(&request).write(stream),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => plain(400, "bad request").write(stream),
            Err(e) => Err(e),
        }
    }

    fn answer(&self, request: &Request) -> Answer {
        match request.method.as_str() {
            "GET" => self.file(&request.path),
            "POST" if request.path == "/rpc" => match self.foreign(request) {
                Some(why) => {
                    eprintln!(
                        "拒否（{why}）: Host={:?} Origin={:?}",
                        request.header("Host"),
                        request.header("Origin")
                    );
                    plain(403, format!("forbidden ({why})"))
                }
                None => self.rpc(request),
            },
            _ => plain(404, "not found"),
        }
    }

    fn file(&self, path: &str) -> Answer {
        let (folder, file) = match self.plugins.web_file(path) {
            Some(found) => found,
            None => (self.web.clone(), path.trim_start_matches('/')),
        };
        let relative = Path::new(if file.is_empty() { "index.html" } else { file });
        let inside = relative.components().all(|c| matches!(c, Component::Normal(_)));
        match fs::read(folder.join(relative)) {
            Ok(body) if inside => Answer {
                status: 200,
                kind: mime_type(relative),
                body,
            },
            _ => plain(404, "not found"),
        }
    }

    /// 自分の画面以外からの呼び出しなら、その理由。
    /// - Content-Type: application/json でないと、ほかのサイトのページも、事前の確認（preflight）なしに送れてしまう
    ///   （text/plain などの「単純なリクエスト」）。json なら確認が要り、このサーバは応じないので、ブラウザが止める
    /// - Host: DNS リバインディング（攻撃者のドメインを 127.0.0.1 に向けて、同じオリジンを装う）を防ぐ
    /// - Origin: ブラウザが付けたときは、自分のページか確かめる
    fn foreign(&self, request: &Request) -> Option<&'static str> {
        let hosts = ["127.0.0.1", "localhost"].map(|h| format!("{h}:{}", self.port));
        let host = request.header("Host").unwrap_or_default().to_lowercase();
        if !hosts.contains(&host) {
            return Some("Host");
        }
        if let Some(origin) = request.header("Origin") {
            let origin = origin.to_lowercase();
            if !hosts.iter().any(|h| origin.strip_prefix("http://") == Some(h)) {
                return Some("Origin");
            }
        }
        let kind = request.header("Content-Type").unwrap_or_default();
        let kind = kind.split(';').next().unwrap_or_default().trim();
        (!kind.eq_ignore_ascii_case("application/json")).then_some("Content-Type")
    }

    fn rpc(&self, request: &Request) -> Answer {
        let Ok(Rpc { id, method, params }) = serde_json::from_slice(&request.body) else {
            return json_answer(
                400,
                json!({"error": {"message": "JSON が読めません"}}).to_string(),
            );
        };
        json_answer(
            200,
            match self.call(&method, params) {
                Ok(result) => format!(r#"{{"id":{id},"result":{result}}}"#),
                Err(e) => json!({"id": id, "error": {"message": e.0}}).to_string(),
            },
        )
    }

    fn call(&self, method: &str, params: Value) -> Result<String> {
        if method == "ui.progress" {
            return serde_json::to_string(&self.progress.get()).map_err(|e| Error(e.to_string()));
        }
        if method == "plugins.list" {
            return serde_json::to_string(&self.plugins.list()).map_err(|e| Error(e.to_string()));
        }
        if let Some(answer) = self.screen.call(method, &params) {
            return answer;
        }
        if let Some(answer) = self.plugins.call(method, &params) {
            return answer;
        }
        let mut api = self.api.lock().unwrap_or_else(|e| e.into_inner());
        let answer = catch_unwind(AssertUnwindSafe(|| api.call(method, params))).unwrap_or_else(|panic| {
            let text = panic.downcast_ref::<String>().map(String::as_str);
            let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
            Err(Error(format!("内部エラー: {}", text.unwrap_or("原因不明"))))
        });
        if matches!(method, "doc.save" | "doc.close" | "doc.dont_ask") {
            api.keep_recovery(); // このあとすぐ終わることがある
        }
        answer
    }
}

impl Server {
    /// `port` が 0 なら、空いているポートを使う。`root` は、画面（app/web）とプラグイン（plugins）のあるフォルダ。
    pub fn start(api: Api, port: u16, root: &Path) -> Result<Server> {
        let (listener, port) = TcpListener::bind(("127.0.0.1", port))
            .and_then(|l| l.local_addr().map(|a| (l, a.port())))
            .map_err(|e| Error(format!("ポート {port} で待ち受けできません: {e}")))?;
        let shared = Arc::new(Shared {
            progress: api.ws.progress.clone(),
            screen: api.ws.screen.clone(),
            api: Mutex::new(api),
            port,
            plugins: Plugins::find(root),
            web: root.join("app/web"),
        });
        let server = Server { listener, shared };
        server.shared.plugins.set_url(server.url());
        Ok(server)
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.shared.port)
    }

    /// 依頼に答え続ける。
    pub fn run(&self) {
        let shared = self.shared.clone();
        thread::spawn(move || loop {
            thread::sleep(KEEP_EVERY);
            // 忙しければ、次の回にする
            if let Ok(mut api) = shared.api.try_lock() {
                api.keep_recovery();
            }
        });
        for stream in self.listener.incoming().flatten() {
            let shared = self.shared.clone();
            thread::spawn(move || {
                let _ = shared.serve(&stream); // 相手が先に閉じただけ
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Kernel;
    use crate::workspace::Workspace;

    /// 依頼を送り、(状態, 本文) を受け取る。
    fn send(port: u16, text: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), body.into())
    }

    fn post(port: u16, headers: &str, body: &str) -> (u16, String) {
        let length = body.len();
        send(
            port,
            &format!("POST /rpc HTTP/1.1\r\n{headers}\r\nContent-Length: {length}\r\n\r\n{body}"),
        )
    }

    #[test]
    fn only_our_own_page_may_call_the_api() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let api = Api::new(Workspace::new(Kernel::Prism));
        let server = Server::start(api, 0, &root).unwrap();
        let port = server.shared.port;
        thread::spawn(move || server.run());
        // 何も送らない接続が何本あっても、ほかの依頼に答える
        let _idle: Vec<_> = (0..20).map(|_| TcpStream::connect(("127.0.0.1", port))).collect();

        assert_eq!(send(port, "GET /?doc=1 HTTP/1.1\r\n\r\n").0, 200);
        assert_eq!(send(port, "GET /../src-tauri/Cargo.toml HTTP/1.1\r\n\r\n").0, 404);
        assert_eq!(send(port, "GET\r\n\r\n").0, 400);

        let call = r#"{"id":7,"method":"doc.list"}"#;
        let json = "Content-Type: application/json";
        let host = format!("Host: 127.0.0.1:{port}");
        let ours = format!("{host}\r\nOrigin: http://127.0.0.1:{port}\r\n{json}; charset=utf-8");
        assert_eq!(post(port, &ours, call), (200, r#"{"id":7,"result":[]}"#.into()));
        assert_eq!(post(port, &ours, "{").0, 400);
        let unknown = post(port, &ours, r#"{"method":"no.such"}"#);
        assert!(unknown.0 == 200 && unknown.1.contains("未知のメソッド"));
        for headers in [
            format!("Host: evil.example:{port}\r\n{json}"),
            format!("{host}\r\nOrigin: http://evil.example\r\n{json}"),
            format!("{host}\r\nContent-Type: text/plain"),
        ] {
            assert_eq!(post(port, &headers, call).0, 403, "{headers}");
        }
    }
}
