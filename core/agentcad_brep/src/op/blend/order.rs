//! 段 0: 丸める順番。
//!
//! 出っ張ったエッジとへこんだエッジが 3 本集まる角では、1 つの球で 3 面を受けられない。符号の違う 1 本を先に丸めると、
//! 残りの 2 本はその丸みの端の弧を挟んで、なめらかな 1 本の列になる。あとは、ふつうの列として丸めればよい。
//!
//! ```text
//!    ┌─────          ┌─────
//!    │ 上の面   →    │ 上の面      角の縦のエッジ（へこみ）を先に丸めると、
//! ───┘            ───╯            上の縁（出っ張り）は 直線・弧・直線 の列になる
//! ```

use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::query::fold::{fold, is_smooth};
use crate::topo::{Body, EdgeId, FaceId};

/// 先に丸める順に分けた組。順番が要らないエッジは、最後の組にまとめる。
pub fn passes(body: &Body, picked: &[EdgeId]) -> Result<Vec<Vec<EdgeId>>> {
    let sides = body.sides();
    let mut at: HashMap<_, Vec<EdgeId>> = HashMap::new();
    for &e in picked {
        for v in body.edge(e).ends {
            at.entry(v).or_default().push(e);
        }
    }
    // (先に丸めるもの, その後のもの)
    let mut rules: Vec<(EdgeId, EdgeId)> = Vec::new();
    for around in at.values().filter(|a| a.len() == 3) {
        let is_convex = |e: EdgeId| fold(body, e, sides[e.index()]).bend > 0.0;
        let (out, into): (Vec<EdgeId>, Vec<EdgeId>) = around.iter().partition(|&&e| is_convex(e));
        let (odd, rest) = if out.len() == 1 { (out, into) } else { (into, out) };
        if let [odd] = odd[..] {
            rules.extend(rest.into_iter().map(|e| (odd, e)));
        }
    }
    // 後ろに続くエッジの列の長さ。長いものほど先に丸める
    let mut depth: HashMap<EdgeId, usize> = picked.iter().map(|&e| (e, 0)).collect();
    loop {
        let late = rules.iter().find(|(a, b)| depth[a] <= depth[b]);
        let Some((a, b)) = late else { break };
        let deeper = depth[b] + 1;
        if deeper > picked.len() {
            return Err(Error::Unsupported("丸める順番が決まらない角の並び"));
        }
        depth.insert(*a, deeper);
    }
    let last = depth.values().copied().max().unwrap_or(0);
    let pass = |d: usize| picked.iter().copied().filter(|e| depth[e] == d).collect();
    Ok((0..=last).rev().map(pass).collect())
}

/// 前の組を丸めた立体の中で、残りの組のエッジにあたるもの。間にできた弧は、つなぐエッジと同じ組に入れる。
pub fn carried(
    old: &Body,
    new: &Body,
    origins: &[Option<FaceId>],
    left: &[Vec<EdgeId>],
) -> Result<Vec<Vec<EdgeId>>> {
    let (before, after) = (old.sides(), new.sides());
    let from = |e: usize| after[e].map(|f| origins[f.index()]);
    let is_part = |n: usize, e: EdgeId| {
        let [a, b] = before[e.index()].map(Some);
        let same = from(n) == [a, b] || from(n) == [b, a];
        same && old.span(e).touches(new.edges()[n].point(0.5))
    };
    let all = 0..new.edges().len();
    let mut out = Vec::new();
    for pass in left {
        let mut found = Vec::new();
        for &e in pass {
            let parts = all.clone().filter(|&n| is_part(n, e)).map(|n| EdgeId(n as u32));
            let had = found.len();
            found.extend(parts);
            if found.len() == had {
                return Err(Error::Unsupported("丸みが、隣のエッジを使い切る形"));
            }
        }
        out.push(found);
    }
    // 新しい面の縁で、両端とも残りのエッジになめらかに続くもの
    for n in all.filter(|&n| from(n).contains(&None)) {
        let own = EdgeId(n as u32);
        let next = [0, 1].map(|end| {
            let follows = |pass: &Vec<EdgeId>| pass.iter().any(|&e| is_smooth(new, (own, end), e));
            out.iter().rposition(follows)
        });
        if let [Some(a), Some(b)] = next {
            out[a.max(b)].push(own);
        }
    }
    Ok(out)
}
