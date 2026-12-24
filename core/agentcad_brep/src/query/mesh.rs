//! 三角形のメッシュ。
//!
//! 先にエッジを折れ線にし、両側の面が同じ点を使う。だから、面を 1 枚ずつ別々に分けてもすき間ができない。
//!
//! 面は、曲面を平らに広げた図（横が u、縦が v）の上で三角形に分ける。曲面の種類は見分けない:
//!
//! 1. 縁を図に写し、1 枚に広げる（[`super::unroll`]）
//! 2. 耳刈り法で三角形に分ける（[`super::triangulate`]）
//! 3. 広すぎる辺は曲面から離れるので、向きを替えるか、中点で割る。縁の辺は触らない

use std::collections::{BTreeSet, HashMap};

use super::triangulate::triangulate;
use super::unroll::{difference, Map};
use crate::error::{Error, Result};
use crate::geom::Surface;
use crate::math::*;
use crate::topo::{Body, Coedge, Edge, Face};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<P3>,
    /// 面ごとの三角形（点の番号。外から見て反時計回り）
    pub faces: Vec<Vec<[usize; 3]>>,
    /// エッジごとの折れ線（点の番号）
    pub edges: Vec<Vec<usize>>,
}

/// `chord` は、本当の曲面からの離れの上限。
pub fn mesh(body: &Body, chord: f64) -> Result<Mesh> {
    // 薄い面では、向かい合う縁の折れ線どうしが交差することがある。そのときは、その面の縁だけを細かくしてやり直す
    const MOST: usize = 8;
    let mut finer = vec![1; body.edges().len()];
    let mut beside = vec![None; body.edges().len()];
    for _ in 0..MOST {
        match attempt(body, chord, &finer, &beside)? {
            Ok(mesh) => return Ok(mesh),
            Err(tangled) => {
                let mut by = vec![1; finer.len()];
                for face in &tangled {
                    let own = || face.loops.iter().flatten().map(|c| c.edge.index());
                    let radius = |e: usize| body.edges()[e].curve.radius();
                    let tightest = own()
                        .map(radius)
                        .filter(|&r| r > 0.0)
                        .fold(f64::INFINITY, f64::min);
                    // 曲がりの違う 2 本が接していると、同じ割合で細かくしても、接点のそばの交差は消えない。ゆるいほうを
                    // 余計に細かくする
                    for e in own() {
                        by[e] = by[e].max(if radius(e) > 1.01 * tightest { 3 } else { 2 });
                    }
                }
                finer.iter_mut().zip(by).for_each(|(n, by)| *n *= by);
                for face in tangled {
                    // 2 本の縁が端で接する三日月形の面は、いくら細かくしても、端のそばで交差する。片方の点を、もう片方の点の
                    // すぐ横に置く
                    if let [Some([a, b]), None] =
                        [face.loops.first(), face.loops.get(1)].map(|l| l.and_then(|l| pair(l)))
                    {
                        beside[a.max(b)] = Some(a.min(b));
                    }
                }
            }
        }
    }
    Err(Error::Broken("面を三角形に分けられません".into()))
}

/// 2 本のエッジだけの輪なら、その 2 本。
fn pair(l: &[Coedge]) -> Option<[usize; 2]> {
    match *l {
        [a, b] if a.edge != b.edge => Some([a.edge.index(), b.edge.index()]),
        _ => None,
    }
}

