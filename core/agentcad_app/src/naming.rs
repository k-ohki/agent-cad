//! トポロジカルネーミング（永続名）と参照の解決。
//!
//! 名前の付け方（カーネルの履歴から決める）
//! - 押し出し / 回転の側面: `<feature>/side/<スケッチの要素の ID>`
//! - 端面: `<feature>/start` | `<feature>/end`
//! - 変形して残った面: 入力の側の名前を引き継ぐ
//! - フィレットの面: `<feature>/fillet/<エッジ名>`
//! - エッジ: `E[<面名a>|<面名b>]`（名前の順）
//!
//! 同じ名前が複数できた場合（面の分割など）は `#2`, `#3`… を付ける。順序は形から決まる値（重心など）で決め、
//! 列挙の順に依存しないようにする。
//!
//! 参照の解決（[`TopoNames::find_face`]・[`TopoNames::find_edge`]。フィーチャー・合致からの参照は必ずここを通す）
//! 1. 完全一致
//! 2. ほかの面と 1 枚にまとまって使われなくなった名前なら、まとまった面（同じ平面に並ぶ面など。どちらの名前が残るかは、
//!    カーネルと面の順番で変わる）
//! 3. `#n` を無視して候補が 1 つだけなら、それを採用（分割が解消・発生した場合の救済）
//! 4. それ以外はエラー（候補つき）

use std::collections::HashMap;

use agentcad_core::naming::number_names;
use indexmap::IndexMap;

use crate::error::{Error, Result};
use crate::kernel::{Made, Origin};

type Names = IndexMap<String, usize>;

/// 面・エッジの名前 → 番号。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopoNames {
    pub faces: Names,
    pub edges: Names,
    /// まとまって使われなくなった名前
    old_faces: Names,
    old_edges: Names,
}

/// 見つかった面・エッジ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved<'a> {
    pub index: usize,
    /// 実際に解決された名前。
    pub name: &'a str,
    /// 完全一致ではなく、救済で解決した。
    pub repaired: bool,
}

pub fn edge_name(a: &str, b: &str) -> String {
    format!("E[{}|{}]", a.min(b), a.max(b))
}

/// 名前から `#2` などの番号を除く。
pub fn base_name(name: &str) -> String {
    let mut parts = name.split('#');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let rest = part.trim_start_matches(|c: char| c.is_ascii_digit());
        if rest.len() == part.len() {
            out.push('#');
        }
        out.push_str(rest);
    }
    out
}

fn find<'a>(kind: &str, table: &'a Names, old: &Names, name: &str) -> Result<Resolved<'a>> {
    if let Some((name, &index)) = table.get_key_value(name) {
        let repaired = false;
        return Ok(Resolved {
            index,
            name,
            repaired,
        });
    }
    if let Some(&index) = old.get(name) {
        if let Some((name, _)) = table.iter().find(|(_, &i)| i == index) {
            let repaired = false;
            return Ok(Resolved {
                index,
                name,
                repaired,
            });
        }
    }
    let base = base_name(name);
    let candidates: Vec<(&String, &usize)> = table.iter().filter(|(n, _)| base_name(n) == base).collect();
    if let [(name, &index)] = candidates[..] {
        let repaired = true;
        return Ok(Resolved {
            index,
            name,
            repaired,
        });
    }
    let names: Vec<&str> = candidates.iter().map(|(n, _)| n.as_str()).collect();
    let hint = match names.is_empty() {
        true => String::new(),
        false => format!("（候補: {}）", names.join(", ")),
    };
    Err(Error(format!("{kind} {name} が見つかりません{hint}")))
}

impl TopoNames {
    pub fn find_face(&self, name: &str) -> Result<Resolved<'_>> {
        find("面", &self.faces, &self.old_faces, name)
    }

    pub fn find_edge(&self, name: &str) -> Result<Resolved<'_>> {
        find("エッジ", &self.edges, &self.old_edges, name)
    }

    /// 番号ごとの面の名前。
    pub fn face_labels(&self) -> Vec<&str> {
        labels(&self.faces)
    }

    pub fn edge_labels(&self) -> Vec<&str> {
        labels(&self.edges)
    }
}

fn labels(table: &Names) -> Vec<&str> {
    let mut out = vec![""; table.values().max().map_or(0, |m| m + 1)];
    table.iter().for_each(|(n, &i)| out[i] = n);
    out
}

/// 同じ名前をまとめ、形から決まる順に `#n` を振る。`names` は番号の順。
fn numbered(names: Vec<String>, key: impl Fn(usize) -> Vec<i64>) -> Names {
    let mut count: HashMap<&str, usize> = HashMap::new();
    names.iter().for_each(|n| *count.entry(n).or_default() += 1);
    let keys: Vec<Option<Vec<i64>>> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (count[n.as_str()] > 1).then(|| key(i)))
        .collect();
    number_names(&names, &keys).into_iter().collect()
}

