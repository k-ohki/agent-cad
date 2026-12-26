//! 空間の点・ベクトル・平面・置き直し。

use serde::{Deserialize, Serialize};

use crate::curves2::P2;

pub type P3 = [f64; 3];

pub fn add(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] + b[k])
}

pub fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

pub fn scale(a: P3, s: f64) -> P3 {
    a.map(|v| v * s)
}

/// a + s b
pub fn along(a: P3, b: P3, s: f64) -> P3 {
    std::array::from_fn(|k| a[k] + s * b[k])
}

pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

pub fn unit(a: P3) -> P3 {
    scale(a, 1.0 / norm(a))
}

pub fn distance(a: P3, b: P3) -> f64 {
    norm(sub(a, b))
}

/// 点の外接箱 (最小, 最大)。点が無ければ (∞, −∞)。
pub fn bounds(points: impl IntoIterator<Item = P3>) -> (P3, P3) {
    let start = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    points.into_iter().fold(start, |(lo, hi), p| {
        (
            std::array::from_fn(|k| lo[k].min(p[k])),
            std::array::from_fn(|k| hi[k].max(p[k])),
        )
    })
}

/// 平面と、その上の座標系。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub origin: P3,
    pub x_dir: P3,
    pub normal: P3,
}

/// 標準の 3 平面（正面・平面・右側面）。
pub const STANDARD_PLANES: [(&str, Plane); 3] = [
    ("Front", plane([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])),
    ("Top", plane([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])),
    ("Right", plane([0.0, 0.0, -1.0], [1.0, 0.0, 0.0])),
];

const fn plane(x_dir: P3, normal: P3) -> Plane {
    Plane {
        origin: [0.0; 3],
        x_dir,
        normal,
    }
}

pub fn standard_plane(name: &str) -> Option<Plane> {
    STANDARD_PLANES.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
}

impl Plane {
    pub fn y_dir(&self) -> P3 {
        cross(self.normal, self.x_dir)
    }

    pub fn to_world(&self, [u, v]: P2) -> P3 {
        along(along(self.origin, self.x_dir, u), self.y_dir(), v)
    }

    /// 点を平面に投影した、平面の座標。
    pub fn to_local(&self, p: P3) -> P2 {
        let d = sub(p, self.origin);
        [dot(d, self.x_dir), dot(d, self.y_dir())]
    }

    /// 平面からの高さ（法線の向きが正）。
    pub fn height(&self, p: P3) -> f64 {
        dot(sub(p, self.origin), self.normal)
    }

    pub fn translated(&self, by: P3) -> Plane {
        Plane {
            origin: add(self.origin, by),
            ..*self
        }
    }

    /// 法線の向きに動かした平面。
    pub fn raised(&self, height: f64) -> Plane {
        self.translated(scale(self.normal, height))
    }

    /// 面の上のスケッチに使う座標系。原点 = 部品の原点を面へ投影した点、x = 世界の X を面へ投影した向き
    /// （X が法線に近ければ Y）。面の形（重心）に依存しないので、寸法を変えてもスケッチがずれない。
    pub fn on_face(point: P3, normal: P3) -> Plane {
        let n = unit(normal);
        let reference = if n[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        Plane {
            origin: scale(n, dot(point, n)),
            x_dir: unit(along(reference, n, -dot(reference, n))),
            normal: n,
        }
    }
}

/// 行ごとの 3×3 行列。
pub type Mat3 = [P3; 3];

pub fn mul(m: &Mat3, v: P3) -> P3 {
    m.map(|row| dot(row, v))
}

/// ツールの形の置き直し: 世界座標の等長変換 p → R p + t。R の行列式が −1 なら鏡映。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    rotation: Mat3,
    shift: P3,
}

const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

impl Placement {
    pub fn translate(shift: P3) -> Placement {
        Placement {
            rotation: IDENTITY,
            shift,
        }
    }

    /// `point` を動かさない置き直し。
    fn about(point: P3, rotation: Mat3) -> Placement {
        Placement {
            rotation,
            shift: sub(point, mul(&rotation, point)),
        }
    }

    pub fn rotate(point: P3, axis: P3, degrees: f64) -> Placement {
        let k = unit(axis);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let turned = |e: P3| {
            let side = cross(k, e);
            along(along(e, side, sin), cross(k, side), 1.0 - cos)
        };
        let columns = IDENTITY.map(turned);
        Placement::about(
            point,
            std::array::from_fn(|i| std::array::from_fn(|j| columns[j][i])),
        )
    }

    pub fn reflect(point: P3, normal: P3) -> Placement {
        let n = unit(normal);
        let rows = std::array::from_fn(|i| along(IDENTITY[i], n, -2.0 * n[i]));
        Placement::about(point, rows)
    }

    pub fn is_mirror(&self) -> bool {
        let [a, b, c] = self.rotation;
        dot(a, cross(b, c)) < 0.0
    }

    pub fn point(&self, p: P3) -> P3 {
        add(self.vector(p), self.shift)
    }

    pub fn vector(&self, v: P3) -> P3 {
        mul(&self.rotation, v)
    }
}

