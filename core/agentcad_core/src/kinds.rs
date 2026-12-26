//! 拘束の種類ごとの残差。
//!
//! p は局所変数、c は定数。スケッチでは、点は (x, y)、線は (ax, ay, bx, by)、円・円弧は 中心 (cx, cy) + 半径 r。
//! 合致（`mate.` で始まる）では、p (14) = 部品 A の [位置 3, 四元数 wxyz] + 部品 B の同じもの、
//! c (20) = A のローカル幾何 [原点 3, 方向 3, 方向に垂直な u 3, w 3]、B のローカル幾何 [原点 3, 方向 3]、
//! 向き（残差には使わない）、off（距離か cos 角）。
//!
//! 残差の数は「外す自由度の数」と一致させる（ランクの解析で冗長と誤判定しないため）。

use crate::dual::Dual;

/// 残差 r (n_res) とヤコビアン j (n_res × n_params、行優先) を書き込む。
type Eval = fn(x: &[f64], c: &[f64], r: &mut [f64], j: &mut [f64]);

pub struct KindDef {
    pub name: &'static str,
    pub n_params: usize,
    pub n_res: usize,
    pub n_consts: usize,
    pub eval: Eval,
}

fn run<const N: usize, const R: usize>(
    f: impl Fn(&[Dual<N>; N], &[f64]) -> [Dual<N>; R],
    x: &[f64],
    c: &[f64],
    r: &mut [f64],
    j: &mut [f64],
) {
    let p = std::array::from_fn(|i| Dual::variable(x[i], i));
    for (k, e) in f(&p, c).iter().enumerate() {
        r[k] = if e.v.is_nan() { 0.0 } else { e.v.clamp(-1e30, 1e30) };
        for (out, g) in j[k * N..(k + 1) * N].iter_mut().zip(e.g) {
            *out = if g.is_finite() { g } else { 0.0 };
        }
    }
}

/// 名前、変数の数、残差の数、定数の数、残差の式。
macro_rules! kind {
    ($name:literal, $n:literal, $r:literal, $c:literal, $f:expr) => {
        KindDef {
            name: $name,
            n_params: $n,
            n_res: $r,
            n_consts: $c,
            eval: |x, c, r, j| run::<$n, $r>($f, x, c, r, j),
        }
    };
}

pub fn find(name: &str) -> Option<&'static KindDef> {
    KINDS.iter().find(|k| k.name == name)
}

