//! 点から曲面へ下ろした足。(s, t) の式で書かれた曲面（ロフト・B スプライン）が、点までの本当の距離を答えるのに使う。
//!
//! どちらの曲面も、点の高さの切り口の上でいちばん近い所をまず探す。曲面が切り口に直角でなければ、そこは本当の足ではない。
//!
//! ```text
//!      ╲
//!   切り口 ╲←──── p      本当の足は、切り口の点より少し下にある
//!          ╲  ↙
//!         足 ╲
//! ```
//!
//! 切り口の点から始めれば、2 階の微分を使うニュートン法が数回で足に着く。

use super::bspline::Jet;
use crate::math::*;

/// 足の様子。
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    /// 曲面の式の (s, t)
    pub at: P2,
    pub jet: Jet,
    /// 単位法線（S_s × S_t の向き）
    pub normal: P3,
    /// 法線の側へ測った、点までの距離
    pub height: f64,
}

impl Foot {
    fn of(p: P3, at: P2, jet: Jet) -> Foot {
        let normal = normal(&jet);
        Foot {
            at,
            jet,
            normal,
            height: dot(sub(p, jet.at), normal),
        }
    }

    /// 足が (s, t) = `at` の点 `foot` にあるとわかっていて、法線だけを、すぐ脇の `beside` から見るもの。
    pub fn seen(p: P3, at: P2, foot: P3, beside: Jet) -> Foot {
        Foot::of(p, at, Jet { at: foot, ..beside })
    }

    /// p から足を探す。`near` は見当の (s, t)、`jet` は曲面の式。
    ///
    /// 距離を、必ず縮めながら下る。
    pub fn below(p: P3, near: P2, jet: impl Fn(P2) -> Jet) -> Foot {
        /// 足とみなす、横へのずれ（mm）
        const EXACT: f64 = 1e-11;
        const HALVINGS: i32 = 12;
        /// 谷の底では、距離の違いが丸めに埋もれる。残りがこれより短い 1 歩は、比べずに進む
        const NEAR: f64 = 1e-4;
        let mut foot = Foot::of(p, near, jet(near));
        for _ in 0..40 {
            let [ds, dt] = foot.jet.slopes;
            let to = sub(p, foot.jet.at);
            let aside = norm(along(to, foot.normal, -foot.height));
            if aside < EXACT {
                break;
            }
            // 距離の 2 乗の半分の、2 階の微分
            let [ss, tt, st] = foot.jet.bends.map(|b| dot(to, b));
            let flat = [dot(ds, ds), dot(dt, dt), dot(ds, dt)];
            let bent = [flat[0] - ss, flat[1] - tt, flat[2] - st];
            let area = |[a, b, c]: P3| a * b - c * c;
            // 曲がりの中心の近くや向こうでは、曲がり方を見ると行き過ぎるか、遠ざかる
            let is_valley = bent[0] > 0.0 && area(bent) > 1e-3 * area(flat);
            let [a, b, c] = if is_valley { bent } else { flat };
            let (g, h) = (dot(to, ds) / area([a, b, c]), dot(to, dt) / area([a, b, c]));
            let step = [g * b - h * c, a * h - c * g];
            let far = norm(to);
            let found = (0..HALVINGS).find_map(|k| {
                let share = f64::from(-k).exp2();
                let next = [foot.at[0] + share * step[0], foot.at[1] + share * step[1]];
                let moved = Foot::of(p, next, jet(next));
                let is_near = is_valley && aside < NEAR * foot.height.abs().min(1.0);
                (is_near || distance(p, moved.jet.at) < far).then_some(moved)
            });
            // 丸めの細かさまで下りた
            let Some(lower) = found else { break };
            foot = lower;
        }
        foot
    }

    /// 点が速さ `d` で動くときの、法線の変わり方。
    pub fn swinging(&self, d: P3) -> P3 {
        let turns = turning(&self.jet);
        // 点を通って、曲面と平行に離れた面の上での、s と t の進み
        let [u, v] = [0, 1].map(|k| along(self.jet.slopes[k], turns[k], self.height));
        let across = cross(u, v);
        let area = dot(across, self.normal);
        let (ds, dt) = (
            dot(cross(d, v), self.normal) / area,
            dot(cross(u, d), self.normal) / area,
        );
        add(scale(turns[0], ds), scale(turns[1], dt))
    }
}

fn normal(jet: &Jet) -> P3 {
    let n = cross(jet.slopes[0], jet.slopes[1]);
    scale(n, 1.0 / norm(n).max(1e-300))
}

/// s と t が 1 増えたときの、単位法線の変わり方。
pub fn turning(jet: &Jet) -> [P3; 2] {
    let ([ds, dt], [ss, tt, st]) = (jet.slopes, jet.bends);
    let n = cross(ds, dt);
    let size = norm(n).max(1e-300);
    let n = scale(n, 1.0 / size);
    // 長さをそろえた法線の変わり方は、法線に直角な分だけ
    let kept = |d: P3| scale(along(d, n, -dot(d, n)), 1.0 / size);
    [
        kept(add(cross(ss, dt), cross(ds, st))),
        kept(add(cross(st, dt), cross(ds, tt))),
    ]
}
