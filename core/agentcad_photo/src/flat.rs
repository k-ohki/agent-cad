//! 平面と写真の対応（射影変換）。1 枚の写真を、真正面から見た形に直すのに使う。

use crate::fit::minimize;
use crate::{Error, Result, P2};

/// 3 × 3 の行列。同次座標 (x, y, 1) に掛ける。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat(pub [[f64; 3]; 3]);

/// 平面の点と、写真の点。
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub plane: P2,
    pub photo: P2,
}

fn apart(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Flat {
    /// 移した点。無限の遠くへ行く点と、カメラの後ろの点（基準の点と向きの違う側）は `None`。
    pub fn apply(&self, p: P2) -> Option<P2> {
        let [x, y, w] = self.0.map(|r| r[0] * p[0] + r[1] * p[1] + r[2]);
        (w > 1e-12).then(|| [x / w, y / w])
    }

    pub fn inverse(&self) -> Option<Flat> {
        let m = &self.0;
        let minor = |r: usize, c: usize| {
            let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
        };
        let det: f64 = (0..3).map(|c| m[0][c] * minor(0, c)).sum();
        let size = m.iter().flatten().fold(0.0f64, |a, v| a.max(v.abs()));
        if det.is_nan() || det.abs() <= 1e-15 * size.powi(3) {
            return None;
        }
        let mut inverse = [[0.0; 3]; 3];
        for (r, row) in inverse.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = minor(c, r) / det;
            }
        }
        Some(Flat(inverse))
    }

    /// 平面の点と写真の点の組から。2 組なら、正面から撮った写真（回転・拡大・移動だけ）とみなす。
    /// 4 組以上なら、斜めから撮った写真の形のゆがみも直す。写真は下が +y、平面は上が +v。
    pub fn fit(pairs: &[Pair]) -> Result<Flat> {
        match pairs {
            [a, b] => Flat::front(*a, *b),
            [_, _, _, _, ..] => Flat::oblique(pairs),
            _ => Err(Error::Count),
        }
    }

    fn front(a: Pair, b: Pair) -> Result<Flat> {
        let (du, dv) = (b.plane[0] - a.plane[0], b.plane[1] - a.plane[1]);
        let (dx, dy) = (b.photo[0] - a.photo[0], b.photo[1] - a.photo[1]);
        let size = du * du + dv * dv;
        if size < 1e-18 || dx * dx + dy * dy < 1.0 {
            return Err(Error::Same);
        }
        // 上下が逆なので、鏡に映した相似変換: x = p u + q v + …, y = q u − p v + …
        let (p, q) = ((dx * du - dy * dv) / size, (dx * dv + dy * du) / size);
        let [u, v] = a.plane;
        Ok(Flat([
            [p, q, a.photo[0] - p * u - q * v],
            [q, -p, a.photo[1] - q * u + p * v],
            [0.0, 0.0, 1.0],
        ]))
    }

    fn oblique(pairs: &[Pair]) -> Result<Flat> {
        for i in 0..pairs.len() {
            if (0..i).any(|j| apart(pairs[i].photo, pairs[j].photo) < 1.0) {
                return Err(Error::Same);
            }
        }
        if !spread_out(pairs, |p| p.plane) || !spread_out(pairs, |p| p.photo) {
            return Err(Error::Shape);
        }
        // 平面の座標を ±1 くらいにそろえて解き、最後に戻す
        let n = pairs.len() as f64;
        let mean: P2 = std::array::from_fn(|k| pairs.iter().map(|p| p.plane[k]).sum::<f64>() / n);
        let spread = pairs.iter().map(|p| apart(p.plane, mean)).sum::<f64>() / n;
        let center: P2 = std::array::from_fn(|k| pairs.iter().map(|p| p.photo[k]).sum::<f64>() / n);
        let wide = pairs.iter().map(|p| apart(p.photo, center)).sum::<f64>() / n;
        if spread < 1e-9 {
            return Err(Error::Same);
        }
        let scaled: Vec<(P2, P2)> = pairs
            .iter()
            .map(|p| {
                let s = |a: P2, m: P2, k: f64| [(a[0] - m[0]) / k, (a[1] - m[1]) / k];
                (s(p.plane, mean, spread), s(p.photo, center, wide))
            })
            .collect();
        let matrix = |x: &[f64]| Flat([[x[0], x[1], x[2]], [x[3], x[4], x[5]], [x[6], x[7], 1.0]]);
        // まず分母を払った式で大まかに解いてから、写真の上のずれを小さくする
        let linear = minimize(vec![1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0], 60, |x| {
            let m = matrix(x).0;
            let row = |(p, q): &(P2, P2)| {
                let [a, b, w] = m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2]);
                [a - w * q[0], b - w * q[1]]
            };
            scaled.iter().flat_map(row).collect()
        });
        let fine = minimize(linear.x, 60, |x| {
            let m = matrix(x);
            let row = |(p, q): &(P2, P2)| match m.apply(*p) {
                Some(at) => [at[0] - q[0], at[1] - q[1]],
                None => [f64::NAN; 2],
            };
            scaled.iter().flat_map(row).collect()
        });
        if fine.cost.is_nan() || fine.cost / n >= 0.05 {
            return Err(Error::Shape);
        }
        let m = matrix(&fine.x).0;
        let to_photo = [[wide, 0.0, center[0]], [0.0, wide, center[1]], [0.0, 0.0, 1.0]];
        let from_plane = [
            [1.0 / spread, 0.0, -mean[0] / spread],
            [0.0, 1.0 / spread, -mean[1] / spread],
            [0.0, 0.0, 1.0],
        ];
        let flat = Flat(times(times(to_photo, m), from_plane));
        match flat.inverse() {
            Some(_) => Ok(flat),
            None => Err(Error::Shape),
        }
    }
}

/// どの 3 点も一直線に並ばない 4 点があるか（無ければ、対応は決まらない）。
fn spread_out(pairs: &[Pair], of: impl Fn(&Pair) -> P2) -> bool {
    let p: Vec<P2> = pairs.iter().take(24).map(of).collect();
    let size = p.iter().map(|q| apart(*q, p[0])).fold(0.0, f64::max);
    let wide = |a: usize, b: usize, c: usize| {
        let ([ax, ay], [bx, by], [cx, cy]) = (p[a], p[b], p[c]);
        ((bx - ax) * (cy - ay) - (by - ay) * (cx - ax)).abs() > 1e-3 * size * size
    };
    let n = p.len();
    (0..n).any(|a| {
        (a + 1..n).any(|b| {
            (b + 1..n)
                .filter(|&c| wide(a, b, c))
                .any(|c| (c + 1..n).any(|d| wide(a, b, d) && wide(a, c, d) && wide(b, c, d)))
        })
    })
}

pub(crate) fn times(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}
