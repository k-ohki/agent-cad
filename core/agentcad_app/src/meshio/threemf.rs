//! 3MF（zip の中の XML）。

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use indexmap::IndexSet;
use roxmltree::{Document, Node};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::{short, MeshObject};
use crate::error::{fail, Error, Result};
use crate::geom::{cross, dot, P3};
use crate::part::appearance::Finish;

const NAMESPACE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>
"#;
const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>
"#;

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 物体ごとに `object`、色は `basematerials`（三角形ごとの `pid` / `p1`）。
fn model(objects: &[MeshObject]) -> String {
    let colors: IndexSet<&str> = objects
        .iter()
        .flat_map(|o| &o.palette)
        .map(String::as_str)
        .collect();
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"ja-JP\" xmlns=\"{NAMESPACE}\">\n \
         <metadata name=\"Application\">AgentCAD</metadata>\n <resources>\n"
    );
    if !colors.is_empty() {
        out += "  <basematerials id=\"1\">\n";
        for c in &colors {
            let shown = c.split('/').next().unwrap_or_default().to_uppercase();
            let alpha = (Finish::of(c).opacity() * 255.0).round() as u8;
            out += &format!("   <base name=\"{c}\" displaycolor=\"{shown}{alpha:02X}\"/>\n");
        }
        out += "  </basematerials>\n";
    }
    let mut items = String::new();
    for (i, o) in objects.iter().enumerate() {
        let id = i + 2;
        let color = |t: usize| o.color(t).and_then(|c| colors.get_index_of(c));
        let default = color(0)
            .map(|c| format!(" pid=\"1\" pindex=\"{c}\""))
            .unwrap_or_default();
        let name = escaped(&o.name);
        out += &format!(
            "  <object id=\"{id}\" type=\"model\" name=\"{name}\"{default}>\n   <mesh>\n    <vertices>\n"
        );
        for p in &o.pos {
            let [x, y, z] = p.map(short);
            out += &format!("     <vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>\n");
        }
        out += "    </vertices>\n    <triangles>\n";
        for (t, [a, b, c]) in o.tri.iter().enumerate() {
            let color = color(t)
                .map(|c| format!(" pid=\"1\" p1=\"{c}\""))
                .unwrap_or_default();
            out += &format!("     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"{color}/>\n");
        }
        out += "    </triangles>\n   </mesh>\n  </object>\n";
        items += &format!("  <item objectid=\"{id}\"/>\n");
    }
    out + " </resources>\n <build>\n" + &items + " </build>\n</model>\n"
}

pub fn written(objects: &[MeshObject]) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let files = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELATIONSHIPS),
        ("3D/3dmodel.model", &model(objects)),
    ];
    let failed = |e: &dyn std::fmt::Display| Error(format!("3MF を作れません: {e}"));
    for (name, text) in files {
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(|e| failed(&e))?;
        zip.write_all(text.as_bytes()).map_err(|e| failed(&e))?;
    }
    Ok(zip.finish().map_err(|e| failed(&e))?.into_inner())
}

/// 行ごとの 3×4 の配置。
type Matrix = [[f64; 4]; 3];
const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

/// `transform` 属性（12 個。行ベクトルに右から掛ける並び）。
fn transform(node: Node) -> Result<Matrix> {
    let Some(text) = node.attribute("transform") else {
        return Ok(IDENTITY);
    };
    let numbers: Option<Vec<f64>> = text.split_whitespace().map(|w| w.parse().ok()).collect();
    let numbers = numbers.filter(|n| n.len() == 12);
    let numbers = numbers.ok_or_else(|| Error(format!("配置が正しくありません: {text}")))?;
    Ok(std::array::from_fn(|i| {
        std::array::from_fn(|j| numbers[3 * j + i])
    }))
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    let entry = |i: usize, j: usize| {
        let sum: f64 = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        sum + if j == 3 { a[i][3] } else { 0.0 }
    };
    std::array::from_fn(|i| std::array::from_fn(|j| entry(i, j)))
}

fn place(m: &Matrix, p: P3) -> P3 {
    m.map(|[a, b, c, d]| a * p[0] + b * p[1] + c * p[2] + d)
}

fn is_mirror(m: &Matrix) -> bool {
    let [a, b, c] = m.map(|[x, y, z, _]| [x, y, z]);
    dot(a, cross(b, c)) < 0.0
}

fn number<T: std::str::FromStr>(node: Node, name: &str) -> Result<T> {
    let value = node.attribute(name).and_then(|v| v.trim().parse().ok());
    value.ok_or_else(|| Error(format!("{} の {name} が正しくありません", node.tag_name().name())))
}

fn children<'a, 'i: 'a>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |n| n.tag_name().name() == name)
}

struct Reader<'a, 'i> {
    objects: HashMap<&'a str, Node<'a, 'i>>,
    /// 材料の ID → 色
    colors: HashMap<&'a str, Vec<String>>,
    /// 長さの単位（mm）
    unit: f64,
    found: Vec<MeshObject>,
}

