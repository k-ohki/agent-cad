//! パターン・ミラー（D43）: 元のフィーチャーのツールの形を置き直して、同じ操作（追加 / カット）で重ねる。
//! カーネルに必要なのは、元の形を作る演算とブーリアンだけ。面の名前は `<このID>~<番号>/…`。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::curves2::P2;
use crate::error::{fail, Result};
use crate::geom::{along, scale, Placement, P3};
use crate::kernel::Made;
use crate::part::context::{Context, Output};
use crate::part::feature::{dims, Behavior, DirRef, Feature, Info, Kind, Op, OptionKind, PlaneRef};

const MAX_INSTANCES: f64 = 500.0;

fn check_count(instances: f64, seeds: &[String]) -> Result<()> {
    if instances * seeds.len() as f64 > MAX_INSTANCES || instances.is_nan() {
        fail!("インスタンスが多すぎます（500 まで）");
    }
    Ok(())
}

/// 元の形を、`places` のそれぞれに置いて重ねる。
fn build_instances(
    id: &str,
    ctx: &Context,
    seeds: &[String],
    places: impl FnOnce() -> Result<Vec<Placement>>,
) -> Result<Output> {
    if seeds.is_empty() {
        fail!("元にするフィーチャーを選んでください");
    }
    let mut sources: Vec<(&Feature, Op)> = Vec::with_capacity(seeds.len());
    for seed in seeds {
        match ctx.feature(seed).and_then(|f| Some((f, f.tool_op()?))) {
            Some(source) => sources.push(source),
            None => fail!("{seed} はパターンにできません（押し出し・カット・回転を選んでください）"),
        }
    }
    let places = places()?;
    let all: Vec<(&Placement, &Feature, Op)> = places
        .iter()
        .flat_map(|p| sources.iter().map(move |&(f, op)| (p, f, op)))
        .collect();
    let mut number = 0;
    let mut out = Output {
        body: ctx.body.clone(),
        ..Output::default()
    };
    // 追加とカットが混ざると順番で形が変わるので、同じ操作が続くところごとにまとめる
    for run in all.chunk_by(|a, b| a.2 == b.2) {
        let ctx = ctx.after(out);
        let mut tools: Vec<(String, Made)> = Vec::new();
        for (place, feature, _) in run {
            for tool in feature.tools(&ctx, Some(place))? {
                number += 1;
                tools.push((format!("{id}~{number}"), tool));
            }
        }
        out = ctx.combine_all(run[0].2, &tools)?;
    }
    Ok(out)
}

fn seed_ids(seeds: &[String]) -> BTreeSet<&str> {
    seeds.iter().map(String::as_str).collect()
}

/// 直線パターン。`count` は元を含む個数。`direction2` を指定すると 2 方向（格子）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinearPatternFeature {
    pub seeds: Vec<String>,
    pub direction: DirRef,
    pub spacing: f64,
    pub count: f64,
    pub reverse: bool,
    pub direction2: Option<DirRef>,
    pub spacing2: f64,
    pub count2: f64,
    pub reverse2: bool,
}

impl Default for LinearPatternFeature {
    fn default() -> Self {
        LinearPatternFeature {
            seeds: vec![],
            direction: DirRef::Axis("X".into()),
            spacing: 20.0,
            count: 2.0,
            reverse: false,
            direction2: None,
            spacing2: 20.0,
            count2: 1.0,
            reverse2: false,
        }
    }
}

impl LinearPatternFeature {
    fn placements(&self, ctx: &Context) -> Result<Vec<Placement>> {
        let (n1, n2) = (self.count.round_ties_even(), self.count2.round_ties_even());
        if n1 < 1.0 || n2 < 1.0 {
            fail!("個数は 1 以上にしてください");
        }
        let step = |r: &DirRef, spacing: f64, back: bool| -> Result<P3> {
            Ok(scale(ctx.direction(r)?, if back { -spacing } else { spacing }))
        };
        let first = step(&self.direction, self.spacing, self.reverse)?;
        let (second, n2) = match &self.direction2 {
            Some(r) if n2 > 1.0 => (step(r, self.spacing2, self.reverse2)?, n2),
            _ => ([0.0; 3], 1.0),
        };
        check_count(n1 * n2 - 1.0, &self.seeds)?;
        let all = (0..n2 as usize).flat_map(|j| (0..n1 as usize).map(move |i| (i, j)));
        let places: Vec<Placement> = all
            .skip(1) // 元の位置
            .map(|(i, j)| Placement::translate(along(scale(first, i as f64), second, j as f64)))
            .collect();
        if places.is_empty() {
            fail!("個数を 2 以上にしてください");
        }
        Ok(places)
    }
}

