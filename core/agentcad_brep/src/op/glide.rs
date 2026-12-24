//! なめらかな経路に沿ったスイープ。断面を、経路に対する傾きを変えずに、そのまま運ぶ。
//!
//! 経路にスプラインがあるときと、断面が経路に垂直でないときに使う。経路に角があれば、角の無い区間に分けてから留め継ぎで合わせる
//! （[`corners`]）。区間には角が無いので、どの区切りでも縁は断面そのもので、面と柱だけを決めればよい。
//!
//! 側面は、式のある形をできるだけ選ぶ。円筒だと分かれば、同心の合致にも使えるため。
//!
//! | 断面の要素 | 線の区間 | 円弧の区間 | スプラインの区間 |
//! |---|---|---|---|
//! | 経路の平面に平行な線 | 平面（全体で 1 枚） | 同じ | 同じ |
//! | 経路の平面に垂直な線 | 平面 | 円筒 | スプラインを掃いた面 |
//! | 斜めの線 | 平面 | 円すい | まっすぐなロフトの面 |
//! | 円弧 | 円筒 | トーラス | 管（[`Tube`]） |
//! | スプライン | スプラインを掃いた面 | B スプライン | B スプライン |
//! | 傾いた断面の円弧 | B スプライン | B スプライン | B スプライン |

use std::f64::consts::TAU;

use crate::error::{Error, Result};
use crate::geom::section::{is_simple, reversed, Loop, Region, Segment, View};
use crate::geom::{fit, Chain, Curve, Free, Lofted, Nurbs, Plane, Surface, Tube};
use crate::math::*;
use crate::op::outline::{backward, forward, solid_from, Made, Origin};
use crate::op::sweep::{joined, LAPPING};
use crate::op::{corners, extrude, lapping, revolve};
use crate::topo::{Coedge, Draft, EdgeId, Face, VertexId};

/// 経路の上の 1 点。
struct Spot {
    at: P2,
    /// 進む向き
    along: P2,
    /// パラメータが 1 増えたときに進む長さ
    pace: f64,
    /// 左へ曲がる強さ
    bend: f64,
}

impl Spot {
    /// 経路の要素の、始まりから t（0〜1）の所。
    fn of(step: &Segment, t: f64) -> Spot {
        let at = step.point(t);
        match *step {
            Segment::Line { start, end } => {
                let pace = distance2(start, end);
                let along = sub2(end, start).map(|v| v / pace);
                Spot {
                    at,
                    along,
                    pace,
                    bend: 0.0,
                }
            }
            Segment::Arc {
                radius, start, sweep, ..
            } => {
                let (side, (sin, cos)) = (sweep.signum(), (start + sweep * t).sin_cos());
                Spot {
                    at,
                    along: [-side * sin, side * cos],
                    pace: radius * sweep.abs(),
                    bend: side / radius,
                }
            }
            Segment::Spline(ref chain) => {
                let x = chain.span() * t;
                Spot {
                    at,
                    along: chain.tangent(x),
                    pace: chain.span() * norm2(chain.velocity(x)),
                    bend: chain.curvature(x),
                }
            }
        }
    }

    /// ここに立つ座標系: x は左、y は上、z は進む向き。
    fn frame(&self, ground: &Frame) -> Frame {
        let [x, y] = self.along;
        let left = add(scale(ground.x, -y), scale(ground.y, x));
        Frame::new(ground.point(self.at, 0.0), left, ground.z)
    }
}

/// 断面の要素の、t での進み方。
fn heading(s: &Segment, t: f64) -> P2 {
    match *s {
        Segment::Line { start, end } => sub2(end, start),
        Segment::Arc {
            radius, start, sweep, ..
        } => {
            let (sin, cos) = (start + sweep * t).sin_cos();
            [-radius * sweep * sin, radius * sweep * cos]
        }
        Segment::Spline(ref chain) => chain.velocity(chain.span() * t).map(|v| v * chain.span()),
    }
}

/// 式の切り替わる所と、円弧を細かく分ける所（0〜1）。
fn stops(s: &Segment) -> Vec<f64> {
    match s {
        Segment::Line { .. } => vec![0.0, 1.0],
        Segment::Arc { sweep, .. } => {
            let n = (sweep.abs() / 0.8).ceil();
            (0..=n as u32).map(|k| f64::from(k) / n).collect()
        }
        Segment::Spline(chain) => {
            let mut out: Vec<f64> = chain.starts().iter().map(|x| x / chain.span()).collect();
            if let Some(last) = out.last_mut() {
                *last = 1.0;
            }
            out
        }
    }
}

