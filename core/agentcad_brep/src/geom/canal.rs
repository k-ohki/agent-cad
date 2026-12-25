//! 管: 両側の壁から同じだけ離れた線（[`Track`]）に沿って、円を動かした面。一般の縁の丸みになる。
//!
//! u は跡に沿った長さ（節を結んだ長さ）、v は管のまわりの角度。v = 0 は 2 つの足の真ん中で、跡の点ごとに決まる。
//! 角度を跡に沿って積み上げないので、1 周してもずれず、使う所（足から足まで）はいつも 0 をはさんで左右同じになる。
//!
//! 直線・円・平面のスプラインに沿う管には、専用の式がある（円筒・[`super::Torus`]・[`super::Tube`]）。ここへ来るのは、
//! 縁に沿って断面の形が変わる丸みだけ。管のまわり全部は使わないので、縦に 1 周する曲面としては扱わない。

use std::f64::consts::TAU;
use std::sync::Arc;

use super::bspline::Grid;
use super::curve::{on_curve, on_line};
use super::fit;
use super::track::{Change, Spot};
use super::{Crossings, Curve, Form, Rail, Surface, Track};
use crate::error::{Error, Result};
use crate::math::*;

/// 法線は、円の中心から外へ。
#[derive(Clone, Debug, PartialEq)]
pub struct Canal {
    track: Arc<Track>,
    radius: f64,
    /// 跡のいちばん急な曲がり方と、足の真ん中の向きのいちばん速いねじれ（どちらも 1 進むごとの rad）
    bend: f64,
    twist: f64,
    /// 足の真ん中から足までの、いちばん広い角度
    half: f64,
}

impl Canal {
    /// 跡を、使う所の先へ延ばしておく長さ（半径の何倍か）。折れた角や斜めの行き止まりでは、丸みは縁の端より先で終わる。
    pub const MARGIN: f64 = 4.0;

    /// 面を、足の先へ延ばしておく角度（rad）。使うのは足から足までだが、折れた角では、管どうしの交線を触れる線の少し先まで追う。
    /// 管のまわり全部にしないのは、使わない側（跡の内側）では、管が自分とぶつかって折れていることがあるから。
    const ASIDE: f64 = 0.3;

    pub fn new(track: Arc<Track>, radius: f64) -> Result<Canal> {
        let (mut bend, mut twist, mut half) = (0.0f64, 0.0f64, 0.0f64);
        // 節の間でも曲がり方は変わるので、真ん中も見る
        let stops: Vec<f64> = track.stops().collect();
        let middles = stops.windows(2).map(|w| (w[0] + w[1]) / 2.0);
        for spot in track.spots().chain(middles.map(|t| track.at(t))) {
            let change = track.change(&spot);
            if track.is_folded(&spot, &change, radius) {
                return Err(Error::Unsupported("半径が、縁の曲がり方より大きい丸み"));
            }
            bend = bend.max(norm(change.bend));
            twist = twist.max(change.twist(&spot).abs());
            half = half.max(spot.half());
        }
        Ok(Canal {
            track,
            radius,
            bend,
            twist,
            half,
        })
    }

    pub fn track(&self) -> &Arc<Track> {
        &self.track
    }

    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// `side` 番目の壁に、線に沿って触れているか（管を太らせたり細らせたりすると、離れる）。
    pub fn touches(&self, side: usize) -> bool {
        (self.track.heights()[side].abs() - self.radius).abs() < TOLERANCE
    }

    /// u の所の断面の円。パラメータは管のまわりの角度。
    pub fn section(&self, u: f64) -> Curve {
        self.ring(&self.track.at(u))
    }

    fn ring(&self, spot: &Spot) -> Curve {
        let [x, y] = spot.axes();
        Curve::circle(&Frame::new(spot.center, x, y), self.radius)
    }

