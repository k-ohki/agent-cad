//! STEP の記録 → 曲面と曲線。
//!
//! 掃いた面・回した面は、元の曲線を見て、平面・円筒・円すい・球・トーラスになるものはそれに直す。ほかのソフトは同じ円筒を
//! 「円を掃いた面」と書くこともあるが、そのままでは、同心の合致のような「円筒だから」できることができなくなる。
//!
//! エッジの曲線は、直線・楕円のほかはみな空間の B スプラインとして読む。これは道案内で、本当の線は後で両側の曲面から
//! 解き直す（[`super::mend`]）。

use std::f64::consts::TAU;

use super::p21::{File, Record, Value};
use super::roll::Ball;
use crate::error::{Error, Result};
use crate::geom::bspline::{arc, Grid, Knots, Strip};
use crate::geom::{
    fit, nurbs, Chain, Cone, Curve, Cylinder, Extruded, Free, Nurbs, Plane, Revolved, Sphere, Surface, Torus,
    Tube,
};
use crate::math::*;

/// 写し取った形を「円だ」「まっすぐだ」とみなす離れ。
const FINE: f64 = 0.1 * TOLERANCE;

/// ファイルの単位 1 つ分の、mm と rad での大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Units {
    pub length: f64,
    pub angle: f64,
}

/// 曲面と、その法線がファイルの曲面の法線と同じ向きか。
pub type Aligned = (Surface, bool);

/// 読んだ曲面。
pub enum Shape {
    Known(Aligned),
    /// 玉の転がった跡。正確な形は、玉の触れている壁が分かってから決まる
    Rolled(Ball),
}

impl Shape {
    /// 壁を見ずに決める曲面。
    pub fn plain(self) -> Result<Aligned> {
        match self {
            Shape::Known(known) => Ok(known),
            Shape::Rolled(ball) => ball.plain(),
        }
    }
}

pub struct Forms<'a> {
    pub file: &'a File,
    pub units: Units,
}

/// 掃く・回す元の曲線。
struct Profile {
    curve: Curve,
    /// 使う部分の途中の点（始めと終わりが書いてあるとき）
    middle: Option<P3>,
}

fn unknown(kind: &str) -> Error {
    Error::File(format!("STEP: {kind} は読めません"))
}

