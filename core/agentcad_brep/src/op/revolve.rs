//! 回転。断面を軸のまわりに回す。
//!
//! 断面の要素 1 つから曲面 1 枚ができる。どの曲面になるかは、要素と軸の関係で決まる。
//!
//! | 要素 | 曲面 |
//! |---|---|
//! | 軸に平行な線 | 円筒 |
//! | 軸に直角な線 | 平面（輪か円板） |
//! | 斜めの線 | 円すい |
//! | 軸の上に中心のある円弧 | 球 |
//! | ほかの円弧 | トーラス |
//! | 軸の上の線 | 何もできない（軸に沿って中が詰まっている） |

use std::f64::consts::TAU;

use crate::error::{Error, Result};
use crate::geom::section::{reversed, Region, Segment};
use crate::geom::{Cone, Curve, Cylinder, Plane, Sphere, Surface, Torus};
use crate::math::*;
use crate::op::outline::{solid_from, Made, Origin};
use crate::topo::{Coedge, Draft, EdgeId, VertexId};

/// 断面を、断面の上の 2 点を通る軸のまわりに、1 点目 → 2 点目の向きの右ねじで `angle` だけ回す。2 つ目の値は、面ごとの由来。
pub fn revolve(plane: &Frame, regions: &[Region], axis: [P2; 2], angle: f64) -> Result<Made> {
    if distance2(axis[0], axis[1]) < TOLERANCE {
        return Err(Error::Invalid("回転軸に長さがありません"));
    }
    if angle < 1e-9 || angle > TAU + 1e-9 {
        return Err(Error::Invalid("回す角度は 0° より大きく 360° 以下にしてください"));
    }
    let turn = Turn::new(plane, regions, axis, angle);
    solid_from(regions, |regions| turn.raise(regions))
}

/// 軸と、断面の座標から (軸からの距離, 軸に沿った高さ) への移し方。
struct Turn {
    /// 原点と z が軸、x が断面のある側
    frame: Frame,
    from: P2,
    along: P2,
    /// 軸の向きを上に見て、断面が右にあれば 1、左にあれば −1
    side: f64,
    /// 1 周なら `None`（端面が無い）
    angle: Option<f64>,
}

impl Turn {
    fn new(plane: &Frame, regions: &[Region], [a, b]: [P2; 2], angle: f64) -> Turn {
        let along = sub2(b, a).map(|v| v / distance2(a, b));
        let right = |p: P2| cross2(sub2(p, a), along);
        // いちばん遠い所のある側が、断面のある側
        let points = regions
            .iter()
            .flat_map(|r| r.outer.iter())
            .flat_map(|s| [s.point(0.0), s.point(0.5)]);
        let far = points
            .map(right)
            .fold(0.0, |far: f64, d| if d.abs() > far.abs() { d } else { far });
        let side = if far < 0.0 { -1.0 } else { 1.0 };
        let x = add(scale(plane.x, along[1] * side), scale(plane.y, -along[0] * side));
        let z = add(scale(plane.x, along[0]), scale(plane.y, along[1]));
        Turn {
            frame: Frame::new(plane.point(a, 0.0), x, cross(z, x)),
            from: a,
            along,
            side,
            angle: (angle < TAU - 1e-9).then_some(angle),
        }
    }

    fn moved(&self, p: P2) -> P2 {
        let d = sub2(p, self.from);
        [
            cross2(d, self.along) * self.side,
            d[0] * self.along[0] + d[1] * self.along[1],
        ]
    }