/// メッシュを作ってみる。縁の折れ線がもつれた面があれば、その面を全部返す。
fn attempt<'a>(
    body: &'a Body,
    chord: f64,
    finer: &[usize],
    beside: &[Option<usize>],
) -> Result<std::result::Result<Mesh, Vec<&'a Face>>> {
    // 頂点の番号は立体の頂点と同じ。その後ろに、エッジの途中の点、面の中の点が続く
    let mut points = body.vertices().to_vec();
    let sides = body.sides();
    let pieces = |(i, e): (usize, &Edge)| {
        let around = sides[i].map(|f| &body.faces()[f.index()].surface);
        if e.curve.radius() == 0.0 {
            // まっすぐでも、ねじれた面の縁なら割る
            return coarseness(e, 1, around, chord, f64::INFINITY);
        }
        let turn = (e.range.1 - e.range.0).abs();
        let n = (turn / widest_step(e.curve.radius(), chord)).ceil().max(1.0) as usize;
        n * coarseness(e, n, around, chord, 8.0) * finer[i]
    };
    let mut count: Vec<usize> = body.edges().iter().enumerate().map(pieces).collect();
    for (i, &by) in beside.iter().enumerate().rev() {
        if let Some(by) = by {
            count[by] = count[by].max(count[i]);
        }
    }
    let mut edges: Vec<Vec<usize>> = Vec::with_capacity(count.len());
    for (i, (e, n)) in body.edges().iter().zip(count).enumerate() {
        let first = points.len();
        match beside[i] {
            Some(by) => {
                let path = &edges[by];
                let mut inner = path[1..path.len() - 1].to_vec();
                if path[0] != e.ends[0].index() {
                    inner.reverse();
                }
                points.extend(
                    inner
                        .into_iter()
                        .map(|k| e.curve.point(e.curve.parameter(points[k])))
                        .collect::<Vec<_>>(),
                );
            }
            None => points.extend((1..n).map(|i| e.point(i as f64 / n as f64))),
        }
        let [a, b] = e.ends.map(|v| v.index());
        let inner = first..points.len();
        edges.push(std::iter::once(a).chain(inner).chain([b]).collect());
    }
    let mut faces = Vec::with_capacity(body.faces().len());
    let mut tangled = Vec::new();
    for face in body.faces() {
        let surface = &face.surface;
        let rim = face.loops.iter().flatten().flat_map(|c| &edges[c.edge.index()]);
        let far = rim.map(|&k| surface.uv(points[k])[1].abs()).fold(0.0, f64::max);
        let widest_at = if surface.tallest(chord).is_finite() {
            0.0
        } else {
            far
        };
        let fine = [surface.widest(chord, widest_at), surface.tallest(chord)];
        let Some(mut map) = Map::unrolled(body, face, &edges, &mut points, fine)? else {
            tangled.push(face);
            continue;
        };
        let Some(mut triangles) = triangulate(&map.at, &map.loops) else {
            tangled.push(face);
            continue;
        };
        if fine[0].is_finite() {
            let grain = Grain::new(surface, chord, &map);
            flip_wide(&map, &mut triangles, &grain);
            split_wide(&mut map, &mut triangles, &grain, &mut points);
        } else {
            fatten(&map, &mut triangles, surface);
        }
        let mut triangles: Vec<[usize; 3]> = triangles.iter().map(|t| t.map(|i| map.number[i])).collect();
        // 極の 1 点を引き伸ばした線の上の三角形は、つぶれている
        triangles.retain(|[a, b, c]| a != b && b != c && c != a);
        faces.push(triangles);
    }
    Ok(match tangled.is_empty() {
        true => Ok(Mesh { points, faces, edges }),
        false => Err(tangled),
    })
}

/// n 本に分けた縁の辺が、両側の曲面の許す長さの何倍か（1〜`most` の整数）。
///
/// 縁そのものはゆるく曲がっていても、面のほかの所がきつく曲がっていると、面の中は細かい。縁が粗いままだと、
/// そろえるために面全体を粗くすることになる（[`Grain::slack`]）。
fn coarseness(e: &Edge, n: usize, around: [&Surface; 2], chord: f64, most: f64) -> usize {
    let over = |surface: &Surface| {
        if !surface.tallest(chord).is_finite() && !surface.widest(chord, 0.0).is_finite() {
            return 1.0; // 平面
        }
        let at: Vec<P2> = (0..=n)
            .map(|i| surface.uv(e.point(i as f64 / n as f64)))
            .collect();
        let size = |w: &[P2]| {
            let across = difference(w[0][0], w[1][0], surface.period()) / surface.widest(chord, w[0][1]);
            let along = difference(w[0][1], w[1][1], surface.lap()) / surface.tallest(chord);
            across.abs().max(along.abs())
        };
        at.windows(2).map(size).fold(1.0, f64::max)
    };
    // 弦の離れの見積もりの違い（√2 倍まで）は、そのままにする
    match around.map(over).into_iter().fold(1.0, f64::max) {
        r if r < 1.5 => 1,
        r => r.min(most).ceil() as usize,
    }
}

/// 三角形の辺の、許される長さ。
struct Grain<'a> {
    surface: &'a Surface,
    chord: f64,
    /// 縁の辺が、(横, 縦) に許される長さの何倍か（1 以上）。縁は隣の面とそろえてあって割れないので、そのそばを縁の半分より細かくしようと
    /// すると、いつまでも割り終わらない
    slack: P2,
    /// 辺の付け替えで使う、面のどこでも同じ物差し。場所ごとに変えると、同じ 4 点の間で付け替えが行き来して終わらない
    even: P2,
}

