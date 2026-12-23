//! 細い円筒が、太い円筒を突き抜ける所の曲線（鞍の縁のような形）。
//!
//! 細いほうの円筒の軸のまわりの角度 t で表す。角度を決めると細い円筒の縦の線が 1 本決まり、それが太い円筒を通る点は
//! 二次方程式で求まる。だから、近似の無い式のまま持てる。

use super::Cylinder;
use crate::math::*;

/// どの縦の線も太い円筒を 2 回通る組だけを扱う（かすめる組では、線が途中で折り返す）。
#[derive(Clone, Debug, PartialEq)]
pub struct Saddle {
    thin: Cylinder,
    wide: Cylinder,
    /// 2 つの通る点のうち、細い円筒の軸の向きに進んだ側（1）か、手前（−1）か
    side: f64,
}

/// 角度 t の縦の線の上の、太い円筒の軸を基準にした位置。
struct Reach {
    /// 軸に沿った高さと、その t についての微分
    v: f64,
    dv: f64,
}

impl Saddle {
    /// 2 つの円筒の交線。細いほうが、太いほうの中に収まって突き抜けないときは `None`。
    pub fn between(a: &Cylinder, b: &Cylinder) -> Option<[Saddle; 2]> {
        let (thin, wide) = if a.radius < b.radius { (a, b) } else { (b, a) };
        let across = unit(cross(thin.frame.z, wide.frame.z));
        let gap = dot(sub(thin.frame.origin, wide.frame.origin), across).abs();
        // 許容誤差より余裕を持って内側に収まること
        (gap + thin.radius < wide.radius - 10.0 * TOLERANCE).then(|| {
            [-1.0, 1.0].map(|side| Saddle {
                thin: thin.clone(),
                wide: wide.clone(),
                side,
            })
        })
    }

    fn reach(&self, t: f64) -> Reach {
        let (own, axis) = (&self.thin.frame, self.wide.frame.z);
        let (sin, cos) = t.sin_cos();
        let out = add(scale(own.x, cos), scale(own.y, sin));
        let turn = add(scale(own.x, -sin), scale(own.y, cos));
        // 太い円筒の軸に直角な平面で見る。lean は細い軸の進む向き、across はそれに直角な向き
        let across = cross(axis, own.z);
        let sine = norm(across);
        let across = scale(across, 1.0 / sine);
        let lean = cross(across, axis);
        let p = add(
            sub(own.origin, self.wide.frame.origin),
            scale(out, self.thin.radius),
        );
        let dp = scale(turn, self.thin.radius);
        let (off, doff) = (dot(p, across), dot(dp, across));
        let half = (self.wide.radius * self.wide.radius - off * off).max(0.0).sqrt();
        Reach {
            v: (self.side * half - dot(p, lean)) / sine,
            dv: (-self.side * off * doff / half - dot(dp, lean)) / sine,
        }
    }

    pub fn point(&self, t: f64) -> P3 {
        let r = self.thin.radius;
        self.thin.frame.point([r * t.cos(), r * t.sin()], self.reach(t).v)
    }

    pub fn velocity(&self, t: f64) -> P3 {
        let (own, r) = (&self.thin.frame, self.thin.radius);
        let round = add(scale(own.x, -r * t.sin()), scale(own.y, r * t.cos()));
        along(round, own.z, self.reach(t).dv)
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let [x, y, _] = self.thin.frame.local(p);
        y.atan2(x)
    }

    /// 乗っている 2 つの円筒。
    pub fn cylinders(&self) -> [&Cylinder; 2] {
        [&self.thin, &self.wide]
    }

    pub fn describe(&self) -> String {
        format!("saddle {} x {}", tidy(self.thin.radius), tidy(self.wide.radius))
    }
}
