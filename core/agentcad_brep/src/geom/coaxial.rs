//! 軸を共有する回転面どうしの交わり。
//!
//! 軸を含む平面で切ると、どの面も 1 本の線か円弧になる（母線）。交わりは、母線の交点を軸のまわりに回した円。
//! 接している所（円筒の端を丸めたトーラスなど）も、平面の中の 2 本の線の話になるので、確かに求まる。

use super::meet::{Meet, Near, PARTLY_SAME};
use super::{Chain, Curve, Form, Surface};
use crate::error::Result;
use crate::math::*;

/// 曲面がどう回転面に見えるか。
enum Spine<'a> {
    /// 平面: 法線に平行な、どの軸のまわりにも
    Normal(P3),
    /// 球: 中心を通る、どの軸のまわりにも
    Center(P3),
    Axis(&'a Frame),
    /// 回転面ではない
    None,
}

fn spine(s: &Surface) -> Spine<'_> {
    match s {
        Surface::Plane(s) => Spine::Normal(s.0.z),
        Surface::Sphere(s) => Spine::Center(s.center()),
        Surface::Cylinder(s) => Spine::Axis(&s.frame),
        Surface::Cone(s) => Spine::Axis(&s.frame),
        Surface::Torus(s) => Spine::Axis(&s.frame),
        Surface::Revolved(s) => Spine::Axis(&s.frame),
        Surface::Extruded(_)
        | Surface::Lofted(_)
        | Surface::Tube(_)
        | Surface::Canal(_)
        | Surface::Nurbs(_) => Spine::None,
    }
}

/// 母線。座標は (軸からの距離, 軸に沿った高さ)。
#[derive(Clone)]
enum Meridian {
    Line { at: P2, along: P2 },
    Arc { center: P2, radius: f64 },
    Smooth(Chain),
}

use Meridian::{Arc, Line, Smooth};

fn meridian(s: &Surface, axis: &Frame) -> Meridian {
    let level = |p: P3| dot(sub(p, axis.origin), axis.z);
    match s {
        Surface::Plane(s) => Line {
            at: [0.0, level(along(axis.origin, s.0.z, -s.height(axis.origin)))],
            along: [1.0, 0.0],
        },
        Surface::Cylinder(s) => Line {
            at: [s.radius, 0.0],
            along: [0.0, 1.0],
        },
        Surface::Cone(s) => {
            let k = s.slope.hypot(1.0);
            Line {
                at: [0.0, level(s.frame.origin)],
                along: [s.slope / k, dot(s.frame.z, axis.z).signum() / k],
            }
        }
        Surface::Sphere(s) => Arc {
            center: [0.0, level(s.center())],
            radius: s.radius,
        },
        Surface::Torus(s) => Arc {
            center: [s.major, level(s.frame.origin)],
            radius: s.minor,
        },
        Surface::Revolved(s) => {
            let (from, up) = (level(s.frame.origin), dot(s.frame.z, axis.z).signum());
            Smooth(s.chain.mapped(|[r, z]| [r, from + up * z]))
        }
        // 回転面ではないので、ここには来ない
        Surface::Extruded(_)
        | Surface::Lofted(_)
        | Surface::Tube(_)
        | Surface::Canal(_)
        | Surface::Nurbs(_) => Line {
            at: [0.0; 2],
            along: [1.0, 0.0],
        },
    }
}

/// 両方の面に共通の軸。
fn shared_axis(a: &Surface, b: &Surface, near: Near) -> Option<Frame> {
    let framed = |origin: P3, z: P3| {
        let x = sideways(z);
        Frame::new(origin, x, cross(z, x))
    };
    let parallel = |z: P3, w: P3| near.is_parallel(norm(cross(z, w)));
    let off = |f: &Frame, p: P3| {
        let d = sub(p, f.origin);
        norm(along(d, f.z, -dot(d, f.z)))
    };
    match (spine(a), spine(b)) {
        (Spine::None, _) | (_, Spine::None) | (Spine::Normal(_), Spine::Normal(_)) => None,
        (Spine::Axis(f), Spine::Normal(n)) | (Spine::Normal(n), Spine::Axis(f)) => {
            parallel(f.z, n).then_some(*f)
        }
        (Spine::Axis(f), Spine::Center(c)) | (Spine::Center(c), Spine::Axis(f)) => {
            (off(f, c) < TOLERANCE / 2.0).then_some(*f)
        }
        (Spine::Axis(f), Spine::Axis(g)) => {
            let level = along(g.origin, g.z, dot(sub(near.center, g.origin), g.z));
            (parallel(f.z, g.z) && off(f, level) < TOLERANCE / 2.0).then_some(*f)
        }
        (Spine::Center(c), Spine::Normal(n)) | (Spine::Normal(n), Spine::Center(c)) => Some(framed(c, n)),
        (Spine::Center(c), Spine::Center(d)) => match distance(c, d) {
            gap if gap < TOLERANCE => Some(framed(c, [0.0, 0.0, 1.0])),
            _ => Some(framed(c, unit(sub(d, c)))),
        },
    }
}