pub static KINDS: &[KindDef] = &[
    // ---- スケッチの幾何拘束
    kind!("coincident", 4, 2, 0, |p, _| [p[0] - p[2], p[1] - p[3]]),
    kind!("horizontal", 4, 1, 0, |p, _| [p[1] - p[3]]),
    kind!("vertical", 4, 1, 0, |p, _| [p[0] - p[2]]),
    kind!("parallel", 8, 1, 0, |p, _| [sin_between(
        direction(p, 0),
        direction(p, 4)
    )]),
    kind!("perpendicular", 8, 1, 0, |p, _| [cos_between(
        direction(p, 0),
        direction(p, 4)
    )]),
    // 線 1 から線 2 への符号付き角度 = c0 [rad]。(角度 − 目標) を直接出すので枝を間違えにくい
    kind!("angle", 8, 1, 1, |p, c| {
        let ((ux, uy), (wx, wy)) = (direction(p, 0), direction(p, 4));
        let (cross, dot) = (ux * wy - uy * wx, ux * wx + uy * wy);
        let (sn, cs) = c[0].sin_cos();
        [(cross * cs - dot * sn).atan2(dot * cs + cross * sn)]
    }),
    kind!("equal_len", 8, 1, 0, |p, _| [
        length(direction(p, 0)) - length(direction(p, 4))
    ]),
    kind!("equal_param", 2, 1, 0, |p, _| [p[0] - p[1]]),
    kind!("point_on_line", 6, 1, 0, |p, _| [signed_distance(
        p[0], p[1], p, 2
    )]),
    kind!("point_on_circle", 5, 1, 0, |p, _| {
        let to_center = (p[0] - p[2], p[1] - p[3]);
        [length(to_center) - p[4]]
    }),
    kind!("midpoint", 6, 2, 0, |p, _| [
        p[0] - (p[2] + p[4]) * 0.5,
        p[1] - (p[3] + p[5]) * 0.5
    ]),
    // 線, 中心, r / c0 = 中心が線のどちら側か
    kind!("tangent", 7, 1, 1, |p, c| {
        let d = signed_distance(p[4], p[5], p, 0);
        [d * c[0] - p[6]]
    }),
    // 線, 中心, 接点: 半径方向 ⟂ 線
    kind!("tangent_at", 8, 1, 0, |p, _| [cos_between(
        direction(p, 0),
        (p[6] - p[4], p[7] - p[5])
    )]),
    // 中心 1, 中心 2, r1, r2: 中心間距離 = c0·r1 + c1·r2
    kind!("tangent_cc", 6, 1, 2, |p, c| [
        (p[2] - p[0]).hypot(p[3] - p[1]) - (p[4] * c[0] + p[5] * c[1])
    ]),
    // 中心 1, 中心 2, 接点: 2 つの中心と接点が一直線
    kind!("tangent_cc_at", 6, 1, 0, |p, _| [sin_between(
        (p[4] - p[0], p[5] - p[1]),
        (p[4] - p[2], p[5] - p[3])
    )]),
    // 点 P, 点 Q, 線: 中点が線上、かつ PQ ⟂ 線
    kind!("symmetric", 8, 2, 0, |p, _| {
        let (dx, dy) = direction(p, 4);
        let len = dx.hypot(dy);
        let (mx, my) = ((p[0] + p[2]) * 0.5, (p[1] + p[3]) * 0.5);
        [
            (dx * (my - p[5]) - dy * (mx - p[4])) / len,
            ((p[2] - p[0]) * dx + (p[3] - p[1]) * dy) / len,
        ]
    }),
    // 3 点 a, b, c が一直線（a から見た b と c の向きが同じか逆）
    kind!("collinear3", 6, 1, 0, |p, _| [sin_between(
        (p[2] - p[0], p[3] - p[1]),
        (p[4] - p[0], p[5] - p[1])
    )]),
    // ---- 定数で与えた位置・形
    kind!("fix", 2, 2, 2, |p, c| [p[0] - c[0], p[1] - c[1]]),
    // 点が、直線 (x1, y1, x2, y2) の上にある
    kind!("on_fixed_line", 2, 1, 4, |p, c| {
        let (dx, dy) = (c[2] - c[0], c[3] - c[1]);
        [((p[0] - c[0]) * dy - (p[1] - c[1]) * dx) / dx.hypot(dy)]
    }),
    // 投影（エンティティ変換）: 要素を投影元のエッジの形に固定する
    kind!("fix_line", 4, 4, 4, |p, c| std::array::from_fn(|i| p[i] - c[i])),
    kind!("fix_circle", 3, 3, 3, |p, c| std::array::from_fn(|i| p[i] - c[i])),
    // 中心・始点を固定し、終点は中心から目標の方向にあること（半径は、始点が円上にある暗黙の拘束で決まる）
    kind!("fix_arc", 6, 5, 6, |p, c| {
        let (ex, ey, tx, ty) = (p[4] - p[0], p[5] - p[1], c[4] - c[0], c[5] - c[1]);
        [
            p[0] - c[0],
            p[1] - c[1],
            p[2] - c[2],
            p[3] - c[3],
            (ex * ty - ey * tx) / (ex.hypot(ey) * tx.hypot(ty)),
        ]
    }),
    // ---- スケッチの寸法
    kind!("dist_pp", 4, 1, 1, |p, c| [
        (p[2] - p[0]).hypot(p[3] - p[1]) - c[0]
    ]),
    kind!("dist_pl", 6, 1, 2, |p, c| {
        let d = signed_distance(p[0], p[1], p, 2);
        [d * c[1] - c[0]]
    }),
    kind!("hdist", 4, 1, 2, |p, c| [(p[2] - p[0]) * c[1] - c[0]]),
    kind!("vdist", 4, 1, 2, |p, c| [(p[3] - p[1]) * c[1] - c[0]]),
    kind!("length", 4, 1, 1, |p, c| [length(direction(p, 0)) - c[0]]),
    kind!("param_value", 1, 1, 1, |p, c| [p[0] - c[0]]),
    kind!("param_diff", 2, 1, 1, |p, c| [p[0] - p[1] - c[0]]), // 半径の差（円・円弧のオフセット）
    // ---- 空間の線（3D スケッチ。D170）
    kind!("space.distance", 6, 1, 1, |p, c| {
        let d = sub([p[3], p[4], p[5]], [p[0], p[1], p[2]]);
        [dot(d, d).sqrt() - c[0]]
    }),
    // 点 p[0..3] が、直線 (p[3..6], p[6..9]) の上にある: 線に垂直な 2 方向のずれ
    kind!("space.on_line", 9, 2, 0, |p, _| {
        let from = [p[3], p[4], p[5]];
        let (along, gap) = (sub([p[6], p[7], p[8]], from), sub([p[0], p[1], p[2]], from));
        let k = (0..3).fold(0, |k, i| if along[i].v.abs() < along[k].v.abs() { i } else { k });
        let far = std::array::from_fn(|i| Dual::constant(f64::from(i == k)));
        let across = cross(along, far);
        let up = cross(along, across);
        [across, up].map(|n| dot(gap, n) / dot(n, n).sqrt())
    }),
    // ---- 合致
    kind!("mate.quat_norm", 4, 1, 0, |p, _| {
        [p[0] * p[0] + p[1] * p[1] + p[2] * p[2] + p[3] * p[3] - 1.0]
    }),
    kind!("mate.parallel", 14, 2, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.db, f.ua), dot(f.db, f.wa)]
    }),
    kind!("mate.perpendicular", 14, 1, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.da, f.db)]
    }),
    // off = cos(角度)
    kind!("mate.angle", 14, 1, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.da, f.db) - f.off]
    }),
    kind!("mate.concentric", 14, 4, 20, |p, c| {
        let f = Frames::new(p, c);
        [
            dot(f.db, f.ua),
            dot(f.db, f.wa),
            dot(f.gap, f.ua),
            dot(f.gap, f.wa),
        ]
    }),
    kind!("mate.plane_plane", 14, 3, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.db, f.ua), dot(f.db, f.wa), dot(f.gap, f.da) - f.off]
    }),
    kind!("mate.plane_point", 14, 1, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.gap, f.da) - f.off]
    }),
    // 軸が平面内（または平面から off の距離で平行）
    kind!("mate.plane_axis", 14, 2, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.db, f.da), dot(f.gap, f.da) - f.off]
    }),
    kind!("mate.axis_point", 14, 2, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.gap, f.ua), dot(f.gap, f.wa)]
    }),
    kind!("mate.point_point", 14, 3, 20, |p, c| Frames::new(p, c).gap),
    kind!("mate.dist_pp", 14, 1, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.gap, f.gap).sqrt() - f.off]
    }),
    // 点と軸の距離 = off
    kind!("mate.axis_point_dist", 14, 1, 20, |p, c| {
        let f = Frames::new(p, c);
        [dot(f.gap, f.ua).hypot(dot(f.gap, f.wa)) - f.off]
    }),
    // 平行な 2 軸の距離 = off
    kind!("mate.axis_axis_dist", 14, 3, 20, |p, c| {
        let f = Frames::new(p, c);
        [
            dot(f.db, f.ua),
            dot(f.db, f.wa),
            dot(f.gap, f.ua).hypot(dot(f.gap, f.wa)) - f.off,
        ]
    }),
    // 相対姿勢を固定する。定数: A から見た B の位置 (3)、A から見た B の x, y, z 軸 (9)
    kind!("mate.lock", 14, 6, 12, |p, c| {
        let (ta, qa, tb, qb) = poses(p);
        let pos = sub(add(ta, rotate(qa, &c[0..3])), tb);
        let [xa, ya, za] = [3, 6, 9].map(|i| rotate(qa, &c[i..i + 3]));
        let [xb, yb, zb] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| rotate(qb, &axis));
        [pos[0], pos[1], pos[2], dot(xa, yb), dot(ya, zb), dot(za, xb)]
    }),
];