impl Forms<'_> {
    pub fn point(&self, id: u64) -> Result<P3> {
        let at = self.triple(self.file.record(id)?)?;
        Ok(scale(at, self.units.length))
    }

    fn triple(&self, r: &Record) -> Result<P3> {
        match *r.numbers(1)?.as_slice() {
            [x, y, z] => Ok([x, y, z]),
            [x, y] => Ok([x, y, 0.0]),
            _ => Err(Error::File("STEP: 座標の数が 3 つではありません".into())),
        }
    }

    fn direction(&self, id: u64) -> Result<P3> {
        let d = self.triple(self.file.record(id)?)?;
        match norm(d) > 0.0 {
            true => Ok(unit(d)),
            false => Err(Error::File(format!("STEP: #{id} の向きの長さが 0 です"))),
        }
    }

    /// 書いてあれば、その向き。
    fn maybe(&self, r: &Record, i: usize) -> Result<Option<P3>> {
        let id = r.args.get(i).and_then(Value::id);
        id.map(|id| self.direction(id)).transpose()
    }

    /// `AXIS2_PLACEMENT_3D`。
    pub fn frame(&self, id: u64) -> Result<Frame> {
        let r = self.file.record(id)?;
        let origin = self.point(r.id(1)?)?;
        let z = self.maybe(r, 2)?.unwrap_or([0.0, 0.0, 1.0]);
        let x = self.maybe(r, 3)?.unwrap_or([1.0, 0.0, 0.0]);
        let flat = along(x, z, -dot(x, z));
        let x = if norm(flat) > 1e-9 {
            unit(flat)
        } else {
            sideways(z)
        };
        Ok(Frame::new(origin, x, cross(z, x)))
    }

    /// エッジの曲線。
    pub fn curve(&self, id: u64) -> Result<Curve> {
        let r = self.file.record(id)?;
        Ok(match r.kind.as_str() {
            "LINE" => Curve::Line {
                origin: self.point(r.id(1)?)?,
                direction: self.direction(self.file.record(r.id(2)?)?.id(1)?)?,
            },
            "CIRCLE" | "ELLIPSE" => {
                let f = self.frame(r.id(1)?)?;
                let a = r.number(2)? * self.units.length;
                let b = if r.kind == "CIRCLE" {
                    a
                } else {
                    r.number(3)? * self.units.length
                };
                Curve::Ellipse {
                    center: f.origin,
                    x: scale(f.x, a),
                    y: scale(f.y, b),
                }
            }
            // 曲線の一部。どこを使うかは、エッジの頂点で決まる
            "TRIMMED_CURVE" => self.curve(r.id(1)?)?,
            // 曲面の上の線の、空間での形
            "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => self.curve(r.id(1)?)?,
            "POLYLINE" => {
                let points = self.points(r.list(1)?)?;
                let at = |i: usize| i as f64;
                let last = points.len().saturating_sub(1);
                let knots = [at(0)]
                    .into_iter()
                    .chain((0..=last).map(at))
                    .chain([at(last)])
                    .collect();
                free(Strip {
                    knots: Knots::new(1, knots, points.len())?,
                    points,
                })
            }
            _ => free(self.strip(id)?),
        })
    }

    fn points(&self, ids: &[Value]) -> Result<Vec<[f64; 4]>> {
        let point = |v: &Value| {
            let id = v
                .id()
                .ok_or_else(|| Error::File("STEP: 点の並びがおかしいです".into()))?;
            self.point(id).map(|[x, y, z]| [x, y, z, 1.0])
        };
        ids.iter().map(point).collect()
    }

    /// 節の列。書き方が 4 通りある。`own` は、節を書いた記録と、そこでの重なりの数・値の位置。
    fn knots(
        &self,
        id: u64,
        own: Option<(&Record, usize, usize)>,
        degree: usize,
        count: usize,
    ) -> Result<Knots> {
        if let Some((r, counts, values)) = own {
            let mut at = Vec::new();
            for (n, v) in r.numbers(counts)?.into_iter().zip(r.numbers(values)?) {
                at.extend(std::iter::repeat_n(v, n.max(0.0) as usize));
            }
            return Knots::new(degree, at, count);
        }
        let has = |kinds: [&str; 2]| kinds.iter().any(|k| self.file.part(id, k).is_some());
        let step = if has(["BEZIER_CURVE", "BEZIER_SURFACE"]) {
            degree
        } else {
            1
        };
        let is_uniform = has(["UNIFORM_CURVE", "UNIFORM_SURFACE"]);
        let last = (count.saturating_sub(1) / step) as f64;
        let at = (0..count + degree + 1).map(|i| {
            let x = i as f64 - degree as f64;
            if is_uniform {
                x
            } else {
                (x / step as f64).ceil().clamp(0.0, last)
            }
        });
        Knots::new(degree, at.collect(), count)
    }

    fn strip(&self, id: u64) -> Result<Strip> {
        let first = self.file.record(id)?;
        // 重みの無いものは 1 つの記録、あるものは分け合った記録になっている
        let (shape, skip) = match self.file.part(id, "B_SPLINE_CURVE") {
            Some(r) => (r, 0),
            None if first.kind.ends_with("_CURVE") || first.kind.starts_with("B_SPLINE_CURVE") => (first, 1),
            None => return Err(unknown(&first.kind)),
        };
        let degree = shape.number(skip)? as usize;
        let mut points = self.points(shape.list(skip + 1)?)?;
        let own = self.file.part(id, "B_SPLINE_CURVE_WITH_KNOTS");
        let own = own.map(|r| if skip == 1 { (r, 6, 7) } else { (r, 0, 1) });
        if let Some(r) = self.file.part(id, "RATIONAL_B_SPLINE_CURVE") {
            weigh(&mut points, &r.numbers(0)?)?;
        }
        Ok(Strip {
            knots: self.knots(id, own, degree, points.len())?,
            points,
        })
    }

    fn grid(&self, id: u64) -> Result<Grid> {
        let first = self.file.record(id)?;
        let (shape, skip) = match self.file.part(id, "B_SPLINE_SURFACE") {
            Some(r) => (r, 0),
            None if first.kind.ends_with("_SURFACE") || first.kind.starts_with("B_SPLINE_SURFACE") => {
                (first, 1)
            }
            None => return Err(unknown(&first.kind)),
        };
        let degrees = [shape.number(skip)? as usize, shape.number(skip + 1)? as usize];
        let (mut points, mut rows) = (Vec::new(), 0);
        let row = |v: &Value| match v {
            Value::List(row) => self.points(row),
            _ => Err(Error::File("STEP: 点の並びがおかしいです".into())),
        };
        for v in shape.list(skip + 2)? {
            points.extend(row(v)?);
            rows += 1;
        }
        let width = points.len() / rows.max(1);
        if let Some(r) = self.file.part(id, "RATIONAL_B_SPLINE_SURFACE") {
            let mut weights = Vec::new();
            for v in r.list(0)? {
                let Value::List(row) = v else { continue };
                weights.extend(row.iter().filter_map(Value::number));
            }
            weigh(&mut points, &weights)?;
        }
        let own = self.file.part(id, "B_SPLINE_SURFACE_WITH_KNOTS");
        let from = if skip == 1 { 8 } else { 0 };
        let knots = [
            self.knots(id, own.map(|r| (r, from, from + 2)), degrees[0], rows)?,
            self.knots(id, own.map(|r| (r, from + 1, from + 3)), degrees[1], width)?,
        ];
        if rows * width != points.len() {
            return Err(Error::File("STEP: 点の並びがおかしいです".into()));
        }
        Ok(Grid { knots, points })
    }

    /// 面の曲面。`rim` は、面の縁の点（果ての無い曲面を B スプラインに直すとき、どこまで要るか）。
    pub fn surface(&self, id: u64, rim: &[P3]) -> Result<Shape> {
        let r = self.file.record(id)?;
        let size = |i: usize| r.number(i).map(|v| v * self.units.length);
        let made = match r.kind.as_str() {
            "PLANE" => Plane(self.frame(r.id(1)?)?).into(),
            "CYLINDRICAL_SURFACE" => Cylinder {
                frame: self.frame(r.id(1)?)?,
                radius: size(2)?,
            }
            .into(),
            "CONICAL_SURFACE" => {
                let (f, slope) = (self.frame(r.id(1)?)?, (r.number(3)? * self.units.angle).tan());
                cone(&f, size(2)?, slope)
            }
            "SPHERICAL_SURFACE" => Sphere::new(self.frame(r.id(1)?)?.origin, size(2)?).into(),
            "TOROIDAL_SURFACE" => Torus {
                frame: self.frame(r.id(1)?)?,
                major: size(2)?,
                minor: size(3)?,
            }
            .into(),
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                let along = self.direction(self.file.record(r.id(2)?)?.id(1)?)?;
                return extruded(&self.profile(r.id(1)?)?, along, rim).map(Shape::Known);
            }
            "SURFACE_OF_REVOLUTION" => {
                let axis = self.file.record(r.id(2)?)?;
                let z = self.maybe(axis, 2)?.unwrap_or([0.0, 0.0, 1.0]);
                return revolved(&self.profile(r.id(1)?)?, self.point(axis.id(1)?)?, z).map(Shape::Known);
            }
            "OFFSET_SURFACE" => {
                let (basis, aligned) = self.surface(r.id(1)?, rim)?.plain()?;
                let by = if aligned { size(2)? } else { -size(2)? };
                let moved = basis.shifted(by)?;
                let moved = moved.ok_or(Error::Unsupported("つぶれたオフセットの面"))?;
                return Ok(Shape::Known((moved, aligned)));
            }
            _ => {
                let grid = self.grid(id)?;
                if let Some(plane) = nurbs::flat(&grid) {
                    return Ok(Shape::Known((plane.into(), true)));
                }
                if let Some(found) = recognized(&grid, rim) {
                    return Ok(Shape::Known(found));
                }
                match Ball::of(&grid) {
                    Some(ball) => return Ok(Shape::Rolled(ball)),
                    None => Nurbs::new(grid)?.into(),
                }
            }
        };
        Ok(Shape::Known((made, true)))
    }

    fn profile(&self, id: u64) -> Result<Profile> {
        let r = self.file.record(id)?;
        let curve = self.curve(id)?;
        let mut middle = None;
        if r.kind == "TRIMMED_CURVE" && matches!(curve, Curve::Ellipse { .. }) {
            let end = |i: usize| -> Result<Option<f64>> {
                for v in r.list(i)? {
                    match v {
                        Value::Id(id) => return Ok(Some(curve.parameter(self.point(*id)?))),
                        v => {
                            if let Some(v) = v.number() {
                                return Ok(Some(v * self.units.angle));
                            }
                        }
                    }
                }
                Ok(None)
            };
            if let (Some(from), Some(to)) = (end(2)?, end(3)?) {
                let (from, to) = if r.flag(4) { (from, to) } else { (to, from) };
                let lap = (to - from).rem_euclid(TAU);
                let lap = if lap < 1e-12 { TAU } else { lap };
                middle = Some(curve.point(from + lap / 2.0));
            }
        }
        Ok(Profile { curve, middle })
    }
}

