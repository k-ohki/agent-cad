//! 自前のカーネル（`agentcad_brep`）への接続。段階と計画は `docs/KERNEL.md`。
//!
//! 今できるのは、線・円弧・スプラインの断面の押し出し（勾配付きも）・回転・スイープ・ロフトと、
//! そのブーリアン、フィレット・面取り・シェル・抜き勾配。ほかは「対応していません」と断る。

use agentcad_brep::geom::section::{self, Region as Area};
use agentcad_brep::geom::Chain;
use agentcad_brep::math::Frame;
use agentcad_brep::op::blend::{self, Kind};
use agentcad_brep::op::boolean::{self, Operation};
use agentcad_brep::op::outline::Origin as Source;
use agentcad_brep::op::shell::{self, Origin as Skin};
use agentcad_brep::op::{extrude, loft, revolve, sweep, taper};
use agentcad_brep::query::mesh::mesh;
use agentcad_brep::topo::{Body, EdgeId, FaceId};

use super::facemesh::{FaceMesh, TopoEdge};
use super::profile::{outline, Loop, Profile, Region};
use super::{Boolean, Origin, Raw, Shape, Sources, Tolerance, CHORD};
use crate::curves2::{Curve, P2};
use crate::error::{fail, Error, Result};
use crate::geom::{add, bounds, distance, sub, Plane};

impl From<agentcad_brep::error::Error> for Error {
    fn from(e: agentcad_brep::error::Error) -> Error {
        Error(e.to_string())
    }
}

/// カーネルの断面の要素にしたもの。スプラインは、向きの折れる所で分ける。
fn plain(curve: Curve) -> Vec<section::Segment> {
    match curve {
        Curve::Line { start, end } => vec![section::Segment::Line { start, end }],
        Curve::Arc {
            center,
            radius,
            start_angle: start,
            sweep,
        } => vec![section::Segment::Arc {
            center,
            radius,
            start,
            sweep,
        }],
        Curve::Spline(points) => {
            let runs = Chain::smooth_runs(&points).into_iter();
            runs.map(section::Segment::Spline).collect()
        }
    }
}

/// 輪の要素と、要素ごとのスケッチの名前。
pub(super) fn outlined(l: &Loop, ccw: bool) -> (section::Loop, Vec<String>) {
    let mut out = (vec![], vec![]);
    for (segment, curve) in outline(l, ccw) {
        for part in plain(curve) {
            out.0.push(part);
            out.1.push(segment.tag.clone());
        }
    }
    out
}

/// スケッチの要素の名前。[領域][輪][要素]
type Names = Vec<Vec<Vec<String>>>;

/// 断面の領域と、その要素の名前。
fn areas(regions: &[Region]) -> (Vec<Area>, Names) {
    let (mut areas, mut names) = (vec![], vec![]);
    for region in regions {
        let (outer, first) = outlined(region.outer, true);
        let holes = region.holes.iter().map(|h| outlined(h, false));
        let (holes, mut rest): (Vec<_>, Vec<_>) = holes.unzip();
        rest.insert(0, first);
        areas.push(Area { outer, holes });
        names.push(rest);
    }
    (areas, names)
}

fn frame(profile: &Profile) -> Frame {
    let on = &profile.plane;
    Frame::new(on.origin, on.x_dir, on.y_dir())
}

