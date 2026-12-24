//! 点が面・立体のどこにあるか。
//!
//! 面の中かどうかは、点から曲面の「縦の線」を下へたどり、縁を横切る回数の偶奇で決める。極のある曲面や縦にも 1 周する曲面では
//! 数え始めが決まらないので、最初に当たった縁のどちら側にいるかで決める。立体の中かどうかは、
//! 半直線を飛ばして最初に当たった面の表裏で決める。どちらも、曲面の種類を知らずに書ける。

use super::unroll::difference;
use crate::error::{Error, Result};
use crate::geom::{Crossings, Curve, Surface};
use crate::math::*;
use crate::topo::{Body, Coedge, FaceId};

/// 縁の一部。曲線を `range.0` から `range.1` へ進む（減る向きでもよい）。端の座標は頂点のものを使い、隣と必ずそろえる。
#[derive(Clone, Debug)]
pub struct Span<'a> {
    pub curve: &'a Curve,
    pub range: (f64, f64),
    pub ends: [P3; 2],
}

/// 高さの表を作るときの、縁の分け方。
const STEPS: usize = 32;

/// 縦の線が縁を横切る所。
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub v: f64,
    /// 縁が右（u の増える向き）へ進んでいるか。面の内側は縁の左なので、右へ進む縁の上側が内側
    pub rightward: bool,
}

impl Span<'_> {
    pub fn point(&self, s: f64) -> P3 {
        self.curve.point(self.range.0 + (self.range.1 - self.range.0) * s)
    }

    /// 点がこの縁の上にあるか。
    pub fn touches(&self, p: P3) -> bool {
        if self.ends.iter().any(|&e| distance(e, p) < TOLERANCE) {
            return true;
        }
        let t = self.curve.parameter(p);
        self.curve.ahead(self.range, t) <= (self.range.1 - self.range.0).abs()
            && self.curve.ahead(self.range, t) >= 0.0
            && distance(self.curve.point(t), p) < TOLERANCE
    }

    pub fn bounds(&self) -> Bounds {
        let mut out = Bounds::EMPTY;
        self.ends.iter().for_each(|&p| out.include(p));
        for k in 0..3 {
            let mut axis = [0.0; 3];
            axis[k] = 1.0;
            self.turns(axis).for_each(|t| out.include(self.curve.point(t)));
        }
        out
    }

    /// n の向きに測って折り返す所のうち、範囲の中のもの（進む順）。
    fn turns(&self, n: P3) -> impl Iterator<Item = f64> + '_ {
        let (length, sign) = (
            (self.range.1 - self.range.0).abs(),
            (self.range.1 - self.range.0).signum(),
        );
        let turns = self.curve.turns(n).into_iter();
        let mut at: Vec<f64> = turns
            .map(|t| self.curve.ahead(self.range, t))
            .filter(|&a| a > 0.0 && a < length)
            .collect();
        at.sort_by(f64::total_cmp);
        at.into_iter().map(move |a| self.range.0 + sign * a)
    }

    /// 等間隔に [`STEPS`] に分けた所の高さ。[`Span::levels`] に渡す。
    pub fn heights(&self, surface: &Surface) -> Vec<f64> {
        let at = |i: usize| surface.uv(self.point(i as f64 / STEPS as f64))[1];
        (0..=STEPS).map(at).collect()
    }

    /// 高さ v の横の線との交わり: (u, 縁が上へ進んでいるか)。縦にも 1 周する曲面だけで使う。
    pub fn levels(&self, surface: &Surface, heights: &[f64], v: f64) -> Vec<(f64, bool)> {
        let level = |s: f64| difference(surface.uv(self.point(s))[1], v, surface.lap());
        let at = |i: usize| i as f64 / STEPS as f64;
        let mut out = Vec::new();
        for i in 0..STEPS {
            let [a, b] = [heights[i], heights[i + 1]].map(|h| difference(h, v, surface.lap()));
            // 裏側で −π から π へ飛ぶ所は、横切りではない
            if (a > 0.0) != (b > 0.0) && (a - b).abs() < 2.0 {
                let s = bisect(level, at(i), at(i + 1), b > 0.0);
                out.push((surface.uv(self.point(s))[0], b > 0.0));
            }
        }
        out
    }

    /// p を通る縦の線との交わり。折り返しの無い区間に分け、両端がちょうど線の上でも片側に数える。
    ///
    /// `corners` には、始まりの点と折り返す点を足す。縦の線がここをかすめると、縁に当たったかどうかが丸めで決まってしまう。
    pub fn hits(&self, surface: &Surface, p: P3, right: P3, out: &mut Vec<Hit>, corners: &mut Vec<P3>) {
        let side = |q: P3| dot(sub(q, p), right);
        let mut from = (self.range.0, side(self.ends[0]));
        corners.push(self.ends[0]);
        if self.curve.is_beside(p, right) {
            return;
        }
        let turns = self.turns(right).map(|t| (t, self.curve.point(t)));
        let stops = turns.map(|(t, q)| {
            corners.push(q);
            (t, side(q))
        });
        for to in stops.chain([(self.range.1, side(self.ends[1]))]) {
            if (from.1 >= 0.0) != (to.1 >= 0.0) {
                let t = match self.curve {
                    Curve::Line { .. } => from.0 + (to.0 - from.0) * from.1 / (from.1 - to.1),
                    _ => bisect(|t| side(self.curve.point(t)), from.0, to.0, to.1 >= 0.0),
                };
                let q = self.curve.point(t);
                if surface.is_above(p, q) {
                    out.push(Hit {
                        v: surface.uv(q)[1],
                        rightward: to.1 >= 0.0,
                    });
                }
            }
            from = to;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    In,
    Out,
    /// 面では縁の上、立体では表面の上
    On,
}

/// 面と、その縁。
pub struct Patch<'a> {
    pub surface: &'a Surface,
    pub flipped: bool,
    pub spans: Vec<Span<'a>>,
    pub bounds: Bounds,
}

