//! 三角形のメッシュ。
//!
//! 先にエッジを折れ線にし、両側の面が同じ点を使う。だから、面を 1 枚ずつ別々に分けてもすき間ができない。
//!
//! 面は、曲面を平らに広げた図（横が u、縦が v）の上で三角形に分ける。曲面の種類は見分けない:
//!
//! 1. 縁を図に写す。1 周する帯は、下の縁から上の縁へ切れ目を入れて、広げた 1 枚にする
//! 2. 耳刈り法で三角形に分ける（[`super::triangulate`]）
//! 3. 横に広すぎる辺は曲面から離れるので、向きを替えるか、中点で割る。縁の辺は触らない

use std::collections::{BTreeSet, HashMap};

use super::triangulate::triangulate;
use crate::error::{Error, Result};
use crate::math::*;
use crate::topo::{Body, Face};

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
    // 頂点の番号は立体の頂点と同じ。その後ろに、エッジの途中の点、面の中の点が続く
    let mut points = body.vertices().to_vec();
    let mut edges = Vec::with_capacity(body.edges().len());
    for e in body.edges() {
        let n = if e.curve.radius() == 0.0 {
            1
        } else {
            let turn = (e.range.1 - e.range.0).abs();
            (turn / widest_step(e.curve.radius(), chord)).ceil().max(1.0) as usize
        };
        let first = points.len();
        points.extend((1..n).map(|i| e.point(i as f64 / n as f64)));
        let [a, b] = e.ends.map(|v| v.index());
        let inner = first..points.len();
        edges.push(std::iter::once(a).chain(inner).chain([b]).collect());
    }
    let mut faces = Vec::with_capacity(body.faces().len());
    for face in body.faces() {
        let mut map = Map::unrolled(face, &edges, &points)?;
        let mut triangles = triangulate(&map.at, &map.loops)
            .ok_or_else(|| Error::Broken("面を三角形に分けられません".into()))?;
        let widest = face.surface.widest(chord);
        if widest.is_finite() {
            flip_wide(&map, &mut triangles, widest);
            split_wide(&mut map, &mut triangles, widest, face, &mut points);
        }
        faces.push(triangles.iter().map(|t| t.map(|i| map.number[i])).collect());
    }
    Ok(Mesh { points, faces, edges })
}

/// 面を平らに広げた図。外から見た向き（裏返しの面では上下が逆）で、外形が反時計回りになる。
struct Map {
    at: Vec<P2>,
    /// 図の点ごとの、メッシュの点の番号。切れ目の上の点は、図に 2 回現れる
    number: Vec<usize>,
    /// 先頭が外形
    loops: Vec<Vec<usize>>,
}

/// 図に写した輪。`turns` は、進む間に曲面を何周したか。
struct Ring {
    at: Vec<P2>,
    number: Vec<usize>,
    turns: i32,
}

impl Ring {
    fn area(&self) -> f64 {
        let n = self.at.len();
        (0..n)
            .map(|i| cross2(self.at[i], self.at[(i + 1) % n]))
            .sum::<f64>()
            / 2.0
    }

    /// `ring` を点 `from` から 1 周した点を足す。始まりの点は、最後にもう一度入る。
    fn follow(&mut self, ring: &Ring, from: usize, by: f64, period: f64) {
        let n = ring.at.len();
        for k in from..=from + n {
            let gone = f64::from(ring.turns) * period * (k / n) as f64;
            let [u, v] = ring.at[k % n];
            self.at.push([u + by + gone, v]);
            self.number.push(ring.number[k % n]);
        }
    }

    fn shifted(mut self, by: f64) -> Ring {
        self.at.iter_mut().for_each(|p| p[0] += by);
        self
    }
}

