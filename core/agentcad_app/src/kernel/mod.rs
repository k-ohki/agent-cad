//! 形状カーネルの入口。フィーチャー・命名は、ここにある型と演算だけを使う。
//!
//! カーネルに求める最も大事な機能は「履歴」: 演算の結果の各面が、入力の何から生まれたか（[`Origin`]）。
//! これが永続名の土台になる。
//!
//! - [`brep`] … 実カーネル。自前の `agentcad_brep`（`docs/KERNEL.md`）
//! - [`prism`] … 押し出しだけの簡易カーネル
//! - [`meshbody`] … 取り込んだメッシュ（どちらのカーネルでも使える）

mod brep;
pub mod facemesh;
pub mod meshbody;
mod prism;
pub mod profile;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::curves2::{Curve, P2};
use crate::error::{fail, Result};
use crate::geom::{along, distance, sub, unit, Plane, P3};
use facemesh::{adjacency, diagonal, distance_to_segment, welded, FaceMesh, TopoEdge};
use meshbody::{mesh_body, Triangles};
use profile::{group_loops, Profile};

pub type Rgb = [f64; 3];
/// 行ごとの 4×4 の姿勢。
pub type Pose = [[f64; 4]; 4];

/// メッシュ化の弦誤差（モデルの大きさに対する比）。
const CHORD: f64 = 1e-3;
/// 平面とみなす誤差（同）。平面のメッシュの頂点は誤差がほぼ 0、曲面の弦誤差はこれよりずっと大きい。
const FLAT: f64 = 1e-6;
/// 頂点をまとめる（溶接する）距離（同）。
const WELD: f64 = 1e-9;

/// 画面での大きさに合わせて替える、表示の細かさ（普段の細かさのほかに作るもの。D161）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// 小さく映るとき
    Far,
    /// 中くらいに映るとき
    Rough,
    /// 大きく映るとき
    Fine,
}

impl Detail {
    /// (弦誤差（モデルの大きさに対する比）, 1 つの弦が見込む角の上限（度）)。画面（scene.js の LEVELS）と同じ比にすること。
    fn limits(self) -> (f64, f64) {
        match self {
            Detail::Far => (8e-3, 90.0),
            Detail::Rough => (2e-3, 60.0),
            Detail::Fine => (2e-4, 5.0),
        }
    }
}

