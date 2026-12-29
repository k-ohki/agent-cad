//! 画面を AI と共有する（D182）。
//!
//! 共有は、利用者が画面のボタンで始める（起動のたびにオフから）。共有している間だけ、`screen.look` で今の画面の絵を受け取れる。
//! 絵を作れるのは画面だけなので、画面は `screen.wait` で頼まれるのを待ち、描いた絵を `screen.give` で渡す。
//! 待つ間もほかの操作に答えられるように、CAD データのロックの外で動かす（`server.rs`）。
//!
//! `screen.look` 以外は画面のためのもの。説明（`help.txt`）に載せず、AI の道具からは呼べない。

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::paths;

/// 画面が、頼まれるのを 1 回に待つ長さ。画面はすぐ待ち直す。
const WAIT: Duration = Duration::from_secs(3);
/// 待っている画面が現れるまで・絵が届くまで、待つ長さ。
const LOOK: Duration = Duration::from_secs(15);

/// 画面の共有の様子。作業場と、それを待つ接続とで分け合う。
#[derive(Clone, Default)]
pub struct ScreenBoard(Arc<(Mutex<State>, Condvar)>);

#[derive(Default)]
struct State {
    sharing: bool,
    /// 今待っている画面 → 最後に使われた時刻（画面の時計。大きいほど新しい）。
    waiting: HashMap<String, f64>,
    /// 画面 → 頼まれている番号。
    asked: HashMap<String, u64>,
    given: HashMap<u64, std::result::Result<Picture, String>>,
    last: u64,
}

/// 画面が渡す絵。
#[derive(Deserialize)]
struct Picture {
    png: String,
    #[serde(default)]
    about: Value,
}

#[derive(Deserialize)]
struct Share {
    on: bool,
}

#[derive(Deserialize)]
struct Waiting {
    page: String,
    #[serde(default)]
    used: f64,
}

#[derive(Deserialize)]
struct Give {
    ask: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(flatten)]
    picture: Option<Picture>,
}

#[derive(Deserialize)]
struct Look {
    #[serde(default)]
    path: Option<String>,
}

/// 頼まれたこと（`ask` が無ければ、まだ頼まれていない）。
#[derive(Serialize)]
struct Asked {
    sharing: bool,
    ask: Option<u64>,
}

fn read<T: serde::de::DeserializeOwned>(params: Value) -> Result<T> {
    let params = if params.is_null() { json!({}) } else { params };
    serde_json::from_value(params).map_err(|e| Error(format!("引数が正しくありません: {e}")))
}

fn off() -> Error {
    Error("画面が共有されていません。利用者に、画面の上の「AI と画面を共有」を押すよう頼んでください".into())
}

impl ScreenBoard {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0 .0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 何か変わるまで、長くても `until` まで待つ。
    fn rest<'a>(&'a self, state: MutexGuard<'a, State>, until: Instant) -> MutexGuard<'a, State> {
        let left = until.saturating_duration_since(Instant::now());
        self.0
             .1
            .wait_timeout(state, left)
            .unwrap_or_else(|e| e.into_inner())
            .0
    }

    pub fn sharing(&self) -> bool {
        self.lock().sharing
    }

    /// `screen.*` のメソッドなら答える。
    pub fn call(&self, method: &str, params: &Value) -> Option<Result<String>> {
        let params = params.clone();
        let answer = match method {
            "screen.share" => read(params).map(|p: Share| self.share(p.on)),
            "screen.wait" => read(params).map(|p| self.wait(p)),
            "screen.give" => read(params).map(|p| self.give(p)),
            "screen.look" => read(params).and_then(|p: Look| self.look(p.path.as_deref())),
            _ => return None,
        };
        Some(answer.map(|v| v.to_string()))
    }

    fn share(&self, on: bool) -> Value {
        let mut state = self.lock();
        state.sharing = on;
        if !on {
            state.asked.clear();
            state.given.clear(); // 渡しかけの絵も捨てる
        }
        self.0 .1.notify_all();
        json!({ "sharing": on })
    }

    fn wait(&self, p: Waiting) -> Value {
        let until = Instant::now() + WAIT;
        let mut state = self.lock();
        state.waiting.insert(p.page.clone(), p.used);
        self.0 .1.notify_all();
        while state.sharing && !state.asked.contains_key(&p.page) && Instant::now() < until {
            state = self.rest(state, until);
        }
        state.waiting.remove(&p.page);
        let ask = state.asked.remove(&p.page);
        json!(Asked {
            sharing: state.sharing,
            ask
        })
    }

