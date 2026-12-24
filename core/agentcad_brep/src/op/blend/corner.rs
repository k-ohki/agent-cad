//! 段 2: 頂点ごとに、線の行き先と、帯の端をつなぐ線を決める。
//!
//! 決まりは 2 つだけ。
//!
//! 1. 面の角ごとに、そこで隣り合う 2 本の線（触れる線か、残すエッジ）が出会う点を求める。それが新しい頂点になる
//! 2. 帯の端は、頂点に集まる帯の数で決まる
//!
//! | 帯の数 | 帯の端 |
//! |---|---|
//! | 1 | 帯が、行き止まりの面とぶつかる線 |
//! | 2 | なめらかに続くなら、共通の断面（円弧か線分）。折れていれば、2 つの帯がぶつかる線 |
//! | 3 | 3 つの面に触れる球を置き、帯ごとに断面で終わる |

use super::band::{settle, Band, Wall};
use super::{Bench, End, Kind, Seam};
use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::{Curve, Sphere, Surface};
use crate::math::*;
use crate::topo::{Coedge, EdgeId, FaceId, VertexId};

/// 頂点での、面の角: 入ってくる線と、出ていく線。
struct Corner {
    face: FaceId,
    lines: [End; 2],
    is_picked: [bool; 2],
}

pub fn turn(bench: &mut Bench) -> Result<()> {
    let mut at: Vec<Vec<Corner>> = Vec::new();
    at.resize_with(bench.body.vertices().len(), Vec::new);
    for (i, face) in bench.body.faces().iter().enumerate() {
        for l in &face.loops {
            for (k, &c) in l.iter().enumerate() {
                let next = l[(k + 1) % l.len()];
                let line = |c: Coedge, end: usize| End {
                    edge: c.edge,
                    side: usize::from(!c.forward && bench.bands.contains_key(&c.edge)),
                    end: if c.forward { end } else { 1 - end },
                };
                at[bench.body.ends(c)[1].index()].push(Corner {
                    face: FaceId(i as u32),
                    lines: [line(c, 1), line(next, 0)],
                    is_picked: [c.edge, next.edge].map(|e| bench.bands.contains_key(&e)),
                });
            }
        }
    }
    for (v, corners) in at.into_iter().enumerate() {
        if corners.iter().any(|c| c.is_picked.contains(&true)) {
            around(bench, VertexId(v as u32), &corners)?;
        }
    }
    Ok(())
}

fn around(bench: &mut Bench, v: VertexId, corners: &[Corner]) -> Result<()> {
    let from = bench.body.vertex(v);
    for corner in corners.iter().filter(|c| c.is_picked.contains(&true)) {
        let p = meeting(bench, corner, from)?;
        for line in corner.lines {
            let t = parameter(bench, line, p);
            match bench.moved.get(&line) {
                // 残すエッジの端は、両側の面から 1 回ずつ決まる
                Some(&(_, n)) if distance(bench.draft.vertices[n.index()], p) < JOINT => {}
                Some(_) => return Err(Error::Unsupported("角で、2 つの丸みの高さが合わない形")),
                None => {
                    let near = |q: &P3| distance(*q, p) < TOLERANCE;
                    let there = bench.draft.vertices.iter().position(near);
                    let n = there.map_or_else(|| bench.draft.vertex(p), |n| VertexId(n as u32));
                    bench.moved.insert(line, (t, n));
                }
            }
        }
    }
    // 帯ごとの、頂点の側の端（1 周するエッジは、始点と終点の 2 回出てくるが、帯の端は無い）
    let mut ends: Vec<(EdgeId, usize)> = Vec::new();
    for corner in corners {
        for (line, _) in corner.lines.iter().zip(corner.is_picked).filter(|l| l.1) {
            if !ends.contains(&(line.edge, line.end)) {
                ends.push((line.edge, line.end));
            }
        }
    }
    let is_ring = |&(e, _): &(EdgeId, usize)| {
        let ends = bench.body.edge(e).ends;
        ends[0] == ends[1]
    };
    match ends[..] {
        [a, b] if a.0 == b.0 && is_ring(&a) => Ok(()),
        [one] => {
            let stop = corners.iter().find(|c| !c.is_picked.contains(&true));
            let stop = stop.ok_or(Error::Unsupported("行き止まりの面が無い角"))?;
            let wall = bench.body.faces()[stop.face.index()].surface.clone();
            let curves = crossing(bench, one, &wall, from)?;
            seam(bench, one, curves, from).map(|_| ())
        }
        [one, two] => {
            let curves = match section(bench, one).filter(|_| continues(bench, one, two)) {
                Some(curve) => vec![curve],
                None => {
                    let other = bench.bands[&two.0].surface.clone();
                    crossing(bench, one, &other, from)?
                }
            };
            seam(bench, one, curves, from).map(|_| ())
        }
        [_, _, _] if corners.len() == 3 => ball(bench, &ends, corners, from),
        _ => Err(Error::Unsupported("4 本以上のエッジが集まる角の丸み")),
    }
}

