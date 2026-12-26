//! 3D スケッチ: 空間の点と線。
//!
//! 形を決めるのは、線の向き（X・Y・Z に沿う）、点が線の上にあること、原点への固定、寸法の 4 つ。向きの決まりは、
//! 点の座標を同じ変数にまとめて表す。だから閉じた四角の 4 辺が全部 X か Y に沿っていても、決まりの重なりは起きない。

use std::collections::BTreeMap;

use agentcad_core::kinds;
use agentcad_core::system::System;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{add, dot, norm, scale, sub, Axis, Result, P3, SAME};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub at: P3,
    /// 動かない（原点に付けた点）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// 2 点の間の寸法。`axis` があれば、その向きに測る（`between[1]` のほうが大きい側）。無ければ、まっすぐの長さ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dim {
    pub between: [String; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Axis>,
    pub value: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wire {
    pub points: IndexMap<String, Point>,
    pub lines: IndexMap<String, [String; 2]>,
    /// 軸に沿う線
    pub along: IndexMap<String, Axis>,
    /// 線の途中に乗っている点
    pub on: IndexMap<String, String>,
    pub dims: IndexMap<String, Dim>,
}

/// 描くときに指した所: 今ある点か、新しい点（`on` の線の上なら、その線に乗せる）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spot {
    pub point: Option<String>,
    pub at: Option<P3>,
    pub on: Option<String>,
}

/// 形の決まり具合。
#[derive(Clone, Debug, PartialEq)]
pub struct Freedom {
    /// 残りの自由度
    pub dof: usize,
    /// まだ動く点
    pub loose: Vec<String>,
}

const STEPS: usize = 80;

struct Built {
    system: System,
    /// 点の番号 × 3 + 軸 → 変数
    var: Vec<usize>,
    /// 寸法の始まりの番号
    dims: usize,
}