fn free(strip: Strip) -> Curve {
    Curve::Free(Box::new(Free::new(strip)))
}

fn weigh(points: &mut [[f64; 4]], weights: &[f64]) -> Result<()> {
    if points.len() != weights.len() || weights.iter().any(|&w| w <= 0.0) {
        return Err(Error::File("STEP: B スプラインの重みがおかしいです".into()));
    }
    for (p, w) in points.iter_mut().zip(weights) {
        p.iter_mut().for_each(|v| *v *= w);
    }
    Ok(())
}

/// 原点での半径が `radius` の円すい。どちら向きに広がっていてもよい。
fn cone(f: &Frame, radius: f64, slope: f64) -> Surface {
    if slope.abs() < 1e-12 {
        return Cylinder { frame: *f, radius }.into();
    }
    let apex = along(f.origin, f.z, -radius / slope);
    let frame = match slope > 0.0 {
        true => f.moved_to(apex),
        false => Frame::new(apex, f.x, scale(f.y, -1.0)),
    };
    Cone {
        frame,
        slope: slope.abs(),
    }
    .into()
}

/// 平面の点の列の正体。
enum Plain {
    Straight { at: P2, along: P2 },
    Round { center: P2, radius: f64 },
    Other,
}

fn plain(points: &[P2]) -> Plain {
    let n = points.len();
    let a = points[0];
    let far = points
        .iter()
        .copied()
        .max_by(|p, q| distance2(*p, a).total_cmp(&distance2(*q, a)));
    let d = sub2(far.unwrap_or(a), a);
    let long = norm2(d);
    if long < TOLERANCE {
        return Plain::Other;
    }
    if points.iter().all(|&p| cross2(d, sub2(p, a)).abs() / long < FINE) {
        return Plain::Straight {
            at: a,
            along: [d[0] / long, d[1] / long],
        };
    }
    // 3 点を通る円
    let (b, c) = (sub2(points[n / 3], a), sub2(points[2 * n / 3], a));
    let twice = 2.0 * cross2(b, c);
    if twice.abs() < 1e-9 * norm2(b) * norm2(c) {
        return Plain::Other;
    }
    let (bb, cc) = (dot2(b, b), dot2(c, c));
    let off = [(c[1] * bb - b[1] * cc) / twice, (b[0] * cc - c[0] * bb) / twice];
    let (center, radius) = ([a[0] + off[0], a[1] + off[1]], norm2(off));
    match points
        .iter()
        .all(|&p| (distance2(p, center) - radius).abs() < FINE)
    {
        true => Plain::Round {
            center,
            // 切りのよい値のすぐそばなら、その値（写しの誤差を消す）
            radius: Some(tidy(radius))
                .filter(|r| (r - radius).abs() < FINE)
                .unwrap_or(radius),
        },
        false => Plain::Other,
    }
}

