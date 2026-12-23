//! 断面から作った立体（押し出し・回転・スイープ）の面が、断面のどの要素から生まれたか。
//!
//! 面の点を断面の座標へ戻し、どの要素の上にあるかを見る。端面（蓋）は平面なので、頂点がすべて端の平面の上にあるかで
//! 決める（側面の点との距離で決めると、大きなモデルの薄い板で側面を端面と取り違える）。

use crate::curve2::{distance, Segment, P2};
use crate::facemesh::FaceMesh;
use crate::profile::{to_world, Frame};
use crate::vec3::{add, cross, dot, scale, sub, unit, P3};

/// 面の由来。Python の `kernel/base.py` の `Origin` と同じ形。
pub type Origin = (&'static str, Option<String>);

fn start() -> Origin {
    ("cap", Some("start".into()))
}

fn end() -> Origin {
    ("cap", Some("end".into()))
}

/// 断面の要素（スケッチの要素の名前と、断面の座標の曲線）。
pub type Section = Vec<(String, Segment)>;

#[derive(Clone, Copy)]
pub struct Tolerance {
    /// 曲面のメッシュの弦誤差より大きい値。
    pub curved: f64,
    /// 平面の頂点の誤差（ほぼ 0）。
    pub flat: f64,
}

/// ワールドの点 → 平面の座標 (u, v, 法線方向の高さ)。
fn local((origin, x, y): Frame, p: P3) -> P3 {
    let d = sub(p, origin);
    [dot(d, x), dot(d, y), dot(d, cross(x, y))]
}

/// 断面の座標の点がいちばん多く載っている要素。どの要素からも離れた点は「どれでもない」に 1 票。
fn side(points: impl Iterator<Item = P2>, section: &[(String, Segment)], tol: f64) -> Origin {
    let mut votes: Vec<(Option<&str>, usize)> = Vec::new();
    for p in points {
        let mut nearest = (None, f64::INFINITY);
        for (tag, curve) in section {
            let d = curve.distance_to(p);
            if d < nearest.1 {
                nearest = (Some(tag.as_str()), d);
            }
        }
        let vote = nearest.0.filter(|_| nearest.1 < tol);
        match votes.iter_mut().find(|v| v.0 == vote) {
            Some(v) => v.1 += 1,
            None => votes.push((vote, 1)),
        }
    }
    // 同数なら先に現れたほう（面積の大きい三角形から順に見ている）
    let most = votes.iter().map(|v| v.1).max();
    match votes.iter().find(|v| Some(v.1) == most) {
        Some((Some(tag), _)) => ("side", Some((*tag).into())),
        _ => ("new", None),
    }
}

pub fn extrude(face: &FaceMesh, frame: Frame, height: f64, section: &Section, tol: Tolerance) -> Origin {
    let at = |level: f64| {
        let off = |&p: &P3| (local(frame, p)[2] - level).abs() <= tol.flat;
        face.pos.iter().all(off)
    };
    if at(0.0) {
        return start();
    }
    if at(height) {
        return end();
    }
    let points = face.samples().into_iter().map(|p| {
        let [u, v, _] = local(frame, p);
        [u, v]
    });
    side(points, section, tol.curved)
}

/// いくつかの平面の断面を通る立体（ロフト・勾配の付いた押し出し）の面。両端の断面の上にある面は蓋、ほかは、
/// 平面に接している辺が、その断面のどの要素の上にあるかで決める（先の断面から順に見る）。
pub fn between(face: &FaceMesh, levels: &[(Frame, Section)], tol: Tolerance) -> Origin {
    let on = |frame: Frame, p: P3| local(frame, p)[2].abs() <= tol.flat;
    let lies_on =
        |level: Option<&(Frame, Section)>| level.is_some_and(|l| face.pos.iter().all(|&p| on(l.0, p)));
    if lies_on(levels.first()) {
        return start();
    }
    if lies_on(levels.last()) {
        return end();
    }
    for (frame, section) in levels.iter().filter(|l| !l.1.is_empty()) {
        let sides = face.tri.iter().flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]]);
        let ends = sides.map(|s| s.map(|i| face.pos[i]));
        let middles: Vec<P2> = ends
            .filter(|s| s.iter().all(|&p| on(*frame, p)))
            .map(|[a, b]| local(*frame, scale(add(a, b), 0.5)))
            .map(|[u, v, _]| [u, v])
            .collect();
        if !middles.is_empty() {
            return side(middles.into_iter(), section, tol.curved);
        }
    }
    ("new", None)
}

/// 回転で作った立体。軸に沿った位置 s と軸からの距離 r（≥ 0）を断面の座標とする。
pub struct Revolved {
    origin: P3,
    /// 軸の向き、始まりの断面の向き、回す向き。
    basis: [P3; 3],
    section: Section,
    /// 回した角度（rad）。1 周なら `None`（端面が無い）。
    angle: Option<f64>,
}

