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
//! | 2 | なめらかに続くなら、共通の断面（円弧か線分。[`joint`]）。折れていれば、2 つの帯がぶつかる線 |
//! | 3 以上 | 丸みは、全部の面に触れる球を置き、帯ごとに断面で終わる。面取りは、全部の帯が 1 点で出会う |
//!
//! 出会う点が決まりどおりに求まらない形が 2 つあり、帯の端をもう 1 本の線でつなぎ足す。
//!
//! - 追い越し（[`Overrun`]）。触れる線が、隣の短いエッジ（角の丸みの弧など）を追い越す。そのエッジは消えて、その先のエッジに届く
//! - 段違い（[`Step`]）。2 つの帯の触れる高さが、残すエッジの上でそろわない。低いほうの触れる線は、高いほうの帯にぶつかって終わる

use super::band::{settle, Band, Wall};
use super::{Bench, End, Kind, Seam};
use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::{Crossings, Curve, Sphere, Surface};
use crate::math::*;
use crate::topo::{Coedge, EdgeId, FaceId, VertexId};

/// 頂点での、面の角: 入ってくる線と、出ていく線。
struct Corner {
    face: FaceId,
    lines: [End; 2],
    is_picked: [bool; 2],
}

/// 触れる線が、隣の短いエッジを追い越す所。
///
/// ```text
///        next                  next
///     w ──────             q ──────
///   K ╱ │ V        →         ┊
///    │  │        触れる線 ───┘   (K は消え、V は帯の高さまで縮む)
/// ```
struct Overrun {
    contact: End,
    skipped: EdgeId,
    /// 追い越した先で、触れる線が出会うエッジと、2 つの面の間で縮むエッジ
    next: End,
    upright: End,
    /// `next` と `upright` の間の面
    beyond: FaceId,
    /// `next` の上の点と、`upright` の上の点
    at: [P3; 2],
}

