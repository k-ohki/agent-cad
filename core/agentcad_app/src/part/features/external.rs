//! スケッチの外への参照（D52・D54）: ほかのスケッチの点・線と、モデルのエッジを、スケッチ平面に投影する。
//!
//! 参照の書式（拘束 ext_point / ext_line の source）:
//! - `スケッチID:点ID` / `スケッチID:線ID`（線の上）/ `スケッチID:線ID@mid`（線の中点）
//! - `edge:エッジ名`（モデルの直線エッジの上）/ `edge:エッジ名@vertex|mid|center`（端点 / 中点 / 円・円弧の中心）

use agentcad_core::polyline::{chain, fit_circle, is_closed, is_straight};

use crate::curves2::{distance, P2};
use crate::error::{fail, Error, Result};
use crate::geom::{polyline_midpoint, Plane, P3};
use crate::part::context::Context;
use crate::sketch::Entity;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExternalRef<'a> {
    pub source: &'a str,
    /// 参照先のスケッチ。`None` ならモデルのエッジ。
    pub sketch: Option<&'a str>,
    /// 要素の ID / エッジの永続名。
    pub name: &'a str,
    /// 要素のどこか（"" は要素そのもの）。
    pub at: &'a str,
}

impl<'a> ExternalRef<'a> {
    pub fn parse(source: &'a str) -> ExternalRef<'a> {
        let (base, at) = source.split_once('@').unwrap_or((source, ""));
        let (head, name) = base.split_once(':').unwrap_or((base, ""));
        ExternalRef {
            source,
            sketch: (head != "edge").then_some(head),
            name,
            at,
        }
    }

    /// 拘束の種類: 点に一致か、線の上か。`entity` は参照先の要素（スケッチのとき）。
    pub fn constraint(&self, entity: Option<&Entity>) -> &'static str {
        let line = self.sketch.is_none() || entity.is_some_and(Entity::is_line);
        if self.at.is_empty() && line {
            "ext_line"
        } else {
            "ext_point"
        }
    }

    fn on_sketch(&self, id: &str, ctx: &Context, plane: &Plane, on_line: bool) -> Result<Vec<f64>> {
        let (feature, data) = ctx
            .sketch(id, "スケッチ")
            .map_err(|e| Error(format!("{e}（参照するスケッチはツリーで前に置いてください）")))?;
        let project = |p: &str| plane.to_local(data.profile.plane.to_world(feature.sketch.xy(p)));
        match (feature.sketch.entities.get(self.name), self.at, on_line) {
            (Some(Entity::Point { .. }), "", false) => Ok(project(self.name).to_vec()),
            (Some(Entity::Line { p1, p2, .. }), at, on_line) => {
                let (a, b) = (project(p1), project(p2));
                match (at, on_line) {
                    ("mid", false) => Ok(vec![(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]),
                    ("", true) => projected_line(a, b, &format!("線 {}", self.source)),
                    _ => fail!("{} がありません", self.source),
                }
            }
            _ => fail!("{} がありません", self.source),
        }
    }

    /// エッジの折れ線の上の 1 点（端点・中点・中心）。
    fn edge_point(&self, points: &[P3], plane: &Plane, near: Option<P2>) -> Result<P2> {
        let name = self.name;
        match self.at {
            "vertex" => {
                if is_closed(points) {
                    fail!("エッジ {name} は閉じていて端点がありません");
                }
                let [a, b] = ends(points).map(|p| plane.to_local(p));
                let second = near.is_some_and(|p| distance(b, p) < distance(a, p));
                Ok(if second { b } else { a })
            }
            "mid" => Ok(plane.to_local(polyline_midpoint(points))),
            "center" => match fit_circle(points) {
                Some((center, ..)) => Ok(plane.to_local(center)),
                None => fail!("エッジ {name} は円・円弧ではありません"),
            },
            _ => fail!("{} がわかりません", self.source),
        }
    }
}

fn ends(points: &[P3]) -> [P3; 2] {
    [points[0], points[points.len() - 1]]
}

/// 外部参照を `plane` に投影した座標。ext_point → [u, v]、ext_line → [u1, v1, u2, v2]（線の両端）。
/// `@vertex` は両端のうち `near`（前の位置・クリックした位置）に近い方。
pub fn external_geometry(
    ctx: &Context,
    source: &str,
    plane: &Plane,
    constraint: &str,
    near: Option<P2>,
) -> Result<Vec<f64>> {
    let r = ExternalRef::parse(source);
    let on_line = constraint == "ext_line";
    if let Some(sketch) = r.sketch {
        return r.on_sketch(sketch, ctx, plane, on_line);
    }
    if ctx.body.is_none() {
        fail!("参照するモデルがありません");
    }
    let points = chain(ctx.edge_segments(r.name)?);
    if points.is_empty() {
        fail!("エッジ {} の形が取れません", r.name);
    }
    if !on_line && !r.at.is_empty() {
        return Ok(r.edge_point(&points, plane, near)?.to_vec());
    }
    if !is_straight(&points) {
        fail!("エッジ {} は直線ではありません", r.name);
    }
    let [a, b] = ends(&points).map(|p| plane.to_local(p));
    projected_line(a, b, &format!("エッジ {}", r.name))
}

fn projected_line(a: P2, b: P2, name: &str) -> Result<Vec<f64>> {
    if distance(a, b) < 1e-9 {
        fail!("{name} はこの平面に垂直です（投影すると点になります）");
    }
    Ok([a, b].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_split_into_parts() {
        let r = ExternalRef::parse("edge:E[A/side/L1|A/start]@mid");
        assert_eq!((r.sketch, r.name, r.at), (None, "E[A/side/L1|A/start]", "mid"));
        assert_eq!(r.constraint(None), "ext_point");
        let r = ExternalRef::parse("Sketch1:L3");
        assert_eq!((r.sketch, r.name, r.at), (Some("Sketch1"), "L3", ""));
    }
}