/// 経路に沿って掃引する。
pub(super) fn glide(plane: &Frame, regions: &[Region], ground: &Frame, path: &[Segment]) -> Result<Made> {
    let n = path.len();
    let is_closed = distance2(path[0].point(0.0), path[n - 1].point(1.0)) < TOLERANCE;
    let start = Spot::of(&path[0], 0.0).frame(ground);
    // 断面を、進む向きの側から見る
    let ahead = dot(plane.z, start.z);
    if ahead.abs() < 0.05 {
        return Err(Error::Invalid(
            "断面が経路に沿いすぎています（断面は経路を横切る平面に描きます）",
        ));
    }
    let flat = |v: P3| [dot(v, start.x), dot(v, start.y), dot(v, start.z)];
    let elements = || regions.iter().flat_map(|r| r.loops().flatten());
    let is_square = elements()
        .flat_map(|s| [0.0, 0.3, 0.6].map(|t| start.local(plane.point(s.point(t), 0.0))[2]))
        .all(|c| c.abs() < TOLERANCE / 2.0);
    let (section, view) = match is_square {
        true => {
            let to = |v: P3| [dot(v, start.x), dot(v, start.y)];
            let view = View {
                origin: to(sub(plane.origin, start.origin)),
                x: to(plane.x),
                y: to(plane.y),
            };
            let square = Section {
                origin: [0.0; 3],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
            };
            (square, view)
        }
        false => {
            let side = ahead.signum();
            let view = View {
                origin: [0.0; 2],
                x: [1.0, 0.0],
                y: [0.0, side],
            };
            let tilted = Section {
                origin: flat(sub(plane.origin, start.origin)),
                x: flat(plane.x),
                y: flat(scale(plane.y, side)),
            };
            (tilted, view)
        }
    };
    let is_plain = is_square
        && elements().all(|s| match s {
            Segment::Line { .. } => true,
            // 管は、経路の曲がりより細くなければならない
            Segment::Arc { radius, .. } => path.iter().all(|p| match p {
                Segment::Spline(chain) => chain.tightest() > 1.01 * radius,
                _ => true,
            }),
            Segment::Spline(_) => false,
        });
    let whole = section.bounds(regions, &view);
    let part = |steps: Vec<Segment>, is_closed: bool| {
        let glide = Glide {
            ground,
            steps,
            section,
            is_square,
            is_closed,
        };
        glide.check(&whole).map(|()| glide)
    };
    let smooth = |path: &[Segment], is_closed: bool| {
        let steps: Vec<Segment> = match is_plain {
            true => path.to_vec(),
            false => path.iter().flat_map(gently).collect(),
        };
        match part(steps.clone(), is_closed) {
            // 1 つの要素の中で重なることもあるので、細かく分けておく
            Err(LAPPING) => {
                let steps: Vec<Segment> = steps.iter().flat_map(gently).collect();
                lapping::runs(&steps, is_closed, |steps| part(steps, false))
            }
            glide => Ok(vec![glide?]),
        }
    };
    let raise = |glides: &[Glide], regions: &[Region]| {
        lapping::merged(glides.iter().map(|g| g.raise(regions, &view)))
    };
    let Some(legs) = corners::legs(path, is_closed, &whole)? else {
        let glides = smooth(path, is_closed)?;
        return solid_from(regions, |regions, _| raise(&glides, regions));
    };
    let legs: Vec<(Vec<Glide>, corners::Leg)> = legs
        .into_iter()
        .map(|leg| Ok((smooth(&joined(&leg.steps)?, false)?, leg)))
        .collect::<Result<_>>()?;
    let (body, origins) = solid_from(regions, |regions, _| {
        let made =
            |(glides, leg): &(Vec<Glide>, corners::Leg)| leg.trimmed(ground, &whole, raise(glides, regions)?);
        lapping::merged(legs.iter().map(made))
    })?;
    // 角と区間の切り口は、合わせると消えるはず。残る端面は、経路の両端だけ
    let ends = [(0, 0.0), (n - 1, 1.0)].map(|(k, t)| {
        let on = Spot::of(&path[k], t).frame(ground);
        along(
            on.point([section.origin[0], section.origin[1]], 0.0),
            on.z,
            section.origin[2],
        )
    });
    let is_end = |s: &Surface| !is_closed && ends.iter().any(|&p| s.height(p).abs() < JOINT);
    let is_left_over = |(face, origin): (&Face, &Origin)| {
        matches!(origin, Origin::Bottom { .. } | Origin::Top { .. }) && !is_end(&face.surface)
    };
    match body.faces().iter().zip(&origins).any(is_left_over) {
        true => Err(Error::Unsupported("曲がったまま角に来る経路のスイープ")),
        false => Ok((body, origins)),
    }
}

