//! 平面の上のなめらかな曲線（[`Chain`]）を、空間に置いたもの。スプラインの断面の縁や、その側面を平面で切った線になる。

use std::f64::consts::TAU;

use super::Chain;
use crate::math::*;

/// パラメータは、ほかの曲線とそろえて全体で 0〜2π。
#[derive(Clone, Debug, PartialEq)]
pub struct Spline {
    pub plane: Frame,
    pub chain: Chain,
}

impl Spline {
    /// t が 1 増えたときの x の進み。
    fn pace(&self) -> f64 {
        self.chain.span() / TAU
    }

    pub fn point(&self, t: f64) -> P3 {
        self.plane.point(self.chain.point(t * self.pace()), 0.0)
    }

    pub fn velocity(&self, t: f64) -> P3 {
        let [x, y] = self.chain.velocity(t * self.pace());
        scale(add(scale(self.plane.x, x), scale(self.plane.y, y)), self.pace())
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let [x, y, _] = self.plane.local(p);
        self.angles(vec![self.chain.parameter([x, y])])[0]
    }

    /// x のパラメータ。1 周する曲線では −π〜π。
    pub fn angles(&self, at: Vec<f64>) -> Vec<f64> {
        let turn = |x: f64| match self.chain.is_closed() {
            true => super::wrap(x / self.pace()),
            false => x / self.pace(),
        };
        at.into_iter().map(turn).collect()
    }

    /// 1 本のベジェを 8 つに分けた区切り。もともと細かく分かれた曲線では、分ける数を減らす。
    pub fn stops(&self) -> Vec<f64> {
        let starts = self.chain.starts();
        let parts = (128 / (starts.len() - 1)).clamp(2, 8);
        let part = |w: &[f64]| {
            (0..parts)
                .map(|k| w[0] + (w[1] - w[0]) * k as f64 / parts as f64)
                .collect::<Vec<_>>()
        };
        let mut out: Vec<f64> = starts.windows(2).flat_map(part).collect();
        out.push(self.chain.span());
        out.into_iter().map(|x| x / self.pace()).collect()
    }

    pub fn turns(&self, n: P3) -> Vec<f64> {
        self.angles(self.chain.turns([dot(n, self.plane.x), dot(n, self.plane.y)]))
    }

    /// 点を通り n に直角な平面と交わる所。曲線が丸ごと平面の上なら `None`。
    pub fn on_plane(&self, on: P3, n: P3) -> Option<Vec<f64>> {
        let (flat, level) = (
            [dot(n, self.plane.x), dot(n, self.plane.y)],
            dot(n, sub(on, self.plane.origin)),
        );
        let lean = norm2(flat);
        // 曲線の広がりの中で、平面から離れないか
        let size = self.chain.length();
        let q = self.chain.point(0.0);
        if lean * size < TOLERANCE {
            return ((dot2(flat, q) - level).abs() >= TOLERANCE).then(Vec::new);
        }
        let at = self.chain.on_line(flat.map(|v| v / lean), level / lean);
        Some(self.angles(at))
    }

    /// ほかの平面の曲線と出会う点の候補。
    pub fn meets(&self, other: &Spline) -> Vec<P3> {
        let on = |s: &Spline, by: &Spline| {
            let at = s.on_plane(by.plane.origin, by.plane.z);
            at.map(|at| at.into_iter().map(|t| s.point(t)).collect::<Vec<_>>())
        };
        on(self, other).or_else(|| on(other, self)).unwrap_or_else(|| {
            // 同じ平面の上
            let seen = other.chain.mapped(|p| {
                let [x, y, _] = self.plane.local(other.plane.point(p, 0.0));
                [x, y]
            });
            // 重なって続く所では、端だけが出会う点になる（端は呼ぶ側が調べる）
            let at = self.chain.meets(&seen).unwrap_or_default().into_iter();
            at.map(|(x, _)| self.plane.point(self.chain.point(x), 0.0))
                .collect()
        })
    }

    pub fn describe(&self) -> String {
        format!("spline {}", tidy(self.chain.length()))
    }
}
