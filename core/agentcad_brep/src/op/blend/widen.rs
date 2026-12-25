//! 段 6: 壁を使い切る帯。
//!
//! 半径が壁の幅より大きいと、触れる線が壁を越えて、帯は先の面で切れる。帯の曲面と触れる線は、果てのない壁から決まるので、足りないのは
//! 壁の広さだけ。先の面を外へどけて壁を広げ、いつもどおり丸めてから、先の面を元へ戻す。
//!
//! ```text
//!   上の面            上の面             上の面
//!  ─────╮           ─────╮             ─────╮
//!       │ 壁    →        │帯      →         ┊帯
//!  ─────┘ 先の面         │                ───┘ 先の面は、帯で終わる
//!                   ─────┘ どけた面
//! ```
//!
//! 戻し方は 2 つ。
//!
//! | 壁 | 戻し方 |
//! |---|---|
//! | 端から端まで使い切る | 先の面を動かし、壁を無くす（[`reface`]） |
//! | 一部だけ使い切る | 元の立体（丸めた壁をよけたもの）との積。へこんだエッジでは和。つながりの変わり目は、ブーリアンが見つける |

use super::band::{Band, Wall};
use super::{within, Kind, Made};
use crate::error::{Error, Result};
use crate::math::*;
use crate::op::boolean::{boolean, Operation};
use crate::op::reface::{reface, replaced, Spent, Surfaces};
use crate::query::fold::fold;
use crate::query::locate::{Patch, Place};
use crate::topo::{Body, EdgeId, Face, FaceId};

/// 使い切られる壁と、その先の面。
#[derive(Clone, Copy)]
struct Reach {
    wall: FaceId,
    beyond: FaceId,
    /// 触れる線がいちばん遠くまで届く、先の面からの高さ（立体の外が正）
    height: f64,
}

