//! OBJ。色は同じ名前の .mtl に書く（読むときは、色を読まない）。

use std::collections::{BTreeMap, BTreeSet};

use super::{short, MeshObject};
use crate::error::{Error, Result};
use crate::part::appearance::{rgb, Finish};
use crate::paths::{file_name, without_extension};
use crate::usd::write_file;

pub(super) fn material_name(color: &str) -> String {
    format!("color_{}", color.trim_start_matches('#').replace('/', "_"))
}

/// 物体ごとに `o`、色ごとに `usemtl`。
pub fn write(path: &str, objects: &[MeshObject]) -> Result<Vec<String>> {
    let library = format!("{}.mtl", without_extension(path));
    let colors: BTreeSet<&str> = objects
        .iter()
        .flat_map(|o| &o.palette)
        .map(String::as_str)
        .collect();
    let mut out = String::from("# AgentCAD (mm)\n");
    if !colors.is_empty() {
        out += &format!("mtllib {}\n", file_name(&library));
    }
    let mut first = 1;
    for o in objects {
        let name = o.name.split_whitespace().collect::<Vec<_>>().join("_");
        out += &format!("o {}\n", if name.is_empty() { "object" } else { &name });
        for p in &o.pos {
            out += &format!("v {}\n", p.map(short).join(" "));
        }
        let mut order: Vec<usize> = (0..o.tri.len()).collect();
        order.sort_by_key(|&t| o.colors.get(t));
        let mut last = None;
        for t in order {
            let color = o.color(t);
            if let Some(color) = color.filter(|_| color != last) {
                out += &format!("usemtl {}\n", material_name(color));
                last = Some(color);
            }
            let [a, b, c] = o.tri[t].map(|i| i + first);
            out += &format!("f {a} {b} {c}\n");
        }
        first += o.pos.len();
    }
    write_file(path, out)?;
    if colors.is_empty() {
        return Ok(vec![path.into()]);
    }
    let material = |c: &&str| {
        let [r, g, b] = rgb(c);
        let opacity = Finish::of(c).opacity();
        let clear = if opacity < 1.0 {
            format!("d {opacity}\n")
        } else {
            String::new()
        };
        format!("newmtl {}\nKd {r:.4} {g:.4} {b:.4}\n{clear}\n", material_name(c))
    };
    write_file(&library, colors.iter().map(material).collect::<String>())?;
    Ok(vec![path.into(), library])
}

/// `v` と `f`（多角形は扇形に三角形へ分ける。負の番号も可）。`o` / `g` ごとに物体を分ける。
pub fn read(bytes: &[u8], name: &str) -> Result<Vec<MeshObject>> {
    let mut points = Vec::new();
    let mut groups: Vec<(String, Vec<[usize; 3]>)> = vec![(name.into(), vec![])];
    for line in String::from_utf8_lossy(bytes).lines() {
        let mut words = line.split_whitespace();
        let broken = || Error(format!("読めない行があります: {line}"));
        match words.next() {
            Some("v") => {
                let mut number = || words.next().and_then(|w| w.parse().ok()).ok_or_else(broken);
                points.push([number()?, number()?, number()?]);
            }
            Some("o" | "g") => {
                let title = words.collect::<Vec<_>>().join(" ");
                match groups.last_mut() {
                    _ if title.is_empty() => {}
                    Some(last) if last.1.is_empty() => last.0 = title,
                    _ => groups.push((title, vec![])),
                }
            }
            Some("f") => {
                let index = |w: &str| {
                    let i: i64 = w.split('/').next()?.parse().ok()?;
                    let i = if i > 0 { i - 1 } else { points.len() as i64 + i };
                    usize::try_from(i).ok().filter(|&i| i < points.len())
                };
                let corners: Option<Vec<usize>> = words.map(index).collect();
                let corners = corners.ok_or_else(broken)?;
                if let (Some((&hub, rest)), Some(last)) = (corners.split_first(), groups.last_mut()) {
                    last.1.extend(rest.windows(2).map(|w| [hub, w[0], w[1]]));
                }
            }
            _ => {}
        }
    }
    // 物体ごとに、使っている頂点だけにする
    let object = |(name, tri): (String, Vec<[usize; 3]>)| {
        let used: BTreeSet<usize> = tri.iter().flatten().copied().collect();
        let number: BTreeMap<usize, usize> = used.iter().enumerate().map(|(n, &i)| (i, n)).collect();
        MeshObject {
            name,
            pos: used.iter().map(|&i| points[i]).collect(),
            tri: tri.iter().map(|t| t.map(|i| number[&i])).collect(),
            ..MeshObject::default()
        }
    };
    Ok(groups.into_iter().map(object).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygons_and_negative_indices() {
        let text = "v 9 9 9\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\no quad\nf -4/1 -3/2 -2/3 -1/4\n";
        let read = read(text.as_bytes(), "a").unwrap();
        assert_eq!((read[0].name.as_str(), read[0].pos.len()), ("quad", 4));
        assert_eq!(read[0].tri, [[0, 1, 2], [0, 2, 3]]);
        assert!(super::read(b"v 0 0 0\nf 1 2 3\n", "a").is_err());
    }
}