/// 表示用の面とエッジ。
pub type Drawn = (Vec<FaceMesh>, Vec<TopoEdge>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// 自前のカーネル
    Brep,
    Prism,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boolean {
    Union,
    Cut,
    Common,
}

/// 結果の面の由来。
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// 押し出し・回転・スイープの側面（断面の要素の名前）
    Side(String),
    /// 端面（"start" / "end"）
    Cap(&'static str),
    /// 入力の面が残ったもの（何番目の入力の、何番の面か）
    Kept { input: usize, face: usize },
    /// フィレット・面取りの面（元のエッジ）
    Blend { chamfer: bool, edge: usize },
    /// シェルの壁（元の面）
    Wall(Option<usize>),
    /// 取り込んだ形の面
    Imported,
    /// 分からない
    New,
}

/// 演算の結果。`history` は面ごとの由来。
#[derive(Clone)]
pub struct Made {
    pub shape: Arc<Shape>,
    pub history: Vec<Origin>,
    /// 1 枚にまとまって、名前に使われなかったほうの面 (結果の面, 由来)
    pub absorbed: Vec<(usize, Origin)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Tolerance {
    /// 曲面のメッシュの弦誤差より大きい値。
    pub curved: f64,
    /// 平面の頂点の誤差（ほぼ 0）。
    pub flat: f64,
}

/// 円筒面（同心・正接の合致、円形パターンの軸に使う）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cylinder {
    pub point: P3,
    pub direction: P3,
    pub radius: f64,
}

/// カーネルの中の形。
enum Raw {
    Brep(Box<agentcad_brep::topo::Body>),
    /// 面のメッシュがそのまま形（簡易カーネル）
    Faces,
    Mesh(Triangles),
}

/// 立体（不変）。面とエッジは番号で指す。
pub struct Shape {
    raw: Raw,
    faces: Vec<FaceMesh>,
    tol: Tolerance,
    edges: OnceLock<Vec<TopoEdge>>,
    volume: OnceLock<Result<f64>>,
    cylinders: HashMap<usize, Cylinder>,
}

impl Shape {
    fn new(raw: Raw, faces: Vec<FaceMesh>, tol: Tolerance, edges: Option<Vec<TopoEdge>>) -> Shape {
        Shape {
            raw,
            faces,
            tol,
            edges: edges.map(OnceLock::from).unwrap_or_default(),
            volume: OnceLock::new(),
            cylinders: HashMap::new(),
        }
    }

    /// 面ごとのメッシュ（表示用の細かさ）。
    pub fn faces(&self) -> &[FaceMesh] {
        &self.faces
    }

    /// 面のメッシュの上にあるとみなす距離。
    pub fn closeness(&self) -> f64 {
        self.tol.curved
    }

    /// 平面の頂点の誤差。同じ点から作った座標は、この距離まで同じ点とみなす。
    pub fn flatness(&self) -> f64 {
        self.tol.flat
    }

    pub fn edges(&self) -> &[TopoEdge] {
        self.edges.get_or_init(|| adjacency(&self.faces, self.tol.curved))
    }

    /// 両側の面が折れているエッジか。丸みと平らな面の境目のように、なめらかに続くものは違う。
    pub fn is_corner(&self, edge: usize) -> Result<bool> {
        match &self.raw {
            Raw::Brep(_) => brep::is_corner(self, edge),
            Raw::Faces | Raw::Mesh(_) => Ok(true),
        }
    }

    pub fn volume(&self) -> Result<f64> {
        let measure = || match &self.raw {
            Raw::Brep(body) => Ok(agentcad_brep::query::mass::volume(body)),
            Raw::Faces => Ok(self.faces.iter().map(FaceMesh::volume_part).sum()),
            Raw::Mesh(mesh) => Ok(mesh.volume()),
        };
        self.volume.get_or_init(measure).clone()
    }

    /// 形を変える演算に使えるか（取り込んだメッシュは使えない。D71）。
    pub fn is_editable(&self) -> bool {
        !matches!(self.raw, Raw::Mesh(_))
    }

    fn require_editable(&self) -> Result<()> {
        if !self.is_editable() {
            fail!("取り込んだメッシュのボディは形を変えられません（表示・計測・スケッチの参照・合致に使えます）");
        }
        Ok(())
    }

    /// 平面の面なら、その平面（面の上のスケッチ用）。
    pub fn face_plane(&self, face: usize) -> Option<Plane> {
        self.faces[face].plane(self.tol.flat)
    }

    pub fn face_cylinder(&self, face: usize) -> Option<&Cylinder> {
        self.cylinders.get(&face)
    }

    /// 形から決まる順序のキー。以前の名前の番号（`naming/numbered.rs`）の順序に使う。
    fn sort_key(&self, p: P3) -> Vec<i64> {
        p.map(|v| (v / self.tol.curved).round_ties_even() as i64).to_vec()
    }

    pub fn face_sort_key(&self, face: usize) -> Vec<i64> {
        self.sort_key(self.faces[face].centroid())
    }

    pub fn edge_sort_key(&self, edge: usize) -> Vec<i64> {
        self.sort_key(self.edges()[edge].mid)
    }

    /// 平面の法線の向きに、形が占める範囲（平面の原点からの距離の最小・最大）。
    pub fn extent(&self, plane: &Plane) -> Option<(f64, f64)> {
        let mut heights = self.faces.iter().flat_map(|f| &f.pos).map(|&p| plane.height(p));
        let first = heights.next()?;
        Some(heights.fold((first, first), |(lo, hi), h| (lo.min(h), hi.max(h))))
    }

    /// 書き出し用の、細かさを変えた面ごとのメッシュ（D71）。面の番号は [`Shape::faces`] と同じ。
    /// `chord` はモデルの大きさに対する弦誤差。取り込んだメッシュはそのまま。
    pub fn finer_faces(&self, chord: f64) -> Result<Vec<FaceMesh>> {
        match &self.raw {
            Raw::Brep(body) => brep::finer(body, chord),
            _ => Ok(self.faces.clone()),
        }
    }

    /// 細かさを替えた面とエッジ。番号は [`Shape::faces`]・[`Shape::edges`] と同じ。替えられない形（取り込んだメッシュなど）は `None`。
    pub fn detailed(&self, detail: Detail) -> Option<Drawn> {
        match &self.raw {
            Raw::Brep(body) => brep::detailed(body, detail).ok(),
            _ => None,
        }
    }
}

impl std::fmt::Debug for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Shape({} faces)", self.faces.len())
    }
}

