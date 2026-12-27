//! ほかのソフトとのやりとり: メッシュのファイル（[`crate::meshio`]。D71・D74）と STEP（D89）の読み込みと書き出し。
//!
//! 読み込み: メッシュは全部の物体を 1 つにまとめ、インポートのフィーチャー 1 つだけのパートにする。STEP は曲面のまま受け渡し、
//! 取り込んだ形は普通の立体なので、カットやフィレットもできる。部品がいくつもあれば、部品ごとのパートと、それを並べた
//! アセンブリにする。
//! 書き出し: パートはボディ、アセンブリは部品ごとに姿勢を反映したボディ。面の色（外観）も書く。

use std::collections::HashSet;
use std::fs;

use encoding_rs::SHIFT_JIS;
use indexmap::IndexSet;
use serde::Serialize;

use crate::cadscene;
use crate::error::{fail, Error, Result};
use crate::geom::{cross, dot, Mat3};
use crate::kernel::meshbody::Triangles;
use crate::kernel::{Pose, StepBody, StepPart};
use crate::meshio::{self, MeshObject};
use crate::part::appearance::rgb;
use crate::part::features::ImportFeature;
use crate::part::{Feature, PartDocument};
use crate::paths::{absolute_path, extension, file_name, stem};
use crate::quat;
use crate::usd::write_file;
use crate::workspace::{Document, Loading, Workspace};

/// 書き出しの細かさ: 名前 → 弦誤差 / モデル寸法（曲面は、どの細かさでも 15° 以下に分ける）。`standard` は画面の表示と同じメッシュ。
const QUALITY: [(&str, Option<f64>); 3] = [("coarse", Some(4e-3)), ("standard", None), ("fine", Some(2e-4))];

pub fn is_step_file(path: &str) -> bool {
    matches!(extension(path).as_str(), "step" | "stp")
}

/// 書き出した結果。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Exported {
    pub path: String,
    pub files: Vec<String>,
    pub objects: usize,
    /// STEP は 0
    pub triangles: usize,
    /// 手で動かせる所の数（cadscene だけ）
    pub movable: usize,
}

fn colored_faces<'a>(doc: &'a PartDocument, name: &str) -> Result<(&'a crate::part::Body, Vec<&'a str>)> {
    let Some(body) = &doc.body else {
        fail!("{name} には形状がありません");
    };
    let colors = doc.definition.appearance.face_colors(&body.names, doc.features());
    Ok((body, colors))
}

/// パートのボディを、書き出す物体にする。
fn part_object(doc: &PartDocument, name: &str, quality: Option<f64>) -> Result<MeshObject> {
    let (body, colors) = colored_faces(doc, name)?;
    let finer;
    let faces = match quality {
        None => body.shape.faces(),
        Some(chord) => {
            finer = body.shape.finer_faces(chord)?;
            &finer
        }
    };
    let palette: IndexSet<&str> = {
        let mut sorted = colors.clone();
        sorted.sort_unstable();
        sorted.into_iter().collect()
    };
    let mut out = MeshObject {
        name: name.into(),
        palette: palette.iter().map(|c| c.to_string()).collect(),
        ..MeshObject::default()
    };
    for (i, (face, color)) in faces.iter().zip(&colors).enumerate() {
        let (first, count) = (out.pos.len(), face.tri.len());
        out.pos.extend(&face.pos);
        out.tri.extend(face.tri.iter().map(|t| t.map(|v| v + first)));
        out.faces.extend(std::iter::repeat_n(i, count));
        let color = palette.get_index_of(color).unwrap_or(0);
        out.colors.extend(std::iter::repeat_n(color, count));
    }
    if out.tri.is_empty() {
        fail!("{name} には形状がありません");
    }
    Ok(out)
}

fn step_part(doc: &PartDocument, name: &str) -> Result<StepPart> {
    let (body, colors) = colored_faces(doc, name)?;
    let look = &doc.definition.appearance;
    let differs = |&(_, color): &(usize, &str)| color != look.part_color();
    let faces = colors.into_iter().enumerate().filter(differs);
    Ok(StepPart {
        name: name.into(),
        shape: body.shape.clone(),
        color: look.part.as_deref().map(rgb), // 色を付けていなければ、相手のソフトの既定の色
        face_colors: faces.map(|(i, c)| (i, rgb(c))).collect(),
    })
}

