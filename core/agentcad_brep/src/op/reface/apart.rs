//! ぶつかる形のための回り道: 穴・ボスを切り離して、別々に動かしてから合わせ直す。
//!
//! 穴の壁が外の壁に食い込むほど動くと、面のつながりが変わり、縁を求め直すだけでは作れない。穴やボスは、元の面の内側の輪だけで
//! 残りとつながっている。そこで切り離して輪にふたをすれば、どれも 1 つの立体になる。
//!
//! ```text
//!  ┌──╥──╥─────┐      ┌───────────┐     ╥──╥
//!  │  ║穴║     │  →   │           │  −  ║  ║      ふたの曲面は、元の面と同じ
//!  └──╨──╨─────┘      └───────────┘     ╨──╨
//! ```
//!
//! 部品の中のつながりは変わらないので、部品ごとの差し替えは、いつもの手順で済む。変わったつながりは、ブーリアンが見つける。

use super::clash::HIT;
use super::{replaced, Surfaces};
use crate::error::{Error, Result};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::query::locate::enclosed;
use crate::topo::{Body, Face, FaceId};

/// 切り離した立体。
struct Part {
    body: Body,
    /// 面ごとの、元の面
    faces: Vec<FaceId>,
    /// 面ごとに、切り口のふたか
    lids: Vec<bool>,
    /// 材料か（でなければ、引く形）
    adds: bool,
    /// 切り離す前に付いていた部品と、その先の部品
    above: Vec<usize>,
}

/// 立体と、面ごとの元の面。
type Made = (Body, Vec<FaceId>);

/// 部品ごとに曲面を取り替えて、合わせ直す。切り離す所が無ければ `None`。
pub fn reface(body: &Body, surfaces: &Surfaces) -> Result<Option<Made>> {
    let Some(parts) = split(body)? else {
        return Ok(None);
    };
    let mut moved: Vec<Option<Made>> = Vec::with_capacity(parts.len());
    for part in &parts {
        let own: Surfaces = part.faces.iter().map(|f| surfaces[f.index()].clone()).collect();
        // まるごと縮んだ部品は、ふさがった穴
        let is_left = own
            .iter()
            .zip(&part.lids)
            .any(|(s, &is_lid)| s.is_some() && !is_lid);
        moved.push(match is_left {
            true => {
                let (body, from) = replaced(&part.body, &own)?;
                Some((body, from.iter().map(|f| part.faces[f.index()]).collect()))
            }
            false => None,
        });
    }
    // 関わりの無いボスと穴が重なっていれば、穴が勝つ（ボスの中へ、下から開けた穴など）。動かして初めて重なるなら、決められない
    for i in (0..parts.len()).filter(|&i| parts[i].adds) {
        for j in (0..parts.len()).filter(|&j| !parts[j].adds) {
            let (Some(boss), Some(hole)) = (&moved[i], &moved[j]) else {
                continue;
            };
            let is_kin = parts[i].above.contains(&j) || parts[j].above.contains(&i);
            if is_kin || !overlaps(&boss.0, &hole.0)? {
                continue;
            }
            if !overlaps(&parts[i].body, &parts[j].body)? {
                return Err(HIT);
            }
            moved[i] = Some(combined(Operation::Cut, boss, hole)?);
        }
    }
    // 付いていた側から順に。同じ深さでは、足してから引く
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|&i| (parts[i].above.len(), !parts[i].adds));
    let mut made: Option<Made> = None;
    for i in order {
        let Some(part) = moved[i].take() else { continue };
        made = Some(match (made, parts[i].adds) {
            (None, true) => part,
            (None, false) => return Err(HIT),
            (Some(whole), true) => combined(Operation::Union, &whole, &part)?,
            (Some(whole), false) => combined(Operation::Cut, &whole, &part)?,
        });
    }
    made.map(Some).ok_or(HIT)
}

fn combined(operation: Operation, a: &Made, b: &Made) -> Result<Made> {
    let (body, sources) = match boolean(operation, &[&a.0, &b.0]) {
        // 引いたら何も残らない
        Err(Error::Invalid(_)) => return Err(HIT),
        made => made?,
    };
    let from = |s: &Vec<u32>| {
        let i = s[0] as usize;
        a.1.get(i).copied().unwrap_or_else(|| b.1[i - a.1.len()])
    };
    let faces = sources.iter().map(from).collect();
    Ok((body, faces))
}