impl Reader<'_, '_> {
    /// 物体（と、その中の部品）を `m` の配置で加える。
    fn add(&mut self, id: &str, m: &Matrix, name: &str, depth: usize) -> Result<()> {
        let Some(&object) = self.objects.get(id).filter(|_| depth < 64) else {
            fail!("物体 {id} がありません");
        };
        let own = object.attribute("name").unwrap_or_default();
        for mesh in children(object, "mesh") {
            let title = [name, own].into_iter().find(|n| !n.is_empty());
            let mut out = MeshObject {
                name: title.map_or_else(|| format!("object{id}"), String::from),
                ..MeshObject::default()
            };
            for v in children(mesh, "vertices").flat_map(|n| children(n, "vertex")) {
                let p = [number(v, "x")?, number(v, "y")?, number(v, "z")?];
                out.pos.push(place(m, p).map(|c| c * self.unit));
            }
            let mut colors = Vec::new();
            for t in children(mesh, "triangles").flat_map(|n| children(n, "triangle")) {
                let [a, b, c] = [number(t, "v1")?, number(t, "v2")?, number(t, "v3")?];
                out.tri.push(if is_mirror(m) { [a, c, b] } else { [a, b, c] }); // 鏡映でも外向きを保つ
                let group = t.attribute("pid").or(object.attribute("pid"));
                let index = t.attribute("p1").or(object.attribute("pindex")).unwrap_or("0");
                let group = group.and_then(|g| self.colors.get(g));
                colors.push(group.and_then(|g| g.get(index.parse::<usize>().ok()?)));
            }
            let mut palette: Vec<String> = colors.iter().flatten().map(|&c| c.clone()).collect();
            palette.sort();
            palette.dedup();
            if !palette.is_empty() {
                let index = |c: &Option<&String>| palette.iter().position(|p| Some(p) == *c).unwrap_or(0);
                out.colors = colors.iter().map(index).collect();
                out.palette = palette;
            }
            self.found.push(out);
        }
        let name = if own.is_empty() { name } else { own };
        for c in children(object, "components").flat_map(|n| children(n, "component")) {
            let id = c.attribute("objectid").unwrap_or_default();
            self.add(id, &product(m, &transform(c)?), name, depth + 1)?;
        }
        Ok(())
    }
}

/// zip の中の 3D モデル（`3D/*.model`）の XML。
fn model_text(bytes: &[u8]) -> Result<String> {
    let broken = |e: &dyn std::fmt::Display| Error(format!("3MF ではありません（{e}）"));
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| broken(&e))?;
    let is_model = |name: &String| {
        let name = name.to_lowercase();
        name.starts_with("3d/") && name.ends_with(".model")
    };
    let mut names = zip.file_names().flatten().map(String::from);
    let Some(name) = names.find(is_model) else {
        fail!("3D モデル（3D/*.model）がありません");
    };
    drop(names);
    let mut text = String::new();
    let mut file = zip.by_name(&name).map_err(|e| broken(&e))?;
    file.read_to_string(&mut text).map_err(|e| broken(&e))?;
    Ok(text)
}

pub fn read(bytes: &[u8], _name: &str) -> Result<Vec<MeshObject>> {
    let text = model_text(bytes)?;
    let document = Document::parse(&text).map_err(|e| Error(format!("XML が壊れています: {e}")))?;
    let root = document.root_element();
    let resources = || children(root, "resources");
    let color = |b: Node| {
        let shown = b.attribute("displaycolor").and_then(|c| c.get(..7));
        shown.unwrap_or("#808080").to_lowercase()
    };
    let mut reader = Reader {
        objects: resources()
            .flat_map(|r| children(r, "object"))
            .filter_map(|o| Some((o.attribute("id")?, o)))
            .collect(),
        colors: resources()
            .flat_map(|r| children(r, "basematerials"))
            .filter_map(|m| Some((m.attribute("id")?, children(m, "base").map(color).collect())))
            .collect(),
        unit: match root.attribute("unit") {
            Some("micron") => 1e-3,
            Some("centimeter") => 10.0,
            Some("inch") => 25.4,
            Some("foot") => 304.8,
            Some("meter") => 1000.0,
            _ => 1.0,
        },
        found: vec![],
    };
    for item in children(root, "build").flat_map(|b| children(b, "item")) {
        let id = item.attribute("objectid").unwrap_or_default();
        reader.add(id, &transform(item)?, "", 0)?;
    }
    Ok(reader.found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_and_placements_are_applied() {
        let model = format!(
            "<model unit=\"centimeter\" xmlns=\"{NAMESPACE}\"><resources><object id=\"1\"><mesh><vertices>\
             <vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices>\
             <triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh></object>\
             <object id=\"2\" name=\"組\"><components><component objectid=\"1\" transform=\"-1 0 0 0 1 0 0 0 1 0 0 2\"/>\
             </components></object></resources><build><item objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 5 0 0\"/>\
             <item objectid=\"2\"/></build></model>"
        );
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("3D/a.model", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(model.as_bytes()).unwrap();
        let read = read(&zip.finish().unwrap().into_inner(), "a").unwrap();
        assert_eq!(
            read[0].pos,
            [[50.0, 0.0, 0.0], [60.0, 0.0, 0.0], [50.0, 10.0, 0.0]]
        );
        assert_eq!((read[1].name.as_str(), read[1].tri[0]), ("組", [0, 2, 1]));
        assert_eq!(read[1].pos[1], [-10.0, 0.0, 20.0]);
    }
}
