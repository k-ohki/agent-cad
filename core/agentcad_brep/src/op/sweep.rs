//! スイープ。断面を、平面の上の経路に沿って掃引する。
//!
//! ここで作るのは、線と円弧の経路に、垂直な断面を沿わせる形。スプラインの経路と傾いた断面は [`super::glide`]。
//!
//! 断面の点は、経路を横にずらした線の上を動く（[`crate::geom::mitre`]）。だから、経路の要素 1 つと断面の要素 1 つから、
//! 押し出し（線）か回転（円弧）と同じ曲面が 1 枚できる。区間ごとの立体を作って合わせるのではなく、隣り合う区間が
//! 縁を共有するように、初めから 1 つの立体として組み立てる。
//!
//! ```text
//!   station 0    1       2            縁（rim）は経路の区切りごと、柱（post）は断面の角ごと
//!      ├──step 0─┼─step 1─┤           経路の平面に平行な要素の面は、曲がっても 1 枚の平面なので分けない
//! ```

use std::f64::consts::TAU;

use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::mitre::{Corner, Guide, Mitre};
use crate::geom::section::{is_simple, reversed, Loop, Region, Segment, View};
use crate::geom::{wrap, Curve, Plane, Surface};
use crate::math::*;
use crate::op::glide::glide;
use crate::op::outline::{backward, forward, solid_from, Made, Origin};
use crate::op::{extrude, lapping, revolve};
use crate::topo::{Coedge, Draft, EdgeId, VertexId};

/// 1 続きの立体としては組み立てられない道筋。区間に分ければ作れる（[`lapping`]）。
pub(super) const LAPPING: Error = Error::Unsupported("経路に沿った断面が、自分と重なるか触れ合うスイープ");

/// 断面（平面 `plane`）を、`ground` の上の経路に沿って掃引する。断面は、経路の始点での傾きのまま運ぶ。
pub fn sweep(plane: &Frame, regions: &[Region], ground: &Frame, path: &[Segment]) -> Result<Made> {
    let Some(first) = path.first() else {
        return Err(Error::Invalid("経路がありません"));
    };
    let steps = joined(path)?;
    if path.iter().any(|s| matches!(s, Segment::Spline(_))) {
        return glide(plane, regions, ground, &steps);
    }
    let start = station(ground, first, 0.0)?;
    let Some(view) = facing(plane, &start, regions) else {
        return glide(plane, regions, ground, &steps);
    };
    if let [ring @ Segment::Arc { center, sweep, .. }] = steps.as_slice() {
        if ring.is_ring() {
            // 端の無い円の経路は、回転そのもの
            let hub = ground.point(*center, 0.0);
            let axis = [hub, along(hub, ground.z, sweep.signum())].map(|p| {
                let [x, y, _] = plane.local(p);
                [x, y]
            });
            return revolve::revolve(plane, regions, axis, TAU);
        }
    }
    let wide = spread(regions, &view);
    let is_closed = steps.len() > 1 && is_closed(&steps);
    let routes = match Route::new(ground, steps.clone(), is_closed, wide) {
        // 区間は、端がたまたま始まりに戻っていても、閉じた経路ではない
        Err(LAPPING) => lapping::runs(&steps, is_closed, |part| Route::new(ground, part, false, wide))?,
        route => vec![route?],
    };
    solid_from(regions, |regions, _| {
        lapping::merged(routes.iter().map(|r| r.raise(regions, &view)))
    })
}

/// 経路の要素の上の点に立つ座標系: x は左、y は上、z は進む向き。
fn station(ground: &Frame, step: &Segment, t: f64) -> Result<Frame> {
    let p = step.point(t);
    let [x, y] = Guide::of(step)?.left(p);
    let left = add(scale(ground.x, x), scale(ground.y, y));
    Ok(Frame::new(ground.point(p, 0.0), left, ground.z))
}

/// 断面を、経路の始まりに立って (左へ, 上へ) で見る見方。経路に垂直でなければ `None`。
fn facing(plane: &Frame, start: &Frame, regions: &[Region]) -> Option<View> {
    let flat = |v: P3| [dot(v, start.x), dot(v, start.y)];
    let view = View {
        origin: flat(sub(plane.origin, start.origin)),
        x: flat(plane.x),
        y: flat(plane.y),
    };
    let points = regions.iter().flat_map(|r| r.loops().flatten());
    let is_upright = points
        .flat_map(|s| [0.0, 0.3, 0.6].map(|t| start.local(plane.point(s.point(t), 0.0))[2]))
        .all(|ahead| ahead.abs() < TOLERANCE / 2.0);
    is_upright.then_some(view)
}