    /// 同じ面の B スプライン。1 周する管では `start` から始める。`around` は、管のまわりの角度の始めと終わり。
    pub fn grid(&self, start: f64, around: [f64; 2]) -> Result<Grid> {
        let r = self.radius;
        let own = self.track.stops();
        let us: Vec<f64> = match self.track.is_closed() {
            false => own.collect(),
            true => {
                let mut us: Vec<f64> = own.map(|u| start + (u - start).rem_euclid(TAU)).collect();
                us.extend([start, start + TAU]);
                us.sort_by(f64::total_cmp);
                us.dedup_by(|a, b| *a - *b < 1e-9);
                us
            }
        };
        let on = |u: f64, inside: f64| {
            let center = self.track.at(u).center;
            let (spot, change, pace) = self.track.passing(inside);
            let ([x, y], twist) = (spot.axes(), change.twist(&spot));
            // 軸は、円の平面といっしょに傾き、足についてまわる
            let turn = |own: P3, other: P3, by: f64| {
                scale(
                    along(scale(spot.ahead, -dot(change.bend, own)), other, by),
                    pace * r,
                )
            };
            let own = self.track.at(u).axes().map(|a| scale(a, r));
            [
                [center, own[0], own[1]],
                [scale(spot.ahead, pace), turn(x, y, twist), turn(y, x, -twist)],
            ]
        };
        fit::rings(&us, around, on, |p| self.height(p))
    }
}

impl Form for Canal {
    fn height(&self, p: P3) -> f64 {
        distance(p, self.track.nearest(p).center) - self.radius
    }

    fn normal(&self, p: P3) -> P3 {
        self.near(p).1
    }

    fn near(&self, p: P3) -> (f64, P3) {
        let spot = self.track.nearest(p);
        let out = sub(p, spot.center);
        match norm(out) {
            // 跡の上では、どの向きも同じ
            far if far < TOLERANCE * 1e-3 => (-self.radius, spot.axes()[0]),
            far => (far - self.radius, scale(out, 1.0 / far)),
        }
    }

    fn piece(&self, p: P3) -> usize {
        let seams = self.track.seams();
        if seams.is_empty() {
            return 0;
        }
        let s = self.track.parameter(&self.track.nearest(p));
        let s = match self.track.is_closed() {
            true => s.rem_euclid(TAU) * self.track.pace(),
            false => s,
        };
        let i = seams.partition_point(|&at| at <= s);
        // 1 周する管では、最後の継ぎ目の先は最初の継ぎ目の手前に続く
        match self.track.is_closed() {
            true => i % seams.len(),
            false => i,
        }
    }

    /// 管のまわりでは、足の少し先（[`Canal::ASIDE`]）で終わる。
    fn overrun(&self, p: P3) -> f64 {
        let spot = self.track.nearest(p);
        let ([x, y], out) = (spot.axes(), sub(p, spot.center));
        let v = dot(out, y).atan2(dot(out, x));
        let aside = (v.abs() - spot.half() - Canal::ASIDE) * self.radius;
        let beyond = match self.track.is_closed() {
            true => 0.0,
            false => {
                let s = self.track.parameter(&spot);
                (-s).max(s - self.track.length())
            }
        };
        aside.max(beyond).max(0.0)
    }

    fn rightward(&self, p: P3) -> P3 {
        self.track.nearest(p).ahead
    }

    fn uv(&self, p: P3) -> P2 {
        let spot = self.track.nearest(p);
        let ([x, y], out) = (spot.axes(), sub(p, spot.center));
        [self.track.parameter(&spot), dot(out, y).atan2(dot(out, x))]
    }

    fn point(&self, [u, v]: P2) -> P3 {
        let spot = self.track.at(u);
        let ([x, y], (sin, cos)) = (spot.axes(), v.sin_cos());
        along(along(spot.center, x, self.radius * cos), y, self.radius * sin)
    }

    fn period(&self) -> Option<f64> {
        self.track.is_closed().then_some(TAU)
    }

    fn is_above(&self, p: P3, q: P3) -> bool {
        // 円を含む平面は、管のほかの所も通る
        let [a, b] = [p, q].map(|p| self.track.nearest(p).center);
        distance(a, b) < 1e-4 * self.track.length()
    }

    /// 曲がった所では内と外で長さが違うが、跡での長さで代表させる。
    fn around(&self, _: f64) -> f64 {
        self.track.pace()
    }

    fn climb(&self) -> f64 {
        self.radius
    }

    /// v が一定の線は、跡の曲がりのほかに、ねじれの分だけ管のまわりを回って曲がる。
    fn widest(&self, fineness: Fineness, _: f64) -> f64 {
        let bend = self.bend + self.radius * self.twist * self.twist;
        match bend * self.track.length() < 1e-9 {
            true => f64::INFINITY,
            false => widest_step(1.0 / bend + self.radius, fineness.half()) / (bend * self.track.pace()),
        }
    }

