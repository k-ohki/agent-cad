//! ロフトの側面の上で、高さか位置のどちらかが一定の線。
//!
//! 高さが一定の線は、断面に平行な平面での切り口。位置が一定の線は、断面の角どうしをつなぐ縁になる。

use std::f64::consts::TAU;

use super::{Form, Lofted};
use crate::math::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fixed {
    /// 断面の曲線の上の位置
    X(f64),
    Z(f64),
}

/// パラメータは、ほかの曲線とそろえて全体で 0〜2π。
#[derive(Clone, Debug, PartialEq)]
pub struct Iso {
    surface: Lofted,
    fixed: Fixed,
}

impl Iso {
    /// 高さ z の切り口。
    pub fn level(surface: Lofted, z: f64) -> Iso {
        Iso {
            surface,
            fixed: Fixed::Z(z),
        }
    }

    /// 位置 x を通って、最初の断面から最後の断面へ進む線。
    pub fn rail(surface: Lofted, x: f64) -> Iso {
        Iso {
            surface,
            fixed: Fixed::X(x),
        }
    }

    pub fn surface(&self) -> &Lofted {
        &self.surface
    }

    /// t の所の (x, z) と、t が 1 増えたときの進み。
    fn place(&self, t: f64) -> (P2, f64) {
        match self.fixed {
            Fixed::X(x) => {
                let [low, high] = self.surface.ends();
                let pace = (high - low) / TAU;
                ([x, low + pace * t], pace)
            }
            Fixed::Z(z) => ([t / TAU, z], 1.0 / TAU),
        }
    }

    pub fn point(&self, t: f64) -> P3 {
        let ([x, z], _) = self.place(t);
        self.surface.on(x, z)
    }

    pub fn velocity(&self, t: f64) -> P3 {
        let ([x, z], pace) = self.place(t);
        let [up, side] = self.surface.slopes(x, z);
        match self.fixed {
            Fixed::X(_) => scale(up, pace),
            Fixed::Z(_) => scale(side, pace),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.surface.is_closed() && matches!(self.fixed, Fixed::Z(_))
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let at = self.surface.place(p);
        let t = self.along(at);
        if self.is_closed() {
            super::wrap(t)
        } else {
            t
        }
    }

    /// (x, z) のうち、線に沿って変わるほうを、パラメータに直したもの。
    fn along(&self, [x, z]: P2) -> f64 {
        match self.fixed {
            Fixed::X(_) => {
                let [low, high] = self.surface.ends();
                (z - low) / (high - low) * TAU
            }
            Fixed::Z(_) => x * TAU,
        }
    }

    /// 同じ面の上の点が、この線からどれだけ外れているか（符号つき）。
    pub fn aside(&self, p: P3) -> f64 {
        let [x, z] = self.surface.place(p);
        match self.fixed {
            Fixed::X(own) if self.surface.is_closed() => super::wrap((x - own) * TAU),
            Fixed::X(own) => x - own,
            Fixed::Z(own) => z - own,
        }
    }

    pub fn stops(&self) -> Vec<f64> {
        match self.fixed {
            Fixed::X(x) => self.surface.levels().map(|z| self.along([x, z])).collect(),
            Fixed::Z(_) => {
                let n = self.surface.columns();
                let even = (0..=n).map(|k| k as f64 / n as f64);
                // どれかの断面でベジェが切り替わる所でも分ける
                let mut xs: Vec<f64> = even.chain(self.surface.joints()).collect();
                xs.sort_by(f64::total_cmp);
                xs.dedup_by(|a, b| *a - *b < 1e-9);
                xs.into_iter().map(|x| x * TAU).collect()
            }
        }
    }

    /// n の向きに測って折り返さないことが、式から分かるか。
    pub fn is_steady(&self, n: P3) -> bool {
        norm(cross(self.surface.rightward(n), n)) < PARALLEL
    }

    pub fn describe(&self) -> String {
        match self.fixed {
            Fixed::X(x) => format!("rail {} of a loft", tidy(x)),
            Fixed::Z(z) => format!("slice {} of a loft", tidy(z)),
        }
    }
}