/// 軸を共有していれば、交わり。していなければ `None`。
pub fn meet(a: &Surface, b: &Surface, near: Near) -> Result<Option<Meet>> {
    let Some(axis) = shared_axis(a, b, near) else {
        return Ok(None);
    };
    let (p, q) = (meridian(a, &axis), meridian(b, &axis));
    if is_same(&p, &q) {
        let on = near_point(a, near.center);
        return Ok(Some(Meet::Same {
            aligned: dot(a.normal(on), b.normal(on)) > 0.0,
        }));
    }
    if let (Line { at, along }, Smooth(chain)) | (Smooth(chain), Line { at, along }) = (&p, &q) {
        let ([x, y, z], across) = (axis.local(near.center), [-along[1], along[0]]);
        if chain.runs_along(across, dot2(*at, across), [x.hypot(y), z], near.reach) {
            return Err(PARTLY_SAME);
        }
    }
    let mut at = cross_points(&p, &q);
    // 軸の上の点は、円にならない（触れるだけ）。母線の、曲面でない側（円すいの頂点の向こうなど）も除く
    at.retain(|&[r, z]| {
        let p = axis.point([r, 0.0], z);
        r > TOLERANCE && a.height(p).abs() < TOLERANCE && b.height(p).abs() < TOLERANCE
    });
    let circle = |[r, z]: P2| Curve::circle(&axis.moved_to(along(axis.origin, axis.z, z)), r);
    Ok(Some(Meet::Along(at.into_iter().map(circle).collect())))
}

/// 曲面の上の、p に近い点。
fn near_point(s: &Surface, p: P3) -> P3 {
    // 軸や中心では向きが決まらないので、少しずらす
    let p = add(p, [1.3e-3, 2.1e-3, -1.7e-3]);
    along(p, s.normal(p), -s.height(p))
}

fn is_same(a: &Meridian, b: &Meridian) -> bool {
    match (a, b) {
        (Smooth(a), Smooth(b)) => a.lies_on(b) || b.lies_on(a),
        (&Line { at, along: d }, &Line { at: p, along: e }) => {
            cross2(d, e).abs() < 1e-9
                && cross2(sub2(p, at), d).abs() < TOLERANCE
                && d[0] * e[0] + d[1] * e[1] > -0.5
                || cross2(d, e).abs() < 1e-9 && d[0].abs() < 1e-9 && (p[0] - at[0]).abs() < TOLERANCE
        }
        (&Arc { center: c, radius: r }, &Arc { center: d, radius: s }) => {
            distance2(c, d) < TOLERANCE && (r - s).abs() < TOLERANCE
        }
        _ => false,
    }
}

/// 2 本の母線の交点。接しているときは 1 つ。
fn cross_points(a: &Meridian, b: &Meridian) -> Vec<P2> {
    let on = |at: P2, d: P2, t: f64| [at[0] + d[0] * t, at[1] + d[1] * t];
    match (a, b) {
        (Smooth(c), &Line { at, along: d }) | (&Line { at, along: d }, Smooth(c)) => {
            let n = [d[1], -d[0]];
            c.on_line(n, dot2(n, at))
                .into_iter()
                .map(|x| c.point(x))
                .collect()
        }
        (Smooth(c), &Arc { center, radius: r }) | (&Arc { center, radius: r }, Smooth(c)) => {
            let shift = center.map(|v| -v / r);
            let on = c.on_conic([[1.0 / r, 0.0], [0.0, 1.0 / r]], shift, r);
            on.into_iter().map(|x| c.point(x)).collect()
        }
        (Smooth(c), Smooth(d)) => {
            let at = c.meets(d).unwrap_or_default().into_iter();
            at.map(|(x, _)| c.point(x)).collect()
        }
        (&Line { at, along: d }, &Line { at: p, along: e }) => match cross2(d, e) {
            turn if turn.abs() < 1e-9 => vec![],
            turn => vec![on(at, d, cross2(sub2(p, at), e) / turn)],
        },
        (&Line { at, along: d }, &Arc { center, radius })
        | (&Arc { center, radius }, &Line { at, along: d }) => {
            let v = sub2(center, at);
            let (foot, off) = (v[0] * d[0] + v[1] * d[1], cross2(d, v).abs());
            if off > radius + TOLERANCE {
                vec![]
            } else if off > radius - TOLERANCE {
                vec![on(at, d, foot)]
            } else {
                let half = (radius * radius - off * off).sqrt();
                vec![on(at, d, foot - half), on(at, d, foot + half)]
            }
        }
        (&Arc { center: c, radius: r }, &Arc { center: e, radius: s }) => {
            let gap = distance2(c, e);
            if gap < TOLERANCE {
                return vec![];
            }
            let u = sub2(e, c).map(|v| v / gap);
            let slack = (gap - r - s).max((r - s).abs() - gap);
            if slack > TOLERANCE {
                return vec![];
            }
            let x = (gap * gap + r * r - s * s) / (2.0 * gap);
            let foot = on(c, u, x);
            if slack > -TOLERANCE {
                return vec![on(c, u, x.signum() * r)];
            }
            let half = (r * r - x * x).sqrt();
            [-half, half].map(|h| on(foot, [-u[1], u[0]], h)).to_vec()
        }
    }
}