    fn tallest(&self, fineness: Fineness) -> f64 {
        widest_step(self.radius, fineness.half())
    }

    fn crossings(&self, curve: &Curve) -> Crossings {
        match curve {
            &Curve::Line { origin, direction } => on_line(self, 0.05 * self.radius, origin, direction),
            _ => on_curve(self, curve),
        }
    }

    /// 円の上の点は 中心 + 半径·n(v)。跡の曲がりが κ なら、そこでは 1 − 半径·κ·n(v) 倍の長さを進む。ねじれは、円を自分の上で
    /// 回すだけなので、面積を変えない。
    fn below(&self, from: P3, [u, v]: P2) -> f64 {
        let r = self.radius;
        let (spot, Change { bend, .. }, pace) = self.track.passing(u);
        let ([x, y], to) = (spot.axes(), sub(spot.center, from));
        let (a, b) = (dot(to, x), dot(to, y));
        let (k, l) = (-r * dot(bend, x), -r * dot(bend, y));
        // (a cos v + b sin v + r)(1 + k cos v + l sin v) の、0 から v までの積分
        let (s, c) = v.sin_cos();
        let sum = (a + r * k) * s
            + (b + r * l) * (1.0 - c)
            + r * v
            + a * k * (v + s * c) / 2.0
            + b * l * (v - s * c) / 2.0
            + (a * l + b * k) * s * s / 2.0;
        sum * r * pace
    }

    fn creases(&self) -> [Vec<f64>; 2] {
        let us = self.track.seams().iter().map(|&s| s / self.track.pace());
        [us.collect(), vec![]]
    }

    fn turning(&self, p: P3, d: P3) -> f64 {
        let spot = self.track.nearest(p);
        let (_, Change { bend, .. }, pace) = self.track.passing(self.track.parameter(&spot));
        let stretch = 1.0 - dot(bend, sub(p, spot.center));
        dot(d, spot.ahead) / (stretch * pace)
    }

    fn climbing(&self, p: P3, d: P3) -> f64 {
        let spot = self.track.nearest(p);
        let out = unit(sub(p, spot.center));
        let change = self.track.change(&spot);
        let gone = dot(d, spot.ahead) / (1.0 - dot(change.bend, sub(p, spot.center)));
        dot(d, cross(out, spot.ahead)) / self.radius - change.twist(&spot) * gone
    }

    /// 断面の円と、管に沿った線。
    fn net(&self, center: P3, reach: f64) -> Vec<Curve> {
        const RINGS: i32 = 12;
        let near = self.track.nearest(center);
        // 箱のそばの節と、箱の中を細かく分けた所
        let nodes = self.track.spots();
        let nodes = nodes.filter(|s| distance(s.center, center) < 2.0 * (reach + self.radius));
        let middle = self.track.parameter(&near) * self.track.pace();
        let fine = (-RINGS..=RINGS)
            .map(|k| middle + reach * f64::from(k) / f64::from(RINGS))
            .filter(|s| self.track.is_closed() || (0.0..=self.track.length()).contains(s))
            .map(|s| self.track.at(s / self.track.pace()));
        let rings = nodes.chain(fine).map(|spot| self.ring(&spot));
        // 使う所のまわりの、跡に沿った線
        let step = 1.1 * self.half / 3.0;
        let rails = (-3..=3).map(|k| Curve::Rail(Box::new(Rail::around(self, step * f64::from(k)))));
        rings.chain(rails).collect()
    }

    fn bounds(&self) -> Option<Bounds> {
        let (mut out, margin) = (Bounds::EMPTY, self.radius + self.track.sag());
        for spot in self.track.spots() {
            out.include(spot.center.map(|v| v - margin));
            out.include(spot.center.map(|v| v + margin));
        }
        Some(out)
    }

    fn shifted(&self, by: f64) -> Result<Option<Surface>> {
        let radius = self.radius + by;
        match radius > TOLERANCE {
            true => Ok(Some(Canal::new(self.track.clone(), radius)?.into())),
            false => Ok(None),
        }
    }

    fn describe(&self) -> String {
        format!("canal {} x {}", tidy(self.track.length()), tidy(self.radius))
    }
}