/// 円なら、その中心・半径と、円の平面の法線。
fn circle_of(curve: &Curve) -> Option<(P3, f64, P3)> {
    match curve {
        Curve::Ellipse { center, x, y } if (norm(*x) - norm(*y)).abs() < 1e-3 * TOLERANCE => {
            Some((*center, norm(*x), unit(cross(*x, *y))))
        }
        _ => None,
    }
}

/// 曲線を B スプラインで。
fn strip_of(curve: &Curve) -> Result<Strip> {
    match curve {
        Curve::Free(s) => Ok(s.strip().clone()),
        Curve::Ellipse { center, x, y } => {
            let (ring, knots) = arc([0.0, TAU]);
            let points = ring.into_iter().map(|[c, s, w]| {
                let p = along(along(scale(*center, w), *x, c), *y, s);
                [p[0], p[1], p[2], w]
            });
            Ok(Strip {
                knots,
                points: points.collect(),
            })
        }
        _ => Err(Error::Unsupported("この曲線を掃いた面")),
    }
}

/// 曲線の上に細かく取った点と、そこでの進む向き。
fn sampled(s: &Strip) -> Vec<(P3, P3)> {
    const PARTS: usize = 6;
    let stops = s.knots.stops();
    let inner = stops.windows(2).flat_map(|w| {
        (0..PARTS)
            .map(|k| w[0] + (w[1] - w[0]) * k as f64 / PARTS as f64)
            .collect::<Vec<_>>()
    });
    let at = inner.chain([s.knots.ends().1]);
    at.map(|x| s.at(x)).map(|[p, d, _]| (p, d)).collect()
}

