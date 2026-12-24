//! ロフトの断面の要素 1 つ。種類の違う要素（線・円弧・スプライン）を、同じ 0〜1 の進み方で見て、混ぜられるようにする。

use super::section::Segment;
use super::Chain;
use crate::math::*;

/// 断面の曲線の 1 点: 位置と、x についての 1 階・2 階の微分。
pub type Jet = [P2; 3];

/// 断面の曲線 1 本。
#[derive(Clone, Debug, PartialEq)]
pub enum Strand {
    Line {
        start: P2,
        end: P2,
    },
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    /// 3 次ベジェの列。`starts` は、それぞれの x の始まり（最後に 1）
    Smooth {
        starts: Vec<f64>,
        points: Vec<P2>,
    },
}

impl Strand {
    pub fn of(segment: &Segment) -> Strand {
        match *segment {
            Segment::Line { start, end } => Strand::Line { start, end },
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => Strand::Arc {
                center,
                radius,
                start,
                sweep,
            },
            Segment::Spline(ref chain) => Strand::Smooth {
                starts: even_pace(chain),
                points: chain.points().to_vec(),
            },
        }
    }

    /// 始まりから x（0〜1）の所。
    pub fn at(&self, x: f64) -> Jet {
        match self {
            Strand::Line { start, end } => {
                let d = sub2(*end, *start);
                [along2(*start, d, x), d, [0.0; 2]]
            }
            Strand::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let (sin, cos) = (start + sweep * x).sin_cos();
                let (r, d) = ([radius * cos, radius * sin], [-radius * sin, radius * cos]);
                [
                    [center[0] + r[0], center[1] + r[1]],
                    d.map(|v| v * sweep),
                    r.map(|v| -v * sweep * sweep),
                ]
            }
            Strand::Smooth { starts, points } => {
                let i = starts.partition_point(|&a| a <= x).clamp(1, starts.len() - 1) - 1;
                let width = starts[i + 1] - starts[i];
                let (t, own) = ((x - starts[i]) / width, &points[3 * i..=3 * i + 3]);
                let r = 1.0 - t;
                std::array::from_fn(|order| {
                    [0, 1].map(|k| {
                        let [a, b, c, d] = [own[0][k], own[1][k], own[2][k], own[3][k]];
                        match order {
                            0 => r * r * (r * a + 3.0 * t * b) + t * t * (3.0 * r * c + t * d),
                            1 => 3.0 * (r * r * (b - a) + 2.0 * r * t * (c - b) + t * t * (d - c)) / width,
                            _ => 6.0 * (r * (a - 2.0 * b + c) + t * (b - 2.0 * c + d)) / (width * width),
                        }
                    })
                })
            }
        }
    }

    /// なめらかに続く区切りの数。
    pub fn pieces(&self) -> usize {
        match self {
            Strand::Line { .. } => 1,
            Strand::Arc { sweep, .. } => (sweep.abs() / 0.8).ceil() as usize,
            Strand::Smooth { starts, .. } => starts.len() - 1,
        }
    }

    /// 区切りの x（両端も入る）。
    pub fn stops(&self) -> Vec<f64> {
        match self {
            Strand::Smooth { starts, .. } => starts.clone(),
            _ => (0..=self.pieces())
                .map(|k| k as f64 / self.pieces() as f64)
                .collect(),
        }
    }
}

/// つなぎ目で速さが変わらないような、ベジェごとの x の幅（全体で 1）。断面を混ぜても、つなぎ目で折れない。
pub fn even_pace(chain: &Chain) -> Vec<f64> {
    let p = chain.points();
    let mut widths = vec![1.0];
    for i in 1..p.len() / 3 {
        let (before, after) = (
            distance2(p[3 * i - 1], p[3 * i]),
            distance2(p[3 * i], p[3 * i + 1]),
        );
        let last = widths[widths.len() - 1];
        widths.push(if before.min(after) > TOLERANCE {
            last * after / before
        } else {
            last
        });
    }
    let whole: f64 = widths.iter().sum();
    let mut starts = vec![0.0];
    widths
        .iter()
        .for_each(|w| starts.push(starts[starts.len() - 1] + w / whole));
    starts[widths.len()] = 1.0;
    starts
}
