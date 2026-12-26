//! 触れ合う固まりを集めた立体（[`Body::gathered`]。フレームの材など）との演算。
//!
//! 盤は、触れた所で 2 枚重なった面を扱えない。固まりは互いに食い込んでいないので、1 つずつ演算して集め直せば、
//! 答えは正しい。和では、道具の食い込んだ固まりだけが道具と 1 つになり、触れただけの固まりは別々のまま残る。

use super::board::SheetId;
use super::choose::is_back_to_back;
use super::sew::NOTHING;
use super::{laid, pair, Operation};
use crate::error::{Error, Result};
use crate::geom::{Plane, Surface};
use crate::math::*;
use crate::topo::{Body, Face, FaceId};

type Made = (Body, Vec<Vec<SheetId>>);

fn around(points: impl IntoIterator<Item = P3>) -> Bounds {
    let mut out = Bounds::EMPTY;
    points.into_iter().for_each(|p| out.include(p));
    out
}

struct Lump {
    body: Body,
    /// 面ごとの、元の番号
    from: Vec<FaceId>,
    bounds: Bounds,
    /// 平らな面の法線と、縁を囲む箱
    flats: Vec<(P3, Bounds)>,
}

impl Lump {
    fn of((body, from): (Body, Vec<FaceId>)) -> Lump {
        let flat = |face: &Face| {
            let Surface::Plane(Plane(frame)) = &face.surface else {
                return None;
            };
            let normal = scale(frame.z, if face.flipped { -1.0 } else { 1.0 });
            let ends = face
                .loops
                .iter()
                .flatten()
                .flat_map(|&c| [0.0, 0.5].map(|s| body.run(c).point(s)));
            Some((normal, around(ends)))
        };
        Lump {
            bounds: around(body.outline()),
            flats: body.faces().iter().filter_map(flat).collect(),
            body,
            from,
        }
    }

    /// 平らな面どうしが、向かい合わせに重なっているか。角や縁だけで接するものは、ふつうの演算で扱えるので含めない。
    fn touches(&self, other: &Lump) -> bool {
        // 箱で候補を絞り、盤に載せて確かめる。盤に載らない組は、ふつうの演算に任せる（誤った形なら、その検査で断られる）
        self.may_touch(other)
            && laid(&self.body, &other.body)
                .and_then(|(board, cells)| is_back_to_back(&board, &cells))
                .unwrap_or(false)
    }

    /// 向かい合う平らな面が、縁を囲む箱で見て、重なっているかもしれないか。
    fn may_touch(&self, other: &Lump) -> bool {
        let meets = |(n, on): &(P3, Bounds)| {
            let faces = |(m, at): &(P3, Bounds)| {
                dot(*n, *m) < PARALLEL - 1.0 && dot(sub(on.lo, at.lo), *n).abs() < JOINT && on.touches(at)
            };
            other.flats.iter().any(faces)
        };
        self.bounds.touches(&other.bounds) && self.flats.iter().any(meets)
    }
}

/// 触れ合っている固まり。どれも離れていれば `None`（ふつうの演算でよい）。
fn lumps(body: &Body) -> Result<Option<Vec<Lump>>> {
    if body.shells().len() < 2 {
        return Ok(None);
    }
    let parts: Vec<Lump> = body.lumps()?.into_iter().map(Lump::of).collect();
    let mut pairs = (0..parts.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
    let touching = pairs.any(|(i, j)| parts[i].touches(&parts[j]));
    Ok(touching.then_some(parts))
}

/// 何も残らなければ `None`。
fn some(made: Result<Made>) -> Result<Option<Made>> {
    match made {
        Err(e) if e == NOTHING => Ok(None),
        made => made.map(Some),
    }
}

/// `a` が触れ合う固まりの集まりなら、固まりごとの演算の結果。
pub fn by_lump(operation: Operation, a: &Body, b: &Body) -> Result<Option<Made>> {
    let Some(lumps) = lumps(a)? else {
        return Ok(None);
    };
    let tool = around(b.outline());
    let own = |from: &[FaceId]| -> Vec<Vec<SheetId>> { from.iter().map(|f| vec![(0, f.index())]).collect() };
    let traced = |(body, sources): Made, from: &[FaceId]| -> Made {
        let whole = |(solid, face): SheetId| match solid {
            0 => (0, from[face].index()),
            _ => (solid, face),
        };
        let sources = sources.into_iter().map(|s| s.into_iter().map(whole).collect());
        (body, sources.collect())
    };
    let mut parts: Vec<Made> = Vec::new();
    let mut joined = false;
    for Lump {
        body: lump,
        from,
        bounds,
        ..
    } in lumps
    {
        let near = bounds.touches(&tool);
        match operation {
            Operation::Cut | Operation::Common if near => {
                parts.extend(some(pair(operation, &lump, b))?.map(|made| traced(made, &from)));
            }
            Operation::Common => {}
            Operation::Union if near && some(pair(Operation::Common, &lump, b))?.is_some() => {
                if std::mem::replace(&mut joined, true) {
                    return Err(Error::Unsupported("触れ合う固まりの、2 つ以上に食い込む追加"));
                }
                parts.push(traced(pair(operation, &lump, b)?, &from));
            }
            _ => parts.push((lump, own(&from))),
        }
    }
    if operation == Operation::Union && !joined {
        parts.push((b.clone(), (0..b.faces().len()).map(|f| vec![(1, f)]).collect()));
    }
    if parts.is_empty() {
        return Err(NOTHING);
    }
    let body = Body::gathered(parts.iter().map(|(body, _)| body));
    Ok(Some((
        body,
        parts.into_iter().flat_map(|(_, from)| from).collect(),
    )))
}