/// 2 つの帯の触れる高さが、残すエッジの上でそろわない所。
struct Step {
    /// 低いほうの触れる線と、その面
    contact: End,
    wall: FaceId,
    /// 高いほうの帯
    over: EdgeId,
    /// 低いほうの触れる線が、高いほうの帯にぶつかる点
    at: P3,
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
    // 帯ごとの、頂点の側の端（1 周するエッジは、始点と終点の 2 回出てくるが、帯の端は無い）
    let mut ends: Vec<(EdgeId, usize)> = Vec::new();
    for corner in corners {
        for (line, _) in corner.lines.iter().zip(corner.is_picked).filter(|l| l.1) {
            if !ends.contains(&(line.edge, line.end)) {
                ends.push((line.edge, line.end));
            }
        }
    }
    let picked = || corners.iter().filter(|c| c.is_picked.contains(&true));
    // 線の行き先が、つなぎ目の断面だけで決まる
    if let [one, two] = ends[..] {
        if let Some(joint) = joint(bench, [one, two], &picked().collect::<Vec<_>>(), from) {
            for (corner, p) in picked().zip(joint.feet) {
                for line in corner.lines {
                    settle_end(bench, line, p)?;
                }
            }
            return seam(bench, sides(bench, one), vec![joint.section], from).map(|_| ());
        }
    }
    // 先に点を全部求めてから、頂点を作る
    let (mut points, mut overrun) = (Vec::new(), None);
    for corner in picked() {
        let found = match ends.len() {
            1 => overtaking(bench, corner, from)?,
            _ => None,
        };
        points.push(match &found {
            Some(o) => o.at[0],
            None => meeting(bench, corner, from)?,
        });
        overrun = overrun.or(found);
    }
    let step = match ends.len() {
        2 => uneven(bench, &picked().collect::<Vec<_>>(), &points, from)?,
        _ => None,
    };
    for (corner, p) in picked().zip(points) {
        for line in corner.lines {
            match (&overrun, &step) {
                (Some(o), _) if line.edge == o.skipped => {}
                (_, Some(s)) if line == s.contact => settle_end(bench, line, s.at)?,
                // 残すエッジは、高いほうの帯まで縮む
                (_, Some(s)) if corner.face == s.wall && line.edge != s.contact.edge => {}
                _ => settle_end(bench, line, p)?,
            }
        }
    }
    if let Some(o) = &overrun {
        settle_end(bench, o.next, o.at[0])?;
        settle_end(bench, o.upright, o.at[1])?;
        bench.gone.push(o.skipped);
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
            let ends = sides(bench, one);
            let Some(o) = overrun else {
                let wall = bench.body.faces()[stop.face.index()].surface.clone();
                let curves = crossing(bench, one, &wall, from)?;
                return seam(bench, ends, curves, from).map(|_| ());
            };
            // 行き止まりの面を渡り、縮んだエッジで折れて、その先の面を渡る
            let bend = bench.moved[&o.upright].1;
            let start = ends[1 - o.contact.side];
            run_out(bench, one, stop.face, [start, bend], from)?;
            run_out(bench, one, o.beyond, [bend, ends[o.contact.side]], from)
        }
        [one, two] => {
            if let Some(s) = step {
                // 高いほうの帯の端は、低いほうの帯と、その面との 2 本になる
                let (low, high) = if one.0 == s.over { (two, one) } else { (one, two) };
                let other = bench.bands[&s.over].surface.clone();
                let curves = crossing(bench, low, &other, from)?;
                seam(bench, sides(bench, low), curves, from)?;
                let foot = bench.moved[&s.contact].1;
                let top = sides(bench, high)
                    .into_iter()
                    .find(|&v| !sides(bench, low).contains(&v));
                let top = top.ok_or(Error::Unsupported("帯の端がつながらない形"))?;
                return run_out(bench, high, s.wall, [foot, top], from);
            }
            let other = bench.bands[&two.0].surface.clone();
            let curves = crossing(bench, one, &other, from)?;
            seam(bench, sides(bench, one), curves, from).map(|_| ())
        }
        _ if corners.len() != ends.len() => {
            Err(Error::Unsupported("4 本以上集まるエッジの一部だけを丸める角"))
        }
        _ => match bench.bands[&ends[0].0].kind {
            Kind::Round => ball(bench, &ends, corners, from),
            Kind::Chamfer => peak(bench, &ends, corners, from),
        },
    }
}

/// 線の端を p に決める。
fn settle_end(bench: &mut Bench, line: End, p: P3) -> Result<()> {
    let t = parameter(bench, line, p);
    match bench.moved.get(&line) {
        // 残すエッジの端は、両側の面から 1 回ずつ決まる
        Some(&(_, n)) if distance(bench.draft.vertices[n.index()], p) < JOINT => {}
        Some(_) => return Err(Error::Unsupported("角で、2 つの丸みの高さが合わない形")),
        None => {
            let n = bench.vertex(p);
            bench.moved.insert(line, (t, n));
        }
    }
    Ok(())
}

/// 折れながらつなぐ帯の端の、1 本分。短いほうを回る。
fn run_out(
    bench: &mut Bench,
    one: (EdgeId, usize),
    wall: FaceId,
    ends: [VertexId; 2],
    from: P3,
) -> Result<()> {
    let wall = bench.body.faces()[wall.index()].surface.clone();
    let curves = crossing(bench, one, &wall, from)?;
    let [p, q] = ends.map(|v| bench.draft.vertices[v.index()]);
    seam(bench, ends, curves, scale(add(p, q), 0.5)).map(|_| ())
}

/// 元のエッジの端 `l` から見て、点 p がどこまで進んだ所にあるか（反対の端で 1）。
fn progress(bench: &Bench, l: End, p: P3) -> f64 {
    let edge = bench.body.edge(l.edge);
    let ends = [edge.range.0, edge.range.1];
    let (near, far) = (ends[l.end], ends[1 - l.end]);
    (parameter(bench, l, p) - near) / (far - near)
}