    fn segment(&self, s: &Segment) -> Segment {
        match *s {
            Segment::Line { start, end } => Segment::Line {
                start: self.moved(start),
                end: self.moved(end),
            },
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                // 向きも同じように移す。左右が入れ替わると、回る向きも逆になる
                let (sin, cos) = start.sin_cos();
                let x = (cos * self.along[1] - sin * self.along[0]) * self.side;
                let y = cos * self.along[0] + sin * self.along[1];
                Segment::Arc {
                    center: self.moved(center),
                    radius,
                    start: y.atan2(x),
                    sweep: sweep * self.side,
                }
            }
        }
    }

    /// 輪が互いに離れている断面。
    fn raise(&self, regions: &[Region]) -> Result<Made> {
        let (mut draft, mut origins) = (Draft::default(), Vec::new());
        for (region, shape) in regions.iter().enumerate() {
            let mut caps = [Vec::new(), Vec::new()];
            for (outline, segments) in shape.loops().enumerate() {
                let mut moved: Vec<Segment> = segments.iter().map(|s| self.segment(s)).collect();
                // 左右が入れ替わったら、材料が左に来るように逆に回る
                if self.side < 0.0 {
                    moved = reversed(&moved);
                }
                if moved
                    .iter()
                    .any(|s| [0.0, 0.25, 0.5, 0.75].iter().any(|&t| s.point(t)[0] < -TOLERANCE))
                {
                    return Err(Error::Invalid("断面が回転軸をまたいでいます"));
                }
                let n = segments.len();
                let number = |i: usize| if self.side < 0.0 { n - 1 - i } else { i };
                let made = self.walls(&mut draft, &moved)?;
                origins.extend(made.faces.iter().map(|&i| Origin::Side {
                    region,
                    outline,
                    segment: number(i),
                }));
                for (cap, rim) in caps.iter_mut().zip(made.caps) {
                    cap.push(rim);
                }
            }
            if let Some(angle) = self.angle {
                let [first, last] = caps;
                let f = &self.frame;
                // 始まりの端面は、回す向きの反対から見る。輪は、そこから見て反時計回り
                draft.face(
                    Surface::Plane(Plane(Frame::new(f.origin, f.x, f.z))),
                    false,
                    first,
                );
                let out = self.radial(angle);
                draft.face(Surface::Plane(Plane(Frame::new(f.origin, f.z, out))), false, last);
                origins.extend([Origin::Bottom { region }, Origin::Top { region }]);
            }
        }
        Ok((draft.finish()?, origins))
    }

    /// 角度 t だけ回した、軸から外への向き。
    fn radial(&self, t: f64) -> P3 {
        add(scale(self.frame.x, t.cos()), scale(self.frame.y, t.sin()))
    }

    fn walls(&self, draft: &mut Draft, outline: &[Segment]) -> Result<Walls> {
        let n = outline.len();
        let is_ring = matches!(outline, [s] if s.is_circle());
        let corners: Vec<P2> = outline.iter().map(|s| s.point(0.0)).collect();
        let on_axis = |i: usize| corners[i % n][0] < TOLERANCE;
        // 角ごとの、始まりと終わりの頂点。軸の上の角は動かないので同じ点。1 周で軸の上なら、頂点は要らない
        let place = |[r, z]: P2, t: f64| along(along(self.frame.origin, self.radial(t), r), self.frame.z, z);
        let mut ends: Vec<[Option<VertexId>; 2]> = Vec::new();
        for (i, &c) in corners.iter().enumerate() {
            ends.push(match (self.angle, on_axis(i)) {
                (None, _) if is_ring || on_axis(i) => [None; 2],
                (None, _) => [Some(draft.vertex(place(c, 0.0))); 2],
                (Some(_), true) => [Some(draft.vertex(place(c, 0.0))); 2],
                (Some(angle), false) => [0.0, angle].map(|t| Some(draft.vertex(place(c, t)))),
            });
        }
        // 角が描く円。円だけの輪の始まりの点は角ではない
        let circles: Vec<Option<EdgeId>> = (0..n)
            .map(|i| match ends[i] {
                [Some(a), Some(b)] if !on_axis(i) && !is_ring => {
                    let [r, z] = corners[i];
                    let level = self.frame.moved_to(along(self.frame.origin, self.frame.z, z));
                    Some(draft.edge(Curve::circle(&level, r), (0.0, self.angle.unwrap_or(TAU)), [a, b]))
                }
                _ => None,
            })
            .collect();
        // 端面の縁。軸の上の線は、両方の端面が同じエッジを使う
        let is_core =
            |i: usize| !is_ring && on_axis(i) && on_axis(i + 1) && matches!(outline[i], Segment::Line { .. });
        let mut rims: [Vec<EdgeId>; 2] = [vec![], vec![]];
        if let Some(angle) = self.angle {
            for (k, t) in [0.0, angle].into_iter().enumerate() {
                for (i, s) in outline.iter().enumerate() {
                    let edge = match (k, is_core(i), ends[i][k], ends[(i + 1) % n][k]) {
                        (1, true, ..) => rims[0][i],
                        (_, _, Some(a), Some(b)) => {
                            let (curve, range) = self.drawn(s, t);
                            draft.edge(curve, range, [a, b])
                        }
                        _ => return Err(Error::Broken("端面の角がありません".into())),
                    };
                    rims[k].push(edge);
                }
            }
        }
        let mut faces = Vec::new();
        for (i, s) in outline.iter().enumerate() {
            if is_core(i) {
                continue;
            }
            let (surface, flipped) = self.swept(s);
            let (low, high) = (circles[i], circles[(i + 1) % n]);
            let loops = match (self.angle, is_ring) {
                (None, _) => [low.map(|e| vec![forward(e)]), high.map(|e| vec![backward(e)])]
                    .into_iter()
                    .flatten()
                    .collect(),
                (Some(_), true) => vec![vec![forward(rims[1][i])], vec![backward(rims[0][i])]],
                (Some(_), false) => {
                    let around = [
                        low.map(forward),
                        Some(forward(rims[1][i])),
                        high.map(backward),
                        Some(backward(rims[0][i])),
                    ];
                    vec![around.into_iter().flatten().collect()]
                }
            };
            draft.face(surface, flipped, loops);
            faces.push(i);
        }
        let [first, last] = rims;
        Ok(Walls {
            faces,
            caps: [
                first.into_iter().map(forward).collect(),
                last.into_iter().rev().map(backward).collect(),
            ],
        })
    }

    /// 角度 t だけ回した所での、断面の要素の曲線。
    fn drawn(&self, s: &Segment, t: f64) -> (Curve, (f64, f64)) {
        let (out, up) = (self.radial(t), self.frame.z);
        let place = |[r, z]: P2| along(along(self.frame.origin, out, r), up, z);
        match *s {
            Segment::Line { start, end } => {
                let (a, b) = (place(start), place(end));
                let length = distance(a, b);
                let direction = scale(sub(b, a), 1.0 / length);
                (Curve::Line { origin: a, direction }, (0.0, length))
            }
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let frame = Frame::new(place(center), out, up);
                (Curve::circle(&frame, radius), (start, start + sweep))
            }
        }
    }

    /// 断面の要素が描く曲面と、裏返しか。輪は材料を左に見るので、外は進む向きの右。
    fn swept(&self, s: &Segment) -> (Surface, bool) {
        let f = &self.frame;
        let level = |z: f64| along(f.origin, f.z, z);
        let down = |origin: P3| Frame::new(origin, f.x, scale(f.y, -1.0));
        match *s {
            Segment::Line {
                start: [r0, z0],
                end: [r1, z1],
            } => {
                let (dr, dz) = (r1 - r0, z1 - z0);
                if dr.abs() < TOLERANCE {
                    let (frame, radius) = (*f, (r0 + r1) / 2.0);
                    (Surface::Cylinder(Cylinder { frame, radius }), dz < 0.0)
                } else if dz.abs() < TOLERANCE {
                    let at = level((z0 + z1) / 2.0);
                    let frame = if dr > 0.0 { down(at) } else { f.moved_to(at) };
                    (Surface::Plane(Plane(frame)), false)
                } else {
                    let apex = level(z0 - r0 * dz / dr);
                    let frame = if dr * dz > 0.0 {
                        f.moved_to(apex)
                    } else {
                        down(apex)
                    };
                    let slope = (dr / dz).abs();
                    (Surface::Cone(Cone { frame, slope }), dz < 0.0)
                }
            }
            Segment::Arc {
                center: [major, z],
                radius,
                sweep,
                ..
            } => {
                let surface = if major.abs() < TOLERANCE {
                    Surface::Sphere(Sphere::new(level(z), radius))
                } else {
                    Surface::Torus(Torus {
                        frame: f.moved_to(level(z)),
                        major,
                        minor: radius,
                    })
                };
                (surface, sweep < 0.0)
            }
        }
    }
}

/// 輪 1 つ分の側面。
struct Walls {
    /// できた面の順の、要素の番号
    faces: Vec<usize>,
    /// 始まりと終わりの端面の輪
    caps: [Vec<Coedge>; 2],
}

fn forward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: true }
}

fn backward(edge: EdgeId) -> Coedge {
    Coedge { edge, forward: false }
}