impl Grain<'_> {
    fn new<'a>(surface: &'a Surface, chord: f64, map: &Map) -> Grain<'a> {
        let mut out = Grain {
            surface,
            chord,
            slack: [1.0; 2],
            even: [1.0; 2],
        };
        let heights = || map.at.iter().map(|&p| map.uv(p)[1]);
        let low = heights().fold(f64::INFINITY, f64::min);
        let high = heights().fold(f64::NEG_INFINITY, f64::max);
        out.even = [surface.widest(chord, (low + high) / 2.0), surface.tallest(chord)];
        for l in &map.loops {
            for (i, &a) in l.iter().enumerate() {
                let b = l[(i + 1) % l.len()];
                if map.number[a] != map.number[b] {
                    let over = out.sizes(map, a, b);
                    out.slack = [0, 1].map(|k| out.slack[k] * over[k].max(1.0));
                }
            }
        }
        out
    }

    /// 点 a・b の間の高さで、またいでよい (横, 縦) の長さ。
    fn step(&self, map: &Map, a: usize, b: usize) -> P2 {
        let v = (map.uv(map.at[a])[1] + map.uv(map.at[b])[1]) / 2.0;
        [
            self.surface.widest(self.chord, v),
            self.surface.tallest(self.chord),
        ]
    }

    /// 辺 a-b の長さが、許される長さの何倍か。
    fn size(&self, map: &Map, a: usize, b: usize) -> f64 {
        let [u, v] = self.sizes(map, a, b);
        u.max(v)
    }

    /// 横と縦で別々に見たもの。
    fn sizes(&self, map: &Map, a: usize, b: usize) -> P2 {
        let (p, q, step) = (map.uv(map.at[a]), map.uv(map.at[b]), self.step(map, a, b));
        [0, 1].map(|k| ((p[k] - q[k]) / (step[k] * self.slack[k])).abs())
    }
}

type Sides = HashMap<(usize, usize), usize>;

/// 三角形の辺（向きつき）→ 三角形の番号。
fn sides_of(triangles: &[[usize; 3]]) -> Sides {
    let mut out = HashMap::with_capacity(triangles.len() * 3);
    for (i, t) in triangles.iter().enumerate() {
        put(&mut out, *t, i);
    }
    out
}

fn put(sides: &mut Sides, [a, b, c]: [usize; 3], i: usize) {
    sides.extend([((a, b), i), ((b, c), i), ((c, a), i)]);
}

/// 辺 a-b の向かいの角。
fn opposite(t: [usize; 3], a: usize, b: usize) -> usize {
    t.into_iter().find(|&k| k != a && k != b).unwrap_or(a)
}

/// 広すぎる辺を、狭くなるなら、両側の三角形の作る四角形のもう 1 本の対角線に替える。
fn flip_wide(map: &Map, triangles: &mut [[usize; 3]], grain: &Grain) {
    let width = |a: usize, b: usize| grain.size(map, a, b);
    let turn = |a: usize, b: usize, c: usize| {
        let [a, b, c] = [a, b, c].map(|i| map.at[i]);
        cross2(sub2(b, a), sub2(c, a))
    };
    let mut sides = sides_of(triangles);
    let mut queue: Vec<(usize, usize)> = sides.keys().copied().filter(|&(a, b)| a < b).collect();
    queue.sort_unstable(); // いつも同じメッシュになるように
    while let Some((a, b)) = queue.pop() {
        if width(a, b) <= 1.0 {
            continue;
        }
        let (Some(&i), Some(&j)) = (sides.get(&(a, b)), sides.get(&(b, a))) else {
            continue;
        };
        let (c, d) = (opposite(triangles[i], a, b), opposite(triangles[j], a, b));
        // 狭くなるときだけ替えるので、必ず終わる
        if width(c, d) >= width(a, b) * (1.0 - 1e-9) || turn(a, d, c) <= 0.0 || turn(d, b, c) <= 0.0 {
            continue;
        }
        sides.remove(&(a, b));
        sides.remove(&(b, a));
        (triangles[i], triangles[j]) = ([a, d, c], [d, b, c]);
        put(&mut sides, triangles[i], i);
        put(&mut sides, triangles[j], j);
        queue.extend([(a, d), (d, b), (b, c), (c, a), (c, d)]);
    }
}

/// 三角形と、その辺から引く表。
struct Net<'a> {
    triangles: &'a mut Vec<[usize; 3]>,
    sides: Sides,
    grain: &'a Grain<'a>,
}

