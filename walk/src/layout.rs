//! 家具の配置のファイル（`.layout`。D166）: 書き出した exe で保存し、AgentCAD で元のアセンブリに読み込む。
//!
//! 中身は JSON で、部品の名前と姿勢だけ（形も、PC の中の場所も入れない）。長さは mm、座標はアセンブリのもの。

use std::collections::BTreeMap;
use std::path::Path;

use agentcad_app::api::dialogs;
use agentcad_app::api::Imported;
use agentcad_app::error::{Error, Result};
use agentcad_app::geom::{distance, P3};
use agentcad_app::history::Undoable;
use agentcad_app::quat::{normalized, Quat};
use agentcad_app::usd::write_file;
use agentcad_app::workspace::Workspace;
use serde::{Deserialize, Serialize};

pub const EXTENSION: &str = "layout";
const FORMAT: &str = "agentcad.layout/1";
/// 姿勢が同じとみなす差（mm と、四元数の成分）。
const SAME: f64 = 1e-6;

#[derive(Debug, Serialize, Deserialize)]
pub struct Layout {
    format: String,
    /// 書き出したアセンブリの名前
    title: String,
    parts: Vec<Placed>,
    /// 片付けた部品
    removed: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Placed {
    name: String,
    /// 0 = 元からある部品、1 から = その複製の番号（合致でつながった部品は、いっしょに複製されて同じ番号になる）
    copy: usize,
    position: P3,
    rotation: Quat,
}

/// 配置を確かめて読む。
fn read(text: &[u8]) -> Result<Layout> {
    let layout: Layout = serde_json::from_slice(text)
        .map_err(|_| Error::new("ウォークスルーの配置のファイルではありません"))?;
    if layout.format != FORMAT {
        let format = &layout.format;
        return Err(Error(format!(
            "知らない形式の配置です（{format}）。新しい AgentCAD で開いてください"
        )));
    }
    let good = |p: &Placed| {
        let numbers = p.position.iter().chain(&p.rotation);
        numbers.copied().all(f64::is_finite) && p.rotation.iter().any(|v| v.abs() > SAME)
    };
    match layout.parts.iter().all(good) {
        true => Ok(layout),
        false => Err(Error::new("配置のファイルが壊れています")),
    }
}

/// 画面から届いた配置を保存する。場所は聞く（聞けない環境では `folder` に置く）。取り消しは `None`。
pub fn save(text: &[u8], name: &str, folder: &Path) -> Result<Option<String>> {
    let layout = read(text)?;
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = format!("{name}.{EXTENSION}");
    let path = match dialogs::pick("save", "", &name, EXTENSION)? {
        Ok(path) => path,
        Err(_) => Some(folder.join(name).to_string_lossy().into_owned()),
    };
    if let Some(path) = &path {
        let json = serde_json::to_vec_pretty(&layout);
        write_file(path, json.map_err(|e| Error(e.to_string()))?)?;
    }
    Ok(path)
}

/// 配置をアセンブリに当てはめる。元に戻す 1 回分。
///
/// 部品は名前で探す。無くなった部品と、今は固定されている部品はとばして知らせる。1 つも見つからなければ断る。
pub fn import(ws: &mut Workspace, doc: &str, path: &str) -> Result<Imported> {
    let text = std::fs::read(path).map_err(|e| Error(format!("{path} を読めません: {e}")))?;
    let layout = read(&text)?;
    let title = ws.entry(doc)?.name.clone();
    let a = ws.assembly(doc)?;
    let names = layout.parts.iter().map(|p| &p.name).chain(&layout.removed);
    let (mut lost, mut stuck): (Vec<&str>, Vec<&str>) = Default::default();
    let mut found = false;
    for name in names {
        if a.component(name).is_err() {
            lost.push(name);
            continue;
        }
        found = true;
        let together = a.connected(name)?;
        if together.iter().any(|id| a.definition.components[id].fixed) {
            stuck.push(name);
        }
    }
    if !found {
        let from = &layout.title;
        return Err(Error(format!(
            "「{title}」には、この配置の部品が 1 つもありません（「{from}」から書き出した配置です）"
        )));
    }
    let usable = |name: &str| !lost.contains(&name) && !stuck.contains(&name);
    let near = |p: P3, q: Quat, to: &Placed| {
        let (q, r) = (normalized(q), normalized(to.rotation));
        // 四元数は、符号を変えても同じ向き
        let turned = |s: f64| q.iter().zip(&r).all(|(a, b)| (a - s * b).abs() < SAME);
        distance(p, to.position) < SAME && (turned(1.0) || turned(-1.0))
    };

    let (mut moved, mut added, mut removed) = (0, 0, 0);
    let before = a.snapshot();
    let mut copies: BTreeMap<(usize, &str), String> = BTreeMap::new();
    for part in layout.parts.iter().filter(|p| usable(&p.name)) {
        let c = a.component(&part.name)?.clone();
        if part.copy == 0 {
            if !near(c.position, c.rotation, part) {
                let c = a.component_mut(&part.name)?;
                (c.position, c.rotation) = (part.position, normalized(part.rotation));
                moved += 1;
            }
            continue;
        }
        // 同じ配置をもう一度読み込んでも、複製が重ならないように
        let mut others = a.definition.components.values();
        if others.any(|o| o.source == c.source && near(o.position, o.rotation, part)) {
            continue;
        }
        let base = part
            .name
            .rsplit_once('<')
            .map_or(part.name.as_str(), |(base, _)| base);
        let id = a.free_id(base);
        a.add(
            &id,
            &c.source,
            part.position,
            normalized(part.rotation),
            Some(false),
        );
        copies.insert((part.copy, &part.name), id);
        added += 1;
    }
    // いっしょに複製した部品どうしは、元と同じ合致でつなぐ
    let mates: Vec<_> = a.definition.mates.values().cloned().collect();
    let numbers: std::collections::BTreeSet<usize> = copies.keys().map(|k| k.0).collect();
    for number in numbers {
        for mate in &mates {
            let ids = mate.refs.each_ref().map(|r| copies.get(&(number, r.0.as_str())));
            if let [Some(one), Some(other)] = ids {
                let mut mate = mate.clone();
                mate.refs[0].0.clone_from(one);
                mate.refs[1].0.clone_from(other);
                a.insert_mate(mate);
            }
        }
    }
    for name in layout.removed.iter().filter(|n| usable(n)) {
        a.delete(name);
        removed += 1;
    }
    if moved + added + removed > 0 {
        a.commit("ウォークスルーの配置を読み込む", before);
    }

    let mut notes = Vec::new();
    if !lost.is_empty() {
        lost.dedup();
        notes.push(format!("今のアセンブリに無い部品: {}", lost.join("、")));
    }
    if !stuck.is_empty() {
        stuck.dedup();
        notes.push(format!(
            "固定されているので、そのままにした部品: {}",
            stuck.join("、")
        ));
    }
    let summary = match (moved, added, removed) {
        (0, 0, 0) => "今の配置と同じです".into(),
        _ => format!("動かした部品 {moved}・複製 {added}・片付けた部品 {removed}"),
    };
    Ok(Imported { summary, notes })
}
