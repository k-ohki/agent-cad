//! 切断リスト: 同じ断面・同じ長さ・同じ切り口の材をまとめる。

use crate::layout::Member;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// 断面の名前（[`crate::layout::Bar::key`]）
    pub key: String,
    /// いちばん長い所（mm）。0.01 まで丸めた値で、同じ長さかを決める。
    pub length: f64,
    /// 両端の切り口の、直角からの傾き（度。0.1 まで。大きいほうが先）
    pub slants: [f64; 2],
    /// 材の ID
    pub members: Vec<String>,
}

/// 断面は材に出てくる順、長さは長い順。
pub fn cut_list(members: &[Member]) -> Vec<Row> {
    let mut keys: Vec<&str> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    for m in members {
        let key = m.bar.key.as_str();
        if !keys.contains(&key) {
            keys.push(key);
        }
        let length = (m.length() * 100.0).round() / 100.0;
        let mut slants = m.slants().map(|v| (v * 10.0).round() / 10.0);
        slants.sort_by(|a, b| b.total_cmp(a));
        let row = Row {
            key: key.into(),
            length,
            slants,
            members: vec![],
        };
        let is_same = |r: &Row| (&r.key, r.length, r.slants) == (&row.key, length, slants);
        let at = rows.iter().position(is_same).unwrap_or_else(|| {
            rows.push(row);
            rows.len() - 1
        });
        rows[at].members.push(m.id.clone());
    }
    let order = |r: &Row| keys.iter().position(|k| *k == r.key);
    rows.sort_by(|a, b| order(a).cmp(&order(b)).then(b.length.total_cmp(&a.length)));
    rows
}