/// 規格では英数字だけだが、日本語の名前をそのまま書くソフトもある。
fn step_text(path: &str) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error(format!("{} を読めません: {e}", file_name(path))))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(text.into());
    }
    let (text, broken) = SHIFT_JIS.decode_without_bom_handling(bytes);
    if !broken {
        return Ok(text.into_owned());
    }
    Ok(bytes.iter().map(|&b| char::from(b)).collect())
}

fn hex(color: crate::kernel::Rgb) -> String {
    let value = serde_json::json!(color);
    let color = crate::part::appearance::normalized_color(&value).ok().flatten();
    color.unwrap_or_default()
}

/// STEP の部品 1 つを、インポートのフィーチャーだけのパートにする（再生成はまだ）。
fn part_of_step(ws: &Workspace, body: &StepBody) -> Result<PartDocument> {
    let mut doc = PartDocument::new(ws.kernel);
    let id = doc.add(Feature::new(ImportFeature::of_step(&body.name, &body.text)?));
    let look = &mut doc.definition.appearance;
    look.part = body.color.map(hex);
    let faces = body.face_colors.iter();
    look.faces = faces
        .map(|&(i, c)| (format!("{id}/F{}", i + 1), hex(c)))
        .collect();
    Ok(doc)
}

fn is_rigid(m: &Pose) -> bool {
    let [a, b, c] = rotation(m);
    let near = |v: f64, want: f64| (v - want).abs() <= 1e-6 + 1e-5 * want;
    let square = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(p, q)| near(dot(p, q), 0.0));
    square && [a, b, c].iter().all(|&p| near(dot(p, p), 1.0)) && dot(a, cross(b, c)) > 0.0
}

fn rotation(m: &Pose) -> Mat3 {
    std::array::from_fn(|i| [m[i][0], m[i][1], m[i][2]])
}

fn is_unmoved(m: &Pose) -> bool {
    let expected = |i: usize, j: usize| if i == j { 1.0 } else { 0.0 };
    (0..4).all(|i| (0..4).all(|j| (m[i][j] - expected(i, j)).abs() <= 1e-8 + 1e-5 * expected(i, j)))
}

/// ファイル名・部品の ID に使える、ほかと重ならない名前。
fn unique_name(name: &str, used: &mut HashSet<String>) -> String {
    let allowed = |c: char| {
        if c < ' ' || r#"\/:*?"<>|"#.contains(c) {
            '_'
        } else {
            c
        }
    };
    let base: String = name.chars().map(allowed).collect();
    let base = match base.trim_matches([' ', '.']) {
        "" => "Part",
        base => base,
    };
    let numbered = (2..).map(|n| format!("{base}_{n}"));
    let mut names = std::iter::once(base.to_owned()).chain(numbered);
    let found = names.find(|n| !used.contains(n)).unwrap_or_default();
    used.insert(found.clone());
    found
}

impl Workspace {
    /// メッシュのファイルを、インポートのフィーチャーだけの新しいパート（未保存）にする。
    pub(crate) fn open_mesh(&mut self, path: &str) -> Result<String> {
        let mut all = Triangles {
            pos: vec![],
            tri: vec![],
        };
        for o in meshio::read(path)? {
            let first = all.pos.len();
            all.pos.extend(o.pos);
            all.tri.extend(o.tri.iter().map(|t| t.map(|i| i + first)));
        }
        let mut doc = PartDocument::new(self.kernel);
        doc.add(Feature::new(ImportFeature::of_mesh(file_name(path), &all)?));
        Ok(self.regenerate_and_insert(doc, stem(path), None))
    }

    /// STEP のファイルを開く。部品が 1 つならパート、いくつもあれば（または動かして置いてあれば）アセンブリ（どれも未保存）。
    /// 読めなかったものは `open_notes` に入れる。
    pub(crate) fn open_step(&mut self, path: &str) -> Result<String> {
        let (title, file) = (stem(path), file_name(path));
        let read = self.kernel.read_step(&step_text(path)?);
        let (bodies, mut notes) = read.map_err(|e| Error(format!("{file} を読めません: {e}")))?;
        let id = match &bodies[..] {
            [] => {
                let why: String = notes.iter().take(3).map(|n| format!("（{n}）")).collect();
                fail!("{file} に読める立体がありません{why}");
            }
            [only] if matches!(&only.placements[..], [m] if is_unmoved(m)) => {
                let doc = part_of_step(self, only)?;
                self.regenerate_and_insert(doc, title, None)
            }
            _ => self.open_step_assembly(&bodies, title, &mut notes)?,
        };
        self.open_notes = notes;
        Ok(id)
    }

