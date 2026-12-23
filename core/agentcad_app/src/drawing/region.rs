//! 線で囲まれた領域を探す（図面のハッチング。D115）。
//!
//! 線は端でつながっていなくてもよい: 交わる所で分け、つながりをたどって、点を囲むいちばん小さい輪を求める。
//! 中にある離れた輪（穴）も境界に入れるので、偶奇の規則で塗れば穴が残る。

use std::collections::{HashMap, HashSet};

use crate::curves2::P2;

type Edge = [P2; 2];

/// 点 `at` を囲む領域の境界（穴も）。囲まれていなければ `None`。
pub fn region(lines: &[Edge], at: P2) -> Option<Vec<Edge>> {
    let cycles = Graph::new(lines).cycles();
    let around = cycles.iter().filter(|c| c.area > 0.0 && c.contains(at));
    let outer = around.min_by(|a, b| a.area.total_cmp(&b.area))?;
    // 時計回りの輪は、つながった線のまとまりの外周。領域の中にあれば穴
    let inside =
        |c: &&Cycle| c.area < 0.0 && c.group != outer.group && !c.contains(at) && outer.contains(c.points[0]);
    let holes: Vec<&Cycle> = cycles.iter().filter(inside).collect();
    let nested = |c: &Cycle| {
        holes
            .iter()
            .any(|h| h.group != c.group && h.contains(c.points[0]))
    };
    let mut edges = outer.edges();
    for hole in holes.iter().filter(|h| !nested(h)) {
        edges.extend(hole.edges());
    }
    Some(edges)
}

struct Cycle {
    points: Vec<P2>,
    area: f64,
    group: usize,
}

impl Cycle {
    fn edges(&self) -> Vec<Edge> {
        let n = self.points.len();
        (0..n)
            .map(|i| [self.points[i], self.points[(i + 1) % n]])
            .collect()
    }

    fn contains(&self, [x, y]: P2) -> bool {
        let crosses = |&[a, b]: &Edge| {
            (a[1] > y) != (b[1] > y) && x < a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1])
        };
        self.edges().iter().filter(|e| crosses(e)).count() % 2 == 1
    }
}

/// 交点で分けた線のつながり。
struct Graph {
    points: Vec<P2>,
    /// 点ごとの、つながる点（反時計回りの順）。
    near: Vec<Vec<usize>>,
}

impl Graph {
    fn new(lines: &[Edge]) -> Graph {
        let all = || lines.iter().flatten();
        let size = all().fold(1e-9, |m: f64, p| m.max(p[0].abs()).max(p[1].abs()));
        let tol = 1e-6 * size;
        let mut order: Vec<usize> = (0..lines.len()).collect();
        let span = |i: usize, k: usize| {
            let [a, b] = lines[i];
            (a[k].min(b[k]) - tol, a[k].max(b[k]) + tol)
        };
        order.sort_by(|&i, &j| span(i, 0).0.total_cmp(&span(j, 0).0));
        let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; lines.len()];
        for (n, &i) in order.iter().enumerate() {
            let (right, (low, high)) = (span(i, 0).1, span(i, 1));
            for &j in order[n + 1..].iter().take_while(|&&j| span(j, 0).0 <= right) {
                if span(j, 1).0 > high || span(j, 1).1 < low {
                    continue;
                }
                for (t, u) in meet(lines[i], lines[j], tol) {
                    cuts[i].push(t);
                    cuts[j].push(u);
                }
            }
        }
        let mut graph = Graph {
            points: vec![],
            near: vec![],
        };
        let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
        let mut joined: HashSet<[usize; 2]> = HashSet::new();
        for (&[a, b], cuts) in lines.iter().zip(&mut cuts) {
            cuts.sort_by(f64::total_cmp);
            let on = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let ids: Vec<usize> = cuts
                .iter()
                .map(|&t| graph.point(on(t), 4.0 * tol, &mut cells))
                .collect();
            for w in ids.windows(2).filter(|w| w[0] != w[1]) {
                if joined.insert([w[0].min(w[1]), w[0].max(w[1])]) {
                    graph.near[w[0]].push(w[1]);
                    graph.near[w[1]].push(w[0]);
                }
            }
        }
        for (i, near) in graph.near.iter_mut().enumerate() {
            let from = graph.points[i];
            let angle = |j: usize| (graph.points[j][1] - from[1]).atan2(graph.points[j][0] - from[0]);
            near.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        }
        graph
    }

    /// 近い点があればそれを、無ければ新しい点を使う。
    fn point(&mut self, p: P2, tol: f64, cells: &mut HashMap<[i64; 2], Vec<usize>>) -> usize {
        let [x, y] = p.map(|v| (v / tol).floor() as i64);
        for cell in (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y])) {
            let mut near = cells.get(&cell).into_iter().flatten();
            let close = |&&i: &&usize| crate::curves2::distance(self.points[i], p) <= tol;
            if let Some(&found) = near.find(close) {
                return found;
            }
        }
        cells.entry([x, y]).or_default().push(self.points.len());
        self.points.push(p);
        self.near.push(vec![]);
        self.points.len() - 1
    }

    /// つながった点のまとまりの番号。
    fn groups(&self) -> Vec<usize> {
        let mut group = vec![usize::MAX; self.points.len()];
        for start in 0..group.len() {
            let mut todo = vec![start];
            while let Some(i) = todo.pop() {
                if group[i] == usize::MAX {
                    group[i] = start;
                    todo.extend(&self.near[i]);
                }
            }
        }
        group
    }

    /// 線の片側をたどった輪のすべて。領域の境界は反時計回り、まとまりの外周は時計回りになる。
    fn cycles(&self) -> Vec<Cycle> {
        let groups = self.groups();
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        let mut out = Vec::new();
        for (start, near) in self.near.iter().enumerate() {
            for &next in near {
                let (mut from, mut to) = (start, next);
                let mut points = Vec::new();
                while seen.insert((from, to)) {
                    points.push(self.points[from]);
                    // 来た線から時計回りに見て、次の線へ（領域を左に見て進む）
                    let near = &self.near[to];
                    let back = near.iter().position(|&n| n == from).unwrap_or(0);
                    (from, to) = (to, near[(back + near.len() - 1) % near.len()]);
                }
                if points.len() > 2 {
                    let n = points.len();
                    let cross = |i: usize| {
                        let (p, q) = (points[i], points[(i + 1) % n]);
                        p[0] * q[1] - p[1] * q[0]
                    };
                    let area = (0..n).map(cross).sum::<f64>() / 2.0;
                    let group = groups[start];
                    out.push(Cycle { points, area, group });
                }
            }
        }
        out
    }
}

