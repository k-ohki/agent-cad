//! 立体を STEP の記録にする。
//!
//! 曲面と曲線の種類は、規格の種類にそのまま対応させる。規格に無いものだけを B スプラインに直す（[`fit`]）。
//! 位相は、このカーネルの形のまま書く（1 周するスプラインの面だけは、先に切り開いておく。[`super::open`]）。
//!
//! | 曲面 | STEP | 曲線 | STEP |
//! |---|---|---|---|
//! | 平面・円筒・円すい・球 | 同じ名前のもの | 直線・円・楕円 | 同じ名前のもの |
//! | トーラス | `TOROIDAL_SURFACE`。輪の穴がふさがる形は、円を回した面 | 平面のスプライン | 3 次の B スプライン |
//! | 掃いた面・回転面 | 元の曲線を掃いた面・回した面 | 交線など | B スプラインに直す |
//! | ロフト・管 | B スプラインに直す | | |

use std::f64::consts::TAU;

use super::open::{open, Opened};
use super::p21::{flag, list, real, Id, Sheet};
use crate::error::Result;
use crate::geom::bspline::{Grid, Knots, Strip};
use crate::geom::{fit, Chain, Curve, Surface};
use crate::math::*;
use crate::query::locate::Span;
use crate::topo::{Body, Coedge, FaceId};

/// 書いた立体: 固まりごとの記録と、面ごとの記録。
pub struct Written {
    pub solids: Vec<Id>,
    pub faces: Vec<Id>,
}

pub fn body(out: &mut Sheet, body: &Body, nesting: &[Vec<usize>]) -> Result<Written> {
    let Opened { draft, starts } = open(body);
    let vertices: Vec<Id> = draft
        .vertices
        .iter()
        .map(|&p| {
            let at = point(out, p);
            out.add(format!("VERTEX_POINT('',{at})"))
        })
        .collect();
    let mut edges = Vec::with_capacity(draft.edges.len());
    for e in &draft.edges {
        let (curve, forward) = curve(out, &e.curve, e.range)?;
        let [a, b] = e.ends.map(|v| vertices[v.index()]);
        edges.push(out.add(format!("EDGE_CURVE('',{a},{b},{curve},{})", flag(forward))));
    }
    let mut faces = Vec::with_capacity(draft.faces.len());
    for (i, (face, start)) in draft.faces.iter().zip(starts).enumerate() {
        let is_flat = matches!(face.surface, Surface::Plane(_));
        let mut bounds = Vec::new();
        for (k, l) in face.loops.iter().enumerate() {
            let turn = |out: &mut Sheet, c: &Coedge| {
                out.add(format!(
                    "ORIENTED_EDGE('',*,*,{},{})",
                    edges[c.edge.index()],
                    flag(c.forward)
                ))
            };
            let turns: Vec<Id> = l.iter().map(|c| turn(out, c)).collect();
            let ring = out.add(format!("EDGE_LOOP('',{})", list(turns)));
            // 1 周する面の 2 つの輪には、外と内の区別が無い
            let kind = if is_flat && k == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            bounds.push(out.add(format!("{kind}('',{ring},.T.)")));
        }
        if bounds.is_empty() {
            // 縁の無い面にも、輪が 1 つは要る決まり
            let at = point(out, body.point_on(FaceId(i as u32)));
            let vertex = out.add(format!("VERTEX_POINT('',{at})"));
            let ring = out.add(format!("VERTEX_LOOP('',{vertex})"));
            bounds.push(out.add(format!("FACE_BOUND('',{ring},.T.)")));
        }
        let rim: Vec<Span> = body.faces()[i]
            .loops
            .iter()
            .flatten()
            .map(|&c| body.run(c))
            .collect();
        let surface = surface(out, &face.surface, &rim, start)?;
        faces.push(out.add(format!(
            "ADVANCED_FACE('',{},{surface},{})",
            list(bounds),
            flag(!face.flipped)
        )));
    }
    let mut solids = Vec::with_capacity(nesting.len());
    for lump in nesting {
        let shells: Vec<Id> = lump
            .iter()
            .map(|&s| {
                let own = body.shells()[s].iter().map(|f| faces[f.index()]);
                out.add(format!("CLOSED_SHELL('',{})", list(own)))
            })
            .collect();
        let (outer, holes) = (shells[0], &shells[1..]);
        solids.push(if holes.is_empty() {
            out.add(format!("MANIFOLD_SOLID_BREP('',{outer})"))
        } else {
            let turn = |out: &mut Sheet, s: &Id| out.add(format!("ORIENTED_CLOSED_SHELL('',*,{s},.T.)"));
            let holes: Vec<Id> = holes.iter().map(|s| turn(out, s)).collect();
            out.add(format!("BREP_WITH_VOIDS('',{outer},{})", list(holes)))
        });
    }
    Ok(Written { solids, faces })
}

