//! 前進型自動微分の数（値と、N 個の局所変数に対する勾配）。残差の式を 1 回書けば正確なヤコビアンが得られる。

use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug)]
pub struct Dual<const N: usize> {
    pub v: f64,
    pub g: [f64; N],
}

impl<const N: usize> Dual<N> {
    pub fn constant(v: f64) -> Self {
        Self { v, g: [0.0; N] }
    }

    /// i 番目の変数。
    pub fn variable(v: f64, i: usize) -> Self {
        let mut g = [0.0; N];
        g[i] = 1.0;
        Self { v, g }
    }

    /// 値 v、勾配 a·self.g + b·o.g。
    fn blend(self, o: Self, v: f64, a: f64, b: f64) -> Self {
        Self {
            v,
            g: std::array::from_fn(|i| a * self.g[i] + b * o.g[i]),
        }
    }

    fn scaled(self, v: f64, a: f64) -> Self {
        Self {
            v,
            g: self.g.map(|x| a * x),
        }
    }

    pub fn sqrt(self) -> Self {
        let r = self.v.max(1e-300).sqrt();
        self.scaled(r, 0.5 / r)
    }

    pub fn atan2(self, x: Self) -> Self {
        let d = (x.v * x.v + self.v * self.v).max(1e-300);
        self.blend(x, self.v.atan2(x.v), x.v / d, -self.v / d)
    }

    pub fn hypot(self, o: Self) -> Self {
        (self * self + o * o).sqrt()
    }
}

impl<const N: usize> Add for Dual<N> {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        self.blend(o, self.v + o.v, 1.0, 1.0)
    }
}

impl<const N: usize> Sub for Dual<N> {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        self.blend(o, self.v - o.v, 1.0, -1.0)
    }
}

impl<const N: usize> Mul for Dual<N> {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        self.blend(o, self.v * o.v, o.v, self.v)
    }
}

impl<const N: usize> Div for Dual<N> {
    type Output = Self;
    fn div(self, o: Self) -> Self {
        let q = self.v / o.v;
        self.blend(o, q, 1.0 / o.v, -q / o.v)
    }
}

impl<const N: usize> Neg for Dual<N> {
    type Output = Self;
    fn neg(self) -> Self {
        self.scaled(-self.v, -1.0)
    }
}

impl<const N: usize> Add<f64> for Dual<N> {
    type Output = Self;
    fn add(self, o: f64) -> Self {
        Self {
            v: self.v + o,
            g: self.g,
        }
    }
}

impl<const N: usize> Sub<f64> for Dual<N> {
    type Output = Self;
    fn sub(self, o: f64) -> Self {
        Self {
            v: self.v - o,
            g: self.g,
        }
    }
}

impl<const N: usize> Mul<f64> for Dual<N> {
    type Output = Self;
    fn mul(self, o: f64) -> Self {
        self.scaled(self.v * o, o)
    }
}

impl<const N: usize> Div<f64> for Dual<N> {
    type Output = Self;
    fn div(self, o: f64) -> Self {
        self.scaled(self.v / o, 1.0 / o)
    }
}
