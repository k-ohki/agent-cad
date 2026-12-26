//! ブーリアン: 2 つの立体の和・差・積。
//!
//! 盤（[`board::Board`]）を、段が順に書き進める。1 段 = 1 ファイルで、[`pair`] は順番を並べるだけ。
//!
//! | 段 | ファイル | すること |
//! |---|---|---|
//! | 1 | [`rims`] | 立体のエッジを、相手とぶつかる点で分ける |
//! | 2 | [`cuts`] | 面と面の交わりの線を、両方の面に刻む |
//! | 3 | [`cells`] | 縁と刻みで、面をセルに分ける |
//! | 4 | [`choose`] | セルが相手の中か外かを調べ、演算の表で残すものを選ぶ |
//! | 5 | [`sew`] | 残ったセルを縫い合わせて立体にする |
//!
//! 触れ合う固まりの集まり（[`crate::topo::Body::gathered`]）は、[`touching`] が固まりごとに分けてから渡す。
//!
//! 座標から「同じ点か」「同じ線か」を決めるのは、点と線を盤に置くとき（[`board::Lines`]）の 1 回だけ。
//! そのあとの段は番号で比べるので、答えが食い違わない。

mod board;
mod cells;
mod choose;
mod cuts;
mod rims;
mod sew;
mod touching;

use board::SheetId;

use crate::error::{Error, Result};
use crate::topo::Body;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Union,
    /// 先頭から、残りを引く
    Cut,
    Common,
}

/// 面ごとの由来: 元の面の通し番号（1 つ目の立体の面、2 つ目の立体の面…の順に数える）。まとまった面では複数で、小さい順。
pub type Sources = Vec<Vec<u32>>;

/// 先頭の立体と、残りを全部合わせた立体との演算。
pub fn boolean(operation: Operation, bodies: &[&Body]) -> Result<(Body, Sources)> {
    let mut first = 0;
    let mut parts = bodies.iter().map(|&b| {
        let count = b.faces().len() as u32;
        let own = (first..first + count).map(|f| vec![f]).collect();
        first += count;
        (b.clone(), own)
    });
    let head = parts.next().ok_or(Error::Invalid("立体がありません"))?;
    // 2 つずつ合わせていく。1 つずつ足すより、大きな立体を扱う回数が少ない
    let mut rest: Vec<(Body, Sources)> = parts.collect();
    while rest.len() > 1 {
        let couple = |c: &[(Body, Sources)]| match c {
            [a, b] => joined(Operation::Union, a, b),
            _ => Ok(c[0].clone()),
        };
        rest = rest.chunks(2).map(couple).collect::<Result<_>>()?;
    }
    match rest.first() {
        Some(tool) => joined(operation, &head, tool),
        None => Ok(head),
    }
}

/// 2 つの立体の演算。由来は、それぞれの立体の由来に置き換える。
fn joined(operation: Operation, a: &(Body, Sources), b: &(Body, Sources)) -> Result<(Body, Sources)> {
    let (body, sources) = pair(operation, &a.0, &b.0)?;
    let traced = |from: Vec<SheetId>| {
        let mut all: Vec<u32> = from
            .into_iter()
            .flat_map(|(solid, face)| [&a.1, &b.1][solid][face].iter().copied())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    Ok((body, sources.into_iter().map(traced).collect()))
}

/// 2 つ目の値は、面ごとの由来。
fn pair(operation: Operation, a: &Body, b: &Body) -> Result<(Body, Vec<Vec<SheetId>>)> {
    if let Some(made) = touching::by_lump(operation, a, b)? {
        return Ok(made);
    }
    let (board, cells) = laid(a, b)?;
    let kept = choose::keep(&board, operation, cells)?;
    sew::sew(board, kept)
}

/// 盤に載せて、セルに分ける所まで（段 1〜3）。
fn laid<'a>(a: &'a Body, b: &'a Body) -> Result<(board::Board<'a>, Vec<board::Cell>)> {
    let mut board = board::Board::new([a, b]);
    rims::split(&mut board, [a, b]);
    cuts::mark(&mut board)?;
    let cells = cells::cut(&board)?;
    Ok((board, cells))
}
