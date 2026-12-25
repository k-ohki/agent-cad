//! 平面のなめらかな曲線: 3 次ベジェを端でつないだ列（スプライン・楕円・文字の輪郭）。
//!
//! 列は制御点 3n+1 個で表す（i 本目の曲線は `points[3i..=3i+3]`）。パラメータ t は、列全体の始点 0 → 終点 1 で、
//! どの曲線も同じ幅を持つ。

use std::f64::consts::TAU;

pub type P2 = [f64; 2];

fn distance(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// 曲線の本数。
pub fn count(points: &[P2]) -> usize {
    points.len().saturating_sub(1) / 3
}

/// t の位置の、曲線の番号と、その曲線の中の位置。
fn piece(points: &[P2], t: f64) -> (usize, f64) {
    let n = count(points);
    let at = t.clamp(0.0, 1.0) * n as f64;
    let i = (at as usize).min(n.saturating_sub(1));
    (i, at - i as f64)
}

pub fn point_at(points: &[P2], t: f64) -> P2 {
    let (i, s) = piece(points, t);
    let r = 1.0 - s;
    let w = [r * r * r, 3.0 * r * r * s, 3.0 * r * s * s, s * s * s];
    std::array::from_fn(|k| (0..4).map(|j| w[j] * points[3 * i + j][k]).sum())
}

/// t での微分（t の全体の幅が 1）。
fn slope(points: &[P2], t: f64) -> P2 {
    let (i, s) = piece(points, t);
    let r = 1.0 - s;
    let w = [r * r, 2.0 * r * s, s * s];
    let n = 3.0 * count(points) as f64;
    std::array::from_fn(|k| {
        let each = |j: usize| w[j] * (points[3 * i + j + 1][k] - points[3 * i + j][k]);
        n * (0..3).map(each).sum::<f64>()
    })
}

/// 進行方向の単位ベクトル。
pub fn tangent_at(points: &[P2], t: f64) -> P2 {
    let unit = |[x, y]: P2| {
        let size = x.hypot(y);
        (size > 1e-12).then_some([x / size, y / size])
    };
    // 制御点が重なって微分が 0 の所は、すぐ内側の向き
    let inside = t + if t < 0.5 { 1e-4 } else { -1e-4 };
    unit(slope(points, t))
        .or_else(|| unit(slope(points, inside)))
        .unwrap_or([1.0, 0.0])
}

/// `p` にいちばん近い位置 t。
pub fn closest(points: &[P2], p: P2) -> f64 {
    const STEPS: usize = 12;
    let n = count(points) * STEPS;
    let away = |t: f64| distance(p, point_at(points, t));
    let mut best = (f64::INFINITY, 0.0);
    // 制御点を囲む箱が、今の最短より遠い曲線は調べない
    for i in 0..count(points) {
        let near = |k: usize| {
            let range = points[3 * i..=3 * i + 3].iter().map(|q| q[k]);
            let (lo, hi) = range.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            });
            (lo - p[k]).max(p[k] - hi).max(0.0)
        };
        if near(0).hypot(near(1)) > best.0 {
            continue;
        }
        for j in 0..=STEPS {
            let t = (i * STEPS + j) as f64 / n as f64;
            let d = away(t);
            if d < best.0 {
                best = (d, t);
            }
        }
    }
    // 閉じた曲線は、始点をまたいで進める
    let round = distance(points[0], points[points.len() - 1]) < 1e-12;
    let within = |t: f64| {
        if round {
            t.rem_euclid(1.0)
        } else {
            t.clamp(0.0, 1.0)
        }
    };
    let (mut d, mut t) = best;
    for _ in 0..12 {
        let (at, v) = (point_at(points, t), slope(points, t));
        let size = v[0] * v[0] + v[1] * v[1];
        if size < 1e-24 {
            break;
        }
        let step = ((p[0] - at[0]) * v[0] + (p[1] - at[1]) * v[1]) / size;
        // 曲がりの強い所では行き過ぎるので、近づくまで半分にする
        let tries = (0..6).map(|k| within(t + step / f64::from(1 << k)));
        let Some(next) = tries.into_iter().find(|&u| away(u) < d) else {
            break;
        };
        (d, t) = (away(next), next);
    }
    t
}

