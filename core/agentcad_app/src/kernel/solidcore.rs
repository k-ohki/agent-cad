//! 実カーネル solidcore への接続（`agentcad_kernel`）。
//!
//! 面の由来は、solidcore が面に付けた印を演算のたびに引き継いで答える（D77）。

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use agentcad_kernel::curve2::Segment as KernelSegment;
use agentcad_kernel::origins::{self, Section};
use agentcad_kernel::profile::Frame;
use agentcad_kernel::solid::{self, Region as KernelRegion, Solid};
use agentcad_kernel::view::Mesh;
use agentcad_kernel::{step, BooleanOp};

use super::facemesh::{FaceMesh, TopoEdge};
use super::profile::{outline, Loop, Profile, Region, Segment};
use super::{
    Boolean, Cylinder, Origin, Pose, Raw, Shape, Sources, StepBody, StepPart, Tolerance, CHORD, WELD,
};
use crate::curves2::{Curve, P2};
use crate::error::{fail, Error, Result};
use crate::geom::{distance, sub, Plane};

fn frame(p: &Plane) -> Frame {
    (p.origin, p.x_dir, p.y_dir())
}

fn segment(c: &Curve) -> KernelSegment {
    match c {
        &Curve::Line { start, end } => KernelSegment::line(start, end),
        &Curve::Arc {
            center: [x, y],
            radius,
            start_angle,
            sweep,
        } => KernelSegment::Arc(x, y, radius, start_angle, sweep),
        Curve::Spline(points) => KernelSegment::Spline(points.clone()),
    }
}

/// 領域ごとの (外形（反時計回り）, [穴（時計回り）, …])。
fn areas(regions: &[Region]) -> Vec<KernelRegion> {
    let around = |l: &Loop, ccw| outline(l, ccw).iter().map(|(_, c)| segment(c)).collect();
    regions
        .iter()
        .map(|r| {
            (
                around(r.outer, true),
                r.holes.iter().map(|h| around(h, false)).collect(),
            )
        })
        .collect()
}

/// 面の由来の候補: 断面の要素の名前と曲線。
fn section(profile: &Profile) -> Section {
    profile
        .segments()
        .map(|s: &Segment| (s.tag.clone(), segment(&s.curve())))
        .collect()
}

fn size_of(solid: &Solid) -> Result<f64> {
    let (lo, hi) = solid.bounds()?;
    Ok(distance(lo, hi).max(1e-9))
}

/// 立体を表示用のメッシュにして、形状にする。
fn meshed(solid: Solid) -> Result<(Shape, Mesh)> {
    let size = size_of(&solid)?;
    let mut mesh = solid.mesh(CHORD * size, WELD * size, None)?;
    let faces = std::mem::take(&mut mesh.faces);
    let copies = faces
        .iter()
        .map(|f| FaceMesh {
            pos: f.pos.clone(),
            tri: f.tri.clone(),
        })
        .collect();
    let edges = mesh.edges.iter().map(|e| TopoEdge {
        faces: (e.faces.0 as usize, e.faces.1 as usize),
        segments: e.points.windows(2).map(|w| [w[0], w[1]]).collect(),
        mid: e.middle(),
        source: e.records.clone(),
    });
    let edges = edges.collect();
    mesh.faces = faces; // 由来を調べるのに使う
    let shape = Shape::new(
        Raw::Solid(Box::new(solid)),
        copies,
        Tolerance::of_size(size),
        Some(edges),
    );
    Ok((shape, mesh))
}

pub fn finer(solid: &Solid, chord: f64, degrees: Option<f64>) -> Result<Vec<FaceMesh>> {
    let size = size_of(solid)?;
    let mesh = solid.mesh(chord * size, WELD * size, degrees.map(f64::to_radians))?;
    let own = |f: agentcad_kernel::facemesh::FaceMesh| FaceMesh {
        pos: f.pos,
        tri: f.tri,
    };
    Ok(mesh.faces.into_iter().map(own).collect())
}

fn own(origins: Vec<origins::Origin>) -> Vec<Origin> {
    let of = |(kind, source): origins::Origin| match (kind, source) {
        ("side", Some(tag)) => Origin::Side(tag),
        ("cap", Some(end)) if end == "start" => Origin::Cap("start"),
        ("cap", _) => Origin::Cap("end"),
        _ => Origin::New,
    };
    origins.into_iter().map(of).collect()
}

fn tolerance(shape: &Shape) -> origins::Tolerance {
    origins::Tolerance {
        curved: shape.tol.curved,
        flat: shape.tol.flat,
    }
}

