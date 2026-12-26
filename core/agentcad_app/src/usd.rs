//! USD（.usda テキスト）の読み書き。OpenUSD のライブラリには依存しない（D32）。
//!
//! パート（Part.usda）:
//! ```text
//! /Part                 Xform（defaultPrim, kind=component）
//! /Part/FeatureTree     agentcad:definition = パートの定義の JSON（これが正。開くときはここだけ読む）
//! /Part/Display         Mesh（表示メッシュ。面の番号を primvars:agentcad:faceIndex、面の永続名を agentcad:faceNames）
//! /Part/Edges           BasisCurves（エッジの線分。agentcad:edgeNames）
//! ```
//! アセンブリ（Asm.usda）:
//! ```text
//! /Assembly             agentcad:definition = アセンブリの定義の JSON。部品の source はパートのファイルの相対パス
//! /Assembly/<部品>      Xform。パートを reference し、姿勢を xformOp:transform に持つ
//! ```
//! USD の prim（Display・部品の Xform）は、ほかの USD のツールで見るための「写し」。開くときは JSON だけを読む。
//! 単位は mm（metersPerUnit = 0.001）、上は +Y（一般的な 3D CAD と同じ）。

use std::collections::HashSet;
use std::fmt::{Display, Write};
use std::fs;

use serde_json::Value;

use crate::display::DisplayMesh;
use crate::error::{fail, Error, Result};
use crate::geom::{cross, dot, P3};
use crate::kernel::Pose;
use crate::part::appearance::rgb;
use crate::paths::file_name;

const FORMAT_KEY: &str = "agentcad:definition";

/// 文字列リテラル（ダブルクォート）。
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn number(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let text = format!("{v:.9}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn list(items: impl IntoIterator<Item = impl Display>) -> String {
    let mut out = String::from("[");
    for (i, item) in items.into_iter().enumerate() {
        let _ = write!(out, "{}{item}", if i > 0 { ", " } else { "" });
    }
    out.push(']');
    out
}

fn tuple(values: &[f64]) -> String {
    let parts: Vec<String> = values.iter().map(|&v| number(v)).collect();
    format!("({})", parts.join(", "))
}

fn vectors<'a>(items: impl IntoIterator<Item = &'a P3>) -> String {
    list(items.into_iter().map(|p| tuple(p)))
}

fn strings(items: &[String]) -> String {
    list(items.iter().map(|s| quoted(s)))
}

/// 列ベクトルの規約の 4×4（平行移動が 4 列目）→ USD の matrix4d（行ベクトルの規約なので、転置して書く）。
fn matrix(m: &Pose) -> String {
    let rows: Vec<String> = (0..4)
        .map(|j| tuple(&[m[0][j], m[1][j], m[2][j], m[3][j]]))
        .collect();
    format!("( {} )", rows.join(", "))
}

/// prim に使える名前（英数字と _、先頭は数字以外）。重なったら _2, _3…
pub(crate) fn prim_name(name: &str, used: &mut HashSet<String>) -> String {
    let allowed = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let plain: String = name.chars().map(allowed).collect();
    let mut base = plain.trim_matches('_').to_owned();
    if base.is_empty() {
        base.push('C');
    }
    if base.starts_with(|c: char| c.is_ascii_digit()) {
        base.insert(0, '_');
    }
    let numbered = (2..).map(|n| format!("{base}_{n}"));
    let mut names = std::iter::once(base.clone()).chain(numbered);
    names.find(|n| used.insert(n.clone())).unwrap_or(base)
}

fn header(definition: &Value, default_prim: &str) -> String {
    format!(
        "#usda 1.0\n(\n    customLayerData = {{\n        string \"agentcad:format\" = {}\n    }}\n    \
         defaultPrim = {}\n    metersPerUnit = 0.001\n    upAxis = \"Y\"\n)\n\n",
        quoted(definition["format"].as_str().unwrap_or_default()),
        quoted(default_prim)
    )
}

