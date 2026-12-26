//! 以前の名前の付け方: 同じ由来のものに、位置の順の番号（`#2`, `#3`…）を付ける。
//!
//! 寸法を変えると番号が入れ替わり、参照が黙って別の面へ移るので、条件で見分ける方式に替えた（D154）。
//! ここは、番号の名前で参照を覚えている古い CAD データ（書式の版が 1）を開くときに、今の名前へ読み替えるためだけにある。

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::edge_name;
use crate::kernel::{Made, Origin};

type Table = IndexMap<String, usize>;

/// 面・エッジの名前 → 番号。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    faces: Table,
    edges: Table,
    /// まとまって使われなくなった名前
    old_faces: Table,
    old_edges: Table,
}

/// 名前から `#2` などの番号を除く。
fn without_numbers(name: &str) -> String {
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

/// 同じ名前 → まとまった名前 → 番号を除けば 1 つだけに決まる名前、の順に探す。
fn find(table: &Table, old: &Table, name: &str) -> Option<usize> {
    if let Some(&index) = table.get(name).or_else(|| old.get(name)) {
        return Some(index);
    }
    let base = without_numbers(name);
    let mut same = table.iter().filter(|(n, _)| without_numbers(n) == base);
    match (same.next(), same.next()) {
        (Some((_, &index)), None) => Some(index),
        _ => None,
    }
}

impl Names {
    pub fn face(&self, name: &str) -> Option<usize> {
        find(&self.faces, &self.old_faces, name)
    }

    pub fn edge(&self, name: &str) -> Option<usize> {
        find(&self.edges, &self.old_edges, name)
    }
}

fn labels(table: &Table) -> Vec<&str> {
    let mut out = vec![""; table.values().max().map_or(0, |m| m + 1)];
    table.iter().for_each(|(n, &i)| out[i] = n);
    out
}

/// 同じ名前をまとめて "#2", "#3"… を付け、(名前, 元の番号) を返す。
/// 順序は keys（形状から決まる値）の順。同じ名前の中に key の無いものがあれば、渡された順。
fn number_names(names: &[String], keys: &[Option<Vec<i64>>]) -> Vec<(String, usize)> {
    let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut place: HashMap<&str, usize> = HashMap::with_capacity(names.len());
    for (i, name) in names.iter().enumerate() {
        let g = *place.entry(name).or_insert_with(|| {
            groups.push((name, Vec::new()));
            groups.len() - 1
        });
        groups[g].1.push(i);
    }
    let mut out = Vec::with_capacity(names.len());
    let mut numbered: HashSet<String> = HashSet::new();
    for (name, mut members) in groups {
        if members.len() > 1 && members.iter().all(|&i| keys[i].is_some()) {
            members.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
        }
        out.push((name.to_owned(), members[0]));
        let mut n = 2;
        for &i in &members[1..] {
            // 元の名前が既に "#n" 付きのこともある（2 つのループの "start" と "start#2" の片方が分かれたときなど）。
            // 使われている名前は飛ばす（上書きすると、面が名前の表から消える）
            let mut label = format!("{name}#{n}");
            while place.contains_key(label.as_str()) || numbered.contains(&label) {
                n += 1;
                label = format!("{name}#{n}");
            }
            numbered.insert(label.clone());
            out.push((label, i));
            n += 1;
        }
    }
    out
}

/// 同じ名前をまとめ、形から決まる順に `#n` を振る。`names` は番号の順。
fn numbered(names: Vec<String>, key: impl Fn(usize) -> Vec<i64>) -> Table {
    let mut count: HashMap<&str, usize> = HashMap::new();
    names.iter().for_each(|n| *count.entry(n).or_default() += 1);
    let keys: Vec<Option<Vec<i64>>> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (count[n.as_str()] > 1).then(|| key(i)))
        .collect();
    number_names(&names, &keys).into_iter().collect()
}

/// [`super::name_result`] の、番号の名前の分。
pub fn name_result(id: &str, made: &Made, inputs: &[&Names]) -> Names {
    let faces: Vec<Vec<&str>> = inputs.iter().map(|t| labels(&t.faces)).collect();
    let edges = inputs.first().map(|t| labels(&t.edges)).unwrap_or_default();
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
    Names {
        old_faces: unambiguous(old),
        old_edges: unambiguous(old_edges),
        faces,
        edges,
    }
}

/// 2 つ以上を指す名前は除く。
fn unambiguous(names: Vec<(usize, String)>) -> Table {
    let mut count: HashMap<String, usize> = HashMap::new();
    names
        .iter()
        .for_each(|(_, n)| *count.entry(n.clone()).or_default() += 1);
    let clear = names.into_iter().filter(|(_, n)| count[n] == 1);
    clear.map(|(i, n)| (n, i)).collect()
}
