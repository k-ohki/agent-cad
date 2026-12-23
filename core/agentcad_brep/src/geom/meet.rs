//! 2 つの曲面の交わり。種類の組ごとの表。
//!
//! 交わりは、果てのない曲面どうしの、果てのない曲線で答える。面の中に入る部分を選ぶのは、使う側の仕事。

use super::traced::trace;
use super::{
    coaxial, Cone, Crossings, Curve, Cylinder, Extruded, Form, Plane, Revolved, Saddle, Spline, Surface,
    Torus,
};
use crate::error::{Error, Result};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Meet {
    /// 同じ曲面。`aligned` は法線の向きも同じか
    Same { aligned: bool },
    /// 交線（無ければ空）
    Along(Vec<Curve>),
}

use Meet::{Along, Same};

/// 交わりを使う範囲。平行かどうかは、この範囲の中で `TOLERANCE` より離れるかで決める。
/// 向きのごくわずかな違い（1e-9 rad など）を、遠くの交線と取り違えないため。
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub center: P3,
    pub reach: f64,
}

impl Near {
    pub fn is_parallel(&self, sine: f64) -> bool {
        sine < PARALLEL || sine * self.reach < TOLERANCE / 2.0
    }

    /// 軸の上の、範囲の中心にいちばん近い点。
    fn foot(&self, axis: &Frame) -> P3 {
        along(axis.origin, axis.z, dot(sub(self.center, axis.origin), axis.z))
    }
}

pub fn meet(a: &Surface, b: &Surface, near: Near) -> Result<Meet> {
    match (a, b) {
        (Surface::Plane(a), Surface::Plane(b)) => Ok(planes(a, b, near)),
        (Surface::Plane(a), Surface::Cylinder(b)) | (Surface::Cylinder(b), Surface::Plane(a)) => {
            Ok(Along(plane_and_cylinder(a, b, near)))
        }
        (Surface::Cylinder(a), Surface::Cylinder(b)) => cylinders(a, b, near),
        _ => {
            if let Some(found) = coaxial::meet(a, b, near) {
                return Ok(found);
            }
            let by_formula = match (a, b) {
                (Surface::Plane(p), Surface::Cone(c)) | (Surface::Cone(c), Surface::Plane(p)) => {
                    plane_and_cone(p, c)
                }
                (Surface::Plane(p), Surface::Torus(t)) | (Surface::Torus(t), Surface::Plane(p)) => {
                    plane_along_torus(p, t)
                }
                (Surface::Plane(p), Surface::Revolved(r)) | (Surface::Revolved(r), Surface::Plane(p)) => {
                    plane_along_revolved(p, r)
                }
                (Surface::Plane(p), Surface::Extruded(e)) | (Surface::Extruded(e), Surface::Plane(p)) => {
                    Some(plane_and_extruded(p, e, near))
                }
                (Surface::Cylinder(c), Surface::Extruded(e))
                | (Surface::Extruded(e), Surface::Cylinder(c)) => cylinder_beside_extruded(c, e, near),
                (Surface::Extruded(a), Surface::Extruded(b)) => match extruded_side_by_side(a, b, near)? {
                    Some(found) => return Ok(found),
                    None => None,
                },
                _ => None,
            };
            by_formula.map_or_else(|| along_both(a, b, near), |curves| Ok(Along(curves)))
        }
    }
}

/// 式の無い組: 片方の曲面に網を張り、もう片方を通る点から追う。
fn along_both(a: &Surface, b: &Surface, near: Near) -> Result<Meet> {
    // 使う所より少し広く追い、線の端が面の縁より外に出るようにする
    let reach = near.reach * 1.05 + 1e3 * TOLERANCE;
    // 小さいほうの曲面に張ると、網の目が細かい
    let size = |s: &Surface| s.bounds().map_or(f64::INFINITY, |b| distance(b.lo, b.hi));
    let (a, b) = if size(b) < size(a) { (b, a) } else { (a, b) };
    let mut lines = a.net(near.center, reach);
    lines.retain(|l| !matches!(b.crossings(l), Crossings::Within));
    trace(a, b, &lines, near.center, reach).map(Along)
}