/// STEP のファイルから読んだ部品 1 つ（D89）。
#[derive(Clone, Debug)]
pub struct StepBody {
    pub name: String,
    /// この部品だけの STEP（[`Kernel::imported_solid`] に渡すと形になる）。
    pub text: String,
    pub color: Option<Rgb>,
    /// (面の番号, 色)
    pub face_colors: Vec<(usize, Rgb)>,
    /// 置かれている姿勢。
    pub placements: Vec<Pose>,
}

/// STEP のファイルに書く部品 1 つ。
pub struct StepPart {
    pub name: String,
    pub shape: Arc<Shape>,
    pub color: Option<Rgb>,
    /// 部品の色と違う面だけ。
    pub face_colors: Vec<(usize, Rgb)>,
}

/// 演算の結果の面ごとの、由来の入力の面の通し番号（小さい順。空なら演算が作った面）。
type Sources = Vec<Vec<u32>>;

impl Kernel {
    /// 使えるカーネルの名前（使いたい順）。
    pub fn names() -> Vec<&'static str> {
        vec!["brep", "prism"]
    }

    pub fn by_name(name: &str) -> Result<Kernel> {
        match name {
            "auto" | "brep" => Ok(Kernel::Brep),
            "prism" => Ok(Kernel::Prism),
            _ => fail!(
                "カーネル {name} は使えません（使えるもの: {}）",
                Kernel::names().join(", ")
            ),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kernel::Brep => "brep",
            Kernel::Prism => "prism",
        }
    }

    fn unsupported<T>(what: &str) -> Result<T> {
        fail!("このカーネルは{what}に対応していません")
    }

    // ------------------------------------------------------------ 形を作る
    /// 断面の平面の法線の向きへ `length`（負なら逆向き）押し出す。
    pub fn extrude(self, profile: &Profile, length: f64) -> Result<Made> {
        if length == 0.0 {
            fail!("距離が0です");
        }
        let regions = group_loops(&profile.loops);
        let (mut shape, history): (Shape, Vec<Origin>) = match self {
            Kernel::Brep => brep::extrude(profile, &regions, length)?,
            Kernel::Prism => {
                let (faces, origins) = prism::extrude(profile, &regions, length)?;
                (Shape::of_faces(faces), origins)
            }
        };
        shape.cylinders = side_cylinders(&history, profile, |c| match *c {
            Curve::Arc { center, radius, .. } => Some(Cylinder {
                point: profile.plane.to_world(center),
                direction: profile.plane.normal,
                radius,
            }),
            _ => None,
        });
        Ok(Made::new(shape, history))
    }

    /// 勾配の付いた押し出し（角度は度）。断面の平面から離れるほど、材料が内側へ細くなる（負なら広がる）。
    pub fn extrude_drafted(self, profile: &Profile, length: f64, degrees: f64) -> Result<Made> {
        let regions = group_loops(&profile.loops);
        match self {
            Kernel::Brep => {
                let (shape, history) = brep::extrude_drafted(profile, &regions, length, degrees)?;
                Ok(Made::new(shape, history))
            }
            Kernel::Prism => {
                let _ = (regions, length, degrees);
                Kernel::unsupported("勾配の付いた押し出し")
            }
        }
    }

    /// ロフト: 1 つずつの輪郭を順につなぐ。`straight` なら直線で、そうでなければ全部をなめらかに通る面で。
    pub fn loft(self, sections: &[Profile], straight: bool) -> Result<Made> {
        match self {
            Kernel::Brep => {
                let (shape, history) = brep::loft(sections, straight)?;
                Ok(Made::new(shape, history))
            }
            Kernel::Prism => {
                let _ = (sections, straight);
                Kernel::unsupported("ロフト")
            }
        }
    }

    /// 回転。軸は断面の座標の 2 点で、1 点目 → 2 点目の向きに右ねじで回す。
    pub fn revolve(self, profile: &Profile, axis: [P2; 2], degrees: f64) -> Result<Made> {
        let regions = group_loops(&profile.loops);
        let (mut shape, history): (Shape, Vec<Origin>) = match self {
            Kernel::Brep => brep::revolve(profile, &regions, axis, degrees)?,
            Kernel::Prism => {
                let _ = (regions, degrees);
                Kernel::unsupported("回転")?
            }
        };
        let [a, b] = axis;
        let line = Curve::line(a, b);
        let length = line.length();
        let point = profile.plane.to_world(a);
        let direction = unit(sub(profile.plane.to_world(b), point));
        let from_axis = |p: P2| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / length;
        // 軸に平行な線分から生まれた面が円筒
        shape.cylinders = side_cylinders(&history, profile, |c| match *c {
            Curve::Line { start, end } => {
                let (r0, r1) = (from_axis(start), from_axis(end));
                let level = (r1 - r0).abs() <= 1e-9 * c.length().max(1.0) && r0.abs() > 1e-12;
                level.then(|| Cylinder {
                    point,
                    direction,
                    radius: r0.abs(),
                })
            }
            _ => None,
        });
        Ok(Made::new(shape, history))
    }

    /// スイープ（D58）: 断面を、平面の経路に沿って掃引する。`path.loops[0]` は始点から順に並べ、向きをそろえた線・円弧。
    /// 断面は、外接箱の中心を経路の始点に合わせて置く。
    pub fn sweep(self, profile: &Profile, path: &Profile) -> Result<Made> {
        let regions = group_loops(&profile.loops);
        match self {
            Kernel::Brep => {
                let (shape, history) = brep::sweep(profile, &regions, path)?;
                Ok(Made::new(shape, history))
            }
            Kernel::Prism => {
                let _ = (regions, path);
                Kernel::unsupported("スイープ")
            }
        }
    }

    // ------------------------------------------------------------ 形を変える
    /// 先頭の形と、残りを合わせた形との演算。重なって 1 枚になった面は、先にあるほうの面とする。
    pub fn boolean(self, op: Boolean, shapes: &[&Shape]) -> Result<Made> {
        shapes.iter().try_for_each(|s| s.require_editable())?;
        let (shape, sources) = match self {
            Kernel::Brep => brep::boolean(op, shapes)?,
            Kernel::Prism => {
                if op != Boolean::Union {
                    fail!("簡易カーネルは和以外のブーリアンに対応していません（brep を使ってください）");
                }
                let faces: Vec<FaceMesh> = shapes.iter().flat_map(|s| s.faces.iter().cloned()).collect();
                let sources = (0..faces.len() as u32).map(|i| vec![i]).collect();
                (Shape::of_faces(faces), sources)
            }
        };
        Ok(carried(shape, &sources, shapes))
    }

    /// いくつかの形を、合わせずに 1 つに集める（フレームの材。D170）。互いに食い込んでいないこと。由来は、渡した順に並ぶ。
    pub fn gathered(self, parts: &[Made]) -> Result<Made> {
        let shapes: Vec<&Shape> = parts.iter().map(|p| &*p.shape).collect();
        let mut shape = match self {
            Kernel::Brep => brep::gathered(&shapes)?,
            Kernel::Prism => Shape::of_faces(shapes.iter().flat_map(|s| s.faces.iter().cloned()).collect()),
        };
        let mut first = 0;
        for s in shapes {
            let own = s.cylinders.iter().map(|(f, c)| (first + f, *c));
            shape.cylinders.extend(own);
            first += s.faces.len();
        }
        Ok(Made::new(
            shape,
            parts.iter().flat_map(|p| p.history.iter().cloned()).collect(),
        ))
    }

    pub fn fillet(self, shape: &Shape, edges: &[usize], radius: f64) -> Result<Made> {
        self.blend(shape, edges, radius, false)
    }

    /// 面取り（等距離）。
    pub fn chamfer(self, shape: &Shape, edges: &[usize], distance: f64) -> Result<Made> {
        self.blend(shape, edges, distance, true)
    }

    fn blend(self, shape: &Shape, edges: &[usize], size: f64, chamfer: bool) -> Result<Made> {
        shape.require_editable()?;
        let (result, sources): (Shape, Sources) = match self {
            Kernel::Brep => brep::blend(shape, edges, size, chamfer)?,
            Kernel::Prism => Kernel::unsupported(if chamfer { "面取り" } else { "フィレット" })?,
        };
        let mut made = carried(result, &sources, &[shape]);
        // 演算が作った面は、いちばん近い対象のエッジから生まれたものとする
        for (face, origin) in made.shape.faces.iter().zip(&mut made.history) {
            if *origin == Origin::New {
                let points = face.samples();
                let away = |e: usize| {
                    let segments = &shape.edges()[e].segments;
                    let nearest = |&p: &P3| {
                        let each = segments.iter().map(|&s| distance_to_segment(p, s));
                        each.fold(f64::INFINITY, f64::min)
                    };
                    points.iter().map(nearest).fold(0.0, f64::max)
                };
                let away: Vec<(f64, usize)> = edges.iter().map(|&e| (away(e), e)).collect();
                if let Some(&(_, edge)) = away.iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
                    *origin = Origin::Blend { chamfer, edge };
                }
            }
        }
        Ok(made)
    }

    /// シェル: `faces` を取り除き、残りの面を厚さ |thickness| の壁にする（負 = 内側へ）。
    pub fn shell(self, shape: &Shape, faces: &[usize], thickness: f64) -> Result<Made> {
        shape.require_editable()?;
        if thickness == 0.0 {
            fail!("厚さは 0 より大きくしてください");
        }
        let (result, kept, walls): (Shape, Sources, Sources) = match self {
            Kernel::Brep => brep::shell(shape, faces, thickness)?,
            Kernel::Prism => {
                let _ = faces;
                Kernel::unsupported("シェル")?
            }
        };
        let mut made = carried(result, &kept, &[shape]);
        for (origin, wall) in made.history.iter_mut().zip(&walls) {
            if *origin == Origin::New {
                *origin = Origin::Wall(wall.first().map(|&f| f as usize));
            }
        }
        Ok(made)
    }

    /// 抜き勾配: `faces` を、平面 `neutral` と交わる線のまわりに倒す。`neutral` の法線の向きに進むほど、材料が
    /// `degrees` 度だけ細くなる。
    pub fn draft(self, shape: &Shape, faces: &[usize], neutral: &Plane, degrees: f64) -> Result<Made> {
        shape.require_editable()?;
        let (result, sources): (Shape, Sources) = match self {
            Kernel::Brep => brep::draft(shape, faces, neutral, degrees)?,
            Kernel::Prism => {
                let _ = (neutral, degrees);
                Kernel::unsupported("抜き勾配")?
            }
        };
        let mut made = carried(result, &sources, &[shape]);
        // 倒した円筒は円すいになる
        let tilted =
            |i: &usize| matches!(made.history[*i], Origin::Kept { face, .. } if faces.contains(&face));
        let gone: Vec<usize> = (0..made.history.len()).filter(tilted).collect();
        if let Some(shape) = Arc::get_mut(&mut made.shape) {
            shape.cylinders.retain(|i, _| !gone.contains(i));
        }
        Ok(made)
    }

    /// 離れた固まりごとに分ける。由来は `made` のものを引き継ぐ。
    pub fn lumps(self, made: &Made) -> Result<Vec<Made>> {
        let parts = match self {
            Kernel::Brep => brep::lumps(&made.shape)?,
            Kernel::Prism => vec![],
        };
        if parts.is_empty() {
            return Ok(vec![made.clone()]);
        }
        let part = |(shape, sources): (Shape, Sources)| {
            let mut part = carried(shape, &sources, &[&made.shape]);
            part.history = traced_through(&part.history, &[made]);
            part.absorbed.clear(); // 分けるだけなので、まとまる面は無い
            part
        };
        Ok(parts.into_iter().map(part).collect())
    }

    // ------------------------------------------------------------ 取り込み・STEP（D71・D89）
    /// 取り込んだメッシュの形。
    pub fn imported_mesh(mesh: &Triangles, smooth: bool) -> Result<Made> {
        let body = mesh_body(mesh, smooth)?;
        let mut shape = Shape::new(Raw::Mesh(body.mesh), body.faces, body.tol, Some(body.edges));
        shape.cylinders = body.cylinders;
        Ok(Made::imported(shape))
    }

    /// STEP のファイルの中身を読む。2 つ目の値は、読めなかったものの理由。
    pub fn read_step(self, text: &str) -> Result<(Vec<StepBody>, Vec<String>)> {
        match self {
            Kernel::Brep => brep::read_step(text),
            Kernel::Prism => Kernel::unsupported(" STEP "),
        }
    }

    /// [`StepBody::text`] を形にする。
    pub fn imported_solid(self, text: &str) -> Result<Made> {
        match self {
            Kernel::Brep => brep::imported(text).map(Made::imported),
            Kernel::Prism => Kernel::unsupported(" STEP "),
        }
    }

    /// STEP のファイルの中身を作る。`placed` は (部品の番号, 姿勢, 名前)。空なら最初の部品だけのファイル。
    pub fn write_step(
        self,
        name: &str,
        parts: &[StepPart],
        placed: &[(usize, Pose, String)],
    ) -> Result<String> {
        match self {
            Kernel::Brep => brep::write_step(name, parts, placed),
            Kernel::Prism => Kernel::unsupported(" STEP "),
        }
    }
}

