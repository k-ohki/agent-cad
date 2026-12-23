//! 経路に沿って断面を掃引するときの、案内の線と、角の縁。
//!
//! 断面の点は、経路から左へ a、上へ h の所を動く。上から見ると、経路を a だけ横にずらした線（オフセット）になる。
//! 経路が角で折れると、前後のずらした線は a ごとに違う所で出会う。その点を断面の要素に沿って並べたものが、角の縁。
//!
//! 直線どうしの角なら、縁は角を 2 等分する平面の上に並ぶ（額縁の留め継ぎ）。円弧の入る角では平面から少し外れるが、
//! どの点も前後の面の両方に必ず乗るので、すき間も段もできない。

use super::section::Segment;
use super::Chain;
use super::{Curve, Spline, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// 経路の要素 1 つを、果てなく延ばした線。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    Line {
        from: P2,
        along: P2,
    },
    /// `side` は、左へ曲がるなら 1、右なら −1
    Arc {
        center: P2,
        radius: f64,
        side: f64,
    },
}

/// 左へ 90° 回す。
fn left_of([x, y]: P2) -> P2 {
    [-y, x]
}

impl Guide {
    pub fn of(s: &Segment) -> Result<Guide> {
        Ok(match *s {
            Segment::Line { start, end } => Guide::Line {
                from: start,
                along: sub2(end, start).map(|v| v / distance2(start, end)),
            },
            Segment::Arc {
                center,
                radius,
                sweep,
                ..
            } => Guide::Arc {
                center,
                radius,
                side: sweep.signum(),
            },
            Segment::Spline(_) => return Err(Error::Unsupported("スプラインの経路に沿ったスイープ")),
        })
    }

    /// 線の上（かオフセットの上）の点での、左の向き。
    pub fn left(&self, p: P2) -> P2 {
        match *self {
            Guide::Line { along, .. } => left_of(along),
            Guide::Arc { center, side, .. } => {
                let d = sub2(center, p);
                d.map(|v| v * side / norm2(d))
            }
        }
    }

    /// 点が左へどれだけずれているか。
    fn offset(&self, p: P2) -> f64 {
        match *self {
            Guide::Line { from, along } => dot2(sub2(p, from), left_of(along)),
            Guide::Arc { center, radius, side } => side * (radius - distance2(p, center)),
        }
    }
}

/// 経路の角。前後の線を同じだけ左へずらしたときに、出会う点を答える。
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    guides: [Guide; 2],
    /// 出会う点が 2 つあるうちの、どちらか
    side: f64,
    at: P2,
}

impl Corner {
    pub fn new(before: Guide, after: Guide, at: P2) -> Corner {
        let side = match (before, after) {
            (Guide::Line { .. }, Guide::Line { .. }) => 1.0,
            (Guide::Line { along, .. }, Guide::Arc { center, .. })
            | (Guide::Arc { center, .. }, Guide::Line { along, .. }) => {
                dot2(sub2(at, center), along).signum()
            }
            (Guide::Arc { center: a, .. }, Guide::Arc { center: b, .. }) => {
                cross2(sub2(b, a), sub2(at, a)).signum()
            }
        };
        Corner {
            guides: [before, after],
            side,
            at,
        }
    }

    /// 左へ a ずらした 2 本の線が出会う点。届かなければ `None`。
    pub fn point(&self, a: f64) -> Option<P2> {
        // 丸めで落ちる桁を減らすため、2 乗の差は和と差の積で求める
        let half = |r: f64, h: f64| ((r - h) * (r + h)).max(0.0).sqrt();
        match self.guides {
            [Guide::Line { .. }, Guide::Line { .. }] => Some(along2(self.at, self.slide(self.at), a)),
            [Guide::Line { from, along }, Guide::Arc { center, radius, side }]
            | [Guide::Arc { center, radius, side }, Guide::Line { from, along }] => {
                let up = left_of(along);
                let (r, h) = (radius - side * a, dot2(sub2(from, center), up) + a);
                (r >= h.abs()).then(|| along2(along2(center, up, h), along, self.side * half(r, h.abs())))
            }
            [Guide::Arc {
                center: c,
                radius: r,
                side: s,
            }, Guide::Arc {
                center: d,
                radius: q,
                side: t,
            }] => {
                let (r, q, gap) = (r - s * a, q - t * a, distance2(c, d));
                let toward = sub2(d, c).map(|v| v / gap);
                let x = (gap + (r - q) * (r + q) / gap) / 2.0;
                let up = left_of(toward);
                (r >= x.abs()).then(|| along2(along2(c, toward, x), up, self.side * half(r, x.abs())))
            }
        }
    }

