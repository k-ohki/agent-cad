//! 近い点を同じ点とみなして番号を振る。

use std::collections::HashMap;

pub type P2 = [f64; 2];

/// 点に、出てきた順の番号を振る。近い点が既にあれば、そのうち番号の小さいものを使う。
/// 点は幅 `tol` の格子に入れ、まわりのマスだけを調べる。
pub struct Nodes<F: Fn(P2, P2) -> bool> {
    pub points: Vec<P2>,
    same: F,
    cell: f64,
    grid: HashMap<[i64; 2], Vec<usize>>,
}

impl<F: Fn(P2, P2) -> bool> Nodes<F> {
    /// same は、同じ点とみなすか。x・y のどちらかが tol より離れていれば必ず false になるもの。
    pub fn new(tol: f64, same: F) -> Self {
        Self {
            points: Vec::new(),
            same,
            cell: tol * (1.0 + 1e-9),
            grid: HashMap::new(),
        }
    }

    pub fn number(&mut self, p: P2) -> usize {
        let [x, y] = p.map(|v| (v / self.cell).floor() as i64);
        let near = (-1..=1).flat_map(|i| (-1..=1).map(move |j| [x + i, y + j]));
        let found = near
            .filter_map(|key| self.grid.get(&key))
            .flatten()
            .copied()
            .filter(|&i| (self.same)(p, self.points[i]))
            .min();
        found.unwrap_or_else(|| {
            self.points.push(p);
            self.grid.entry([x, y]).or_default().push(self.points.len() - 1);
            self.points.len() - 1
        })
    }
}
