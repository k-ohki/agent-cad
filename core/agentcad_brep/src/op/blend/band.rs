//! 段 1: エッジごとの帯。
//!
//! エッジに直角な断面で考える。丸みは、両側の面に内側から触れる円。その中心は「どちらの面からも半径だけ離れた点」なので、
//! 曲面の種類を見分けずに、高さの関数だけから解ける。
//!
//! 帯の曲面は「断面の形が、エッジに沿って変わらないか」の 1 つの問いで決まる。
//!
//! | 断面 | 帯の曲面 |
//! |---|---|
//! | 変わらない（[`steady`]） | 式のある曲面。直線のエッジなら円筒、円ならトーラス、平面のスプラインなら `Tube` |
//! | 変わる（[`changing`]） | 中心の跡に沿う管 `Canal`。跡は、両側の面を半径だけずらした面どうしの交線 |

use super::Kind;
use std::f64::consts::TAU;
use std::sync::Arc;

use crate::error::{Error, Result};
use crate::geom::meet::{meet, Meet, Near};
use crate::geom::{
    Canal, Chain, Cone, Curve, Cylinder, Lofted, Plane, Rail, Sphere, Spline, Surface, Torus, Track, Tube,
};
use crate::math::*;
use crate::query::fold::{fold, Fold};
use crate::topo::{Body, Edge, EdgeId, FaceId};

/// 立体の外を向く、面の高さと法線。
#[derive(Clone, Copy)]
pub struct Wall<'a> {
    pub surface: &'a Surface,
    pub flipped: bool,
}

impl<'a> Wall<'a> {
    pub fn of(body: &'a Body, id: FaceId) -> Wall<'a> {
        let face = &body.faces()[id.index()];
        Wall {
            surface: &face.surface,
            flipped: face.flipped,
        }
    }

    /// (外への高さ, 外向きの法線)
    pub fn near(&self, p: P3) -> (f64, P3) {
        let (h, n) = self.surface.near(p);
        match self.flipped {
            true => (-h, scale(n, -1.0)),
            false => (h, n),
        }
    }
}

pub struct Band {
    pub surface: Surface,
    pub flipped: bool,
    /// 両側の面に触れる線。1 点に縮むこともある
    pub contacts: [Curve; 2],
    /// 元のエッジの始点・終点に向かい合う所の、触れる線のパラメータ
    pub ranges: [(f64, f64); 2],
    /// 出っ張った角（材料を削る）か
    pub convex: bool,
    pub kind: Kind,
    pub size: f64,
}

impl Band {
    /// 触れる線の、元のエッジの端 `end`（0 = 始点、1 = 終点）に向かい合う所のパラメータ。
    pub fn end(&self, side: usize, end: usize) -> f64 {
        let (from, to) = self.ranges[side];
        [from, to][end]
    }