impl<'a> Patch<'a> {
    pub fn new(body: &'a Body, id: FaceId) -> Patch<'a> {
        let face = &body.faces()[id.index()];
        let coedges = face.loops.iter().flatten();
        let spans: Vec<Span> = coedges.map(|&c| body.run(c)).collect();
        // 縦の線がまっすぐな曲面では、面は縁（と極）の箱に収まる
        let mut bounds = spans.iter().fold(Bounds::EMPTY, |b, s| b.join(&s.bounds()));
        match face.surface.bounds() {
            Some(whole) => bounds = whole,
            None => {
                let poles = face.surface.poles().into_iter().flatten();
                poles.for_each(|v| bounds.include(face.surface.point([0.0, v])));
            }
        }
        Patch {
            surface: &face.surface,
            flipped: face.flipped,
            spans,
            bounds,
        }
    }

    /// 曲面の上の点が、面のどこにあるか。
    pub fn locate(&self, p: P3) -> Place {
        if !self.bounds.holds(p) {
            return Place::Out;
        }
        if self.spans.iter().any(|s| s.touches(p)) {
            return Place::On;
        }
        match self.is_inside(p, true) {
            true => Place::In,
            false => Place::Out,
        }
    }

    /// 縦の線を下（無ければ上）へたどって最初に当たる縁の、内側にいるか。
    fn is_inside(&self, p: P3, may_move: bool) -> bool {
        let surface = self.surface;
        let (right, v) = (surface.rightward(p), surface.uv(p)[1]);
        let mut hits = Vec::new();
        let gather = |right: P3, p: P3, hits: &mut Vec<Hit>| {
            let mut corners = Vec::new();
            let spans = self.spans.iter();
            spans.for_each(|s| s.hits(surface, p, right, hits, &mut corners));
        };
        gather(right, p, &mut hits);
        let [bottom, top] = surface.poles();
        if surface.lap().is_none() && bottom.is_none() && top.is_none() {
            return hits.iter().filter(|h| h.v < v).count() % 2 == 1;
        }
        let gap = |h: &Hit| match surface.lap() {
            Some(lap) => (v - h.v).rem_euclid(lap),
            None if h.v < v => v - h.v,
            None => f64::INFINITY,
        };
        let below = hits.iter().filter(|h| gap(h).is_finite());
        if let Some(h) = below.min_by(|a, b| gap(a).total_cmp(&gap(b))) {
            return h.rightward != self.flipped;
        }
        if let Some(h) = hits.iter().min_by(|a, b| a.v.total_cmp(&b.v)) {
            return h.rightward == self.flipped;
        }
        // この縦の線は縁に当たらない
        if self.spans.is_empty() {
            return true;
        }
        if bottom.is_some() && top.is_some() {
            // 極まで同じ側なので、下の極から、縁に当たる別の縦の線を上へたどる
            let up = |s: &Span| {
                let q = s.point(0.5);
                let mut hits = Vec::new();
                gather(surface.rightward(q), q, &mut hits);
                hits.into_iter().min_by(|a, b| a.v.total_cmp(&b.v))
            };
            return self
                .spans
                .iter()
                .find_map(up)
                .is_some_and(|h| h.rightward == self.flipped);
        }
        surface.lap().is_some() && may_move && self.is_inside_sideways(p)
    }

    /// 縦に 1 周しても縁に当たらないとき: 横へ進んで最初に当たる縁を見る。それも無ければ、縁のある縦の線まで横へ移る。
    fn is_inside_sideways(&self, p: P3) -> bool {
        let surface = self.surface;
        let [u, v] = surface.uv(p);
        let levels = |s: &Span| s.levels(surface, &s.heights(surface), v);
        let all: Vec<(f64, bool)> = self.spans.iter().flat_map(levels).collect();
        let ahead = |w: f64| match surface.period() {
            Some(period) => (w - u).rem_euclid(period),
            None if w > u => w - u,
            None => f64::INFINITY,
        };
        match all.iter().min_by(|a, b| ahead(a.0).total_cmp(&ahead(b.0))) {
            // 横に 1 周しない曲面で、右に縁が無ければ外
            Some(&(w, rising)) => ahead(w).is_finite() && rising != self.flipped,
            None => {
                let q = surface.uv(self.spans[0].point(0.5));
                self.is_inside(surface.point([q[0], v]), false)
            }
        }
    }

    /// 外向きの法線。
    pub fn outward(&self, p: P3) -> P3 {
        scale(self.surface.normal(p), if self.flipped { -1.0 } else { 1.0 })
    }
}

/// 点の位置を何度も調べるための、立体（か、その殻）の面の一覧。
pub struct Scene<'a> {
    pub patches: Vec<Patch<'a>>,
}

