//! 直線と曲面の交わりに出てくる、4 次までの方程式。
//!
//! 式の公式は桁落ちしやすい。微分した式の零点（山と谷）で区切れば、間では増えるか減るかのどちらかなので、二分法で必ず求まる。

use crate::math::bisect;

/// 係数は低い次数から（`c[0] + c[1] t + c[2] t² + …`）。
pub fn value(c: &[f64], t: f64) -> f64 {
    c.iter().rev().fold(0.0, |sum, &k| sum * t + k)
}

/// −`reach`〜`reach` の零点。`touches` は、山や谷の t で「接している」とみなすか（そこは 1 つの零点にする）。
pub fn roots(c: &[f64], reach: f64, touches: &dyn Fn(f64) -> bool) -> Vec<f64> {
    let slope: Vec<f64> = (1..c.len()).map(|k| c[k] * k as f64).collect();
    if slope.iter().all(|&k| k == 0.0) {
        return vec![];
    }
    let mut stops = vec![(-reach, false)];
    stops.extend(
        roots(&slope, reach, &|_| false)
            .into_iter()
            .map(|t| (t, touches(t))),
    );
    stops.push((reach, false));
    let mut out: Vec<f64> = Vec::new();
    for w in stops.windows(2) {
        let ((from, touched), (to, touching)) = (w[0], w[1]);
        let (a, b) = (value(c, from), value(c, to));
        if (a > 0.0) != (b > 0.0) {
            let t = bisect(|t| value(c, t), from, to, b > 0.0);
            // 接した所のすぐ隣に出る零点は、丸めで割れた同じもの
            let split = |near: f64| touches((t + near) / 2.0);
            if !(touched && split(from) || touching && split(to)) {
                out.push(t);
            }
        }
        if touching {
            out.push(to);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_root_is_found_once() {
        // (t+2)(t−1)(t−3)(t−3.5)
        let expanded = [-21.0, 23.5, 2.0, -5.5, 1.0];
        let found = roots(&expanded, 100.0, &|_| false);
        assert_eq!(found.len(), 4);
        for (t, expected) in found.iter().zip([-2.0, 1.0, 3.0, 3.5]) {
            assert!((t - expected).abs() < 1e-12);
        }
        // (t−1)²: 接する所は 1 つ
        assert_eq!(
            roots(&[1.0, -2.0, 1.0], 9.0, &|t| (t - 1.0).abs() < 1e-6).len(),
            1
        );
        assert!(roots(&[2.0, -2.0, 1.0], 9.0, &|_| false).is_empty());
    }
}
