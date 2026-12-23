//! 端点でつながった要素から、閉じた輪を取り出す（スケッチの輪郭）。

use std::cmp::Ordering;
use std::f64::consts::TAU;

use crate::nodes::{Nodes, P2};

/// [`closed_loops`] の結果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loops {
    /// 輪ごとの、つながる順の要素の番号。
    pub closed: Vec<Vec<usize>>,
    /// 枝分かれのせいで、どこが輪か決められずに使わなかった要素。
    pub tangled: Vec<usize>,
}

/// 要素（両端の座標）のつながりから、閉じた輪を取り出す。端点は x・y とも tol 未満の差なら同じとみなす。
///
/// - どの端点にも 2 つの要素が集まる組は、そのまま 1 つの輪
/// - どの端点にも偶数の要素が集まる組（頂点や辺を共有する輪郭）は、互いに交わらない最小の輪に分ける（D118）
/// - 奇数の要素が集まる端点（開いた端、輪郭を線 1 本で仕切った所）のある組は、輪にしない
///
/// `at(要素, t)` は要素の上の点（t は始点 0 → 終点 1）。輪を分けるときだけ使う。
pub fn closed_loops(segments: &[(P2, P2)], tol: f64, at: impl Fn(usize, f64) -> P2) -> Loops {
    let mut nodes = Nodes::new(tol, |p, q| (0..2).all(|k| (p[k] - q[k]).abs() < tol));
    let ends: Vec<[usize; 2]> = segments
        .iter()
        .map(|&(a, b)| [nodes.number(a), nodes.number(b)])
        .collect();
    let mut touching = vec![Vec::new(); nodes.points.len()];
    for (i, pair) in ends.iter().enumerate() {
        pair.iter().for_each(|&n| touching[n].push(i));
    }

    let (mut out, mut used) = (Loops::default(), vec![false; ends.len()]);
    for seed in 0..ends.len() {
        if used[seed] {
            continue;
        }
        // つながった組を、seed から一方へたどる順に集める（枝分かれがなければ、これが輪の順になる）
        let (mut group, mut stack) = (Vec::new(), vec![seed]);
        while let Some(s) = stack.pop() {
            if std::mem::replace(&mut used[s], true) {
                continue;
            }
            group.push(s);
            for n in ends[s] {
                stack.extend(touching[n].iter().filter(|&&t| !used[t]));
            }
        }
        let most = |test: fn(usize) -> bool| {
            group
                .iter()
                .any(|&s| ends[s].iter().any(|&n| test(touching[n].len())))
        };
        let (odd, branched) = (most(|n| n % 2 == 1), most(|n| n > 2));
        match (odd, branched) {
            (false, false) => out.closed.push(group),
            (false, true) => out
                .closed
                .extend(Split::new(&ends, &touching, &at, &group).loops(&group)),
            (true, true) => out.tangled.extend(group),
            (true, false) => {}
        }
    }
    out
}

/// 枝分かれのある組を、最小の輪に分ける。
struct Split<'a, F> {
    ends: &'a [[usize; 2]],
    touching: &'a [Vec<usize>],
    at: &'a F,
    /// 端点を出る向きを比べる所の、端点からの距離。接して出る線と円弧も、ここまで離れれば向きが違う。
    reach: f64,
    used: Vec<bool>,
}

/// 要素と、始点から終点へ進むか。
type Step = (usize, bool);

impl<'a, F: Fn(usize, f64) -> P2> Split<'a, F> {
    fn new(ends: &'a [[usize; 2]], touching: &'a [Vec<usize>], at: &'a F, group: &[usize]) -> Self {
        let size = |&s: &usize| distance(at(s, 0.0), at(s, 0.5)).max(distance(at(s, 0.0), at(s, 1.0)));
        Split {
            ends,
            touching,
            at,
            reach: group.iter().map(size).fold(f64::INFINITY, f64::min) * 0.01,
            used: vec![false; ends.len()],
        }
    }

