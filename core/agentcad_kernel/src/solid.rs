//! 立体と演算。

use std::sync::OnceLock;

use agentcad_core::bezier;
use cad_values::brep::{Brep, Loop as FaceLoop, Shell as Boundary};
use solidcore_ops::blend::{blend_ordered, Blend, BlendOptions, Corners};
use solidcore_ops::boolean::{boolean as solid_boolean, union_all, BooleanOp};
use solidcore_ops::history::{self, FaceOrigin, Made};
use solidcore_ops::provenance::{Carrier, Provenance, FIRST_ID};
use solidcore_ops::sweep::{
    self as solid_sweep, Curve, DraftCorner, LoftCurve, LoftMatched, LoftRun, LoftRunSection, LoftSection,
    SweepFrame,
};
use solidcore_ops::{affine, offset, prism, Body, Order};

use crate::curve2::{Segment, P2};
use crate::error::{Context, Error, Result};
use crate::faces::{cylinder, FaceGroups};
use crate::mitre::{smooth_runs, Cut};
use crate::profile::{curves, in_order, loops_apart, plane, raised, region, seg2, to_world, Frame};
use crate::vec3::{add, cross, dot, norm, scale, sub, unit, P3};
use crate::view::Mesh;

/// 演算の入力のどの面から来たか（入力の面の通し番号。2 つの面が 1 枚になれば両方）。
/// 面に付けておくと、solidcore が分割・併合・一致のたびに引き継ぐ。
#[derive(Clone, Debug, PartialEq)]
struct Sources(Vec<u32>);

impl Sources {
    fn joined(&self, other: Option<&Self>) -> Option<Self> {
        let mut all = self.0.clone();
        all.extend(other.into_iter().flat_map(|o| &o.0));
        all.sort_unstable();
        all.dedup();
        Some(Sources(all))
    }
}

impl Provenance for Sources {
    const ID: u64 = FIRST_ID;

    fn split(&self, child: Option<&Self>) -> Option<Self> {
        self.joined(child)
    }
    fn merge(&self, result: Option<&Self>) -> Option<Self> {
        self.joined(result)
    }
    fn coincident(&self, onto: Option<&Self>) -> Option<Self> {
        self.joined(onto)
    }
}

/// 演算の結果: (立体, 面ごとの、由来の入力の面の番号（昇順）。空なら演算が作った面)。
pub type Traced = (Solid, Vec<Vec<u32>>);

/// シェルの結果: (立体, 残った面の由来, どの入力の面を厚さだけずらした面か)。
pub type Shelled = (Solid, Vec<Vec<u32>>, Vec<Vec<u32>>);

/// 立体（不変）。演算は solidcore の `Body` を書き換えるので、必ず複製してから渡す。
///
/// 面の番号は、同じ曲面で隣り合う面をまとめたもの（[`FaceGroups`]）。
pub struct Solid {
    /// 中の座標は `place` の原点から測る（[`common_place`]）。外とのやりとりではワールドの座標に直す。
    body: Body,
    place: Place,
    shape: OnceLock<Shape>,
}

/// 立体の B-rep の記録と、そこから決まるもの（一度だけ作る）。
pub struct Shape {
    pub record: Brep,
    pub order: Order,
    pub groups: FaceGroups,
    pub bounds: ([f64; 3], [f64; 3]),
}

impl Shape {
    fn of(body: &Body) -> Result<Shape> {
        let (record, order) = body.to_record().context("to_record")?;
        let bounds = body.bounds().context("bounds")?;
        let groups = FaceGroups::new(&record, bounds, 1e-7 * diagonal(bounds).max(1.0));
        Ok(Shape {
            record,
            order,
            groups,
            bounds,
        })
    }

    pub fn size(&self) -> f64 {
        diagonal(self.bounds)
    }
}