/// 壁を広げて丸めた立体。使い切る壁が無いか、この手順で作れなければ `None`。
pub fn widened(body: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Option<Made>> {
    match attempt(body, edges, size, kind) {
        Err(Error::Unsupported(_) | Error::Invalid(_)) => Ok(None),
        made => made,
    }
}

fn attempt(body: &Body, edges: &[EdgeId], size: f64, kind: Kind) -> Result<Option<Made>> {
    let sides = body.sides();
    let bands = edges
        .iter()
        .map(|&e| Band::new(body, e, sides[e.index()], size, kind))
        .collect::<Result<Vec<_>>>()?;
    let reaches = reaches(body, edges, &bands, &sides);
    if reaches.is_empty() {
        return Ok(None);
    }
    // 触れる線より、もう少し先まで広げる
    let margin = 0.25 * size;
    let away = |f: FaceId| {
        let own = reaches.iter().filter(|r| r.beyond == f).map(|r| r.height);
        let furthest = own.fold(0.0f64, |a, b| if b.abs() > a.abs() { b } else { a });
        furthest + margin.copysign(furthest)
    };
    let is_beyond = |f: FaceId| reaches.iter().any(|r| r.beyond == f);
    let wide = shifted(body, |f| is_beyond(f).then(|| away(f)))?;
    let wide = replaced(body, &wide, &Spent::default())?;
    let picked: Option<Vec<EdgeId>> = edges.iter().map(|e| wide.edges[e.index()]).collect();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let (round, from) = within(&wide.body, &picked, size, kind)?;
    let from: Vec<Option<FaceId>> = from.iter().map(|f| f.map(|f| wide.faces[f.index()])).collect();
    let round = (round, from);
    // 先の面をどけると、隣の短い壁が隠れて無くなることがある。先の面だけを戻しても、その壁は戻らない
    let lost = missing(body, &wide.faces);
    let pulled = match lost.is_empty() {
        true => pulled_back(body, &reaches, &round),
        false => Ok(None),
    };
    let (round, left) = match pulled {
        Ok(Some(made)) => made,
        // 戻せなければ、全部を切って合わせるほうに回す
        Ok(None) | Err(Error::Unsupported(_)) => (round, reaches),
        Err(e) => return Err(e),
    };
    if left.is_empty() {
        return Ok(Some(round));
    }
    // 広げた立体が元の立体を含むなら積、含まれるなら和で戻る。混ざっていれば、どちらでもない
    let grows = bands[0].convex;
    let agrees = bands.iter().all(|b| b.convex == grows) && left.iter().all(|r| (r.height > 0.0) == grows);
    if !agrees {
        return Ok(None);
    }
    trimmed(
        body,
        edges,
        &left,
        round,
        &lost,
        if grows { margin } else { -margin },
    )
}

/// `left` に無い、立体の面。
fn missing(body: &Body, left: &[FaceId]) -> Vec<FaceId> {
    let all = (0..body.faces().len() as u32).map(FaceId);
    all.filter(|f| !left.contains(f)).collect()
}

/// 触れる線が、壁の選んでいない縁を越える所。
fn reaches(body: &Body, edges: &[EdgeId], bands: &[Band], sides: &[[FaceId; 2]]) -> Vec<Reach> {
    const LOOKS: [f64; 9] = [0.5, 0.1, 0.2, 0.3, 0.4, 0.6, 0.7, 0.8, 0.9];
    let mut out: Vec<Reach> = Vec::new();
    for (&e, band) in edges.iter().zip(bands) {
        let edge = body.edge(e);
        for (side, &wall) in sides[e.index()].iter().enumerate() {
            let patch = Patch::new(body, wall);
            let (from, to) = band.ranges[side];
            let looks = LOOKS.map(|s| {
                let foot = band.contacts[side].point(from + (to - from) * s);
                (edge.point(s), foot, patch.locate(foot) == Place::Out)
            });
            for c in body.faces()[wall.index()].loops.iter().flatten() {
                let [a, b] = sides[c.edge.index()];
                let beyond = if a == wall { b } else { a };
                if edges.contains(&c.edge) || sides[e.index()].contains(&beyond) {
                    continue;
                }
                let bend = fold(body, c.edge, [a, b]).bend;
                if bend.abs() < 1e-3 {
                    continue;
                }
                // エッジの端の脇の面は、触れる線の端を切るだけのことが多い。真ん中で越えていれば、先の面とみなす
                let is_beside = (body.edge(c.edge).ends.iter()).any(|v| edge.ends.contains(v));
                let count = if is_beside { 1 } else { LOOKS.len() };
                let over = Wall::of(body, beyond);
                let heights = looks[..count].iter().filter(|l| l.2).filter_map(|&(p, foot, _)| {
                    let (near, far) = (over.near(p).0, over.near(foot).0);
                    // 壁の中から見て、出っ張った縁の先は外、へこんだ縁の先は中
                    let crosses = near * bend < 0.0 && far * bend > 0.0 && far.abs() > TOLERANCE;
                    crosses.then_some(far)
                });
                let furthest = heights.max_by(|a, b| a.abs().total_cmp(&b.abs()));
                out.extend(furthest.map(|height| Reach { wall, beyond, height }));
            }
        }
    }
    out
}

/// 選んだ面だけを、立体の外へ `by` だけずらした曲面。
fn shifted(body: &Body, by: impl Fn(FaceId) -> Option<f64>) -> Result<Surfaces> {
    let faces = body.faces().iter().enumerate();
    let moved = faces.map(|(i, face)| match by(FaceId(i as u32)) {
        Some(by) => face.surface.shifted(if face.flipped { -by } else { by }),
        None => Ok(Some(face.surface.clone())),
    });
    moved.collect()
}

/// 広げた壁がまるごと向こうにある先の面を戻して、その壁を無くす。2 つ目の値は、まだ戻していない所。
fn pulled_back(body: &Body, reaches: &[Reach], (round, from): &Made) -> Result<Option<(Made, Vec<Reach>)>> {
    let is_past = |r: &Reach| {
        let over = Wall::of(body, r.beyond);
        let mut own = (round.faces().iter().zip(from)).filter(|(_, f)| **f == Some(r.wall));
        own.all(|(face, _)| {
            face.loops.iter().flatten().all(|c| {
                let edge = round.edge(c.edge);
                let mut at = [0.0, 0.25, 0.5, 0.75, 1.0].iter();
                at.all(|&s| over.near(edge.point(s)).0 * r.height.signum() > -JOINT)
            })
        })
    };
    let partly: Vec<FaceId> = reaches.iter().filter(|r| !is_past(r)).map(|r| r.beyond).collect();
    let (left, ready): (Vec<Reach>, Vec<Reach>) = reaches.iter().partition(|r| partly.contains(&r.beyond));
    if ready.is_empty() {
        return Ok(None);
    }
    let sides = round.sides();
    let mut spent = Spent::default();
    for (i, face) in round.faces().iter().enumerate() {
        let Some(r) = ready.iter().find(|r| from[i] == Some(r.wall)) else {
            continue;
        };
        spent.faces.push(FaceId(i as u32));
        // 残るのは、帯との縁と、先の面との縁
        for c in face.loops.iter().flatten() {
            let [a, b] = sides[c.edge.index()];
            let other = if a.index() == i { b } else { a };
            if from[other.index()].is_some_and(|f| f != r.beyond) {
                spent.edges.push(c.edge);
            }
        }
    }
    let back = |(face, own): (&Face, &Option<FaceId>)| {
        let moved = own.filter(|f| ready.iter().any(|r| r.beyond == *f));
        let surface = moved.map_or(&face.surface, |f| &body.faces()[f.index()].surface);
        Some(surface.clone())
    };
    let surfaces: Surfaces = round.faces().iter().zip(from).map(back).collect();
    let made = replaced(round, &surfaces, &spent)?;
    let from = made.faces.iter().map(|f| from[f.index()]).collect();
    Ok(Some(((made.body, from), left)))
}

/// 元の立体の、先の面の所で切る（`by` が負なら、足す）。元の立体の丸めた壁は、`by` だけよけておく。帯が元の壁に線に沿って接し、
/// ブーリアンのいちばん苦手な形になるため。
///
/// 元の面は、どれも、広げた立体かよけた立体のどちらかが持っていないといけない。よけた壁は広げた立体が、ほかの面はよけた立体が受け持つ。
/// `lost` は、広げた立体が失った面。
fn trimmed(
    body: &Body,
    edges: &[EdgeId],
    reaches: &[Reach],
    (round, from): Made,
    lost: &[FaceId],
    by: f64,
) -> Result<Option<Made>> {
    let sides = body.sides();
    let bend = |e: usize| fold(body, EdgeId(e as u32), sides[e]).bend;
    let mut aside: Vec<FaceId> = edges.iter().flat_map(|e| sides[e.index()]).collect();
    // なめらかに続く面は、いっしょによける
    loop {
        let grown = (0..sides.len()).find_map(|e| {
            let [a, b] = sides[e];
            let (has_a, has_b) = (aside.contains(&a), aside.contains(&b));
            (has_a != has_b && bend(e).abs() < 1e-3).then_some(if has_a { b } else { a })
        });
        match grown {
            Some(f) => aside.push(f),
            None => break,
        }
    }
    let is_beyond = |f: FaceId| reaches.iter().any(|r| r.beyond == f);
    // よけた壁と先の面の折れ方が広げる向きと逆なら、よけた分が先の面の向こうへはみ出す
    let leaks = |e: usize| {
        let [a, b] = sides[e];
        let meets = (aside.contains(&a) && is_beyond(b)) || (aside.contains(&b) && is_beyond(a));
        meets && bend(e) * by < 0.0
    };
    if aside.iter().any(|&f| is_beyond(f)) || (0..sides.len()).any(leaks) {
        return Ok(None);
    }
    let (frame, own) = reface(body, &shifted(body, |f| aside.contains(&f).then_some(by))?)?;
    if lost.iter().any(|f| aside.contains(f)) || missing(body, &own).iter().any(|f| !aside.contains(f)) {
        return Ok(None);
    }
    let operation = if by > 0.0 {
        Operation::Common
    } else {
        Operation::Union
    };
    let (made, sources) = boolean(operation, &[&round, &frame])?;
    let count = round.faces().len();
    let mut origins = Vec::with_capacity(sources.len());
    for source in &sources {
        let (ours, theirs): (Vec<usize>, Vec<usize>) =
            source.iter().map(|&s| s as usize).partition(|&s| s < count);
        origins.push(match (&ours[..], &theirs[..]) {
            ([first, ..], _) => from[*first],
            ([], [first, ..]) => {
                let f = own[first - count];
                // よけた壁が表に出てくるなら、切る所を間違えている
                if aside.contains(&f) {
                    return Ok(None);
                }
                Some(f)
            }
            _ => None,
        });
    }
    Ok(Some((made, origins)))
}