/// 円すいを切る平面。頂点を通れば直線、1 周ぐるりと切れば楕円。開いた曲線（双曲線・放物線）では `None`。
fn plane_and_cone(plane: &Plane, cone: &Cone) -> Option<Vec<Curve>> {
    let (n, f, k) = (plane.0.z, &cone.frame, cone.slope);
    let (lean, height) = (dot(n, f.z), plane.height(f.origin));
    let across = along(n, f.z, -lean); // 軸に直角な成分
    let tilt = norm(across);
    let out = scale(across, 1.0 / tilt);
    if height.abs() < TOLERANCE {
        // 母線の向き z + k(out cos t + side sin t) が平面に乗る t
        let cos = -lean / (k * tilt);
        if cos.abs() > 1.0 {
            return Some(vec![]);
        }
        let side = cross(f.z, out);
        let sin = (1.0 - cos * cos).sqrt();
        let line = |sin: f64| Curve::Line {
            origin: f.origin,
            direction: unit(add(f.z, scale(add(scale(out, cos), scale(side, sin)), k))),
        };
        return Some(if sin < 1e-9 {
            vec![line(0.0)]
        } else {
            vec![line(-sin), line(sin)]
        });
    }
    // 傾きの向きの 2 本の母線 z ± k·out が、両方とも頂点の先で平面に当たるか
    let hit = |sign: f64| {
        let d = along(f.z, out, sign * k);
        -height / dot(d, n)
    };
    let (s, t) = (hit(1.0), hit(-1.0));
    if (k * tilt - lean.abs()).abs() < 1e-9 || (s > 0.0) != (t > 0.0) {
        return None;
    }
    if s < 0.0 {
        return Some(vec![]);
    }
    let end = |v: f64, sign: f64| along(along(f.origin, f.z, v), out, sign * k * v);
    let (p, q) = (end(s, 1.0), end(t, -1.0));
    let center = scale(add(p, q), 0.5);
    let [x, y, z] = f.local(center);
    let short = ((k * z).powi(2) - x * x - y * y).max(0.0).sqrt();
    let y = unit(cross(n, unit(sub(p, q))));
    Some(vec![Curve::Ellipse {
        center,
        x: scale(sub(p, q), 0.5),
        y: scale(y, short),
    }])
}

/// 軸を含む平面で切ったトーラスは、2 つの円。ほかの平面では `None`。
fn plane_along_torus(plane: &Plane, torus: &Torus) -> Option<Vec<Curve>> {
    let (n, f) = (plane.0.z, &torus.frame);
    let is_along = dot(n, f.z).abs() * (torus.major.abs() + torus.minor) < TOLERANCE / 2.0
        && plane.height(f.origin).abs() < TOLERANCE / 2.0;
    is_along.then(|| {
        let out = unit(cross(f.z, n));
        let circle = |out: P3| {
            Curve::circle(
                &Frame::new(along(f.origin, out, torus.major), out, f.z),
                torus.minor,
            )
        };
        vec![circle(out), circle(scale(out, -1.0))]
    })
}

/// 軸を含む平面で切った回転面は、母線とその鏡映し。ほかの平面では `None`。
fn plane_along_revolved(plane: &Plane, surface: &Revolved) -> Option<Vec<Curve>> {
    let (n, f) = (plane.0.z, &surface.frame);
    let far = surface.bounds().map_or(1.0, |b| distance(b.lo, b.hi));
    let is_along =
        dot(n, f.z).abs() * far < TOLERANCE / 2.0 && plane.height(f.origin).abs() < TOLERANCE / 2.0;
    is_along.then(|| {
        let out = unit(cross(f.z, n));
        vec![surface.meridian(out), surface.meridian(scale(out, -1.0))]
    })
}