/// 曲線の上の、曲面を通る点。
fn piercing(surface: &Surface, curve: &Curve) -> Vec<P3> {
    match surface.crossings(curve) {
        Crossings::At(at) => at.into_iter().map(|t| curve.point(t)).collect(),
        Crossings::Within => vec![],
    }
}

/// 触れる線が、隣のエッジを追い越していれば、その先で出会う所。
fn overtaking(bench: &Bench, corner: &Corner, from: P3) -> Result<Option<Overrun>> {
    let k = match corner.is_picked {
        [true, false] => 1,
        [false, true] => 0,
        _ => return Ok(None),
    };
    let (contact, skipped) = (corner.lines[1 - k], corner.lines[k]);
    let own = line(bench, contact).0;
    let reached = own.meets(line(bench, skipped).0).into_iter();
    let reached: Vec<f64> = reached.map(|p| progress(bench, skipped, p)).collect();
    if reached.iter().any(|s| (-1e-6..=1.0 + 1e-6).contains(s)) || !reached.iter().any(|&s| s > 1.0) {
        return Ok(None);
    }
    // 追い越したエッジの先の頂点に、ちょうど 3 本が集まっているか
    let far = bench.body.edge(skipped.edge).ends[1 - skipped.end];
    let around = |l: &[Coedge]| -> Vec<[End; 2]> {
        let end = |c: Coedge, end: usize| End {
            edge: c.edge,
            side: 0,
            end: if c.forward { end } else { 1 - end },
        };
        let pairs = (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()]));
        let here = pairs.filter(|&(c, _)| bench.body.ends(c)[1] == far);
        here.map(|(c, d)| [end(c, 1), end(d, 0)]).collect()
    };
    let faces = bench.body.faces().iter().enumerate();
    let turns: Vec<(FaceId, [End; 2])> = faces
        .flat_map(|(i, f)| {
            f.loops
                .iter()
                .flat_map(|l| around(l))
                .map(move |t| (FaceId(i as u32), t))
        })
        .collect();
    let beside = |face: FaceId| {
        let turn = turns.iter().find(|t| t.0 == face)?;
        turn.1.into_iter().find(|l| l.edge != skipped.edge)
    };
    let beyond = turns.iter().find(|t| t.1.iter().all(|l| l.edge != skipped.edge));
    let (Some(next), Some(&(beyond, pair)), 3) = (beside(corner.face), beyond, turns.len()) else {
        return Ok(None);
    };
    let Some(upright) = pair.into_iter().find(|l| *l != next) else {
        return Ok(None);
    };
    if [next, upright].iter().any(|l| bench.bands.contains_key(&l.edge)) {
        return Ok(None);
    }
    let nearest = |points: Vec<P3>, l: End| {
        let inside = points
            .into_iter()
            .filter(|&p| (0.0..1.0).contains(&progress(bench, l, p)));
        inside.min_by(|&p, &q| distance(p, from).total_cmp(&distance(q, from)))
    };
    let at = nearest(own.meets(line(bench, next).0), next);
    let bend = nearest(
        piercing(&bench.bands[&contact.edge].surface, line(bench, upright).0),
        upright,
    );
    Ok(at.zip(bend).map(|(p, q)| Overrun {
        contact,
        skipped: skipped.edge,
        next,
        upright,
        beyond,
        at: [p, q],
    }))
}