fn agrees(made: Surface, p: P3, n: P3) -> Aligned {
    let aligned = dot(made.normal(p), n) > 0.0;
    (made, aligned)
}

/// B スプラインの面を見比べる所（端から端までを 0〜1 として）。
const LOOKS: [f64; 5] = [0.03, 0.27, 0.5, 0.71, 0.96];

/// 面の k の向きの、端から x だけ進んだ所。
pub fn part_way(grid: &Grid, k: usize, x: f64) -> f64 {
    let (from, to) = grid.knots[k].ends();
    from + (to - from) * x
}

/// B スプラインで書かれた面が、実は掃いた面・回した面・管なら、それ。
///
/// 円筒もトーラスも B スプラインで書くソフトがある。そのまま読むと、同心の合致などができないうえ、演算も遅くなる。
/// まわりを 1 周する管は、どちらを向いた法線もあるので、このカーネルでは B スプラインのまま扱えない。
fn recognized(grid: &Grid, rim: &[P3]) -> Option<Aligned> {
    let at = |k: usize, x: f64| part_way(grid, k, x);
    let swept = (0..2).find_map(|k| {
        let profile = |x: f64| Profile {
            curve: free(grid.thread(k, at(k, x))),
            middle: None,
        };
        // k の向きに進む線。もう片方の向きにいくつか取り出して見比べる
        let threads = LOOKS.map(|x| grid.thread(1 - k, at(1 - k, x)));
        let (surface, _) = match sweep_of(&threads) {
            Some(z) => extruded(&profile(0.0), z, rim).ok()?,
            None => {
                let (origin, z) = axis_of(&threads)?;
                revolved(&profile(0.5), origin, z).ok()?
            }
        };
        if matches!(surface, Surface::Nurbs(_)) {
            return None;
        }
        confirmed(surface, grid)
    });
    swept.or_else(|| (0..2).find_map(|k| confirmed(Surface::Tube(tube_of(grid, k)?), grid)))
}

/// 見込みどおりの面か、点と向きを確かめる。
fn confirmed(surface: Surface, grid: &Grid) -> Option<Aligned> {
    let mut votes = 0.0;
    for (s, t) in LOOKS.iter().flat_map(|&s| LOOKS.map(|t| (s, t))) {
        let j = grid.at(part_way(grid, 0, s), part_way(grid, 1, t));
        let (off, n) = surface.near(j.at);
        if off.abs() > FINE {
            return None;
        }
        let own = cross(j.slopes[0], j.slopes[1]);
        let share = dot(n, own) / norm(own).max(1e-300);
        if share.abs() < 0.99 {
            return None;
        }
        votes += share;
    }
    // 途中で表裏が変わるなら、折り返した面
    (votes.abs() > 24.5).then_some((surface, votes > 0.0))
}

/// k の向きに進む円の中心と、その速さ・円の半径。
struct Moving {
    center: P3,
    speed: P3,
    radius: f64,
}

/// 円の上の 3 点 p に、外心になる重み（足すと 1）を掛けて足すと、円の中心になる。円の平面は通り道に垂直なので、点の速さの
/// 垂直な成分に同じ重みを掛けて足せば、中心の速さになる（円の傾きが変わる分は、中心からの向きに比例するので消える）。
fn moving(grid: &Grid, k: usize, x: f64) -> Option<Moving> {
    let spots = [0.0, 0.31, 0.64].map(|y| {
        let y = part_way(grid, 1 - k, y);
        let j = match k {
            0 => grid.at(x, y),
            _ => grid.at(y, x),
        };
        (j.at, j.slopes[k])
    });
    let p = spots.map(|s| s.0);
    let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    if norm(n) < TOLERANCE * TOLERANCE {
        return None;
    }
    let n = unit(n);
    let sides = [0, 1, 2].map(|i| {
        let d = sub(p[(i + 2) % 3], p[(i + 1) % 3]);
        dot(d, d)
    });
    let weights = [0, 1, 2].map(|i| sides[i] * (sides[(i + 1) % 3] + sides[(i + 2) % 3] - sides[i]));
    let total: f64 = weights.iter().sum();
    let mean = |v: [P3; 3]| {
        let each = v.into_iter().zip(weights);
        each.fold([0.0; 3], |sum, (v, w)| along(sum, v, w / total))
    };
    let center = mean(p);
    let speed = scale(n, dot(mean(spots.map(|s| s.1)), n));
    Some(Moving {
        center,
        speed,
        radius: distance(center, p[0]),
    })
}

