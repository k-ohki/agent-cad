//! アセンブリから、画面に渡すデータを作る。
//!
//! 並び: `JSON の長さ（u32）` `JSON（4 の倍数まで空白で埋める）` `頂点` `番号` `光の近さ` `光の明るさ`。数はリトルエンディアン。
//! - 頂点は 16 バイト: 位置（f32 × 3、メートル、+Y が上）と法線（i8 × 3）と、空き 1 バイト
//! - 番号は u32 で、全部の頂点の通し番号。三角形は、パートの中で（フィーチャー, 色）ごとにまとめる
//! - 光の並びは [`crate::light::Light`]
//!
//! 面が何かは、フィーチャーの名前と色で決める。光の計算に要るガラスと照明はここで、ほかは画面が決める（`web/room.js`）。

use std::collections::BTreeMap;

use agentcad_app::display::DisplayMesh;
use agentcad_app::error::{Error, Result};
use agentcad_app::geom::{cross, dot, norm, sub, P3};
use agentcad_app::part::appearance::{feature_of_face, Finish};
use agentcad_app::part::PartDocument;
use agentcad_app::quat::Quat;
use agentcad_app::workspace::{Document, Workspace};
use serde::Serialize;

use crate::light::{bake, Light, Stuff, Triangle};

/// 部屋とみなす、水平の広がりの下限（mm）。これより小さいものの中は歩けない。
const ROOM: f64 = 1500.0;

pub struct Scene {
    pub bytes: Vec<u8>,
    pub objects: usize,
    pub triangles: usize,
}

#[derive(Serialize)]
struct Header {
    format: u32,
    /// 中身から決まる番号。画面は、家具の配置をこの名前で覚える。
    id: String,
    title: String,
    vertices: usize,
    parts: Vec<Part>,
    items: Vec<Item>,
    movable: Vec<Movable>,
    light: Light,
}

#[derive(Serialize)]
struct Part {
    groups: Vec<Group>,
}

/// 同じフィーチャーの、同じ色の三角形。
#[derive(Serialize)]
struct Group {
    name: String,
    color: String,
    /// 光を通す・光る（`glass`・`lamp`）。ほかは `None`。
    stuff: Option<&'static str>,
    first: usize,
    count: usize,
}

/// 動かせる部品（アセンブリのすぐ下）の、書き出したときの姿勢。配置を保存するとき（`layout.rs`）に使う。
#[derive(Serialize)]
struct Movable {
    name: String,
    group: usize,
    /// mm
    position: P3,
    rotation: Quat,
}

/// 置いてある部品。
#[derive(Serialize)]
struct Item {
    name: String,
    part: usize,
    /// 行ごとの 3×4。位置はメートル。
    matrix: Vec<f64>,
    /// いっしょに動く部品どうしは同じ番号。動かせなければ `None`。
    group: Option<usize>,
}

/// 頂点ごとの法線: 同じ CAD の面の中で、まわりの三角形を角の角度で平均する。
fn normals(mesh: &DisplayMesh) -> Vec<P3> {
    let mut sums = vec![[0.0; 3]; mesh.positions.len()];
    for t in &mesh.indices {
        let p = t.map(|i| mesh.positions[i as usize]);
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let length = norm(n);
        if length == 0.0 {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (sub(p[(k + 1) % 3], p[k]), sub(p[(k + 2) % 3], p[k]));
            let angle = (dot(a, b) / (norm(a) * norm(b))).clamp(-1.0, 1.0).acos();
            let sum = &mut sums[t[k] as usize];
            *sum = std::array::from_fn(|c| sum[c] + n[c] / length * angle);
        }
    }
    let unit = |s: P3| match norm(s) {
        0.0 => [0.0, 1.0, 0.0],
        length => s.map(|v| v / length),
    };
    sums.into_iter().map(unit).collect()
}