fn definition_line(definition: &Value) -> String {
    format!("custom string {FORMAT_KEY} = {}", quoted(&definition.to_string()))
}

/// パートのファイル。形がまだ無ければ、表示メッシュを書かない。`colors` は面ごとの色（ほかの USD のツールでも色が付く。D69）。
pub fn part_text(definition: &Value, shape: Option<(&DisplayMesh, &[&str])>) -> String {
    let mut out = header(definition, "Part");
    let _ = write!(
        out,
        "def Xform \"Part\" (\n    kind = \"component\"\n)\n{{\n    def Scope \"FeatureTree\"\n    {{\n        {}\n    }}\n",
        definition_line(definition)
    );
    if let Some((mesh, colors)) = shape.filter(|(m, _)| !m.is_empty()) {
        out.push_str(&display_prim(mesh, colors));
        if !mesh.edges.is_empty() {
            out.push_str(&edges_prim(mesh));
        }
    }
    out.push_str("}\n");
    out
}

fn display_prim(mesh: &DisplayMesh, colors: &[&str]) -> String {
    let (lo, hi) = mesh.bounds();
    // 三角形の向き: 外向きが反時計回りなら rightHanded（体積の符号で決める）
    let volume: f64 = mesh.triangles().map(|[a, b, c]| dot(a, cross(b, c))).sum();
    let orientation = if volume >= 0.0 {
        "rightHanded"
    } else {
        "leftHanded"
    };
    let colors: Vec<P3> = colors.iter().map(|c| rgb(c)).collect();
    let per_triangle = mesh.face_of_triangle.iter().map(|&f| &colors[f as usize]);
    let mut lines = vec![
        format!("float3[] extent = {}", vectors([&lo, &hi])),
        format!(
            "int[] faceVertexCounts = {}",
            list(mesh.indices.iter().map(|_| 3))
        ),
        format!(
            "int[] faceVertexIndices = {}",
            list(mesh.indices.iter().flatten())
        ),
        format!("uniform token orientation = {}", quoted(orientation)),
        format!("point3f[] points = {}", vectors(&mesh.positions)),
        per_item("int[] primvars:agentcad:faceIndex", &list(&mesh.face_of_triangle)),
        "uniform token subdivisionScheme = \"none\"".into(),
        format!(
            "custom string[] agentcad:faceNames = {}",
            strings(&mesh.face_names)
        ),
    ];
    if !colors.is_empty() {
        lines.push(per_item(
            "color3f[] primvars:displayColor",
            &vectors(per_triangle),
        ));
    }
    prim("Mesh \"Display\"", &lines)
}

fn edges_prim(mesh: &DisplayMesh) -> String {
    let lines = [
        format!("int[] curveVertexCounts = {}", list(mesh.edges.iter().map(|_| 2))),
        format!("point3f[] points = {}", vectors(mesh.edges.iter().flatten())),
        per_item("int[] primvars:agentcad:edgeIndex", &list(&mesh.edge_of_segment)),
        "uniform token type = \"linear\"".into(),
        format!(
            "custom string[] agentcad:edgeNames = {}",
            strings(&mesh.edge_names)
        ),
    ];
    prim("BasisCurves \"Edges\"", &lines)
}

/// 三角形・線分ごとの値。
fn per_item(name: &str, values: &str) -> String {
    format!("{name} = {values} (\n            interpolation = \"uniform\"\n        )")
}

fn prim(what: &str, lines: &[String]) -> String {
    let mut out = format!("\n    def {what}\n    {{\n");
    for line in lines {
        let _ = writeln!(out, "        {line}");
    }
    out.push_str("    }\n");
    out
}