fn plane_and_extruded(plane: &Plane, wall: &Extruded, near: Near) -> Vec<Curve> {
    let (n, f) = (plane.0.z, &wall.frame);
    let lean = dot(n, f.z);
    if near.is_parallel(lean.abs()) {
        // 掃いた向きに平行な平面: 直線
        let flat = [dot(n, f.x), dot(n, f.y)];
        let size = norm2(flat);
        let foot = along(near.center, n, -plane.height(near.center));
        let foot = along(foot, f.z, -dot(sub(foot, f.origin), f.z));
        let on = wall
            .chain
            .on_line(flat.map(|v| v / size), dot(n, sub(foot, f.origin)) / size);
        return on.into_iter().map(|x| wall.upright(x)).collect();
    }
    // 制御点を、掃いた向きに平面の上へ移す
    let place = |p: P2| {
        let q = f.point(p, 0.0);
        along(q, f.z, -plane.height(q) / lean)
    };
    let foot = place(wall.chain.point(0.0));
    let on = plane.0.moved_to(foot);
    let chain = wall.chain.mapped(|p| {
        let [x, y, _] = on.local(place(p));
        [x, y]
    });
    vec![Curve::Spline(Box::new(Spline { plane: on, chain }))]
}

/// 向きの平行な円筒。ほかの向きでは `None`。
fn cylinder_beside_extruded(cylinder: &Cylinder, wall: &Extruded, near: Near) -> Option<Vec<Curve>> {
    let f = &wall.frame;
    near.is_parallel(norm(cross(cylinder.frame.z, f.z))).then(|| {
        let ([x, y, _], r) = (f.local(near.foot(&cylinder.frame)), cylinder.radius);
        let on = wall
            .chain
            .on_conic([[1.0 / r, 0.0], [0.0, 1.0 / r]], [-x / r, -y / r], r);
        on.into_iter().map(|x| wall.upright(x)).collect()
    })
}

/// 向きの平行な、掃いた面どうし。ほかの向きでは `None`。
fn extruded_side_by_side(a: &Extruded, b: &Extruded, near: Near) -> Result<Option<Meet>> {
    if !near.is_parallel(norm(cross(a.frame.z, b.frame.z))) {
        return Ok(None);
    }
    let level = near.foot(&a.frame);
    let other = b.chain.mapped(|p| {
        let q = b.frame.point(p, 0.0);
        let q = along(
            q,
            b.frame.z,
            dot(sub(level, q), a.frame.z) / dot(a.frame.z, b.frame.z),
        );
        let [x, y, _] = a.frame.local(q);
        [x, y]
    });
    let (own_on, on_own) = (a.chain.lies_on(&other), other.lies_on(&a.chain));
    if own_on || on_own {
        let p = match own_on {
            true => a.point([0.0, 0.0]),
            false => b.point([0.0, 0.0]),
        };
        return Ok(Some(Same {
            aligned: dot(a.normal(p), b.normal(p)) > 0.0,
        }));
    }
    let at = a
        .chain
        .meets(&other)
        .ok_or(Error::Unsupported("スプラインの面が途中まで重なる形"))?;
    Ok(Some(Along(at.into_iter().map(|(x, _)| a.upright(x)).collect())))
}

fn planes(a: &Plane, b: &Plane, near: Near) -> Meet {
    // a の上の、範囲の中心に近い点
    let from = along(near.center, a.0.z, -a.height(near.center));
    let Plane(a) = a;
    let direction = cross(a.z, b.0.z);
    let sine = norm(direction);
    if near.is_parallel(sine) {
        return match b.height(from).abs() < TOLERANCE {
            true => Same {
                aligned: dot(a.z, b.0.z) > 0.0,
            },
            false => Along(vec![]),
        };
    }
    // a の中を、b へまっすぐ近づく
    let direction = scale(direction, 1.0 / sine);
    let toward = cross(direction, a.z);
    let origin = along(from, toward, -b.height(from) / dot(toward, b.0.z));
    Along(vec![Curve::Line { origin, direction }])
}