/// 三角形を（フィーチャー, 色）ごとにまとめる。
fn grouped(
    mesh: &DisplayMesh,
    part: &PartDocument,
    colors: &[String],
) -> Vec<(String, String, Vec<[u32; 3]>)> {
    let mut groups: BTreeMap<(&str, &str), Vec<[u32; 3]>> = BTreeMap::new();
    for (t, &face) in mesh.indices.iter().zip(&mesh.face_of_triangle) {
        let feature = feature_of_face(&mesh.face_names[face as usize]);
        let key = (feature, colors[face as usize].as_str());
        groups.entry(key).or_default().push(*t);
    }
    let name = |id: &str| {
        let feature = part.features().iter().find(|f| f.id == id);
        feature.map_or(id, |f| &f.name).to_owned()
    };
    groups
        .into_iter()
        .map(|((f, c), t)| (name(f), c.to_owned(), t))
        .collect()
}

/// 仕上げと名前から、光を通すもの・光るものを見分ける。
fn stuff_of(name: &str, color: &str) -> Stuff {
    if Finish::of(color) == Finish::Glass {
        return Stuff::Glass;
    }
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let lamp = [
        "ダウンライト",
        "電球",
        "照明",
        "ランプ",
        "蛍光灯",
        "シーリングライト",
        "スタンドの傘",
        "lamp",
        "bulb",
        "light",
    ];
    let not = [
        "枠",
        "コード",
        "台",
        "足",
        "脚",
        "スイッチ",
        "箱",
        "frame",
        "鏡",
        "mirror",
    ];
    if has(&["ガラス", "glass"]) {
        Stuff::Glass
    } else if has(&lamp) && !has(&not) {
        Stuff::Lamp
    } else {
        Stuff::Plain
    }
}