fn point(out: &mut Sheet, p: P3) -> Id {
    out.add(format!("CARTESIAN_POINT('',{})", list(p.map(real))))
}

fn direction(out: &mut Sheet, d: P3) -> Id {
    out.add(format!("DIRECTION('',{})", list(d.map(real))))
}

/// 原点と z・x の向き。
pub fn placement(out: &mut Sheet, origin: P3, z: P3, x: P3) -> Id {
    let (origin, z, x) = (point(out, origin), direction(out, z), direction(out, x));
    out.add(format!("AXIS2_PLACEMENT_3D('',{origin},{z},{x})"))
}

fn on(out: &mut Sheet, f: &Frame) -> Id {
    placement(out, f.origin, f.z, f.x)
}

/// 曲線と、`range` の向きに進むか。
fn curve(out: &mut Sheet, curve: &Curve, range: (f64, f64)) -> Result<(Id, bool)> {
    let forward = range.0 < range.1;
    Ok(match curve {
        Curve::Line { origin, direction } => (line(out, *origin, *direction), forward),
        Curve::Ellipse { center, x, y } => {
            let (a, b) = (norm(*x), norm(*y));
            let at = placement(out, *center, unit(cross(*x, *y)), scale(*x, 1.0 / a));
            let written = match (a - b).abs() < 1e-3 * TOLERANCE {
                true => format!("CIRCLE('',{at},{})", real(a)),
                false => format!("ELLIPSE('',{at},{},{})", real(a), real(b)),
            };
            (out.add(written), forward)
        }
        Curve::Spline(s) => {
            // 1 周する曲線の始まりをエッジがまたぐと、反対回りに読むソフトがある
            let (from, to) = (range.0.min(range.1) / TAU, range.0.max(range.1) / TAU);
            let crosses = (from + 1e-9).floor() < (to - 1e-9).floor();
            let own = match s.chain.is_closed() && crosses {
                true => s.chain.turned_to(from.rem_euclid(1.0) * s.chain.span()),
                false => s.chain.clone(),
            };
            (chain(out, &s.plane, &own), forward)
        }
        Curve::Free(s) => (strip(out, s.strip()), forward),
        _ => (strip(out, &fit::strip(curve, range)?), true),
    })
}

fn line(out: &mut Sheet, origin: P3, d: P3) -> Id {
    let (origin, d) = (point(out, origin), direction(out, d));
    let vector = out.add(format!("VECTOR('',{d},1.)"));
    out.add(format!("LINE('',{origin},{vector})"))
}

/// 平面の曲線を、空間に置いて書く。
fn chain(out: &mut Sheet, plane: &Frame, chain: &Chain) -> Id {
    let points: Vec<P3> = chain.points().iter().map(|&p| plane.point(p, 0.0)).collect();
    strip(out, &Strip::of_cubics(&points, chain.starts()))
}

/// 節の値と、その重なりの数。
fn knots(k: &Knots) -> [String; 2] {
    let mut runs: Vec<(f64, usize)> = Vec::new();
    for &v in &k.at {
        match runs.last_mut() {
            Some(run) if run.0 == v => run.1 += 1,
            _ => runs.push((v, 1)),
        }
    }
    [
        list(runs.iter().map(|r| r.1)),
        list(runs.iter().map(|r| real(r.0))),
    ]
}