fn plane_and_cylinder(plane: &Plane, cylinder: &Cylinder, near: Near) -> Vec<Curve> {
    let (n, axis, r) = (plane.0.z, cylinder.frame.z, cylinder.radius);
    let middle = near.foot(&cylinder.frame);
    let (lean, height) = (dot(n, axis), plane.height(middle));
    if near.is_parallel(lean.abs()) {
        // 軸に平行な平面: 0〜2 本の直線
        let foot = along(middle, n, -height);
        let side = unit(cross(axis, n));
        let line = |w: f64| Curve::Line {
            origin: along(foot, side, w),
            direction: axis,
        };
        return if height.abs() > r + TOLERANCE {
            vec![]
        } else if height.abs() > r - TOLERANCE {
            vec![line(0.0)]
        } else {
            let half = (r * r - height * height).sqrt();
            vec![line(-half), line(half)]
        };
    }
    let center = along(middle, axis, -height / lean);
    let across = cross(axis, n);
    let short = if norm(across) < PARALLEL {
        cylinder.frame.x // 軸に直角な平面: 円
    } else {
        unit(across)
    };
    vec![Curve::Ellipse {
        center,
        x: scale(short, r),
        y: scale(unit(cross(n, short)), r / lean.abs()),
    }]
}

fn cylinders(a: &Cylinder, b: &Cylinder, near: Near) -> Result<Meet> {
    let from = near.foot(&a.frame);
    let between = sub(near.foot(&b.frame), from);
    let turn = cross(a.frame.z, b.frame.z);
    if near.is_parallel(norm(turn)) {
        let across = along(between, a.frame.z, -dot(between, a.frame.z));
        let d = norm(across);
        if d < TOLERANCE {
            return Ok(match (a.radius - b.radius).abs() < TOLERANCE {
                true => Same { aligned: true },
                false => Along(vec![]),
            });
        }
        // 軸の向きから見ると、2 つの円の交わり
        let toward = scale(across, 1.0 / d);
        let x = (d * d + a.radius.powi(2) - b.radius.powi(2)) / (2.0 * d);
        let line = |y: f64| Curve::Line {
            origin: along(along(from, toward, x), cross(a.frame.z, toward), y),
            direction: a.frame.z,
        };
        let (gap, nested) = (d - a.radius - b.radius, (a.radius - b.radius).abs() - d);
        return Ok(Along(if gap.max(nested) > TOLERANCE {
            vec![]
        } else if gap.max(nested) > -TOLERANCE {
            vec![line(0.0)]
        } else {
            let y = (a.radius.powi(2) - x * x).sqrt();
            vec![line(-y), line(y)]
        }));
    }
    let gap = dot(between, unit(turn)).abs();
    if gap > a.radius + b.radius + TOLERANCE {
        return Ok(Along(vec![]));
    }
    if gap < TOLERANCE && (a.radius - b.radius).abs() < TOLERANCE {
        // 同じ太さで軸が交わる: 2 つの軸の中間の平面で切った、2 つの楕円
        let n = unit(turn);
        let s = dot(cross(between, b.frame.z), n) / norm(turn);
        let center = along(from, a.frame.z, s);
        let cut = |middle: P3| {
            let plane = Plane(Frame::new(center, n, unit(middle)));
            plane_and_cylinder(&plane, a, near)
        };
        let (p, q) = (a.frame.z, b.frame.z);
        return Ok(Along([cut(add(p, q)), cut(sub(p, q))].concat()));
    }
    match Saddle::between(a, b) {
        Some(curves) => Ok(Along(curves.map(|s| Curve::Saddle(Box::new(s))).to_vec())),
        // 細いほうがはみ出して、縁をかすめる形
        None => along_both(&Surface::Cylinder(a.clone()), &Surface::Cylinder(b.clone()), near),
    }
}