fn diagonal((lo, hi): ([f64; 3], [f64; 3])) -> f64 {
    (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt()
}

/// 中の座標の置き方。
#[derive(Clone, Copy)]
struct Place {
    origin: [f64; 3],
    /// 原点の近くでは断られた形。以後の演算もはじめからワールドの原点でする（失敗とやり直しを繰り返さない）。
    pinned: bool,
}

impl Place {
    const WORLD: Place = Place {
        origin: [0.0; 3],
        pinned: false,
    };
    const PINNED: Place = Place {
        pinned: true,
        ..Place::WORLD
    };
}

impl From<Body> for Solid {
    fn from(body: Body) -> Self {
        Solid::at(Place::WORLD, body)
    }
}

/// 演算をする座標の置き方。`solids` の先頭（ボディ）の原点のままでよければ、それを使う。
///
/// solidcore は、2 つの立体を合わせた外接箱の中心が座標の原点から 1000 より遠いと、演算のたびに両方を原点へ動かし、
/// 終わると戻す。面の多いボディでは交差の計算より時間がかかるので、はじめから中心の近くを原点にして持つ（D83）。
fn common_place(solids: &[&Solid]) -> Result<Place> {
    const FAR: f64 = 1000.0;
    if solids.iter().any(|s| s.place.pinned) {
        return Ok(Place::PINNED);
    }
    let (mut low, mut high) = solids[0].world_bounds()?;
    for solid in &solids[1..] {
        let (lo, hi) = solid.world_bounds()?;
        for k in 0..3 {
            low[k] = low[k].min(lo[k]);
            high[k] = high[k].max(hi[k]);
        }
    }
    let center: [f64; 3] = std::array::from_fn(|k| (low[k] + high[k]) / 2.0);
    let current = solids[0].place;
    let away = (0..3)
        .map(|k| (center[k] - current.origin[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    // 整数にそろえ、座標の足し引きで端数が出にくいようにする
    Ok(if away <= FAR {
        current
    } else {
        Place {
            origin: center.map(f64::round),
            pinned: false,
        }
    })
}

/// `place` の座標で演算する。失敗したらワールドの原点でやり直す。
///
/// 原点から遠くで作った円は、中心・半径と NURBS が座標の大きさなりの丸め誤差でずれている。原点の近くへ動かすと
/// solidcore の許す幅のほうが狭くなり、断られることがある（斜めの円柱など）。ワールドの座標なら許す幅も
/// 座標の大きさなりに広い。
fn near_or_world<T>(place: Place, operation: impl Fn(Place) -> Result<T>) -> Result<T> {
    match operation(place) {
        Err(_) if place.origin != Place::WORLD.origin => operation(Place::PINNED),
        result => result,
    }
}

impl Solid {
    fn at(place: Place, body: Body) -> Self {
        Solid {
            body,
            place,
            shape: OnceLock::new(),
        }
    }

    fn world_bounds(&self) -> Result<([f64; 3], [f64; 3])> {
        let (lo, hi) = self.shape()?.bounds;
        let world = |p: [f64; 3]| std::array::from_fn(|k| p[k] + self.place.origin[k]);
        Ok((world(lo), world(hi)))
    }

    /// `place` の座標に動かした [`Solid::working_copy`]。
    fn copy_at(&self, place: Place, first: usize) -> Result<(Body, Order)> {
        let (body, order) = self.working_copy(first)?;
        if place.origin != self.place.origin {
            let by = std::array::from_fn(|k| self.place.origin[k] - place.origin[k]);
            let matrix = affine::translation(by).context("translation")?;
            body.transform(&matrix).context("transform")?;
        }
        Ok((body, order))
    }

    /// ほかで作った記録（STEP から読んだもの）を立体にする。2 つ目の値は、記録の面ごとの、立体の面の番号。
    pub fn from_record(record: &Brep) -> Result<(Solid, Vec<u32>)> {
        let (body, input) = Body::from_record(record, false).context("from_record")?;
        let solid = Solid::from(body);
        let Shape { order, groups, .. } = solid.shape()?;
        let group = |face| {
            let i = order.faces.iter().position(|f| f == face);
            i.map(|i| groups.of_record[i])
                .ok_or_else(|| Error::new("from_record: 面の対応が取れません"))
        };
        let faces = input.faces.iter().map(group).collect::<Result<_>>()?;
        Ok((solid, faces))
    }

    /// 中の座標をワールドに合わせた写し（STEP に書くとき）。面の番号は変わらない。
    pub fn in_world(&self) -> Result<Solid> {
        let (body, _) = self.copy_at(Place::WORLD, 0)?;
        let world = Solid::from(body);
        if world.shape()?.groups.count != self.shape()?.groups.count {
            return Err(Error::new("in_world: 面の数が変わりました"));
        }
        Ok(world)
    }

    pub fn shape(&self) -> Result<&Shape> {
        if let Some(shape) = self.shape.get() {
            return Ok(shape);
        }
        let shape = Shape::of(&self.body)?;
        Ok(self.shape.get_or_init(|| shape))
    }

    /// 演算に渡す複製。面に `first` から始まる通し番号を付けておく。
    fn working_copy(&self, first: usize) -> Result<(Body, Order)> {
        let shape = self.shape()?;
        let (body, order) = self.body.copy_with_order(&shape.order).context("copy")?;
        let tags = shape
            .groups
            .of_record
            .iter()
            .enumerate()
            .map(|(i, &g)| (Carrier::Face(i), Sources(vec![first as u32 + g])))
            .collect();
        body.attach(&order, tags).context("attach")?;
        Ok((body, order))
    }

    /// 演算を終えた `body` を立体にし、面ごとの由来を読む。
    fn traced(place: Place, body: Body) -> Result<Traced> {
        let solid = Solid::at(place, body);
        let shape = solid.shape()?;
        let carried = solid.body.carried::<Sources>(&shape.order).context("carried")?;
        let sources = shape
            .groups
            .collect(|i| carried.faces[i].iter().flat_map(|tag| tag.0.iter().copied()));
        Ok((solid, sources))
    }

    fn blended(&self, edges: &[usize], size: f64, chamfer: bool) -> Result<Traced> {
        let kind = if chamfer { Blend::Chamfer } else { Blend::Round };
        let sizes = vec![size; edges.len()];
        near_or_world(self.place, |place| {
            let (body, order) = self.copy_at(place, 0)?;
            let options = BlendOptions::default();
            blend_ordered(&body, &order, kind, edges, &sizes, &[], Corners::Filled, options)
                .context(if chamfer { "chamfer" } else { "fillet" })?;
            Solid::traced(place, body)
        })
    }

    fn hollowed(&self, faces: &[usize], thickness: f64) -> Result<Shelled> {
        let shape = self.shape()?;
        let input = &shape.groups;
        let open: Vec<usize> = faces.iter().flat_map(|&f| input.members(f)).collect();
        let (solid, history) = near_or_world(self.place, |place| {
            let (body, order) = self.copy_at(place, 0)?;
            let history = history::recorded(&body, &order, Made::Offset, || {
                offset::shell(&body, &order, &open, thickness)
            })
            .context("shell")?;
            let solid = Solid::at(place, body);
            solid.shape()?;
            Ok((solid, history))
        })?;
        let result = &solid.shape()?.groups;
        let origins = |i: usize| history.faces[i].origins.iter();
        let kept = result.collect(|i| {
            origins(i).filter_map(|o| match *o {
                FaceOrigin::Face(f) => Some(input.of_record[f]),
                _ => None,
            })
        });
        let walls = result.collect(|i| {
            origins(i).filter_map(|o| match *o {
                FaceOrigin::OffsetOf(f) => Some(input.of_record[f]),
                _ => None,
            })
        });
        Ok((solid, kept, walls))
    }
}

impl Solid {
    /// 外接箱 (最小, 最大)。
    pub fn bounds(&self) -> Result<([f64; 3], [f64; 3])> {
        self.world_bounds()
    }

    /// 同じ形の写し。面の番号も同じ。
    pub fn copy(&self) -> Result<Solid> {
        let (body, _) = self.working_copy(0)?;
        let copy = Solid::at(self.place, body);
        match copy.shape()?.groups.of_record == self.shape()?.groups.of_record {
            true => Ok(copy),
            false => Err(Error::new("copy: 面の番号が変わりました")),
        }
    }

    /// 中の座標の原点（調べる用）。
    pub fn origin(&self) -> [f64; 3] {
        self.place.origin
    }

    pub fn volume(&self) -> Result<f64> {
        self.body.volume(1e-6).context("volume")
    }

    /// 円筒の面: (面の番号, 軸の上の点, 軸の向き, 半径)。
    pub fn cylinders(&self) -> Result<Vec<(u32, P3, P3, f64)>> {
        let Shape { record, groups, .. } = self.shape()?;
        let mut found: Vec<(u32, P3, P3, f64)> = Vec::new();
        for (face, &group) in groups.of_record.iter().enumerate() {
            if found.iter().any(|f| f.0 == group) {
                continue;
            }
            if let Some((point, axis, radius)) = cylinder(record, face) {
                let point = std::array::from_fn(|k| point[k] + self.place.origin[k]);
                found.push((group, point, axis, radius));
            }
        }
        Ok(found)
    }

    /// 表示用のメッシュとエッジ。`chord` は弦誤差、`angle` は角度の許容値（rad）、`weld` は同じ点とみなす距離。
    pub fn mesh(&self, chord: f64, weld: f64, angle: Option<f64>) -> Result<Mesh> {
        Mesh::new(self.shape()?, self.place.origin, chord, angle, weld)
    }

    /// エッジ（`mesh` が返す、記録のエッジの番号）を丸める・面取りする。
    pub fn blend(&self, edges: &[usize], size: f64, chamfer: bool) -> Result<Traced> {
        self.blended(edges, size, chamfer)
    }

    /// `faces` を取り除き、残りを厚さ |thickness| の壁にする（負 = 内側へ）。
    /// 3 つ目の値は、面ごとの「どの入力の面を厚さだけずらした面か」。
    pub fn shell(&self, faces: &[usize], thickness: f64) -> Result<Shelled> {
        self.hollowed(faces, thickness)
    }

    /// `faces` を、中立面（点と法線）と交わる線のまわりに `angle` rad だけ倒す。引き抜く向き `pull` へ進むほど、
    /// 材料の内側へ倒れる（負なら外側へ）。
    pub fn draft(&self, faces: &[usize], neutral: (P3, P3), pull: P3, angle: f64) -> Result<Traced> {
        let input = &self.shape()?.groups;
        let moved: Vec<usize> = faces.iter().flat_map(|&f| input.members(f)).collect();
        let (solid, history) = near_or_world(self.place, |place| {
            let (body, order) = self.copy_at(place, 0)?;
            let origin = sub(neutral.0, place.origin);
            let history = history::recorded(&body, &order, Made::Local { moved: &moved }, || {
                offset::draft(&body, &order, &moved, origin, neutral.1, pull, angle)
            })
            .context("draft")?;
            let solid = Solid::at(place, body);
            solid.shape()?;
            Ok((solid, history))
        })?;
        let sources = solid.shape()?.groups.collect(|i| {
            history.faces[i].origins.iter().filter_map(|o| match *o {
                FaceOrigin::Face(f) => Some(input.of_record[f]),
                _ => None,
            })
        });
        Ok((solid, sources))
    }

    /// 離れた固まりごとに分ける。2 つ目の値は、固まりの面ごとの、元の立体の面の番号。1 つだけなら空。
    pub fn lumps(&self) -> Result<Vec<Traced>> {
        let Shape { record, groups, .. } = self.shape()?;
        let solid_regions: Vec<usize> = (1..record.regions.len())
            .filter(|&i| !record.regions[i].void)
            .collect();
        if solid_regions.len() < 2 {
            return Ok(vec![]);
        }
        let one = |&region: &usize| {
            let (part, faces) = only_region(record, region)?;
            let (body, input) = Body::from_record(&part, false).context("lumps")?;
            let solid = Solid::at(self.place, body);
            let Shape {
                order, groups: own, ..
            } = solid.shape()?;
            // 分けた記録の面 → できた立体の面
            let source = |i: usize| {
                let at = input.faces.iter().position(|f| *f == order.faces[i]);
                at.map(|k| groups.of_record[faces[k]])
            };
            let sources = own.collect(|i| source(i).into_iter());
            Ok((solid, sources))
        };
        solid_regions.iter().map(one).collect()
    }

    /// 調べる用: 面の曲面とエッジの隣接面（まとめる前の番号）。座標は中の原点から。
    pub fn describe(&self) -> Result<String> {
        let Shape { record, groups, .. } = self.shape()?;
        let faces = record
            .faces
            .iter()
            .enumerate()
            .map(|(i, f)| format!("face {i} (group {}): {:?}\n", groups.of_record[i], f.surface));
        let edges = record.edges.iter().enumerate().map(|(i, e)| {
            let uses: Vec<u32> = e.uses.iter().map(|u| u.face).collect();
            format!("edge {i}: {uses:?}\n")
        });
        Ok(faces.chain(edges).collect())
    }
}

/// 固まり 1 つ（と、その中の空洞）だけの記録と、残した面の元の番号。
fn only_region(record: &Brep, region: usize) -> Result<(Brep, Vec<usize>)> {
    let mut kept = vec![region];
    let inner = &record.regions[region].shells[1..];
    // 中の空洞: 外側の殻が、この固まりの内側の殻になっているもの
    kept.extend((1..record.regions.len()).filter(|&i| {
        let r = &record.regions[i];
        r.void && r.shells.first().is_some_and(|s| inner.contains(s))
    }));
    let mut shells: Vec<u32> = kept
        .iter()
        .flat_map(|&r| record.regions[r].shells.iter().copied())
        .collect();
    shells.sort_unstable();
    shells.dedup();
    let numbered = |keep: &[bool]| -> Vec<u32> {
        let mut next = 0;
        let number = |&k: &bool| {
            next += u32::from(k);
            next.wrapping_sub(1)
        };
        keep.iter().map(number).collect()
    };
    let mut faces = vec![false; record.faces.len()];
    for &s in &shells {
        let Boundary::Faces { faces: own, wires } = &record.shells[s as usize] else {
            return Err(Error::new("lumps: 面の無い殻があります"));
        };
        if !wires.is_empty() {
            return Err(Error::new("lumps: 面に付かない線があります"));
        }
        own.iter().for_each(|f| faces[f.face as usize] = true);
    }
    let edges: Vec<bool> = record
        .edges
        .iter()
        .map(|e| e.uses.iter().any(|u| faces[u.face as usize]))
        .collect();
    let mut vertices = vec![false; record.vertices.len()];
    for (e, _) in record.edges.iter().zip(&edges).filter(|(_, k)| **k) {
        e.vertices.iter().for_each(|&v| vertices[v as usize] = true);
    }
    let (face_no, edge_no, vertex_no) = (numbered(&faces), numbered(&edges), numbered(&vertices));
    let mut out = Brep {
        version: record.version,
        tolerance: record.tolerance,
        regions: vec![],
        shells: vec![],
        faces: vec![],
        edges: vec![],
        vertices: vec![],
    };
    let shell_no = |s: &u32| shells.iter().position(|k| k == s).unwrap_or_default() as u32;
    let mut outside = record.regions[0].clone();
    outside.shells = vec![shell_no(&record.regions[region].shells[0])];
    out.regions.push(outside);
    for &r in &kept {
        let mut own = record.regions[r].clone();
        own.shells.iter_mut().for_each(|s| *s = shell_no(s));
        out.regions.push(own);
    }
    for &s in &shells {
        let mut own = record.shells[s as usize].clone();
        if let Boundary::Faces { faces, .. } = &mut own {
            faces.iter_mut().for_each(|f| f.face = face_no[f.face as usize]);
        }
        out.shells.push(own);
    }
    for (f, _) in record.faces.iter().zip(&faces).filter(|(_, k)| **k) {
        let mut own = f.clone();
        for l in &mut own.loops {
            match l {
                FaceLoop::Edges { edges } => edges.iter_mut().for_each(|e| e.edge = edge_no[e.edge as usize]),
                FaceLoop::Vertex { vertex } => *vertex = vertex_no[*vertex as usize],
            }
        }
        out.faces.push(own);
    }
    for (e, _) in record.edges.iter().zip(&edges).filter(|(_, k)| **k) {
        let mut own = e.clone();
        own.uses.retain(|u| faces[u.face as usize]);
        own.uses
            .iter_mut()
            .for_each(|u| u.face = face_no[u.face as usize]);
        own.vertices = own.vertices.map(|v| vertex_no[v as usize]);
        out.edges.push(own);
    }
    let points = record.vertices.iter().zip(&vertices).filter(|(_, k)| **k);
    out.vertices = points.map(|(v, _)| v.clone()).collect();
    let kept = (0..record.faces.len()).filter(|&i| faces[i]).collect();
    Ok((out, kept))
}

/// 断面の領域: (外形, [穴, …])。外形は反時計回り、穴は時計回り。
pub type Region = (Vec<Segment>, Vec<Vec<Segment>>);

/// 押し出し。`regions` は (外形, [穴, …]) の列、`start`..`end` は平面の法線方向の範囲。
///
/// 輪郭どうしが離れていて自分とも交わらなければ、輪郭をそのまま掃引する。`extrude_planar_regions` は輪郭の重なりを
/// 平面の中で整理できるが、できた立体の妥当性を 3 回証明し、それが時間の約 7 割を占める（D81）。
pub fn extrude(frame: Frame, regions: Vec<Region>, start: f64, end: f64) -> Result<Solid> {
    if !loops_apart(&regions) {
        let areas: Vec<_> = regions.iter().map(|(o, h)| region(o, h)).collect();
        return match prism::extrude_planar_regions(&plane(frame), &areas, start, end) {
            // 重なりは先に整理されるので、残るのは角や接点だけで触れ合う輪郭（厚さ 0 のつながりになる）
            Err(solidcore_ops::Error::Unsupported(why)) if why.contains("touch") => Err(Error::new(
                "輪郭どうしが 1 点だけで接しています。離すか、重ねてください",
            )),
            made => made.context("extrude").map(Solid::from),
        };
    }
    let (base, normal) = raised(frame, start);
    let mut solids = Vec::with_capacity(regions.len());
    for (outer, holes) in &in_order(regions) {
        let mut outline = curves(base, outer)?;
        for hole in holes {
            outline.extend(curves(base, hole)?);
        }
        let body = solid_sweep::extrude(&outline, normal, end - start, 0.0, DraftCorner::Curvature, true)
            .context("extrude")?;
        solids.push(body);
    }
    match solids.len() {
        1 => Ok(solids.remove(0).into()),
        _ => union_all(solids).context("union_all").map(Solid::from),
    }
}

/// 勾配の付いた押し出し。スケッチ平面から `length`（負なら逆向き）進むにつれて、壁が材料の内側へ `angle` rad 倒れる
/// （負なら外側へ）。穴の壁も同じ向きに倒れるので、穴は広がっていく。
pub fn extrude_drafted(frame: Frame, regions: &[Region], length: f64, angle: f64) -> Result<Solid> {
    let (_, normal) = raised(frame, 0.0);
    let direction = scale(normal, length.signum());
    let walls = |outline: &[Segment], angle: f64| {
        let outline = curves(frame, outline)?;
        solid_sweep::extrude(
            &outline,
            direction,
            length.abs(),
            angle,
            DraftCorner::Curvature,
            true,
        )
        .context("extrude")
        .map(Solid::from)
    };
    let mut bodies = Vec::with_capacity(regions.len());
    for (outer, holes) in regions {
        let mut body = walls(outer, angle)?;
        for hole in holes {
            body = combined(BooleanOp::Subtract, &body, &walls(hole, -angle)?)?;
        }
        bodies.push(body);
    }
    joined(bodies)
}

/// ロフト。1 つずつの輪郭（平面と、閉じた輪）を順につなぐ。`straight` なら輪郭どうしを直線で、そうでなければ
/// 全部の輪郭をなめらかに通る面でつなぐ。
///
/// 角どうし・向き・始まりは solidcore が合わせる（円は、相手の角に合わせて分かれる）。
pub fn loft(sections: &[(Frame, Vec<Segment>)], straight: bool) -> Result<Solid> {
    const MOST: usize = 4096;
    // 1 周するスプライン（楕円など）と円をつなぐときは、円もスプラインにする（円がベジェの数だけ分かれないように）
    let round = |segs: &[Segment]| matches!(segs, [Segment::Spline(_)]);
    let splined = sections.iter().any(|(_, segs)| round(segs));
    let sections: Vec<(Frame, Vec<Segment>)> = sections
        .iter()
        .map(|(frame, segs)| match segs[..] {
            [Segment::Arc(x, y, r, ..)] if splined => {
                let points = bezier::ellipse([x, y], [r, 0.0], [0.0, r]);
                (*frame, vec![Segment::Spline(points.into())])
            }
            _ => (*frame, segs.clone()),
        })
        .collect();
    let given: Vec<LoftSection> = sections
        .iter()
        .map(|(frame, segs)| LoftSection {
            plane: plane(*frame),
            segs: segs.iter().flat_map(seg2).collect(),
        })
        .collect();
    // 同じスプラインから来たベジェは、1 枚の面にする
    let joins: Vec<Vec<bool>> = sections
        .iter()
        .map(|(_, segs)| {
            let alone = segs.len() == 1;
            let of = |s: &Segment| {
                let n = seg2(s).len();
                (0..n).map(move |i| i > 0 || (alone && n > 1))
            };
            segs.iter().flat_map(of).collect()
        })
        .collect();
    let matched =
        match solid_sweep::match_loft_section_runs(&given, &joins, &[], &[], MOST).context("loft")? {
            LoftMatched::Matched(m) => m.sections,
            _ => return Err(Error::new("ロフト: 輪郭どうしを対応づけられません")),
        };
    let pieces: Vec<Vec<Curve>> = matched
        .iter()
        .zip(&given)
        .map(|(m, g)| {
            let on = |s| Curve::from_seg2(s, &g.plane);
            let all: Option<Vec<Curve>> = m.segs.iter().map(on).collect();
            all.ok_or_else(|| Error::new("ロフト: 長さが 0 の線・円弧があります"))
        })
        .collect::<Result<_>>()?;
    let curves = if matched.iter().any(|m| m.joins.contains(&true)) {
        let runs: Vec<LoftRunSection> = matched
            .iter()
            .zip(&pieces)
            .map(|(m, p)| LoftRunSection {
                pieces: p.iter().map(exact).collect(),
                joins: m.joins.clone(),
            })
            .collect();
        let runs = solid_sweep::loft_runs(&runs, true, false).context("loft")?;
        let curve = |r: &LoftRun, own: &[Curve]| match r.given {
            Some(i) => own[i].clone(),
            None => Curve::Nurbs {
                degree: r.curve.degree,
                points: r
                    .curve
                    .points
                    .iter()
                    .map(|&[x, y, z, w]| [x / w, y / w, z / w, w])
                    .collect(),
                knots: r.curve.knots.clone(),
            },
        };
        let of =
            |(section, own): (&Vec<LoftRun>, &Vec<Curve>)| section.iter().map(|r| curve(r, own)).collect();
        runs.iter().zip(&pieces).map(of).collect()
    } else {
        pieces
    };
    let degree = if straight {
        1
    } else {
        (sections.len() as u32 - 1).min(3)
    };
    solid_sweep::loft(&curves, degree, true)
        .context("loft")
        .map(Solid::from)
}

/// 曲線を、同じ形の（有理）B スプラインにする。円弧は 90° 以下に分けた 2 次。制御点は同次座標。
fn exact(curve: &Curve) -> LoftCurve {
    match curve {
        Curve::Line { start, end } => LoftCurve {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            points: [start, end].map(|p| [p[0], p[1], p[2], 1.0]).to_vec(),
        },
        Curve::Nurbs {
            degree,
            points,
            knots,
        } => LoftCurve {
            degree: *degree,
            knots: knots.clone(),
            points: points
                .iter()
                .map(|&[x, y, z, w]| [x * w, y * w, z * w, w])
                .collect(),
        },
        &Curve::Arc {
            center,
            axis,
            reference,
            radius,
            start,
            end,
        } => {
            let n = ((end - start) / std::f64::consts::FRAC_PI_2 - 1e-9)
                .ceil()
                .max(1.0) as usize;
            let half = (end - start) / n as f64 / 2.0;
            let across = cross(axis, reference);
            let mut points = Vec::with_capacity(2 * n + 1);
            let mut knots = vec![0.0; 3];
            for i in 0..=2 * n {
                let (sin, cos) = (start + i as f64 * half).sin_cos();
                // 奇数番目は、両側の接線の交点（重み cos）
                let (weight, reach) = if i % 2 == 1 {
                    (half.cos(), radius / half.cos())
                } else {
                    (1.0, radius)
                };
                let p = add(
                    center,
                    add(scale(reference, reach * cos), scale(across, reach * sin)),
                );
                points.push([p[0] * weight, p[1] * weight, p[2] * weight, weight]);
                if i % 2 == 0 && i > 0 {
                    knots.extend([(i / 2) as f64 / n as f64; 2]);
                }
            }
            knots.push(1.0);
            LoftCurve {
                degree: 2,
                knots,
                points,
            }
        }
    }
}

/// 回転。断面を、軸（原点・方向、ワールド座標）のまわりに `angle` rad だけ右ねじの向きに回す。
/// 輪郭ごとに回し、穴を引いて領域を合わせる。
pub fn revolve(frame: Frame, regions: &[Region], origin: P3, axis: P3, angle: f64) -> Result<Solid> {
    let turned = |outline: &[Segment]| {
        solid_sweep::revolve(&curves(frame, outline)?, origin, axis, angle, true)
            .context("revolve")
            .map(Solid::from)
    };
    let mut bodies = Vec::with_capacity(regions.len());
    for (outer, holes) in regions {
        let mut body = turned(outer)?;
        for hole in holes {
            body = combined(BooleanOp::Subtract, &body, &turned(hole)?)?;
        }
        bodies.push(body);
    }
    joined(bodies)
}

/// スイープ。経路の始点に置いた断面の輪郭（外形と穴）を、経路に沿って掃引する。
/// 角のある経路は区間に分けて掃引し、角の二等分面で切ってから合わせる（[`crate::mitre`]）。
pub fn sweep(frame: Frame, outlines: &[Vec<Segment>], path_frame: Frame, path: &[Segment]) -> Result<Solid> {
    let Some(first) = path.first() else {
        return Err(Error::new("スイープ: 経路がありません"));
    };
    let outline = outlines.concat();
    let start = to_world(path_frame, first.start());
    let reach = outline
        .iter()
        .flat_map(Segment::sample)
        .map(|p| norm(sub(to_world(frame, p), start)))
        .fold(0.0, f64::max);
    let mut pieces = Vec::new();
    for run in smooth_runs(path, reach)? {
        let section = curves(carried(frame, path_frame, first, &run.path[0]), &outline)?;
        let steps = curves(path_frame, &run.path)?;
        let (body, ..) =
            solid_sweep::sweep_placed(&section, &steps, SweepFrame::Follow, true).context("sweep")?;
        let mut piece = Solid::from(body);
        for &cut in &run.cuts {
            piece = combined(BooleanOp::Subtract, &piece, &cutter(path_frame, cut)?)?;
        }
        pieces.push(piece);
    }
    joined(pieces)
}

/// 経路の始点（`first` の始まり）に置いた断面の平面を、経路の平面の中で `here` の始まりへ運ぶ。
fn carried((origin, x, y): Frame, path_frame: Frame, first: &Segment, here: &Segment) -> Frame {
    let ([ax, ay], [bx, by]) = (first.tangent_at(0.0), here.tangent_at(0.0));
    let (cos, sin) = (ax * bx + ay * by, ax * by - ay * bx);
    let normal = unit(cross(path_frame.1, path_frame.2));
    let turned = |v: P3| {
        let height = scale(normal, dot(v, normal));
        let flat = sub(v, height);
        add(height, add(scale(flat, cos), scale(cross(normal, flat), sin)))
    };
    let offset = turned(sub(origin, to_world(path_frame, first.start())));
    let moved = add(to_world(path_frame, here.start()), offset);
    (moved, turned(x), turned(y))
}

/// 切り口の先を覆う箱。
fn cutter(path_frame: Frame, Cut { at, normal, size }: Cut) -> Result<Solid> {
    let (_, x, y) = path_frame;
    let up = unit(cross(x, y));
    let ahead = add(scale(x, normal[0]), scale(y, normal[1]));
    let corners: [P2; 4] = [[-size, -size], [size, -size], [size, size], [-size, size]];
    let square = (0..4)
        .map(|i| Segment::line(corners[i], corners[(i + 1) % 4]))
        .collect();
    let frame = (to_world(path_frame, at), up, cross(ahead, up));
    extrude(frame, vec![(square, vec![])], 0.0, size)
}

/// 1 つずつ合わせた立体。
fn joined(bodies: Vec<Solid>) -> Result<Solid> {
    let mut bodies = bodies.into_iter();
    let first = bodies.next().ok_or_else(|| Error::new("断面がありません"))?;
    bodies.try_fold(first, |a, b| combined(BooleanOp::Union, &a, &b))
}

/// 2 つの立体の演算（面の由来は使わない）。
fn combined(op: BooleanOp, a: &Solid, b: &Solid) -> Result<Solid> {
    let result = combine(op, &[a, b])?;
    let (solid, _) = result.ok_or_else(|| Error::new("材料が残りません"))?;
    Ok(solid)
}

/// ブーリアン: `a` と、`tools` を合わせたもの。由来の面の番号は、`a` の面、`tools` の面の順の通し番号。
/// 結果が空なら `None`。
///
/// `tools` は先に 1 つの立体にまとめる（離れたものどうしは交差を計算せずに並ぶ）ので、`a` との演算は 1 回で済む。
pub fn boolean(op: BooleanOp, a: &Solid, tools: &[&Solid]) -> Result<Option<Traced>> {
    let solids: Vec<&Solid> = std::iter::once(a).chain(tools.iter().copied()).collect();
    combine(op, &solids)
}

/// 立体を全部合わせる。
pub fn union(solids: &[&Solid]) -> Result<Option<Traced>> {
    combine(BooleanOp::Union, solids)
}

/// 2 つの立体を囲む箱が、はっきり離れているか。
fn boxes_apart(a: &Solid, b: &Solid) -> Result<bool> {
    let ((a_lo, a_hi), (b_lo, b_hi)) = (a.world_bounds()?, b.world_bounds()?);
    let margin = 1e-6 * (diagonal((a_lo, a_hi)) + diagonal((b_lo, b_hi))).max(1.0);
    Ok((0..3).any(|k| b_lo[k] - a_hi[k] > margin || a_lo[k] - b_hi[k] > margin))
}

/// `solids` の先頭と、残りを合わせたものとの演算。
///
/// `solid_boolean` は、交差の無い形どうしの内外を取り違えて、片方を消すことがある（同じ波形のカーテンを一直線に並べたときなど）。
/// そこで離れた形は先に見分ける: カット・共通部分では、箱が離れている相手を外す。和は `union_all` に任せる
/// （離れていることを確かめられた形は、交差を計算せずに並べる）。
fn combine(op: BooleanOp, solids: &[&Solid]) -> Result<Option<Traced>> {
    near_or_world(common_place(solids)?, |place| {
        let mut first = 0;
        let mut copies = Vec::with_capacity(solids.len());
        for (i, solid) in solids.iter().enumerate() {
            if i == 0 || op == BooleanOp::Union || !boxes_apart(solids[0], solid)? {
                copies.push(solid.copy_at(place, first)?.0);
            }
            first += solid.shape()?.groups.count;
        }
        let body = copies.remove(0);
        if copies.is_empty() && solids.len() > 1 {
            return match op {
                BooleanOp::Subtract => Solid::traced(place, body).map(Some),
                _ => Ok(None),
            };
        }
        let tool = match copies.len() {
            1 => copies.remove(0),
            _ => union_all(copies).context("union_all")?,
        };
        if op == BooleanOp::Union {
            let body = union_all(vec![body, tool]).context("union_all")?;
            return Solid::traced(place, body).map(Some);
        }
        solid_boolean(body, tool, op)
            .context("boolean")?
            .map(|body| Solid::traced(place, body))
            .transpose()
    })
}