pub fn extrude(profile: &Profile, regions: &[Region], length: f64) -> Result<(Shape, Vec<Origin>)> {
    let on = frame(&profile.plane);
    let solid = solid::extrude(on, areas(regions), length.min(0.0), length.max(0.0))?;
    let (shape, mesh) = meshed(solid)?;
    let origins = mesh.extrude_origins(on, &section(profile), length, tolerance(&shape));
    Ok((shape, own(origins)))
}

/// 勾配の付いた押し出し（角度は度。正なら、進むほど材料が細くなる）。
pub fn extrude_drafted(
    profile: &Profile,
    regions: &[Region],
    length: f64,
    degrees: f64,
) -> Result<(Shape, Vec<Origin>)> {
    let on = frame(&profile.plane);
    let solid = solid::extrude_drafted(on, &areas(regions), length, degrees.to_radians())?;
    let (shape, mesh) = meshed(solid)?;
    let far = frame(&profile.plane.raised(length));
    let levels = [(on, section(profile)), (far, vec![])];
    let origins = mesh.between_origins(&levels, tolerance(&shape));
    Ok((shape, own(origins)))
}

pub fn loft(sections: &[Profile], straight: bool) -> Result<(Shape, Vec<Origin>)> {
    let around = |p: &Profile| {
        let curves = p.loops.first().map(|l| outline(l, true)).unwrap_or_default();
        (frame(&p.plane), curves.iter().map(|(_, c)| segment(c)).collect())
    };
    let outlines: Vec<(Frame, Vec<KernelSegment>)> = sections.iter().map(around).collect();
    let (shape, mesh) = meshed(solid::loft(&outlines, straight)?)?;
    let levels: Vec<(Frame, Section)> = sections.iter().map(|p| (frame(&p.plane), section(p))).collect();
    let origins = mesh.between_origins(&levels, tolerance(&shape));
    Ok((shape, own(origins)))
}

pub fn revolve(
    profile: &Profile,
    regions: &[Region],
    axis: [P2; 2],
    degrees: f64,
) -> Result<(Shape, Vec<Origin>)> {
    let (on, angle) = (frame(&profile.plane), degrees.to_radians());
    let [start, end] = axis.map(|p| profile.plane.to_world(p));
    let solid = solid::revolve(on, &areas(regions), start, sub(end, start), angle)?;
    let (shape, mesh) = meshed(solid)?;
    let origins = mesh.revolve_origins(on, &section(profile), axis, angle, tolerance(&shape));
    Ok((shape, own(origins)))
}

pub fn sweep(profile: &Profile, regions: &[Region], path: &Profile) -> Result<(Shape, Vec<Origin>)> {
    let Some(first) = path.segments().next() else {
        fail!("スイープ: 経路がありません");
    };
    // 断面の平面を、断面の外接箱の中心が経路の始点に来るように動かす
    let start = path.plane.to_world(first.curve().start());
    let on = frame(&profile.plane.translated(sub(start, profile.center())));
    let outlines: Vec<Vec<KernelSegment>> = areas(regions)
        .into_iter()
        .flat_map(|(outer, holes)| std::iter::once(outer).chain(holes))
        .collect();
    let along = frame(&path.plane);
    let steps: Vec<KernelSegment> = path.segments().map(|s| segment(&s.curve())).collect();
    let (shape, mesh) = meshed(solid::sweep(on, &outlines, along, &steps)?)?;
    let origins = mesh.sweep_origins(on, &section(profile), along, &steps, tolerance(&shape));
    Ok((shape, own(origins)))
}

fn solid_of(shape: &Shape) -> Result<&Solid> {
    match &shape.raw {
        Raw::Solid(solid) => Ok(solid),
        _ => fail!("この形は solidcore の演算に使えません"),
    }
}

pub fn boolean(op: Boolean, shapes: &[&Shape]) -> Result<(Shape, Sources)> {
    let solids = shapes.iter().map(|s| solid_of(s)).collect::<Result<Vec<_>>>()?;
    let op = match op {
        Boolean::Union => BooleanOp::Union,
        Boolean::Cut => BooleanOp::Subtract,
        Boolean::Common => BooleanOp::Intersect,
    };
    let Some((solid, sources)) = solid::boolean(op, solids[0], &solids[1..])? else {
        fail!("ブーリアンの結果が空です（材料が残りません。共通部分なら、形どうしが重なっていません）");
    };
    Ok((meshed(solid)?.0, sources))
}

pub fn blend(shape: &Shape, edges: &[usize], size: f64, chamfer: bool) -> Result<(Shape, Sources)> {
    let records: Vec<usize> = edges
        .iter()
        .flat_map(|&e| &shape.edges()[e].source)
        .copied()
        .collect();
    let (solid, sources) = solid_of(shape)?.blend(&records, size, chamfer)?;
    Ok((meshed(solid)?.0, sources))
}

