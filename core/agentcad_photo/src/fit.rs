//! 小さな最小二乗（レーベンバーグ・マーカート法）。微分は差分で求める。

/// 当てはめた結果。
pub struct Fit {
    pub x: Vec<f64>,
    /// 残差の 2 乗の和。
    pub cost: f64,
}

/// 残差の並び → 2 乗の和（数でないものは、当てはまらないとみなす）。
fn cost(r: &[f64]) -> f64 {
    let sum: f64 = r.iter().map(|v| v * v).sum();
    if sum.is_finite() {
        sum
    } else {
        f64::INFINITY
    }
}

/// 列ごとの微分（`columns[変数][残差]`）。
fn slopes(x: &[f64], r: &[f64], residuals: &impl Fn(&[f64]) -> Vec<f64>) -> Vec<Vec<f64>> {
    let mut at = x.to_vec();
    let column = |i: usize| {
        let step = 1e-7 * x[i].abs().max(1e-2);
        at[i] = x[i] + step;
        let moved = residuals(&at);
        at[i] = x[i];
        moved.iter().zip(r).map(|(a, b)| (a - b) / step).collect()
    };
    (0..x.len()).map(column).collect()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// 対称な正定値の行列を、下三角の積に分ける。正定値でなければ `None`。
fn cholesky(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let rest = a[i][j] - dot(&l[i][..j], &l[j][..j]);
            l[i][j] = match i == j {
                true if rest > 0.0 && rest.is_finite() => rest.sqrt(),
                true => return None,
                false => rest / l[j][j],
            };
        }
    }
    Some(l)
}

fn solve_with(l: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = l.len();
    let mut x = b.to_vec();
    for i in 0..n {
        x[i] = (x[i] - dot(&l[i][..i], &x[..i])) / l[i][i];
    }
    for i in (0..n).rev() {
        let rest: f64 = (i + 1..n).map(|k| l[k][i] * x[k]).sum();
        x[i] = (x[i] - rest) / l[i][i];
    }
    x
}

fn normal_matrix(j: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = j.len();
    let mut a = vec![vec![0.0; n]; n];
    for i in 0..n {
        for k in 0..=i {
            a[i][k] = dot(&j[i], &j[k]);
            a[k][i] = a[i][k];
        }
    }
    a
}

/// `start` から、残差の 2 乗の和を小さくする。
pub fn minimize(start: Vec<f64>, rounds: usize, residuals: impl Fn(&[f64]) -> Vec<f64>) -> Fit {
    let mut x = start;
    let mut r = residuals(&x);
    let mut now = cost(&r);
    let mut damping = 1e-3;
    for _ in 0..rounds {
        if !now.is_finite() {
            break;
        }
        let j = slopes(&x, &r, &residuals);
        let a = normal_matrix(&j);
        let g: Vec<f64> = j.iter().map(|c| -dot(c, &r)).collect();
        let largest = (0..x.len()).map(|i| a[i][i]).fold(0.0, f64::max);
        let before = now;
        while damping < 1e12 {
            let mut damped = a.clone();
            for (i, row) in damped.iter_mut().enumerate() {
                row[i] += damping * row[i].max(1e-12 * largest) + f64::MIN_POSITIVE;
            }
            let step = cholesky(&damped).map(|l| solve_with(&l, &g));
            if let Some(step) = step {
                let to: Vec<f64> = x.iter().zip(&step).map(|(x, s)| x + s).collect();
                let tried = residuals(&to);
                let next = cost(&tried);
                if next < now {
                    (x, r, now) = (to, tried, next);
                    damping = (damping * 0.2).max(1e-12);
                    break;
                }
            }
            damping *= 5.0;
        }
        if before - now <= 1e-10 * before {
            break;
        }
    }
    Fit { x, cost: now }
}

/// 残差の散らばりを `sigma` としたときの、変数ごとの標準偏差。決まらない変数があれば `None`。
pub fn deviations(x: &[f64], sigma: f64, residuals: impl Fn(&[f64]) -> Vec<f64>) -> Option<Vec<f64>> {
    let r = residuals(x);
    let mut j = slopes(x, &r, &residuals);
    // 変数の大きさをそろえてから分ける（mm とラジアンが混ざるため）
    let sizes: Vec<f64> = j.iter().map(|c| dot(c, c).sqrt()).collect();
    if sizes.contains(&0.0) {
        return None;
    }
    for (column, size) in j.iter_mut().zip(&sizes) {
        column.iter_mut().for_each(|v| *v /= size);
    }
    let l = cholesky(&normal_matrix(&j))?;
    let variance = |i: usize| {
        let mut unit = vec![0.0; x.len()];
        unit[i] = 1.0;
        solve_with(&l, &unit)[i]
    };
    let found: Vec<f64> = (0..x.len())
        .map(|i| sigma * variance(i).sqrt() / sizes[i])
        .collect();
    found.iter().all(|v| v.is_finite()).then_some(found)
}