    pub fn new(body: &Body, id: EdgeId, sides: [FaceId; 2], size: f64, kind: Kind) -> Result<Band> {
        let edge = body.edge(id);
        let walls = sides.map(|f| Wall::of(body, f));
        let Fold {
            p,
            ahead,
            normals: [a, b],
            bend,
        } = fold(body, id, sides);
        if bend.abs() < 1e-3 {
            return Err(Error::Invalid("なめらかにつながっているエッジは、丸められません"));
        }
        let convex = bend > 0.0;
        let offset = if convex { -size } else { size };
        // 断面の形が変わらない帯は、真ん中の断面 1 つから決まる
        let fixed = match section(&walls, p, ahead, [a, b], size, offset, kind) {
            Some(section) => steady(edge, &walls, &section, size, kind)?,
            None => None,
        };
        let (surface, contacts, ranges) = match (fixed, kind) {
            (Some(strip), _) => strip,
            (None, Kind::Round) => changing(edge, &walls, offset, p)?,
            (None, Kind::Chamfer) => {
                return Err(Error::Unsupported("断面の形が途中で変わるエッジの面取り"));
            }
        };
        // 触れる所では、帯も面と同じ側を向く
        let touch = contacts[0].point((ranges[0].0 + ranges[0].1) / 2.0);
        let flipped = dot(surface.normal(touch), walls[0].near(touch).1) < 0.0;
        Ok(Band {
            surface,
            flipped,
            contacts,
            ranges,
            convex,
            kind,
            size,
        })
    }
}

/// エッジの点 p で、エッジに直角な断面。丸みの円が置けなければ `None`。`normals` は p での外向きの法線。
fn section(
    walls: &[Wall; 2],
    p: P3,
    ahead: P3,
    normals: [P3; 2],
    size: f64,
    offset: f64,
    kind: Kind,
) -> Option<Section> {
    let [a, b] = normals;
    if kind == Kind::Chamfer {
        // エッジを正の向きに使う面は、進む向きの左にある
        let touch = [cross(a, ahead), cross(ahead, b)].map(|d| along(p, d, size));
        return Some(Section { p, center: p, touch });
    }
    let start = along(p, add(a, b), offset / (1.0 + dot(a, b)));
    let level = |q: P3| (dot(sub(q, p), ahead), ahead);
    let away = |w: Wall<'_>, q: P3| {
        let (h, n) = w.near(q);
        (h - offset, n)
    };
    let center = settle(start, |q| [level(q), away(walls[0], q), away(walls[1], q)])
        .filter(|&c| distance(c, p) < 100.0 * size)?;
    // 中心が円筒の軸の上にあると、そこでの法線は決まらない。そのときは、エッジでの法線を使う
    let touch = [0, 1].map(|k| {
        let at = |n: P3| along(center, n, -offset);
        let q = at(walls[k].near(center).1);
        match walls[k].near(q).0.abs() < TOLERANCE * 1e-2 {
            true => q,
            false => at(normals[k]),
        }
    });
    Some(Section { p, center, touch })
}

/// 帯の曲面・触れる線・そのパラメータ（[`Band`] の同じ名前のもの）。
type Strip = (Surface, [Curve; 2], [(f64, f64); 2]);

/// エッジの真ん中での断面: エッジの点、丸みの円の中心、両側の面に触れる点。
struct Section {
    p: P3,
    center: P3,
    touch: [P3; 2],
}