    fn give(&self, p: Give) -> Value {
        let mut state = self.lock();
        if state.sharing && p.ask == state.last {
            let made = p
                .picture
                .ok_or(p.error.unwrap_or_else(|| "画面の絵を作れません".into()));
            state.given.insert(p.ask, made);
            self.0 .1.notify_all();
        }
        Value::Null
    }

    /// 最後に使われた画面の絵。`path` があれば PNG に書き、無ければ中身（base64）を返す。
    fn look(&self, path: Option<&str>) -> Result<Value> {
        let until = Instant::now() + LOOK;
        let mut state = self.lock();
        let (mut ask, mut late) = (None, "画面が開かれていません");
        let picture = loop {
            if !state.sharing {
                return Err(off());
            }
            if ask.is_none() {
                let latest = state.waiting.iter().max_by(|a, b| a.1.total_cmp(b.1));
                if let Some(page) = latest.map(|(page, _)| page.clone()) {
                    state.last += 1;
                    let id = state.last;
                    state.waiting.remove(&page);
                    state.asked.insert(page, id);
                    (ask, late) = (Some(id), "画面から返事がありません");
                    self.0 .1.notify_all();
                }
            }
            if let Some(made) = ask.and_then(|id| state.given.remove(&id)) {
                break made.map_err(Error)?;
            }
            if Instant::now() >= until {
                return Err(Error(format!(
                    "{late}（隠れているウィンドウは、手前に出してください）"
                )));
            }
            state = self.rest(state, until);
        };
        drop(state);

        let png = BASE64_STANDARD.decode(&picture.png).unwrap_or_default();
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(Error("画面の絵を作れません".into()));
        }
        let mut out = match picture.about {
            Value::Object(about) => Value::Object(about),
            _ => json!({}),
        };
        match path {
            Some(path) => {
                let path = paths::absolute_path(path);
                std::fs::write(&path, png).map_err(|e| Error(format!("保存できません: {path}（{e}）")))?;
                out["path"] = path.into();
            }
            None => out["png"] = picture.png.into(),
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const PNG: &str = "iVBORw0KGgo="; // 先頭の 8 バイトだけ

    fn call(board: &ScreenBoard, method: &str, params: Value) -> Result<Value> {
        let answer = board.call(method, &params).unwrap()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// 頼まれたら、自分の名前を付けて絵を渡す画面。共有が終わると終わる。
    fn page(board: &ScreenBoard, name: &'static str, used: f64) -> thread::JoinHandle<()> {
        let board = board.clone();
        thread::spawn(move || loop {
            let got = call(&board, "screen.wait", json!({"page": name, "used": used})).unwrap();
            if got["sharing"] == false {
                return;
            }
            if let Some(ask) = got["ask"].as_u64() {
                let about = json!({ "name": name });
                call(
                    &board,
                    "screen.give",
                    json!({"ask": ask, "png": PNG, "about": about}),
                )
                .unwrap();
            }
        })
    }

    #[test]
    fn nothing_is_shown_until_the_user_shares() {
        let board = ScreenBoard::default();
        assert!(call(&board, "screen.look", json!({}))
            .unwrap_err()
            .0
            .contains("共有されていません"));
        call(&board, "screen.share", json!({"on": true})).unwrap();
        let shown = page(&board, "A", 1.0);
        assert_eq!(call(&board, "screen.look", json!({})).unwrap()["png"], PNG);
        call(&board, "screen.share", json!({"on": false})).unwrap();
        shown.join().unwrap();
        assert!(call(&board, "screen.look", json!({})).is_err());
    }

    #[test]
    fn the_window_used_last_answers() {
        let board = ScreenBoard::default();
        call(&board, "screen.share", json!({"on": true})).unwrap();
        let pages = [page(&board, "old", 1.0), page(&board, "new", 2.0)];
        while board.lock().waiting.len() < 2 {
            thread::yield_now();
        }
        assert_eq!(call(&board, "screen.look", json!({})).unwrap()["name"], "new");
        call(&board, "screen.share", json!({"on": false})).unwrap();
        for page in pages {
            page.join().unwrap();
        }
    }

    #[test]
    fn stopping_throws_away_what_was_asked() {
        let board = ScreenBoard::default();
        call(&board, "screen.share", json!({"on": true})).unwrap();
        let asking = {
            let board = board.clone();
            thread::spawn(move || call(&board, "screen.look", json!({})))
        };
        let got = call(&board, "screen.wait", json!({"page": "A"})).unwrap();
        call(&board, "screen.share", json!({"on": false})).unwrap();
        call(&board, "screen.give", json!({"ask": got["ask"], "png": PNG})).unwrap();
        assert!(asking.join().unwrap().is_err());
        assert!(board.lock().given.is_empty());
    }
}