fn overlaps(a: &Body, b: &Body) -> Result<bool> {
    let whole = |body: &Body| {
        let mut out = Bounds::EMPTY;
        body.outline().into_iter().for_each(|p| out.include(p));
        out
    };
    if !whole(a).touches(&whole(b)) {
        return Ok(false);
    }
    match boolean(Operation::Common, &[a, b]) {
        Ok(_) => Ok(true),
        Err(Error::Invalid(_)) => Ok(false),
        Err(e) => Err(e),
    }
}

/// 面の内側の輪で切り離す。
fn split(body: &Body) -> Result<Option<Vec<Part>>> {
    // 節 = 面。内側の輪は、面から離して別の節にする
    let mut nodes: Vec<(FaceId, Vec<usize>, bool)> = Vec::new();
    for (i, face) in body.faces().iter().enumerate() {
        let id = FaceId(i as u32);
        let is_hole = |l: &usize| enclosed(body, id, &face.loops[*l]).is_some_and(|area| area < 0.0);
        let (holes, rest): (Vec<usize>, Vec<usize>) = (0..face.loops.len()).partition(is_hole);
        nodes.push((id, rest, false));
        nodes.extend(holes.into_iter().map(|l| (id, vec![l], true)));
    }
    let mut users = vec![Vec::new(); body.edges().len()];
    for (n, (id, loops, _)) in nodes.iter().enumerate() {
        for c in loops.iter().flat_map(|&l| &body.faces()[id.index()].loops[l]) {
            users[c.edge.index()].push(n);
        }
    }
    let group = grouped(nodes.len(), &users);
    let count = group.iter().max().map_or(0, |g| g + 1);
    if count == 1 {
        return Ok(None);
    }
    let mut parts = Vec::with_capacity(count);
    // 節の属する部品と、その面の外側の輪の属する部品
    let home = |id: FaceId| nodes.iter().position(|n| n.0 == id && !n.2).map(|n| group[n]);
    let mut above = vec![Vec::new(); count];
    for (g, hosts) in above.iter_mut().enumerate() {
        let (mut faces, mut from, mut lids): (Vec<Face>, Vec<FaceId>, Vec<bool>) = Default::default();
        for (n, (id, loops, is_hole)) in nodes.iter().enumerate().filter(|(n, _)| group[*n] == g) {
            let old = &body.faces()[id.index()];
            let own = || loops.iter().map(|&l| old.loops[l].clone());
            let host = home(*id);
            // 同じ部品の中の内側の輪は、面に戻す
            if *is_hole && host == Some(g) {
                let at = from.iter().position(|f| f == id);
                let at = at.ok_or(Error::Broken(format!("節 {n} の面がありません")))?;
                faces[at].loops.extend(own());
                continue;
            }
            if let (true, Some(host)) = (*is_hole, host) {
                hosts.push(host);
            }
            faces.push(Face {
                surface: old.surface.clone(),
                flipped: old.flipped != *is_hole,
                loops: own().collect(),
            });
            from.push(*id);
            lids.push(*is_hole);
        }
        let (part, is_inverted) = body.draft_of(faces).righted()?;
        parts.push(Part {
            body: part,
            faces: from,
            lids,
            adds: !is_inverted,
            above: vec![],
        });
    }
    for (g, (part, direct)) in parts.iter_mut().zip(&above).enumerate() {
        let (mut all, mut next) = (Vec::new(), direct.clone());
        while let Some(h) = next.pop() {
            if h == g {
                return Err(HIT); // 互いに付け合っている
            }
            if !all.contains(&h) {
                all.push(h);
                next.extend(&above[h]);
            }
        }
        part.above = all;
    }
    Ok(Some(parts))
}

/// 線でつながった節に、同じ番号を付ける。
fn grouped(count: usize, users: &[Vec<usize>]) -> Vec<usize> {
    let mut root: Vec<usize> = (0..count).collect();
    for ends in users.iter().filter(|u| u.len() == 2) {
        let (a, b) = (root[ends[0]], root[ends[1]]);
        root.iter_mut().filter(|r| **r == b).for_each(|r| *r = a);
    }
    let mut names: Vec<usize> = root.clone();
    names.sort_unstable();
    names.dedup();
    root.iter().map(|r| names.partition_point(|n| n < r)).collect()
}
