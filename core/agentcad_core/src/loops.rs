//! 端点でつながった要素から、閉じた輪を取り出す（スケッチの輪郭）。

use crate::nodes::{Nodes, P2};

/// 要素（両端の座標）のつながりのうち、どの端点にもちょうど 2 つの要素が集まる組を、つながる順の番号で返す。
/// 端点は x・y とも tol 未満の差なら同じとみなす。枝分かれや開いた端のある組は含めない。
pub fn closed_loops(segments: &[(P2, P2)], tol: f64) -> Vec<Vec<usize>> {
    let mut nodes = Nodes::new(tol, |p, q| (0..2).all(|k| (p[k] - q[k]).abs() < tol));
    let ends: Vec<[usize; 2]> = segments
        .iter()
        .map(|&(a, b)| [nodes.number(a), nodes.number(b)])
        .collect();
    let mut touching = vec![Vec::new(); nodes.points.len()];
    for (i, pair) in ends.iter().enumerate() {
        pair.iter().for_each(|&n| touching[n].push(i));
    }

    let (mut loops, mut used) = (Vec::new(), vec![false; ends.len()]);
    for (seed, &[first, second]) in ends.iter().enumerate() {
        if std::mem::replace(&mut used[seed], true) {
            continue;
        }
        let (mut chain, mut here) = (vec![seed], second);
        while here != first && touching[here].len() == 2 {
            let Some(&next) = touching[here].iter().find(|&&s| !used[s]) else {
                break;
            };
            used[next] = true;
            chain.push(next);
            let [a, b] = ends[next];
            here = if a == here { b } else { a };
        }
        if here == first
            && chain
                .iter()
                .all(|&s| ends[s].iter().all(|&n| touching[n].len() == 2))
        {
            loops.push(chain);
        }
    }
    loops
}