impl Map {
    fn unrolled(face: &Face, edges: &[Vec<usize>], points: &[P3]) -> Result<Map> {
        let period = face.surface.period();
        let place = |k: usize| {
            let [u, v] = face.surface.uv(points[k]);
            [u, if face.flipped { -v } else { v }]
        };
        let ring = |l: &Vec<crate::topo::Coedge>| {
            let mut number: Vec<usize> = Vec::new();
            for c in l {
                // 要素の終点は次の要素の始点なので、1 つずつ除く
                let path = &edges[c.edge.index()];
                let inner = path.len() - 1;
                match c.forward {
                    true => number.extend(&path[..inner]),
                    false => number.extend(path[1..].iter().rev()),
                }
            }
            let mut at: Vec<P2> = number.iter().map(|&k| place(k)).collect();
            let mut turns = 0;
            if let Some(period) = period {
                let near = |u: f64, last: f64| u - ((u - last) / period).round() * period;
                for i in 1..at.len() {
                    at[i][0] = near(at[i][0], at[i - 1][0]);
                }
                let (first, last) = (at[0][0], at[at.len() - 1][0]);
                turns = ((near(first, last) - first) / period).round() as i32;
            }
            Ring { at, number, turns }
        };
        let (mut around, mut rest): (Vec<Ring>, Vec<Ring>) =
            face.loops.iter().map(ring).partition(|r| r.turns != 0);
        let outer = match (around.pop(), around.pop(), period) {
            (None, ..) => {
                let most = (0..rest.len()).max_by(|&i, &j| rest[i].area().total_cmp(&rest[j].area()));
                rest.swap_remove(most.unwrap_or_default())
            }
            (Some(a), Some(b), Some(period)) if around.is_empty() && a.turns + b.turns == 0 => {
                let (mut low, high) = if a.turns > 0 { (a, b) } else { (b, a) };
                loop {
                    match slit(&low, &high, &rest, period) {
                        Some(ring) => break ring,
                        // 穴がほとんど 1 周していて、まっすぐ届かない。穴を下の縁につないで、そこから見る
                        None => absorb(&mut low, &high, &mut rest, period)
                            .ok_or_else(|| Error::Broken("1 周する面を切り開けません".into()))?,
                    }
                }
            }
            _ => return Err(Error::Broken("1 周する面の縁がそろっていません".into())),
        };
        let mut map = Map {
            at: vec![],
            number: vec![],
            loops: vec![],
        };
        let holes = rest.into_iter().map(|hole| match period {
            None => hole,
            Some(period) => {
                let fits = |k: &f64| {
                    let p = hole.at[0];
                    winds_around(&outer.at, [p[0] + k * period, p[1]])
                };
                let by = [0.0, 1.0, -1.0, 2.0, -2.0].into_iter().find(fits).unwrap_or(0.0);
                hole.shifted(by * period)
            }
        });
        let holes: Vec<Ring> = holes.collect();
        for ring in std::iter::once(outer).chain(holes) {
            let first = map.at.len();
            map.at.extend(ring.at);
            map.number.extend(ring.number);
            map.loops.push((first..map.at.len()).collect());
        }
        Ok(map)
    }
}

/// 1 周する帯を切り開いて 1 つの輪にする。下の縁を 1 周 → 切れ目 → 上の縁を 1 周 → 切れ目。
fn slit(low: &Ring, high: &Ring, holes: &[Ring], period: f64) -> Option<Ring> {
    let walls: Vec<&Ring> = [low, high].into_iter().chain(holes).collect();
    let (i, j, by) = sight(low, high, &walls, period)?;
    let mut out = Ring {
        at: vec![],
        number: vec![],
        turns: 0,
    };
    // 下は右へ、上は左へ 1 周する。始まりの点を、最後にもう一度置く
    out.follow(low, i, 0.0, period);
    out.follow(high, j, by + period, period);
    Some(out)
}

/// 見える所にある穴を 1 つ、下の縁につなぐ。下の縁 → 橋 → 穴を 1 周 → 橋 → 下の縁の続き。
fn absorb(low: &mut Ring, high: &Ring, holes: &mut Vec<Ring>, period: f64) -> Option<()> {
    let walls: Vec<&Ring> = [&*low, high].into_iter().chain(&*holes).collect();
    let found = |(h, hole): (usize, &Ring)| Some((h, sight(low, hole, &walls, period)?));
    let (h, (i, j, by)) = holes.iter().enumerate().find_map(found)?;
    let hole = holes.swap_remove(h);
    let mut out = Ring {
        at: low.at[..=i].to_vec(),
        number: low.number[..=i].to_vec(),
        turns: low.turns,
    };
    out.follow(&hole, j, by, period);
    out.at.extend(&low.at[i..]);
    out.number.extend(&low.number[i..]);
    *low = out;
    Some(())
}

