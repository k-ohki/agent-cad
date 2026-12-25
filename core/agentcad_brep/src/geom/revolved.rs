//! 曲線を軸のまわりに回した面（スプラインの断面の回転の側面）。u は軸のまわりの角度、v は曲線に沿った長さ。
//!
//! 閉じた曲線を回すと、トーラスのように縦にも 1 周する。そのときは v を 1 周で 2π にする。

use std::f64::consts::TAU;

use super::chain::Spot;
use super::curve::on_curve;
use super::{fan, Chain, Crossings, Curve, Form, Spline, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// 軸は frame の z。曲線の座標は (軸からの距離, 高さ)。法線は、曲線の進む向きの右。
#[derive(Clone, Debug)]
pub struct Revolved {
    pub frame: Frame,
    pub chain: Chain,
    /// ベジェの境目までの、体積の式に出てくる積分
    moments: Vec<[f64; 2]>,
    /// 軸からいちばん遠い所（制御点で見積もる）
    far: f64,
}

impl PartialEq for Revolved {
    fn eq(&self, other: &Revolved) -> bool {
        self.frame == other.frame && self.chain == other.chain
    }
}

impl Revolved {
    pub fn new(frame: Frame, chain: Chain) -> Revolved {
        let mut out = Revolved {
            far: chain.points().iter().map(|p| p[0]).fold(0.0, f64::max),
            frame,
            chain,
            moments: vec![[0.0; 2]],
        };
        for w in out.chain.starts().windows(2) {
            let (last, own) = (
                out.moments[out.moments.len() - 1],
                swept_moments(&out.chain, w[0], w[1]),
            );
            out.moments.push([last[0] + own[0], last[1] + own[1]]);
        }
        out
    }

    /// 軸から外へ向かう単位ベクトル。極では、どこでもよいので x の向き。
    fn radial(&self, p: P3) -> P3 {
        let [x, y, _] = self.frame.local(p);
        match x.hypot(y) {
            r if r < TOLERANCE * 1e-3 => self.frame.x,
            r => add(scale(self.frame.x, x / r), scale(self.frame.y, y / r)),
        }
    }

    fn flat(&self, p: P3) -> P2 {
        let [x, y, z] = self.frame.local(p);
        [x.hypot(y), z]
    }

    fn spot(&self, p: P3) -> Spot {
        self.chain.nearest(self.flat(p))
    }

    /// v が 1 増えたときの長さ。
    fn pace(&self) -> f64 {
        match self.chain.is_closed() {
            true => self.chain.length() / TAU,
            false => 1.0,
        }
    }

    /// 軸を含む平面（`out` は軸から外への向き）での切り口の片側。
    pub fn meridian(&self, out: P3) -> Curve {
        Curve::Spline(Box::new(Spline {
            plane: Frame::new(self.frame.origin, out, self.frame.z),
            chain: self.chain.clone(),
        }))
    }

    /// v までの [∫ r² dz − r z dr, ∫ r dz]。
    fn moments_to(&self, v: f64) -> [f64; 2] {
        let whole = self.moments[self.moments.len() - 1];
        let (laps, v) = match self.chain.is_closed() {
            true => ((v / TAU).floor(), v.rem_euclid(TAU)),
            false => (0.0, v),
        };
        let x = self.chain.at_length(v * self.pace()).x;
        let starts = self.chain.starts();
        let i = starts.partition_point(|&a| a <= x).clamp(1, starts.len() - 1) - 1;
        let own = swept_moments(&self.chain, starts[i], x);
        [0, 1].map(|k| laps * whole[k] + self.moments[i][k] + own[k])
    }
}

fn swept_moments(chain: &Chain, from: f64, to: f64) -> [f64; 2] {
    [0, 1].map(|k| {
        gauss((from, to), |x| {
            // 端の x はベジェの境目なので、中の点だけを見る求積なら、隣と取り違えない
            let ([r, z], [dr, dz]) = (chain.point(x), chain.velocity(x));
            match k {
                0 => r * r * dz - r * z * dr,
                _ => r * dz,
            }
        })
    })
}

impl Form for Revolved {
    fn height(&self, p: P3) -> f64 {
        self.near(p).0
    }

    fn normal(&self, p: P3) -> P3 {
        self.near(p).1
    }

    fn near(&self, p: P3) -> (f64, P3) {
        let at = self.flat(p);
        let spot = self.chain.nearest(at);
        let [dr, dz] = spot.along;
        let normal = along(scale(self.radial(p), dz), self.frame.z, -dr);
        (dot2(sub2(at, spot.at), [dz, -dr]), normal)
    }

    fn piece(&self, p: P3) -> usize {
        self.chain.number(self.flat(p))
    }

    fn rightward(&self, p: P3) -> P3 {
        cross(self.frame.z, self.radial(p))
    }

    fn uv(&self, p: P3) -> P2 {
        let [x, y, _] = self.frame.local(p);
        [y.atan2(x), self.spot(p).s / self.pace()]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let [r, z] = self.chain.at_length(v * self.pace()).at;
        self.frame.point([r * u.cos(), r * u.sin()], z)
    }

    fn period(&self) -> Option<f64> {
        Some(TAU)
    }

    fn lap(&self) -> Option<f64> {
        self.chain.is_closed().then_some(TAU)
    }

    fn poles(&self) -> [Option<f64>; 2] {
        let length = self.chain.length();
        [0.0, length].map(|v| {
            let is_pole = !self.chain.is_closed() && self.chain.at_length(v).at[0].abs() < TOLERANCE;
            is_pole.then_some(v)
        })
    }

    fn around(&self, v: f64) -> f64 {
        self.chain.at_length(v * self.pace()).at[0]
    }

    fn climb(&self) -> f64 {
        self.pace()
    }

    fn widest(&self, fineness: Fineness, v: f64) -> f64 {
        // 軸に近いほど円が小さいので、その分だけ広くまたげる
        let here = self.chain.rough(v * self.pace())[0].max(self.far * 1e-6);
        widest_step(self.far, fineness.half()) * (self.far / here).sqrt()
    }

    fn tallest(&self, fineness: Fineness) -> f64 {
        let radius = self.chain.tightest();
        radius * widest_step(radius, fineness.half()) / self.pace()
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        let Curve::Line { origin, direction } = curve else {
            return on_curve(self, curve);
        };
        // 線の上の点の (軸からの距離)² は t の 2 次式、高さは 1 次式
        let ([x, y, z], [a, b, c]) = (self.frame.local(*origin), self.turned(*direction));
        let (flat, lean) = (a * a + b * b, x * a + y * b);
        let away = |t: f64| (x + a * t).hypot(y + b * t);
        let mut at: Vec<f64> = if c.abs() > 1e-6 {
            // 高さから t を決め、r² の式に入れる
            let f = |piece: super::chain::Cubic| {
                let [r, h] = piece.powers();
                let mut t = h.map(|v| v / c);
                t[0] -= z / c;
                let mut out = super::chain::square(&r);
                let squared = super::chain::square(&t);
                for (k, v) in out.iter_mut().enumerate() {
                    *v -= flat * squared[k] + 2.0 * lean * t.get(k).copied().unwrap_or(0.0);
                }
                out[0] -= x * x + y * y;
                out
            };
            let off = |k: f64| {
                let [r, h] = self.chain.point(k);
                (away((h - z) / c) - r).abs() * c.abs().max(1e-3)
            };
            let on = self.chain.solve(f, off).into_iter();
            on.map(|k| (self.chain.point(k)[1] - z) / c).collect()
        } else {
            // 軸に直角な線: その高さの円と交わる
            let circles = self.chain.on_line([0.0, 1.0], z).into_iter();
            circles
                .flat_map(|k| {
                    let r = self.chain.point(k)[0];
                    let (foot, off) = (-lean / flat, away(-lean / flat));
                    if off > r + TOLERANCE {
                        vec![]
                    } else if off > r - TOLERANCE {
                        vec![foot]
                    } else {
                        let half = ((r * r - off * off) / flat).sqrt();
                        vec![foot - half, foot + half]
                    }
                })
                .collect()
        };
        at.retain(|&t| self.height(curve.point(t)).abs() < TOLERANCE);
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < TOLERANCE * 1e-2);
        Crossings::At(at)
    }

    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let [x, y, z] = self.frame.local(from);
        let out = x * u.cos() + y * u.sin();
        let [own, side] = self.moments_to(v);
        let radius = |v: f64| self.chain.at_length(v * self.pace()).at[0];
        let (r0, r1) = (radius(0.0), radius(v));
        own - out * side + z * (r1 * r1 - r0 * r0) / 2.0
    }

    fn laps(&self, from: P3, u: f64) -> f64 {
        let [x, y, _] = self.frame.local(from);
        let [own, side] = self.moments[self.moments.len() - 1];
        own * u - side * (x * u.sin() + y * (1.0 - u.cos()))
    }

    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const LINES: usize = 40;
        let [cx, cy, _] = self.frame.local(center);
        let f = &self.frame;
        let around =
            fan([cx, cy], reach, LINES).map(|u| self.meridian(add(scale(f.x, u.cos()), scale(f.y, u.sin()))));
        let level = |x: f64| {
            let [r, z] = self.chain.point(x);
            (r > TOLERANCE).then(|| Curve::circle(&f.moved_to(along(f.origin, f.z, z)), r))
        };
        around
            .chain(
                self.chain
                    .stops_near(self.flat(center), reach)
                    .into_iter()
                    .filter_map(level),
            )
            .collect()
    }

    fn bounds(&self) -> Option<Bounds> {
        // 軸の両端の、いちばん遠い所までの箱
        let points = self.chain.points().iter();
        let (mut far, mut lo, mut hi) = (0.0f64, f64::INFINITY, f64::NEG_INFINITY);
        for &[r, z] in points {
            (far, lo, hi) = (far.max(r.abs()), lo.min(z), hi.max(z));
        }
        let f = &self.frame;
        let mut out = Bounds::EMPTY;
        for z in [lo, hi] {
            let o = along(f.origin, f.z, z);
            let reach = |k: usize| far * (1.0 - f.z[k] * f.z[k]).max(0.0).sqrt();
            out.include([0, 1, 2].map(|k| o[k] - reach(k)));
            out.include([0, 1, 2].map(|k| o[k] + reach(k)));
        }
        Some(out)
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let chain = self.chain.beside([by]);
        let [chain] = chain.ok_or(Error::Unsupported("曲がり方より大きくずらしたスプラインの面"))?;
        Ok(Some(Surface::Revolved(Revolved::new(self.frame, chain))))
    }

    fn describe(&self) -> String {
        format!("revolved spline {}", tidy(self.chain.length()))
    }
}

impl Revolved {
    /// 向きの、frame での成分。
    fn turned(&self, d: P3) -> P3 {
        [dot(d, self.frame.x), dot(d, self.frame.y), dot(d, self.frame.z)]
    }
}
