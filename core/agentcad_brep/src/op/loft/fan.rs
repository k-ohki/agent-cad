//! 段 3: 平行でない断面の側面。
//!
//! 混ぜ方は平行な断面と同じで、断面の点を割合で足す: `S(s, t) = Σ wᵢ(s)·Cᵢ(t)`。ただし Cᵢ は、それぞれの平面の上の、空間の曲線。
//! 同じ s の点は平面に乗らないので、専用の曲面は使えない。B スプラインの面に写す（離れは許容誤差の 1/10 まで）。

use std::f64::consts::TAU;
use std::ops::Range;

use super::level::is_tangled;
use super::{steps, Section, Wall, TANGLED};
use crate::error::Result;
use crate::geom::strand::Strand;
use crate::geom::{fit, nurbs, Across, Curve, Free, Nurbs, Surface};
use crate::math::*;

/// 断面全体の混ぜ方。側面は、断面の続きごとに分けて作れる。
pub struct Fan<'a> {
    sections: &'a [Section],
    across: Across,
    /// 断面の、割合の物差しでの位置
    at: Vec<f64>,
    /// [断面][要素]
    strands: Vec<Vec<Strand>>,
}

impl<'a> Fan<'a> {
    pub fn new(sections: &'a [Section]) -> Fan<'a> {
        let steps = steps(sections);
        let mut at = vec![0.0];
        steps.iter().for_each(|s| at.push(at[at.len() - 1] + s));
        let strands = sections
            .iter()
            .map(|s| s.outline.iter().map(Strand::of).collect());
        Fan {
            sections,
            across: Across::new(&at, &steps),
            at,
            strands: strands.collect(),
        }
    }

    /// 断面ごとの値を、割合で足す。
    fn mixed(&self, share: impl Fn(usize) -> f64, value: impl Fn(usize) -> P3) -> P3 {
        (0..self.sections.len()).fold([0.0; 3], |sum, i| along(sum, value(i), share(i)))
    }

    /// 要素 i の (s, t) での [位置, s の微分, t の微分, 両方の微分]。微分は、`inside` の側から見る。
    fn on(&self, i: usize, [s, t]: P2, inside: P2) -> [P3; 4] {
        let (here, near) = (self.across.at(s), self.across.at(inside[0]));
        let point = |t: f64| move |k: usize| self.sections[k].frame.point(self.strands[k][i].at(t)[0], 0.0);
        let slope = |k: usize| {
            let ([x, y], f) = (self.strands[k][i].at(inside[1])[1], &self.sections[k].frame);
            add(scale(f.x, x), scale(f.y, y))
        };
        [
            self.mixed(|k| here[k].0, point(t)),
            self.mixed(|k| near[k].1, point(t)),
            self.mixed(|k| here[k].0, slope),
            self.mixed(|k| near[k].1, slope),
        ]
    }

    /// `span` の断面の間の、割合の区切り。
    fn stops(&self, span: &Range<usize>) -> Vec<f64> {
        let (from, to) = (self.at[span.start], self.at[span.end]);
        let inner = self.across.levels().iter().copied();
        let inner = inner.filter(|&l| l > from + 1e-9 && l < to - 1e-9);
        [from].into_iter().chain(inner).chain([to]).collect()
    }

    /// 要素ごとの側面。`span` は、続けてつなぐ断面の、最初と最後の番号。
    pub fn walls(&self, span: Range<usize>) -> Result<Vec<Wall>> {
        let stops = self.stops(&span);
        if !self.stays_apart(&stops) {
            return Err(TANGLED);
        }
        (0..self.strands[0].len()).map(|i| self.wall(i, &stops)).collect()
    }

    fn wall(&self, i: usize, stops: &[f64]) -> Result<Wall> {
        let mut ts: Vec<f64> = self.strands.iter().flat_map(|s| s[i].stops()).collect();
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| *a - *b < 1e-9);
        let off = |at: P2, p: P3| distance(self.on(i, at, at)[0], p);
        let grid = fit::grid(stops.to_vec(), ts, |at, inside| self.on(i, at, inside), off)?;
        let surface = match nurbs::flat(&grid) {
            Some(plane) => plane.into(),
            None => Surface::from(Nurbs::new(grid)?),
        };
        let rail = |s: f64| {
            let [p, d, ..] = self.on(i, [s, 0.0], [s, 0.0]);
            (p, d)
        };
        let rail = match self.sections.len() {
            2 => {
                let (a, b) = (rail(0.0).0, rail(stops[1]).0);
                let length = distance(a, b);
                let direction = scale(sub(b, a), 1.0 / length);
                (Curve::Line { origin: a, direction }, (0.0, length))
            }
            _ => (
                Curve::Free(Box::new(Free::new(fit::trace(stops, rail)?))),
                (0.0, TAU),
            ),
        };
        // 登る向き × 輪の向きは、材料の側を向く
        Ok(Wall {
            surface,
            flipped: true,
            rail,
        })
    }

    /// どの切り口も自分と交わらず、いつも先へ進むか。切り口は、断面の向きを混ぜた平面に写して見る。
    fn stays_apart(&self, stops: &[f64]) -> bool {
        const PARTS: u32 = 12;
        let part = |k: u32| f64::from(k) / f64::from(PARTS);
        let slices = stops
            .windows(2)
            .flat_map(|w| (0..=PARTS).map(|k| w[0] + (w[1] - w[0]) * part(k)));
        slices.into_iter().all(|s| {
            let shares = self.across.at(s);
            let blend =
                |axis: fn(&Frame) -> P3| self.mixed(|k| shares[k].0, |k| axis(&self.sections[k].frame));
            let ahead = unit(blend(|f| f.z));
            let x = blend(|f| f.x);
            let x = unit(along(x, ahead, -dot(x, ahead)));
            let y = cross(ahead, x);
            let all = (0..self.strands[0].len()).flat_map(|i| (0..PARTS).map(move |k| (i, part(k))));
            let seen: Vec<[P3; 4]> = all.map(|(i, t)| self.on(i, [s, t], [s, t])).collect();
            let flat: Vec<P2> = seen.iter().map(|j| [dot(j[0], x), dot(j[0], y)]).collect();
            seen.iter().all(|j| dot(j[1], ahead) > 0.0) && !is_tangled(&flat)
        })
    }
}
