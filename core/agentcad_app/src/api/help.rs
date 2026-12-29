//! メソッドの引数と説明（`help.txt`）。スクリプトを書く人と AI が見る。

use serde::{Deserialize, Serialize};

use super::Api;
use crate::error::Result;

const TEXT: &str = include_str!("help.txt");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Wanted {
    method: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct Help {
    method: &'static str,
    /// 引数（`(` から `)` まで）
    params: &'static str,
    text: String,
}

/// 行頭から始まる行がメソッドと引数、字下げした行がその説明。
fn all() -> Vec<Help> {
    let mut found: Vec<Help> = Vec::new();
    let lines = TEXT.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
    for line in lines {
        if let Some(text) = line.strip_prefix("    ") {
            if let Some(help) = found.last_mut() {
                let gap = if help.text.is_empty() { "" } else { "\n" };
                help.text.extend([gap, text]);
            }
        } else {
            let (method, params) = line.split_at(line.find('(').unwrap_or(line.len()));
            found.push(Help {
                method,
                params,
                text: String::new(),
            });
        }
    }
    found
}

impl Api {
    /// メソッドの引数と説明。`method` で始まるものだけ。
    pub(super) fn api_help(&mut self, p: Wanted) -> Result<Vec<Help>> {
        let start = p.method.unwrap_or_default();
        let mut found = all();
        found.retain(|h| h.method.starts_with(&start));
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_method_is_explained() {
        let table = include_str!("mod.rs").lines();
        let methods = table.filter_map(|l| Some(l.trim().strip_prefix('"')?.split_once("\" => call.")?.0));
        let mut methods: Vec<&str> = methods.collect();
        let mut explained: Vec<&str> = all().iter().map(|h| h.method).collect();
        methods.push("screen.look"); // 表の外（ロックの外）で答える（screen.rs）
        methods.sort();
        explained.sort();
        assert_eq!(methods, explained);
        assert!(all()
            .iter()
            .all(|h| h.params.ends_with(')') && !h.text.is_empty()));
    }
}