/// 大きく曲がる要素を、B スプラインの面が 1 枚で済む曲がり方ずつに分ける。
fn gently(step: &Segment) -> Vec<Segment> {
    const MOST: f64 = 1.6;
    let turned = |from: f64, to: f64| {
        let n = 32;
        let at = |k: u32| Spot::of(step, from + (to - from) * f64::from(k) / f64::from(n)).along;
        // 行って戻る曲がりも、開きの大きさで数える
        let first = at(0);
        let angles = (0..=n).map(|k| cross2(first, at(k)).atan2(dot2(first, at(k))));
        let (low, high) = angles.fold((0.0f64, 0.0f64), |(l, h), a| (l.min(a), h.max(a)));
        high - low
    };
    let mut out = Vec::new();
    let mut left = vec![(0.0, 1.0)];
    while let Some((from, to)) = left.pop() {
        if turned(from, to) > MOST && to - from > 1e-3 {
            let middle = (from + to) / 2.0;
            left.extend([(middle, to), (from, middle)]);
        } else {
            out.push(step.part(from, to));
        }
    }
    out
}

/// 断面の平面。経路の上に立つ座標系 (左へ, 上へ, 前へ) で測る。
#[derive(Clone, Copy)]
struct Section {
    origin: P3,
    x: P3,
    y: P3,
}

impl Section {
    fn point(&self, [u, v]: P2) -> P3 {
        along(along(self.origin, self.x, u), self.y, v)
    }

    fn direction(&self, [u, v]: P2) -> P3 {
        add(scale(self.x, u), scale(self.y, v))
    }

    /// 断面の入る箱。
    fn bounds(&self, regions: &[Region], view: &View) -> Bounds {
        let mut out = Bounds::EMPTY;
        for s in regions.iter().flat_map(|r| &r.outer) {
            let s = s.seen(view);
            for w in stops(&s).windows(2) {
                (0..=8).for_each(|k| {
                    out.include(self.point(s.point(w[0] + (w[1] - w[0]) * f64::from(k) / 8.0)))
                });
            }
        }
        out
    }
}

struct Glide<'a> {
    ground: &'a Frame,
    steps: Vec<Segment>,
    section: Section,
    /// 断面が経路に垂直か
    is_square: bool,
    is_closed: bool,
}

/// 経路に沿って進む、断面の 1 点の (位置, 速さ)。
type Moving = (P3, P3);

