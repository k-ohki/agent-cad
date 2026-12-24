//! 段 1: エッジごとの帯。
//!
//! エッジに直角な断面で考える。丸みは、両側の面に内側から触れる円。その中心は「どちらの面からも半径だけ離れた点」なので、
//! 曲面の種類を見分けずに、高さの関数だけから解ける。直線のエッジなら中心は直線を、円のエッジなら円を描き、帯は円筒かトーラスになる。

use super::Kind;
use crate::error::{Error, Result};
use crate::geom::{Chain, Cone, Curve, Cylinder, Lofted, Plane, Sphere, Spline, Surface, Torus, Tube};
use crate::math::*;
use crate::topo::{Body, EdgeId, FaceId};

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
        // 断面での、丸みの中心と、両側の面に触れる点
        let (center, touch) = match kind {
            Kind::Round => {
                let offset = if convex { -size } else { size };
                let start = along(p, add(a, b), offset / (1.0 + dot(a, b)));
                let level = |q: P3| (dot(sub(q, p), ahead), ahead);
                let away = |w: Wall<'_>, q: P3| {
                    let (h, n) = w.near(q);
                    (h - offset, n)
                };
                let center = settle(start, |q| [level(q), away(walls[0], q), away(walls[1], q)])
                    .filter(|&c| distance(c, p) < 100.0 * size)
                    .ok_or(Error::Unsupported("半径が大きすぎて、両側の面に触れない形"))?;
                // 中心が円筒の軸の上にあると、そこでの法線は決まらない。そのときは、エッジでの法線を使う
                let touch = [0, 1].map(|k| {
                    let at = |n: P3| along(center, n, -offset);
                    let q = at(walls[k].near(center).1);
                    match walls[k].near(q).0.abs() < TOLERANCE * 1e-2 {
                        true => q,
                        false => at([a, b][k]),
                    }
                });
                (center, touch)
            }
            // エッジを正の向きに使う面は、進む向きの左にある
            Kind::Chamfer => {
                let touch = [cross(a, ahead), cross(ahead, b)].map(|d| along(p, d, size));
                (p, touch)
            }
        };
        let (surface, contacts, ranges) = match &edge.curve {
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
                beside_spline(s, edge.range, &walls, [p, center], size, kind)?
            }
            _ => return Err(Error::Unsupported("直線・円・スプラインでないエッジの丸み")),
        };
        // 断面の形が、エッジに沿って変わらないか
        for k in 0..=6 {
            let off = |i: usize| {
                let (from, to) = ranges[i];
                let p = contacts[i].point(from + (to - from) * f64::from(k) / 6.0);
                walls[i].surface.height(p).abs()
            };
            if off(0).max(off(1)) > TOLERANCE {
                return Err(Error::Unsupported("断面の形が途中で変わるエッジの丸み"));
            }
        }
        let flipped = dot(surface.normal(touch[0]), add(a, b)) < 0.0;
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

/// エッジの真ん中での折れ方。
pub struct Fold {
    pub p: P3,
    /// 進む向き
    pub ahead: P3,
    /// 両側の面の、外向きの法線
    pub normals: [P3; 2],
    /// 折れの大きさ（法線どうしの sin）。正なら出っ張り、負ならへこみ
    pub bend: f64,
}

pub fn fold(body: &Body, id: EdgeId, sides: [FaceId; 2]) -> Fold {
    let edge = body.edge(id);
    let middle = (edge.range.0 + edge.range.1) / 2.0;
    let p = edge.curve.point(middle);
    let sign = (edge.range.1 - edge.range.0).signum();
    let ahead = scale(unit(edge.curve.velocity(middle)), sign);
    let normals = sides.map(|f| Wall::of(body, f).near(p).1);
    let bend = dot(cross(normals[0], normals[1]), ahead);
    Fold {
        p,
        ahead,
        normals,
        bend,
    }
}

/// エッジの端 `end` から、別のエッジへ折れずに続くか。
pub fn is_smooth(body: &Body, (one, end): (EdgeId, usize), other: EdgeId) -> bool {
    let v = body.edge(one).ends[end];
    // 端から離れていく向き
    let leaving = |e: EdgeId, end: usize| {
        let edge = body.edge(e);
        let t = [edge.range.0, edge.range.1];
        scale(unit(edge.curve.velocity(t[end])), (t[1 - end] - t[end]).signum())
    };
    let own = leaving(one, end);
    let is_next = |k: usize| body.edge(other).ends[k] == v && norm(add(own, leaving(other, k))) < 1e-6;
    one != other && [0, 1].into_iter().any(is_next)
}

/// 帯の曲面・触れる線・そのパラメータ（[`Band`] の同じ名前のもの）。
type Strip = (Surface, [Curve; 2], [(f64, f64); 2]);

/// スプラインのエッジの帯。片側がスプラインの平面、もう片側がそこにまっすぐ立つ壁のときは、円の中心も、
/// エッジから等しく離れた平面の曲線を描く。`p` はエッジの上の点、`center` はそこでの円の中心。
fn beside_spline(
    edge: &Spline,
    range: (f64, f64),
    walls: &[Wall; 2],
    [p, center]: [P3; 2],
    size: f64,
    kind: Kind,
) -> Result<Strip> {
    let is_along = |n: P3| norm(cross(n, edge.plane.z)) < 1e-9;
    let is_flat = walls.map(|w| matches!(w.surface, Surface::Plane(s) if is_along(s.0.z)));
    let is_upright = walls.map(|w| matches!(w.surface, Surface::Extruded(s) if is_along(s.frame.z)));
    let flat = match (is_flat, is_upright) {
        ([true, _], [_, true]) => 0,
        ([_, true], [true, _]) => 1,
        _ => {
            return Err(Error::Unsupported(
                "平らな面とまっすぐな壁の間でないスプラインの丸み・面取り",
            ))
        }
    };
    // 使う所だけを取り出し、折れた角で隣の帯まで届くよう、両端を延ばす
    let (closed, turn) = (edge.chain.is_closed(), std::f64::consts::TAU);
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
    Ok((surface, contacts, ranges))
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
