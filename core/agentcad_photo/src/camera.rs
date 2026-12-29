//! 写真を撮ったカメラ（ゆがみの無いピンホール）。モデルの座標 → 写真の画素（左上が原点、右が +x、下が +y）。

use crate::flat::{times, Flat};
use crate::{P2, P3};

pub(crate) type M3 = [[f64; 3]; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// モデルからカメラへの回転（カメラは x が右、y が下、z が奥）。
    pub turn: [[f64; 3]; 3],
    pub shift: P3,
    /// 焦点距離（画素）。
    pub focal: f64,
    /// 光軸の通る画素（写真の中央）。
    pub center: P2,
}

pub(crate) fn add(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] + b[k])
}

pub(crate) fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

pub(crate) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn apply(m: &M3, p: P3) -> P3 {
    m.map(|r| dot(r, p))
}

pub(crate) fn transposed(m: &M3) -> M3 {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}

/// 回転ベクトル（向き = 軸、長さ = 角度）→ 行列。
pub(crate) fn rotation(w: P3) -> M3 {
    let angle = norm(w);
    let (s, c) = match angle < 1e-9 {
        true => (1.0, 0.5),
        false => (angle.sin() / angle, (1.0 - angle.cos()) / (angle * angle)),
    };
    let k: M3 = [[0.0, -w[2], w[1]], [w[2], 0.0, -w[0]], [-w[1], w[0], 0.0]];
    let kk = times(k, k);
    std::array::from_fn(|i| std::array::from_fn(|j| f64::from(i == j) + s * k[i][j] + c * kk[i][j]))
}

/// 行列 → 回転ベクトル。
pub(crate) fn rotation_vector(m: &M3) -> P3 {
    // 四元数を通す（180° の近くでも決まる）
    let trace = m[0][0] + m[1][1] + m[2][2];
    let from = |i: usize| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let size = (1.0 + m[i][i] - m[j][j] - m[k][k]).max(0.0).sqrt() * 2.0;
        let mut v = [0.0; 3];
        v[i] = size / 4.0;
        v[j] = (m[i][j] + m[j][i]) / size;
        v[k] = (m[i][k] + m[k][i]) / size;
        ((m[k][j] - m[j][k]) / size, v)
    };
    let (w, v) = if trace > 0.0 {
        let size = (1.0 + trace).sqrt() * 2.0;
        let axis = [m[2][1] - m[1][2], m[0][2] - m[2][0], m[1][0] - m[0][1]];
        (size / 4.0, axis.map(|a| a / size))
    } else {
        let largest = (0..3).max_by(|&a, &b| m[a][a].total_cmp(&m[b][b]));
        from(largest.unwrap_or(0))
    };
    let length = norm(v);
    if length < 1e-12 {
        return [0.0; 3];
    }
    v.map(|a| a / length * 2.0 * length.atan2(w))
}

impl Camera {
    /// カメラから見た点（z が奥行き）。
    pub(crate) fn seen(&self, p: P3) -> P3 {
        add(apply(&self.turn, p), self.shift)
    }

    /// 写真の上の点。カメラの後ろなら `None`。
    pub fn project(&self, p: P3) -> Option<P2> {
        let [x, y, z] = self.seen(p);
        (z > 1e-9).then(|| {
            [
                self.focal * x / z + self.center[0],
                self.focal * y / z + self.center[1],
            ]
        })
    }

    /// カメラの位置。
    pub fn position(&self) -> P3 {
        apply(&transposed(&self.turn), self.shift.map(|v| -v))
    }

    /// 写真の点を通る光の向き（長さ 1、カメラから奥へ）。
    pub fn ray(&self, p: P2) -> P3 {
        let d = [
            (p[0] - self.center[0]) / self.focal,
            (p[1] - self.center[1]) / self.focal,
            1.0,
        ];
        let d = apply(&transposed(&self.turn), d);
        d.map(|v| v / norm(d))
    }

    /// 点 `origin` を通り、`x`・`y` の向きに広がる平面と写真の対応。
    pub fn flat(&self, origin: P3, x: P3, y: P3) -> Flat {
        let (x, y, o) = (apply(&self.turn, x), apply(&self.turn, y), self.seen(origin));
        let k = [
            [self.focal, 0.0, self.center[0]],
            [0.0, self.focal, self.center[1]],
            [0.0, 0.0, 1.0],
        ];
        Flat(times(k, std::array::from_fn(|r| [x[r], y[r], o[r]])))
    }
}

/// 2 枚以上の写真に写った同じ点の位置と、光どうしのすき間（位置から光までの、いちばん遠い距離）。
/// 光がほとんど平行なら `None`。
pub fn locate(rays: &[(Camera, P2)]) -> Option<(P3, f64)> {
    let lines: Vec<(P3, P3)> = rays.iter().map(|(c, p)| (c.position(), c.ray(*p))).collect();
    let (mut a, mut b) = ([[0.0; 3]; 3], [0.0; 3]);
    for (o, d) in &lines {
        for r in 0..3 {
            for c in 0..3 {
                let v = f64::from(r == c) - d[r] * d[c];
                a[r][c] += v;
                b[r] += v * o[c];
            }
        }
    }
    let widest = lines
        .iter()
        .map(|(_, d)| norm(sub(*d, lines[0].1)))
        .fold(0.0, f64::max);
    if widest < 0.01 {
        return None;
    }
    let p = apply(&Flat(a).inverse()?.0, b);
    let gap = |(o, d): &(P3, P3)| {
        let v = sub(p, *o);
        norm(sub(v, d.map(|k| k * dot(v, *d))))
    };
    Some((p, lines.iter().map(gap).fold(0.0, f64::max)))
}
