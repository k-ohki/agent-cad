//! 2D スケッチ: 要素 + 幾何拘束 + 寸法拘束（SPEC 3 章）。
//!
//! [`Sketch`] は保存できる「定義」だけを持ち、[`Sketch::solve`] のたびにソルバの系を組み立てる（系を持ち続けないので、
//! 元に戻す・保存・差分の再生成が単純になる）。点の座標は、定義であると同時にソルバの初期値でもある。
//!
//! [`ops`] の編集操作は定義を書き換えるだけで、求解はしない。呼ぶ側が続けて `solve` する。

mod constraints;
mod entities;
mod ops;

use std::collections::{BTreeMap, HashMap, HashSet};

use agentcad_core::bezier;
use agentcad_core::loops::{closed_loops, Loops};
use agentcad_core::system::System;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

pub use constraints::{find_type, is_dimension, Constraint};
pub use entities::{Align, Entity, Lettering, LineStyle};
pub use ops::{corner_lines, drawing, DrawOptions, Drawing, PatternKind, PointRef};

use crate::curves2::{distance, Curve, P2};
use crate::error::{fail, Error, Result};
use constraints::{equation, form_of, residual, Unknowns};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub entities: IndexMap<String, Entity>,
    pub constraints: IndexMap<String, Constraint>,
    /// 外形線でない要素の線の種類（図面の作図だけで使う。D115）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, LineStyle>,
    /// 最後に付けた ID の番号。
    seq: u64,
}

/// 求解と診断の結果。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Solved {
    /// "ok" / "inconsistent"
    pub status: &'static str,
    pub dof: usize,
    /// スケッチ全体の定義状態: "under" / "full" / "over"
    pub state: &'static str,
    pub redundant: Vec<String>,
    pub conflicting: Vec<String>,
    /// 要素ごとの定義状態（画面の色分け用）。
    pub entity_state: IndexMap<String, &'static str>,
}

struct Build {
    system: System,
    /// 要素 → 変数の番号（[`Unknowns`]）
    index: HashMap<String, usize>,
    /// 円弧の端点・楕円の軸の拘束の数。この後に、スケッチの拘束が並ぶ
    implicit: usize,
}

const MAX_ITERATIONS: usize = 80;