/// 対称行列の固有値（小さい順）と固有ベクトル（ヤコビ法）。
pub fn eigen(mut m: Mat3) -> [(f64, P3); 3] {
    let mut vectors = IDENTITY; // 行 = 固有ベクトル
    for _ in 0..50 {
        let off = m[0][1].abs() + m[0][2].abs() + m[1][2].abs();
        if off <= 1e-300 || off <= 1e-18 * (m[0][0].abs() + m[1][1].abs() + m[2][2].abs()) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q] == 0.0 {
                continue;
            }
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in &mut m {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
            let (a, b) = (m[p], m[q]);
            m[p] = std::array::from_fn(|k| c * a[k] - s * b[k]);
            m[q] = std::array::from_fn(|k| s * a[k] + c * b[k]);
            let (a, b) = (vectors[p], vectors[q]);
            vectors[p] = std::array::from_fn(|k| c * a[k] - s * b[k]);
            vectors[q] = std::array::from_fn(|k| s * a[k] + c * b[k]);
        }
    }
    let mut found: [(f64, P3); 3] = std::array::from_fn(|i| (m[i][i], vectors[i]));
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// 折れ線に沿った長さの真ん中の点。
pub fn polyline_midpoint(points: &[P3]) -> P3 {
    let total: f64 = points.windows(2).map(|w| distance(w[0], w[1])).sum();
    let mut left = total / 2.0;
    for w in points.windows(2) {
        let length = distance(w[0], w[1]);
        if length >= left && length > 0.0 {
            return along(w[0], sub(w[1], w[0]), left / length);
        }
        left -= length;
    }
    points.last().copied().unwrap_or_default()
}

/// エッジの端を指す参照が覚えておく、反対の端の位置。
///
/// エッジが自分の長さより大きく動くと、前の位置に近いほうの端は、もう同じ端ではない。どちら側の端かを、これで決める。
/// 控えなので、違っても CAD データの内容は同じとみなす（以前のファイルを開いただけで「変更あり」にしない）。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OtherEnd<P>(pub Option<P>);

impl<P> OtherEnd<P> {
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

impl<P> PartialEq for OtherEnd<P> {
    fn eq(&self, _: &OtherEnd<P>) -> bool {
        true
    }
}

/// 動いたエッジの両端のうち、前に `known` にあったほうと、その反対の端。
///
/// 前の 2 つの端と同じ向きに並ぶように選ぶ。反対の端を覚えていないか、向きで決まらなければ、`known` に近いほう。
pub fn same_end<const N: usize>(
    [a, b]: [[f64; N]; 2],
    known: [f64; N],
    other: OtherEnd<[f64; N]>,
) -> ([f64; N], [f64; N]) {
    let toward = |p: [f64; N], q: [f64; N]| -> [f64; N] { std::array::from_fn(|k| q[k] - p[k]) };
    let dot = |u: [f64; N], v: [f64; N]| -> f64 { u.iter().zip(v).map(|(u, v)| u * v).sum() };
    let long = |u: [f64; N]| dot(u, u).sqrt();
    let now = toward(a, b);
    let ahead = other.0.map(|o| toward(o, known)).and_then(|before| {
        // 平面に垂直なエッジの投影は 1 点になり、向きが無い
        let is_clear = long(before) > 1e-6 && dot(before, now).abs() > 1e-9 * long(before) * long(now);
        is_clear.then(|| dot(before, now) > 0.0)
    });
    match ahead.unwrap_or_else(|| long(toward(b, known)) < long(toward(a, known))) {
        true => (b, a),
        false => (a, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: P3, b: P3) -> bool {
        distance(a, b) < 1e-12
    }

    #[test]
    fn plane_coordinates_round_trip() {
        for (_, p) in STANDARD_PLANES {
            let p = p.raised(3.0);
            let at = p.to_world([2.0, -5.0]);
            assert_eq!(p.to_local(at), [2.0, -5.0]);
            assert_eq!(p.height(at), 0.0);
        }
    }

    #[test]
    fn placements() {
        let turn = Placement::rotate([1.0, 0.0, 0.0], [0.0, 0.0, 2.0], 90.0);
        assert!(near(turn.point([2.0, 0.0, 5.0]), [1.0, 1.0, 5.0]) && !turn.is_mirror());
        let mirror = Placement::reflect([3.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(near(mirror.point([1.0, 2.0, 3.0]), [5.0, 2.0, 3.0]) && mirror.is_mirror());
    }

    #[test]
    fn eigenvectors_of_a_rotated_diagonal() {
        let turn = Placement::rotate([0.0; 3], [1.0, 2.0, 3.0], 40.0);
        let axes = IDENTITY.map(|e| turn.vector(e));
        let m: Mat3 = std::array::from_fn(|i| {
            std::array::from_fn(|j| (0..3).map(|k| [5.0, 1.0, 3.0][k] * axes[k][i] * axes[k][j]).sum())
        });
        for ((value, v), (want, axis)) in
            eigen(m)
                .into_iter()
                .zip([(1.0, axes[1]), (3.0, axes[2]), (5.0, axes[0])])
        {
            assert!((value - want).abs() < 1e-12 && (dot(v, axis).abs() - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn middle_of_a_bent_line() {
        let bent = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 3.0, 0.0]];
        assert_eq!(polyline_midpoint(&bent), [1.0, 1.0, 0.0]);
    }
}