impl<'a> Scene<'a> {
    pub fn new(body: &'a Body) -> Scene<'a> {
        let all: Vec<FaceId> = (0..body.faces().len() as u32).map(FaceId).collect();
        Scene::of(body, &all)
    }

    pub fn of(body: &'a Body, faces: &[FaceId]) -> Scene<'a> {
        Scene {
            patches: faces.iter().map(|&id| Patch::new(body, id)).collect(),
        }
    }

    /// 点の乗っている面。
    pub fn under(&self, p: P3) -> Option<&Patch<'a>> {
        self.patches
            .iter()
            .find(|f| f.bounds.holds(p) && f.surface.height(p).abs() < TOLERANCE && f.locate(p) != Place::Out)
    }

    pub fn locate(&self, p: P3) -> Result<Place> {
        if self.under(p).is_some() {
            return Ok(Place::On);
        }
        // 縁や、面にすれすれの所に当たったら、別の向きでやり直す
        const DIRECTIONS: [P3; 6] = [
            [0.267, 0.535, 0.802],
            [-0.707, 0.31, 0.636],
            [0.19, -0.93, 0.31],
            [0.81, 0.13, -0.57],
            [-0.33, -0.49, -0.81],
            [0.55, -0.23, 0.803],
        ];
        DIRECTIONS
            .iter()
            .find_map(|&d| self.look(p, unit(d)))
            .ok_or(Error::Unsupported("立体の内と外がはっきりしない形"))
    }

    /// 半直線が最初に当たる面の表裏。はっきりしなければ `None`。
    fn look(&self, p: P3, direction: P3) -> Option<Place> {
        let ray = Curve::Line { origin: p, direction };
        let mut first = (f64::INFINITY, Some(Place::Out));
        for face in self.patches.iter().filter(|f| f.bounds.is_hit_by(p, direction)) {
            let Crossings::At(at) = face.surface.crossings(&ray) else {
                return None;
            };
            for t in at {
                if t <= 0.0 || t >= first.0 {
                    continue;
                }
                let q = ray.point(t);
                let facing = dot(face.outward(q), direction);
                let found = match face.locate(q) {
                    Place::Out => continue,
                    Place::On => None,
                    Place::In if facing.abs() < 1e-4 => None,
                    Place::In if facing > 0.0 => Some(Place::In),
                    Place::In => Some(Place::Out),
                };
                first = (t, found);
            }
        }
        first.1
    }
}

/// 輪が (u, v) の図の上で囲む面積（目安）。外から見て反時計回り（外形）なら正、時計回り（穴）なら負。曲面を 1 周する輪は、
/// 面積を囲まないので `None`。
pub fn enclosed(body: &Body, id: FaceId, around: &[Coedge]) -> Option<f64> {
    let face = &body.faces()[id.index()];
    let runs = around.iter().map(|&c| body.run(c));
    let points = runs.flat_map(|s| (0..8).map(move |k| s.point(f64::from(k) / 8.0)));
    let points: Vec<P2> = points.map(|p| face.surface.uv(p)).collect();
    let turns = [face.surface.period(), face.surface.lap()];
    // 1 周する向きでは、前の点からの差を足していく
    let (mut at, mut area) = ([0.0; 2], 0.0);
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        let next = [0, 1].map(|k| at[k] + difference(q[k], p[k], turns[k]));
        area += cross2(at, next) / 2.0;
        at = next;
    }
    let is_closed = norm2(at) < 1e-3 * (1.0 + points.iter().map(|&p| norm2(p)).fold(0.0, f64::max));
    is_closed.then_some(if face.flipped { -area } else { area })
}

/// 1 周しない面の穴が、どれも外形の中にあるか。線が交わらなくても、広がった穴が、縮んだ外形をまるごと飲み込むことがある。
/// 外形は、輪の並び順や大きさでなく、回る向きで見分ける（飲み込んだ穴は、外形より大きい）。
pub fn is_nested(body: &Body, id: FaceId) -> bool {
    let face = &body.faces()[id.index()];
    let is_outer = |l: &&Vec<Coedge>| enclosed(body, id, l).is_some_and(|area| area > 0.0);
    let (outer, holes): (Vec<_>, Vec<_>) = face.loops.iter().partition(is_outer);
    let [outer] = outer[..] else { return false };
    let mut whole = Patch::new(body, id);
    whole.spans = outer.iter().map(|&c| body.run(c)).collect();
    holes
        .iter()
        .all(|h| whole.locate(body.edge(h[0].edge).point(0.5)) == Place::In)
}