pub fn shell(shape: &Shape, faces: &[usize], thickness: f64) -> Result<(Shape, Sources, Sources)> {
    let (solid, kept, walls) = solid_of(shape)?.shell(faces, thickness)?;
    Ok((meshed(solid)?.0, kept, walls))
}

pub fn draft(shape: &Shape, faces: &[usize], neutral: &Plane, degrees: f64) -> Result<(Shape, Sources)> {
    let (at, pull) = (neutral.origin, neutral.normal);
    let (solid, sources) = solid_of(shape)?.draft(faces, (at, pull), pull, degrees.to_radians())?;
    Ok((meshed(solid)?.0, sources))
}

pub fn lumps(shape: &Shape) -> Result<Vec<(Shape, Sources)>> {
    let parts = solid_of(shape)?.lumps()?.into_iter();
    parts
        .map(|(solid, sources)| Ok((meshed(solid)?.0, sources)))
        .collect()
}

// ---------------------------------------------------------------- STEP

/// 部品 1 つだけの STEP を読んだもの。
type OneBody = Arc<step::ReadBody>;

/// 部品 1 つだけの STEP を読む。取り込みのときに確かめた形を、再生成でそのまま使えるように、最近の分を覚えておく
/// （作り直しのたびに読むと時間がかかる）。
fn one_body(text: &str) -> Result<OneBody> {
    static RECENT: Mutex<VecDeque<(String, OneBody)>> = Mutex::new(VecDeque::new());
    const KEEP: usize = 64;
    let recent = || RECENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, body)) = recent().iter().find(|(t, _)| t == text) {
        return Ok(body.clone());
    }
    let (mut bodies, refused) = step::read_step(text)?;
    let (Some(body), true, None) = (bodies.pop(), bodies.is_empty(), refused.first()) else {
        let why = refused.first().map(|r| format!(": {r}")).unwrap_or_default();
        fail!("STEP の形を読めません{why}");
    };
    let body = Arc::new(body);
    let mut recent = recent();
    recent.push_back((text.into(), body.clone()));
    if recent.len() > KEEP {
        recent.pop_front();
    }
    Ok(body)
}

fn transposed(m: &Pose) -> Pose {
    std::array::from_fn(|i| std::array::from_fn(|j| m[j][i]))
}

pub fn read_step(text: &str) -> Result<(Vec<StepBody>, Vec<String>)> {
    let (bodies, mut refused) = step::read_step(text)?;
    let mut found = Vec::new();
    for (name, solid, color, faces, placements) in bodies {
        // 文書に入れる形に書き直し、同じ形に戻ることを確かめておく
        let rewritten = || -> Result<StepBody> {
            let text = step::write_step(name.clone(), &[(name.clone(), &solid, color, faces)], vec![])?;
            let again = one_body(&text)?;
            let (_, copy, color, faces, _) = &*again;
            let (v, w) = (copy.volume()?, solid.volume()?);
            if (v - w).abs() > 1e-5 * v.abs().max(w.abs()) {
                fail!("書き直すと形が変わります");
            }
            Ok(StepBody {
                name: name.clone(),
                color: *color,
                face_colors: faces.iter().map(|&(f, c)| (f as usize, c)).collect(),
                placements: placements.iter().map(transposed).collect(),
                text,
            })
        };
        match rewritten() {
            Ok(body) => found.push(body),
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    Ok((found, refused))
}

pub fn imported(text: &str) -> Result<Shape> {
    let body = one_body(text)?;
    // 立体は不変で、複製は同じ形の写しになる
    let (mut shape, _) = meshed(body.1.copy()?)?;
    for (face, point, direction, radius) in body.1.cylinders()? {
        let cylinder = Cylinder {
            point,
            direction,
            radius,
        };
        shape.cylinders.insert(face as usize, cylinder);
    }
    Ok(shape)
}

pub fn write_step(name: &str, parts: &[StepPart], placed: &[(usize, Pose, String)]) -> Result<String> {
    let mut rows: Vec<step::Part> = Vec::with_capacity(parts.len());
    for p in parts {
        let Raw::Solid(solid) = &p.shape.raw else {
            fail!("{} は取り込んだメッシュなので、STEP に書き出せません", p.name);
        };
        let colors = p.face_colors.iter().map(|&(f, c)| (f as u32, c)).collect();
        rows.push((p.name.clone(), solid, p.color, colors));
    }
    let placed = placed.iter().map(|(i, m, at)| (*i, transposed(m), at.clone()));
    step::write_step(name.into(), &rows, placed.collect()).map_err(Error::from)
}