impl Made {
    fn new(shape: Shape, history: Vec<Origin>) -> Made {
        Made {
            shape: Arc::new(shape),
            history,
            absorbed: vec![],
        }
    }

    fn imported(shape: Shape) -> Made {
        let history = vec![Origin::Imported; shape.faces.len()];
        Made::new(shape, history)
    }
}

impl Shape {
    /// 面のメッシュがそのまま形になるもの（簡易カーネル）。
    fn of_faces(faces: Vec<FaceMesh>) -> Shape {
        let size = diagonal(&faces).max(1e-9);
        let faces = faces.iter().map(|f| welded(f, WELD * size)).collect();
        Shape::new(Raw::Faces, faces, Tolerance::of_size(size), None)
    }
}

impl Tolerance {
    fn of_size(size: f64) -> Tolerance {
        Tolerance {
            curved: 4.0 * CHORD * size,
            flat: FLAT * size,
        }
    }
}

/// 入力の面が残ったものを [`Origin::Kept`] に、ほかを [`Origin::New`] にする。円筒の軸・半径も引き継ぐ。
/// 2 つの面が 1 枚になったときは番号の小さいほう（ブーリアンなら先頭の形の面）を由来とする。
fn carried(mut shape: Shape, sources: &Sources, inputs: &[&Shape]) -> Made {
    let faces: Vec<(usize, usize)> = inputs
        .iter()
        .enumerate()
        .flat_map(|(input, s)| (0..s.faces.len()).map(move |face| (input, face)))
        .collect();
    let mut history = Vec::with_capacity(sources.len());
    let mut absorbed = Vec::new();
    for (i, from) in sources.iter().enumerate() {
        let mut from = from.iter().map(|&f| faces[f as usize]);
        let Some((input, face)) = from.next() else {
            history.push(Origin::New);
            continue;
        };
        history.push(Origin::Kept { input, face });
        absorbed.extend(from.map(|(input, face)| (i, Origin::Kept { input, face })));
        if let Some(&c) = inputs[input].cylinders.get(&face) {
            shape.cylinders.insert(i, c);
        }
    }
    let mut made = Made::new(shape, history);
    made.absorbed = absorbed;
    made
}

