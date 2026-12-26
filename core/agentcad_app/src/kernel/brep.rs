//! 自前のカーネル（`agentcad_brep`）への接続。設計は `docs/KERNEL.md`。
//!
//! できるのは、線・円弧・スプラインの断面の押し出し（勾配付きも）・回転・スイープ・ロフトと、
//! そのブーリアン、フィレット・面取り・シェル・抜き勾配、STEP の読み書き。できない形は「対応していません」と断る。

use std::cmp::Ordering;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use agentcad_brep::geom::section::{self, Region as Area};
use agentcad_brep::geom::{Chain, Surface};
use agentcad_brep::math::{Fineness, Frame};
use agentcad_brep::op::blend::{self, Kind};
use agentcad_brep::op::boolean::{self, Operation};
use agentcad_brep::op::outline::Origin as Source;
use agentcad_brep::op::shell::{self, Origin as Skin};
use agentcad_brep::op::{extrude, loft, revolve, sweep, taper};
use agentcad_brep::query::fold;
use agentcad_brep::query::mass::volume;
use agentcad_brep::query::mesh::{mesh, mesh_as_fine};
use agentcad_brep::step;
use agentcad_brep::topo::{Body, EdgeId, FaceId};

use super::facemesh::{FaceMesh, TopoEdge};
use super::profile::{outline, Loop, Profile, Region};
use super::{
    Boolean, Cylinder, Detail, Drawn, Origin, Pose, Raw, Shape, Sources, StepBody, StepPart, Tolerance, CHORD,
};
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
type Outlined = (section::Loop, Vec<String>);

