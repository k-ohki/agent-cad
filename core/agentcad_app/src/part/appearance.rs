//! 外観（色）。一般的な 3D CAD の「外観」と同じく、面 > フィーチャー > パート の順に優先する（D69）。
//!
//! 面の永続名は `<フィーチャー ID>/...`（パターンの複製は `<ID>~<n>/...`）なので、名前の先頭でフィーチャーの色を引く。
//! パターン・ミラーの複製は、パターン自身に色が無ければ元の色を引き継ぐ。

use std::sync::Arc;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::feature::Feature;
use crate::error::{fail, Result};
use crate::naming::{base_name, TopoNames};

/// 色を付けていない部品の色（viewer.js の BASE と同じ）。
pub const DEFAULT_PART: &str = "#b8c2d4";

/// 色は "#rrggbb"（小文字）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub part: Option<String>,
    /// フィーチャーの ID → 色
    pub features: IndexMap<String, String>,
    /// 面の永続名 → 色
    pub faces: IndexMap<String, String>,
}

fn hex(rgb: [f64; 3]) -> String {
    let part = |v: f64| (v * 255.0).round_ties_even().clamp(0.0, 255.0) as u8;
    let [r, g, b] = rgb.map(part);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// "#rrggbb" / "#rgb" / [r, g, b]（0〜1）/ null を、"#rrggbb"（小文字）か `None` に。
pub fn normalized_color(color: &Value) -> Result<Option<String>> {
    if let Ok(rgb) = <[f64; 3]>::deserialize(color) {
        return Ok(Some(hex(rgb)));
    }
    let text = match color {
        Value::Null => return Ok(None),
        Value::String(s) if s.is_empty() => return Ok(None),
        Value::String(s) => s.trim(),
        _ => "",
    };
    let digits = text
        .strip_prefix('#')
        .filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
    let full = match digits {
        Some(d) if d.len() == 3 => d.chars().flat_map(|c| [c, c]).collect(),
        Some(d) if d.len() == 6 => d.to_owned(),
        _ => match color {
            Value::String(s) => fail!("色は #rrggbb で指定してください: {s}"),
            other => fail!("色は #rrggbb で指定してください: {other}"),
        },
    };
    Ok(Some(format!("#{}", full.to_lowercase())))
}

/// "#rrggbb" → 0〜1 の 3 成分。
pub fn rgb(color: &str) -> [f64; 3] {
    let part = |i: usize| color.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    [1, 3, 5].map(|i| f64::from(part(i).unwrap_or(0)) / 255.0)
}

/// 面の永続名 → それを作ったフィーチャーの ID（パターンの複製 "LPattern1~2" は "LPattern1"）。
pub fn feature_of_face(name: &str) -> &str {
    let id = name.split('/').next().unwrap_or_default();
    id.split('~').next().unwrap_or_default()
}

impl Appearance {
    /// パート全体の色。
    pub fn part_color(&self) -> &str {
        self.part.as_deref().unwrap_or(DEFAULT_PART)
    }

    fn feature_color<'a>(&'a self, id: &str, features: &[Arc<Feature>], seen: &[&str]) -> Option<&'a str> {
        if let Some(color) = self.features.get(id) {
            return Some(color);
        }
        if seen.contains(&id) {
            return None;
        }
        let feature = features.iter().find(|f| f.id == id)?;
        let seen = [seen, &[id]].concat();
        let mut seeds = feature.seeds().iter();
        seeds.find_map(|s| self.feature_color(s, features, &seen))
    }

    /// 面ごとの色。面の色は、条件の付いた名前（分かれた面の一部）を、付いていない名前（全部）より優先する。
    pub fn face_colors<'a>(&'a self, names: &TopoNames, features: &[Arc<Feature>]) -> Vec<&'a str> {
        let labels = names.face_labels();
        let color = |name: &String| {
            let of_feature = self.feature_color(feature_of_face(name), features, &[]);
            of_feature.unwrap_or_else(|| self.part_color())
        };
        let mut out: Vec<&str> = labels.iter().map(color).collect();
        let (whole, some): (Vec<_>, Vec<_>) =
            self.faces.iter().partition(|(name, _)| base_name(name) == **name);
        for (name, color) in whole.into_iter().chain(some) {
            names.own_faces(name).into_iter().for_each(|f| out[f] = color);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn colors_are_written_in_one_way() {
        let of = |v| normalized_color(&v).unwrap();
        assert_eq!(of(json!("#FA0")).as_deref(), Some("#ffaa00"));
        assert_eq!(of(json!([1, 0.5, 2])).as_deref(), Some("#ff80ff"));
        assert_eq!((of(json!(null)), of(json!(""))), (None, None));
        assert!(normalized_color(&json!("red")).is_err());
    }
}