/// 断面の、左右の広がり（いちばん右, いちばん左）。
fn spread(regions: &[Region], view: &View) -> [f64; 2] {
    let mut out = [f64::INFINITY, f64::NEG_INFINITY];
    for s in regions.iter().flat_map(|r| &r.outer) {
        let s = s.seen(view);
        let mut at = vec![s.point(0.0)[0], s.point(1.0)[0]];
        if let Segment::Spline(chain) = &s {
            at.extend(chain.turns([1.0, 0.0]).into_iter().map(|x| chain.point(x)[0]));
        }
        if let Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } = s
        {
            let reaches = |t: f64| ((t - start) * sweep.signum()).rem_euclid(TAU) <= sweep.abs();
            at.extend([(0.0, 1.0), (TAU / 2.0, -1.0)].map(|(t, side)| match reaches(t) {
                true => center[0] + side * radius,
                false => at[0],
            }));
        }
        for a in at {
            out = [out[0].min(a), out[1].max(a)];
        }
    }
    out
}

/// まっすぐ続く線どうし・同じ円の円弧どうしをつないだ経路。閉じた経路では、始まりをまたいでもつなぐ。
pub(super) fn joined(path: &[Segment]) -> Result<Vec<Segment>> {
    if path
        .iter()
        .any(|s| distance2(s.point(0.0), s.point(0.5)) < TOLERANCE)
    {
        return Err(Error::Invalid("経路に長さが 0 の要素があります"));
    }
    let mut out: Vec<Segment> = Vec::new();
    for s in path {
        let both = out.last().and_then(|last| extended(last, s));
        out.truncate(out.len() - usize::from(both.is_some()));
        out.push(both.unwrap_or_else(|| s.clone()));
    }
    if out.len() > 1 && is_closed(&out) {
        if let Some(both) = extended(&out[out.len() - 1], &out[0]) {
            out[0] = both;
            out.pop();
        }
    }
    Ok(out)
}

fn is_closed(steps: &[Segment]) -> bool {
    distance2(steps[0].point(0.0), steps[steps.len() - 1].point(1.0)) < TOLERANCE
}

/// b が a の続きなら、1 本にしたもの。
fn extended(a: &Segment, b: &Segment) -> Option<Segment> {
    const SAME: f64 = TOLERANCE * 1e-3;
    if distance2(a.point(1.0), b.point(0.0)) > SAME {
        return None;
    }
    match (a, b) {
        (&Segment::Line { start, end }, &Segment::Line { end: last, .. }) => {
            let (d, e) = (sub2(end, start), sub2(last, start));
            let off = cross2(d, e) / distance2(start, last);
            let ahead = d[0] * (e[0] - d[0]) + d[1] * (e[1] - d[1]);
            (off.abs() < SAME && ahead > 0.0).then_some(Segment::Line { start, end: last })
        }
        (
            &Segment::Arc {
                center,
                radius,
                start,
                sweep,
            },
            &Segment::Arc {
                center: c,
                radius: r,
                sweep: more,
                ..
            },
        ) => {
            let total = sweep + more;
            let same = distance2(center, c) < SAME && (radius - r).abs() < SAME && sweep * more > 0.0;
            (same && total.abs() <= TAU + 1e-9).then_some(Segment::Arc {
                center,
                radius,
                start,
                sweep: total.clamp(-TAU, TAU),
            })
        }
        _ => None,
    }
}

/// 経路の区切り。
#[derive(Clone, Debug)]
enum Joint {
    /// 端と、なめらかなつなぎ目。断面がそのまま縁になる
    Square(Frame),
    Corner(Corner),
}

/// 掃引する道筋。
struct Route<'a> {
    ground: &'a Frame,
    steps: Vec<Segment>,
    guides: Vec<Guide>,
    /// `steps[k]` の始まりが `joints[k]`、終わりが `joints[k + 1]`。閉じた経路では、最後の次は最初
    joints: Vec<Joint>,
    is_closed: bool,
}