impl Net<'_> {
    /// 辺 a-b の両側の三角形。縁の辺（隣の面と分け方をそろえてある）では `None`。
    fn beside(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        Some((*self.sides.get(&(a, b))?, *self.sides.get(&(b, a))?))
    }

    /// 辺 a-b を点 m で割る。
    fn split(&mut self, (i, j): (usize, usize), a: usize, b: usize, m: usize) -> [usize; 2] {
        [(i, a, b), (j, b, a)].map(|(t, from, to)| {
            let c = opposite(self.triangles[t], a, b);
            self.sides.remove(&(from, to));
            self.triangles[t] = [from, m, c];
            self.triangles.push([m, to, c]);
            put(&mut self.sides, self.triangles[t], t);
            put(&mut self.sides, [m, to, c], self.triangles.len() - 1);
            c
        })
    }

    /// 辺 a-b の両側の三角形を合わせた四角形の、もう 1 本の対角線のほうがよければ替える（ドロネーの条件）。替えたら、その両端を返す。
    ///
    /// 縦にも曲がる面では、割るだけだと細長い三角形が残り、点が何倍にも増える。
    fn relax(&mut self, map: &Map, a: usize, b: usize) -> Option<[usize; 2]> {
        let (i, j) = self.beside(a, b)?;
        let (c, d) = (
            opposite(self.triangles[i], a, b),
            opposite(self.triangles[j], a, b),
        );
        // 辺の長さが細かさの何倍かで測った座標
        let step = self.grain.even;
        let at = |k: usize| {
            let [u, v] = map.uv(map.at[k]);
            [u / step[0], v / step[1]]
        };
        let turn = |a: usize, b: usize, c: usize| {
            let [a, b, c] = [a, b, c].map(|k| map.at[k]);
            cross2(sub2(b, a), sub2(c, a))
        };
        if turn(a, d, c) <= 0.0 || turn(d, b, c) <= 0.0 {
            return None;
        }
        // 向かい合う 2 つの角の和が 180° を超えたら替える
        let angle = |k: usize| {
            let (p, q) = (sub2(at(a), at(k)), sub2(at(b), at(k)));
            cross2(p, q).abs().atan2(p[0] * q[0] + p[1] * q[1])
        };
        if angle(c) + angle(d) <= std::f64::consts::PI + 1e-9 {
            return None;
        }
        self.sides.remove(&(a, b));
        self.sides.remove(&(b, a));
        (self.triangles[i], self.triangles[j]) = ([a, d, c], [d, b, c]);
        put(&mut self.sides, self.triangles[i], i);
        put(&mut self.sides, self.triangles[j], j);
        Some([c, d])
    }
}

/// 平面の三角形を太らせる。辺を割る必要は無いが、針のように細い三角形は、描くと点が抜ける。
fn fatten(map: &Map, triangles: &mut Vec<[usize; 3]>, surface: &Surface) {
    let grain = Grain {
        surface,
        chord: f64::INFINITY,
        slack: [1.0; 2],
        even: [1.0; 2],
    };
    let sides = sides_of(triangles);
    let mut stack: Vec<(usize, usize)> = sides.keys().copied().filter(|&(a, b)| a < b).collect();
    stack.sort_unstable(); // いつも同じメッシュになるように
    let mut net = Net {
        triangles,
        sides,
        grain: &grain,
    };
    while let Some((a, b)) = stack.pop() {
        if let Some([c, d]) = net.relax(map, a, b) {
            stack.extend([(a, d), (d, b), (b, c), (c, a)]);
        }
    }
}

/// まだ広すぎる辺を、広い順に中点で割る。広い順なら、新しくできる辺は必ず元の半分より狭い。
fn split_wide(map: &mut Map, triangles: &mut Vec<[usize; 3]>, grain: &Grain, points: &mut Vec<P3>) {
    let key = |map: &Map, a: usize, b: usize| {
        let width = grain.size(map, a, b);
        (width > 1.0 + 1e-9).then(|| (width.to_bits(), a.min(b), a.max(b)))
    };
    let bends_both_ways = grain.surface.tallest(grain.chord).is_finite();
    let sides = sides_of(triangles);
    let mut edges: Vec<(usize, usize)> = sides.keys().copied().filter(|&(a, b)| a < b).collect();
    edges.sort_unstable(); // いつも同じメッシュになるように
    let mut net = Net {
        triangles,
        sides,
        grain,
    };
    let mut queue = BTreeSet::new();
    // 向きを整える。替えた辺のまわりの 4 本を、また調べる
    let settle = |net: &mut Net, map: &Map, queue: &mut BTreeSet<_>, mut stack: Vec<(usize, usize)>| {
        while let Some((a, b)) = stack.pop() {
            if let Some([c, d]) = net.relax(map, a, b) {
                queue.extend(key(map, c, d));
                stack.extend([(a, d), (d, b), (b, c), (c, a)]);
            }
        }
    };
    queue.extend(edges.iter().filter_map(|&(a, b)| key(map, a, b)));
    if bends_both_ways {
        settle(&mut net, map, &mut queue, edges);
    }
    while let Some((_, a, b)) = queue.pop_last() {
        let Some(beside) = net.beside(a, b) else { continue };
        let m = map.at.len();
        let [p, q] = [map.at[a], map.at[b]];
        let middle = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        map.at.push(middle);
        map.number.push(points.len());
        points.push(grain.surface.point(map.uv(middle)));
        let [c, d] = net.split(beside, a, b, m);
        queue.extend([a, b, c, d].into_iter().filter_map(|k| key(map, m, k)));
        if bends_both_ways {
            settle(&mut net, map, &mut queue, vec![(a, d), (d, b), (b, c), (c, a)]);
        }
    }
}
