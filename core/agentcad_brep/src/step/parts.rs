//! 部品の構成を読む: 名前・置き方・色。書くほうは [`super::product`]。
//!
//! 立体は「形の表し方（SHAPE_REPRESENTATION）」という入れ物に入っていて、組み立ては、入れ物から入れ物への移し方の積み重ねに
//! なっている。根の入れ物からたどり、立体の入っている入れ物に着くたびに、そこまでの移し方を置き場所として数える。

use std::collections::{HashMap, HashSet};

use super::forms::{Forms, Units};
use super::p21::{File, Record, Value};
use super::read::{self, Solid};
use super::{Found, Pose, Rgb, IDENTITY};
use crate::error::Result;
use crate::math::*;
use crate::topo::{Body, Draft, EdgeId, FaceId, VertexId};

pub fn read(file: &File) -> Result<(Vec<Found>, Vec<String>)> {
    let scene = Scene::of(file);
    let colors = colors(file);
    let mut refused = Vec::new();
    let mut found = Vec::new();
    // 入れ物の番号順だと、部品は書かれた順に並ぶ
    for (&shape, items) in &scene.solids {
        let name = scene.names.get(&scene.home(shape)).cloned().unwrap_or_default();
        let forms = Forms {
            file,
            units: units(file, shape),
        };
        let mut own: Vec<(u64, String, Solid)> = Vec::new();
        for &id in items {
            let title = file.record(id).map(|r| r.text(0).to_owned()).unwrap_or_default();
            let title = if name.trim().is_empty() {
                title
            } else {
                name.clone()
            };
            match read::solid(&forms, id) {
                Ok(solid) => own.push((id, title, solid)),
                Err(e) => refused.push(format!("{title}: {e}")),
            }
        }
        let placements = scene.placements(shape);
        for (name, body, faces) in joined(own) {
            found.push(painted(name, body, &faces, &colors, placements.clone()));
        }
    }
    let sheets = file.all("SHELL_BASED_SURFACE_MODEL");
    refused.extend(
        sheets
            .iter()
            .map(|(_, r)| format!("{}: 閉じていない面だけの形です", r.text(0))),
    );
    Ok((found, refused))
}

/// 色を引くための、立体と面の番号（面はその番号の属す立体も）。
type Origins = Vec<(u64, u64, FaceId)>;

/// 同じ部品の離れた立体を 1 つにする。重なっていて合わせられなければ、別々のまま。
fn joined(own: Vec<(u64, String, Solid)>) -> Vec<(String, Body, Origins)> {
    let origins = |(id, _, s): &(u64, String, Solid), first: usize| -> Origins {
        let shifted = |f: FaceId| FaceId((f.index() + first) as u32);
        s.faces.iter().map(|&(face, f)| (*id, face, shifted(f))).collect()
    };
    if own.len() > 1 {
        let (mut draft, mut all) = (Draft::default(), Origins::new());
        for part in &own {
            all.extend(origins(part, draft.faces.len()));
            append(&mut draft, &part.2.body);
        }
        if let Ok(body) = draft.finish() {
            return vec![(own[0].1.clone(), body, all)];
        }
    }
    let alone = |part: (u64, String, Solid)| {
        let faces = origins(&part, 0);
        (part.1, part.2.body, faces)
    };
    own.into_iter().map(alone).collect()
}

fn append(draft: &mut Draft, body: &Body) {
    let (points, edges) = (draft.vertices.len() as u32, draft.edges.len() as u32);
    draft.vertices.extend(body.vertices());
    for e in body.edges() {
        let ends = e.ends.map(|v| VertexId(v.0 + points));
        draft.edge(e.curve.clone(), e.range, ends);
    }
    for face in body.faces() {
        let mut loops = face.loops.clone();
        loops
            .iter_mut()
            .flatten()
            .for_each(|c| c.edge = EdgeId(c.edge.0 + edges));
        draft.face(face.surface.clone(), face.flipped, loops);
    }
}

