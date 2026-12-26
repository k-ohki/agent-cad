//! テープの中心線: プーリーに順に掛けて、ピンと張った線。
//!
//! 薄いテープは面の中では曲がれないので、中心線は円筒の上では測地線（らせん）、プーリーの間では直線になり、つなぎ目で折れない。
//! 軸が平行なら円弧と共通接線、平行でなければ、ひねりやらせんが、同じ式から出る。
//!
//! 未知数は、プーリーに触れ始める点と離れる点（軸のまわりの角度と、軸に沿った位置）。両端のリールは、離れる・着く角度だけで、
//! 軸に沿った位置は幅の中央に決めておく。式は次の 4 つで、ニュートン法で解く。
//! - 直線は、両端の円筒に接する（2 つ）
//! - らせんの傾きは、入りと出で同じ
//! - らせんの進みは、巻き付いた角度と傾きで決まる

use std::f64::consts::{PI, TAU};

use crate::vec3::{add, along, cross, dot, norm, scale, sub, unit, V3};
use crate::{Pulley, Stop};

/// 軸のまわりの座標（角度 0 の向き・90° の向き・軸）。
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub center: V3,
    pub u: V3,
    pub v: V3,
    pub axis: V3,
}

impl Frame {
    pub fn new(p: &Pulley) -> Frame {
        let axis = unit(p.axis);
        let other = match axis[0].abs() < 0.9 {
            true => [1.0, 0.0, 0.0],
            false => [0.0, 1.0, 0.0],
        };
        let u = unit(cross(axis, other));
        Frame {
            center: p.center,
            u,
            v: cross(axis, u),
            axis,
        }
    }

    /// 角度 `t` での、外向きの法線。
    pub fn normal(&self, t: f64) -> V3 {
        add(scale(self.u, t.cos()), scale(self.v, t.sin()))
    }

    /// 角度の増える向き。
    pub fn around(&self, t: f64) -> V3 {
        self.normal(t + PI / 2.0)
    }

    pub fn point(&self, radius: f64, t: f64, z: f64) -> V3 {
        along(along(self.center, self.axis, z), self.normal(t), radius)
    }
}

/// プーリー 1 つに触れている範囲。
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub frame: Frame,
    /// 中心線の半径。
    pub radius: f64,
    /// 回る向き（軸のまわりに +1 / -1）。
    pub side: f64,
    /// 触れ始める角度と、軸に沿った位置。
    pub start: [f64; 2],
    /// 巻き付いた角度（0 以上）。
    pub wrap: f64,
    /// らせんの傾き（軸に垂直な面から測った、進む向きの角度）。
    pub lean: f64,
}

impl Contact {
    pub fn end(&self) -> [f64; 2] {
        [
            self.start[0] + self.side * self.wrap,
            self.start[1] + self.radius * self.wrap * self.lean.tan(),
        ]
    }

    /// 触れている長さ。
    pub fn length(&self) -> f64 {
        self.radius * self.wrap / self.lean.cos()
    }

    pub fn entry_point(&self) -> V3 {
        self.frame.point(self.radius, self.start[0], self.start[1])
    }

    pub fn exit_point(&self) -> V3 {
        let [t, z] = self.end();
        self.frame.point(self.radius, t, z)
    }
}

/// 解く途中の、触れ始める点と離れる点（角度, 位置）。
type Ends = [[f64; 2]; 2];

struct Problem<'a> {
    stops: &'a [Stop],
    frames: Vec<Frame>,
    radii: &'a [f64],
}