impl<'a> Route<'a> {
    fn new(
        ground: &'a Frame,
        steps: Vec<Segment>,
        is_closed: bool,
        [right, left]: [f64; 2],
    ) -> Result<Route<'a>> {
        let n = steps.len();
        let guides: Vec<Guide> = steps.iter().map(Guide::of).collect::<Result<_>>()?;
        let reach = right.abs().max(left.abs());
        let joint = |k: usize| {
            let (before, after) = ((k + n - 1) % n, k % n);
            if !is_closed && (k == 0 || k == n) {
                let (step, t) = if k == 0 { (0, 0.0) } else { (n - 1, 1.0) };
                return Ok(Joint::Square(station(ground, &steps[step], t)?));
            }
            let at = steps[after].point(0.0);
            let [l, m] = [before, after].map(|i| guides[i].left(at));
            let (sine, cosine) = (cross2(l, m), l[0] * m[0] + l[1] * m[1]);
            if cosine > 0.0 && sine.abs() * reach < TOLERANCE / 2.0 {
                return Ok(Joint::Square(station(ground, &steps[after], 0.0)?));
            }
            // 折れ角の半分の余弦が 0.05 = 折り返しまで約 6°
            if cosine < 2.0 * 0.05 * 0.05 - 1.0 {
                return Err(Error::Invalid(
                    "経路の角が鋭すぎます（折り返しに近い角は作れません）",
                ));
            }
            Ok(Joint::Corner(Corner::new(guides[before], guides[after], at)))
        };
        let count = if is_closed { n } else { n + 1 };
        let joints = (0..count).map(joint).collect::<Result<_>>()?;
        let route = Route {
            ground,
            steps,
            guides,
            joints,
            is_closed,
        };
        route.check([right, left])?;
        Ok(route)
    }

    /// 断面が通る帯が、裏返らず、自分と重ならないこと。
    fn check(&self, [right, left]: [f64; 2]) -> Result<()> {
        let tight = |g: &Guide| match *g {
            Guide::Line { .. } => false,
            Guide::Arc { radius, side, .. } => {
                [right, left].iter().any(|a| radius - side * a < 10.0 * TOLERANCE)
            }
        };
        if self.guides.iter().any(tight) {
            return Err(Error::Invalid("経路の曲がりが、断面の幅に対して急すぎます"));
        }
        let ends = |k: usize| {
            let at = |a: f64| self.over(k, a);
            Ok(Segment::Line {
                start: at(left)?,
                end: at(right)?,
            })
        };
        let (outer, inner) = (self.shifted(right)?, reversed(&self.shifted(left)?));
        let band = match self.is_closed {
            true => vec![outer, inner],
            false => {
                let n = self.steps.len();
                let across = |s: Segment| reversed(&vec![s]);
                vec![[outer, across(ends(n)?), inner, vec![ends(0)?]].concat()]
            }
        };
        let regions: Vec<Region> = band
            .into_iter()
            .map(|outer| Region { outer, holes: vec![] })
            .collect();
        match is_simple(&regions) {
            true => Ok(()),
            false => Err(LAPPING),
        }
    }

    /// k 番目の区切りでの、左へ a ずれた点。
    fn over(&self, k: usize, a: f64) -> Result<P2> {
        match &self.joints[k % self.joints.len()] {
            Joint::Square(f) => {
                let [x, y, _] = self.ground.local(along(f.origin, f.x, a));
                Ok([x, y])
            }
            Joint::Corner(c) => c
                .point(a)
                .ok_or(Error::Unsupported("円弧どうしが急に折れる角のあるスイープ")),
        }
    }

    /// 左へ a ずらした経路。角では、前後の線が出会う所まで伸び縮みする。
    fn shifted(&self, a: f64) -> Result<Vec<Segment>> {
        let short = || Error::Invalid("経路の角のそばの要素が、断面の幅に対して短すぎます");
        let shift = |(k, step): (usize, &Segment)| {
            let (from, to) = (self.over(k, a)?, self.over(k + 1, a)?);
            match *step {
                Segment::Line { start, end } => {
                    let (d, e) = (sub2(end, start), sub2(to, from));
                    match d[0] * e[0] + d[1] * e[1] > 10.0 * TOLERANCE * distance2(start, end) {
                        true => Ok(Segment::Line { start: from, end: to }),
                        false => Err(short()),
                    }
                }
                Segment::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => {
                    let near = |p: P2, t: f64| {
                        let d = sub2(p, center);
                        t + wrap(d[1].atan2(d[0]) - t)
                    };
                    let (first, last) = (near(from, start), near(to, start + sweep));
                    match (last - first) * sweep.signum() * radius > 10.0 * TOLERANCE {
                        true => Ok(Segment::Arc {
                            center,
                            radius: radius - sweep.signum() * a,
                            start: first,
                            sweep: last - first,
                        }),
                        false => Err(short()),
                    }
                }
                Segment::Spline(_) => Err(Error::Unsupported("スプラインの経路に沿ったスイープ")),
            }
        };
        self.steps.iter().enumerate().map(shift).collect()
    }

    /// 輪が互いに離れている断面。
    fn raise(&self, regions: &[Region], view: &View) -> Result<Made> {
        let (mut draft, mut origins) = (Draft::default(), Vec::new());
        for (region, shape) in regions.iter().enumerate() {
            let mut caps = [Vec::new(), Vec::new()];
            for (outline, segments) in shape.loops().enumerate() {
                let (moved, number) = view.outline(segments);
                let walls = self.walls(&mut draft, &moved)?;
                origins.extend(walls.faces.iter().map(|&i| Origin::Side {
                    region,
                    outline,
                    segment: number[i],
                }));
                for (cap, rim) in caps.iter_mut().zip(walls.caps) {
                    cap.push(rim);
                }
            }
            if let (false, [Joint::Square(first), .., Joint::Square(last)]) =
                (self.is_closed, &self.joints[..])
            {
                let [start, end] = caps;
                let behind = Frame::new(first.origin, first.x, scale(first.y, -1.0));
                draft.face(Surface::Plane(Plane(behind)), false, start);
                draft.face(Surface::Plane(Plane(*last)), false, end);
                origins.extend([Origin::Bottom { region }, Origin::Top { region }]);
            }
        }
        Ok((draft.finish()?, origins))
    }

    /// k 番目の区間で、断面の要素が描く曲面と、裏返しか。
    fn swept(&self, k: usize, s: &Segment) -> Result<(Surface, bool)> {
        Ok(match self.guides[k] {
            Guide::Line { .. } => extrude::swept(&station(self.ground, &self.steps[k], 0.0)?, s),
            Guide::Arc { center, radius, side } => {
                // 中心から外へ測り直す。左へ曲がる経路では左右が入れ替わる
                let outward = View {
                    origin: [radius, 0.0],
                    x: [-side, 0.0],
                    y: [0.0, 1.0],
                };
                let (seen, _) = outward.outline(&vec![s.clone()]);
                let axis = self.ground.moved_to(self.ground.point(center, 0.0));
                revolve::swept(&axis, &seen[0])
            }
        })
    }

    fn walls(&self, draft: &mut Draft, outline: &Loop) -> Result<Walls> {
        let (n, m) = (outline.len(), self.steps.len());
        let is_ring = matches!(outline.as_slice(), [s] if s.is_ring());
        let corners: Vec<P2> = outline.iter().map(|s| s.point(0.0)).collect();
        // 経路の平面に平行な要素の面は、経路がどう曲がっても 1 枚の平面
        let is_level = |s: &Segment| match *s {
            Segment::Line { start, end } => (end[1] - start[1]).abs() < TOLERANCE / 2.0,
            _ => false,
        };
        let sides: Vec<Vec<(Surface, bool)>> = (0..m)
            .map(|k| outline.iter().map(|s| self.swept(k, s)).collect())
            .collect::<Result<_>>()?;

        let mut ends: Vec<Vec<VertexId>> = Vec::new();
        let mut rims: Vec<Vec<Option<EdgeId>>> = Vec::new();
        for (k, joint) in self.joints.iter().enumerate() {
            let place = |[a, h]: P2| Ok(self.ground.point(self.over(k, a)?, h));
            let own: Vec<VertexId> = corners
                .iter()
                .map(|&c| Ok(draft.vertex(place(c)?)))
                .collect::<Result<_>>()?;
            let is_end = !self.is_closed && (k == 0 || k == m);
            let mut rim = Vec::new();
            for (i, s) in outline.iter().enumerate() {
                if is_level(s) && !is_end {
                    rim.push(None);
                    continue;
                }
                let (curve, range) = match joint {
                    Joint::Square(frame) => extrude::lifted(frame, s, 0.0),
                    Joint::Corner(c) => {
                        let around = [&sides[(k + m - 1) % m][i].0, &sides[k % m][i].0];
                        self.mitred(c, s, around, |t| place(s.point(t)))?
                    }
                };
                rim.push(Some(draft.edge(curve, range, [own[i], own[(i + 1) % n]])));
            }
            ends.push(own);
            rims.push(rim);
        }
        let around = |k: usize| k % self.joints.len();
        // 柱: 断面の角が通る線
        let mut posts: Vec<Vec<EdgeId>> = vec![vec![]; m];
        for (i, &[a, h]) in corners.iter().enumerate().filter(|_| !is_ring) {
            for (k, s) in self.shifted(a)?.iter().enumerate() {
                let (curve, range) = extrude::lifted(self.ground, s, h);
                posts[k].push(draft.edge(curve, range, [ends[k][i], ends[around(k + 1)][i]]));
            }
        }

        let mut faces = Vec::new();
        for (i, s) in outline.iter().enumerate() {
            if is_level(s) {
                let right: Vec<Coedge> = posts.iter().map(|p| forward(p[(i + 1) % n])).collect();
                let left: Vec<Coedge> = posts.iter().rev().map(|p| backward(p[i])).collect();
                let loops = match (rims[0][i], rims[around(m)][i]) {
                    (Some(low), Some(high)) => {
                        vec![[vec![forward(low)], right, vec![backward(high)], left].concat()]
                    }
                    _ => vec![right, left],
                };
                let (surface, flipped) = sides[0][i].clone();
                draft.face(surface, flipped, loops);
                faces.push(i);
                continue;
            }
            for k in 0..m {
                let (Some(low), Some(high)) = (rims[k][i], rims[around(k + 1)][i]) else {
                    return Err(Error::Broken("側面の縁がありません".into()));
                };
                let loops = match is_ring {
                    true => vec![vec![forward(low)], vec![backward(high)]],
                    false => vec![vec![
                        forward(low),
                        forward(posts[k][(i + 1) % n]),
                        backward(high),
                        backward(posts[k][i]),
                    ]],
                };
                let (surface, flipped) = sides[k][i].clone();
                draft.face(surface, flipped, loops);
                faces.push(i);
            }
        }
        let whole = |rim: &[Option<EdgeId>]| rim.iter().flatten().copied().collect::<Vec<_>>();
        Ok(Walls {
            faces,
            caps: match self.is_closed {
                true => [vec![], vec![]],
                false => [
                    whole(&rims[0]).into_iter().rev().map(backward).collect(),
                    whole(&rims[m]).into_iter().map(forward).collect(),
                ],
            },
        })
    }

    /// 経路の角での、断面の要素の縁。`place` は要素の上の割合から、縁の上の点。
    fn mitred(
        &self,
        corner: &Corner,
        s: &Segment,
        [before, after]: [&Surface; 2],
        place: impl Fn(f64) -> Result<P3>,
    ) -> Result<(Curve, (f64, f64))> {
        if let Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } = *s
        {
            let surfaces = [before.clone(), after.clone()];
            let curve = Mitre::curve(self.ground, corner, center, radius, surfaces);
            return Ok((curve, (start, start + sweep)));
        }
        if let Segment::Spline(chain) = s {
            let curve = Mitre::spline(self.ground, corner, chain);
            let curve = curve.ok_or(Error::Unsupported(
                "円弧の経路の角での、スプラインの断面のスイープ",
            ))?;
            return Ok((curve, (0.0, TAU)));
        }
        let (a, middle, b) = (place(0.0)?, place(0.5)?, place(1.0)?);
        let length = distance(a, b);
        let direction = scale(sub(b, a), 1.0 / length);
        let line = Curve::Line { origin: a, direction };
        let on = |c: &Curve| {
            [a, middle, b]
                .iter()
                .all(|&p| distance(c.point(c.parameter(p)), p) < TOLERANCE)
        };
        if on(&line) {
            return Ok((line, (0.0, length)));
        }
        let near = Near {
            center: middle,
            reach: length,
        };
        let curves = match meet(before, after, near)? {
            Meet::Along(curves) => curves,
            Meet::Same { .. } => vec![],
        };
        let curve = curves
            .into_iter()
            .find(on)
            .ok_or(Error::Unsupported("この角のあるスイープ"))?;
        let from = curve.parameter(a);
        let range = [1.0, -1.0].map(|sign| {
            let ahead = |p: P3| curve.ahead((from, from + sign), curve.parameter(p));
            (ahead(middle), ahead(b), sign)
        });
        let (_, far, sign) = match range[0].0 >= 0.0 && range[0].0 < range[0].1 {
            true => range[0],
            false => range[1],
        };
        Ok((curve, (from, from + sign * far)))
    }
}

/// 輪 1 つ分の側面。
struct Walls {
    /// できた面の順の、要素の番号
    faces: Vec<usize>,
    /// 始まりと終わりの端面の輪
    caps: [Vec<Coedge>; 2],
}
