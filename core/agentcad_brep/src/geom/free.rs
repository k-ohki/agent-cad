//! 空間の自由な曲線（B スプライン）。
//!
//! ほかのソフトから来た形の、2 つの曲面が接しながらつながる縁に使う。接する所では、交線として解き直すこと
//! （[`super::Traced`]）ができないので、ファイルに書いてある線をそのまま信じる。

use std::f64::consts::TAU;

use super::bspline::Strip;
use crate::math::*;

/// パラメータは、ほかの曲線とそろえて全体で 0〜2π。
#[derive(Clone, Debug)]
pub struct Free {
    strip: Strip,
    /// 区間を等分した所の (パラメータ, 点)
    table: Vec<(f64, P3)>,
    closed: bool,
}

impl PartialEq for Free {
    fn eq(&self, other: &Free) -> bool {
        self.strip == other.strip
    }
}

impl Free {
    pub fn new(strip: Strip) -> Free {
        /// 区間 1 つを分ける数
        const PARTS: usize = 8;
        let mut out = Free {
            strip,
            table: vec![],
            closed: false,
        };
        let (from, to) = out.strip.knots.ends();
        let stops = out.strip.knots.stops();
        let parts = stops
            .windows(2)
            .flat_map(|w| (0..PARTS).map(|k| w[0] + (w[1] - w[0]) * k as f64 / PARTS as f64));
        let at = |x: f64| ((x - from) / (to - from) * TAU, out.strip.at(x)[0]);
        out.table = parts.chain([to]).map(at).collect();
        let ([p, d, _], [q, e, _]) = (out.strip.at(from), out.strip.at(to));
        out.closed = distance(p, q) < TOLERANCE && dot(unit(d), unit(e)) > 1.0 - 1e-6;
        out
    }

    pub fn strip(&self) -> &Strip {
        &self.strip
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// パラメータ t の所の、節の列での位置と、t が 1 増えたときの進み。
    fn place(&self, t: f64) -> (f64, f64) {
        let (from, to) = self.strip.knots.ends();
        let pace = (to - from) / TAU;
        let t = if self.closed && !(0.0..=TAU).contains(&t) {
            t.rem_euclid(TAU)
        } else {
            t.clamp(0.0, TAU)
        };
        (from + pace * t, pace)
    }

    pub fn passing(&self, t: f64) -> (P3, P3) {
        let (x, pace) = self.place(t);
        let [p, d, _] = self.strip.at(x);
        (p, scale(d, pace))
    }

    /// いちばん近い点のパラメータ。
    pub fn parameter(&self, p: P3) -> f64 {
        let gap = |w: &[(f64, P3)]| {
            let d = sub(w[1].1, w[0].1);
            let s = (dot(sub(p, w[0].1), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
            (distance(along(w[0].1, d, s), p), w[0].0 + (w[1].0 - w[0].0) * s)
        };
        let near = self.table.windows(2).map(gap).min_by(|a, b| a.0.total_cmp(&b.0));
        let mut t = near.map_or(0.0, |n| n.1);
        let away = |t: f64| distance(self.passing(t).0, p);
        for _ in 0..20 {
            let (x, pace) = self.place(t);
            let [q, d, dd] = self.strip.at(x);
            let off = sub(q, p);
            let bend = dot(d, d) + dot(off, dd);
            let slope = if bend > 0.0 { bend } else { dot(d, d) };
            let step = -dot(off, d) / slope.max(1e-300) / pace;
            let next = if self.closed {
                t + step
            } else {
                (t + step).clamp(0.0, TAU)
            };
            // 遠ざかるなら、行き過ぎ
            let next = if away(next) > away(t) {
                (t + next) / 2.0
            } else {
                next
            };
            let moved = (next - t).abs();
            t = next;
            if moved < 1e-15 {
                break;
            }
        }
        if self.closed {
            super::wrap(t)
        } else {
            t
        }
    }

    pub fn stops(&self) -> Vec<f64> {
        self.table.iter().map(|p| p.0).collect()
    }

    /// 制御点。曲線は、これを囲む凸多面体の中にある。
    pub fn hull(&self) -> impl Iterator<Item = P3> + '_ {
        self.strip
            .points
            .iter()
            .map(|&[x, y, z, w]| [x / w, y / w, z / w])
    }

    pub fn describe(&self) -> String {
        format!("free curve of {} points", self.strip.points.len())
    }
}