// ---------------------------------------------------------------- 平面

type Vec2<const N: usize> = (Dual<N>, Dual<N>);

/// p[o..o+4] の線の、始点から終点へのベクトル。
fn direction<const N: usize>(p: &[Dual<N>; N], o: usize) -> Vec2<N> {
    (p[o + 2] - p[o], p[o + 3] - p[o + 1])
}

fn length<const N: usize>(a: Vec2<N>) -> Dual<N> {
    a.0.hypot(a.1)
}

fn sin_between<const N: usize>(a: Vec2<N>, b: Vec2<N>) -> Dual<N> {
    (a.0 * b.1 - a.1 * b.0) / (length(a) * length(b))
}

fn cos_between<const N: usize>(a: Vec2<N>, b: Vec2<N>) -> Dual<N> {
    (a.0 * b.0 + a.1 * b.1) / (length(a) * length(b))
}

/// 点 (px, py) の、線 p[o..o+4] からの符号付き距離（線の左側が正）。
fn signed_distance<const N: usize>(px: Dual<N>, py: Dual<N>, p: &[Dual<N>; N], o: usize) -> Dual<N> {
    let (dx, dy) = direction(p, o);
    (dx * (py - p[o + 1]) - dy * (px - p[o])) / dx.hypot(dy)
}

