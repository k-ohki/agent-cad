//! STEP（ISO 10303-21）の読み書き（D89）。形はカーネルの記録のまま、曲面も厳密に受け渡す。

use std::collections::HashMap;

use solidcore_ops::step_assembly::placed_bodies;
use solidcore_record::step::p21;
use solidcore_record::step::product::{self, Colour as FileColour, ProductStructure};
use solidcore_step::topology::read_solids_with;
use solidcore_step::write::product::{products, Colour, ExportBody, ExportProduct, Header};

use crate::error::{Error, Result};
use crate::solid::{union, Solid};
use crate::trims::FaceTrims;

pub type Rgb = [f64; 3];
/// 軸 x・y・z と原点を行に並べた姿勢（ふつうの 4x4 の転置）。
pub type Placement = [[f64; 4]; 4];

/// 読んだ立体: (名前, 立体, 立体の色, [(面の番号, 色)], [置かれている姿勢])。
pub type ReadBody = (String, Solid, Option<Rgb>, Vec<(u32, Rgb)>, Vec<Placement>);
/// 書く部品: (名前, 立体, 立体の色, [(面の番号, 色)])。
pub type Part<'a> = (String, &'a Solid, Option<Rgb>, Vec<(u32, Rgb)>);

const IDENTITY: Placement = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// STEP の文字列を読む。戻り値は (立体, 読めなかったものの理由)。
pub fn read_step(text: &str) -> Result<(Vec<ReadBody>, Vec<String>)> {
    let exchange = p21::parse(text).map_err(|e| Error::new(format!("STEP: {e}")))?;
    let read = read_solids_with(&exchange, &FaceTrims);
    let mut refused: Vec<String> = read.failures.iter().map(|f| f.message.clone()).collect();

    // 部品の構成が読めないファイルでも、形は原点に置いて開く
    let structure = product::read(&exchange).unwrap_or_default();
    let colours = colours(&structure);
    let mut placements: HashMap<u64, Vec<Placement>> = HashMap::new();
    for body in placed_bodies(&structure).unwrap_or_default() {
        placements.entry(body.entity).or_default().push(body.transform);
    }

    // 離れた塊からなる 1 つの部品は、塊ごとの立体で書かれている → 部品ごとに集める
    let mut parts: Vec<(Option<String>, Vec<ReadBody>)> = Vec::new();
    for solid in read.solids {
        let name = [&solid.name, solid.product.as_ref().unwrap_or(&solid.name)]
            .into_iter()
            .rfind(|n| !n.trim().is_empty())
            .cloned()
            .unwrap_or_default();
        if solid.sheet {
            refused.push(format!("{name}: 閉じていない面だけの形です"));
            continue;
        }
        match Solid::from_record(&solid.brep) {
            Ok((made, groups)) => {
                let faces = groups
                    .iter()
                    .zip(&solid.face_origin)
                    .filter_map(|(&group, entity)| Some((group, *colours.get(entity)?)))
                    .collect();
                let at = placements.remove(&solid.item).unwrap_or_else(|| vec![IDENTITY]);
                let body = (name, made, colours.get(&solid.item).copied(), faces, at);
                let part = parts.iter_mut().find(|(product, bodies)| {
                    product.is_some() && *product == solid.product && bodies[0].4 == body.4
                });
                match part {
                    Some((_, bodies)) => bodies.push(body),
                    None => parts.push((solid.product, vec![body])),
                }
            }
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    let mut bodies = Vec::new();
    for (_, part) in parts {
        match merged(&part) {
            Some(one) => bodies.push(one),
            None => bodies.extend(part),
        }
    }
    Ok((bodies, refused))
}

/// 同じ部品の立体を 1 つにする。1 つしか無いか、合わせられなければ `None`（別々のまま）。
fn merged(part: &[ReadBody]) -> Option<ReadBody> {
    let [head, _, ..] = part else { return None };
    let solids: Vec<&Solid> = part.iter().map(|b| &b.1).collect();
    let (solid, sources) = union(&solids).ok()??;
    let mut colour_of: HashMap<u32, Rgb> = HashMap::new();
    let mut first = 0;
    for body in part {
        let count = body.1.shape().ok()?.groups.count as u32;
        if let Some(rgb) = body.2.filter(|_| body.2 != head.2) {
            colour_of.extend((first..first + count).map(|face| (face, rgb))); // 先頭と違う色は、面の色として残す
        }
        colour_of.extend(body.3.iter().map(|&(face, rgb)| (first + face, rgb)));
        first += count;
    }
    let faces = (0..)
        .zip(&sources)
        .filter_map(|(face, from)| Some((face, from.iter().find_map(|f| colour_of.get(f).copied())?)))
        .collect();
    Some((head.0.clone(), solid, head.2, faces, head.4.clone()))
}

/// 立体・面（ファイルの中の番号）→ 色。上書きの指定があればそちら。
fn colours(structure: &ProductStructure) -> HashMap<u64, Rgb> {
    let mut found = HashMap::new();
    for overriding in [false, true] {
        for style in structure
            .styles
            .iter()
            .filter(|s| s.overrides.is_some() == overriding)
        {
            let rgb = style
                .surface
                .iter()
                .find_map(|s| match s.fill.as_ref().or(s.rendering.as_ref())? {
                    FileColour::Rgb { rgb, .. } => Some(*rgb),
                    FileColour::PreDefined { rgb, .. } => *rgb,
                });
            if let Some(rgb) = rgb {
                found.insert(style.item, rgb);
            }
        }
    }
    found
}

/// STEP（AP242）の文字列にする。`placed` は (部品の番号, 姿勢, 名前)。空なら最初の部品だけのファイル。
pub fn write_step(
    name: String,
    parts: &[Part<'_>],
    placed: Vec<(usize, Placement, String)>,
) -> Result<String> {
    let world: Vec<Solid> = parts.iter().map(|p| p.1.in_world()).collect::<Result<_>>()?;
    let mut all = Vec::with_capacity(parts.len() + 1);
    for ((part, _, colour, faces), solid) in parts.iter().zip(&world) {
        let shape = solid.shape()?;
        let faces = faces
            .iter()
            .flat_map(|&(group, rgb)| {
                shape
                    .groups
                    .members(group as usize)
                    .map(move |face| (face, paint(rgb)))
            })
            .collect();
        let body = ExportBody {
            name: part.clone(),
            record: &shape.record,
            color: colour.map(paint),
            faces,
            layer: String::new(),
            material: None,
        };
        all.push(ExportProduct {
            name: part.clone(),
            bodies: vec![body],
            children: Vec::new(),
        });
    }
    let root = if placed.is_empty() { 0 } else { all.len() };
    if !placed.is_empty() {
        all.push(ExportProduct {
            name: name.clone(),
            bodies: Vec::new(),
            children: placed,
        });
    }
    let header = Header {
        file_name: name,
        originating_system: "AgentCAD".into(),
        preprocessor_version: "AgentCAD".into(),
        ..Header::default()
    };
    products(&all, root, &header).map_err(|e| Error::new(e.to_string()))
}

fn paint(rgb: Rgb) -> Colour {
    Colour {
        rgb: rgb.map(|v| v.clamp(0.0, 1.0) as f32),
        opacity: 1.0,
        name: String::new(),
    }
}