impl Problem<'_> {
    fn unpack(&self, x: &[f64]) -> Vec<Ends> {
        let last = self.stops.len() - 1;
        let at = |i: usize| match i {
            0 => [[x[0], 0.0]; 2],
            i if i == last => [[x[4 * i - 3], 0.0]; 2],
            i => {
                let k = 4 * i - 3;
                [[x[k], x[k + 1]], [x[k + 2], x[k + 3]]]
            }
        };
        (0..=last).map(at).collect()
    }

    fn pack(&self, ends: &[Ends]) -> Vec<f64> {
        let last = ends.len() - 1;
        let mut x = vec![ends[0][1][0]];
        x.extend(ends[1..last].iter().flatten().flatten());
        x.push(ends[last][0][0]);
        x
    }

    fn point(&self, i: usize, [t, z]: [f64; 2]) -> V3 {
        self.frames[i].point(self.radii[i], t, z)
    }

    /// プーリーの間の直線の向き。
    fn directions(&self, ends: &[Ends]) -> Vec<V3> {
        let span = |i: usize| unit(sub(self.point(i + 1, ends[i + 1][0]), self.point(i, ends[i][1])));
        (0..ends.len() - 1).map(span).collect()
    }

    fn residual(&self, x: &[f64]) -> Vec<f64> {
        let ends = self.unpack(x);
        let spans = self.directions(&ends);
        let mut out = Vec::with_capacity(x.len());
        for (i, u) in spans.iter().enumerate() {
            out.push(dot(*u, self.frames[i].normal(ends[i][1][0])));
            out.push(dot(*u, self.frames[i + 1].normal(ends[i + 1][0][0])));
        }
        for i in 1..ends.len() - 1 {
            let axis = self.frames[i].axis;
            let (before, after) = (dot(spans[i - 1], axis), dot(spans[i], axis));
            let lean = tangent_of((before + after) / 2.0);
            let [[t0, z0], [t1, z1]] = ends[i];
            out.push(before - after);
            out.push((z1 - z0) / self.radii[i] - self.stops[i].side * (t1 - t0) * lean);
        }
        out
    }

    /// 点 `q` から円筒 `i` に引いた接線の、触れる角度。leaving = 円筒から `q` へ出ていく。
    fn touching(&self, i: usize, q: V3, leaving: bool) -> f64 {
        let f = &self.frames[i];
        let d = sub(q, f.center);
        let (x, y) = (dot(d, f.u), dot(d, f.v));
        let open = (self.radii[i] / x.hypot(y).max(1e-9)).min(1.0).acos();
        let sign = if leaving { -1.0 } else { 1.0 };
        y.atan2(x) + sign * self.stops[i].side * open
    }

    /// 初めの形: 幅の中央を通ることにして、隣の触れる点への接線を引くのを繰り返す。
    fn first(&self) -> Vec<Ends> {
        let n = self.stops.len();
        let mut ends = vec![[[0.0; 2]; 2]; n];
        let center = |i: usize| self.frames[i].center;
        for (i, [enter, leave]) in ends.iter_mut().enumerate() {
            if i > 0 {
                enter[0] = self.touching(i, center(i - 1), false);
            }
            if i + 1 < n {
                leave[0] = self.touching(i, center(i + 1), true);
            }
        }
        for _ in 0..40 {
            for i in 0..n {
                if i > 0 {
                    ends[i][0][0] = self.touching(i, self.point(i - 1, ends[i - 1][1]), false);
                }
                if i + 1 < n {
                    ends[i][1][0] = self.touching(i, self.point(i + 1, ends[i + 1][0]), true);
                }
            }
        }
        for (i, [[t0, _], [t1, _]]) in ends.iter_mut().enumerate() {
            let side = self.stops[i].side;
            let mut wrap = (side * (*t1 - *t0)).rem_euclid(TAU);
            if wrap > TAU - NEARLY_ROUND {
                wrap -= TAU; // ほんの少し触れていないだけの所を、1 周と間違えない
            }
            *t1 = *t0 + side * (wrap + TAU * f64::from(self.stops[i].turns));
        }
        ends
    }
}

/// 巻き付く角度が 1 周からこれだけ以内（約 20°）なら、触れていないとみなす。
const NEARLY_ROUND: f64 = 0.35;

fn tangent_of(sine: f64) -> f64 {
    let s = sine.clamp(-0.999, 0.999);
    s / (1.0 - s * s).sqrt()
}

fn size(r: &[f64]) -> f64 {
    r.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// 連立一次方程式（部分ピボット選択つきの消去法）。解けなければ `None`。
fn linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let p = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[p][k].abs() < 1e-13 {
            return None;
        }
        a.swap(k, p);
        b.swap(k, p);
        let (above, below) = a.split_at_mut(k + 1);
        let row = &above[k];
        for (i, r) in below.iter_mut().enumerate() {
            let f = r[k] / row[k];
            if f != 0.0 {
                (k..n).for_each(|j| r[j] -= f * row[j]);
                b[k + 1 + i] -= f * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let rest: f64 = (k + 1..n).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - rest) / a[k][k];
    }
    Some(b)
}

