//! 管に沿った線: 中心の跡から決まった長さだけ離れて、跡についていく線。
//!
//! 使うのは、丸みが壁に触れる線（跡から壁へ下ろした足）。そこでは管と壁が接しているので、2 つの曲面の交線
//! （[`super::Traced`]）としては解けない。跡のほうは 2 つの壁からの高さではっきり決まるので、足として求めれば正確なまま持てる。
//! 丸みを厚さだけずらす（シェル）と、触れる線もいっしょに、跡からの長さだけが変わってずれる。
//! 管のまわりの角度が一定の線は、管に張る網（[`Form::net`]）に使う。

use std::sync::Arc;

use super::{wrap, Canal, Form, Surface, Track};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
enum Aim {
    /// 壁へ下ろした足
    Foot(usize),
    /// 壁へ下ろした足の向きの、管 `canal` の上の所。壁と管が同じだけずれたときの、触れる線
    Beside { canal: Canal, side: usize },
    /// 管 `canal` の、足の真ん中から角度 `v` の所
    Angle { canal: Canal, v: f64 },
}

/// パラメータは、跡と同じ。
#[derive(Clone, Debug, PartialEq)]
pub struct Rail {
    track: Arc<Track>,
    aim: Aim,
}

impl Rail {
    /// 跡の `side` 番目の壁に触れる線。
    pub fn contact(track: &Arc<Track>, side: usize) -> Rail {
        Rail {
            track: track.clone(),
            aim: Aim::Foot(side),
        }
    }

    /// 触れる線を、同じ跡のまわりの、太さの違う管 `wall` の上へ移した線。ほかの面では `None`。
    pub fn moved_to(&self, wall: &Surface) -> Option<Rail> {
        let Surface::Canal(canal) = wall else {
            return None;
        };
        let (side, _) = self.foot()?;
        let is_same = *canal.track() == self.track;
        is_same.then(|| Rail {
            track: self.track.clone(),
            aim: Aim::Beside {
                canal: canal.clone(),
                side,
            },
        })
    }

    /// 壁へ下ろした足をたどる線なら、その壁と、跡からの長さ。
    fn foot(&self) -> Option<(usize, f64)> {
        match &self.aim {
            &Aim::Foot(side) => Some((side, self.track.heights()[side].abs())),
            Aim::Beside { canal, side } => Some((*side, canal.radius())),
            Aim::Angle { .. } => None,
        }
    }

    /// 管のまわりの角度が `v` の線。
    pub fn around(canal: &Canal, v: f64) -> Rail {
        Rail {
            track: canal.track().clone(),
            aim: Aim::Angle {
                canal: canal.clone(),
                v,
            },
        }
    }

    pub fn is_closed(&self) -> bool {
        self.track.is_closed()
    }

    pub fn stops(&self) -> Vec<f64> {
        self.track.stops().collect()
    }

    /// 位置と速さ。
    pub fn passing(&self, t: f64) -> (P3, P3) {
        let (spot, change, speed) = self.track.passing(t);
        // 中心からの向きと、跡に沿って 1 進むごとのその変わり方
        let (out, turn, far) = match &self.aim {
            &Aim::Foot(k) => (spot.feet[k], change.feet[k], self.track.heights()[k].abs()),
            Aim::Beside { canal, side } => (spot.feet[*side], change.feet[*side], canal.radius()),
            Aim::Angle { canal, v } => {
                let ([x, y], (sin, cos)) = (spot.axes(), v.sin_cos());
                let out = add(scale(x, cos), scale(y, sin));
                let up = add(scale(x, -sin), scale(y, cos));
                let leaning = scale(spot.ahead, -dot(change.bend, out));
                (out, along(leaning, up, change.twist(&spot)), canal.radius())
            }
        };
        let velocity = scale(along(spot.ahead, turn, far), speed);
        (along(spot.center, out, far), velocity)
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let spot = match self.foot() {
            Some(foot) => self.track.spot(self.above(foot, p)),
            None => self.track.nearest(p),
        };
        self.track.parameter(&spot)
    }

    /// 線の乗る面の上の点から、跡の高さまで立てた点。平行にずらした壁の法線は、もとの壁の法線と同じ。
    fn above(&self, (side, far): (usize, f64), p: P3) -> P3 {
        let height = far.copysign(self.track.heights()[side]);
        along(p, self.track.walls()[side].normal(p), height)
    }

    /// この線の乗る曲面。
    pub fn surface(&self) -> Surface {
        match &self.aim {
            &Aim::Foot(k) => self.track.walls()[k].clone(),
            Aim::Beside { canal, .. } | Aim::Angle { canal, .. } => canal.clone().into(),
        }
    }

    /// 同じ曲面の上の点が、この線からどれだけ外れているか（符号つき）。
    ///
    /// 触れる線では、点を跡の高さまで持ち上げ、もう片方の壁からの高さを見る。管からの高さは触れる線で 0 に接して折り返すが、
    /// こちらは傾きを持って 0 を通るので、ふつうの零点として解ける。
    pub fn aside(&self, p: P3) -> f64 {
        let on_wall = |k: usize, far: f64| {
            let other = 1 - k;
            self.track.walls()[other].height(self.above((k, far), p)) - self.track.heights()[other]
        };
        match &self.aim {
            &Aim::Foot(k) => on_wall(k, self.track.heights()[k].abs()),
            Aim::Beside { canal, side } => on_wall(*side, canal.radius()),
            Aim::Angle { canal, v } => wrap(canal.uv(p)[1] - v),
        }
    }

    pub fn describe(&self) -> String {
        match &self.aim {
            &Aim::Foot(k) => format!("contact with {}", self.track.walls()[k].describe()),
            Aim::Beside { side, .. } => {
                format!("contact beside {}", self.track.walls()[*side].describe())
            }
            Aim::Angle { v, .. } => format!("rail {} of a canal", tidy(*v)),
        }
    }
}
