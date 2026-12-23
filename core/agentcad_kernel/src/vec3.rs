//! 3 次元のベクトルの計算。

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
    let length = norm(a);
    a.map(|v| v / length)
}