/// 演算の結果の由来（入力の何番の面か）を、入力の面の由来に置き換える。
pub fn traced_through(history: &[Origin], inputs: &[&Made]) -> Vec<Origin> {
    let from = |origin: &Origin| match origin {
        Origin::Kept { input, face } => inputs
            .get(*input)
            .map_or(Origin::New, |m| m.history[*face].clone()),
        other => other.clone(),
    };
    history.iter().map(from).collect()
}

fn side_cylinders(
    history: &[Origin],
    profile: &Profile,
    of: impl Fn(&Curve) -> Option<Cylinder>,
) -> HashMap<usize, Cylinder> {
    let curves: HashMap<&str, Curve> = profile.segments().map(|s| (s.tag.as_str(), s.curve())).collect();
    let sides = history.iter().enumerate().filter_map(|(i, o)| match o {
        Origin::Side(tag) => Some((i, of(curves.get(tag.as_str())?)?)),
        _ => None,
    });
    sides.collect()
}

/// 直線のエッジなら、(始点, 単位方向)。
pub fn straight_edge(edge: &TopoEdge) -> Option<(P3, P3)> {
    let points: Vec<P3> = edge.segments.iter().flatten().copied().collect();
    let first = *points.first()?;
    let mut far = (0.0, first);
    for &p in &points {
        let d = distance(p, first);
        if d > far.0 {
            far = (d, p);
        }
    }
    let (length, end) = far;
    if length < 1e-9 {
        return None;
    }
    let d = unit(sub(end, first));
    let off = |p: P3| {
        let v = sub(p, first);
        distance(v, along([0.0; 3], d, crate::geom::dot(v, d)))
    };
    let straight = points.iter().all(|&p| off(p) <= 1e-4 * length.max(1.0));
    straight.then_some((first, d))
}

#[cfg(test)]
mod tests;
