//! glTF 2.0 のバイナリ（.glb）。Blender などでレンダリングするため（D74）。
//!
//! - 物体ごとにノード、色ごとにプリミティブ。色は PBR のマテリアル（粗さと金属・ガラスは仕上げから。D174）
//! - 頂点と法線は CAD の面ごと（[`MeshObject::surfaces`]）
//! - 単位はメートル、上は +Y（glTF の決まり。AgentCAD の座標も +Y が上なので、軸はそのまま）

use indexmap::IndexSet;
use serde_json::{json, Value};

use super::obj::material_name;
use super::{linear, MeshObject};
use crate::error::{Error, Result};
use crate::part::appearance::Finish;

const VERTICES: u32 = 34962;
const INDICES: u32 = 34963;

/// 後ろに付けるバイナリと、その中の並びの説明。
#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn add(&mut self, words: impl Iterator<Item = [u8; 4]>, target: u32, mut accessor: Value) -> usize {
        let start = self.bytes.len();
        self.bytes.extend(words.flatten());
        accessor["bufferView"] = self.views.len().into();
        self.views.push(json!({
            "buffer": 0, "byteOffset": start, "byteLength": self.bytes.len() - start, "target": target,
        }));
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn vectors(&mut self, vectors: &[[f32; 3]], with_range: bool) -> usize {
        let mut accessor = json!({"componentType": 5126, "count": vectors.len(), "type": "VEC3"});
        if with_range {
            let of = |pick: fn(f32, f32) -> f32| -> [f32; 3] {
                std::array::from_fn(|k| vectors.iter().map(|v| v[k]).reduce(pick).unwrap_or(0.0))
            };
            accessor["min"] = json!(of(f32::min));
            accessor["max"] = json!(of(f32::max));
        }
        let words = vectors.iter().flatten().map(|v| v.to_le_bytes());
        self.add(words, VERTICES, accessor)
    }

    fn indices(&mut self, tri: &[[usize; 3]]) -> usize {
        let accessor = json!({"componentType": 5125, "count": 3 * tri.len(), "type": "SCALAR"});
        let words = tri.iter().flatten().map(|&i| (i as u32).to_le_bytes());
        self.add(words, INDICES, accessor)
    }
}

fn material(color: &str) -> Value {
    let [r, g, b] = linear(color);
    let finish = Finish::of(color);
    let mut material = json!({
        "name": material_name(color),
        "pbrMetallicRoughness": {
            "baseColorFactor": [r, g, b, finish.opacity()],
            "metallicFactor": finish.metallic(), "roughnessFactor": finish.roughness(),
        },
    });
    if finish.opacity() < 1.0 {
        material["alphaMode"] = json!("BLEND");
    }
    material
}

fn padded(mut bytes: Vec<u8>, with: u8) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(4), with);
    bytes
}

pub fn written(objects: &[MeshObject]) -> Result<Vec<u8>> {
    let mut buffer = Buffer::default();
    let mut colors: IndexSet<&str> = IndexSet::new();
    let (mut meshes, mut nodes) = (Vec::new(), Vec::new());
    for o in objects.iter().filter(|o| !o.tri.is_empty()) {
        let mut primitives = Vec::new();
        for s in o.surfaces() {
            let metres: Vec<[f32; 3]> = s.pos.iter().map(|p| p.map(|v| (v * 0.001) as f32)).collect();
            let normals: Vec<[f32; 3]> = s.normals.iter().map(|n| n.map(|v| v as f32)).collect();
            primitives.push(json!({
                "attributes": {"POSITION": buffer.vectors(&metres, true), "NORMAL": buffer.vectors(&normals, false)},
                "indices": buffer.indices(&s.tri),
                "material": colors.insert_full(s.color).0,
            }));
        }
        nodes.push(json!({"name": o.name, "mesh": meshes.len()}));
        meshes.push(json!({"name": o.name, "primitives": primitives}));
    }
    let document = json!({
        "asset": {"version": "2.0", "generator": "AgentCAD"},
        "scene": 0,
        "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": colors.iter().map(|c| material(c)).collect::<Vec<_>>(),
        "accessors": buffer.accessors,
        "bufferViews": buffer.views,
        "buffers": [{"byteLength": buffer.bytes.len()}],
    });
    let text = padded(document.to_string().into_bytes(), b' ');
    let total = 12 + 8 + text.len() + 8 + buffer.bytes.len();
    let word = |n: usize| -> Result<[u8; 4]> {
        let n = u32::try_from(n).map_err(|_| Error::new("GLB に書くには大きすぎます（4 GB まで）"))?;
        Ok(n.to_le_bytes())
    };
    let mut out = b"glTF\x02\0\0\0".to_vec();
    out.extend(word(total)?);
    for (kind, chunk) in [(b"JSON", text), (b"BIN\0", buffer.bytes)] {
        out.extend(word(chunk.len())?);
        out.extend(kind);
        out.extend(chunk);
    }
    Ok(out)
}