/// 空いている名前（L1, L2, …）。
fn fresh<T>(map: &IndexMap<String, T>, head: &str) -> String {
    let used = map
        .keys()
        .filter_map(|k| k.strip_prefix(head)?.parse::<u64>().ok());
    format!("{head}{}", used.max().unwrap_or(0) + 1)
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

impl Wire {
    /// 読んだ定義の中で、名前の相手が全部あるか。
    pub fn check(&self) -> Result<()> {
        let point = |id: &String| self.points.contains_key(id);
        let line = |id: &String| self.lines.contains_key(id);
        let is_whole = self.lines.values().flatten().all(point)
            && self.along.keys().all(line)
            && self.on.iter().all(|(p, l)| point(p) && line(l))
            && self.dims.values().flat_map(|d| &d.between).all(point);
        match is_whole {
            true => Ok(()),
            false => Err("3D スケッチの定義に、無い点か線を指すものがあります".into()),
        }
    }

    fn at(&self, id: &str) -> Result<P3> {
        let found = self.points.get(id).map(|p| p.at);
        found.ok_or_else(|| format!("点 {id} がありません"))
    }

    fn ends(&self, line: &str) -> Result<[P3; 2]> {
        let [a, b] = self
            .lines
            .get(line)
            .ok_or_else(|| format!("線 {line} がありません"))?;
        Ok([self.at(a)?, self.at(b)?])
    }

    // ------------------------------------------------------------ 解く
    fn build(&self) -> Result<Built> {
        let index = |id: &String| {
            let i = self.points.get_index_of(id);
            i.ok_or_else(|| format!("点 {id} がありません"))
        };
        let mut parent: Vec<usize> = (0..3 * self.points.len()).collect();
        let mut join = |a: usize, b: usize| {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a.max(b)] = a.min(b);
        };
        for (id, axis) in &self.along {
            let [a, b] = &self.lines[id];
            let (a, b) = (index(a)?, index(b)?);
            (0..3)
                .filter(|k| *k != axis.index())
                .for_each(|k| join(3 * a + k, 3 * b + k));
        }
        for (point, line) in &self.on {
            if let Some(axis) = self.along.get(line) {
                let (p, a) = (index(point)?, index(&self.lines[line][0])?);
                (0..3)
                    .filter(|k| *k != axis.index())
                    .for_each(|k| join(3 * p + k, 3 * a + k));
            }
        }
        let mut system = System::new();
        let coordinate = |i: usize| self.points[i / 3].at[i % 3];
        let mut of: BTreeMap<usize, usize> = BTreeMap::new();
        let mut fixed: BTreeMap<usize, f64> = BTreeMap::new();
        for i in 0..parent.len() {
            if self.points[i / 3].fixed {
                fixed.insert(root(&mut parent, i), coordinate(i));
            }
        }
        let var: Vec<usize> = (0..parent.len())
            .map(|i| {
                let r = root(&mut parent, i);
                *of.entry(r).or_insert_with(|| match fixed.get(&r) {
                    Some(&v) => system.add_param(v, true),
                    None => system.add_param(coordinate(r), false),
                })
            })
            .collect();
        let kind = |name: &str| kinds::find(name).ok_or_else(|| format!("式 {name} がありません"));
        let whole = |p: usize| [var[3 * p], var[3 * p + 1], var[3 * p + 2]];
        for (point, line) in &self.on {
            if !self.along.contains_key(line) {
                let [a, b] = &self.lines[line];
                let of = [index(point)?, index(a)?, index(b)?].map(whole).concat();
                system.add(kind("space.on_line")?, of, vec![]);
            }
        }
        let dims = system.n_constraints();
        for (id, d) in &self.dims {
            if !(d.value.is_finite() && d.value > 0.0) {
                return Err(format!("寸法 {id} は、正の値にしてください"));
            }
            let [a, b] = [index(&d.between[0])?, index(&d.between[1])?];
            match d.axis {
                Some(axis) => {
                    let [a, b] = [a, b].map(|p| var[3 * p + axis.index()]);
                    system.add(kind("param_diff")?, vec![b, a], vec![d.value]);
                }
                None => {
                    system.add(
                        kind("space.distance")?,
                        [whole(a), whole(b)].concat(),
                        vec![d.value],
                    );
                }
            }
        }
        Ok(Built { system, var, dims })
    }

    fn write_back(&mut self, b: &Built) {
        for (i, p) in self.points.values_mut().enumerate() {
            p.at = [0, 1, 2].map(|k| b.system.x[b.var[3 * i + k]]);
        }
    }

    /// 決まりと寸法のとおりに、点を動かす。できなければ、何も変えない。
    pub fn solve(&mut self) -> Result<()> {
        let mut b = self.build()?;
        if !b.system.follow(STEPS).ok {
            return Err("寸法どおりの形になりません（寸法と、線の向きの決まりを見直してください）".into());
        }
        let before = self.clone();
        self.write_back(&b);
        for id in self.lines.keys() {
            let [p, q] = self.ends(id)?;
            if norm(sub(p, q)) < SAME {
                let text = format!("線 {id} の長さが 0 になります");
                *self = before;
                return Err(text);
            }
        }
        Ok(())
    }

    pub fn freedom(&self) -> Result<Freedom> {
        let mut b = self.build()?;
        let found = b.system.diagnose();
        let moves = |i: usize| (0..3).any(|k| found.free_params.contains(&b.var[3 * i + k]));
        let loose = self.points.keys().enumerate().filter(|(i, _)| moves(*i));
        Ok(Freedom {
            dof: found.dof,
            loose: loose.map(|(_, id)| id.clone()).collect(),
        })
    }

    /// 点を `to` へ引っ張る。決まりと寸法が許す向きにだけ動く。
    pub fn drag(&mut self, point: &str, to: P3) -> Result<()> {
        let i = self.points.get_index_of(point);
        let i = i.ok_or_else(|| format!("点 {point} がありません"))?;
        let mut b = self.build()?;
        let targets = (0..3).map(|k| (b.var[3 * i + k], to[k]));
        let targets: BTreeMap<usize, f64> = targets.filter(|(v, _)| !b.system.fixed[*v]).collect();
        if !targets.is_empty() && b.system.drag(&targets, STEPS).ok {
            self.write_back(&b);
        }
        Ok(())
    }

    // ------------------------------------------------------------ 描く
    /// 指した所の点の ID（無ければ作る）。
    fn point(&mut self, spot: &Spot) -> Result<String> {
        if let Some(id) = &spot.point {
            return self.at(id).map(|_| id.clone());
        }
        let Some(at) = spot.at.filter(|p| p.iter().all(|v| v.is_finite())) else {
            return Err("点の位置がありません".into());
        };
        let near = |p: P3| norm(sub(p, at)) < SAME;
        if let Some((id, _)) = self.points.iter().find(|(_, p)| near(p.at)) {
            return Ok(id.clone());
        }
        let id = fresh(&self.points, "P");
        if let Some(line) = &spot.on {
            let [a, b] = self.ends(line)?;
            let run = sub(b, a);
            let t = dot(sub(at, a), run) / dot(run, run);
            if !(0.0..=1.0).contains(&t) || !near(add(a, scale(run, t))) {
                return Err(format!("点が線 {line} の上にありません"));
            }
            self.on.insert(id.clone(), line.clone());
        }
        let fixed = norm(at) < SAME;
        self.points.insert(id.clone(), Point { at, fixed });
        Ok(id)
    }

    /// 線を引く。`axis` があり、その向きなら、軸に沿う決まりを付ける。
    pub fn draw(&mut self, from: &Spot, to: &Spot, axis: Option<Axis>) -> Result<String> {
        let ends = [self.point(from)?, self.point(to)?];
        let [a, b] = [self.at(&ends[0])?, self.at(&ends[1])?];
        if ends[0] == ends[1] {
            return Err("線の長さがありません".into());
        }
        let is_there = |l: &[String; 2]| l.iter().all(|p| ends.contains(p));
        if let Some((id, _)) = self.lines.iter().find(|(_, l)| is_there(l)) {
            return Err(format!("同じ所に、線 {id} があります"));
        }
        let id = fresh(&self.lines, "L");
        self.lines.insert(id.clone(), ends);
        if let Some(axis) = axis {
            let off = (0..3).filter(|k| *k != axis.index()).map(|k| (b[k] - a[k]).abs());
            if off.fold(0.0, f64::max) < SAME {
                self.along.insert(id.clone(), axis);
            }
        }
        Ok(id)
    }

    /// 2 点の間に寸法を付ける。値を省くと、今の長さ。もう決まっている所なら `None`（何も変えない）。
    pub fn measure(
        &mut self,
        between: [String; 2],
        axis: Option<Axis>,
        value: Option<f64>,
    ) -> Result<Option<String>> {
        let [a, b] = [self.at(&between[0])?, self.at(&between[1])?];
        let (between, now) = match axis {
            None => (between, norm(sub(b, a))),
            Some(k) if b[k.index()] < a[k.index()] => {
                let [p, q] = between;
                ([q, p], a[k.index()] - b[k.index()])
            }
            Some(k) => (between, b[k.index()] - a[k.index()]),
        };
        if now < SAME {
            return Err("その向きには、間の長さがありません".into());
        }
        let mut next = self.clone();
        let id = fresh(&next.dims, "D");
        let dim = Dim {
            between,
            axis,
            value: now,
        };
        next.dims.insert(id.clone(), dim);
        let mut b = next.build()?;
        let last = b.dims + next.dims.len() - 1;
        if b.system.diagnose().redundant.contains(&last) {
            return Ok(None);
        }
        if let (Some(value), Some(d)) = (value, next.dims.get_mut(&id)) {
            d.value = value;
        }
        next.solve()?;
        *self = next;
        Ok(Some(id))
    }

    /// 幅・高さ・奥行の箱の 12 本と、3 つの寸法。`at` は、座標のいちばん小さい角。
    pub fn draw_box(&mut self, at: P3, size: P3) -> Result<()> {
        if !size.iter().all(|v| v.is_finite() && *v > SAME) {
            return Err("箱の幅・高さ・奥行は、正の値にしてください".into());
        }
        let mut next = self.clone();
        let corner = |n: usize| Spot {
            at: Some([0, 1, 2].map(|k| at[k] + size[k] * f64::from((n >> k & 1) as u32))),
            ..Spot::default()
        };
        // 床の四角、天井の四角、支柱の順
        let floor = [0, 1, 5, 4];
        let ring = |up: usize| (0..4).map(move |i| (floor[i] + up, floor[(i + 1) % 4] + up));
        let posts = floor.into_iter().map(|n| (n, n + 2));
        for (a, b) in ring(0).chain(ring(2)).chain(posts) {
            let (a, b) = (a.min(b), a.max(b));
            let axis = Axis::ALL[(a ^ b).trailing_zeros() as usize];
            let ends = [next.point(&corner(a))?, next.point(&corner(b))?];
            let is_there = |l: &[String; 2]| l.iter().all(|p| ends.contains(p));
            if !next.lines.values().any(is_there) {
                next.draw(&corner(a), &corner(b), Some(axis))?;
            }
        }
        for (k, axis) in Axis::ALL.into_iter().enumerate() {
            let ends = [next.point(&corner(0))?, next.point(&corner(1 << k))?];
            next.measure(ends, Some(axis), None)?;
        }
        *self = next;
        Ok(())
    }

    /// 線の向きの決まりを付ける・外す（`None`）。
    pub fn align(&mut self, line: &str, axis: Option<Axis>) -> Result<()> {
        let [a, b] = self.ends(line)?;
        let mut next = self.clone();
        match axis {
            Some(axis) if (b[axis.index()] - a[axis.index()]).abs() < SAME => {
                return Err("その向きには、線の長さがありません".into());
            }
            Some(axis) => drop(next.along.insert(line.into(), axis)),
            None => drop(next.along.shift_remove(line)),
        }
        next.solve()?;
        *self = next;
        Ok(())
    }

    /// 線・点・寸法を消す。点を消すと、その点の線も消える。線の無くなった点は残さない。
    pub fn remove(&mut self, ids: &[String]) -> Result<()> {
        let is_known = |id: &&String| {
            self.points.contains_key(*id) || self.lines.contains_key(*id) || self.dims.contains_key(*id)
        };
        if let Some(id) = ids.iter().find(|id| !is_known(id)) {
            return Err(format!("{id} がありません"));
        }
        self.lines
            .retain(|id, ends| !ids.contains(id) && !ends.iter().any(|p| ids.contains(p)));
        let lines = &self.lines;
        self.points
            .retain(|id, _| lines.values().flatten().any(|p| p == id));
        let points = &self.points;
        self.along.retain(|l, _| lines.contains_key(l));
        self.on
            .retain(|p, l| points.contains_key(p) && lines.contains_key(l));
        self.dims
            .retain(|id, d| !ids.contains(id) && d.between.iter().all(|p| points.contains_key(p)));
        Ok(())
    }
}