/// 元の形の中心（寸法線を引き出す所）。
fn seed_center(seed: &Feature, ctx: &Context) -> Result<P3> {
    let sketch = match &seed.kind {
        Kind::Extrude(f) => &f.sketch,
        Kind::Revolve(f) => &f.sketch,
        Kind::Sweep(f) => &f.profile,
        Kind::Hole(f) => {
            let (plane, centers) = f.positions(ctx)?;
            return Ok(plane.to_world(centers[0]));
        }
        _ => fail!("元のフィーチャーに形がありません"),
    };
    let profile = ctx.profile(sketch)?;
    let points: Vec<P2> = profile
        .segments()
        .flat_map(|s| s.points.iter().copied())
        .collect();
    let mean = |k: usize| points.iter().map(|p| p[k]).sum::<f64>() / points.len() as f64;
    Ok(profile.plane.to_world([mean(0), mean(1)]))
}

impl Behavior for LinearPatternFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("seeds", OptionKind::Seeds),
                ("direction", OptionKind::Dir),
                ("reverse", OptionKind::Bool),
                ("direction2", OptionKind::DirOptional),
                ("reverse2", OptionKind::Bool),
            ],
            ..Info::new("直線パターン", "LPattern")
        };
        &INFO
    }

    dims!(spacing, count, spacing2, count2);

    fn deps(&self) -> BTreeSet<&str> {
        seed_ids(&self.seeds)
    }

    fn hidden_dims(&self) -> Vec<&'static str> {
        match self.direction2 {
            None => vec!["spacing2", "count2"],
            Some(_) => vec![],
        }
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        build_instances(id, ctx, &self.seeds, || self.placements(ctx))
    }

    /// 元の形の中心 → 隣の写しの中心。
    fn dimension_lines(&self, ctx: &Context, _own: &Output) -> Result<Vec<(&'static str, [P3; 2])>> {
        let Some(seed) = self.seeds.first().and_then(|s| ctx.feature(s)) else {
            return Ok(vec![]);
        };
        let center = seed_center(seed, ctx)?;
        let mut out = vec![];
        for (key, spacing, direction, back) in [
            ("spacing", self.spacing, Some(&self.direction), self.reverse),
            ("spacing2", self.spacing2, self.direction2.as_ref(), self.reverse2),
        ] {
            if let Some(d) = direction {
                let step = if back { -spacing } else { spacing };
                out.push((key, [center, along(center, ctx.direction(d)?, step)]));
            }
        }
        Ok(out)
    }

    fn seeds(&self) -> &[String] {
        &self.seeds
    }
}

/// 円形パターン。`count` は元を含む個数。`angle` が 360 なら等間隔に 1 周、それ以外は `angle` の範囲に等間隔。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CircularPatternFeature {
    pub seeds: Vec<String>,
    pub axis: DirRef,
    pub count: f64,
    pub angle: f64,
    pub reverse: bool,
}

impl Default for CircularPatternFeature {
    fn default() -> Self {
        CircularPatternFeature {
            seeds: vec![],
            axis: DirRef::Axis("Y".into()),
            count: 4.0,
            angle: 360.0,
            reverse: false,
        }
    }
}

impl CircularPatternFeature {
    fn placements(&self, ctx: &Context) -> Result<Vec<Placement>> {
        let n = self.count.round_ties_even();
        if n < 2.0 {
            fail!("個数を 2 以上にしてください");
        }
        let (point, axis) = ctx.axis(&self.axis)?;
        check_count(n - 1.0, &self.seeds)?;
        let around = (self.angle.abs() - 360.0).abs() < 1e-9;
        let step = self.angle / if around { n } else { n - 1.0 };
        let step = if self.reverse { -step } else { step };
        let turned = |i: usize| Placement::rotate(point, axis, step * i as f64);
        Ok((1..n as usize).map(turned).collect())
    }
}

impl Behavior for CircularPatternFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("seeds", OptionKind::Seeds),
                ("axis", OptionKind::Axis),
                ("reverse", OptionKind::Bool),
            ],
            ..Info::new("円形パターン", "CPattern")
        };
        &INFO
    }

    dims!(count, angle);

    fn deps(&self) -> BTreeSet<&str> {
        seed_ids(&self.seeds)
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        build_instances(id, ctx, &self.seeds, || self.placements(ctx))
    }

    fn seeds(&self) -> &[String] {
        &self.seeds
    }
}

/// ミラー: 元のフィーチャーを平面（標準平面・平らな面・参照平面）について鏡映して重ねる。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MirrorFeature {
    pub seeds: Vec<String>,
    pub plane: PlaneRef,
}

impl Default for MirrorFeature {
    fn default() -> Self {
        MirrorFeature {
            seeds: vec![],
            plane: PlaneRef::Plane("Right".into()),
        }
    }
}

impl Behavior for MirrorFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("seeds", OptionKind::Seeds), ("plane", OptionKind::Plane)],
            ..Info::new("ミラー", "Mirror")
        };
        &INFO
    }

    fn deps(&self) -> BTreeSet<&str> {
        let mut deps = seed_ids(&self.seeds);
        deps.extend(self.plane.feature());
        deps
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        build_instances(id, ctx, &self.seeds, || {
            let plane = ctx.plane(&self.plane)?;
            Ok(vec![Placement::reflect(plane.origin, plane.normal)])
        })
    }

    fn seeds(&self) -> &[String] {
        &self.seeds
    }
}
