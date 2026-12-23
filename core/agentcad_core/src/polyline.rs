//! エッジの折れ線: つなぐ、直線・円を当てはめる。図面の投影と、スケッチの外部参照で使う。

use std::collections::{BTreeMap, HashMap};

use crate::nodes::{Nodes, P2};

type P3 = [f64; 3];
/// 円: (中心, 半径, 法線)
pub type Circle = (P3, f64, P3);

fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

/// 線分をつないだ折れ線の点列。順番どおりでなくても、つながる線分を探してつなぐ。
///
/// 最初の線分から始め、末尾にいちばん近い線分（同じ距離なら番号の小さいもの）を順に足す。端点がちょうど一致する線分は
/// 表で引き（メッシュ化の線分は端点を共有する）、無いときだけ全部から探す。
pub fn chain(segments: &[[P3; 2]]) -> Vec<P3> {
    let bits = |p: P3| p.map(|v| (v + 0.0).to_bits()); // + 0.0 で −0 と 0 をそろえる
    let mut ends: HashMap<[u64; 3], Vec<usize>> = HashMap::new();
    for (i, &[a, b]) in segments.iter().enumerate().skip(1).rev() {
        // 番号の大きい順に積み、後ろから取り出す
        ends.entry(bits(a)).or_default().push(i);
        if a != b {
            ends.entry(bits(b)).or_default().push(i);
        }
    }
    let mut left = vec![true; segments.len()];
    left[0] = false;
    let mut out = segments[0].to_vec();
    for _ in 1..segments.len() {
        let tail = out[out.len() - 1];
        let distance = |p: P3| norm(sub(p, tail));
        let mut next = None;
        if let Some(stack) = ends.get_mut(&bits(tail)) {
            while next.is_none() && !stack.is_empty() {
                next = stack.pop().filter(|&i| left[i]);
            }
        }
        let next = next.unwrap_or_else(|| {
            let gap = |i: usize| distance(segments[i][0]).min(distance(segments[i][1]));
            let rest = (0..segments.len()).filter(|&i| left[i]);
            rest.min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
                .expect("残りの線分がある")
        });
        left[next] = false;
        let [a, b] = segments[next];
        out.push(if distance(a) <= distance(b) { b } else { a });
    }
    out
}

pub fn is_closed(p: &[P3]) -> bool {
    let size = p.iter().flatten().fold(1.0, |m: f64, v| m.max(v.abs()));
    p.len() > 2 && norm(sub(p[0], p[p.len() - 1])) < 1e-7 * size
}

pub fn is_straight(p: &[P3]) -> bool {
    let d = sub(p[p.len() - 1], p[0]);
    let length = norm(d);
    if is_closed(p) || length < 1e-9 {
        return false;
    }
    let away = p
        .iter()
        .map(|&q| norm(cross(sub(q, p[0]), d)) / length)
        .fold(0.0, f64::max);
    away <= 1e-6 * length.max(1.0)
}

/// 3 点を通る円の中心。一直線なら None。
fn circumcenter(a: P3, b: P3, c: P3) -> Option<P3> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn < 1e-18 {
        return None;
    }
    let (u, v) = (cross(n, ab), cross(ac, n));
    Some(std::array::from_fn(|k| {
        a[k] + (u[k] * dot(ac, ac) + v[k] * dot(ab, ab)) / (2.0 * nn)
    }))
}

/// 折れ線が円・円弧なら (中心, 半径, 法線)。
pub fn fit_circle(p: &[P3]) -> Option<Circle> {
    let n = p.len() - usize::from(is_closed(p));
    if n < 3 {
        return None;
    }
    let (a, b, c) = (p[0], p[n / 3], p[2 * n / 3]);
    let center = circumcenter(a, b, c)?;
    let radii: Vec<f64> = p.iter().map(|&q| norm(sub(q, center))).collect();
    let mean = radii.iter().sum::<f64>() / radii.len() as f64;
    let (low, high) = radii
        .iter()
        .fold((f64::MAX, 0.0), |(l, h): (f64, f64), &r| (l.min(r), h.max(r)));
    if high - low > 1e-3 * mean.max(1e-9) {
        return None;
    }
    let normal = cross(sub(b, a), sub(c, a));
    let size = norm(normal);
    Some((center, mean, normal.map(|v| v / size)))
}