/// `#rrggbb` の、光を返す割合。
fn linear(color: &str) -> [f32; 3] {
    std::array::from_fn(|k| {
        let text = color.get(2 * k + 1..2 * k + 3);
        let v = text.and_then(|t| u8::from_str_radix(t, 16).ok()).unwrap_or(128);
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// 中身から決まる番号（FNV-1a）。
fn fingerprint(parts: [&[u8]; 3]) -> String {
    let bytes = parts.into_iter().flatten();
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

pub fn of_assembly(ws: &mut Workspace, doc: &str) -> Result<Scene> {
    let entry = ws.entry(doc)?;
    let Document::Assembly(assembly) = &entry.doc else {
        return Err(Error::new("ウォークスルーにできるのはアセンブリです"));
    };
    let title = entry.name.clone();
    // 部品ごとの、いっしょに動く部品の組。固定の部品につながっていれば動かせない（配置と同じ。D162）
    let components = &assembly.definition.components;
    let mut group_of: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for id in components.keys() {
        if group_of.contains_key(id) {
            continue;
        }
        let together = assembly.connected(id)?;
        let fixed = together.iter().any(|c| components[c].fixed);
        let group = (!fixed).then_some(group_of.len());
        group_of.extend(together.into_iter().map(|c| (c, group)));
    }

    let movable = components.values().filter_map(|c| {
        Some(Movable {
            name: c.id.clone(),
            group: group_of[&c.id]?,
            position: c.position,
            rotation: c.rotation,
        })
    });
    let movable = movable.collect();

    let (mut vertices, mut indices): (Vec<u8>, Vec<u8>) = Default::default();
    let (mut count, mut triangles) = (0, 0);
    let (mut parts, mut items): (Vec<Part>, Vec<Item>) = Default::default();
    let mut part_of: BTreeMap<String, Option<usize>> = BTreeMap::new();
    let mut fixed: Vec<Triangle> = Vec::new();
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    let top: Vec<String> = components.keys().cloned().collect();
    for leaf in ws.leaves(doc) {
        let part = match part_of.get(&leaf.source) {
            Some(&part) => part,
            None => {
                let mesh = ws.mesh(&leaf.source).filter(|m| !m.is_empty());
                let part = mesh.map(|mesh| -> Result<usize> {
                    let colors = ws.face_colors(&leaf.source);
                    let mut groups = Vec::new();
                    for (name, color, t) in grouped(&mesh, ws.part(&leaf.source)?, &colors) {
                        let numbers = t.iter().flatten().flat_map(|&i| (i + count).to_le_bytes());
                        groups.push(Group {
                            stuff: match stuff_of(&name, &color) {
                                Stuff::Plain => None,
                                Stuff::Glass => Some("glass"),
                                Stuff::Lamp => Some("lamp"),
                            },
                            name,
                            color,
                            first: indices.len() / 4,
                            count: 3 * t.len(),
                        });
                        indices.extend(numbers);
                    }
                    for (p, n) in mesh.positions.iter().zip(normals(&mesh)) {
                        vertices.extend(p.iter().flat_map(|v| ((v * 1e-3) as f32).to_le_bytes()));
                        vertices.extend(n.map(|v| (v * 127.0).round() as i8 as u8));
                        vertices.push(0);
                    }
                    count += mesh.positions.len() as u32;
                    parts.push(Part { groups });
                    Ok(parts.len() - 1)
                });
                let part = part.transpose()?;
                part_of.insert(leaf.source.clone(), part);
                part
            }
        };
        let Some(part) = part else { continue };
        if let Some(mesh) = ws.mesh(&leaf.source) {
            triangles += mesh.indices.len();
            for p in mesh.positions.iter().map(|&p| leaf.place(p)) {
                low = std::array::from_fn(|k| low[k].min(p[k]));
                high = std::array::from_fn(|k| high[k].max(p[k]));
            }
        }
        // サブアセンブリの中の部品は、外の部品といっしょに動く
        let owner = top.iter().find(|id| {
            let rest = leaf.id.strip_prefix(id.as_str());
            rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
        });
        let Some(owner) = owner else { continue };
        if group_of[owner].is_none() {
            if let Some(mesh) = ws.mesh(&leaf.source) {
                let colors = ws.face_colors(&leaf.source);
                for (name, color, t) in grouped(&mesh, ws.part(&leaf.source)?, &colors) {
                    let (color, stuff) = (linear(&color), stuff_of(&name, &color));
                    let at = |i: u32| leaf.place(mesh.positions[i as usize]).map(|v| v * 1e-3);
                    fixed.extend(t.iter().map(|t| Triangle {
                        at: t.map(at),
                        color,
                        stuff,
                    }));
                }
            }
        }
        let mut matrix = leaf.matrix()[..3].concat();
        [3, 7, 11].iter().for_each(|&i| matrix[i] *= 1e-3);
        items.push(Item {
            name: owner.clone(),
            part,
            matrix,
            group: group_of[owner],
        });
    }
    if items.is_empty() {
        return Err(Error::new("アセンブリに、形のある部品がありません"));
    }
    if high[0] - low[0] < ROOM || high[2] - low[2] < ROOM {
        return Err(Error::new("ウォークスルーにするには小さすぎます（床の広さが 1.5 m 四方より大きい、部屋や建物のアセンブリで使えます）"));
    }
    let light = bake(&fixed);
    let mut header = Header {
        format: 3,
        id: String::new(),
        title,
        vertices: count as usize,
        parts,
        items,
        movable,
        light,
    };
    let objects = header.items.len();
    let text = |h: &Header| serde_json::to_vec(h).unwrap_or_default();
    header.id = fingerprint([&text(&header), &vertices, &indices]);
    let mut json = text(&header);
    json.resize(json.len().next_multiple_of(4), b' ');
    let length = (json.len() as u32).to_le_bytes();
    let near = header.light.near.iter().flat_map(|v| v.to_le_bytes());
    let data = header.light.data.iter().flatten().flat_map(|v| v.to_le_bytes());
    let light: Vec<u8> = near.chain(data).collect();
    Ok(Scene {
        bytes: [&length, &json[..], &vertices, &indices, &light].concat(),
        objects,
        triangles,
    })
}