fn outlined(l: &Loop, ccw: bool) -> Outlined {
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
///
/// 並びは、描いた順によらず場所だけで決める。1 枚にまとまった面の名前は面の番号で決まるので、描いた順のままだと、
/// 同じ形でも名前が変わる。
fn areas(regions: &[Region]) -> (Vec<Area>, Names) {
    let mut out: Vec<_> = regions
        .iter()
        .map(|region| {
            let outer = from_corner(outlined(region.outer, true));
            let mut holes: Vec<_> = region
                .holes
                .iter()
                .map(|h| from_corner(outlined(h, false)))
                .collect();
            holes.sort_by(|a, b| by_place(corner(&a.0), corner(&b.0)));
            (outer, holes)
        })
        .collect();
    out.sort_by(|(a, _), (b, _)| by_place(corner(&a.0), corner(&b.0)));
    let split = |((outer, first), holes): (Outlined, Vec<Outlined>)| {
        let (holes, mut rest): (Vec<_>, Vec<_>) = holes.into_iter().unzip();
        rest.insert(0, first);
        (Area { outer, holes }, rest)
    };
    out.into_iter().map(split).unzip()
}

/// 輪の始まりを、x、y の順でいちばん小さい要素の始点にする。
fn from_corner((mut segments, mut tags): Outlined) -> Outlined {
    let starts = segments.iter().map(|s| s.point(0.0)).enumerate();
    if let Some((first, _)) = starts.min_by(|a, b| by_place(a.1, b.1)) {
        segments.rotate_left(first);
        tags.rotate_left(first);
    }
    (segments, tags)
}

fn corner(outline: &section::Loop) -> P2 {
    outline.first().map_or([0.0; 2], |s| s.point(0.0))
}

/// x、y の順に比べる。拘束の計算の丸めで並びが入れ替わらないように、1e-6 mm の目盛りで比べる。
fn by_place(a: P2, b: P2) -> Ordering {
    a.map(|v| (v * 1e6).round())
        .partial_cmp(&b.map(|v| (v * 1e6).round()))
        .unwrap_or(Ordering::Equal)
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

/// 両側の面が折れているエッジか（丸みの境目のように、なめらかに続くものでなければ）。
pub fn is_corner(shape: &Shape, edge: usize) -> Result<bool> {
    let body = body_of(shape)?;
    let Some(&id) = shape.edges()[edge].source.first() else {
        return Ok(true);
    };
    let id = EdgeId(id as u32);
    let bend = fold::fold(body, id, body.sides()[id.index()]).bend;
    Ok(bend.abs() > 1e-6)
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

/// 合わせずに 1 つに集める。
pub fn gathered(shapes: &[&Shape]) -> Result<Shape> {
    let bodies: Vec<&Body> = shapes.iter().map(|s| body_of(s)).collect::<Result<_>>()?;
    shaped(Body::gathered(bodies))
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
    let (body, from) = taper::taper(body_of(shape)?, &faces, &on, degrees.to_radians())?;
    let sources = from.iter().map(|f| vec![f.0]).collect();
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
    let (faces, edges) = drawn(&body, Fineness::within(CHORD * size))?;
    Ok(Shape::new(
        Raw::Brep(Box::new(body)),
        faces,
        Tolerance::of_size(size),
        Some(edges),
    ))
}

/// 立体を、表示用の面とエッジにする。番号は、細かさによらず立体の面・エッジと同じ。
fn drawn(body: &Body, fineness: Fineness) -> Result<Drawn> {
    let whole = mesh_as_fine(body, fineness)?;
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
    Ok((split(&whole), edges))
}

/// 画面での大きさに合わせた細かさの、面とエッジ。
pub fn detailed(body: &Body, detail: Detail) -> Result<Drawn> {
    let (chord, degrees) = detail.limits();
    let fineness = Fineness {
        chord: chord * size_of(body),
        turn: f64::to_radians(degrees),
    };
    drawn(body, fineness)
}

/// 部品 1 つだけの STEP を読む。取り込みのときに確かめた形を、再生成でそのまま使えるように、最近の分を覚えておく
/// （作り直しのたびに読むと時間がかかる）。
fn one_part(text: &str) -> Result<Arc<step::Found>> {
    static RECENT: Mutex<VecDeque<(String, Arc<step::Found>)>> = Mutex::new(VecDeque::new());
    const KEEP: usize = 64;
    let recent = || RECENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, part)) = recent().iter().find(|(t, _)| t == text) {
        return Ok(part.clone());
    }
    let (mut parts, refused) = step::read(text)?;
    let (Some(part), true, None) = (parts.pop(), parts.is_empty(), refused.first()) else {
        let why = refused.first().map(|r| format!(": {r}")).unwrap_or_default();
        fail!("STEP の形を読めません{why}");
    };
    let part = Arc::new(part);
    let mut recent = recent();
    recent.push_back((text.into(), part.clone()));
    if recent.len() > KEEP {
        recent.pop_front();
    }
    Ok(part)
}

/// STEP のファイルの中身を読む。2 つ目の値は、読めなかったものの理由。
pub fn read_step(text: &str) -> Result<(Vec<StepBody>, Vec<String>)> {
    let (parts, mut refused) = step::read(text)?;
    let mut found = Vec::with_capacity(parts.len());
    for part in parts {
        // CAD データに入れる形に書き直し、同じ形に戻ることを確かめておく
        let rewritten = || -> Result<StepBody> {
            let own = step::Part {
                name: part.name.clone(),
                body: &part.body,
                color: part.color,
                face_colors: part.face_colors.clone(),
            };
            let text = step::write(&part.name, &[own], &[])?;
            let again = one_part(&text)?;
            let (v, w) = (volume(&again.body), volume(&part.body));
            if (v - w).abs() > 1e-5 * v.abs().max(w.abs()) {
                fail!("書き直すと形が変わります");
            }
            Ok(StepBody {
                name: part.name.clone(),
                color: again.color,
                face_colors: again.face_colors.iter().map(|&(f, c)| (f.index(), c)).collect(),
                placements: part.placements.clone(),
                text,
            })
        };
        match rewritten() {
            Ok(body) => found.push(body),
            Err(e) => refused.push(format!("{}: {e}", part.name)),
        }
    }
    Ok((found, refused))
}

/// [`StepBody::text`] を形にする。
pub fn imported(text: &str) -> Result<Shape> {
    let part = one_part(text)?;
    let mut shape = shaped(part.body.clone())?;
    for (i, face) in part.body.faces().iter().enumerate() {
        if let Surface::Cylinder(s) = &face.surface {
            let cylinder = Cylinder {
                point: s.frame.origin,
                direction: s.frame.z,
                radius: s.radius,
            };
            shape.cylinders.insert(i, cylinder);
        }
    }
    Ok(shape)
}

/// STEP のファイルの中身を作る。
pub fn write_step(name: &str, parts: &[StepPart], placed: &[(usize, Pose, String)]) -> Result<String> {
    fn row(p: &StepPart) -> Result<step::Part<'_>> {
        p.shape.require_editable()?;
        Ok(step::Part {
            name: p.name.clone(),
            body: body_of(&p.shape)?,
            color: p.color,
            face_colors: p
                .face_colors
                .iter()
                .map(|&(f, c)| (FaceId(f as u32), c))
                .collect(),
        })
    }
    let rows: Vec<step::Part> = parts.iter().map(row).collect::<Result<_>>()?;
    Ok(step::write(name, &rows, placed)?)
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