// ---------------------------------------------------------------- 空間

type Vec3<const N: usize> = [Dual<N>; 3];
type Quat<const N: usize> = [Dual<N>; 4];

fn dot<const N: usize>(a: Vec3<N>, b: Vec3<N>) -> Dual<N> {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross<const N: usize>(a: Vec3<N>, b: Vec3<N>) -> Vec3<N> {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add<const N: usize>(a: Vec3<N>, b: Vec3<N>) -> Vec3<N> {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub<const N: usize>(a: Vec3<N>, b: Vec3<N>) -> Vec3<N> {
    std::array::from_fn(|i| a[i] - b[i])
}

/// 四元数 q = (w, x, y, z) で、定数のベクトル v を回す。q は正規化されていなくてよい（|q|² で割る）。
fn rotate<const N: usize>(q: Quat<N>, v: &[f64]) -> Vec3<N> {
    let [w, x, y, z] = q;
    let n = w * w + x * x + y * y + z * z;
    let t = [y * v[2] - z * v[1], z * v[0] - x * v[2], x * v[1] - y * v[0]];
    let u = [y * t[2] - z * t[1], z * t[0] - x * t[2], x * t[1] - y * t[0]];
    let k = Dual::constant(2.0) / n;
    std::array::from_fn(|i| k * (w * t[i] + u[i]) + v[i])
}

/// 部品 A の位置・姿勢と、部品 B の位置・姿勢。
fn poses<const N: usize>(p: &[Dual<N>; N]) -> (Vec3<N>, Quat<N>, Vec3<N>, Quat<N>) {
    (
        [p[0], p[1], p[2]],
        [p[3], p[4], p[5], p[6]],
        [p[7], p[8], p[9]],
        [p[10], p[11], p[12], p[13]],
    )
}

/// 合致の 2 つの幾何（世界座標）。
struct Frames<const N: usize> {
    /// A の原点から B の原点へ
    gap: Vec3<N>,
    /// A の方向と、それに垂直な 2 方向
    da: Vec3<N>,
    ua: Vec3<N>,
    wa: Vec3<N>,
    /// B の方向
    db: Vec3<N>,
    off: f64,
}

impl<const N: usize> Frames<N> {
    fn new(p: &[Dual<N>; N], c: &[f64]) -> Self {
        let (ta, qa, tb, qb) = poses(p);
        let (oa, ob) = (add(ta, rotate(qa, &c[0..3])), add(tb, rotate(qb, &c[12..15])));
        Self {
            gap: sub(ob, oa),
            da: rotate(qa, &c[3..6]),
            ua: rotate(qa, &c[6..9]),
            wa: rotate(qa, &c[9..12]),
            db: rotate(qb, &c[15..18]),
            off: c[19],
        }
    }
}
