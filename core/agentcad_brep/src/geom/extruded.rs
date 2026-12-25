//! 平面の曲線を、平面に直角にまっすぐ掃いた面（スプラインの断面の押し出しの側面）。u は曲線に沿った長さ、v は高さ。
//!
//! 1 周する曲線では、ほかの曲面とそろえて、u を 1 周で 2π にする。

use std::f64::consts::TAU;

use super::chain::Spot;
use super::curve::on_curve;
use super::{Chain, Crossings, Curve, Form, Lofted, Spline, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// 曲線は frame の xy 平面の上。法線は、曲線の進む向きの右。
#[derive(Clone, Debug, PartialEq)]
pub struct Extruded {
    pub frame: Frame,
    pub chain: Chain,
}

impl Extruded {
    fn spot(&self, p: P3) -> Spot {
        let [x, y, _] = self.frame.local(p);
        self.chain.nearest([x, y])
    }

    /// 平面の向きを空間の向きに。
    fn lifted(&self, [x, y]: P2) -> P3 {
        add(scale(self.frame.x, x), scale(self.frame.y, y))
    }

    /// 曲線の上の点を通る縦の線。
    pub fn upright(&self, x: f64) -> Curve {
        Curve::Line {
            origin: self.frame.point(self.chain.point(x), 0.0),
            direction: self.frame.z,
        }
    }
}

/// 進む向きの右。
fn right_of([x, y]: P2) -> P2 {
    [y, -x]
}

impl Form for Extruded {
    fn height(&self, p: P3) -> f64 {
        self.near(p).0
    }

    fn normal(&self, p: P3) -> P3 {
        self.near(p).1
    }

    fn near(&self, p: P3) -> (f64, P3) {
        let [x, y, _] = self.frame.local(p);
        let spot = self.chain.nearest([x, y]);
        let out = right_of(spot.along);
        (dot2(sub2([x, y], spot.at), out), self.lifted(out))
    }

    fn swinging(&self, p: P3, d: P3) -> P3 {
        let [x, y, _] = self.frame.local(p);
        let spot = self.chain.nearest([x, y]);
        // 端の先は、まっすぐ続く
        if !self.chain.is_closed() && !(0.0..=self.chain.length()).contains(&spot.s) {
            return [0.0; 3];
        }
        let (ahead, bend) = (self.lifted(spot.along), self.chain.curvature(spot.x));
        let off = dot2(sub2([x, y], spot.at), right_of(spot.along));
        scale(ahead, bend * dot(d, ahead) / (1.0 + bend * off))
    }

    fn piece(&self, p: P3) -> usize {
        let [x, y, _] = self.frame.local(p);
        self.chain.number([x, y])
    }

    fn rightward(&self, p: P3) -> P3 {
        self.lifted(self.spot(p).along)
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, y, z] = self.frame.local(p);
        [self.chain.nearest([x, y]).s / self.around(z), z]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        self.frame.point(self.chain.at_length(u * self.around(v)).at, v)
    }

    fn period(&self) -> Option<f64> {
        self.chain.is_closed().then_some(TAU)
    }

    fn is_above(&self, p: P3, q: P3) -> bool {
        // 縦の線を含む平面は、曲線のほかの所も通る
        let gap = (self.spot(p).s - self.spot(q).s).abs();
        let gap = if self.chain.is_closed() {
            gap.min(self.chain.length() - gap)
        } else {
            gap
        };
        gap < 1e-4 * self.chain.length()
    }

    fn around(&self, _: f64) -> f64 {
        match self.chain.is_closed() {
            true => self.chain.length() / TAU,
            false => 1.0,
        }
    }

    fn widest(&self, fineness: Fineness, v: f64) -> f64 {
        let radius = self.chain.tightest();
        radius * widest_step(radius, fineness) / self.around(v)
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        let flat = |d: P3| [dot(d, self.frame.x), dot(d, self.frame.y)];
        let at = match curve {
            Curve::Line { origin, direction } => {
                let ([x, y, _], d) = (self.frame.local(*origin), flat(*direction));
                let pace = norm2(d);
                if pace < PARALLEL {
                    return match self.height(*origin).abs() < TOLERANCE {
                        true => Crossings::Within,
                        false => Crossings::At(vec![]),
                    };
                }
                let n = right_of(d).map(|v| v / pace);
                let on = self.chain.on_line(n, dot2(n, [x, y]));
                on.into_iter()
                    .map(|k| dot2(sub2(self.chain.point(k), [x, y]), d) / (pace * pace))
                    .collect()
            }
            Curve::Ellipse { center, x, y } => {
                let ([a, b, _], p, q) = (self.frame.local(*center), flat(*x), flat(*y));
                let area = cross2(p, q);
                let size = norm2(p).max(norm2(q));
                if area.abs() < 1e-6 * size * size {
                    return on_curve(self, curve);
                }
                // 楕円を単位円に移す写し
                let rows = [[q[1] / area, -q[0] / area], [-p[1] / area, p[0] / area]];
                let shift = rows.map(|r| -dot2(r, [a, b]));
                let unit = |k: usize, at: P2| dot2(rows[k], at) + shift[k];
                let small = area.abs() / size;
                let on = self.chain.on_conic(rows, shift, small);
                on.into_iter()
                    .map(|k| {
                        let at = self.chain.point(k);
                        unit(1, at).atan2(unit(0, at))
                    })
                    .collect()
            }
            _ => return on_curve(self, curve),
        };
        Crossings::At(at)
    }

    /// (p − from)·n は高さによらない。
    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let [x, y, _] = self.frame.local(from);
        let spot = self.chain.at_length(u * self.around(v));
        dot2(sub2(spot.at, [x, y]), right_of(spot.along)) * self.around(v) * v
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LEVELS: i32 = 24;
        let [x, y, z] = self.frame.local(center);
        let step = |k: i32| z + reach * f64::from(k) / f64::from(LEVELS);
        let level = |k: i32| {
            Curve::Spline(Box::new(Spline {
                plane: self
                    .frame
                    .moved_to(along(self.frame.origin, self.frame.z, step(k))),
                chain: self.chain.clone(),
            }))
        };
        let stops = self.chain.stops_near([x, y], reach).into_iter();
        stops
            .map(|x| self.upright(x))
            .chain((-LEVELS..=LEVELS).map(level))
            .collect()
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let chain = self.chain.beside([by]);
        let [chain] = chain.ok_or(Error::Unsupported("曲がり方より大きくずらしたスプラインの面"))?;
        let frame = self.frame;
        Ok(Some(Surface::Extruded(Extruded { frame, chain })))
    }

    /// 倒すと、使う範囲の下の端と上の端の曲線を、向かい合う点どうしでまっすぐ結んだ面になる。
    fn tilted(&self, neutral: &Frame, rate: f64, (low, high): (f64, f64)) -> Result<Surface> {
        let up = dot(self.frame.z, neutral.z);
        let base = neutral.local(self.frame.origin)[2];
        if norm(cross(self.frame.z, neutral.z)) > 1e-9 {
            return Err(Error::Unsupported("引き抜く向きに軸がそろっていない面の抜き勾配"));
        }
        // frame の高さで測った、下の端と上の端
        let mut ends = [low, high].map(|h| (h - base) / up);
        ends.sort_by(f64::total_cmp);
        let chains = self.chain.beside(ends.map(|w| rate * (base + up * w)));
        let chains = chains.ok_or(Error::Unsupported("曲がり方より大きく倒したスプラインの面"))?;
        Ok(Surface::Lofted(Lofted::ruled(self.frame, &chains, ends)))
    }

    fn describe(&self) -> String {
        format!("extruded spline {}", tidy(self.chain.length()))
    }
}