/// 線の曲線と、元の端のパラメータ。
fn line<'a>(bench: &'a Bench, l: End) -> (&'a Curve, f64) {
    let edge = bench.body.edge(l.edge);
    let t = [edge.range.0, edge.range.1][l.end];
    match bench.bands.get(&l.edge) {
        Some(band) => (&band.contacts[l.side], t),
        None => (&edge.curve, t),
    }
}

/// 点 p のパラメータ。1 周する曲線では、元の端に近いほうの値。
fn parameter(bench: &Bench, l: End, p: P3) -> f64 {
    let (curve, end) = line(bench, l);
    if distance(curve.point(end), p) < TOLERANCE * 0.5 {
        return end;
    }
    let t = curve.parameter(p);
    match curve.is_periodic() {
        true => t + ((end - t) / std::f64::consts::TAU).round() * std::f64::consts::TAU,
        false => t,
    }
}

/// 面の角で、2 本の線が出会う点。
fn meeting(bench: &Bench, corner: &Corner, from: P3) -> Result<P3> {
    let lines = corner.lines.map(|l| line(bench, l));
    // なめらかに続く所では、線は接していて交点を求めにくい。元の端どうしが、もう出会っている
    for (k, (curve, t)) in lines.iter().enumerate().filter(|(k, _)| corner.is_picked[*k]) {
        let (p, other) = (curve.point(*t), lines[1 - k].0);
        if distance(other.point(other.parameter(p)), p) < TOLERANCE * 0.5 {
            return Ok(p);
        }
    }
    let at = lines[0].0.meets(lines[1].0).into_iter();
    let nearest = at.min_by(|&p, &q| distance(p, from).total_cmp(&distance(q, from)));
    nearest.ok_or(Error::Unsupported("丸みが、隣のエッジに届かない形"))
}

/// 帯の端の、両側の点。
fn sides(bench: &Bench, (edge, end): (EdgeId, usize)) -> [VertexId; 2] {
    [0, 1].map(|side| bench.moved[&End { edge, side, end }].1)
}

/// 帯と、相手の面のぶつかる線。
fn crossing(bench: &Bench, one: (EdgeId, usize), other: &Surface, from: P3) -> Result<Vec<Curve>> {
    let band = &bench.bands[&one.0];
    let far = |v: VertexId| distance(bench.draft.vertices[v.index()], from);
    let reach = 3.0 * sides(bench, one).map(far).into_iter().fold(band.size, f64::max);
    match meet(&band.surface, other, Near { center: from, reach })? {
        Meet::Along(curves) => Ok(curves),
        Meet::Same { .. } => Err(Error::Unsupported("帯が、行き止まりの面と重なる形")),
    }
}

/// 帯の端を、候補の線のうち、両側の点を通るもので作る。
fn seam(bench: &mut Bench, one: (EdgeId, usize), curves: Vec<Curve>, from: P3) -> Result<usize> {
    let ends = sides(bench, one);
    let [p, q] = ends.map(|v| bench.draft.vertices[v.index()]);
    let on = |c: &Curve, p: P3| distance(c.point(c.parameter(p)), p) < JOINT;
    let mut best: Option<(f64, Curve, (f64, f64))> = None;
    for curve in curves.into_iter().filter(|c| on(c, p) && on(c, q)) {
        let (a, b) = (curve.parameter(p), curve.parameter(q));
        let turn = std::f64::consts::TAU;
        let ways = match curve.is_periodic() {
            true if b > a => vec![(a, b), (a, b - turn)],
            true => vec![(a, b), (a, b + turn)],
            false => vec![(a, b)],
        };
        // 1 周する線では、元の角に近いほうを回る
        for range in ways {
            let off = distance(curve.point((range.0 + range.1) / 2.0), from);
            if best.as_ref().is_none_or(|b| off < b.0) {
                best = Some((off, curve.clone(), range));
            }
        }
    }
    let (_, curve, range) = best.ok_or(Error::Unsupported("帯の端がつながらない形"))?;
    bench.seams.push(Seam { curve, range, ends });
    Ok(bench.seams.len() - 1)
}