/// 断面の形がエッジに沿って変わらない帯。変わるなら `None`。
fn steady(edge: &Edge, walls: &[Wall; 2], section: &Section, size: f64, kind: Kind) -> Result<Option<Strip>> {
    let &Section { p, center, touch } = section;
    let strip = match &edge.curve {
        Curve::Line { origin, direction } => {
            let moved = |q: P3| Curve::Line {
                origin: add(*origin, sub(q, p)),
                direction: *direction,
            };
            let surface = match kind {
                Kind::Round => {
                    let x = sideways(*direction);
                    Surface::Cylinder(Cylinder {
                        frame: Frame::new(center, x, cross(*direction, x)),
                        radius: size,
                    })
                }
                Kind::Chamfer => Surface::Plane(Plane(Frame::new(
                    touch[0],
                    *direction,
                    unit(sub(touch[1], touch[0])),
                ))),
            };
            (surface, touch.map(moved), [edge.range; 2])
        }
        Curve::Ellipse { center: o, x, y } if is_round(*x, *y) => {
            let radius = norm(*x);
            let axis = Frame::new(*o, scale(*x, 1.0 / radius), scale(*y, 1.0 / radius));
            let out = scale(sub(p, *o), 1.0 / radius);
            // 軸を含む断面での (軸からの距離, 高さ)
            let flat = |q: P3| [dot(sub(q, *o), out), dot(sub(q, *o), axis.z)];
            let rings = touch.map(flat);
            if rings.iter().any(|r| r[0] < -TOLERANCE) {
                return Err(Error::Unsupported("半径が、円の弧の半径より大きい形"));
            }
            // ちょうど中心まで届けば、触れる線は 1 点に縮む（半径 0 の円のまま持つ）
            let moved = |[r, h]: P2| {
                let r = if r < TOLERANCE { 0.0 } else { r };
                Curve::circle(&axis.moved_to(along(*o, axis.z, h)), r)
            };
            let surface = match kind {
                Kind::Round if flat(center)[0].abs() < TOLERANCE => {
                    Surface::Sphere(Sphere::new(center, size))
                }
                Kind::Round => {
                    let [major, h] = flat(center);
                    Surface::Torus(Torus {
                        frame: axis.moved_to(along(*o, axis.z, h)),
                        major,
                        minor: size,
                    })
                }
                Kind::Chamfer => turned(&axis, rings),
            };
            (surface, rings.map(moved), [edge.range; 2])
        }
        Curve::Spline(s) => {
            // 面取りでは、両側へ進んだ分を足した点が、丸みの中心と同じ所になる
            let center = match kind {
                Kind::Round => center,
                Kind::Chamfer => sub(add(touch[0], touch[1]), p),
            };
            match beside_spline(s, edge.range, walls, [p, center], size, kind)? {
                Some(strip) => strip,
                None => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    // エッジに沿って、触れる線がずっと面の上にあるか
    let (_, contacts, ranges) = &strip;
    let is_on = |k: i32| {
        [0, 1].into_iter().all(|i| {
            let (from, to) = ranges[i];
            let p = contacts[i].point(from + (to - from) * f64::from(k) / 6.0);
            walls[i].surface.height(p).abs() < TOLERANCE
        })
    };
    Ok((0..=6).all(is_on).then_some(strip))
}

/// 断面の形がエッジに沿って変わる丸み。`offset` は面の外へ測った、円の中心の高さ。`p` は、エッジの真ん中の点。
///
/// 円の中心は、両側の面をずらした面どうしの交線を通る。エッジの点に向かい合うのは、その線の上でいちばん近い点とする。エッジに直角な
/// 断面で決めると、面が傾いて跡が小さいとき、断面が跡に当たらないことがある。
fn changing(edge: &Edge, walls: &[Wall; 2], offset: f64, p: P3) -> Result<Strip> {
    const LARGE: Error = Error::Unsupported("半径が、面の曲がり方より大きい形");
    let size = offset.abs();
    // 曲面の法線の側から測った高さ
    let ways = walls.map(|w| if w.flipped { -offset } else { offset });
    let mut bounds = Bounds::EMPTY;
    (0..=32).for_each(|k| bounds.include(edge.point(f64::from(k) / 32.0)));
    let near = Near {
        center: scale(add(bounds.lo, bounds.hi), 0.5),
        reach: distance(bounds.lo, bounds.hi) / 2.0 + 2.0 * MARGIN * size,
    };
    let shifted = |k: usize| walls[k].surface.shifted(ways[k])?.ok_or(LARGE);
    let Meet::Along(curves) = meet(&shifted(0)?, &shifted(1)?, near)? else {
        return Err(LARGE);
    };
    let found = curves
        .into_iter()
        .filter_map(|c| nearest(&c, p).map(|(t, far)| (c, t, far)));
    let own = found.min_by(|a, b| a.2.total_cmp(&b.2));
    let (path, middle, _) = own.filter(|own| own.2 < 100.0 * size).ok_or(LARGE)?;
    // 跡のパラメータが、エッジの進む向きに増えるなら 1、減るなら −1
    let halfway = (edge.range.0 + edge.range.1) / 2.0;
    let ahead = scale(edge.curve.velocity(halfway), edge.range.1 - edge.range.0);
    let sign = dot(path.velocity(middle), ahead).signum();
    let beside = [0, 1].map(|k| (walls[k].surface.clone(), ways[k]));
    let (track, range) = if edge.ends[0] == edge.ends[1] {
        if !path.is_periodic() {
            // エッジは 1 周するのに、跡が途切れる
            return Err(LARGE);
        }
        // 1 周する線の始まりは、どこでもよい
        let half = sign * TAU / 2.0;
        (Track::new(path, beside)?, (middle - half, middle + half))
    } else {
        // エッジの両端に向かい合う所
        let facing = |end: usize| {
            let (t, _) = nearest(&path, edge.point(end as f64)).ok_or(LARGE)?;
            let gone = (t - middle) * sign;
            let back = [-1.0, 1.0][end];
            // 真ん中から、始点は後ろへ、終点は先へ進んだ所
            let gone = match path.is_periodic() {
                true => back * (gone * back).rem_euclid(TAU),
                false => gone,
            };
            match gone * back > 0.0 {
                true => Ok(middle + sign * gone),
                false => Err(LARGE),
            }
        };
        let range = (facing(0)?, facing(1)?);
        (reaching(path, beside, range, size)?, range)
    };
    let canal = Canal::new(Arc::new(track), size)?;
    let contacts = [0, 1].map(|side| Curve::Rail(Box::new(Rail::contact(canal.track(), side))));
    Ok((canal.into(), contacts, [range; 2]))
}

/// 曲線の上で p にいちばん近い点の、パラメータと離れ。
fn nearest(curve: &Curve, p: P3) -> Option<(f64, f64)> {
    let turns = match curve {
        Curve::Line { .. } => vec![curve.parameter(p)],
        _ => curve.roots(|t| dot(sub(curve.point(t), p), unit(curve.velocity(t)))),
    };
    let all = turns.into_iter().map(|t| (t, distance(curve.point(t), p)));
    all.min_by(|a, b| a.1.total_cmp(&b.1))
}

/// 帯を、エッジの端の先へ延ばしておく長さ（半径の何倍か）。折れた角や斜めの行き止まりでは、帯は端より先で終わる。
const MARGIN: f64 = 4.0;

/// エッジの端に向かい合う `range` より、両側へ少し延ばした跡。延ばした先で管が裏返るなら、その手前までにする。
fn reaching(path: Curve, walls: [(Surface, f64); 2], range: (f64, f64), size: f64) -> Result<Track> {
    let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
    let stops = path.stops();
    let limits = match (path.is_periodic(), &stops[..]) {
        (true, _) => {
            let left = 0.45 * (TAU - (hi - lo));
            [lo - left, hi + left]
        }
        (false, [first, .., last]) => [first.min(lo), last.max(hi)],
        _ => [f64::NEG_INFINITY, f64::INFINITY],
    };
    let extended = |from: f64, limit: f64| {
        let most = MARGIN * size / norm(path.velocity(from));
        let most = (limit - from).clamp(-most, most);
        let fits = |to: &f64| {
            let part = (from.min(*to), from.max(*to));
            let track = Track::between(path.clone(), walls.clone(), part);
            track.is_ok_and(|t| Canal::new(Arc::new(t), size).is_ok())
        };
        let shares = [1.0, 0.5, 0.25, 0.125].into_iter();
        let longer = shares.map(|s| from + most * s).filter(|&to| to != from);
        longer.into_iter().find(fits).unwrap_or(from)
    };
    let window = (extended(lo, limits[0]), extended(hi, limits[1]));
    Track::between(path, walls, window)
}

/// スプラインのエッジの帯。片側がスプラインの平面、もう片側がそこにまっすぐ立つ壁のときは、円の中心も、
/// エッジから等しく離れた平面の曲線を描く。ほかの組では、断面の形が途中で変わるので `None`。`p` はエッジの上の点、`center` はそこでの円の中心。
fn beside_spline(
    edge: &Spline,
    range: (f64, f64),
    walls: &[Wall; 2],
    [p, center]: [P3; 2],
    size: f64,
    kind: Kind,
) -> Result<Option<Strip>> {
    let is_along = |n: P3| norm(cross(n, edge.plane.z)) < 1e-9;
    let is_flat = walls.map(|w| matches!(w.surface, Surface::Plane(s) if is_along(s.0.z)));
    let is_upright = walls.map(|w| matches!(w.surface, Surface::Extruded(s) if is_along(s.frame.z)));
    let flat = match (is_flat, is_upright) {
        ([true, _], [_, true]) => 0,
        ([_, true], [true, _]) => 1,
        _ => return Ok(None),
    };
    // 使う所だけを取り出し、折れた角で隣の帯まで届くよう、両端を延ばす
    let (closed, turn) = (edge.chain.is_closed(), TAU);
    let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
    let margin = 4.0 * size;
    let own = match closed && hi - lo > turn - 1e-9 {
        true => edge.chain.clone(),
        false if closed && (lo < -1e-9 || hi > turn + 1e-9) => {
            return Err(Error::Unsupported("スプラインの始まりをまたぐエッジの丸み"));
        }
        false => {
            let x = |t: f64| t * edge.chain.span() / turn;
            edge.chain.part(x(lo), x(hi)).extended(margin)
        }
    };
    let across = edge.plane.local(p);
    let [x, y, up] = edge.plane.local(center);
    let [a, b] = own.tangent(own.parameter([across[0], across[1]]));
    let out = dot2(sub2([x, y], [across[0], across[1]]), [b, -a]);
    let pair = own.beside([out, 0.0]);
    let [path, own] = pair.ok_or(Error::Unsupported("半径が、スプラインの曲がり方より大きい形"))?;
    // 延ばした分は、どちらの線でも同じ長さ
    let within = |chain: &Chain| match own.is_closed() {
        true => range,
        false => {
            let share = margin / chain.span() * turn;
            match range.0 < range.1 {
                true => (share, turn - share),
                false => (turn - share, share),
            }
        }
    };
    let raised = edge.plane.moved_to(along(edge.plane.origin, edge.plane.z, up));
    let line = |plane: Frame, chain: &Chain| {
        let chain = chain.clone();
        Curve::Spline(Box::new(Spline { plane, chain }))
    };
    let mut contacts = [line(edge.plane, &path), line(raised, &own)];
    let mut ranges = [within(&path), within(&own)];
    if flat == 1 {
        contacts.reverse();
        ranges.reverse();
    }
    let surface = match kind {
        Kind::Round => Surface::Tube(Tube {
            frame: raised,
            chain: path,
            radius: size,
            middle: (-up).atan2(-out),
            is_whole: false,
        }),
        // 2 本の線を、向かい合う点どうしでまっすぐ結ぶ
        Kind::Chamfer if up < 0.0 => Surface::Lofted(Lofted::ruled(edge.plane, &[own, path], [up, 0.0])),
        Kind::Chamfer => Surface::Lofted(Lofted::ruled(edge.plane, &[path, own], [0.0, up])),
    };
    Ok(Some((surface, contacts, ranges)))
}

/// 1 点に縮んだ円か。
pub fn is_point(curve: &Curve) -> bool {
    matches!(curve, Curve::Ellipse { x, .. } if norm(*x) == 0.0)
}

fn is_round(x: P3, y: P3) -> bool {
    (norm(x) - norm(y)).abs() < TOLERANCE * 1e-2
}

/// 2 つの円を結ぶ、軸のまわりの面。円は (半径, 高さ)。
fn turned(axis: &Frame, [a, b]: [P2; 2]) -> Surface {
    let at = |h: f64| axis.moved_to(along(axis.origin, axis.z, h));
    if (a[1] - b[1]).abs() < TOLERANCE {
        return Surface::Plane(Plane(at(a[1])));
    }
    if (a[0] - b[0]).abs() < TOLERANCE {
        return Surface::Cylinder(Cylinder {
            frame: *axis,
            radius: a[0],
        });
    }
    let slope = (a[0] - b[0]) / (a[1] - b[1]);
    let apex = at(a[1] - a[0] / slope);
    // 頂点から z の向きに広がるようにそろえる
    let frame = match slope > 0.0 {
        true => apex,
        false => Frame::new(apex.origin, apex.x, scale(apex.y, -1.0)),
    };
    Surface::Cone(Cone {
        frame,
        slope: slope.abs(),
    })
}

/// 3 つの (高さ, 向き) が全部 0 になる点。
pub fn settle(start: P3, f: impl Fn(P3) -> [(f64, P3); 3]) -> Option<P3> {
    let mut p = start;
    for _ in 0..50 {
        let [(g, l), (h, m), (k, n)] = f(p);
        // 見当がもう答えなら、向きは要らない（軸の上では、向きが決まらないこともある）
        if g.abs().max(h.abs()).max(k.abs()) < 1e-12 * (1.0 + norm(p)) {
            return Some(p);
        }
        let (mn, nl, lm) = (cross(m, n), cross(n, l), cross(l, m));
        let volume = dot(l, mn);
        if volume.abs() < 1e-9 {
            return None;
        }
        let step = add(add(scale(mn, -g), scale(nl, -h)), scale(lm, -k));
        let step = scale(step, 1.0 / volume);
        p = add(p, step);
        if norm(step) < 1e-11 * (1.0 + norm(p)) {
            return Some(p);
        }
    }
    None
}