/// アセンブリのファイル。`components` は (部品の ID, パートのファイルの相対パス, 姿勢)。
/// `definition` の部品の source も、パートのファイルの相対パスにしておく。
pub fn assembly_text(definition: &Value, components: &[(&str, &str, Pose)]) -> String {
    let mut out = header(definition, "Assembly");
    let _ = write!(
        out,
        "def Xform \"Assembly\" (\n    kind = \"assembly\"\n)\n{{\n    {}\n",
        definition_line(definition)
    );
    let mut used = HashSet::new();
    for (id, file, pose) in components {
        let _ = write!(
            out,
            "\n    def Xform \"{}\" (\n        prepend references = @{file}@\n    )\n    {{\n        \
             custom string agentcad:component = {}\n        matrix4d xformOp:transform = {}\n        \
             uniform token[] xformOpOrder = [\"xformOp:transform\"]\n    }}\n",
            prim_name(id, &mut used),
            quoted(id),
            matrix(pose)
        );
    }
    out.push_str("}\n");
    out
}

/// 図面のファイル（D60）。定義（シート・ビュー・寸法）と、モデルのファイルへの参照だけを持つ（形は開くたびに作る）。
/// `definition` の model も、モデルのファイルの相対パスにしておく。
pub fn drawing_text(definition: &Value, model: &str) -> String {
    // モデルの無い図面（D115）には、参照を書かない
    let model = match model {
        "" => String::new(),
        model => format!("    custom asset agentcad:model = @{model}@\n"),
    };
    format!(
        "{}def Scope \"Drawing\"\n{{\n    {}\n{model}}}\n",
        header(definition, "Drawing"),
        definition_line(definition)
    )
}

/// 一時ファイルに書いてから置き換える（書きかけのファイルを残さない）。
pub fn write_file(path: &str, content: impl AsRef<[u8]>) -> Result<()> {
    let unfinished = format!("{path}.tmp");
    fs::write(&unfinished, content)
        .and_then(|()| fs::rename(&unfinished, path))
        .map_err(|e| Error(format!("{} に書けません: {e}", file_name(path))))
}

pub fn read_file(path: &str) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error(format!("{} を読めません: {e}", file_name(path))))
}

/// `string agentcad:definition =` の後ろ（文字列リテラルの始まり）。
fn definition_start(text: &str) -> Option<&str> {
    text.match_indices(FORMAT_KEY).find_map(|(at, key)| {
        let before = text[..at].trim_end();
        let after = text[at + key.len()..].trim_start().strip_prefix('=')?;
        (before.len() < at && before.ends_with("string")).then(|| after.trim_start())
    })
}

/// AgentCAD の .usda から定義を取り出す。
pub fn read_definition(path: &str) -> Result<Value> {
    let (name, text) = (file_name(path), read_file(path)?);
    if !text.starts_with("#usda") {
        fail!("{name} はテキスト形式の USD（.usda）ではありません");
    }
    let Some(literal) = definition_start(&text) else {
        fail!("{name} に AgentCAD の定義がありません（AgentCAD で保存した USD ではありません）");
    };
    let (definition, _) = agentcad_core::usd::read(literal).map_err(Error::new)?;
    serde_json::from_str(&definition).map_err(|e| Error(format!("{name} の定義が壊れています: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        let texts = [1.0, -0.25, 1e-12, 1234.5678901239, f64::NAN].map(number);
        assert_eq!(texts, ["1", "-0.25", "0", "1234.567890124", "0"]);
    }

    #[test]
    fn prim_names_are_unique_and_valid() {
        let mut used = HashSet::new();
        let mut name = |s: &str| prim_name(s, &mut used);
        assert_eq!(
            ["Bolt<1>", "Bolt<1", "板", "3D"].map(&mut name),
            ["Bolt_1", "Bolt_1_2", "C", "_3D"]
        );
    }

    #[test]
    fn the_definition_survives_quoting() {
        let definition = serde_json::json!({"format": "agentcad.part/1", "名前": "a\"b\\c\nd"});
        let text = part_text(&definition, None);
        let literal = definition_start(&text).unwrap();
        let (json, _) = agentcad_core::usd::read(literal).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&json).unwrap(), definition);
    }
}