    fn loops(mut self, group: &[usize]) -> Vec<Vec<usize>> {
        let mut out = Vec::new();
        for &seed in group {
            // 1 つの要素の両側に輪があることもある（まわりを囲まれた輪）ので、使い切るまで
            if self.used[seed] {
                continue;
            }
            // seed の左の輪は反時計回り、右の輪は時計回りになる。逆なら、そちら側は組の外か、輪と輪の間
            let sides = [true, false].map(|left| {
                let path = self.walk(seed, left);
                let area = self.area(&path) * if left { 1.0 } else { -1.0 };
                (path, area)
            });
            let [a, b] = sides;
            let (path, _) = match (a.1 > 0.0, b.1 > 0.0) {
                (true, true) if b.1 < a.1 => b,
                (false, true) => b,
                _ => a,
            };
            let path: Vec<usize> = path.into_iter().map(|(s, _)| s).collect();
            path.iter().for_each(|&s| self.used[s] = true);
            out.push(path);
        }
        out
    }

    /// seed から、端点ごとにいちばん左（右）へ曲がって一周する。途中で同じ端点に戻ったら、その間の輪は除く
    /// （残しておき、あとで別の輪にする）。端点には偶数の要素が集まるので、必ず戻ってこられる。
    fn walk(&self, seed: usize, left: bool) -> Vec<Step> {
        let mut passed = vec![seed];
        let mut path = vec![(seed, true)];
        let [first, mut here] = self.ends[seed];
        while here != first {
            let Some(next) = self.turn(path[path.len() - 1], here, &passed, left) else {
                break;
            };
            passed.push(next.0);
            path.push(next);
            here = self.end(next);
            if let Some(i) = path.iter().position(|&s| self.end(s) == here) {
                path.truncate(i + 1);
            }
        }
        path
    }

    /// 端点 here に `from` で着いたあと、進む要素。
    fn turn(&self, from: Step, here: usize, passed: &[usize], left: bool) -> Option<Step> {
        const SAME: f64 = 1e-4; // rad。重なった辺は同じ向きとみなす
        let back = self.heading((from.0, !from.1));
        let angle = |step: Step| {
            let a = self.heading(step) - back;
            let a = if left { -a } else { a }.rem_euclid(TAU);
            // 来た辺に重なる辺を引き返すのは、ほかに道がないときだけ
            if a < SAME {
                TAU
            } else {
                a
            }
        };
        let free = self.touching[here]
            .iter()
            .filter(|&&s| !self.used[s] && !passed.contains(&s))
            .map(|&s| (s, self.ends[s][0] == here))
            .map(|step| (step, angle(step)));
        // 重なった辺のどちらでもよいときは、続けて描いたほう
        let nearer = |a: Step, b: Step| a.0.abs_diff(from.0).cmp(&b.0.abs_diff(from.0));
        free.min_by(|a, b| match (a.1 - b.1).abs() < SAME {
            true => nearer(a.0, b.0),
            false => a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal),
        })
        .map(|(step, _)| step)
    }

    fn end(&self, (s, forward): Step) -> usize {
        self.ends[s][forward as usize]
    }

    fn point(&self, (s, forward): Step, t: f64) -> P2 {
        (self.at)(s, if forward { t } else { 1.0 - t })
    }

    /// 要素が始まりの端点を出る向き（`reach` だけ離れた所で測る）。
    fn heading(&self, step: Step) -> f64 {
        let from = self.point(step, 0.0);
        let (mut lo, mut hi) = (0.0, 0.5);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.0;
            match distance(from, self.point(step, mid)) < self.reach {
                true => lo = mid,
                false => hi = mid,
            }
        }
        let to = self.point(step, hi);
        (to[1] - from[1]).atan2(to[0] - from[0])
    }

    /// 輪の面積（反時計回りなら正）。
    fn area(&self, path: &[Step]) -> f64 {
        const PIECES: usize = 32;
        let along = |&step: &Step| (0..PIECES).map(move |i| self.point(step, i as f64 / PIECES as f64));
        let points: Vec<P2> = path.iter().flat_map(along).collect();
        // 桁落ちしないよう、最初の点から測る
        let o = points[0];
        let cross = |p: P2, q: P2| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
        points.windows(2).map(|w| cross(w[0], w[1])).sum::<f64>() / 2.0
    }
}

fn distance(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
