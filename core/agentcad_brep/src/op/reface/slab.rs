//! 面 1 枚と、それを動かした面の間の立体（層）。シェルの層（[`super::layers`]）と、抜き勾配のくさび（[`super::wedges`]）の共通の組み立て。
//!
//! ```text
//!   元の面   ━━━━━━━━          縁ごとの横の壁と、角の行き先は、呼ぶ側が決める。
//!   横の壁 → │ 層   │          動かない縁では、元の面と動かした面がじかにつながり、
//!   動かした面 ────────          横の壁は無い（くさびの刃先）
//! ```

use super::clash::{self, HIT};
use super::Line;
use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::{Curve, Surface};
use crate::math::*;
use crate::op::outline::{backward, forward};
use crate::topo::{Body, Coedge, Draft, EdgeId, FaceId, VertexId};

/// 引く（足す）立体と、面ごとに、どの面を動かしたものか。
pub type Layer = (Body, Vec<Option<FaceId>>);

pub struct Slab<'a> {
    pub body: &'a Body,
    pub face: FaceId,
    /// 動かした曲面
    pub far: &'a Surface,
    /// 立体の外の側に作るか
    pub adds: bool,
    /// 縁に沿って立つ横の壁と、それが動かない面の続きなら、その面
    pub wall: &'a dyn Fn(Coedge) -> Result<(Surface, Option<FaceId>)>,
    /// 角の行き先。前後の縁の横の壁の上にある
    pub corner: &'a dyn Fn(P3, [&Surface; 2]) -> P3,
    /// 縁の途中の点の、横の壁の上での行き先
    pub along: &'a dyn Fn(P3, &Surface) -> P3,
}

/// 角の、元の面の上の頂点と、行き先の頂点と、その間の縁（輪だけの縁と、動かない角には無い）。
#[derive(Clone, Copy)]
struct Post {
    ends: [VertexId; 2],
    /// 行き先が、動かした円すいの頂点か
    is_tip: bool,
    edge: Option<EdgeId>,
}

