//! 段が書き進める盤と、その部品。
//!
//! ```text
//! Board ─ sheets[0]・sheets[1]   それぞれの立体の面。縁（rim）と刻み（marks）を、線の番号で持つ
//!       └ lines                 2 つの立体で共有する、点（nodes）と線（pieces）
//! ```
//! 決まり:
//! - 同じ位置の点・同じ形の線は、盤に 1 つしか無い。A のエッジと B のエッジがぴったり重なれば、同じ番号になる
//! - 線の途中には、ほかの点も線の端も無い（段 1・2 が、ぶつかる所で必ず分ける）
//! - [`Half`] の「左」は、曲面の法線の側から見た左。面が裏返しでも変えない

use std::collections::HashMap;

use crate::geom::Curve;
use crate::math::*;
use crate::query::locate::{Patch, Scene, Span};
use crate::topo::Body;

pub struct Board<'a> {
    pub scenes: [Scene<'a>; 2],
    /// 番号は `scenes` の面と同じ
    pub sheets: [Vec<Sheet>; 2],
    pub lines: Lines,
}

/// 面 1 枚に書き込むこと。
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// 縁。左が面の内側
    pub rim: Vec<Half>,
    /// 面の中を走る線の番号
    pub marks: Vec<usize>,
    /// 面に乗っている点（縁の上も含む）
    pub nodes: Vec<usize>,
}

/// 面の指し方: (立体 0・1, その立体の面の番号)
pub type SheetId = (usize, usize);

/// 線の片側: 線 `piece` を、`forward` なら始点から終点へ進む。左にある面だけを縁取る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Half {
    pub piece: usize,
    pub forward: bool,
}

impl Half {
    pub fn twin(self) -> Half {
        Half {
            forward: !self.forward,
            ..self
        }
    }
}

/// 分けた面の 1 枚。
#[derive(Clone, Debug)]
pub struct Cell {
    pub sheet: SheetId,
    pub halves: Vec<Half>,
    /// 中の点
    pub inside: P3,
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub curve: Curve,
    pub range: (f64, f64),
    pub ends: [usize; 2],
}

/// 点と線の一覧。
#[derive(Default)]
pub struct Lines {
    pub nodes: Vec<P3>,
    pub pieces: Vec<Piece>,
    grid: HashMap<[i64; 3], Vec<usize>>,
    between: HashMap<[usize; 2], Vec<usize>>,
}

impl Lines {
    /// 点だけを引き継いだ、線の無い一覧。
    pub fn on(nodes: Vec<P3>) -> Lines {
        Lines {
            nodes,
            ..Lines::default()
        }
    }

    /// 位置 p の点。近く（`TOLERANCE`）に置いてあれば、それを使う。
    pub fn node(&mut self, p: P3) -> usize {
        const SIZE: f64 = 4.0 * TOLERANCE;
        let cell = |k: usize, by: f64| ((p[k] + by) / SIZE).floor() as i64;
        let near = [0, 1, 2].map(|k| [cell(k, -TOLERANCE), cell(k, TOLERANCE)]);
        for x in near[0][0]..=near[0][1] {
            for y in near[1][0]..=near[1][1] {
                for z in near[2][0]..=near[2][1] {
                    let there = self.grid.get(&[x, y, z]).into_iter().flatten();
                    if let Some(&n) = there
                        .into_iter()
                        .find(|&&n| distance(self.nodes[n], p) < TOLERANCE)
                    {
                        return n;
                    }
                }
            }
        }
        self.nodes.push(p);
        let n = self.nodes.len() - 1;
        self.grid
            .entry([cell(0, 0.0), cell(1, 0.0), cell(2, 0.0)])
            .or_default()
            .push(n);
        n
    }

    /// 線を置く。同じ線があれば、その番号と向きを返す。
    pub fn piece(&mut self, curve: &Curve, range: (f64, f64), ends: [usize; 2]) -> Half {
        let new = Piece {
            curve: curve.clone(),
            range,
            ends,
        };
        let [a, b] = ends;
        let there = self.between.entry([a.min(b), a.max(b)]).or_default();
        for &piece in there.iter() {
            let old = &self.pieces[piece];
            // 両端が同じなので、途中の点で見分ける
            if let Some(middle) = old.place(new.at(0.5)) {
                let forward = match a == b {
                    true => old.place(new.at(0.25)).is_some_and(|quarter| quarter < middle),
                    false => old.ends == ends,
                };
                return Half { piece, forward };
            }
        }
        let piece = self.pieces.len();
        there.push(piece);
        self.pieces.push(new);
        Half { piece, forward: true }
    }

    /// 別の番号の線が、同じ所を通っているか。
    pub fn overlap(&self, a: usize, b: usize) -> bool {
        let [p, q] = [a, b].map(|k| &self.pieces[k]);
        let sorted = |[m, n]: [usize; 2]| [m.min(n), m.max(n)];
        a != b && sorted(p.ends) == sorted(q.ends) && q.place(p.at(0.5)).is_some()
    }

    /// 片側の進む向きにそろえた縁と、両端の点の番号。
    pub fn span(&self, half: Half) -> (Span<'_>, [usize; 2]) {
        let Piece { curve, range, ends } = &self.pieces[half.piece];
        let (range, ends) = match half.forward {
            true => (*range, *ends),
            false => ((range.1, range.0), [ends[1], ends[0]]),
        };
        (Span::new(curve, range, ends.map(|n| self.nodes[n])), ends)
    }
}

impl Piece {
    fn at(&self, s: f64) -> P3 {
        self.curve.point(self.range.0 + (self.range.1 - self.range.0) * s)
    }

    /// 点 p が線の途中に乗っていれば、始まりからそこまでの量（パラメータの幅）。
    ///
    /// 同じ形の線でも、スプラインとロフトの切り口のように、進む速さが違うことがある。だから、割合ではなく位置で比べる。
    fn place(&self, p: P3) -> Option<f64> {
        let t = self.curve.parameter(p);
        let ahead = self.curve.ahead(self.range, t);
        let is_within = ahead > 0.0 && ahead < (self.range.1 - self.range.0).abs();
        (is_within && distance(self.curve.point(t), p) < JOINT).then_some(ahead)
    }
}

impl<'a> Board<'a> {
    pub fn new(solids: [&'a Body; 2]) -> Board<'a> {
        Board {
            scenes: solids.map(Scene::new),
            sheets: solids.map(|s| vec![Sheet::default(); s.faces().len()]),
            lines: Lines::default(),
        }
    }

    pub fn patch(&self, (solid, sheet): SheetId) -> &Patch<'a> {
        &self.scenes[solid].patches[sheet]
    }
}
