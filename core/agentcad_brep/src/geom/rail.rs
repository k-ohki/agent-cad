//! 管に沿った線: 中心の跡から決まった長さだけ離れて、跡についていく線。
//!
//! 使うのは、丸みが壁に触れる線（跡から壁へ下ろした足）。そこでは管と壁が接しているので、2 つの曲面の交線
//! （[`super::Traced`]）としては解けない。跡のほうは接しない面どうしの交線なので、足として求めれば正確なまま持てる。
//! 管のまわりの角度が一定の線は、管に張る網（[`Form::net`]）に使う。

use std::sync::Arc;

use super::{wrap, Canal, Form, Surface, Track};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
enum Aim {
    /// 壁へ下ろした足
    Foot(usize),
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
        let (center, velocity) = self.track.curve().passing(t);
        let spot = self.track.spot(center);
        let change = self.track.change(&spot);
        // 中心からの向きと、跡に沿って 1 進むごとのその変わり方
        let (out, turn, far) = match &self.aim {
            &Aim::Foot(k) => (spot.feet[k], change.feet[k], self.track.heights()[k].abs()),
            Aim::Angle { canal, v } => {
                let ([x, y], (sin, cos)) = (spot.axes(), v.sin_cos());
                let out = add(scale(x, cos), scale(y, sin));
                let up = add(scale(x, -sin), scale(y, cos));
                let leaning = scale(spot.ahead, -dot(change.bend, out));
                (out, along(leaning, up, change.twist(&spot)), canal.radius())
            }
        };
        let speed = norm(velocity);
        (along(center, out, far), along(velocity, turn, far * speed))
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let center = match &self.aim {
            &Aim::Foot(k) => self.above(k, p),
            Aim::Angle { .. } => self.track.nearest(p).center,
        };
        self.track.parameter(center)
    }

    /// 壁の上の点から、跡の高さまで立てた点。
    fn above(&self, k: usize, p: P3) -> P3 {
        along(p, self.track.walls()[k].normal(p), self.track.heights()[k])
    }

    /// この線の乗る曲面。
    pub fn surface(&self) -> Surface {
        match &self.aim {
            &Aim::Foot(k) => self.track.walls()[k].clone(),
            Aim::Angle { canal, .. } => canal.clone().into(),
        }
    }

    /// 同じ曲面の上の点が、この線からどれだけ外れているか（符号つき）。
    ///
    /// 触れる線では、点を跡の高さまで持ち上げ、もう片方の壁からの高さを見る。管からの高さは触れる線で 0 に接して折り返すが、
    /// こちらは傾きを持って 0 を通るので、ふつうの零点として解ける。
    pub fn aside(&self, p: P3) -> f64 {
        match &self.aim {
            &Aim::Foot(k) => {
                let other = 1 - k;
                self.track.walls()[other].height(self.above(k, p)) - self.track.heights()[other]
            }
            Aim::Angle { canal, v } => wrap(canal.uv(p)[1] - v),
        }
    }

    pub fn describe(&self) -> String {
        match &self.aim {
            &Aim::Foot(k) => format!("contact with {}", self.track.walls()[k].describe()),
            Aim::Angle { v, .. } => format!("rail {} of a canal", tidy(*v)),
        }
    }
}
