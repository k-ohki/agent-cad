//! 永続名の番号付け（規則は `agentcad_app` の `naming.rs` の説明を参照）。

use std::collections::{HashMap, HashSet};

/// 同じ名前をまとめて "#2", "#3"… を付け、(名前, 元の番号) を返す。
/// 順序は keys（形状から決まる値）の順。同じ名前の中に key の無いものがあれば、渡された順。
pub fn number_names(names: &[String], keys: &[Option<Vec<i64>>]) -> Vec<(String, usize)> {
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
