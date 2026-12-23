//! 点が面・立体のどこにあるか。
//!
//! 面の中かどうかは、点から曲面の「縦の線」を下へたどり、縁を横切る回数の偶奇で決める。立体の中かどうかは、
//! 半直線を飛ばして最初に当たった面の表裏で決める。どちらも、曲面の種類を知らずに書ける。

use crate::error::{Error, Result};
use crate::geom::{Crossings, Curve, Surface};
use crate::math::*;
use crate::topo::{Body, FaceId};

/// 縁の一部。曲線を `range.0` から `range.1` へ進む（減る向きでもよい）。端の座標は頂点のものを使い、隣と必ずそろえる。
#[derive(Clone, Debug)]
pub struct Span<'a> {
    pub curve: &'a Curve,
    pub range: (f64, f64),
    pub ends: [P3; 2],
}

/// 縦の線が縁を横切る所。
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub v: f64,
    /// 縁が右（u の増える向き）へ進んでいるか。面の内側は縁の左なので、右へ進む縁の上側が内側
    pub rightward: bool,
    /// 縁の端から離れていて、どの縁を横切ったかがはっきりしているか
    pub clear: bool,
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
        let first = self.curve.turns(n);
        let mut at: Vec<f64> = first
            .into_iter()
            .flat_map(|t| [t, t + std::f64::consts::PI])
            .map(|t| self.curve.ahead(self.range, t))
            .filter(|&a| a > 0.0 && a < length)
            .collect();
        at.sort_by(f64::total_cmp);
        at.into_iter().map(move |a| self.range.0 + sign * a)
    }

    /// p を通る縦の線との交わり。折り返しの無い区間に分け、両端がちょうど線の上でも片側に数える。
    pub fn hits(&self, surface: &Surface, p: P3, right: P3, out: &mut Vec<Hit>) {
        let side = |q: P3| dot(sub(q, p), right);
        let mut from = (self.range.0, side(self.ends[0]));
        let stops = self.turns(right).map(|t| (t, side(self.curve.point(t))));
        for to in stops.chain([(self.range.1, side(self.ends[1]))]) {
            if (from.1 >= 0.0) != (to.1 >= 0.0) {
                let t = match self.curve {
                    Curve::Line { .. } => from.0 + (to.0 - from.0) * from.1 / (from.1 - to.1),
                    _ => bisect(|t| side(self.curve.point(t)), from.0, to.0),
                };
                let q = self.curve.point(t);
                // 1 周する曲面では、軸の向こう側の縦の線も同じ平面に乗る
                if surface.period().is_none() || dot(surface.normal(q), surface.normal(p)) > 0.0 {
                    out.push(Hit {
                        v: surface.uv(q)[1],
                        rightward: to.1 >= 0.0,
                        clear: self.ends.iter().all(|&e| distance(e, q) > 20.0 * TOLERANCE),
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

impl Patch<'_> {
    /// 曲面の上の点が、面のどこにあるか。
    pub fn locate(&self, p: P3) -> Place {
        if !self.bounds.holds(p) {
            return Place::Out;
        }
        if self.spans.iter().any(|s| s.touches(p)) {
            return Place::On;
        }
        let (right, v) = (self.surface.rightward(p), self.surface.uv(p)[1]);
        let mut hits = Vec::new();
        self.spans
            .iter()
            .for_each(|s| s.hits(self.surface, p, right, &mut hits));
        match hits.iter().filter(|h| h.v < v).count() % 2 {
            1 => Place::In,
            _ => Place::Out,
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
        let patch = |id: &FaceId| {
            let face = &body.faces()[id.index()];
            let coedges = face.loops.iter().flatten();
            let spans: Vec<Span> = coedges.map(|c| body.span(c.edge)).collect();
            // どちらの曲面も縦の線がまっすぐなので、面は縁の箱に収まる
            let bounds = spans.iter().fold(Bounds::EMPTY, |b, s| b.join(&s.bounds()));
            Patch {
                surface: &face.surface,
                flipped: face.flipped,
                spans,
                bounds,
            }
        };
        Scene {
            patches: faces.iter().map(patch).collect(),
        }
    }

    pub fn locate(&self, p: P3) -> Result<Place> {
        let on = |f: &Patch| {
            f.bounds.holds(p) && f.surface.height(p).abs() < TOLERANCE && f.locate(p) != Place::Out
        };
        if self.patches.iter().any(on) {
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