/// 2 本の線分が交わる・触れる所の、それぞれの線の上の位置（0〜1）。
fn meet([a, b]: Edge, [c, d]: Edge, tol: f64) -> Vec<(f64, f64)> {
    let ([ux, uy], [vx, vy]) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let (lu, lv) = (ux.hypot(uy), vx.hypot(vy));
    if lu <= tol || lv <= tol {
        return vec![];
    }
    let cross = ux * vy - uy * vx;
    let mut out = Vec::new();
    if cross.abs() > 1e-9 * lu * lv {
        let (wx, wy) = (c[0] - a[0], c[1] - a[1]);
        let (t, u) = ((wx * vy - wy * vx) / cross, (wx * uy - wy * ux) / cross);
        let on = |t: f64, l: f64| t >= -tol / l && t <= 1.0 + tol / l;
        if on(t, lu) && on(u, lv) {
            out.push((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)));
        }
        return out;
    }
    // 平行: 重なっていれば、端どうしで分ける
    let foot = |p: P2, q: P2, [dx, dy]: P2, l: f64| {
        let (x, y) = (p[0] - q[0], p[1] - q[1]);
        let t = (x * dx + y * dy) / (l * l);
        ((x * dy - y * dx).abs() / l <= tol && (0.0..=1.0).contains(&t)).then_some(t)
    };
    out.extend(
        [(c, 0.0), (d, 1.0)]
            .into_iter()
            .filter_map(|(p, u)| Some((foot(p, a, [ux, uy], lu)?, u))),
    );
    out.extend(
        [(a, 0.0), (b, 1.0)]
            .into_iter()
            .filter_map(|(p, t)| Some((t, foot(p, c, [vx, vy], lv)?))),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Edge> {
        let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        (0..4).map(|i| [c[i], c[(i + 1) % 4]]).collect()
    }

    fn area(edges: &[Edge]) -> f64 {
        edges
            .iter()
            .map(|[a, b]| a[0] * b[1] - a[1] * b[0])
            .sum::<f64>()
            .abs()
            / 2.0
    }

    #[test]
    fn the_smallest_region_around_the_point_is_found_with_its_holes() {
        // 仕切りのある 40×20 の箱の左に 4×4 の穴、その中にさらに 2×2 の島
        let mut lines = rectangle(0.0, 0.0, 40.0, 20.0);
        lines.push([[20.0, -5.0], [20.0, 25.0]]); // 突き抜ける線
        lines.extend(rectangle(5.0, 5.0, 9.0, 9.0));
        lines.extend(rectangle(6.0, 6.0, 8.0, 8.0));
        let at = |p| region(&lines, p).map(|e| area(&e));
        assert!((at([2.0, 2.0]).unwrap() - 384.0).abs() < 1e-6);
        assert!((at([30.0, 10.0]).unwrap() - 400.0).abs() < 1e-6);
        assert!((at([5.5, 5.5]).unwrap() - 12.0).abs() < 1e-6);
        assert!((at([7.0, 7.0]).unwrap() - 4.0).abs() < 1e-6);
        assert_eq!(at([50.0, 10.0]), None);
        assert_eq!(region(&lines[..3], [2.0, 2.0]), None, "開いている");
    }
}
