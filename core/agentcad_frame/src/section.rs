//! 材の断面。原点は外形の中心、x が幅、y が高さ。
//!
//! 標準の断面は、どのメーカーの図面でもない一般的な寸法（溝の口の幅だけを、よくある値に合わせた）。発注や加工の前に、
//! 使う材の図面の寸法と比べること。

use std::f64::consts::FRAC_PI_2;

pub type P2 = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Line {
        from: P2,
        to: P2,
    },
    /// 反時計回り。角はラジアン。
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Circle {
        center: P2,
        radius: f64,
    },
}

impl Curve {
    pub fn ends(&self) -> Option<[P2; 2]> {
        match *self {
            Curve::Line { from, to } => Some([from, to]),
            Curve::Arc {
                center,
                radius,
                start,
                sweep,
            } => Some([start, start + sweep].map(|a| {
                let (sin, cos) = a.sin_cos();
                [center[0] + radius * cos, center[1] + radius * sin]
            })),
            Curve::Circle { .. } => None,
        }
    }
}

/// つながった輪 1 つ: 要素と、その名前。名前は辺と溝の番号で決まるので、似た断面に差し替えても、対応する面は同じ名前になる。
pub type Loop = Vec<(String, Curve)>;

/// 溝（T 溝）の寸法。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// 口の幅
    pub mouth: f64,
    /// 口の壁の厚さ
    pub lip: f64,
    /// 中の幅
    pub width: f64,
    /// 中の幅のまま続く深さ
    pub straight: f64,
    /// 底の幅
    pub floor: f64,
    /// 外形の面から底までの深さ
    pub depth: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// 溝付きのアルミ材。`pitch` ごとに溝と、中心の穴（直径 `bore`）がある。
    Slotted {
        pitch: f64,
        slot: Slot,
        bore: f64,
        corner: f64,
    },
    /// 角パイプ（`corner` は外側の角の半径）。
    Tube {
        wall: f64,
        corner: f64,
    },
    Solid,
}

/// 標準の断面 1 つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standard {
    /// 保存する名前
    pub key: &'static str,
    pub label: &'static str,
    pub size: P2,
    pub shape: Shape,
}

const SLOT6: Slot = Slot {
    mouth: 6.0,
    lip: 1.5,
    width: 11.0,
    straight: 1.5,
    floor: 5.0,
    depth: 6.0,
};
const SLOT8: Slot = Slot {
    mouth: 8.0,
    lip: 2.0,
    width: 16.5,
    straight: 2.0,
    floor: 7.0,
    depth: 9.0,
};
const SLOT10: Slot = Slot {
    mouth: 10.0,
    lip: 3.0,
    width: 20.0,
    straight: 3.0,
    floor: 9.0,
    depth: 12.0,
};

const fn slotted(pitch: f64, slot: Slot, bore: f64, corner: f64) -> Shape {
    Shape::Slotted {
        pitch,
        slot,
        bore,
        corner,
    }
}

/// 選べる断面。先頭が既定。
pub const STANDARD: &[Standard] = &[
    Standard {
        key: "slot8-30x30",
        label: "アルミ 30×30 溝 8",
        size: [30.0, 30.0],
        shape: slotted(30.0, SLOT8, 6.8, 1.5),
    },
    Standard {
        key: "slot8-30x60",
        label: "アルミ 30×60 溝 8",
        size: [30.0, 60.0],
        shape: slotted(30.0, SLOT8, 6.8, 1.5),
    },
    Standard {
        key: "slot6-20x20",
        label: "アルミ 20×20 溝 6",
        size: [20.0, 20.0],
        shape: slotted(20.0, SLOT6, 4.2, 1.0),
    },
    Standard {
        key: "slot6-20x40",
        label: "アルミ 20×40 溝 6",
        size: [20.0, 40.0],
        shape: slotted(20.0, SLOT6, 4.2, 1.0),
    },
    Standard {
        key: "slot10-40x40",
        label: "アルミ 40×40 溝 10",
        size: [40.0, 40.0],
        shape: slotted(40.0, SLOT10, 8.5, 2.0),
    },
    Standard {
        key: "slot10-40x80",
        label: "アルミ 40×80 溝 10",
        size: [40.0, 80.0],
        shape: slotted(40.0, SLOT10, 8.5, 2.0),
    },
    Standard {
        key: "tube-30x30",
        label: "角パイプ 30×30×1.6",
        size: [30.0, 30.0],
        shape: Shape::Tube {
            wall: 1.6,
            corner: 3.2,
        },
    },
    Standard {
        key: "tube-50x50",
        label: "角パイプ 50×50×2.3",
        size: [50.0, 50.0],
        shape: Shape::Tube {
            wall: 2.3,
            corner: 4.6,
        },
    },
    Standard {
        key: "bar-30x30",
        label: "角棒 30×30",
        size: [30.0, 30.0],
        shape: Shape::Solid,
    },
];