impl Sketch {
    // ------------------------------------------------------------ 作成
    fn add(&mut self, prefix: &str, entity: Entity) -> String {
        let id = self.next_id(prefix);
        self.entities.insert(id.clone(), entity);
        id
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}{}", self.seq)
    }

    /// 点の ID。座標なら点を作る。
    fn as_point(&mut self, p: &PointRef) -> String {
        match p {
            PointRef::Id(id) => id.clone(),
            PointRef::At(at) => self.point(*at),
        }
    }

    pub fn point(&mut self, [x, y]: P2) -> String {
        let (fixed, construction) = (false, false);
        self.add(
            "P",
            Entity::Point {
                x,
                y,
                fixed,
                construction,
            },
        )
    }

    pub fn line(&mut self, p1: impl Into<PointRef>, p2: impl Into<PointRef>, construction: bool) -> String {
        let (p1, p2) = (self.as_point(&p1.into()), self.as_point(&p2.into()));
        self.add("L", Entity::Line { p1, p2, construction })
    }

    pub fn circle(&mut self, center: impl Into<PointRef>, radius: f64, construction: bool) -> String {
        let center = self.as_point(&center.into());
        self.add(
            "C",
            Entity::Circle {
                center,
                radius,
                construction,
            },
        )
    }

    pub fn arc(
        &mut self,
        center: impl Into<PointRef>,
        start: impl Into<PointRef>,
        end: impl Into<PointRef>,
        construction: bool,
    ) -> String {
        let [center, start, end] = [center.into(), start.into(), end.into()].map(|p| self.as_point(&p));
        let radius = distance(self.xy(&center), self.xy(&start));
        let arc = Entity::Arc {
            center,
            start,
            end,
            radius,
            construction,
        };
        self.add("A", arc)
    }

    /// 点を順に通るスプライン。
    pub fn spline(&mut self, points: &[PointRef], closed: bool, construction: bool) -> String {
        let points = points.iter().map(|p| self.as_point(p)).collect();
        self.add(
            "S",
            Entity::Spline {
                points,
                closed,
                construction,
            },
        )
    }

    pub fn ellipse(
        &mut self,
        center: impl Into<PointRef>,
        major: impl Into<PointRef>,
        minor: impl Into<PointRef>,
        construction: bool,
    ) -> String {
        let [center, major, minor] = [center.into(), major.into(), minor.into()].map(|p| self.as_point(&p));
        self.add(
            "E",
            Entity::Ellipse {
                center,
                major,
                minor,
                construction,
            },
        )
    }

    pub fn text(&mut self, at: impl Into<PointRef>, lettering: Lettering, construction: bool) -> String {
        let at = self.as_point(&at.into());
        self.add(
            "T",
            Entity::Text {
                at,
                lettering,
                construction,
            },
        )
    }

    /// 拘束を付けて ID を返す。寸法の値を省くと、今の形の値になる。
    pub fn constrain(&mut self, kind: &str, refs: &[&str], value: Option<f64>) -> Result<String> {
        let refs = refs.iter().map(|r| r.to_string()).collect();
        let mut c = Constraint::new(kind, refs, value);
        form_of(self, &c)?; // 参照の検査
        if let Some(spec) = find_type(kind) {
            if let Some(branch) = spec.branch {
                branch(self, &mut c);
            }
            if let (Some(measure), None) = (spec.measure, c.value) {
                c.value = Some(measure(self, &c.refs));
            }
        }
        let id = self.next_id("K");
        self.constraints.insert(id.clone(), c);
        Ok(id)
    }

    /// 要素か拘束を消す。それを使っている要素・拘束も消す。
    pub fn delete(&mut self, id: &str) -> Result<()> {
        if self.constraints.shift_remove(id).is_some() {
            return Ok(());
        }
        self.entity(id)?;
        let doomed: HashSet<String> = self
            .entities
            .iter()
            .filter(|(k, e)| *k == id || e.points().contains(&id))
            .map(|(k, _)| k.clone())
            .collect();
        self.entities.retain(|k, _| !doomed.contains(k));
        self.styles.retain(|k, _| !doomed.contains(k));
        self.constraints
            .retain(|_, c| !c.refs.iter().any(|r| doomed.contains(r)));
        Ok(())
    }

    /// スケッチの原点（部品の原点の投影）にある固定点。無ければ作る（D29）。
    pub fn origin(&mut self) -> String {
        let at_origin = |e: &Entity| matches!(e, Entity::Point { x, y, fixed: true, .. } if x.abs() < 1e-12 && y.abs() < 1e-12);
        if let Some((id, _)) = self.entities.iter().find(|(_, e)| at_origin(e)) {
            return id.clone();
        }
        let origin = Entity::Point {
            x: 0.0,
            y: 0.0,
            fixed: true,
            construction: false,
        };
        self.add("P", origin)
    }

    pub fn style(&self, id: &str) -> LineStyle {
        self.styles.get(id).copied().unwrap_or_default()
    }

    pub fn set_style(&mut self, id: &str, style: LineStyle) {
        match style {
            LineStyle::Visible => self.styles.remove(id),
            style => self.styles.insert(id.into(), style),
        };
    }

    /// 写し `copy` を、元 `id` と同じ線の種類にする。
    fn copy_style(&mut self, id: &str, copy: &str) {
        self.set_style(copy, self.style(id));
    }

    // ------------------------------------------------------------ 形
    pub fn entity(&self, id: &str) -> Result<&Entity> {
        let found = self.entities.get(id);
        found.ok_or_else(|| Error(format!("要素 {id} がありません")))
    }

    /// 点の座標。`id` が点であることは、呼ぶ側で確かめておく。
    pub fn xy(&self, id: &str) -> P2 {
        match self.entities.get(id) {
            Some(&Entity::Point { x, y, .. }) => [x, y],
            _ => unreachable!("{id} は点ではありません"),
        }
    }

    pub fn move_point(&mut self, id: &str, to: P2) {
        if let Some(Entity::Point { x, y, .. }) = self.entities.get_mut(id) {
            [*x, *y] = to;
        }
    }

    /// 点・文字以外の、今の形の曲線。
    pub fn curve(&self, id: &str) -> Curve {
        match &self.entities[id] {
            Entity::Line { p1, p2, .. } => Curve::line(self.xy(p1), self.xy(p2)),
            Entity::Circle { center, radius, .. } => Curve::circle(self.xy(center), *radius),
            Entity::Arc {
                center, start, end, ..
            } => Curve::arc_through(self.xy(center), self.xy(start), self.xy(end), false),
            Entity::Spline { points, closed, .. } => {
                let points: Vec<P2> = points.iter().map(|p| self.xy(p)).collect();
                Curve::Spline(bezier::through(&points, *closed).into())
            }
            Entity::Ellipse {
                center, major, minor, ..
            } => {
                let [c, a, b] = [center, major, minor].map(|p| self.xy(p));
                let from = |p: P2| [p[0] - c[0], p[1] - c[1]];
                Curve::Spline(bezier::ellipse(c, from(a), from(b)).into())
            }
            Entity::Point { .. } | Entity::Text { .. } => unreachable!("{id} は曲線ではありません"),
        }
    }

    /// 要素の形の曲線。文字は輪郭のすべて、点は空。
    pub fn curves(&self, id: &str) -> Vec<Curve> {
        match &self.entities[id] {
            Entity::Point { .. } => vec![],
            Entity::Text { .. } => self.outlines(id).into_iter().flatten().collect(),
            _ => vec![self.curve(id)],
        }
    }

    /// 文字の輪郭（閉じた輪ごと）。文字でなければ空。
    pub fn outlines(&self, id: &str) -> Vec<Vec<Curve>> {
        let Entity::Text { at, lettering, .. } = &self.entities[id] else {
            return vec![];
        };
        let ([x, y], (sin, cos), h) = (
            self.xy(at),
            lettering.angle.to_radians().sin_cos(),
            lettering.height,
        );
        let place = |&[u, v]: &P2| [x + h * (u * cos - v * sin), y + h * (u * sin + v * cos)];
        let curve = |points: &Vec<P2>| match points[..] {
            [a, b] => Curve::line(place(&a), place(&b)),
            _ => Curve::Spline(points.iter().map(place).collect()),
        };
        let loops = lettering.outline.iter();
        loops.map(|l| l.iter().map(curve).collect()).collect()
    }

    /// 要素の形（線: 両端 / 円: 中心, r / 円弧: 中心, 始点, 終点）。on_edge の data と同じ並び。
    pub fn geometry(&self, id: &str) -> Vec<f64> {
        let e = &self.entities[id];
        let mut out: Vec<f64> = e.points().into_iter().flat_map(|p| self.xy(p)).collect();
        if let Entity::Circle { radius, .. } = e {
            out.push(*radius);
        }
        out
    }

    /// 要素の座標を `g`（[`Sketch::geometry`] の並び）にする（投影し直したときの初期値）。
    pub fn set_geometry(&mut self, id: &str, g: &[f64]) {
        let e = &self.entities[id];
        let (is_circle, points) = (matches!(e, Entity::Circle { .. }), e.points());
        let points: Vec<String> = points.into_iter().map(String::from).collect();
        for (p, at) in points.iter().zip(g.chunks_exact(2)) {
            self.move_point(p, [at[0], at[1]]);
        }
        let radius = match (is_circle, g) {
            (true, &[_, _, r]) => r,
            (false, &[cx, cy, sx, sy, ..]) => distance([cx, cy], [sx, sy]),
            _ => return,
        };
        self.entities[id].set_radius(radius);
    }

    // ------------------------------------------------------------ 求解
    fn build(&self) -> Result<Build> {
        let (mut system, mut index) = (System::new(), HashMap::with_capacity(self.entities.len()));
        for (id, e) in &self.entities {
            if let Entity::Point { x, y, fixed, .. } = *e {
                index.insert(id.clone(), system.add_param(x, fixed));
                system.add_param(y, fixed);
            }
        }
        for (id, e) in &self.entities {
            if let Some(radius) = e.radius() {
                index.insert(id.clone(), system.add_param(radius, false));
            }
        }
        let unknowns = Unknowns { sketch: self, index };
        let on_circle = residual("point_on_circle")?;
        for (id, e) in self.entities.iter().filter(|(_, e)| e.is_round()) {
            for end in e.ends().into_iter().flatten() {
                let variables = [&unknowns.point(end)[..], &unknowns.shape(id)].concat();
                system.add(on_circle, variables, Vec::new());
            }
        }
        let square = residual("perpendicular")?;
        for e in self.entities.values() {
            if let Entity::Ellipse {
                center, major, minor, ..
            } = e
            {
                let [c, a, b] = [center, major, minor].map(|p| unknowns.point(p));
                system.add(square, [&c[..], &a, &c, &b].concat(), Vec::new());
            }
        }
        let implicit = system.n_constraints();
        for c in self.constraints.values().filter(|c| !c.driven) {
            let (kind, variables, constants) = equation(&unknowns, c)?;
            system.add(kind, variables, constants);
        }
        Ok(Build {
            system,
            index: unknowns.index,
            implicit,
        })
    }

    /// 拘束を解いて形を更新する。解けなければ形を変えない。
    pub fn solve(&mut self) -> Result<Solved> {
        let mut b = self.build()?;
        let start = b.system.x.clone();
        let ok = b.system.follow(MAX_ITERATIONS).ok;
        if ok {
            self.write_back(&b);
        } else {
            b.system.x = start;
        }
        self.measure_driven();
        Ok(self.diagnosed(b, ok))
    }

    /// 参照寸法の値を、今の形に合わせる。
    fn measure_driven(&mut self) {
        let measured = self.constraints.iter().filter(|(_, c)| c.driven);
        let measured =
            measured.filter_map(|(id, c)| Some((id.clone(), find_type(&c.kind)?.measure?(self, &c.refs))));
        for (id, value) in measured.collect::<Vec<_>>() {
            self.constraints[&id].value = Some(value);
        }
    }

    /// 点・円の半径を目標へ引っ張る（点のドラッグ、線の平行移動、円の大きさの変更）。
    pub fn drag(&mut self, points: &[(String, P2)], radii: &[(String, f64)]) -> Result<()> {
        self.dragged(points, radii).map(|_| ())
    }

    /// 引っ張ってから診断もする（時間がかかるので、マウスの移動ごとには呼ばない）。
    pub fn drag_and_diagnose(&mut self, points: &[(String, P2)], radii: &[(String, f64)]) -> Result<Solved> {
        let (b, ok) = self.dragged(points, radii)?;
        Ok(self.diagnosed(b, ok))
    }

    fn dragged(&mut self, points: &[(String, P2)], radii: &[(String, f64)]) -> Result<(Build, bool)> {
        let mut b = self.build()?;
        let mut targets = BTreeMap::new();
        for (id, at) in points {
            if !self.entity(id)?.is_point() {
                fail!("{id} は点ではありません");
            }
            let i = b.index[id];
            targets.extend([(i, at[0]), (i + 1, at[1])]);
        }
        for (id, radius) in radii {
            if !self.entity(id)?.is_round() {
                fail!("{id} は円・円弧ではありません");
            }
            targets.insert(b.index[id], *radius);
        }
        let ok = b.system.drag(&targets, MAX_ITERATIONS).ok;
        self.write_back(&b);
        self.measure_driven();
        Ok((b, ok))
    }

    fn write_back(&mut self, b: &Build) {
        for (id, e) in &mut self.entities {
            let i = b.index.get(id).copied();
            match (e, i) {
                (Entity::Point { x, y, .. }, Some(i)) => [*x, *y] = [b.system.x[i], b.system.x[i + 1]],
                (e, Some(i)) => e.set_radius(b.system.x[i]),
                _ => {}
            }
        }
    }

    fn diagnosed(&self, mut b: Build, ok: bool) -> Solved {
        let found = b.system.diagnose();
        let free: HashSet<usize> = found.free_params.iter().copied().collect();
        let is_free = |id: &str, e: &Entity| {
            let point = |p: &str| free.contains(&b.index[p]) || free.contains(&(b.index[p] + 1));
            match e {
                Entity::Point { .. } => point(id),
                _ => e.points().into_iter().any(point) || (e.is_round() && free.contains(&b.index[id])),
            }
        };
        let mut entity_state: IndexMap<String, &'static str> = self
            .entities
            .iter()
            .map(|(id, e)| (id.clone(), if is_free(id, e) { "under" } else { "full" }))
            .collect();
        let driving: Vec<&String> = self
            .constraints
            .iter()
            .filter(|(_, c)| !c.driven)
            .map(|(id, _)| id)
            .collect();
        let explicit = |numbers: &[usize]| -> Vec<String> {
            let mine = numbers.iter().filter_map(|i| i.checked_sub(b.implicit));
            mine.filter_map(|i| driving.get(i).map(|id| (*id).clone()))
                .collect()
        };
        let (redundant, conflicting) = (explicit(&found.redundant), explicit(&found.conflicting));
        for id in redundant.iter().chain(&conflicting) {
            for r in &self.constraints[id].refs {
                entity_state.insert(r.clone(), "over");
            }
        }
        Solved {
            status: if ok { "ok" } else { "inconsistent" },
            dof: found.dof,
            state: found.state(),
            redundant,
            conflicting,
            entity_state,
        }
    }

    // ------------------------------------------------------------ 輪郭
    /// 作図線でない要素がつくる閉じた輪（押し出し用）。円・楕円・閉じたスプライン・文字は 1 つで 1 つ。
    pub fn profiles(&self) -> Vec<Vec<String>> {
        let circles = self
            .entities
            .iter()
            .filter(|(_, e)| !e.construction() && !e.is_point() && e.ends().is_none())
            .map(|(id, _)| vec![id.clone()]);
        let (ids, loops) = self.closed_chains();
        let named = |l: &Vec<usize>| l.iter().map(|&i| ids[i].clone()).collect();
        circles.chain(loops.closed.iter().map(named)).collect()
    }

    /// 枝分かれのせいで、どこが輪郭か決められない要素。
    pub fn tangled(&self) -> Vec<String> {
        let (ids, loops) = self.closed_chains();
        loops.tangled.iter().map(|&i| ids[i].clone()).collect()
    }

    /// 作図線でない、端のある要素の名前と、そのつながり（要素は名前の列の番号）。
    fn closed_chains(&self) -> (Vec<&String>, Loops) {
        const TOLERANCE: f64 = 1e-6;
        let (ids, ends): (Vec<&String>, Vec<(P2, P2)>) = self
            .entities
            .iter()
            .filter(|(_, e)| !e.construction())
            .filter_map(|(id, e)| e.ends().map(|[a, b]| (id, (self.xy(a), self.xy(b)))))
            .unzip();
        let loops = closed_loops(&ends, TOLERANCE, |i, t| self.curve(ids[i]).point_at(t));
        (ids, loops)
    }

    // ------------------------------------------------------------ 保存
    /// 保存した定義から。
    pub fn from_value(value: serde_json::Value) -> Result<Sketch> {
        let sketch: Sketch =
            serde_json::from_value(value).map_err(|e| Error(format!("スケッチの定義が読めません: {e}")))?;
        sketch.check()?;
        Ok(sketch)
    }

    /// 壊れた参照があれば断る（以後は、要素の点が必ずあるものとして扱う）。
    pub fn check(&self) -> Result<()> {
        for (id, e) in &self.entities {
            for p in e.points() {
                if !self.entities.get(p).is_some_and(Entity::is_point) {
                    fail!("スケッチの定義が読めません: {id} の点 {p} がありません");
                }
            }
            let sound = match e {
                Entity::Spline { points, closed, .. } => points.len() >= if *closed { 3 } else { 2 },
                Entity::Text { lettering, .. } => {
                    let curves = |l: &Vec<Vec<P2>>| {
                        !l.is_empty()
                            && l.iter()
                                .all(|c| c.len() == 2 || (c.len() >= 4 && c.len() % 3 == 1))
                    };
                    lettering.outline.iter().all(curves)
                }
                _ => true,
            };
            if !sound {
                fail!("スケッチの定義が読めません: {id} の点の数が合いません");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
