//! ウィンドウを閉じる・アプリを終える前に、未保存の変更を画面（app/web/save.js）に確かめさせる（D86）。
//!
//! 殻は閉じる操作を止めて、画面の `agentcadRequestClose(最後のウィンドウか, reply)` を呼ぶ。
//! Tauri の IPC は使わないので、画面は決まった URL（`http://agentcad.localhost/<答え>`）へ移ろうとすることで答え、
//! 殻はその移動を止めて答えだけを受け取る。画面が答えないとき（読み込みの途中・固まった）は、少し待ってもう一度閉じれば閉じる。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Url, WebviewWindow, Window, WindowEvent};

use crate::Home;

const REPLY_HOST: &str = "agentcad.localhost";
/// 画面が「聞いている」と答えるまで待つ時間。過ぎてからもう一度閉じると、答えを待たずに閉じる。
const PATIENCE: Duration = Duration::from_secs(3);

/// 閉じる途中のウィンドウ。
#[derive(Default)]
pub struct Closing {
    /// 画面に聞いて、まだ何も返ってこないウィンドウと、聞いた時刻
    unanswered: Mutex<HashMap<String, Instant>>,
    /// アプリ全体を終えようとしている
    quitting: AtomicBool,
}

impl Closing {
    fn unanswered(&self) -> MutexGuard<'_, HashMap<String, Instant>> {
        self.unanswered.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 前に聞いてから、画面が何も返さないまま時間が過ぎたか。
    fn gave_up(&self, label: &str) -> bool {
        self.unanswered()
            .get(label)
            .is_some_and(|asked| asked.elapsed() > PATIENCE)
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let handle = window.app_handle();
    let Some(webview) = handle.get_webview_window(window.label()) else {
        return;
    };
    let last = handle.webview_windows().len() <= 1;
    if ask(handle, &webview, last) {
        api.prevent_close();
    }
}

/// 画面に聞く。聞かずに閉じてよければ false。
fn ask(handle: &AppHandle, window: &WebviewWindow, last: bool) -> bool {
    let closing = handle.state::<Closing>();
    // 起動画面（本体を始められなかった）には、確かめるものが無い
    if handle.try_state::<Home>().is_none() || closing.gave_up(window.label()) {
        return false;
    }
    closing
        .unanswered()
        .entry(window.label().to_owned())
        .or_insert_with(Instant::now);
    // 画面の読み込みの途中なら、そのまま閉じる
    let script = format!(
        "(() => {{ const reply = (r) => {{ location.href = 'http://{REPLY_HOST}/' + r; }};
        if (window.agentcadRequestClose) window.agentcadRequestClose({last}, reply); else reply('close'); }})()"
    );
    window.eval(script).is_ok()
}

/// 画面の答えを受け取る on_navigation。答えの URL へは移らない。
pub fn replies(handle: &AppHandle, label: &str) -> impl Fn(&Url) -> bool + Send + 'static {
    let (handle, label) = (handle.clone(), label.to_owned());
    move |url| {
        if url.host_str() != Some(REPLY_HOST) {
            return true;
        }
        let closing = handle.state::<Closing>();
        closing.unanswered().remove(&label);
        match url.path() {
            "/close" => {
                let quit = closing.quitting.swap(false, Ordering::Relaxed);
                let (handle, label) = (handle.clone(), label.clone());
                // 画面の処理の途中でウィンドウを壊さないように、別のスレッドから頼む
                std::thread::spawn(move || {
                    if quit {
                        handle.exit(0);
                    } else if let Some(window) = handle.get_webview_window(&label) {
                        let _ = window.destroy();
                    }
                });
            }
            "/cancel" => closing.quitting.store(false, Ordering::Relaxed),
            _ => {} // "/wait": 聞いているところ
        }
        false
    }
}

/// macOS の ⌘Q は既定のメニューだと確かめる間もなく終わるので、終了の項目だけ自分のものに替える。
#[cfg(target_os = "macos")]
pub fn install_menu(handle: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};

    const QUIT: &str = "agentcad-quit";
    let menu = Menu::default(handle)?;
    if let Some(app_menu) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        if let Some(standard) = app_menu.items()?.len().checked_sub(1) {
            app_menu.remove_at(standard)?;
        }
        app_menu.append(&MenuItem::with_id(
            handle,
            QUIT,
            "Quit AgentCAD",
            true,
            Some("CmdOrCtrl+Q"),
        )?)?;
    }
    handle.set_menu(menu)?;
    handle.on_menu_event(|handle, event| {
        if event.id() == QUIT {
            quit(handle);
        }
    });
    Ok(())
}

/// アプリ全体を終える。前にあるウィンドウで、開いている CAD データ全部について聞く。
#[cfg(target_os = "macos")]
fn quit(handle: &AppHandle) {
    let windows = handle.webview_windows();
    let front = windows
        .values()
        .find(|w| w.is_focused().unwrap_or(false))
        .or_else(|| windows.values().next());
    let closing = handle.state::<Closing>();
    closing.quitting.store(true, Ordering::Relaxed);
    match front {
        Some(window) if ask(handle, window, true) => {
            let _ = window.set_focus();
        }
        _ => handle.exit(0),
    }
}
