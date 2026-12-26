//! 平面で囲んだ、へこみの無い立体。材と金具の外形に使う。

use crate::{add, cross, dot, norm, scale, sub, P3, SAME};

/// 平面。`out` は外向きの単位ベクトルで、材料は反対の側にある。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub at: P3,
    pub out: P3,
}

impl Plane {
    /// 平面からの高さ（外が正）。
    pub fn height(&self, p: P3) -> f64 {
        dot(sub(p, self.at), self.out)
    }

    /// `from` から `along` へ進む直線が、平面と交わる所までの距離。
    pub fn reach(&self, from: P3, along: P3) -> f64 {
        -self.height(from) / dot(self.out, along)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub planes: Vec<Plane>,
    pub corners: Vec<P3>,
    pub edges: Vec<[P3; 2]>,
}

impl Solid {
    /// 平面の全部の内側。囲まれていることは、呼ぶ側で確かめておく。
    pub fn of(planes: Vec<Plane>) -> Solid {
        let mut corners: Vec<P3> = Vec::new();
        let n = planes.len();
        for i in 0..n {
            for j in 0..i {
                for k in 0..j {
                    let [a, b, c] = [planes[i], planes[j], planes[k]];
                    let det = dot(a.out, cross(b.out, c.out));
                    if det.abs() < 1e-9 {
                        continue;
                    }
                    let level = |p: &Plane| dot(p.at, p.out);
                    let sum = [
                        scale(cross(b.out, c.out), level(&a)),
                        scale(cross(c.out, a.out), level(&b)),
                        scale(cross(a.out, b.out), level(&c)),
                    ];
                    let p = scale(sum.into_iter().fold([0.0; 3], add), 1.0 / det);
                    let is_new = corners.iter().all(|&q| norm(sub(p, q)) > SAME);
                    if is_new && planes.iter().all(|s| s.height(p) < SAME) {
                        corners.push(p);
                    }
                }
            }
        }
        let on = |s: &Plane, p: P3| s.height(p).abs() < SAME;
        let mut edges = Vec::new();
        for i in 0..n {
            for j in 0..i {
                let on = |p: &P3| on(&planes[i], *p) && on(&planes[j], *p);
                let ends: Vec<P3> = corners.iter().copied().filter(on).collect();
                if let [a, b] = ends[..] {
                    edges.push([a, b]);
                }
            }
        }
        Solid {
            planes,
            corners,
            edges,
        }
    }

    pub fn holds(&self, p: P3) -> bool {
        self.planes.iter().all(|s| s.height(p) < SAME)
    }

    /// 向き `along` に占める範囲。
    pub fn range(&self, along: P3) -> [f64; 2] {
        let heights = self.corners.iter().map(|&p| dot(p, along));
        heights.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], h| {
            [lo.min(h), hi.max(h)]
        })
    }

    /// 食い込んでいるか（触れているだけなら偽）。へこみの無い立体どうしは、離れていれば、面かエッジの組の向きで分けられる。
    pub fn enters(&self, other: &Solid) -> bool {
        let apart = |along: P3| {
            let ([a, b], [c, d]) = (self.range(along), other.range(along));
            b.min(d) - a.max(c) < 1e-5
        };
        let boxes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        if boxes.into_iter().any(apart) {
            return false;
        }
        let mut faces = self.planes.iter().chain(&other.planes);
        if faces.any(|s| apart(s.out)) {
            return false;
        }
        let run = |[a, b]: &[P3; 2]| {
            let d = sub(*b, *a);
            scale(d, 1.0 / norm(d))
        };
        !self.edges.iter().map(run).any(|a| {
            other.edges.iter().map(run).any(|b| {
                let across = cross(a, b);
                let size = norm(across);
                size > 1e-6 && apart(scale(across, 1.0 / size))
            })
        })
    }
}