/// フィーチャー `id` の演算の結果に名前を付ける。`inputs` は、演算に渡した形の名前（渡した順）。
pub fn name_result(id: &str, made: &Made, inputs: &[&TopoNames]) -> TopoNames {
    let faces: Vec<Vec<&str>> = inputs.iter().map(|t| t.face_labels()).collect();
    let edges = inputs.first().map(|t| t.edge_labels()).unwrap_or_default();
    let face = |input: usize, face: usize| faces.get(input).and_then(|f| f.get(face)).copied();
    let name = |(i, origin): (usize, &Origin)| match origin {
        Origin::Side(tag) => format!("{id}/side/{tag}"),
        Origin::Cap(end) => format!("{id}/{end}"),
        Origin::Kept { input, face: f } => match face(*input, *f) {
            Some(name) => name.to_owned(),
            None => format!("{id}/?"),
        },
        Origin::Blend { chamfer, edge } => {
            let kind = if *chamfer { "chamfer" } else { "fillet" };
            format!("{id}/{kind}/{}", edges.get(*edge).unwrap_or(&"?"))
        }
        // シェルの内側（外側）の壁: 元の面の名前で呼ぶ
        Origin::Wall(from) => format!("{id}/wall/{}", from.and_then(|f| face(0, f)).unwrap_or("?")),
        Origin::Imported => format!("{id}/F{}", i + 1),
        Origin::New => format!("{id}/new"),
    };
    let shape = &made.shape;
    let faces = numbered(made.history.iter().enumerate().map(name).collect(), |i| {
        shape.face_sort_key(i)
    });
    let label = labels(&faces);
    let between = shape
        .edges()
        .iter()
        .map(|e| edge_name(label[e.faces.0], label[e.faces.1]));
    let edges = numbered(between.collect(), |i| shape.edge_sort_key(i));

    // まとまって使われなくなった名前と、入力の側がもう覚えていたもの
    let absorbed = made.absorbed.iter().map(|(i, o)| (*i, o, true));
    let kept = made.history.iter().enumerate().map(|(i, o)| (i, o, false));
    let mut old: Vec<(usize, String)> = Vec::new();
    for (i, origin, gone) in kept.chain(absorbed) {
        let Origin::Kept { input, face: f } = *origin else {
            continue;
        };
        if let (true, Some(name)) = (gone, face(input, f)) {
            old.push((i, name.to_owned()));
        }
        let before = inputs.get(input).map(|t| t.old_faces.iter());
        old.extend(
            before
                .into_iter()
                .flatten()
                .filter(|(_, &g)| g == f)
                .map(|(n, _)| (i, n.clone())),
        );
    }
    let mut old_edges = Vec::new();
    if !old.is_empty() {
        let mut called: Vec<Vec<&str>> = label.iter().map(|&n| vec![n]).collect();
        old.iter().for_each(|(i, name)| called[*i].push(name));
        for (e, edge) in shape.edges().iter().enumerate() {
            let (a, b) = (&called[edge.faces.0], &called[edge.faces.1]);
            let pairs = a.iter().flat_map(|a| b.iter().map(move |b| (e, edge_name(a, b))));
            old_edges.extend(pairs.skip(1));
        }
    }
    TopoNames {
        old_faces: unambiguous(old),
        old_edges: unambiguous(old_edges),
        faces,
        edges,
    }
}

/// 2 つ以上を指す名前は除く。
fn unambiguous(names: Vec<(usize, String)>) -> Names {
    let mut count: HashMap<String, usize> = HashMap::new();
    names
        .iter()
        .for_each(|(_, n)| *count.entry(n.clone()).or_default() += 1);
    let clear = names.into_iter().filter(|(_, n)| count[n] == 1);
    clear.map(|(i, n)| (n, i)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> TopoNames {
        TopoNames {
            faces: list.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect(),
            ..TopoNames::default()
        }
    }

    #[test]
    fn numbers_are_stripped_anywhere_in_a_name() {
        assert_eq!(base_name("E[A/side/L1#2|B/start]#3"), "E[A/side/L1|B/start]");
        assert_eq!(base_name("A#x#12"), "A#x");
    }

    #[test]
    fn a_name_that_was_merged_away_still_finds_its_face() {
        let mut t = names(&["A/end", "A/side/L1"]);
        t.old_faces = [("A/side/L2".to_owned(), 1)].into_iter().collect();
        let found = t.find_face("A/side/L2").unwrap();
        assert_eq!((found.name, found.repaired), ("A/side/L1", false));
        assert!(t.find_face("A/side/L3").is_err());
    }

    #[test]
    fn a_split_face_is_found_only_when_it_is_clear() {
        let t = names(&["A/start", "A/side/L1#2"]);
        let found = t.find_face("A/side/L1").unwrap();
        assert_eq!(
            (found.index, found.name, found.repaired),
            (1, "A/side/L1#2", true)
        );
        assert!(!t.find_face("A/start").unwrap().repaired);
        let split = names(&["A/side/L1", "A/side/L1#2"]);
        let error = split.find_face("A/side/L1#3").unwrap_err();
        assert_eq!(
            error.0,
            "面 A/side/L1#3 が見つかりません（候補: A/side/L1, A/side/L1#2）"
        );
    }
}