/// 平面の線分をつないだ点列と、閉じているか。線分の向き・順番はばらばらでもよい。
fn chained_flat(segments: &[[P2; 2]], tol: f64) -> Result<(Vec<P2>, bool), &'static str> {
    const BROKEN: &str = "エッジが 1 本につながっていません";
    let mut nodes = Nodes::new(tol, |p, q| (p[0] - q[0]).hypot(p[1] - q[1]) <= tol);
    let mut near: Vec<Vec<usize>> = Vec::new();
    let mut order: Vec<usize> = Vec::new(); // 線分の端になった点。出てきた順
    for &[a, b] in segments {
        let (i, j) = (nodes.number(a), nodes.number(b));
        near.resize(nodes.points.len(), Vec::new());
        if i != j {
            for (from, to) in [(i, j), (j, i)] {
                if near[from].is_empty() {
                    order.push(from);
                }
                near[from].push(to);
            }
        }
    }
    let Some(&first) = order.first() else {
        return Ok((Vec::new(), false));
    };
    let ends: Vec<usize> = order.iter().copied().filter(|&i| near[i].len() == 1).collect();
    if near.iter().any(|n| n.len() > 2) || !matches!(ends.len(), 0 | 2) {
        return Err(BROKEN);
    }
    let start = ends.first().copied().unwrap_or(first);
    let (mut path, mut before, mut here) = (vec![start], None, start);
    while let Some(&next) = near[here].iter().find(|&&n| Some(n) != before) {
        if next == start {
            break;
        }
        (before, here) = (Some(here), next);
        path.push(next);
    }
    if path.len() != order.len() {
        return Err(BROKEN);
    }
    Ok((
        path.into_iter().map(|i| nodes.points[i]).collect(),
        ends.is_empty(),
    ))
}

/// 点の列にいちばん合う円の中心（最小二乗）。一直線なら None。
fn best_center(p: &[P2]) -> Option<P2> {
    let n = p.len() as f64;
    let mean: P2 = std::array::from_fn(|k| p.iter().map(|q| q[k]).sum::<f64>() / n);
    let (mut xx, mut xy, mut yy, mut xr, mut yr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for q in p {
        let (x, y) = (q[0] - mean[0], q[1] - mean[1]);
        let rr = x * x + y * y;
        xx += x * x;
        xy += x * y;
        yy += y * y;
        xr += x * rr;
        yr += y * rr;
    }
    let det = xx * yy - xy * xy;
    if det <= 1e-14 * (xx + yy) * (xx + yy) {
        return None;
    }
    Some([
        mean[0] + (xr * yy - yr * xy) / (2.0 * det),
        mean[1] + (yr * xx - xr * xy) / (2.0 * det),
    ])
}

pub fn fit_edge(segments: &[[P2; 2]]) -> Result<(&'static str, Vec<f64>), &'static str> {
    let span = |k: usize| {
        let (low, high) = segments
            .iter()
            .flatten()
            .fold((f64::MAX, f64::MIN), |(l, h): (f64, f64), p| {
                (l.min(p[k]), h.max(p[k]))
            });
        high - low
    };
    let size = if segments.is_empty() {
        0.0
    } else {
        span(0).max(span(1))
    };
    if size < 1e-9 {
        return Err("スケッチ平面に垂直なエッジです（投影すると点になります）");
    }
    let tol = 1e-4 * size.max(1.0);
    let (p, closed) = chained_flat(segments, tol)?;
    if let (false, Some(&a), Some(&b)) = (closed, p.first(), p.last()) {
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        let away = |q: &P2| ((q[0] - a[0]) * d[1] - (q[1] - a[1]) * d[0]).abs() / length;
        if length > tol && p.iter().all(|q| away(q) <= tol) {
            return Ok(("line", [a, b].concat()));
        }
    }
    if let (true, Some(c)) = (p.len() >= 3, best_center(&p)) {
        let radii = p.iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1]));
        let (low, r) = radii.fold((f64::MAX, 0.0), |(l, h): (f64, f64), v| (l.min(v), h.max(v)));
        // 表示用の折れ線は弦の中点も含む（円の内側に弦の高さ分ずれる）ので、半径は外側の点で取り、
        // ずれは弦の高さ（32 分割以上なら 0.5% 未満）まで許す
        if r > tol && r - low <= tol.max(5e-3 * r) {
            if closed {
                return Ok(("circle", vec![c[0], c[1], r]));
            }
            let turn: f64 = p
                .windows(2)
                .map(|w| (w[0][0] - c[0]) * (w[1][1] - c[1]) - (w[0][1] - c[1]) * (w[1][0] - c[0]))
                .sum();
            let (a, b) = (p[0], p[p.len() - 1]);
            return Ok(("arc", if turn > 0.0 { [c, a, b] } else { [c, b, a] }.concat()));
        }
    }
    Err("直線・円・円弧ではないエッジは変換できません（傾いた面の円は楕円になります）")
}

