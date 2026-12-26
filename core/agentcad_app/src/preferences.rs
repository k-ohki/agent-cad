//! 画面の設定（D176）。次に起動したときも同じになるように、利用者ごとの 1 つのファイルに残す。
//!
//! 何を覚えるかは画面（`app/web/core.js` の `saveSettings`）が決め、本体は中身を見ない。画面だけで覚えると、デスクトップ版では
//! 起動のたびにポート（ブラウザから見た住所）が変わり、前に覚えたものを読めない。

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::error::{Error, Result};

pub type Values = Map<String, Value>;

#[derive(Default)]
pub struct Preferences {
    /// 残すファイル。`None` なら、動いている間だけ覚える。
    file: Option<PathBuf>,
    values: Values,
}

fn problem(e: std::io::Error) -> Error {
    Error(format!("画面の設定を保存できません: {e}"))
}

/// 無い・読めないファイルは、何も覚えていないものとする。
fn read(file: &Path) -> Values {
    let text = fs::read(file).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

impl Preferences {
    pub fn kept_in(file: PathBuf) -> Preferences {
        Preferences {
            values: read(&file),
            file: Some(file),
        }
    }

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// `change` にあるものだけを変える（null は消す）。
    pub fn change(&mut self, change: Values) -> Result<()> {
        if let Some(file) = &self.file {
            self.values = read(file); // 同時に動いているほかの本体が変えたものを、消さないように
        }
        for (key, value) in change {
            if value.is_null() {
                self.values.remove(&key);
            } else {
                self.values.insert(key, value);
            }
        }
        let Some(file) = &self.file else { return Ok(()) };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder).map_err(problem)?;
        }
        // 途中で落ちても前のものが残るように、別の名前で書いてから替える
        let new = file.with_extension(format!("{}.new", std::process::id()));
        let text = serde_json::to_string_pretty(&self.values).map_err(|e| Error(e.to_string()))?;
        fs::write(&new, text).map_err(problem)?;
        fs::rename(&new, file).map_err(problem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(value: Value) -> Values {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn running_side_by_side_keeps_both_changes() {
        let folder = std::env::temp_dir().join(format!("agentcad-preferences-{}", std::process::id()));
        let file = folder.join("preferences.json");
        let (mut a, mut b) = (
            Preferences::kept_in(file.clone()),
            Preferences::kept_in(file.clone()),
        );
        a.change(map(json!({"howto": false, "mode": "speed"}))).unwrap();
        b.change(map(json!({"lines": 0.3, "mode": null}))).unwrap();
        let expected = map(json!({"howto": false, "lines": 0.3}));
        assert_eq!(b.values(), &expected);
        assert_eq!(Preferences::kept_in(file.clone()).values(), &expected);
        fs::write(&file, "壊れたファイル").unwrap();
        assert!(Preferences::kept_in(file).values().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