/// 縁 a の点 i から、縁 b の点 j（u を `by` ずらした所）が、どの縁にもさえぎられずに見える組 (i, j, by)。
fn sight(a: &Ring, b: &Ring, walls: &[&Ring], period: f64) -> Option<(usize, usize, f64)> {
    let lap = |i: usize, j: usize| ((a.at[i][0] - b.at[j][0]) / period).round() * period;
    let aside = |i: usize, j: usize| (a.at[i][0] - b.at[j][0] - lap(i, j)).abs();
    let (n, m) = (a.at.len(), b.at.len());
    // a の点ごとに、いちばん横にずれない b の点を試す。どれもだめなら、総当たり
    let nearest = |i: usize| (0..m).min_by(|&j, &k| aside(i, j).total_cmp(&aside(i, k)));
    let straight = (0..n).filter_map(|i| Some((i, nearest(i)?)));
    let mut pairs = straight.chain((0..n).flat_map(|i| (0..m).map(move |j| (i, j))));
    let crosses = |p: P2, q: P2, ring: &Ring| {
        let n = ring.at.len();
        (0..n).any(|i| {
            let (r, mut s) = (ring.at[i], ring.at[(i + 1) % n]);
            if i + 1 == n {
                s[0] += f64::from(ring.turns) * period;
            }
            // 何周目に写したかで、ずれているかもしれない
            [-2.0, -1.0, 0.0, 1.0, 2.0].into_iter().any(|k| {
                let shift = |c: P2| [c[0] + k * period, c[1]];
                segments_cross(p, q, shift(r), shift(s))
            })
        })
    };
    let (i, j) = pairs.find(|&(i, j)| {
        let (p, q) = (a.at[i], [b.at[j][0] + lap(i, j), b.at[j][1]]);
        p[1] < q[1] && !walls.iter().any(|r| crosses(p, q, r))
    })?;
    Some((i, j, lap(i, j)))
}

/// 2 つの線分が、端以外で交わるか触れるか。
fn segments_cross(p: P2, q: P2, r: P2, s: P2) -> bool {
    let turn = |a: P2, b: P2, c: P2| cross2(sub2(b, a), sub2(c, a));
    let (a, b) = (turn(p, q, r), turn(p, q, s));
    let (c, d) = (turn(r, s, p), turn(r, s, q));
    if [p, q].iter().any(|e| *e == r || *e == s) {
        return false;
    }
    a * b <= 0.0 && c * d <= 0.0 && (a != b || c != d)
}

/// 点が輪の中にあるか（横切りの偶奇）。
fn winds_around(ring: &[P2], p: P2) -> bool {
    let n = ring.len();
    let crossed = (0..n).filter(|&i| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossed.count() % 2 == 1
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
fn flip_wide(map: &Map, triangles: &mut [[usize; 3]], widest: f64) {
    let width = |a: usize, b: usize| (map.at[a][0] - map.at[b][0]).abs();
    let turn = |a: usize, b: usize, c: usize| {
        let [a, b, c] = [a, b, c].map(|i| map.at[i]);
        cross2(sub2(b, a), sub2(c, a))
    };
    let mut sides = sides_of(triangles);
    let mut queue: Vec<(usize, usize)> = sides.keys().copied().filter(|&(a, b)| a < b).collect();
    queue.sort_unstable(); // いつも同じメッシュになるように
    while let Some((a, b)) = queue.pop() {
        if width(a, b) <= widest {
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

/// まだ広すぎる辺を、広い順に中点で割る。広い順なら、新しくできる辺は必ず元の半分より狭い。
fn split_wide(
    map: &mut Map,
    triangles: &mut Vec<[usize; 3]>,
    widest: f64,
    face: &Face,
    points: &mut Vec<P3>,
) {
    let mut sides = sides_of(triangles);
    let key = |at: &[P2], a: usize, b: usize| {
        let width = (at[a][0] - at[b][0]).abs();
        (width > widest * (1.0 + 1e-9)).then(|| (width.to_bits(), a.min(b), a.max(b)))
    };
    let all = sides.keys().filter_map(|&(a, b)| key(&map.at, a, b));
    let mut queue: BTreeSet<(u64, usize, usize)> = all.collect();
    while let Some((_, a, b)) = queue.pop_last() {
        let (Some(&i), Some(&j)) = (sides.get(&(a, b)), sides.get(&(b, a))) else {
            continue; // 縁の辺。隣の面と分け方をそろえてある
        };
        let m = map.at.len();
        let [p, q] = [map.at[a], map.at[b]];
        let middle = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        map.at.push(middle);
        map.number.push(points.len());
        points.push(
            face.surface
                .point([middle[0], if face.flipped { -middle[1] } else { middle[1] }]),
        );
        for (t, from, to) in [(i, a, b), (j, b, a)] {
            let c = opposite(triangles[t], a, b);
            sides.remove(&(from, to));
            triangles[t] = [from, m, c];
            triangles.push([m, to, c]);
            put(&mut sides, triangles[t], t);
            put(&mut sides, [m, to, c], triangles.len() - 1);
            queue.extend(key(&map.at, m, c));
        }
        queue.extend(key(&map.at, a, m));
        queue.extend(key(&map.at, m, b));
    }
}