impl Glide<'_> {
    /// 区間 k の t での、断面の平面。
    fn plane(&self, k: usize, t: f64) -> Frame {
        let on = Spot::of(&self.steps[k], t).frame(self.ground);
        let world = |[a, h, c]: P3| add(add(scale(on.x, a), scale(on.y, h)), scale(on.z, c));
        Frame::new(
            add(on.origin, world(self.section.origin)),
            world(self.section.x),
            world(self.section.y),
        )
    }

    /// 断面の点 [左へ, 上へ, 前へ] の、区間の t での動き。
    fn moving(&self, step: &Segment, [a, h, c]: P3, t: f64) -> Moving {
        let spot = Spot::of(step, t);
        let on = spot.frame(self.ground);
        let p = along(along(along(on.origin, on.x, a), on.y, h), on.z, c);
        // 経路が左へ曲がると、左の点ほど少ししか進まず、前にある点は左へ振れる
        let v = add(scale(on.z, 1.0 - spot.bend * a), scale(on.x, spot.bend * c));
        (p, scale(v, spot.pace))
    }

    /// 断面の通る帯が、折り返さず、自分と重ならないこと。
    fn check(&self, whole: &Bounds) -> Result<()> {
        let spread = [whole.lo[0], whole.hi[0]];
        let tight = || Error::Invalid("経路の曲がりが、断面の幅に対して急すぎます");
        for step in &self.steps {
            for k in 0..=64 {
                let bend = Spot::of(step, f64::from(k) / 64.0).bend;
                if spread.iter().any(|a| 1.0 - bend * a < 1e-4) {
                    return Err(tight());
                }
            }
        }
        let [right, left] = spread.map(|a| self.shifted(a));
        let (right, left) = (right.ok_or_else(tight)?, left.ok_or_else(tight)?);
        let inner = reversed(&left);
        let band = match self.is_closed {
            true => vec![right, inner],
            false => {
                let across = |from: &Loop, to: &Loop| Segment::Line {
                    start: from[from.len() - 1].point(1.0),
                    end: to[0].point(0.0),
                };
                let (end, start) = (across(&right, &inner), across(&inner, &right));
                vec![[right, vec![end], inner, vec![start]].concat()]
            }
        };
        let band: Vec<Region> = band
            .into_iter()
            .map(|outer| Region { outer, holes: vec![] })
            .collect();
        match is_simple(&band) {
            true => Ok(()),
            false => Err(LAPPING),
        }
    }

    /// 左へ a ずらした経路。
    fn shifted(&self, a: f64) -> Option<Loop> {
        self.steps.iter().map(|s| beside(s, a)).collect()
    }

    /// 輪が互いに離れている断面。
    fn raise(&self, regions: &[Region], view: &View) -> Result<Made> {
        let (mut draft, mut origins) = (Draft::default(), Vec::new());
        for (region, shape) in regions.iter().enumerate() {
            let mut caps = [Vec::new(), Vec::new()];
            for (outline, segments) in shape.loops().enumerate() {
                let (moved, number) = view.outline(segments);
                let (faces, rims) = self.walls(&mut draft, &moved)?;
                origins.extend(faces.iter().map(|&i| Origin::Side {
                    region,
                    outline,
                    segment: number[i],
                }));
                for (cap, rim) in caps.iter_mut().zip(rims) {
                    cap.push(rim);
                }
            }
            if !self.is_closed {
                let [start, end] = caps;
                let (first, last) = (self.plane(0, 0.0), self.plane(self.steps.len() - 1, 1.0));
                let behind = Frame::new(first.origin, first.x, scale(first.y, -1.0));
                draft.face(Surface::Plane(Plane(behind)), false, start);
                draft.face(Surface::Plane(Plane(last)), false, end);
                origins.extend([Origin::Bottom { region }, Origin::Top { region }]);
            }
        }
        Ok((draft.finish()?, origins))
    }

    /// 輪 1 つ分の側面。(できた面の順の、要素の番号, 始まりと終わりの端面の輪)
    fn walls(&self, draft: &mut Draft, outline: &Loop) -> Result<(Vec<usize>, [Vec<Coedge>; 2])> {
        let (n, m) = (outline.len(), self.steps.len());
        let is_ring = matches!(outline.as_slice(), [s] if s.is_ring());
        // 1 つの要素で 1 周する経路では、区切りの縁が要らない
        let is_seamless = self.is_closed && m == 1;
        let is_level = |s: &Segment| match *s {
            Segment::Line { start, end } => {
                self.section.direction(sub2(end, start))[1].abs() < TOLERANCE / 2.0
            }
            _ => false,
        };
        let count = if self.is_closed { m } else { m + 1 };
        let place = |k: usize| if k < m { (k, 0.0) } else { (m - 1, 1.0) };

        let mut ends: Vec<Vec<VertexId>> = Vec::new();
        let mut rims: Vec<Vec<Option<EdgeId>>> = Vec::new();
        for (k, t) in (0..count).map(place) {
            let plane = self.plane(k, t);
            let is_end = !self.is_closed && (ends.is_empty() || ends.len() == m);
            let own: Vec<VertexId> = match is_ring && is_seamless {
                true => vec![],
                false => outline
                    .iter()
                    .map(|s| draft.vertex(plane.point(s.point(0.0), 0.0)))
                    .collect(),
            };
            let rim = outline.iter().enumerate().map(|(i, s)| {
                (is_end || !(is_seamless || is_level(s))).then(|| {
                    let (curve, range) = extrude::lifted(&plane, s, 0.0);
                    draft.edge(curve, range, [own[i], own[(i + 1) % n]])
                })
            });
            rims.push(rim.collect());
            ends.push(own);
        }
        // 柱: 断面の角が通る線
        let mut posts: Vec<Vec<EdgeId>> = vec![vec![]; m];
        for (i, s) in outline.iter().enumerate().filter(|_| !is_ring) {
            for (k, step) in self.steps.iter().enumerate() {
                let (curve, range) = self.post(step, self.section.point(s.point(0.0)))?;
                posts[k].push(draft.edge(curve, range, [ends[k][i], ends[(k + 1) % count][i]]));
            }
        }

        let mut faces = Vec::new();
        for (i, s) in outline.iter().enumerate() {
            let right = |k: usize| posts[k].get((i + 1) % n).copied();
            let left = |k: usize| posts[k].get(i).copied();
            if is_level(s) || is_seamless {
                let ahead: Vec<Coedge> = (0..m).filter_map(right).map(forward).collect();
                let back: Vec<Coedge> = (0..m).rev().filter_map(left).map(backward).collect();
                let loops = match (rims[0][i], rims[count - 1][i]) {
                    (Some(low), Some(high)) => {
                        vec![[vec![forward(low)], ahead, vec![backward(high)], back].concat()]
                    }
                    _ => [ahead, back].into_iter().filter(|l| !l.is_empty()).collect(),
                };
                let (surface, flipped) = self.swept(0, s)?;
                draft.face(surface, flipped, loops);
                faces.push(i);
                continue;
            }
            for k in 0..m {
                let (Some(low), Some(high)) = (rims[k][i], rims[(k + 1) % count][i]) else {
                    return Err(Error::Broken("側面の縁がありません".into()));
                };
                let loops = match (left(k), right(k)) {
                    (Some(left), Some(right)) => {
                        vec![vec![forward(low), forward(right), backward(high), backward(left)]]
                    }
                    _ => vec![vec![forward(low)], vec![backward(high)]],
                };
                let (surface, flipped) = self.swept(k, s)?;
                draft.face(surface, flipped, loops);
                faces.push(i);
            }
        }
        let whole = |rim: &[Option<EdgeId>]| rim.iter().flatten().copied().collect::<Vec<_>>();
        let caps = match self.is_closed {
            true => [vec![], vec![]],
            false => [
                whole(&rims[0]).into_iter().rev().map(backward).collect(),
                whole(&rims[m]).into_iter().map(forward).collect(),
            ],
        };
        Ok((faces, caps))
    }

    /// 断面の 1 点が通る線。
    fn post(&self, step: &Segment, at: P3) -> Result<(Curve, (f64, f64))> {
        let [a, h, c] = at;
        if c.abs() < 1e-3 * TOLERANCE {
            let moved =
                beside(step, a).ok_or(Error::Invalid("経路の曲がりが、断面の幅に対して急すぎます"))?;
            return Ok(extrude::lifted(self.ground, &moved, h));
        }
        let on = |t: f64| self.moving(step, at, t);
        match *step {
            Segment::Line { .. } => {
                let ((p, v), long) = (on(0.0), Spot::of(step, 0.0).pace);
                let direction = scale(v, 1.0 / long);
                Ok((Curve::Line { origin: p, direction }, (0.0, long)))
            }
            Segment::Arc { center, sweep, .. } => {
                let hub = self.ground.point(center, h);
                let out = sub(on(0.0).0, hub);
                let (radius, x) = (norm(out), unit(out));
                let y = scale(cross(self.ground.z, x), sweep.signum());
                let circle = Curve::circle(&Frame::new(hub, x, y), radius);
                Ok((circle, (0.0, sweep.abs())))
            }
            Segment::Spline(_) => {
                let strip = fit::trace(&stops(step), on)?;
                Ok((Curve::Free(Box::new(Free::new(strip))), (0.0, TAU)))
            }
        }
    }

    /// 区間 k で、断面の要素が描く曲面と、裏返しか。
    fn swept(&self, k: usize, s: &Segment) -> Result<(Surface, bool)> {
        let step = &self.steps[k];
        let surface = match self.plainly(step, s) {
            Some(surface) => surface,
            None => self.fitted(step, s)?,
        };
        // 輪は材料を左に見るので、外は 断面の進む向き × 経路の進む向き
        let [u, v] = heading(s, 0.4);
        let on = self.plane(k, 0.3);
        let along_section = add(scale(on.x, u), scale(on.y, v));
        let (p, ahead) = self.moving(step, self.section.point(s.point(0.4)), 0.3);
        let outward = cross(along_section, ahead);
        let flipped = dot(surface.normal(p), outward) < 0.0;
        Ok((surface, flipped))
    }

    /// 式のある曲面になるなら、それ。
    fn plainly(&self, step: &Segment, s: &Segment) -> Option<Surface> {
        let on = Spot::of(step, 0.0).frame(self.ground);
        if let &Segment::Line { start, end } = s {
            let [a, b] = [start, end].map(|p| self.section.point(p));
            let d = sub(b, a);
            let is_level = d[1].abs() < TOLERANCE / 2.0;
            if is_level || matches!(step, Segment::Line { .. }) {
                let world = |[a, h, c]: P3| add(add(scale(on.x, a), scale(on.y, h)), scale(on.z, c));
                let x = match is_level {
                    true => on.x,
                    false => unit(world([d[0], d[1], 0.0])),
                };
                return Some(Plane(Frame::new(add(on.origin, world(a)), x, on.z)).into());
            }
        }
        if let (Segment::Line { .. }, Segment::Spline(chain)) = (step, s) {
            // 傾いた断面でも、経路に垂直な平面へ写せば、まっすぐ押し出した形
            let square = |&p: &P2| {
                let [a, h, _] = self.section.point(p);
                [a, h]
            };
            let chain = Chain::new(chain.points().iter().map(square).collect());
            return Some(extrude::swept(&on, &Segment::Spline(chain)).0);
        }
        if !self.is_square {
            return None;
        }
        match (step, s) {
            (_, Segment::Spline(_)) => None,
            (Segment::Line { .. }, _) => Some(extrude::swept(&on, s).0),
            (
                &Segment::Arc {
                    center,
                    radius,
                    sweep,
                    ..
                },
                _,
            ) => {
                // 中心から外へ測り直す
                let outward = View {
                    origin: [radius, 0.0],
                    x: [-sweep.signum(), 0.0],
                    y: [0.0, 1.0],
                };
                let axis = self.ground.moved_to(self.ground.point(center, 0.0));
                Some(revolve::swept(&axis, &s.seen(&outward)).0)
            }
            (Segment::Spline(chain), &Segment::Line { start, end }) => {
                if (start[0] - end[0]).abs() < TOLERANCE / 2.0 {
                    let moved = beside(step, start[0])?;
                    return Some(extrude::swept(self.ground, &moved).0);
                }
                let (low, high) = if start[1] < end[1] {
                    (start, end)
                } else {
                    (end, start)
                };
                let pair = chain.beside([-low[0], -high[0]])?;
                Some(Surface::Lofted(Lofted::ruled(
                    *self.ground,
                    &pair,
                    [low[1], high[1]],
                )))
            }
            (
                Segment::Spline(chain),
                &Segment::Arc {
                    center: [a, h],
                    radius,
                    start,
                    sweep,
                },
            ) => {
                let [middle] = chain.beside([-a])?;
                let is_thin = middle.tightest() > 1.001 * radius;
                // 管の角度は右から測る。断面の角度は左から測っている
                is_thin.then(|| {
                    Surface::Tube(Tube {
                        frame: self.ground.moved_to(self.ground.point([0.0; 2], h)),
                        chain: middle,
                        radius,
                        middle: TAU / 2.0 - (start + sweep / 2.0),
                        is_whole: s.is_ring(),
                    })
                })
            }
        }
    }

    /// 式の無い形を写した、B スプラインの面。横は経路、縦は断面の要素に沿う。
    fn fitted(&self, step: &Segment, s: &Segment) -> Result<Surface> {
        let on = |[x, t]: P2| self.moving(step, self.section.point(s.point(t)), x);
        let corner = |[x, t]: P2, [inside, beside]: P2| {
            let (p, _) = on([x, t]);
            let (_, ahead) = self.moving(step, self.section.point(s.point(t)), inside);
            let spot = Spot::of(step, inside);
            let stand = spot.frame(self.ground);
            let [a, h, c] = self.section.direction(heading(s, beside));
            let across = add(add(scale(stand.x, a), scale(stand.y, h)), scale(stand.z, c));
            // 断面の向きも、経路の曲がりといっしょに回る
            let turn = add(scale(stand.z, -a), scale(stand.x, c));
            [p, ahead, across, scale(turn, spot.bend * spot.pace)]
        };
        let grid = fit::grid(stops(step), stops(s), corner, |at, p| distance(on(at).0, p))?;
        Ok(Nurbs::new(grid)?.into())
    }
}

/// 経路の要素を、左へ a ずらしたもの。
fn beside(step: &Segment, a: f64) -> Option<Segment> {
    Some(match *step {
        Segment::Line { start, end } => {
            let [x, y] = Spot::of(step, 0.0).along;
            let moved = |p: P2| along2(p, [-y, x], a);
            Segment::Line {
                start: moved(start),
                end: moved(end),
            }
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => Segment::Arc {
            center,
            radius: Some(radius - sweep.signum() * a).filter(|&r| r > 10.0 * TOLERANCE)?,
            start,
            sweep,
        },
        Segment::Spline(ref chain) => {
            let [moved] = chain.beside([-a])?;
            Segment::Spline(moved)
        }
    })
}
