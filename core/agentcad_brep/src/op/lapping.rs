//! 自分と重なるスイープ: 重ならない区間に分けて掃引し、ブーリアンで合わせる。
//!
//! ```text
//!        ┌───────┐            ┌───┐ ┌───┐
//!   ─────┼────┐  │     →   ───┼─  │ │   │      区間は経路の要素の途中で分ける。角の形は、要素の途中まで含めれば決まる。
//!        │    └──┘            │   └─┘            つなぎ目では同じ断面どうしが向かい合い、合わせると消える
//! ```

use crate::error::{Error, Result};
use crate::geom::section::Segment;
use crate::op::boolean::Operation;
use crate::op::outline::{joined, Made};

/// 経路の `from` から `to` まで。どちらも「要素の番号 + その中の位置」。
fn cut(path: &[Segment], from: f64, to: f64) -> Vec<Segment> {
    let first = from.floor() as usize;
    let parts = path.iter().enumerate().skip(first);
    let parts = parts.take_while(|(k, _)| (*k as f64) < to);
    parts
        .map(|(k, step)| {
            let inside = |x: f64| (x - k as f64).clamp(0.0, 1.0);
            match [inside(from), inside(to)] {
                [0.0, 1.0] => step.clone(),
                [a, b] => step.part(a, b),
            }
        })
        .collect()
}

/// 経路を、`route` が受け付けるいちばん長い区間に、前から順に分ける。
pub fn runs<T>(
    path: &[Segment],
    is_closed: bool,
    route: impl Fn(Vec<Segment>) -> Result<T>,
) -> Result<Vec<T>> {
    let n = path.len() as f64;
    // 閉じた経路は、始まりの角が途中に来るように、最初の要素の真ん中から始める
    let turned = || [&cut(path, 0.5, n)[..], &cut(path, 0.0, 0.5)[..]].concat();
    let path = if is_closed { turned() } else { path.to_vec() };
    let mut stops: Vec<f64> = vec![0.0];
    stops.extend((0..path.len()).map(|k| k as f64 + 0.5));
    stops.push(path.len() as f64);
    let mut out = Vec::new();
    let mut from = 0;
    while from + 1 < stops.len() {
        let mut best = None;
        for to in from + 1..stops.len() {
            match route(cut(&path, stops[from], stops[to])) {
                Ok(found) => best = Some((to, found)),
                Err(Error::Broken(why)) => return Err(Error::Broken(why)),
                Err(e) if best.is_none() => return Err(e),
                Err(_) => break,
            }
        }
        let Some((to, found)) = best else { break };
        out.push(found);
        from = to;
    }
    Ok(out)
}

/// 区間ごとの立体を合わせる。
pub fn merged(parts: impl Iterator<Item = Result<Made>>) -> Result<Made> {
    joined(Operation::Union, parts.collect::<Result<_>>()?)
}