/// 頂点での、帯の断面（丸みなら円、面取りなら直線）。
fn section(bench: &Bench, one: (EdgeId, usize)) -> Option<Curve> {
    let band = &bench.bands[&one.0];
    let edge = bench.body.edge(one.0);
    let t = [edge.range.0, edge.range.1][one.1];
    let [p, q] = [0, 1].map(|k| band.contacts[k].point(t));
    match band.kind {
        Kind::Chamfer => Some(Curve::Line {
            origin: p,
            direction: unit(sub(q, p)),
        }),
        Kind::Round => {
            let center = along(p, band.surface.normal(p), -band.size);
            arc(center, band.size, p, q)
        }
    }
}

/// p と q を通る円。
fn arc(center: P3, radius: f64, p: P3, q: P3) -> Option<Curve> {
    let x = unit(sub(p, center));
    let y = along(sub(q, center), x, -dot(sub(q, center), x));
    (norm(y) > TOLERANCE).then(|| Curve::circle(&Frame::new(center, x, unit(y)), radius))
}

/// 2 本のエッジがなめらかにつながり、帯の断面も同じか。
fn continues(bench: &Bench, one: (EdgeId, usize), two: (EdgeId, usize)) -> bool {
    let at = |(e, end): (EdgeId, usize)| {
        let edge = bench.body.edge(e);
        let t = [edge.range.0, edge.range.1][end];
        let band: &Band = &bench.bands[&e];
        (
            unit(edge.curve.velocity(t)),
            [0, 1].map(|k| band.contacts[k].point(t)),
        )
    };
    let ((d, [p, q]), (e, [r, s])) = (at(one), at(two));
    let same = |a: P3, b: P3| distance(a, b) < TOLERANCE;
    norm(cross(d, e)) < 1e-6 && (same(p, r) && same(q, s) || same(p, s) && same(q, r))
}

/// 3 本が集まる角: 3 つの面に触れる球。
fn ball(bench: &mut Bench, ends: &[(EdgeId, usize)], corners: &[Corner], from: P3) -> Result<()> {
    let bands: Vec<&Band> = ends.iter().map(|e| &bench.bands[&e.0]).collect();
    let (first, size) = (bands[0], bands[0].size);
    if first.kind == Kind::Chamfer {
        return Err(Error::Unsupported("3 本が集まる角の面取り"));
    }
    if bands.iter().any(|b| b.convex != first.convex) {
        return Err(Error::Unsupported(
            "出っ張ったエッジとへこんだエッジが集まる角の丸み",
        ));
    }
    let offset = if first.convex { -size } else { size };
    let flipped = !first.convex;
    let walls = [0, 1, 2].map(|k| Wall::of(bench.body, corners[k].face));
    let start = along(
        from,
        walls.iter().fold([0.0; 3], |n, w| add(n, w.near(from).1)),
        offset,
    );
    let center = settle(start, |q| {
        walls.map(|w| {
            let (h, n) = w.near(q);
            (h - offset, n)
        })
    });
    let center = center.ok_or(Error::Unsupported("3 つの面に触れる球が置けない角"))?;
    let mut seams = Vec::new();
    for &end in ends {
        let [p, q] = sides(bench, end).map(|v| bench.draft.vertices[v.index()]);
        let curve = arc(center, size, p, q).ok_or(Error::Unsupported("帯の端がつながらない形"))?;
        seams.push(seam(bench, end, vec![curve], from)?);
    }
    bench
        .balls
        .push((Surface::Sphere(Sphere::new(center, size)), flipped, seams));
    Ok(())
}