/// エッジの形。
pub struct EdgeShape {
    pub points: Vec<P3>,
    pub closed: bool,
    pub straight: bool,
    /// 円・円弧なら。
    pub circle: Option<Circle>,
}

/// 線分と、線分ごとのエッジの番号 → エッジの番号ごとの形。
pub fn edge_shapes(segments: impl IntoIterator<Item = (i64, [P3; 2])>) -> BTreeMap<i64, EdgeShape> {
    let mut of: BTreeMap<i64, Vec<[P3; 2]>> = BTreeMap::new();
    segments
        .into_iter()
        .for_each(|(i, s)| of.entry(i).or_default().push(s));
    let shape = |segments: Vec<[P3; 2]>| {
        let points = chain(&segments);
        let straight = is_straight(&points);
        EdgeShape {
            closed: is_closed(&points),
            straight,
            circle: if straight { None } else { fit_circle(&points) },
            points,
        }
    };
    of.into_iter().map(|(i, s)| (i, shape(s))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segments<const N: usize>(p: &[[f64; N]]) -> Vec<[[f64; N]; 2]> {
        p.windows(2).map(|w| [w[0], w[1]]).collect()
    }

    fn arc(center: P2, radius: f64, from: f64, to: f64, count: usize) -> Vec<P2> {
        let at = |i: usize| {
            let (sin, cos) = (from + (to - from) * i as f64 / count as f64)
                .to_radians()
                .sin_cos();
            [center[0] + radius * cos, center[1] + radius * sin]
        };
        (0..=count).map(at).collect()
    }

    fn near(found: &[f64], expected: &[f64]) -> bool {
        found.len() == expected.len() && found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn segments_are_joined_in_any_order() {
        let points: Vec<P3> = (0..12)
            .map(|i| [f64::from(i), f64::from(i * i % 7), 0.5])
            .collect();
        let mut shuffled = segments(&points);
        shuffled[1..].reverse();
        shuffled.swap(3, 7);
        shuffled[5].reverse();
        assert_eq!(chain(&shuffled), points);
        shuffled[4].iter_mut().for_each(|p| p[1] += 1e-3); // つながらない線分があっても全部使う
        assert_eq!(chain(&shuffled).len(), points.len());
    }

    #[test]
    fn edges_become_lines_circles_and_arcs() {
        let (kind, line) = fit_edge(&segments(&[[10.0, 0.0], [5.0, 0.0], [0.0, 0.0]])).unwrap();
        assert!(kind == "line" && (line[0] - line[2]).abs() == 10.0);
        // 時計回りに並んでいても、反時計回りの円弧（中心、始点、終点）
        let (kind, found) = fit_edge(&segments(&arc([1.0, 2.0], 4.0, 90.0, 0.0, 8))).unwrap();
        assert!(
            kind == "arc" && near(&found, &[1.0, 2.0, 5.0, 2.0, 1.0, 6.0]),
            "{found:?}"
        );
        let ring = arc([0.0, 0.0], 8.0, 0.0, 360.0, 32);
        let (kind, found) = fit_edge(&segments(&ring)).unwrap();
        assert!(kind == "circle" && near(&found, &[0.0, 0.0, 8.0]));
        // 弦の中点を含む折れ線でも、半径は外側の点で取る
        let mut halved = vec![ring[0]];
        for [a, b] in segments(&ring) {
            halved.extend([[(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], b]);
        }
        let (kind, found) = fit_edge(&segments(&halved)).unwrap();
        assert!(kind == "circle" && near(&found, &[0.0, 0.0, 8.0]));
    }

    #[test]
    fn other_edges_are_refused() {
        let ellipse: Vec<P2> = arc([0.0, 0.0], 1.0, 0.0, 360.0, 32)
            .iter()
            .map(|p| [2.0 * p[0], p[1]])
            .collect();
        assert!(fit_edge(&segments(&ellipse))
            .unwrap_err()
            .contains("直線・円・円弧ではない"));
        assert!(fit_edge(&[[[1.0, 1.0], [1.0, 1.0]]])
            .unwrap_err()
            .contains("垂直なエッジ"));
    }
}