/// 閉じた円を、平面の上の曲線に沿って k の向きへ動かした面なら、その管。
fn tube_of(grid: &Grid, k: usize) -> Option<Tube> {
    let circles = LOOKS.map(|x| {
        let thread = grid.thread(k, part_way(grid, k, x));
        let (from, to) = thread.knots.ends();
        let is_closed = distance(thread.at(from)[0], thread.at(to)[0]) < FINE;
        (is_closed && axis_of(&[thread]).is_some())
            .then(|| moving(grid, k, part_way(grid, k, x)))
            .flatten()
    });
    let [first, .., last] = &circles;
    let (first, last) = (first.as_ref()?, last.as_ref()?);
    let is_same = |c: &Option<Moving>| c.as_ref().is_some_and(|c| (c.radius - first.radius).abs() < FINE);
    if !circles.iter().all(is_same) {
        return None;
    }
    // 通り道の平面は、向きのいちばん違う 2 つの所から決める
    let turns = circles.iter().flatten().map(|c| cross(first.speed, c.speed));
    let up = turns.max_by(|a, b| norm(*a).total_cmp(&norm(*b)))?;
    if norm(up) < 1e-6 * norm(first.speed) * norm(last.speed) {
        return None;
    }
    let z = unit(up);
    let x = unit(first.speed);
    let frame = Frame::new(first.center, x, cross(z, x));
    // 区切りの所では式が決まらないこともあるので、だめなら遠くの点にして、写しを失敗させる
    let on = |s: f64| moving(grid, k, s).map_or(([f64::INFINITY; 3], [0.0; 3]), |m| (m.center, m.speed));
    let points = fit::trace(&grid.knots[k].stops(), on).ok()?.cubics()?;
    let flat = points.iter().map(|&p| frame.local(p));
    let is_flat = flat.clone().all(|p| p[2].abs() < FINE);
    is_flat.then(|| Tube {
        frame,
        chain: Chain::new(flat.map(|[x, y, _]| [x, y]).collect()),
        radius: Some(tidy(first.radius))
            .filter(|r| (r - first.radius).abs() < FINE)
            .unwrap_or(first.radius),
        middle: 0.0,
        is_whole: true,
    })
}

/// どの線も、同じ向き・同じ長さのまっすぐな線なら、その向き。
fn sweep_of(threads: &[Strip]) -> Option<P3> {
    let ends = |s: &Strip| {
        let (from, to) = s.knots.ends();
        [from, (from + to) / 2.0, to].map(|x| s.at(x)[0])
    };
    let [a, _, b] = ends(&threads[0]);
    let d = sub(b, a);
    let long = norm(d);
    let is_same = |s: &Strip| {
        let [p, m, q] = ends(s);
        let aside = cross(sub(m, p), d);
        distance(sub(q, p), d) < 1e-2 * FINE && norm(aside) < 1e-2 * FINE * long
    };
    (long > TOLERANCE && threads.iter().all(is_same)).then(|| scale(d, 1.0 / long))
}

/// どの線も、同じ軸のまわりの円弧なら、その軸。
fn axis_of(threads: &[Strip]) -> Option<(P3, P3)> {
    let mut rounds: Vec<(P3, P3, f64)> = Vec::new();
    for s in threads {
        let (from, to) = s.knots.ends();
        let points: Vec<P3> = (0..9)
            .map(|i| s.at(from + (to - from) * f64::from(i) / 9.0)[0])
            .collect();
        let (a, b, c) = (points[0], sub(points[3], points[0]), sub(points[6], points[0]));
        let n = cross(b, c);
        if norm(b).max(norm(c)) < TOLERANCE {
            continue; // 軸の上の点
        }
        if norm(n) < 1e-6 * norm(b) * norm(c) {
            return None;
        }
        let z = unit(n);
        let (bb, cc, twice) = (dot(b, b), dot(c, c), 2.0 * norm(n));
        // 3 点から等しく離れた点
        let off = scale(sub(scale(cross(c, z), bb), scale(cross(b, z), cc)), 1.0 / twice);
        let (center, radius) = (add(a, off), norm(off));
        let is_round =
            |&p: &P3| (distance(p, center) - radius).abs() < FINE && dot(sub(p, center), z).abs() < FINE;
        if !points.iter().all(is_round) {
            return None;
        }
        rounds.push((center, z, radius));
    }
    // 大きい円ほど、軸の向きが正確に出る
    let &(origin, z, _) = rounds.iter().max_by(|a, b| a.2.total_cmp(&b.2))?;
    let shares = |&(center, n, radius): &(P3, P3, f64)| {
        norm(cross(sub(center, origin), z)) < FINE && norm(cross(n, z)) * radius < FINE
    };
    rounds.iter().all(shares).then_some((origin, z))
}