fn painted(
    name: String,
    body: Body,
    faces: &Origins,
    colors: &HashMap<u64, Rgb>,
    placements: Vec<Pose>,
) -> Found {
    let color = faces.first().and_then(|f| colors.get(&f.0)).copied();
    let mut own: Vec<(FaceId, Rgb)> = Vec::new();
    for (solid, entity, face) in faces {
        let rgb = colors.get(entity).or_else(|| colors.get(solid)).copied();
        // まとめた面では、先に書いてある色
        if let Some(rgb) = rgb.filter(|_| rgb != color && own.iter().all(|o| o.0 != *face)) {
            own.push((*face, rgb));
        }
    }
    Found {
        name,
        body,
        color,
        face_colors: own,
        placements,
    }
}

/// 入れ物と、その間の移し方。
struct Scene {
    /// 入れ物 → 中の立体
    solids: std::collections::BTreeMap<u64, Vec<u64>>,
    /// 入れ物 → 部品の名前
    names: HashMap<u64, String>,
    /// 同じものを指す入れ物の代表（部品の定義につながっているほう）
    homes: HashMap<u64, u64>,
    /// 子 → (親, 親の中での姿勢)。どちらも代表の番号
    uses: HashMap<u64, Vec<(u64, Pose)>>,
}

const SOLIDS: [&str; 3] = ["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "FACETED_BREP"];

impl Scene {
    fn of(file: &File) -> Scene {
        let mut out = Scene {
            solids: Default::default(),
            names: HashMap::new(),
            homes: HashMap::new(),
            uses: HashMap::new(),
        };
        let all: HashSet<u64> = SOLIDS.iter().flat_map(|k| file.all(k)).map(|s| s.0).collect();
        let mut held = HashSet::new();
        for kind in [
            "ADVANCED_BREP_SHAPE_REPRESENTATION",
            "SHAPE_REPRESENTATION",
            "FACETED_BREP_SHAPE_REPRESENTATION",
        ] {
            for (id, r) in file.all(kind) {
                let items: Vec<u64> = r.ids(1).unwrap_or_default();
                let own: Vec<u64> = items
                    .iter()
                    .copied()
                    .filter(|i| all.contains(i) && held.insert(*i))
                    .collect();
                if !own.is_empty() {
                    out.solids.insert(id, own);
                }
            }
        }
        // どの入れ物にも入っていない立体は、原点に置く
        let mut loose: Vec<u64> = all.difference(&held).copied().collect();
        loose.sort_unstable();
        if let Some(&first) = loose.first() {
            out.solids.insert(first, loose);
        }

        let mut shape_of: HashMap<u64, u64> = HashMap::new(); // 部品の定義 → 入れ物
        for (_, r) in file.all("SHAPE_DEFINITION_REPRESENTATION") {
            let Some((definition, shape)) = defined(file, r) else {
                continue;
            };
            shape_of.entry(definition).or_insert(shape);
            if let Some(name) = name_of(file, definition) {
                out.names.entry(shape).or_insert(name);
            }
        }
        // 移し方の書いていない関係は、同じものの別の表し方
        for (id, r) in file.all("SHAPE_REPRESENTATION_RELATIONSHIP") {
            let r = file.part(id, "REPRESENTATION_RELATIONSHIP").unwrap_or(r);
            if file
                .part(id, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
                .is_some()
            {
                continue;
            }
            if let (Ok(a), Ok(b)) = (r.id(2), r.id(3)) {
                let (a, b) = if out.names.contains_key(&a) {
                    (a, b)
                } else {
                    (b, a)
                };
                if !out.names.contains_key(&b) {
                    out.homes.insert(b, a);
                }
            }
        }
        for (_, r) in file.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
            if let Some((child, parent, pose)) = out.placed(file, r, &shape_of) {
                out.uses.entry(child).or_default().push((parent, pose));
            }
        }
        for kind in ["SHAPE_REPRESENTATION", "ADVANCED_BREP_SHAPE_REPRESENTATION"] {
            for (id, r) in file.all(kind) {
                for item in r.ids(1).unwrap_or_default() {
                    if let Some((child, pose)) =
                        file.part(item, "MAPPED_ITEM").and_then(|m| mapped(file, m, id))
                    {
                        let (child, parent) = (out.home(child), out.home(id));
                        out.uses.entry(child).or_default().push((parent, pose));
                    }
                }
            }
        }
        out
    }

    fn home(&self, mut shape: u64) -> u64 {
        for _ in 0..16 {
            match self.homes.get(&shape) {
                Some(&next) => shape = next,
                None => break,
            }
        }
        shape
    }

    /// 組み立ての中の 1 か所: (子, 親, 姿勢)。
    fn placed(&self, file: &File, r: &Record, shape_of: &HashMap<u64, u64>) -> Option<(u64, u64, Pose)> {
        let (relation, at) = (r.id(0).ok()?, r.id(1).ok()?);
        let shapes = file.part(relation, "REPRESENTATION_RELATIONSHIP")?;
        let ends = [self.home(shapes.id(2).ok()?), self.home(shapes.id(3).ok()?)];
        let moved = file
            .part(relation, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")?
            .id(0)
            .ok()?;
        let moved = file.part(moved, "ITEM_DEFINED_TRANSFORMATION")?;
        let frame = |i: usize, shape: u64| pose(file, moved.id(i).ok()?, shape);
        let (from, to) = (frame(2, ends[0])?, frame(3, ends[1])?);
        let pose = times(&to, &inverse(&from));
        // ふつうは子から親への移し方だが、逆に書くソフトもある。部品の定義で確かめる
        let used = file.record(at).ok()?.id(2).ok()?;
        let used = file.part(used, "NEXT_ASSEMBLY_USAGE_OCCURRENCE");
        let child = used
            .and_then(|u| shape_of.get(&u.id(4).ok()?))
            .map(|&s| self.home(s));
        match child == Some(ends[1]) && child != Some(ends[0]) {
            true => Some((ends[1], ends[0], inverse(&pose))),
            false => Some((ends[0], ends[1], pose)),
        }
    }

    fn placements(&self, shape: u64) -> Vec<Pose> {
        /// 組み立ての深さの上限（自分を含む組み立ての書いてあるファイルで、止まらなくならないように）
        const DEEPEST: u32 = 32;
        fn climb(scene: &Scene, shape: u64, below: &Pose, depth: u32, out: &mut Vec<Pose>) {
            match scene.uses.get(&shape) {
                Some(uses) if depth < DEEPEST => {
                    uses.iter().for_each(|(parent, pose)| {
                        climb(scene, *parent, &times(pose, below), depth + 1, out)
                    });
                }
                _ => out.push(*below),
            }
        }
        let mut out = Vec::new();
        climb(self, self.home(shape), &IDENTITY, 0, &mut out);
        out
    }
}

/// `SHAPE_DEFINITION_REPRESENTATION` の指す、部品の定義と入れ物。
fn defined(file: &File, r: &Record) -> Option<(u64, u64)> {
    let own = file.record(r.id(0).ok()?).ok()?;
    let definition = own.id(2).ok()?;
    file.part(definition, "PRODUCT_DEFINITION")
        .or_else(|| file.part(definition, "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS"))?;
    Some((definition, r.id(1).ok()?))
}

fn name_of(file: &File, definition: u64) -> Option<String> {
    let version = file.record(definition).ok()?.id(2).ok()?;
    let product = file.record(file.record(version).ok()?.id(2).ok()?).ok()?;
    let name = [product.text(1), product.text(0)]
        .into_iter()
        .find(|n| !n.trim().is_empty())?;
    Some(name.to_owned())
}

/// `MAPPED_ITEM` の指す入れ物と、置く姿勢。
fn mapped(file: &File, item: &Record, parent: u64) -> Option<(u64, Pose)> {
    let map = file.record(item.id(1).ok()?).ok()?;
    let child = map.id(1).ok()?;
    let from = pose(file, map.id(0).ok()?, child)?;
    let to = pose(file, item.id(2).ok()?, parent)?;
    Some((child, times(&to, &inverse(&from))))
}

fn pose(file: &File, id: u64, shape: u64) -> Option<Pose> {
    let f = Forms {
        file,
        units: units(file, shape),
    }
    .frame(id)
    .ok()?;
    let row = |i: usize| [f.x[i], f.y[i], f.z[i], f.origin[i]];
    Some([row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]])
}

fn times(a: &Pose, b: &Pose) -> Pose {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}

/// 回転と平行移動だけの行列の逆。
fn inverse(m: &Pose) -> Pose {
    let at = |i: usize, j: usize| match (i, j) {
        (3, _) => IDENTITY[3][j],
        (_, 3) => -(0..3).map(|k| m[k][i] * m[k][3]).sum::<f64>(),
        _ => m[j][i],
    };
    std::array::from_fn(|i| std::array::from_fn(|j| at(i, j)))
}

/// 入れ物の単位。書いていなければ mm と rad。
fn units(file: &File, shape: u64) -> Units {
    let mut out = Units {
        length: 1.0,
        angle: 1.0,
    };
    let context = file.record(shape).ok().and_then(|r| r.id(2).ok());
    let listed = context.and_then(|c| file.part(c, "GLOBAL_UNIT_ASSIGNED_CONTEXT")?.ids(0).ok());
    for id in listed.unwrap_or_default() {
        if file.part(id, "LENGTH_UNIT").is_some() {
            // SI の長さの基本は m
            out.length = unit_size(file, id, 0).map_or(1.0, |m| tidy(1000.0 * m));
        } else if file.part(id, "PLANE_ANGLE_UNIT").is_some() {
            out.angle = unit_size(file, id, 0).unwrap_or(1.0);
        }
    }
    out
}

/// 単位の、SI の基本の単位での大きさ。
fn unit_size(file: &File, id: u64, depth: u32) -> Option<f64> {
    if let Some(r) = file.part(id, "SI_UNIT") {
        return Some(match r.word(0) {
            "KILO" => 1e3,
            "DECI" => 1e-1,
            "CENTI" => 1e-2,
            "MILLI" => 1e-3,
            "MICRO" => 1e-6,
            "NANO" => 1e-9,
            _ => 1.0,
        });
    }
    let r = file.part(id, "CONVERSION_BASED_UNIT").filter(|_| depth < 8)?;
    let (measure, at) = (file.records(r.id(1).ok()?).ok()?, |r: &Record| {
        Some((r.number(0).ok()?, r.id(1).ok()?))
    });
    let (value, base) = measure.iter().find_map(at)?;
    Some(value * unit_size(file, base, depth + 1)?)
}

/// 立体・面の番号 → 色。上書きの指定があれば、そちら。
fn colors(file: &File) -> HashMap<u64, Rgb> {
    let mut out = HashMap::new();
    for kind in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"] {
        for (_, r) in file.all(kind) {
            let looks = r.ids(1).unwrap_or_default();
            if let (Ok(item), Some(rgb)) = (r.id(2), looks.into_iter().find_map(|s| color(file, s, 0))) {
                out.insert(item, rgb);
            }
        }
    }
    out
}