/// 2 つの帯の触れる線が、残す 1 本のエッジの違う高さに着くか。
fn uneven(bench: &Bench, corners: &[&Corner], points: &[P3], from: P3) -> Result<Option<Step>> {
    // (残すエッジ, 触れる線, 面, 点)
    let reaches: Vec<(End, End, FaceId, P3)> = corners
        .iter()
        .zip(points)
        .filter_map(|(c, &p)| match c.is_picked {
            [true, false] => Some((c.lines[1], c.lines[0], c.face, p)),
            [false, true] => Some((c.lines[0], c.lines[1], c.face, p)),
            _ => None,
        })
        .collect();
    let [a, b] = reaches[..] else { return Ok(None) };
    if a.0 != b.0 || distance(a.3, b.3) < JOINT {
        return Ok(None);
    }
    let is_lower = progress(bench, a.0, a.3) < progress(bench, b.0, b.3);
    let (low, high) = if is_lower { (a, b) } else { (b, a) };
    let over = high.1.edge;
    let at = piercing(&bench.bands[&over].surface, line(bench, low.1).0).into_iter();
    let at = at.min_by(|&p, &q| distance(p, from).total_cmp(&distance(q, from)));
    let at = at.ok_or(Error::Unsupported("角で、2 つの丸みの高さが合わない形"))?;
    Ok(Some(Step {
        contact: low.1,
        wall: low.2,
        over,
        at,
    }))
}

