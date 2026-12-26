//! USDZ（D173）。Apple の機器（iPhone・Vision Pro）が、そのまま開ける形。
//!
//! - 物体ごとに Mesh、色ごとに材質（UsdPreviewSurface）。1 つの物体の中の色分けは GeomSubset
//! - 単位はメートル、上は +Y（AgentCAD の座標と軸は同じ）
//! - 中身は .usda 1 つ。圧縮せず、64 バイトの切れ目に置くのが決まり

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use indexmap::IndexSet;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{linear, short, MeshObject};
use crate::error::{Error, Result};
use crate::geom::P3;
use crate::part::appearance::Finish;
use crate::usd::prim_name;

/// 材質の入れ物の名前。物体の名前には使わない。
const MATERIALS: &str = "Materials";

/// 物体の名前（`objects` の順）。USD の名前は英数字と `_` だけなので、部品の名前とは違うことがある。
pub(crate) fn names(objects: &[MeshObject]) -> Vec<String> {
    let mut used = HashSet::from([MATERIALS.to_owned()]);
    objects.iter().map(|o| prim_name(&o.name, &mut used)).collect()
}

fn list(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(", "))
}

fn tuple(p: P3) -> String {
    let [x, y, z] = p.map(short);
    format!("({x}, {y}, {z})")
}

fn metres(p: &P3) -> P3 {
    p.map(|v| v * 0.001)
}

fn mesh<'a>(name: &str, o: &'a MeshObject, colors: &mut IndexSet<&'a str>) -> String {
    let (mut points, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let mut parts = Vec::new();
    for s in o.surfaces() {
        let (first, start) = (points.len(), indices.len());
        points.extend(s.pos.iter().map(metres));
        normals.extend(s.normals);
        indices.extend(s.tri.iter().map(|t| t.map(|v| v + first)));
        parts.push((colors.insert_full(s.color).0, start..indices.len()));
    }
    let corner = |pick: fn(f64, f64) -> f64| -> P3 {
        std::array::from_fn(|k| points.iter().map(|p| p[k]).reduce(pick).unwrap_or(0.0))
    };
    let bind = |color: usize| format!("rel material:binding = </Model/{MATERIALS}/M{color}>");
    let api = "(\n        prepend apiSchemas = [\"MaterialBindingAPI\"]\n    )";
    let mut out = format!(
        "\n    def Mesh \"{name}\" {api}\n    {{\n        float3[] extent = [{}, {}]\n        \
         int[] faceVertexCounts = {}\n        int[] faceVertexIndices = {}\n        point3f[] points = {}\n        \
         normal3f[] normals = {} (\n            interpolation = \"vertex\"\n        )\n        \
         uniform token subdivisionScheme = \"none\"\n",
        tuple(corner(f64::min)),
        tuple(corner(f64::max)),
        list(indices.iter().map(|_| "3".into())),
        list(indices.iter().flatten().map(usize::to_string)),
        list(points.iter().copied().map(tuple)),
        list(normals.into_iter().map(tuple)),
    );
    if let [(color, _)] = parts[..] {
        let _ = writeln!(out, "        {}", bind(color));
    } else {
        out.push_str("        uniform token subsetFamily:materialBind:familyType = \"partition\"\n");
        for (i, (color, triangles)) in parts.into_iter().enumerate() {
            let _ = write!(
                out,
                "\n        def GeomSubset \"S{i}\" {api}\n        {{\n            uniform token elementType = \"face\"\n            \
                 uniform token familyName = \"materialBind\"\n            int[] indices = {}\n            {}\n        }}\n",
                list(triangles.map(|t| t.to_string())),
                bind(color)
            );
        }
    }
    out.push_str("    }\n");
    out
}

fn material(index: usize, color: &str) -> String {
    let finish = Finish::of(color);
    format!(
        r#"
        def Material "M{index}"
        {{
            token outputs:surface.connect = </Model/{MATERIALS}/M{index}/Surface.outputs:surface>

            def Shader "Surface"
            {{
                uniform token info:id = "UsdPreviewSurface"
                color3f inputs:diffuseColor = {}
                float inputs:metallic = {}
                float inputs:opacity = {}
                float inputs:roughness = {}
                token outputs:surface
            }}
        }}
"#,
        tuple(linear(color)),
        finish.metallic(),
        finish.opacity(),
        finish.roughness()
    )
}

fn usda(objects: &[MeshObject]) -> String {
    let mut colors = IndexSet::new();
    let named = names(objects).into_iter().zip(objects);
    let meshes: String = named
        .filter(|(_, o)| !o.tri.is_empty())
        .map(|(name, o)| mesh(&name, o, &mut colors))
        .collect();
    let materials: String = colors.iter().enumerate().map(|(i, c)| material(i, c)).collect();
    format!(
        "#usda 1.0\n(\n    defaultPrim = \"Model\"\n    metersPerUnit = 1\n    upAxis = \"Y\"\n)\n\n\
         def Xform \"Model\" (\n    kind = \"component\"\n)\n{{\n    def Scope \"{MATERIALS}\"\n    {{{materials}    }}\n{meshes}}}\n"
    )
}

/// 圧縮しない zip。中のファイルは 64 バイトの切れ目に置く。
pub(crate) fn stored(files: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let failed = |e: &dyn std::fmt::Display| Error(format!("zip を書けません: {e}"));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .with_alignment(64);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, options).map_err(|e| failed(&e))?;
        zip.write_all(content).map_err(|e| failed(&e))?;
    }
    Ok(zip.finish().map_err(|e| failed(&e))?.into_inner())
}

pub fn written(objects: &[MeshObject]) -> Result<Vec<u8>> {
    stored(&[("model.usda", usda(objects).as_bytes())])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(name: &str) -> MeshObject {
        MeshObject {
            name: name.into(),
            pos: vec![[0.0; 3], [1000.0, 0.0, 0.0], [0.0, 500.0, 0.0]],
            tri: vec![[0, 1, 2], [2, 1, 0]],
            colors: vec![0, 1],
            palette: vec!["#ff0000".into(), "#00ff00/glass".into()],
            faces: vec![0, 1],
        }
    }

    #[test]
    fn names_are_plain_and_distinct() {
        let objects = ["扉<1>", "窓<1>", "Door<2>", "Materials", "組<1>/Door<1>"].map(triangle);
        let expected = ["_1", "_1_2", "Door_2", "Materials_2", "_1__Door_1"];
        assert_eq!(names(&objects), expected);
    }

    #[test]
    fn colours_become_subsets_in_metres() {
        let text = usda(&[triangle("A")]);
        assert!(text.contains("extent = [(0, 0, 0), (1, 0.5, 0)]"), "{text}");
        assert_eq!(text.matches("def GeomSubset").count(), 2);
        assert!(
            text.contains("inputs:diffuseColor = (1, 0, 0)")
                && text.contains("inputs:diffuseColor = (0, 1, 0)")
        );
        assert_eq!(text.matches("inputs:opacity = 0.22").count(), 1, "ガラスは緑だけ");
        assert!(
            text.contains("(0, 0, 1)") && text.contains("(0, 0, -1)"),
            "面ごとの法線"
        );
    }

    #[test]
    fn files_start_on_64_byte_boundaries() {
        let made = stored(&[("a.usda", b"first"), ("folder/b", b"second!")]).unwrap();
        for content in [b"first".as_slice(), b"second!"] {
            let at = made.windows(content.len()).position(|w| w == content).unwrap();
            assert_eq!(at % 64, 0);
        }
    }
}