    /// a が 1 増えたときの、出会う点 p の動き。どちらの線から見ても、左へ 1 進む。
    fn slide(&self, p: P2) -> P2 {
        let [m, n] = self.guides.map(|g| g.left(p));
        let k = 1.0 + dot2(m, n);
        [(m[0] + n[0]) / k, (m[1] + n[1]) / k]
    }
}

/// 断面の円弧が、経路の角に作る縁。パラメータは断面の円弧の角度。
#[derive(Clone, Debug, PartialEq)]
pub struct Mitre {
    /// 経路の平面
    plane: Frame,
    corner: Corner,
    /// 断面の円弧の中心（左へ, 上へ）と半径
    center: P2,
    radius: f64,
    /// 前後の側面
    surfaces: [Surface; 2],
}

impl Mitre {
    /// 縁の曲線。直線どうしの角では楕円になる。
    pub fn curve(plane: &Frame, corner: &Corner, center: P2, radius: f64, surfaces: [Surface; 2]) -> Curve {
        if let [Guide::Line { .. }, Guide::Line { .. }] = corner.guides {
            let slide = corner.slide(corner.at);
            return Curve::Ellipse {
                center: plane.point(along2(corner.at, slide, center[0]), center[1]),
                x: scale(sub(plane.point(slide, 0.0), plane.origin), radius),
                y: scale(plane.z, radius),
            };
        }
        Curve::Mitre(Box::new(Mitre {
            plane: *plane,
            corner: corner.clone(),
            center,
            radius,
            surfaces,
        }))
    }

    /// 断面のスプラインが、直線どうしの角に作る縁。角を 2 等分する平面の上で、横に伸ばしたスプラインになる。
    pub fn spline(plane: &Frame, corner: &Corner, chain: &Chain) -> Option<Curve> {
        let [Guide::Line { .. }, Guide::Line { .. }] = corner.guides else {
            return None;
        };
        let slide = corner.slide(corner.at);
        let longer = norm2(slide);
        let across = scale(sub(plane.point(slide, 0.0), plane.origin), 1.0 / longer);
        Some(Curve::Spline(Box::new(Spline {
            plane: Frame::new(plane.point(corner.at, 0.0), across, plane.z),
            chain: chain.mapped(|[a, h]| [longer * a, h]),
        })))
    }

    pub fn surfaces(&self) -> &[Surface; 2] {
        &self.surfaces
    }

    /// 上から見た位置。使わない角度では線が届かないことがあるので、そこは角の点にしておく。
    fn over(&self, t: f64) -> P2 {
        let a = self.center[0] + self.radius * t.cos();
        self.corner.point(a).unwrap_or(self.corner.at)
    }

    pub fn point(&self, t: f64) -> P3 {
        self.plane
            .point(self.over(t), self.center[1] + self.radius * t.sin())
    }

    pub fn velocity(&self, t: f64) -> P3 {
        let slide = self.corner.slide(self.over(t));
        let (da, dh) = (-self.radius * t.sin(), self.radius * t.cos());
        let flat = add(scale(self.plane.x, slide[0]), scale(self.plane.y, slide[1]));
        add(scale(flat, da), scale(self.plane.z, dh))
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let [x, y, h] = self.plane.local(p);
        let a = self.corner.guides[0].offset([x, y]);
        (h - self.center[1]).atan2(a - self.center[0])
    }

    pub fn describe(&self) -> String {
        format!("mitre r={}", tidy(self.radius))
    }
}