    fn open_step_assembly(
        &mut self,
        bodies: &[StepBody],
        title: &str,
        notes: &mut Vec<String>,
    ) -> Result<String> {
        let mut used = HashSet::new();
        let mut loading = Vec::new();
        for body in bodies {
            let name = if body.name.is_empty() { title } else { &body.name };
            loading.push(Loading {
                name: unique_name(name, &mut used),
                path: None,
                doc: Box::new(part_of_step(self, body)?),
            });
        }
        let names: Vec<String> = loading.iter().map(|l| l.name.clone()).collect();
        let id = self.new_assembly(title);
        let parts = self.insert_parts(loading, title);
        let assembly = self.assembly(&id)?;
        for ((body, name), part) in bodies.iter().zip(&names).zip(&parts) {
            for (n, m) in (1..).zip(&body.placements) {
                let place = format!("{name}<{n}>");
                if !is_rigid(m) {
                    notes.push(format!("{place}: 鏡映・拡大縮小つきの配置には対応していません"));
                    continue;
                }
                let at = [m[0][3], m[1][3], m[2][3]];
                assembly.add(&place, part, at, quat::from_matrix(&rotation(m)), Some(true));
            }
        }
        self.dont_ask(&id)?;
        Ok(id)
    }

    /// CAD データを書き出す。拡張子で形式を決める。
    pub fn export(&mut self, id: &str, path: &str, quality: &str) -> Result<Exported> {
        if matches!(self.entry(id)?.doc, Document::Drawing(_)) {
            fail!("図面は PDF・DXF で書き出してください");
        }
        let path = absolute_path(path);
        if is_step_file(&path) {
            return self.export_step(id, path);
        }
        let Some((_, fineness)) = QUALITY.iter().find(|(name, _)| *name == quality) else {
            fail!("未知の細かさ: {quality}（coarse / standard / fine）");
        };
        let entry = self.entry(id)?;
        let objects = match &entry.doc {
            Document::Assembly(_) => {
                let leaves = self.leaves(id);
                let placed = leaves.iter().map(|c| {
                    let mut object = part_object(self.part(&c.source)?, &c.id, *fineness)?;
                    object.pos.iter_mut().for_each(|p| *p = c.place(*p));
                    Ok(object)
                });
                placed.collect::<Result<Vec<_>>>()?
            }
            _ => vec![part_object(self.part(id)?, &entry.name, *fineness)?],
        };
        if objects.is_empty() {
            fail!("アセンブリに部品がありません");
        }
        let (count, triangles) = (objects.len(), objects.iter().map(|o| o.tri.len()).sum());
        let mut movable = 0;
        let files = if extension(&path) == cadscene::EXTENSION {
            let content;
            (content, movable) = cadscene::written(self, id, objects)?;
            write_file(&path, content)?;
            vec![path.clone()]
        } else {
            meshio::write(&path, &objects)?
        };
        Ok(Exported {
            files,
            path,
            objects: count,
            triangles,
            movable,
        })
    }

