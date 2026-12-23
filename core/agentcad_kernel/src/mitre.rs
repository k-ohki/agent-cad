//! 角のある経路のスイープの組み立て。
//!
//! solidcore は接線が折れる経路を掃引できない。角で経路を区間に分け、区間を少し延ばして掃引し、
//! 角の二等分面で切った（留め継ぎ）ものを合わせる。ここは平面の幾何（区間・切る箱）だけを決める。

use crate::curve2::{distance, Segment, P2};
use crate::error::{Error, Result};

/// 接線の折れ（rad）がこれ以下なら、なめらかにつながっているとみなす。
const TANGENT: f64 = 1e-6;

/// 留め継ぎの切り口: 点 `at` を通り、`normal` の側を捨てる。`size` より遠くは切らない
/// （無限に切ると、経路が曲がって角の近くへ戻ってくる所まで切ってしまう）。
#[derive(Clone, Copy)]
pub struct Cut {
    pub at: P2,
    pub normal: P2,
    pub size: f64,
}

/// 角と角の間のなめらかな区間。`path` は両端の角で切り口を越える所まで延ばしてある。
pub struct Run {
    pub path: Vec<Segment>,
    pub cuts: Vec<Cut>,
}

/// `a` の終わりから `b` の始まりへの、接線の折れ（rad、0〜π）。
fn turn(a: &Segment, b: &Segment) -> f64 {
    let ([ax, ay], [bx, by]) = (a.tangent_at(1.0), b.tangent_at(0.0));
    (ax * by - ay * bx).abs().atan2(ax * bx + ay * by)
}

/// 経路を角で分ける。角が無ければ、経路全体の 1 区間。`reach` は経路から断面の端までの距離。
pub fn smooth_runs(steps: &[Segment], reach: f64) -> Result<Vec<Run>> {
    let n = steps.len();
    let ends = || steps.iter().flat_map(|s| [s.start(), s.end()]);
    let span = (0..2)
        .map(|k| {
            let low = ends().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            ends().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max) - low
        })
        .fold(1.0, f64::max);
    let closed = n > 1 && distance(steps[0].start(), steps[n - 1].end()) < 1e-9 * span;
    let is_corner = |&i: &usize| turn(&steps[i], &steps[(i + 1) % n]) > TANGENT;
    // 角 i は、要素 i とその次の要素の間
    let mut corners: Vec<usize> = (0..if closed { n } else { n - 1 }).filter(is_corner).collect();
    if corners.is_empty() {
        let path = steps.to_vec();
        return Ok(vec![Run { path, cuts: vec![] }]);
    }
    let mut steps = steps.to_vec();
    if closed {
        // 最後の要素の終わりが角になるように回す
        let first = corners[0] + 1;
        steps.rotate_left(first);
        corners = corners[1..].iter().map(|i| i - first).collect();
    }
    corners.push(n - 1);
    let mut first = 0;
    corners
        .into_iter()
        .map(|last| {
            let run = run(&steps, first, last, reach, closed);
            first = last + 1;
            run
        })
        .collect()
}

fn run(steps: &[Segment], first: usize, last: usize, reach: f64, closed: bool) -> Result<Run> {
    let n = steps.len();
    let (mut path, mut cuts) = (steps[first..=last].to_vec(), Vec::new());
    if closed || first > 0 {
        let head = &steps[first];
        let (extra, cut) = mitre(&steps[(first + n - 1) % n], head, reach)?;
        let start = head.start();
        path.insert(
            0,
            Segment::line(along(start, head.tangent_at(0.0), -extra), start),
        );
        cuts.push(Cut {
            normal: cut.normal.map(|v| -v),
            ..cut
        });
    }
    if closed || last < n - 1 {
        let tail = &steps[last];
        let (extra, cut) = mitre(tail, &steps[(last + 1) % n], reach)?;
        let end = tail.end();
        path.push(Segment::line(end, along(end, tail.tangent_at(1.0), extra)));
        cuts.push(cut);
    }
    Ok(Run { path, cuts })
}

/// `a` から `b` への角の、(切り口を越えるまで区間を延ばす長さ, `a` の側の区間の切り口)。
fn mitre(a: &Segment, b: &Segment, reach: f64) -> Result<(f64, Cut)> {
    let cos = (turn(a, b) / 2.0).cos();
    if cos < 0.05 {
        let message = "スイープ: 経路の角が鋭すぎます（折り返しに近い角は作れません）";
        return Err(Error::new(message));
    }
    let ([ax, ay], [bx, by]) = (a.tangent_at(1.0), b.tangent_at(0.0));
    let length = (ax + bx).hypot(ay + by);
    let extra = 2.0 * reach / cos;
    let cut = Cut {
        at: a.end(),
        normal: [(ax + bx) / length, (ay + by) / length],
        size: extra + 2.0 * reach,
    };
    Ok((extra, cut))
}

fn along(p: P2, d: P2, t: f64) -> P2 {
    [p[0] + t * d[0], p[1] + t * d[1]]
}