/// 式を満たすまで直す。収束しなければ `None`。
fn solve(p: &Problem, mut x: Vec<f64>) -> Option<Vec<f64>> {
    let ends = p.unpack(&x);
    // 角度はラジアン、位置は半径を 1 とする
    let mut scales = vec![1.0];
    for r in &p.radii[1..ends.len() - 1] {
        scales.extend([1.0, *r, 1.0, *r]);
    }
    scales.push(1.0);
    let mut r = p.residual(&x);
    for _ in 0..200 {
        if size(&r) < 1e-12 {
            break;
        }
        let n = x.len();
        let mut jacobian = vec![vec![0.0; n]; n];
        for j in 0..n {
            let h = 1e-6;
            let moved = |s: f64| {
                let mut y = x.clone();
                y[j] += s * h * scales[j];
                p.residual(&y)
            };
            let (more, less) = (moved(1.0), moved(-1.0));
            (0..n).for_each(|i| jacobian[i][j] = (more[i] - less[i]) / (2.0 * h));
        }
        let step = linear(jacobian, r.iter().map(|v| -v).collect())?;
        let largest = step.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        let mut part = (0.5 / largest.max(1e-300)).min(1.0);
        let next = loop {
            let y: Vec<f64> = (0..n).map(|i| x[i] + part * step[i] * scales[i]).collect();
            let s = p.residual(&y);
            if size(&s) < size(&r) {
                break Some((y, s));
            }
            part /= 2.0;
            if part < 1e-6 {
                break None;
            }
        };
        match next {
            Some((y, s)) => (x, r) = (y, s),
            None => break,
        }
    }
    (size(&r) < 1e-8).then_some(x)
}

/// ピンと張った中心線。`radii` は、プーリーごとの中心線の半径。
pub fn taut(stops: &[Stop], radii: &[f64]) -> Result<Vec<Contact>, String> {
    let p = Problem {
        stops,
        frames: stops.iter().map(|s| Frame::new(&s.pulley)).collect(),
        radii,
    };
    let solved = solve(&p, p.pack(&p.first()));
    let Some(x) = solved else {
        return Err(
            "プーリーに掛かる経路が見つかりません（掛ける順番・回る向き・位置を確かめてください）".into(),
        );
    };
    let ends = p.unpack(&x);
    let spans = p.directions(&ends);
    let (last, mut out) = (stops.len() - 1, Vec::new());
    for (i, [[t0, z0], [t1, _]]) in ends.iter().enumerate() {
        let (f, side) = (p.frames[i], stops[i].side);
        let leaves = i == last || dot(spans[i], f.around(*t1)) * side > 0.0;
        let arrives = i == 0 || dot(spans[i - 1], f.around(*t0)) * side > 0.0;
        let wrap = side * (t1 - t0);
        if !leaves || !arrives || wrap < -1e-9 {
            return Err(format!(
                "{} 番目のプーリーに、この向きでは掛かりません（回る向きを逆にするか、順番を確かめてください）",
                i + 1
            ));
        }
        let span = spans[if i == last { i - 1 } else { i }];
        out.push(Contact {
            frame: f,
            radius: radii[i],
            side,
            start: [*t0, *z0],
            wrap: wrap.max(0.0),
            lean: dot(span, f.axis).clamp(-1.0, 1.0).asin(),
        });
    }
    Ok(out)
}

/// 回る向きのおすすめと、それがはっきり決まるか: 前後のプーリーへ線を引いたときに、線がプーリーを押す側。両端は、隣と同じ向きに回る。
pub fn sides(pulleys: &[Pulley]) -> (Vec<f64>, Vec<bool>) {
    let n = pulleys.len();
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    let (mut out, mut sure) = (vec![1.0; n], vec![true; n]);
    for i in 1..n.saturating_sub(1) {
        let before = sub(pulleys[i].center, pulleys[i - 1].center);
        let after = sub(pulleys[i + 1].center, pulleys[i].center);
        let turn = dot(cross(before, after), pulleys[i].axis);
        sure[i] = turn.abs() > 0.05 * norm(before) * norm(after);
        out[i] = sign(turn);
    }
    if n > 2 {
        let like = |i: usize, j: usize| sign(dot(pulleys[i].axis, pulleys[j].axis));
        out[0] = out[1] * like(0, 1);
        out[n - 1] = out[n - 2] * like(n - 1, n - 2);
    }
    (out, sure)
}