    /// STEP（AP242）に書き出す。同じパートの部品は 1 つの形を共有する。
    fn export_step(&self, id: &str, path: String) -> Result<Exported> {
        let entry = self.entry(id)?;
        let (mut parts, mut placed) = (Vec::new(), Vec::new());
        if let Document::Assembly(_) = &entry.doc {
            let leaves = self.leaves(id);
            let mut sources: IndexSet<&str> = IndexSet::new();
            for c in &leaves {
                let (index, is_new) = sources.insert_full(&c.source);
                if is_new {
                    parts.push(step_part(self.part(&c.source)?, &self.entry(&c.source)?.name)?);
                }
                placed.push((index, c.matrix(), c.id.clone()));
            }
            if parts.is_empty() {
                fail!("アセンブリに部品がありません");
            }
        } else {
            parts.push(step_part(self.part(id)?, &entry.name)?);
        }
        let text = self.kernel.write_step(&entry.name, &parts, &placed);
        write_file(
            &path,
            text.map_err(|e| Error(format!("STEP に書き出せません: {e}")))?,
        )?;
        Ok(Exported {
            files: vec![path.clone()],
            path,
            objects: placed.len().max(1),
            triangles: 0,
            movable: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Kernel;
    use crate::part::features::{ExtrudeFeature, SketchFeature};
    use crate::part::PlaneRef;

    /// 40×20×10 の箱。上の面だけ色を付ける。
    fn block(ws: &mut Workspace) -> String {
        let id = ws.new_part("箱");
        let part = ws.part_mut(&id).unwrap();
        let mut f = SketchFeature::on(PlaneRef::Plane("Front".into()));
        let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]].map(|p| f.sketch.point(p));
        for i in 0..4 {
            f.sketch.line(&corners[i], &corners[(i + 1) % 4], false);
        }
        let sketch = part.add(Feature::new(f));
        part.add(Feature::new(ExtrudeFeature {
            sketch,
            distance: 10.0,
            ..ExtrudeFeature::default()
        }));
        let faces = &mut part.definition.appearance.faces;
        faces.insert("Extrude1/end".into(), "#00ff00".into());
        part.regenerate();
        id
    }

    /// 同じ箱を 2 つ、離して置く。
    fn pair(ws: &mut Workspace) -> String {
        let part = block(ws);
        let id = ws.new_assembly("組");
        let a = ws.assembly(&id).unwrap();
        a.add("箱<1>", &part, [0.0; 3], quat::IDENTITY, None);
        a.add("箱<2>", &part, [0.0, 0.0, 50.0], quat::IDENTITY, None);
        id
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("agentcad-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn meshes_are_exported_with_colors_and_opened_as_a_part() {
        let dir = folder("exchange");
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let mut ws = Workspace::new(Kernel::Prism);
        let id = pair(&mut ws);
        let made = ws.export(&id, &path("a.3mf"), "standard").unwrap();
        assert_eq!((made.objects, made.triangles), (2, 24));
        let read = meshio::read(&made.path).unwrap();
        assert_eq!([&read[0].name, &read[1].name], ["箱<1>", "箱<2>"]);
        assert!(read[0].palette.contains(&"#00ff00".to_owned()) && read[0].palette.len() == 2);

        ws.export(&id, &path("a.stl"), "fine").unwrap();
        let opened = ws.open(&path("a.stl")).unwrap();
        assert!(ws.entry(&opened).unwrap().path.is_none());
        let body = ws.part(&opened).unwrap().body.as_ref().unwrap();
        assert!((body.shape.volume().unwrap() - 16000.0).abs() < 1e-3);
        assert_eq!(body.shape.faces().len(), 12);

        let empty = ws.new_part("空");
        assert!(ws
            .export(&empty, &path("e.stl"), "standard")
            .unwrap_err()
            .0
            .contains("形状"));
        assert!(ws
            .export(&id, &path("e.iges"), "standard")
            .unwrap_err()
            .0
            .contains("形式"));
        assert!(ws
            .export(&id, &path("e.stl"), "ultra")
            .unwrap_err()
            .0
            .contains("細かさ"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn step_keeps_the_parts_their_places_and_colors() {
        let kernel = || Kernel::Brep;
        let dir = folder("step");
        let path = dir.join("組.step").to_string_lossy().into_owned();
        let mut ws = Workspace::new(kernel());
        let id = pair(&mut ws);
        assert_eq!(ws.export(&id, &path, "standard").unwrap().objects, 2);
        let mut again = Workspace::new(kernel());
        let id = again.open(&path).unwrap();
        assert!(again.open_notes.is_empty(), "{:?}", again.open_notes);
        let a = again.assembly(&id).unwrap();
        let components: Vec<_> = a.definition.components.values().cloned().collect();
        assert_eq!(components.len(), 2);
        assert_eq!(components[0].source, components[1].source);
        assert!((components[1].position[2] - 50.0).abs() < 1e-9 && components[1].fixed);
        let part = again.part(&components[0].source).unwrap();
        let volume = part.body.as_ref().unwrap().shape.volume().unwrap();
        assert!((volume - 8000.0).abs() < 1e-6);
        let colors: Vec<_> = part.definition.appearance.faces.values().collect();
        assert_eq!(colors, ["#00ff00"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_are_safe_for_files() {
        let mut used = HashSet::new();
        let names = ["a/b", "a:b", " .. ", "x"].map(|n| unique_name(n, &mut used));
        assert_eq!(names, ["a_b", "a_b_2", "Part", "x"]);
    }
}
