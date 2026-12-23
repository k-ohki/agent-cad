//! 四元数 (w, x, y, z) による回転。部品の姿勢に使う。

use crate::geom::{add, along, cross, dot, scale, unit, Mat3, P3};

pub type Quat = [f64; 4];

pub const IDENTITY: Quat = [1.0, 0.0, 0.0, 0.0];

pub fn normalized(q: Quat) -> Quat {
    let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / length)
}

pub fn rotate(q: Quat, v: P3) -> P3 {
    let [w, x, y, z] = normalized(q);
    let axis = [x, y, z];
    let t = cross(axis, v);
    along(v, add(scale(t, w), cross(axis, t)), 2.0)
}

/// 逆の回転（長さ 1 のとき）。
pub fn inverse([w, x, y, z]: Quat) -> Quat {
    [w, -x, -y, -z]
}

/// b の後に a で回す。
pub fn product([aw, ax, ay, az]: Quat, [bw, bx, by, bz]: Quat) -> Quat {
    let (a, b) = ([ax, ay, az], [bx, by, bz]);
    let [x, y, z] = add(along(scale(b, aw), a, bw), cross(a, b));
    [aw * bw - dot(a, b), x, y, z]
}

pub fn about(axis: P3, degrees: f64) -> Quat {
    let (sin, cos) = (degrees.to_radians() / 2.0).sin_cos();
    let [x, y, z] = scale(unit(axis), sin);
    [cos, x, y, z]
}

/// 回転行列（行ごと）から。
pub fn from_matrix(m: &Mat3) -> Quat {
    let trace = m[0][0] + m[1][1] + m[2][2];
    let largest = (0..3).max_by(|&a, &b| m[a][a].total_cmp(&m[b][b])).unwrap_or(0);
    // 打ち消し合いの小さい式を選ぶ
    normalized(if trace >= m[largest][largest] {
        [
            1.0 + trace,
            m[2][1] - m[1][2],
            m[0][2] - m[2][0],
            m[1][0] - m[0][1],
        ]
    } else {
        let (i, j, k) = (largest, (largest + 1) % 3, (largest + 2) % 3);
        let mut q = [0.0; 4];
        q[0] = m[k][j] - m[j][k];
        q[1 + i] = 1.0 - trace + 2.0 * m[i][i];
        q[1 + j] = m[j][i] + m[i][j];
        q[1 + k] = m[k][i] + m[i][k];
        q
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::distance;

    #[test]
    fn a_rotation_survives_the_matrix_form() {
        for (axis, degrees) in [
            ([1.0, 2.0, -0.5], 40.0),
            ([1.0, 0.0, 0.1], 175.0),
            ([0.0, 1.0, 0.2], 180.0),
            ([0.1, 0.0, -1.0], 170.0),
        ] {
            let q = about(axis, degrees);
            let columns = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| rotate(q, e));
            let rows: Mat3 = std::array::from_fn(|i| std::array::from_fn(|j| columns[j][i]));
            let v = [0.3, -2.0, 1.0];
            assert!(distance(rotate(from_matrix(&rows), v), rotate(q, v)) < 1e-12);
        }
    }

    #[test]
    fn the_second_rotation_comes_first() {
        let (a, b) = (about([0.0, 0.0, 1.0], 90.0), about([1.0, 0.0, 0.0], 90.0));
        let v = [0.0, 1.0, 0.0];
        assert!(distance(rotate(product(a, b), v), rotate(a, rotate(b, v))) < 1e-12);
    }
}
