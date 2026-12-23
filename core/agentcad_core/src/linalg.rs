//! ソルバの線形計算。

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    // 4 本に分けて足す（1 本だと、コンパイラが足す順序を変えられず SIMD にならない）
    let (mut s, n) = ([0.0; 4], a.len() / 4 * 4);
    for (x, y) in a[..n].as_chunks::<4>().0.iter().zip(b[..n].as_chunks::<4>().0) {
        for i in 0..4 {
            s[i] += x[i] * y[i];
        }
    }
    let tail: f64 = a[n..].iter().zip(&b[n..]).map(|(x, y)| x * y).sum();
    s[0] + s[1] + s[2] + s[3] + tail
}

pub fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// 対称行列の下三角を、行ごとに「最初の 0 でない列から対角まで」だけ持つ（スカイライン）。
/// コレスキー分解してもこの外は 0 のままなので、つながりの近い順に行を並べれば、大きい系でも速い。
#[derive(Clone)]
pub struct Skyline {
    first: Vec<usize>,
    start: Vec<usize>,
    val: Vec<f64>,
}

impl Skyline {
    /// first: 行ごとの、最初の 0 でない列。
    pub fn new(first: Vec<usize>) -> Self {
        let mut start = Vec::with_capacity(first.len() + 1);
        start.push(0);
        for (i, f) in first.iter().enumerate() {
            start.push(start[i] + i + 1 - f);
        }
        let val = vec![0.0; start[first.len()]];
        Self { first, start, val }
    }

    pub fn clear(&mut self) {
        self.val.fill(0.0);
    }

    /// (i, j) に足す（i ≥ j）。
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        self.val[self.start[i] + j - self.first[i]] += v;
    }

    pub fn trace(&self) -> f64 {
        self.start[1..].iter().map(|e| self.val[e - 1]).sum()
    }

    /// (A + μI) x = b を解いて b を x にする。正定値でなければ false（b の中身は決まらない）。
    pub fn solve_shifted(&self, mu: f64, b: &mut [f64], work: &mut Skyline) -> bool {
        work.val.copy_from_slice(&self.val);
        let n = b.len();
        for i in 0..n {
            let (done, rest) = work.val.split_at_mut(self.start[i]);
            let (fi, row) = (self.first[i], &mut rest[..self.start[i + 1] - self.start[i]]);
            for j in fi..i {
                let (fj, lj) = (self.first[j], &done[self.start[j]..self.start[j + 1]]);
                let k = fi.max(fj);
                let s = dot(&row[k - fi..j - fi], &lj[k - fj..j - fj]);
                row[j - fi] = (row[j - fi] - s) / lj[j - fj];
            }
            let m = i - fi;
            let d = row[m] + mu - dot(&row[..m], &row[..m]);
            if d.is_nan() || d <= 0.0 {
                return false;
            }
            row[m] = d.sqrt();
            b[i] = (b[i] - dot(&row[..m], &b[fi..i])) / row[m];
        }
        for i in (0..n).rev() {
            let (fi, row) = (self.first[i], &work.val[self.start[i]..self.start[i + 1]]);
            b[i] /= row[i - fi];
            let x = b[i];
            for (t, l) in b[fi..i].iter_mut().zip(row) {
                *t -= l * x;
            }
        }
        true
    }
}

/// ベクトルの組のランク（tol より大きい特異値の数。片側ヤコビ法）。
pub fn rank(mut v: Vec<Vec<f64>>, tol: f64) -> usize {
    for _ in 0..30 {
        let mut rotated = false;
        for a in 0..v.len() {
            for b in a + 1..v.len() {
                let (left, right) = v.split_at_mut(b);
                let (x, y) = (&mut left[a], &mut right[0]);
                let (xx, yy, xy) = (dot(x, x), dot(y, y), dot(x, y));
                if xy.abs() <= 1e-14 * (xx * yy).sqrt() || xy == 0.0 {
                    continue;
                }
                rotated = true;
                let z = (yy - xx) / (2.0 * xy);
                let t = z.signum() / (z.abs() + z.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = c * t;
                for (p, q) in x.iter_mut().zip(y.iter_mut()) {
                    (*p, *q) = (c * *p - s * *q, s * *p + c * *q);
                }
            }
        }
        if !rotated {
            break;
        }
    }
    v.iter().filter(|x| norm(x) > tol).count()
}
