//! スケッチのフィーチャー。スケッチの外への参照（external.rs）と、モデルのエッジの投影を、再生成のたびに合わせ直す。

use std::collections::{BTreeSet, HashMap};

use agentcad_core::polyline::fit_edge;
use serde::{Deserialize, Serialize};

use super::external::external_geometry;
use crate::curves2::P2;
use crate::error::{fail, Error, Result};
use crate::expr::evaluate;
use crate::geom::{same_end, OtherEnd, Plane};
use crate::kernel::profile::{Loop, Profile, Segment, SegmentKind};
use crate::naming::Topo;
use crate::part::context::{Context, Data, Output, SketchData};
use crate::part::feature::{Behavior, Info, PlaneRef};
use crate::sketch::{Constraint, Entity, Sketch};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchFeature {
    pub plane: PlaneRef,
    pub sketch: Sketch,
    /// 3D 表示。`None` = 自動（どのフィーチャーにも使われていなければ表示）。
    #[serde(default)]
    pub visible: Option<bool>,
}

fn is_external(c: &Constraint) -> bool {
    matches!(c.kind.as_str(), "ext_point" | "ext_line")
}

/// 投影したエッジの形: ("line", [x1,y1,x2,y2]) / ("circle", [cx,cy,r]) / ("arc", [cx,cy,sx,sy,ex,ey])。
pub fn projected_edge(ctx: &Context, edge: &str, plane: &Plane) -> Result<(&'static str, Vec<f64>)> {
    let segments: Vec<[P2; 2]> = ctx
        .edge_segments(edge)?
        .iter()
        .map(|s| s.map(|p| plane.to_local(p)))
        .collect();
    fit_edge(&segments).map_err(Error::new)
}

impl SketchFeature {
    pub fn on(plane: PlaneRef) -> SketchFeature {
        SketchFeature {
            plane,
            sketch: Sketch::default(),
            visible: None,
        }
    }

    /// スケッチの寸法の式を評価する。同じスケッチの、もう決まっている寸法も `<ID>.<名前>` で参照できる。
    pub(in crate::part) fn apply_exprs(
        &mut self,
        id: &str,
        lookup: &mut dyn FnMut(&str) -> Result<f64>,
    ) -> Result<()> {
        let constraints = &mut self.sketch.constraints;
        let mut own: HashMap<String, f64> = constraints
            .iter()
            .filter(|(_, c)| c.expr.is_none())
            .filter_map(|(k, c)| Some((k.clone(), c.value?)))
            .collect();
        for (key, c) in constraints {
            let Some(text) = &c.expr else { continue };
            let value = evaluate(text, &mut |name| match name
                .strip_prefix(id)
                .and_then(|rest| rest.strip_prefix('.'))
            {
                Some(dim) => match own.get(dim) {
                    Some(&value) => Ok(value),
                    None => fail!("{name} は未定義か、まだ決まっていません（循環・後方参照）"),
                },
                None => lookup(name),
            })?;
            c.value = Some(value);
            own.insert(key.clone(), value);
        }
        Ok(())
    }

    /// 投影した要素（on_edge）を、今のモデルのエッジに合わせ直す（一般的な 3D CAD の「エッジ上」）。
    /// ほかのスケッチへの参照も、参照先の今の位置に合わせ直す。見つからない・形が変わったときは、前の位置のまま警告する。
    pub fn update_projections(&mut self, ctx: &Context, plane: &Plane) {
        for c in self.sketch.constraints.values_mut().filter(|c| is_external(c)) {
            let Some(source) = c.source.as_ref().filter(|s| !s.is_empty()) else {
                continue;
            };
            let near = match c.data.as_deref() {
                Some(&[u, v, ..]) => Some(([u, v], c.other)),
                _ => None,
            };
            match external_geometry(ctx, source, plane, &c.kind, near) {
                Ok((data, other)) => (c.data, c.other) = (Some(data), other),
                Err(e) => ctx.note(format!("参照先 {source} を使えません（前の位置のまま）: {e}")),
            }
        }
        let projected: Vec<(String, String, String)> = self
            .sketch
            .constraints
            .iter()
            .filter(|(_, c)| c.kind == "on_edge")
            .filter_map(|(id, c)| Some((id.clone(), c.refs.first()?.clone(), c.source.clone()?)))
            .filter(|(_, _, source)| !source.is_empty())
            .collect();
        for (id, entity, source) in projected {
            let (kind, mut shape) = match projected_edge(ctx, &source, plane) {
                Ok(found) => found,
                Err(e) => {
                    ctx.note(format!(
                        "投影元のエッジ {source} を使えません（前の位置のまま）: {e}"
                    ));
                    continue;
                }
            };
            let Some(want) = self.sketch.entities.get(&entity).map(Entity::type_name) else {
                continue;
            };
            if kind != want {
                ctx.note(format!(
                    "投影元のエッジ {source} の形が変わりました（{want} → {kind}）"
                ));
                continue;
            }
            if let (&[ax, ay, bx, by], "line") = (shape.as_slice(), kind) {
                // 端点の向きは今の要素に合わせる
                let old = self.sketch.geometry(&entity);
                let far = OtherEnd(Some([old[2], old[3]]));
                let (start, end) = same_end([[ax, ay], [bx, by]], [old[0], old[1]], far);
                shape = [start, end].concat();
            }
            self.sketch.set_geometry(&entity, &shape);
            self.sketch.constraints[&id].data = Some(shape);
        }
    }