impl Slab<'_> {
    pub fn build(&self) -> Result<Layer> {
        let face = &self.body.faces()[self.face.index()];
        let mut draft = Draft::default();
        let mut seen: Vec<VertexId> = Vec::new();
        let (mut near_loops, mut far_loops, mut sides) = (Vec::new(), Vec::new(), Vec::new());
        for around in &face.loops {
            let walls: Vec<_> = around.iter().map(|&c| (self.wall)(c)).collect::<Result<_>>()?;
            let n = around.len();
            let mut posts = Vec::with_capacity(n);
            for (i, &c) in around.iter().enumerate() {
                let v = self.body.ends(c)[0];
                if seen.contains(&v) {
                    return Err(Error::Unsupported(
                        "1 点でくびれた面の、食い込むほど大きな動かし方",
                    ));
                }
                seen.push(v);
                posts.push(self.post(
                    &mut draft,
                    self.body.vertex(v),
                    [&walls[(i + n - 1) % n].0, &walls[i].0],
                )?);
            }
            let (mut near_loop, mut far_loop) = (Vec::new(), Vec::new());
            for (i, (&c, (wall, own))) in around.iter().zip(walls).enumerate() {
                let (up, down) = (posts[i], posts[(i + 1) % n]);
                let run = self.body.run(c);
                let near = draft.edge(run.curve.clone(), run.range, [up.ends[0], down.ends[0]]);
                near_loop.push(forward(near));
                if [0.0, 0.3, 0.7, 1.0].iter().all(|&s| self.is_still(run.point(s))) {
                    far_loop.push(forward(near));
                    continue;
                }
                let ends = [up, down].map(|p| p.ends[1]);
                // 丸みが、ちょうど円すいの頂点で終わる: 行き先の縁は 1 点に縮む
                let is_point = up.is_tip && down.is_tip;
                let far = match is_point {
                    true => None,
                    false => Some(self.far_edge(&mut draft, c, &wall, ends, n == 1)?),
                };
                far_loop.extend(far.map(forward));
                // 立体の外の側にある縁を逆に、中の側の縁をそのまま使う
                let (outer, inner) = if self.adds {
                    (far, Some(near))
                } else {
                    (Some(near), far)
                };
                // 柱は、面の側から離した側へ向かう
                let post = |p: Post, inward: bool| {
                    p.edge.map(|edge| Coedge {
                        edge,
                        forward: inward != self.adds,
                    })
                };
                let loops = match n {
                    1 => [outer.map(backward), inner.map(forward)]
                        .into_iter()
                        .flatten()
                        .map(|c| vec![c])
                        .collect(),
                    _ => {
                        let steps = [
                            outer.map(backward),
                            post(up, true),
                            inner.map(forward),
                            post(down, false),
                        ];
                        vec![steps.into_iter().flatten().collect()]
                    }
                };
                let p = run.point(0.5);
                let sweep = run.range.1 - run.range.0;
                let ahead = scale(run.curve.velocity(run.range.0 + sweep / 2.0), sweep);
                let outside = scale(face.surface.normal(p), if face.flipped { -1.0 } else { 1.0 });
                let outward = cross(ahead, outside);
                let flipped = dot(outward, wall.normal(p)) < 0.0;
                sides.push((wall, flipped, loops, own));
            }
            near_loops.push(near_loop);
            if !far_loop.is_empty() {
                far_loops.push(far_loop);
            }
        }
        let turned = |loops: Vec<Vec<Coedge>>| -> Vec<Vec<Coedge>> {
            let back = |l: Vec<Coedge>| l.into_iter().rev().map(|c| backward(c.edge)).collect();
            loops.into_iter().map(back).collect()
        };
        // 外の側のふたは、元の面と同じ向き
        let (near_loops, far_loops) = match self.adds {
            true => (turned(near_loops), far_loops),
            false => (near_loops, turned(far_loops)),
        };
        draft.face(face.surface.clone(), face.flipped != self.adds, near_loops);
        draft.face(self.far.clone(), face.flipped == self.adds, far_loops);
        let mut from = vec![None, Some(self.face)];
        for (surface, flipped, loops, own) in sides {
            draft.face(surface, flipped, loops);
            from.push(own);
        }
        Ok((draft.finish_after(clash::check)?, from))
    }

    /// 動かした面が、元の点をそのまま通るか。
    fn is_still(&self, p: P3) -> bool {
        self.far.height(p).abs() < TOLERANCE
    }

    /// 動かした面が円すいなら、その頂点。
    fn tip(&self) -> Option<P3> {
        match self.far {
            Surface::Cone(cone) => Some(cone.frame.origin),
            _ => None,
        }
    }

    fn post(&self, draft: &mut Draft, p: P3, walls: [&Surface; 2]) -> Result<Post> {
        let near = draft.vertex(p);
        if self.is_still(p) {
            return Ok(Post {
                ends: [near; 2],
                is_tip: false,
                edge: None,
            });
        }
        // 円すいの頂点では、面の向きが決まらず、方程式では解けない。横の壁がどれも頂点を通るなら、行き先は頂点
        let tip = self.tip();
        let tip = tip.filter(|&tip| walls.iter().all(|w| w.height(tip).abs() < TOLERANCE));
        let q = tip.unwrap_or_else(|| (self.corner)(p, walls));
        let length = distance(p, q);
        let direction = scale(sub(q, p), 1.0 / length);
        let is_on = |s: &Surface| {
            [0.3, 0.7, 1.0]
                .iter()
                .all(|w| s.height(along(p, direction, w * length)).abs() < TOLERANCE)
        };
        if !walls.into_iter().all(is_on) || !self.is_still(q) {
            return Err(Error::Unsupported("角のまわりの曲がった面へ食い込む動かし方"));
        }
        // 頂点には、いくつもの角が集まる
        let met = tip.and_then(|tip| draft.vertices.iter().position(|&v| distance(v, tip) < TOLERANCE));
        let far = met.map_or_else(|| draft.vertex(q), |v| VertexId(v as u32));
        let ends = [near, far];
        let is_ring = std::ptr::eq(walls[0], walls[1]);
        let edge = (!is_ring).then(|| draft.edge(Curve::Line { origin: p, direction }, (0.0, length), ends));
        Ok(Post {
            ends,
            is_tip: tip.is_some(),
            edge,
        })
    }

    /// 動かした面の縁を足す。
    fn far_edge(
        &self,
        draft: &mut Draft,
        c: Coedge,
        wall: &Surface,
        ends: [VertexId; 2],
        is_ring: bool,
    ) -> Result<EdgeId> {
        let line = self.far_line(c, wall)?;
        let range = line
            .between(ends.map(|v| draft.vertices[v.index()]), is_ring)?
            .ok_or(HIT)?;
        Ok(draft.edge(line.curve, range, ends))
    }

    /// 動かした面の縁の曲線。
    fn far_line(&self, c: Coedge, wall: &Surface) -> Result<Line> {
        let run = self.body.run(c);
        let at = |s: f64| (self.along)(run.point(s), wall);
        let mut bounds = Bounds::EMPTY;
        (0..=8).for_each(|k| bounds.include(at(f64::from(k) / 8.0)));
        let near = Near {
            center: scale(add(bounds.lo, bounds.hi), 0.5),
            reach: distance(bounds.lo, bounds.hi),
        };
        let curves = match meet(self.far, wall, near)? {
            Meet::Along(curves) => curves,
            Meet::Same { .. } => vec![],
        };
        let middle = at(0.5);
        let off = |c: &Curve| distance(c.point(c.parameter(middle)), middle);
        let best = curves.into_iter().min_by(|a, b| off(a).total_cmp(&off(b)));
        let curve = best.filter(|c| off(c) < JOINT).ok_or(HIT)?;
        let sweep = run.range.1 - run.range.0;
        let before = run.curve.velocity(run.range.0 + sweep / 2.0);
        let after = curve.velocity(curve.parameter(middle));
        Ok(Line {
            sense: (dot(before, after) * sweep).signum(),
            curve,
            turn: if run.curve.is_periodic() { sweep.abs() } else { 0.0 },
        })
    }
}
