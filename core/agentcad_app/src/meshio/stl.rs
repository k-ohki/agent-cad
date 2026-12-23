//! STL。書くのはバイナリ、読むのはバイナリとテキスト。

use super::{normal, MeshObject};
use crate::error::{fail, Error, Result};

const HEADER: usize = 80;
/// 三角形 1 つのバイト数（法線・3 頂点・属性）。
const RECORD: usize = 50;

/// 全部の物体を 1 つにまとめる（STL は物体を分けられない）。
pub fn written(objects: &[MeshObject]) -> Vec<u8> {
    let count: usize = objects.iter().map(|o| o.tri.len()).sum();
    let mut out = format!("{:HEADER$}", "AgentCAD binary STL (mm)").into_bytes();
    out.extend((count as u32).to_le_bytes());
    for o in objects {
        for &t in &o.tri {
            let corners = o.corners(t);
            let numbers = normal(corners).into_iter().chain(corners.into_iter().flatten());
            out.extend(numbers.flat_map(|v| (v as f32).to_le_bytes()));
            out.extend([0, 0]);
        }
    }
    out
}

pub fn read(bytes: &[u8], name: &str) -> Result<Vec<MeshObject>> {
    let object = |numbers: Vec<f64>| {
        let count = numbers.len() / 9;
        MeshObject {
            name: name.into(),
            pos: numbers.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect(),
            tri: (0..count).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
            ..MeshObject::default()
        }
    };
    if let Some(count) = bytes.get(HEADER..HEADER + 4) {
        let count = u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as usize;
        let records = &bytes[HEADER + 4..];
        // テキストの STL が偶然この長さになることは、まず無い
        if records.len() == RECORD * count {
            let vertices = records
                .chunks_exact(RECORD)
                .flat_map(|r| r[12..48].chunks_exact(4));
            let number = |b: &[u8]| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            return Ok(vec![object(vertices.map(number).collect())]);
        }
    }
    let text = String::from_utf8_lossy(bytes);
    if !text
        .trim_start()
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("solid"))
    {
        fail!("STL ではありません");
    }
    let mut numbers = Vec::new();
    let mut words = text.split_whitespace();
    while words.any(|w| w == "vertex") {
        for _ in 0..3 {
            let number = words.next().and_then(|w| w.parse::<f64>().ok());
            numbers.push(number.ok_or_else(|| Error::new("頂点の座標が数ではありません"))?);
        }
    }
    if numbers.len() % 9 != 0 {
        fail!("三角形の頂点の数が合いません");
    }
    Ok(vec![object(numbers)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files_are_read() {
        let text = "solid x\n facet normal 0 0 1\n  outer loop\n   vertex 0 0 0\n   vertex 1 0 0\n   vertex 0 1e0 0\n\
                    \n  endloop\n endfacet\nendsolid x\n";
        let read = read(text.as_bytes(), "a").unwrap();
        assert_eq!(read[0].tri, [[0, 1, 2]]);
        assert_eq!(read[0].pos[2], [0.0, 1.0, 0.0]);
    }
}