impl Revolved {
    /// 軸は断面の座標の 2 点。断面は軸の片側にあり、軸の向きに右ねじで回す前提。
    pub fn new(frame: Frame, section: &Section, [a, b]: [P2; 2], angle: f64) -> Revolved {
        let length = distance(a, b);
        let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
        let across = [-along[1], along[0]];
        // (s, across 方向の距離) の座標へ。side < 0 なら断面が反対側にあるので、距離の符号を反転する
        let turned = |c: &Segment, side: f64| {
            let to_axis = |x: f64, y: f64| {
                let (x, y) = (x - a[0], y - a[1]);
                [
                    x * along[0] + y * along[1],
                    side * (x * across[0] + y * across[1]),
                ]
            };
            match c {
                &Segment::Line(ax, ay, bx, by) => Segment::line(to_axis(ax, ay), to_axis(bx, by)),
                &Segment::Arc(cx, cy, r, start, sweep) => {
                    let [s, d] = to_axis(cx, cy);
                    let start = start - along[1].atan2(along[0]);
                    Segment::Arc(s, d, r, side * start, side * sweep)
                }
                Segment::Spline(points) => {
                    Segment::Spline(points.iter().map(|&[x, y]| to_axis(x, y)).collect())
                }
            }
        };
        let middle: f64 = section.iter().map(|(_, c)| turned(c, 1.0).point_at(0.5)[1]).sum();
        let side = if middle >= 0.0 { 1.0 } else { -1.0 };
        let (_, x, y) = frame;
        let in_plane = |d: P2| add(scale(x, d[0]), scale(y, d[1]));
        let (axis, radial) = (in_plane(along), scale(in_plane(across), side));
        Revolved {
            origin: to_world(frame, a),
            basis: [axis, radial, cross(axis, radial)],
            section: section
                .iter()
                .map(|(tag, c)| (tag.clone(), turned(c, side)))
                .collect(),
            angle: (angle < 360f64.to_radians() - 1e-11).then_some(angle),
        }
    }

    pub fn of(&self, face: &FaceMesh, tol: Tolerance) -> Origin {
        let to_axis = |&p: &P3| self.basis.map(|axis| dot(sub(p, self.origin), axis));
        let on_half_plane = |phi: f64| {
            let (sin, cos) = phi.sin_cos();
            face.pos
                .iter()
                .map(to_axis)
                .all(|[_, y, z]| (z * cos - y * sin).abs() <= tol.flat && y * cos + z * sin >= -tol.flat)
        };
        if let Some(angle) = self.angle {
            if on_half_plane(0.0) {
                return start();
            }
            if on_half_plane(angle) {
                return end();
            }
        }
        let samples = face.samples();
        let points = samples.iter().map(to_axis).map(|[s, y, z]| [s, y.hypot(z)]);
        side(points, &self.section, tol.curved)
    }
}

/// スイープで作った立体。面の点を、経路の最寄りの位置で始点の断面へ戻す。平面の経路なので、断面の向きは
/// 「経路の接線・経路の平面の法線」の組ごと回る（ねじれない）。
pub struct Swept<'a> {
    /// 経路の始点に置いた断面の平面。
    pub frame: Frame,
    pub section: &'a Section,
    pub path_frame: Frame,
    pub path: &'a [Segment],
}

impl Swept<'_> {
    /// 経路の `foot`（接線 `tangent`）にある断面の点（経路の平面の座標）を、始点の断面の座標へ。
    fn to_start(&self, [u, v, height]: P3, foot: P2, tangent: P2) -> P3 {
        let (du, dv) = (u - foot[0], v - foot[1]);
        let ahead = du * tangent[0] + dv * tangent[1];
        let beside = dv * tangent[0] - du * tangent[1];
        let (origin, first) = (self.path[0].start(), self.path[0].tangent_at(0.0));
        let at_start = [
            origin[0] + ahead * first[0] - beside * first[1],
            origin[1] + ahead * first[1] + beside * first[0],
        ];
        let (_, x, y) = self.path_frame;
        let world = add(
            to_world(self.path_frame, at_start),
            scale(unit(cross(x, y)), height),
        );
        local(self.frame, world)
    }

    /// 経路から断面の端までの距離（経路の平面の中で）。
    fn reach(&self) -> f64 {
        let start = self.path[0].start();
        let boundary = self.section.iter().flat_map(|(_, c)| c.sample());
        boundary
            .map(|p| {
                let [u, v, _] = local(self.path_frame, to_world(self.frame, p));
                distance([u, v], start)
            })
            .fold(0.0, f64::max)
    }

    pub fn origins(&self, faces: &[FaceMesh], tol: Tolerance) -> Vec<Origin> {
        let (first, last) = (&self.path[0], &self.path[self.path.len() - 1]);
        let closed = distance(first.start(), last.end()) < 1e-7;
        let reach = self.reach() + tol.curved;
        let on_path = |&p: &P3| local(self.path_frame, p);
        let is_cap = |face: &FaceMesh, foot: P2, tangent: P2| {
            face.pos.iter().map(on_path).all(|p| {
                distance([p[0], p[1]], foot) <= reach && self.to_start(p, foot, tangent)[2].abs() <= tol.flat
            })
        };
        let section_point = |p: P3| {
            let nearest = self
                .path
                .iter()
                .map(|step| {
                    let t = step.closest([p[0], p[1]]);
                    (distance(step.point_at(t), [p[0], p[1]]), step, t)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let (_, step, t) = nearest.unwrap_or((0.0, first, 0.0));
            let [u, v, _] = self.to_start(p, step.point_at(t), step.tangent_at(t));
            [u, v]
        };
        faces
            .iter()
            .map(|face| {
                if !closed && is_cap(face, first.start(), first.tangent_at(0.0)) {
                    start()
                } else if !closed && is_cap(face, last.end(), last.tangent_at(1.0)) {
                    end()
                } else {
                    let samples = face.samples();
                    side(
                        samples.iter().map(on_path).map(section_point),
                        self.section,
                        tol.curved,
                    )
                }
            })
            .collect()
    }
}