pub fn standard(key: &str) -> Option<&'static Standard> {
    STANDARD.iter().find(|s| s.key == key)
}

fn turned([x, y]: P2, quarters: usize) -> P2 {
    match quarters % 4 {
        0 => [x, y],
        1 => [-y, x],
        2 => [-x, -y],
        _ => [y, -x],
    }
}

fn line(from: P2, to: P2) -> Curve {
    Curve::Line { from, to }
}

/// 反時計回りの、角を丸めた長方形。`side(k)` は、k 番目の辺（右・上・左・下）の途中に、辺に沿って入れる溝の点の列
/// （辺の真ん中を原点にした [沿った位置, 外形の面からの深さ]）。
fn outline(size: P2, corner: f64, side: impl Fn(usize) -> Vec<Vec<P2>>) -> Loop {
    let mut out = Loop::new();
    for k in 0..4 {
        // 辺 k を右の辺とみなしたときの、辺までの距離と、辺の半分の長さ
        let (far, half) = match k % 2 {
            0 => (size[0] / 2.0, size[1] / 2.0),
            _ => (size[1] / 2.0, size[0] / 2.0),
        };
        let at = |[along, deep]: P2| turned([far - deep, along], k);
        let mut points = vec![at([corner - half, 0.0])];
        let mut names = vec![format!("f{k}")]; // 点 i から次の点までの名前
        for (slot, own) in side(k).into_iter().enumerate() {
            names.extend((1..own.len()).map(|i| format!("g{k}{slot}w{i}")));
            names.push(format!("f{k}"));
            points.extend(own.into_iter().map(at));
        }
        points.push(at([half - corner, 0.0]));
        let lines = points.windows(2).map(|w| line(w[0], w[1]));
        out.extend(names.into_iter().zip(lines));
        if corner > 0.0 {
            let arc = Curve::Arc {
                center: turned([far - corner, half - corner], k),
                radius: corner,
                start: k as f64 * FRAC_PI_2,
                sweep: FRAC_PI_2,
            };
            out.push((format!("c{k}"), arc));
        }
    }
    out
}

impl Slot {
    /// 真ん中が `middle` にある溝の、縁の点。
    fn points(&self, middle: f64) -> Vec<P2> {
        let (inner, end) = (self.lip, self.lip + self.straight);
        let half = [
            [self.mouth, 0.0],
            [self.mouth, inner],
            [self.width, inner],
            [self.width, end],
            [self.floor, self.depth],
        ];
        let before = half.iter().map(|&[w, d]| [middle - w / 2.0, d]);
        let after = half.iter().rev().map(|&[w, d]| [middle + w / 2.0, d]);
        before.chain(after).collect()
    }
}

/// `length` を `pitch` ごとに分けた、それぞれの真ん中。
fn middles(length: f64, pitch: f64) -> Vec<f64> {
    let n = (length / pitch).round().max(1.0) as usize;
    (0..n)
        .map(|i| pitch * (i as f64 - (n as f64 - 1.0) / 2.0))
        .collect()
}

impl Standard {
    /// 断面の輪。先頭が外形で、残りは穴。`plain` なら、溝と穴を省いた外形だけ（画面を軽くする）。
    pub fn loops(&self, plain: bool) -> Vec<Loop> {
        let (size, bare) = (self.size, |_| vec![]);
        match self.shape {
            Shape::Slotted { corner, .. } | Shape::Tube { corner, .. } if plain => {
                vec![outline(size, corner, bare)]
            }
            Shape::Solid => vec![outline(size, 0.0, bare)],
            Shape::Tube { wall, corner } => {
                let inside = size.map(|v| v - 2.0 * wall);
                {
                    let mut hole = outline(inside, corner - wall, bare);
                    hole.iter_mut().for_each(|(name, _)| name.insert(0, 'i'));
                    vec![outline(size, corner, bare), hole]
                }
            }
            Shape::Slotted {
                pitch,
                slot,
                bore,
                corner,
            } => {
                let along = |k: usize| middles(size[1 - k % 2], pitch);
                let slots = |k: usize| along(k).into_iter().map(|m| slot.points(m)).collect();
                let mut out = vec![outline(size, corner, slots)];
                let (across, up) = (middles(size[0], pitch), middles(size[1], pitch));
                for (i, &y) in up.iter().enumerate() {
                    let hole = |(j, &x): (usize, &f64)| {
                        let radius = bore / 2.0;
                        let circle = Curve::Circle {
                            center: [x, y],
                            radius,
                        };
                        vec![(format!("h{i}{j}"), circle)]
                    };
                    out.extend(across.iter().enumerate().map(hole));
                }
                out
            }
        }
    }
}