/// 面の由来に、スケッチの名前を付ける。`ends` は始まりと終わりの端面の名前。
fn named(sources: &[Source], names: &[Vec<Vec<String>>], ends: [&'static str; 2]) -> Vec<Origin> {
    let name = |source: &Source| match *source {
        Source::Bottom { .. } => Origin::Cap(ends[0]),
        Source::Top { .. } => Origin::Cap(ends[1]),
        Source::Side {
            region,
            outline,
            segment,
        } => Origin::Side(names[region][outline][segment].clone()),
    };
    sources.iter().map(name).collect()
}

pub fn extrude(profile: &Profile, regions: &[Region], length: f64) -> Result<(Shape, Vec<Origin>)> {
    let (areas, names) = areas(regions);
    let (body, sources) = extrude::extrude(&frame(profile), &areas, length.min(0.0), length.max(0.0))?;
    // スケッチの平面に残るほうの端面が "start"
    let ends = if length > 0.0 {
        ["start", "end"]
    } else {
        ["end", "start"]
    };
    Ok((shaped(body)?, named(&sources, &names, ends)))
}

/// 勾配の付いた押し出し。
pub fn extrude_drafted(
    profile: &Profile,
    regions: &[Region],
    length: f64,
    degrees: f64,
) -> Result<(Shape, Vec<Origin>)> {
    let (areas, names) = areas(regions);
    let (body, sources) = extrude::extrude_tapered(&frame(profile), &areas, length, degrees.to_radians())?;
    let ends = if length > 0.0 {
        ["start", "end"]
    } else {
        ["end", "start"]
    };
    Ok((shaped(body)?, named(&sources, &names, ends)))
}

pub fn revolve(
    profile: &Profile,
    regions: &[Region],
    axis: [P2; 2],
    degrees: f64,
) -> Result<(Shape, Vec<Origin>)> {
    let (areas, names) = areas(regions);
    let (body, sources) = revolve::revolve(&frame(profile), &areas, axis, degrees.to_radians())?;
    Ok((shaped(body)?, named(&sources, &names, ["start", "end"])))
}

pub fn sweep(profile: &Profile, regions: &[Region], path: &Profile) -> Result<(Shape, Vec<Origin>)> {
    let steps: Vec<_> = path.segments().flat_map(|s| plain(s.curve())).collect();
    let Some(first) = steps.first() else {
        fail!("スイープ: 経路がありません");
    };
    // 断面の平面を、断面の外接箱の中心が経路の始点に来るように動かす
    let ground = frame(path);
    let mut plane = frame(profile);
    let shift = sub(ground.point(first.point(0.0), 0.0), profile.center());
    plane.origin = add(plane.origin, shift);
    let (areas, names) = areas(regions);
    let (body, sources) = sweep::sweep(&plane, &areas, &ground, &steps)?;
    Ok((shaped(body)?, named(&sources, &names, ["start", "end"])))
}

pub fn loft(sections: &[Profile], straight: bool) -> Result<(Shape, Vec<Origin>)> {
    let mut outlines = vec![];
    let mut names = vec![];
    for profile in sections {
        let [outer] = profile.loops.as_slice() else {
            fail!("ロフト: 断面の輪郭は 1 つずつにしてください");
        };
        let (outline, own) = outlined(outer, true);
        outlines.push((frame(profile), outline));
        names.push(vec![vec![own]]);
    }
    let (body, sources) = loft::loft(&outlines, straight)?;
    Ok((shaped(body)?, named(&sources, &names[0], ["start", "end"])))
}

fn body_of(shape: &Shape) -> Result<&Body> {
    match &shape.raw {
        Raw::Brep(body) => Ok(body),
        _ => fail!("別のカーネルで作った形は使えません"),
    }
}

pub fn boolean(op: Boolean, shapes: &[&Shape]) -> Result<(Shape, Sources)> {
    let bodies: Vec<&Body> = shapes.iter().map(|s| body_of(s)).collect::<Result<_>>()?;
    let operation = match op {
        Boolean::Union => Operation::Union,
        Boolean::Cut => Operation::Cut,
        Boolean::Common => Operation::Common,
    };
    let (body, sources) = boolean::boolean(operation, &bodies)?;
    Ok((shaped(body)?, sources))
}

pub fn blend(shape: &Shape, edges: &[usize], size: f64, chamfer: bool) -> Result<(Shape, Sources)> {
    let kind = if chamfer { Kind::Chamfer } else { Kind::Round };
    let records = edges.iter().flat_map(|&e| &shape.edges()[e].source);
    let records: Vec<EdgeId> = records.map(|&e| EdgeId(e as u32)).collect();
    let (body, from) = blend::blend(body_of(shape)?, &records, size, kind)?;
    let sources = from.iter().map(|f| f.iter().map(|f| f.0).collect()).collect();
    Ok((shaped(body)?, sources))
}

/// シェル。2 つ目は元のままの面、3 つ目は厚さだけずらした面の、元の面。
pub fn shell(shape: &Shape, faces: &[usize], thickness: f64) -> Result<(Shape, Sources, Sources)> {
    let open: Vec<FaceId> = faces.iter().map(|&f| FaceId(f as u32)).collect();
    let (body, origins) = shell::shell(body_of(shape)?, &open, thickness)?;
    let sources =
        |of: fn(&Skin) -> Option<u32>| origins.iter().map(|o| of(o).into_iter().collect()).collect();
    let kept = sources(|o| match o {
        Skin::Kept(f) => Some(f.0),
        Skin::Wall(_) => None,
    });
    let walls = sources(|o| match o {
        Skin::Wall(f) => Some(f.0),
        Skin::Kept(_) => None,
    });
    Ok((shaped(body)?, kept, walls))
}

pub fn draft(shape: &Shape, faces: &[usize], neutral: &Plane, degrees: f64) -> Result<(Shape, Sources)> {
    let faces: Vec<FaceId> = faces.iter().map(|&f| FaceId(f as u32)).collect();
    let on = Frame::new(neutral.origin, neutral.x_dir, neutral.y_dir());
    let body = taper::taper(body_of(shape)?, &faces, &on, degrees.to_radians())?;
    let sources = (0..body.faces().len() as u32).map(|f| vec![f]).collect();
    Ok((shaped(body)?, sources))
}

pub fn lumps(shape: &Shape) -> Result<Vec<(Shape, Sources)>> {
    let parts = body_of(shape)?.lumps()?.into_iter();
    parts
        .map(|(body, faces)| Ok((shaped(body)?, faces.iter().map(|f| vec![f.0]).collect())))
        .collect()
}

/// 立体を、表示用のメッシュとエッジの付いた形にする。
fn shaped(body: Body) -> Result<Shape> {
    let size = size_of(&body);
    let whole = mesh(&body, CHORD * size)?;
    let sides = body.sides();
    let edge = |(i, line): (usize, &Vec<usize>)| {
        let points: Vec<_> = line.iter().map(|&k| whole.points[k]).collect();
        TopoEdge {
            faces: (sides[i][0].index(), sides[i][1].index()),
            segments: points.windows(2).map(|w| [w[0], w[1]]).collect(),
            mid: body.edges()[i].point(0.5),
            source: vec![i],
        }
    };
    let edges = whole.edges.iter().enumerate().map(edge).collect();
    let faces = split(&whole);
    Ok(Shape::new(
        Raw::Brep(Box::new(body)),
        faces,
        Tolerance::of_size(size),
        Some(edges),
    ))
}

/// 細かさを変えたメッシュ（書き出し用）。
pub fn finer(body: &Body, chord: f64) -> Result<Vec<FaceMesh>> {
    Ok(split(&mesh(body, chord * size_of(body))?))
}

/// 立体の大きさ（外接箱の対角）。
fn size_of(body: &Body) -> f64 {
    let (lo, hi) = bounds(body.outline());
    distance(lo, hi).max(1e-9)
}

/// 全体で点を共有するメッシュを、面ごとに分ける。
fn split(whole: &agentcad_brep::query::mesh::Mesh) -> Vec<FaceMesh> {
    let own = |triangles: &Vec<[usize; 3]>| {
        let mut used: Vec<usize> = triangles.iter().flatten().copied().collect();
        used.sort_unstable();
        used.dedup();
        let number = |k: usize| used.binary_search(&k).unwrap_or_default();
        FaceMesh {
            pos: used.iter().map(|&k| whole.points[k]).collect(),
            tri: triangles.iter().map(|t| t.map(number)).collect(),
        }
    };
    whole.faces.iter().map(own).collect()
}