/// 曲線を z の向きに掃いた面。ファイルの法線は、曲線の進む向き × z。
fn extruded(profile: &Profile, z: P3, rim: &[P3]) -> Result<Aligned> {
    let flat = |d: P3| along(d, z, -dot(d, z));
    if let Curve::Line { origin, direction } = profile.curve {
        let x = flat(direction);
        if norm(x) < 1e-9 {
            return Err(Error::File("STEP: 面が線につぶれています".into()));
        }
        return Ok((Plane(Frame::new(origin, unit(x), z)).into(), true));
    }
    let strip = strip_of(&profile.curve)?;
    let sampled = sampled(&strip);
    let (p, d) = sampled[sampled.len() / 2];
    let points: Vec<P3> = sampled.iter().map(|s| s.0).collect();
    let n = cross(d, z);
    let x = sideways(z);
    let frame = Frame::new(points[0], x, cross(z, x));
    let on = |p: P3| {
        let [x, y, _] = frame.local(p);
        [x, y]
    };
    // 円だと書いてあれば、写し取り直さずにそのまま使う
    let kind = match circle_of(&profile.curve) {
        Some((center, radius, n)) if norm(cross(n, z)) < 1e-12 => Plain::Round {
            center: on(center),
            radius,
        },
        _ => plain(&points.iter().map(|&p| on(p)).collect::<Vec<_>>()),
    };
    let made = match kind {
        Plain::Straight { along: [a, b], .. } => {
            let x = add(scale(frame.x, a), scale(frame.y, b));
            Plane(Frame::new(frame.origin, x, z)).into()
        }
        Plain::Round { center, radius } => Cylinder {
            frame: frame.moved_to(frame.point(center, 0.0)),
            radius,
        }
        .into(),
        Plain::Other => match strip.cubics() {
            Some(own) => {
                let chain = Chain::new(own.into_iter().map(on).collect());
                Extruded { frame, chain }.into()
            }
            None => {
                // 面の届く所までの、高さの幅のある B スプライン
                let range = |points: &[P3]| {
                    let h = points.iter().map(|&p| dot(p, z));
                    h.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| {
                        (lo.min(h), hi.max(h))
                    })
                };
                let ((low, high), (from, to)) = (range(rim), range(&points));
                let spare = 0.01 * (high - low).max(1.0);
                let ends = [low - to - spare, high - from + spare];
                let points = strip.points.iter().flat_map(|&[x, y, zz, w]| {
                    ends.map(|h| {
                        let p = along([x, y, zz], z, w * h);
                        [p[0], p[1], p[2], w]
                    })
                });
                let across = Knots::new(1, vec![0.0, 0.0, 1.0, 1.0], 2)?;
                let grid = Grid {
                    points: points.collect(),
                    knots: [strip.knots.clone(), across],
                };
                Nurbs::new(grid)?.into()
            }
        },
    };
    Ok(agrees(made, p, n))
}