/// 見た目の記録をたどって、最初に見つかる面の色。
fn color(file: &File, id: u64, depth: u32) -> Option<Rgb> {
    let r = file.record(id).ok().filter(|_| depth < 10)?;
    match r.kind.as_str() {
        "COLOUR_RGB" => return Some([r.number(1).ok()?, r.number(2).ok()?, r.number(3).ok()?]),
        "DRAUGHTING_PRE_DEFINED_COLOUR" | "PRE_DEFINED_COLOUR" => {
            let on = |k: usize, names: [&str; 4]| f64::from(u8::from(names.contains(&r.text(0)) && k < 3));
            return Some([
                on(0, ["red", "yellow", "magenta", "white"]),
                on(1, ["green", "yellow", "cyan", "white"]),
                on(2, ["blue", "magenta", "cyan", "white"]),
            ]);
        }
        // 線の色は、面の色ではない
        "CURVE_STYLE" | "POINT_STYLE" | "SURFACE_STYLE_BOUNDARY" => return None,
        _ => {}
    }
    let ids = |v: &Value| match v {
        Value::Id(id) => vec![*id],
        Value::List(list) => list.iter().filter_map(Value::id).collect(),
        _ => vec![],
    };
    r.args
        .iter()
        .flat_map(ids)
        .find_map(|id| color(file, id, depth + 1))
}
