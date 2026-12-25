//! 細かく分かれた線の、近くなり得ない所を飛ばす。
//!
//! ロフトや B スプラインの面では、点にいちばん近い所を、縦の線（切り口）の折れ線から見当を付けて探す。勾配付きの柱のように、断面の
//! スプラインが細かく分かれた面では折れ線が 1,000 本近くになり、毎回全部を見ると、それだけで時間のほとんどを使う。そこで、続いた何本かを
//! 束ねて箱で囲んでおき、近い束から順に見る。箱までの距離が、もう見つけた所より遠ければ、その束も、その先も見なくてよい。
//! 平行にずらしたスプライン（[`super::Chain`]）も数百本のベジェになるので、同じように探す。

use std::ops::Range;

use crate::math::*;

/// 束 1 つの、折れ線の数。
const SIZE: usize = 16;

/// `columns` 本の折れ線を束ねた、束ごとの番号の範囲。
pub fn blocks(columns: usize) -> impl Iterator<Item = Range<usize>> {
    (0..columns)
        .step_by(SIZE)
        .map(move |k| k..(k + SIZE).min(columns))
}

/// 折れ線 `lines`（両端の点を含む）を囲む箱。`rows` は、囲む折れ線（同じ番号の点どうしが対応する）。
pub fn around(rows: &[&[P3]], lines: &Range<usize>) -> Bounds {
    let mut out = Bounds::EMPTY;
    for row in rows {
        row[lines.start..=lines.end].iter().for_each(|&p| out.include(p));
    }
    out
}

/// 近い束から順に `look` へ渡す。`away` は、束の線までの距離の下限。`look` は、渡された所までの距離の上限を返す。
///
/// 渡さなかった束に、いちばん近い所は無い。
pub fn sift(away: impl Iterator<Item = f64>, columns: usize, mut look: impl FnMut(Range<usize>) -> f64) {
    let mut order: Vec<(f64, Range<usize>)> = away.zip(blocks(columns)).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut most = f64::INFINITY;
    for (far, lines) in order {
        if far > most + 1e-12 {
            break;
        }
        most = most.min(look(lines));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_line_is_never_skipped() {
        let points: Vec<P3> = (0..=200)
            .map(|k| {
                let (sin, cos) = (f64::from(k) * 0.031).sin_cos();
                [5.0 * cos, 3.0 * sin * cos, 0.0]
            })
            .collect();
        let columns = points.len() - 1;
        let boxes: Vec<Bounds> = blocks(columns).map(|b| around(&[&points], &b)).collect();
        for k in 0..50 {
            let p = [f64::from(k % 7) - 3.0, f64::from(k % 5) - 2.0, 0.0];
            let near = |lines: Range<usize>| {
                lines
                    .map(|k| distance(points[k], p))
                    .fold(f64::INFINITY, f64::min)
            };
            let (mut best, mut seen) = (f64::INFINITY, 0);
            sift(boxes.iter().map(|b| b.away(p)), columns, |lines| {
                seen += lines.len();
                best = best.min(near(lines));
                best
            });
            assert_eq!(best, near(0..columns));
            assert!(seen <= columns);
        }
    }
}