fn strip(out: &mut Sheet, s: &Strip) -> Id {
    let points: Vec<Id> = s
        .points
        .iter()
        .map(|&[x, y, z, w]| point(out, [x / w, y / w, z / w]))
        .collect();
    let (degree, points, [counts, at]) = (s.knots.degree, list(points), knots(&s.knots));
    let shape = format!("{points},.UNSPECIFIED.,.F.,.F.");
    if !s.is_weighted() {
        return out.add(format!(
            "B_SPLINE_CURVE_WITH_KNOTS('',{degree},{shape},{counts},{at},.UNSPECIFIED.)"
        ));
    }
    let weights = list(s.points.iter().map(|p| real(p[3])));
    out.add(format!(
        "(BOUNDED_CURVE() B_SPLINE_CURVE({degree},{shape}) \
         B_SPLINE_CURVE_WITH_KNOTS({counts},{at},.UNSPECIFIED.) CURVE() GEOMETRIC_REPRESENTATION_ITEM() \
         RATIONAL_B_SPLINE_CURVE({weights}) REPRESENTATION_ITEM(''))"
    ))
}

/// 法線の向きを `shape` とそろえる。
fn faced(g: Grid, shape: &Surface) -> Grid {
    let [s, t] = [0, 1].map(|k| {
        let stops = g.knots[k].stops();
        (stops[0] + stops[1]) / 2.0
    });
    let j = g.at(s, t);
    match dot(cross(j.slopes[0], j.slopes[1]), shape.normal(j.at)) > 0.0 {
        true => g,
        false => g.mirrored(),
    }
}

fn grid(out: &mut Sheet, g: &Grid) -> Id {
    let width = g.width();
    let points: Vec<Id> = g
        .points
        .iter()
        .map(|&[x, y, z, w]| point(out, [x / w, y / w, z / w]))
        .collect();
    let [s, t] = &g.knots;
    let ([m, a], [n, b]) = (knots(s), knots(t));
    let shape = format!(
        "{},{},{},.UNSPECIFIED.,.F.,.F.,.F.",
        s.degree,
        t.degree,
        list(points.chunks(width).map(list))
    );
    if !g.is_weighted() {
        return out.add(format!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',{shape},{m},{n},{a},{b},.UNSPECIFIED.)"
        ));
    }
    let weights = list(
        g.points
            .chunks(width)
            .map(|row| list(row.iter().map(|p| real(p[3])))),
    );
    out.add(format!(
        "(BOUNDED_SURFACE() B_SPLINE_SURFACE({shape}) \
         B_SPLINE_SURFACE_WITH_KNOTS({m},{n},{a},{b},.UNSPECIFIED.) GEOMETRIC_REPRESENTATION_ITEM() \
         RATIONAL_B_SPLINE_SURFACE({weights}) REPRESENTATION_ITEM('') SURFACE())"
    ))
}

/// 球の座標系。球はどう向けてもよいので、極と継ぎ目が面の縁に掛からないように向ける。
fn facing(rim: &[Span], center: P3) -> Frame {
    // 1 周する円の縁があれば、その軸を極に
    let ring = rim.iter().find_map(|s| match s.curve {
        Curve::Ellipse { x, y, .. } if (s.range.1 - s.range.0).abs() > TAU - 1e-9 => {
            Some(unit(cross(*x, *y)))
        }
        _ => None,
    });
    let middle = rim
        .iter()
        .fold([0.0; 3], |sum, s| add(sum, sub(s.point(0.5), center)));
    let z = match ring {
        Some(axis) => axis,
        None if norm(middle) > TOLERANCE => sideways(middle),
        None => [0.0, 0.0, 1.0],
    };
    // 継ぎ目は x の側に来る
    let across = along(middle, z, -dot(middle, z));
    let x = match norm(across) > TOLERANCE {
        true => unit(scale(across, -1.0)),
        false => sideways(z),
    };
    Frame::new(center, x, cross(z, x))
}

/// 管のまわりの一部だけを使う面の、縁より少し広い角度の範囲。
fn reach(rim: &[Span], shape: &Surface) -> [f64; 2] {
    let own = rim
        .iter()
        .flat_map(|r| (0..=8).map(move |k| r.point(f64::from(k) / 8.0)));
    let most = own.map(|p| shape.uv(p)[1].abs()).fold(0.0, f64::max);
    let most = (most + 0.1).min(3.0);
    [-most, most]
}