/// 線の曲線と、元の端のパラメータ。
fn line<'a>(bench: &'a Bench, l: End) -> (&'a Curve, f64) {
    let edge = bench.body.edge(l.edge);
    let t = [edge.range.0, edge.range.1][l.end];
    match bench.bands.get(&l.edge) {
        Some(band) => (&band.contacts[l.side], band.end(l.side, l.end)),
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
    let ends = lines.map(|(curve, t)| curve.point(t));
    // なめらかに続く所では、線は接していて交点を求めにくい。元の端どうしが、もう出会っている。
    // 相手の線に近いだけでは足りない: ごくわずかに折れる所でも、端は相手の線のすぐそばにあるが、出会う点は線に沿ってずれている
    if corner.is_picked == [true; 2] && distance(ends[0], ends[1]) < TOLERANCE * 0.5 {
        return Ok(ends[0]);
    }
    for k in [0, 1] {
        let (p, other) = (ends[k], lines[1 - k].0);
        let is_on = distance(other.point(other.parameter(p)), p) < TOLERANCE * 0.5;
        if corner.is_picked[k] && !corner.is_picked[1 - k] && is_on {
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

/// 帯の端を、候補の線のうち、両端の点を通るもので作る。1 周する線では、`beside` に近いほうを回る。
fn seam(bench: &mut Bench, ends: [VertexId; 2], curves: Vec<Curve>, beside: P3) -> Result<usize> {
    let [p, q] = ends.map(|v| bench.draft.vertices[v.index()]);
    let on = |c: &Curve, p: P3| distance(c.point(c.parameter(p)), p) < JOINT;
    let mut best: Option<(f64, Curve, (f64, f64))> = None;
    for curve in curves.into_iter().filter(|c| on(c, p) && on(c, q)) {
        let (a, b) = (curve.parameter(p), curve.parameter(q));
        let turn = std::f64::consts::TAU;
        let ways = match curve.is_periodic() {
            true if b > a => vec![(a, b), (a, b - turn)],
            true => vec![(a, b), (a, b + turn)],
            false => ends_of(&curve, p, a)
                .into_iter()
                .flat_map(|a| ends_of(&curve, q, b).into_iter().map(move |b| (a, b)))
                .collect(),
        };
        for range in ways {
            let off = distance(curve.point((range.0 + range.1) / 2.0), beside);
            if best.as_ref().is_none_or(|b| off < b.0) {
                best = Some((off, curve.clone(), range));
            }
        }
    }
    let (_, curve, range) = best.ok_or(Error::Unsupported("帯の端がつながらない形"))?;
    bench.seams.push(Seam { curve, range, ends });
    Ok(bench.seams.len() - 1)
}

/// 点 p のパラメータの候補。同じくびれから出て戻る線では、くびれは始まりでも終わりでもある。
fn ends_of(curve: &Curve, p: P3, own: f64) -> Vec<f64> {
    match curve {
        Curve::Traced(s) if s.returns() && distance(curve.point(0.0), p) < JOINT => {
            vec![0.0, std::f64::consts::TAU]
        }
        _ => vec![own],
    }
}

/// p と q を通る円。
fn arc(center: P3, radius: f64, p: P3, q: P3) -> Option<Curve> {
    let x = unit(sub(p, center));
    let y = along(sub(q, center), x, -dot(sub(q, center), x));
    (norm(y) > TOLERANCE).then(|| Curve::circle(&Frame::new(center, x, unit(y)), radius))
}

/// なめらかに続く 2 つの帯の、共通の断面。
struct Joint {
    /// 面の角ごとの、触れる点
    feet: Vec<P3>,
    /// 断面の線（丸みなら円、面取りなら直線）
    section: Curve,
}

/// 2 本のエッジがなめらかにつながり、帯も 1 つの断面を分け合うか。
///
/// 丸みでは、球が両方の帯の壁に触れる所が 1 か所ある。それは頂点の真横とは限らない。面が縁に対して傾いていると、球が隣の壁へ移るのは、
/// 足が壁どうしの境のエッジに乗ったときで、頂点からは 半径 × tan(傾き) だけずれている。
///
/// ```text
///   面 ──────V────────    V: 頂点
///        壁  │ 隣の壁     ●: 足が境のエッジに乗る所。2 つの帯は、ここを通る断面でつながる
///       ─────●────────
/// ```
fn joint(bench: &Bench, ends: [(EdgeId, usize); 2], corners: &[&Corner], from: P3) -> Option<Joint> {
    let heading = |(e, end): (EdgeId, usize)| {
        let edge = bench.body.edge(e);
        unit(edge.curve.velocity([edge.range.0, edge.range.1][end]))
    };
    if ends[0].0 == ends[1].0 || norm(cross(heading(ends[0]), heading(ends[1]))) > 1e-6 {
        return None;
    }
    let bands = ends.map(|e| &bench.bands[&e.0]);
    if bands[0].convex != bands[1].convex {
        return None;
    }
    if bands[0].kind == Kind::Chamfer {
        return flat_joint(bench, corners);
    }
    let (size, convex) = (bands[0].size, bands[0].convex);
    let offset = if convex { -size } else { size };
    // 境のエッジに乗る足。境が無ければ（1 つの縁が途中で区切られているだけなら）、頂点の真横
    let border = |c: &&&Corner| c.is_picked != [true; 2];
    let known: Vec<(FaceId, P3)> = match corners.iter().any(|c| border(&c)) {
        true => {
            let on = corners.iter().filter(border);
            on.map(|c| Some((c.face, meeting(bench, c, from).ok()?)))
                .collect::<Option<_>>()?
        }
        false => vec![(corners[0].face, facing(bench, corners[0].lines[0]))],
    };
    let wall = |face: FaceId| Wall::of(bench.body, face);
    let centers: Vec<P3> = known
        .iter()
        .map(|&(face, p)| along(p, wall(face).near(p).1, offset))
        .collect();
    let center = centers[0];
    let is_shared = centers.iter().all(|&c| distance(c, center) < TOLERANCE)
        && ends.iter().flat_map(|e| bench.sides[e.0.index()]).all(|f| {
            // 帯の両側の、どの面にも触れる
            (wall(f).near(center).0 - offset).abs() < TOLERANCE
        });
    if !is_shared {
        return None;
    }
    let foot = |c: &&Corner| match known.iter().find(|k| k.0 == c.face) {
        Some(&(_, p)) => p,
        None => along(center, wall(c.face).near(center).1, -offset),
    };
    let feet: Vec<P3> = corners.iter().map(foot).collect();
    // 2 つの足。境のエッジの両側の角は、同じ点になる
    let other = feet.iter().find(|&&p| distance(p, feet[0]) > TOLERANCE)?;
    let section = arc(center, size, feet[0], *other)?;
    Some(Joint { feet, section })
}

/// 面取りの、なめらかなつなぎ目。どの面でも、2 つの帯の触れる線が同じ点に来ていれば、その 2 点を結ぶ直線になる。
fn flat_joint(bench: &Bench, corners: &[&Corner]) -> Option<Joint> {
    let shared = |c: &&Corner| {
        let picked = c.lines.iter().zip(c.is_picked).filter(|l| l.1);
        let mut at = picked.map(|(&l, _)| facing(bench, l));
        let first = at.next()?;
        at.all(|p| distance(p, first) < TOLERANCE).then_some(first)
    };
    let feet: Vec<P3> = corners.iter().map(shared).collect::<Option<_>>()?;
    let other = feet.iter().find(|&&p| distance(p, feet[0]) > TOLERANCE)?;
    let section = Curve::Line {
        origin: feet[0],
        direction: unit(sub(*other, feet[0])),
    };
    Some(Joint { feet, section })
}

/// 触れる線の、元のエッジの端に向かい合う点。
fn facing(bench: &Bench, l: End) -> P3 {
    let band = &bench.bands[&l.edge];
    band.contacts[l.side].point(band.end(l.side, l.end))
}

/// 面取りの角: 帯どうしが、面の角から出る線でぶつかり、全部が 1 点で出会う。1 本ずつ順に面取りした形と同じになる。
fn peak(bench: &mut Bench, ends: &[(EdgeId, usize)], corners: &[Corner], from: P3) -> Result<()> {
    let bands = ends.iter().map(|e| Wall {
        surface: &bench.bands[&e.0].surface,
        flipped: false,
    });
    let top = shared(&bands.collect::<Vec<_>>(), 0.0, from);
    let top = top.ok_or(Error::Unsupported("面取りの面が 1 点で出会わない角"))?;
    let top = bench.vertex(top);
    for corner in corners {
        let [one, two] = corner.lines;
        let foot = bench.moved[&one].1;
        let other = bench.bands[&two.edge].surface.clone();
        let curves = crossing(bench, (one.edge, one.end), &other, from)?;
        seam(bench, [foot, top], curves, from)?;
    }
    Ok(())
}

/// 丸みの角: 全部の面に触れる球。
fn ball(bench: &mut Bench, ends: &[(EdgeId, usize)], corners: &[Corner], from: P3) -> Result<()> {
    let bands: Vec<&Band> = ends.iter().map(|e| &bench.bands[&e.0]).collect();
    let (convex, size) = (bands[0].convex, bands[0].size);
    if bands.iter().any(|b| b.convex != convex) {
        return Err(Error::Unsupported(
            "出っ張ったエッジとへこんだエッジが 4 本以上集まる角の丸み",
        ));
    }
    let offset = if convex { -size } else { size };
    let walls: Vec<Wall> = corners.iter().map(|c| Wall::of(bench.body, c.face)).collect();
    let center = shared(&walls, offset, from);
    let center = center.ok_or(Error::Unsupported("全部の面に触れる球が置けない角"))?;
    let mut seams = Vec::new();
    for &end in ends {
        let [p, q] = sides(bench, end).map(|v| bench.draft.vertices[v.index()]);
        let curve = arc(center, size, p, q).ok_or(Error::Unsupported("帯の端がつながらない形"))?;
        seams.push(seam(bench, sides(bench, end), vec![curve], from)?);
    }
    bench
        .balls
        .push((Surface::Sphere(Sphere::new(center, size)), !convex, seams));
    Ok(())
}

/// どの面からも高さ `offset` にある点。初めの 3 面で決め、残りの面も同じ高さかを確かめる。
fn shared(walls: &[Wall], offset: f64, from: P3) -> Option<P3> {
    let start = walls[..3].iter().fold([0.0; 3], |n, w| add(n, w.near(from).1));
    let center = settle(along(from, start, offset), |q| {
        [0, 1, 2].map(|k| {
            let (h, n) = walls[k].near(q);
            (h - offset, n)
        })
    })?;
    let fits = |w: &Wall| (w.near(center).0 - offset).abs() < TOLERANCE;
    walls.iter().all(fits).then_some(center)
}
