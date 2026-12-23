//! ベクトルと座標系、許容誤差。長さは mm、角度は rad。

pub type P2 = [f64; 2];
pub type P3 = [f64; 3];

/// これより近い 2 点は同じ点とみなす（mm）。カーネルの中の「等しい」は、すべてこの値で決める。
pub const TOLERANCE: f64 = 1e-6;
/// 線の端と、そこに置いた点との隙間の上限。
/// 点も線もそれぞれ `TOLERANCE` までずれてよいので、線どうしが浅い角度で出会う所では、両方のずれが足し合わさる。
pub const JOINT: f64 = 2.0 * TOLERANCE;

/// 2 つの向きの内積・外積がこれより小さければ、直角・平行とみなす。
pub const PARALLEL: f64 = 1e-10;

pub fn add(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] + b[k])
}

pub fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

pub fn scale(a: P3, s: f64) -> P3 {
    a.map(|v| v * s)
}

/// a から d の向きへ t 進んだ点。
pub fn along(a: P3, d: P3, t: f64) -> P3 {
    add(a, scale(d, t))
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

/// d に直角な単位ベクトル（どれか 1 つ）。
pub fn sideways(d: P3) -> P3 {
    let least = (0..3)
        .min_by(|&i, &j| d[i].abs().total_cmp(&d[j].abs()))
        .unwrap_or(0);
    let mut axis = [0.0; 3];
    axis[least] = 1.0;
    unit(cross(d, axis))
}

pub fn distance(a: P3, b: P3) -> f64 {
    norm(sub(a, b))
}

pub fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

/// 平面の外積（a から b へ反時計回りなら正）。
pub fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn distance2(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// 右手系の座標系。x・y・z は互いに直角な単位ベクトル。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: P3,
    pub x: P3,
    pub y: P3,
    pub z: P3,
}

impl Frame {
    /// x・y から（z は x × y）。
    pub fn new(origin: P3, x: P3, y: P3) -> Frame {
        Frame {
            origin,
            x,
            y,
            z: cross(x, y),
        }
    }

    /// この座標系の (u, v, w) の点。
    pub fn point(&self, [u, v]: P2, w: f64) -> P3 {
        along(along(along(self.origin, self.x, u), self.y, v), self.z, w)
    }

    /// 点の、この座標系での座標。
    pub fn local(&self, p: P3) -> P3 {
        let d = sub(p, self.origin);
        [dot(d, self.x), dot(d, self.y), dot(d, self.z)]
    }

    pub fn moved_to(&self, origin: P3) -> Frame {
        Frame { origin, ..*self }
    }
}

/// 囲む箱。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub lo: P3,
    pub hi: P3,
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds {
        lo: [f64::INFINITY; 3],
        hi: [f64::NEG_INFINITY; 3],
    };

    pub fn include(&mut self, p: P3) {
        for (k, &v) in p.iter().enumerate() {
            self.lo[k] = self.lo[k].min(v);
            self.hi[k] = self.hi[k].max(v);
        }
    }

    pub fn join(mut self, other: &Bounds) -> Bounds {
        self.include(other.lo);
        self.include(other.hi);
        self
    }

    /// 許容誤差の分だけふくらませて、重なるか。
    pub fn touches(&self, other: &Bounds) -> bool {
        (0..3).all(|k| self.lo[k] <= other.hi[k] + TOLERANCE && other.lo[k] <= self.hi[k] + TOLERANCE)
    }

    /// 重なる所の中心と、そこから端までの長さ。
    pub fn overlap(&self, other: &Bounds) -> (P3, f64) {
        let lo = [0, 1, 2].map(|k| self.lo[k].max(other.lo[k]));
        let hi = [0, 1, 2].map(|k| self.hi[k].min(other.hi[k]));
        (scale(add(lo, hi), 0.5), distance(lo, hi) / 2.0)
    }

    pub fn holds(&self, p: P3) -> bool {
        self.touches(&Bounds { lo: p, hi: p })
    }

    /// p から d へ向かう半直線が通るか。
    pub fn is_hit_by(&self, p: P3, d: P3) -> bool {
        let (mut near, mut far) = (0.0f64, f64::INFINITY);
        for k in 0..3 {
            let to = |edge: f64| (edge - p[k]) / d[k];
            let (a, b) = (to(self.lo[k] - TOLERANCE), to(self.hi[k] + TOLERANCE));
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        near <= far
    }
}

/// 半径 r の円弧を弦の離れが `chord` 以下になるように分けるとき、1 つの弦が見込む角。15° まで。
pub fn widest_step(radius: f64, chord: f64) -> f64 {
    let most = 2.0 * (1.0 - (chord / radius).min(1.0)).acos();
    most.clamp(1e-3, std::f64::consts::PI / 12.0)
}

/// 両端の間の零点。`rising` は、lo から hi へ増えながら 0 を通るか。端がちょうど 0 のときは、丸めで符号が決まらないので、
/// 呼ぶ側が渡す。
pub fn bisect(f: impl Fn(f64) -> f64, mut lo: f64, mut hi: f64, rising: bool) -> f64 {
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if mid == lo || mid == hi {
            break;
        }
        if (f(mid) > 0.0) == rising {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (lo + hi) / 2.0
}

/// 人が読むための、丸めた数。
pub fn tidy(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}