/// 曲面。法線の向きも、このカーネルのものとそろえる。`rim` は面の縁、`start` は 1 周する面の継ぎ目の位置。
fn surface(out: &mut Sheet, shape: &Surface, rim: &[Span], start: f64) -> Result<Id> {
    let revolved = |out: &mut Sheet, curve: Id, f: &Frame| {
        let (origin, z) = (point(out, f.origin), direction(out, f.z));
        let axis = out.add(format!("AXIS1_PLACEMENT('',{origin},{z})"));
        out.add(format!("SURFACE_OF_REVOLUTION('',{curve},{axis})"))
    };
    // 軸のまわりの面では、x の向きが継ぎ目になる
    let turned = |f: &Frame| {
        let (sin, cos) = start.sin_cos();
        let x = add(scale(f.x, cos), scale(f.y, sin));
        Frame::new(f.origin, x, cross(f.z, x))
    };
    Ok(match shape {
        Surface::Plane(s) => {
            let at = on(out, &s.0);
            out.add(format!("PLANE('',{at})"))
        }
        Surface::Cylinder(s) => {
            let at = on(out, &turned(&s.frame));
            out.add(format!("CYLINDRICAL_SURFACE('',{at},{})", real(s.radius)))
        }
        Surface::Cone(s) => {
            // 頂点を原点にすると半径が 0 になり、読めないソフトがある。縁の高さに置く
            let heights = rim.iter().map(|r| s.frame.local(r.ends[0])[2]);
            let z = heights.fold(0.0, f64::max);
            let at = on(
                out,
                &turned(&s.frame).moved_to(along(s.frame.origin, s.frame.z, z)),
            );
            out.add(format!(
                "CONICAL_SURFACE('',{at},{},{})",
                real(s.slope * z),
                real(s.slope.atan())
            ))
        }
        Surface::Sphere(s) => {
            let at = on(out, &facing(rim, s.center()));
            out.add(format!("SPHERICAL_SURFACE('',{at},{})", real(s.radius)))
        }
        Surface::Torus(s) if s.major > s.minor => {
            let at = on(out, &turned(&s.frame));
            out.add(format!(
                "TOROIDAL_SURFACE('',{at},{},{})",
                real(s.major),
                real(s.minor)
            ))
        }
        Surface::Torus(s) => {
            // 円は軸の向こうまで続く。使う側の、極から極までだけを回す
            let f = &turned(&s.frame);
            let center = along(f.origin, f.x, s.major);
            let at = placement(out, center, cross(f.x, f.z), f.x);
            let whole = out.add(format!("CIRCLE('',{at},{})", real(s.minor)));
            let half = (-s.major / s.minor).clamp(-1.0, 1.0).acos();
            let end = |sign: f64| format!("(PARAMETER_VALUE({}))", real(sign * half));
            let ring = out.add(format!(
                "TRIMMED_CURVE('',{whole},{},{},.T.,.PARAMETER.)",
                end(-1.0),
                end(1.0)
            ));
            revolved(out, ring, f)
        }
        Surface::Extruded(s) => {
            let own = match s.chain.is_closed() {
                true => s.chain.started_at(start * shape.around(0.0)),
                false => s.chain.clone(),
            };
            let (base, z) = (chain(out, &s.frame, &own), direction(out, s.frame.z));
            let vector = out.add(format!("VECTOR('',{z},1.)"));
            out.add(format!("SURFACE_OF_LINEAR_EXTRUSION('',{base},{vector})"))
        }
        Surface::Revolved(s) => {
            let f = &turned(&s.frame);
            let base = chain(out, &Frame::new(f.origin, f.x, f.z), &s.chain);
            revolved(out, base, f)
        }
        Surface::Lofted(s) => {
            let from = s
                .is_closed()
                .then(|| s.place(shape.point([s.ends()[0], start]))[0]);
            grid(out, &faced(s.grid(from.unwrap_or(0.0))?, shape))
        }
        Surface::Nurbs(s) => grid(out, s.grid()),
        Surface::Canal(s) => grid(out, &faced(s.grid(start, reach(rim, shape))?, shape)),
        Surface::Tube(s) => {
            let around = match s.is_whole {
                true => [start, start + TAU],
                false => reach(rim, shape),
            };
            grid(out, &faced(s.grid(around)?, shape))
        }
    })
}