/// 曲線を軸のまわりに回した面。ファイルの法線は、回る向き × 曲線の進む向き。
fn revolved(profile: &Profile, origin: P3, z: P3) -> Result<Aligned> {
    const ASKEW: Error = Error::Unsupported("軸を含む平面に無い曲線を回した面");
    let radial = |p: P3| {
        let d = sub(p, origin);
        along(d, z, -dot(d, z))
    };
    // 曲線の点と、そこでの進む向き
    let (on_curve, strip) = match &profile.curve {
        &Curve::Line { origin: a, direction } => {
            let foot = -dot(radial(a), direction) / norm(cross(direction, z)).max(1e-9).powi(2);
            let other = along(a, direction, foot.abs().min(1e6) + 1.0);
            (vec![(a, direction), (other, direction)], None)
        }
        curve => {
            let strip = strip_of(curve)?;
            (sampled(&strip), Some(strip))
        }
    };
    let points: Vec<P3> = on_curve.iter().map(|s| s.0).collect();
    // 向きを見る点は、使う部分の途中か、軸からいちばん遠い所
    let farthest = on_curve
        .into_iter()
        .max_by(|a, b| norm(radial(a.0)).total_cmp(&norm(radial(b.0))));
    let given = profile
        .middle
        .map(|p| profile.curve.passing(profile.curve.parameter(p)));
    let Some((far, d)) = given.or(farthest).filter(|s| norm(radial(s.0)) > TOLERANCE) else {
        return Err(Error::File("STEP: 面が線につぶれています".into()));
    };
    let x = unit(radial(far));
    let frame = Frame::new(origin, x, cross(z, x));
    if points.iter().any(|&p| dot(sub(p, origin), frame.y).abs() > FINE) {
        return Err(ASKEW);
    }
    let on = |p: P3| [dot(sub(p, origin), x), dot(sub(p, origin), z)];
    let n = cross(cross(z, x), d);
    let kind = match circle_of(&profile.curve) {
        Some((center, radius, _)) => Plain::Round {
            center: on(center),
            radius,
        },
        None => plain(&points.iter().map(|&p| on(p)).collect::<Vec<_>>()),
    };
    let made = match kind {
        Plain::Straight { at, along: [out, up] } => {
            if up.abs() < 1e-12 {
                let f = frame.moved_to(along(origin, z, at[1]));
                Plane(f).into()
            } else {
                cone(&frame.moved_to(along(origin, z, at[1])), at[0], out / up)
            }
        }
        Plain::Round {
            center: [r, h],
            radius,
        } => {
            let middle = along(origin, z, h);
            match r.abs() < FINE {
                true => Sphere::new(middle, radius).into(),
                false => Torus {
                    frame: frame.moved_to(middle),
                    major: r,
                    minor: radius,
                }
                .into(),
            }
        }
        Plain::Other => {
            let strip = strip.ok_or(ASKEW)?;
            if points.iter().any(|&p| on(p)[0] < -FINE) {
                return Err(Error::Unsupported("軸をまたぐ曲線を回した面"));
            }
            match strip.cubics() {
                Some(own) => Revolved::new(frame, Chain::new(own.into_iter().map(on).collect())).into(),
                None => {
                    let turn = |[c, s, w]: P3| {
                        let own = strip.points.iter().map(move |q| {
                            let [r, h] = on([q[0] / q[3], q[1] / q[3], q[2] / q[3]]);
                            let p = scale(frame.point([r * c / w, r * s / w], h), w * q[3]);
                            [p[0], p[1], p[2], w * q[3]]
                        });
                        own.collect::<Vec<_>>()
                    };
                    let (ring, around) = arc([0.0, TAU]);
                    let points = ring.into_iter().flat_map(turn).collect();
                    let grid = Grid {
                        knots: [around, strip.knots.clone()],
                        points,
                    };
                    Nurbs::new(grid)?.into()
                }
            }
        }
    };
    Ok(agrees(made, far, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (輪を z のまわりに回した面。`profile` は半径と高さと重み) トーラスも円筒も、B スプラインで書くソフトがある。
    fn turned(profile: &[P3], knots: Knots) -> Grid {
        let (ring, around) = arc([0.0, TAU]);
        let points = ring.into_iter().flat_map(|[c, s, w]| {
            profile
                .iter()
                .map(move |&[r, h, v]| [r * c * v, r * s * v, h * w * v, w * v])
        });
        Grid {
            points: points.collect(),
            knots: [around, knots],
        }
    }

    #[test]
    fn known_surfaces_are_recognized_in_splines() {
        let (ring, around) = arc([0.0, TAU]);
        let tube = ring
            .iter()
            .map(|[c, s, w]| [7.123456 + 2.0 * c / w, 1.0 + 2.0 * s / w, *w]);
        let torus = turned(&tube.collect::<Vec<_>>(), around);
        let straight = || Knots::new(1, vec![0.0, 0.0, 1.0, 1.0], 2).unwrap();
        let wall = turned(&[[3.0, 0.0, 1.0], [3.0, 5.0, 1.0]], straight());
        for (grid, name) in [(&torus, "torus 7.1235 x 2"), (&wall, "cylinder r=3")] {
            for (grid, outward) in [(grid.clone(), true), (grid.mirrored(), false)] {
                let (surface, aligned) = recognized(&grid, &[]).unwrap();
                assert_eq!((surface.describe().as_str(), aligned), (name, outward));
            }
        }
        // ほんの少し膨らんだ筒は、円筒ではない
        let mut bent = wall;
        bent.points[2][0] *= 1.0 + 1e-6;
        assert!(recognized(&bent, &[]).is_none());
    }
}