    /// 覚えている面・エッジの名前を書き換える（[`Feature::rename_references`]）。
    ///
    /// [`Feature::rename_references`]: crate::part::feature::Feature
    pub(in crate::part) fn rename_references(&mut self, rename: impl Fn(Topo, &str) -> Option<String>) {
        if let PlaneRef::Face(name) = &mut self.plane {
            *name = rename(Topo::Face, name).unwrap_or_else(|| name.clone());
        }
        for c in self.sketch.constraints.values_mut() {
            let Some(source) = &c.source else { continue };
            let new = if c.kind == "on_edge" {
                rename(Topo::Edge, source)
            } else {
                super::external::renamed_edge(source, |edge| rename(Topo::Edge, edge))
            };
            c.source = new.or_else(|| c.source.take());
        }
    }

    /// 輪郭の組（[`Sketch::profiles`]）→ 座標つきの輪。文字は、輪郭の輪ごと。
    pub(crate) fn loops(&self) -> Vec<Loop> {
        let mut out = Vec::new();
        for ids in self.sketch.profiles() {
            match ids.as_slice() {
                [id] if matches!(self.sketch.entities[id], Entity::Text { .. }) => {
                    let outlines = self.sketch.outlines(id).into_iter();
                    out.extend(
                        outlines.map(|l| l.iter().map(|c| Segment::of_curve(id, c)).collect::<Loop>()),
                    );
                }
                ids => out.push(ids.iter().filter_map(|e| self.segment(e)).collect()),
            }
        }
        out
    }

    /// 要素を、断面・経路の要素（座標つき）にする。点・文字は `None`。
    pub fn segment(&self, id: &str) -> Option<Segment> {
        let entity = self.sketch.entities.get(id)?;
        let kind = match entity {
            Entity::Point { .. } | Entity::Text { .. } => return None,
            Entity::Spline { .. } | Entity::Ellipse { .. } => {
                return Some(Segment::of_curve(id, &self.sketch.curve(id)));
            }
            Entity::Line { .. } => SegmentKind::Line,
            Entity::Arc { .. } => SegmentKind::Arc,
            Entity::Circle { radius, .. } => SegmentKind::Circle { radius: *radius },
        };
        Some(Segment {
            kind,
            tag: id.into(),
            points: entity.points().into_iter().map(|p| self.sketch.xy(p)).collect(),
        })
    }
}

impl Behavior for SketchFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            makes_body: false,
            ..Info::new("スケッチ", "Sketch")
        };
        &INFO
    }

    fn dims(&self) -> Vec<(&str, f64)> {
        let constraints = self.sketch.constraints.iter();
        constraints
            .filter_map(|(id, c)| Some((id.as_str(), c.value?)))
            .collect()
    }

    fn dim_mut(&mut self, key: &str) -> Option<&mut f64> {
        self.sketch.constraints.get_mut(key)?.value.as_mut()
    }

    /// 面の上のスケッチか、モデルのエッジを投影しているときだけ、ボディに依存する。
    fn uses_body(&self) -> bool {
        let on_model = |c: &Constraint| {
            let edge = c.source.as_deref().is_some_and(|s| s.starts_with("edge:"));
            c.kind == "on_edge" || (is_external(c) && edge)
        };
        self.plane.is_face() || self.sketch.constraints.values().any(on_model)
    }

    fn deps(&self) -> BTreeSet<&str> {
        let external = self.sketch.constraints.values().filter(|c| is_external(c));
        let sources = external
            .filter_map(|c| c.source.as_deref())
            .filter(|s| !s.is_empty());
        let sketches = sources.filter_map(|s| super::external::ExternalRef::parse(s).sketch);
        sketches.chain(self.plane.feature()).collect()
    }

    fn build(&mut self, _id: &str, ctx: &Context) -> Result<Output> {
        let plane = ctx.plane(&self.plane)?;
        self.update_projections(ctx, &plane);
        let solve = self.sketch.solve()?;
        if solve.status != "ok" {
            fail!("スケッチが解けません（矛盾: {}）", solve.conflicting.join(", "));
        }
        let loops = self.loops();
        let tangled = self.sketch.tangled();
        if !loops.is_empty() && !tangled.is_empty() {
            ctx.note(format!(
                "線が枝分かれしていて、輪郭に使えない要素があります: {}",
                tangled.join(", ")
            ));
        }
        let warning = match solve.state {
            "full" => None,
            "under" => Some("スケッチが未定義です".into()),
            _ => Some("過剰定義".into()),
        };
        let axis = |(id, e): (&String, &Entity)| match e {
            Entity::Line {
                p1,
                p2,
                construction: true,
            } => Some((id.clone(), [self.sketch.xy(p1), self.sketch.xy(p2)])),
            _ => None,
        };
        let data = SketchData {
            profile: Profile { plane, loops },
            axes: self.sketch.entities.iter().filter_map(axis).collect(),
            solve,
        };
        Ok(Output {
            warning,
            ..Output::data(Data::Sketch(Box::new(data)))
        })
    }
}