/// 折れ線の点（両端を含む）。曲線 1 本を `steps` 等分する。
pub fn sample(points: &[P2], steps: usize) -> Vec<P2> {
    let n = count(points) * steps.max(1);
    (0..=n).map(|i| point_at(points, i as f64 / n as f64)).collect()
}

/// 弦と曲線の離れが `sag` 以下になる、曲線 1 本あたりの分け方。
pub fn steps_for(points: &[P2], sag: f64) -> usize {
    let bend = |w: &[P2]| (w[0][0] - 2.0 * w[1][0] + w[2][0]).hypot(w[0][1] - 2.0 * w[1][1] + w[2][1]);
    let most = (0..count(points))
        .flat_map(|i| points[3 * i..=3 * i + 3].windows(3).map(bend))
        .fold(0.0, f64::max);
    ((0.75 * most / sag).sqrt().ceil() as usize).max(1)
}

pub fn length(points: &[P2]) -> f64 {
    // 5 点のガウス・ルジャンドル
    const NODES: [(f64, f64); 5] = [
        (0.0, 0.568_888_888_888_888_9),
        (0.538_469_310_105_683, 0.478_628_670_499_366_5),
        (-0.538_469_310_105_683, 0.478_628_670_499_366_5),
        (0.906_179_845_938_664, 0.236_926_885_056_189_1),
        (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    ];
    let cells = 4 * count(points);
    let half = 0.5 / cells as f64;
    let speed = |t: f64| {
        let [x, y] = slope(points, t);
        x.hypot(y)
    };
    (0..cells)
        .flat_map(|i| NODES.map(|(x, w)| w * half * speed((2 * i + 1) as f64 * half + x * half)))
        .sum()
}

/// 点を順に通るなめらかな曲線（曲率まで連続。点の間隔に応じた速さで進む）。`closed` なら最後の点から最初の点へも
/// なめらかにつなぐ。閉じていないときの両端は曲率 0（自然スプライン）。
pub fn through(knots: &[P2], closed: bool) -> Vec<P2> {
    let n = knots.len();
    let spans = if closed { n } else { n.saturating_sub(1) };
    if spans == 0 {
        return knots.to_vec();
    }
    let next = |i: usize| knots[(i + 1) % n];
    let total: f64 = (0..spans).map(|i| distance(knots[i], next(i))).sum();
    let width: Vec<f64> = (0..spans)
        .map(|i| distance(knots[i], next(i)).max(1e-9 * total).max(1e-12))
        .collect();
    // 各点での微分。対角が勝つ連立なので、代入の繰り返しで 1 回ごとに誤差が半分以下になる
    let mut slope = vec![[0.0f64; 2]; n];
    for _ in 0..200 {
        let mut moved = 0.0f64;
        for i in 0..n {
            let before = (closed || i > 0).then(|| (i + spans - 1) % spans);
            let after = (closed || i + 1 < n).then_some(i);
            let (mut sum, mut weight) = ([0.0; 2], 0.0);
            for (span, other) in [(before, (i + n - 1) % n), (after, (i + 1) % n)] {
                let Some(span) = span else { continue };
                let h = width[span];
                weight += 2.0 / h;
                for k in 0..2 {
                    let rise = next(span)[k] - knots[span][k];
                    sum[k] += 3.0 * rise / (h * h) - slope[other][k] / h;
                }
            }
            let new = sum.map(|v| v / weight);
            moved = moved.max(distance(new, slope[i]));
            slope[i] = new;
        }
        if moved < 1e-15 {
            break;
        }
    }
    let mut out = vec![knots[0]];
    for i in 0..spans {
        let (a, b, h) = (knots[i], next(i), width[i] / 3.0);
        let (u, v) = (slope[i], slope[(i + 1) % n]);
        out.push([a[0] + h * u[0], a[1] + h * u[1]]);
        out.push([b[0] - h * v[0], b[1] - h * v[1]]);
        out.push(b);
    }
    out
}

/// 楕円（中心と、2 つの軸の端までのベクトル）。16 本に分ける（誤差は半径の約 6e-8 倍）。
pub fn ellipse(center: P2, major: P2, minor: P2) -> Vec<P2> {
    const N: usize = 16;
    let d = TAU / N as f64;
    let handle = 4.0 / 3.0 * (d / 4.0).tan();
    let at = |[u, v]: P2| -> P2 { std::array::from_fn(|k| center[k] + u * major[k] + v * minor[k]) };
    let around = |i: usize| match i % N {
        0 => (0.0, 1.0),
        i => (i as f64 * d).sin_cos(),
    };
    let mut out = vec![at([1.0, 0.0])];
    for i in 0..N {
        let ((s0, c0), (s1, c1)) = (around(i), around(i + 1));
        out.push(at([c0 - handle * s0, s0 + handle * c0]));
        out.push(at([c1 + handle * s1, s1 - handle * c1]));
        out.push(at([c1, s1]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spline_passes_its_points_smoothly() {
        let knots = [[0.0, 0.0], [10.0, 5.0], [15.0, 0.0], [30.0, 8.0]];
        for closed in [false, true] {
            let c = through(&knots, closed);
            assert_eq!(count(&c), if closed { 4 } else { 3 });
            for (i, &k) in knots.iter().enumerate() {
                assert_eq!(c[3 * i], k);
            }
            // 継ぎ目で向きが同じ
            let ends: &[usize] = if closed { &[1, 2, 3] } else { &[1, 2] };
            for &i in ends {
                let t = i as f64 / count(&c) as f64;
                assert!(distance(tangent_at(&c, t - 1e-7), tangent_at(&c, t)) < 1e-5);
            }
            if closed {
                assert!(distance(tangent_at(&c, 0.0), tangent_at(&c, 1.0)) < 1e-9);
            }
        }
        // 一直線の点なら直線
        let line = through(&[[0.0, 0.0], [1.0, 1.0], [5.0, 5.0]], false);
        assert!(line.iter().all(|p| (p[0] - p[1]).abs() < 1e-12));
    }

    #[test]
    fn an_ellipse_is_close_to_the_exact_one() {
        let c = ellipse([1.0, 2.0], [20.0, 0.0], [0.0, 10.0]);
        for p in sample(&c, 20) {
            let r = ((p[0] - 1.0) / 20.0).hypot((p[1] - 2.0) / 10.0);
            assert!((r - 1.0).abs() < 1e-7, "{r}");
        }
        let circle = ellipse([0.0, 0.0], [3.0, 0.0], [0.0, 3.0]);
        assert!((length(&circle) - TAU * 3.0).abs() < 1e-6);
    }

    #[test]
    fn closest_is_the_inverse_of_point_at() {
        let c = through(&[[0.0, 0.0], [10.0, 9.0], [15.0, -4.0], [30.0, 8.0]], false);
        for i in 0..=40 {
            let t = f64::from(i) / 40.0;
            let p = point_at(&c, t);
            assert!(distance(point_at(&c, closest(&c, p)), p) < 1e-9);
            let [x, y] = tangent_at(&c, t);
            let off = [p[0] - 0.2 * y, p[1] + 0.2 * x];
            assert!((distance(point_at(&c, closest(&c, off)), off) - 0.2).abs() < 1e-6);
        }
    }

    #[test]
    fn steps_keep_the_chords_close() {
        let c = ellipse([0.0, 0.0], [50.0, 0.0], [0.0, 20.0]);
        let steps = steps_for(&c, 1e-3);
        for w in sample(&c, steps).windows(2) {
            let middle = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            let away = distance(point_at(&c, closest(&c, middle)), middle);
            assert!(away <= 1e-3, "{away} {steps}");
        }
    }
}
