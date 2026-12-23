//! 穴ウィザード（D57）。規格の寸法は `part::holes`。

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::curves2::P2;
use crate::error::{fail, Result};
use crate::geom::{along, cross, scale, Placement, Plane, P3};
use crate::kernel::profile::Profile;
use crate::kernel::Made;
use crate::part::context::{Context, Output};
use crate::part::feature::{dims, Behavior, Info, Op, OptionKind};
use crate::part::holes::{standard_dims, HoleKind, Section, CUSTOM, KINDS, SIZES};
use crate::sketch::Entity;

/// 終了条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoleEnd {
    Blind,
    Through,
}

/// 穴ウィザード。位置のスケッチの点ごとに、規格の穴（ザグリ・皿・キリ・ねじ下穴・ドリル）を開ける。
/// 穴の形は軸まわりの断面を回転したもので、カーネルに要るのは回転とブーリアンだけ。
/// 向きはスケッチ平面の法線の逆（面の上のスケッチなら材料の中へ）。`reverse` で反転。
/// 寸法は種類・サイズから規格の値を入れ、後から直せる（直すとサイズは custom）。
/// 面の名前は 1 つ目の穴が `<ID>/side/<辺>`、2 つ目以降が `<ID>~<番号>/side/<辺>`
/// （辺: wall・tip・floor・cbore_wall・cbore_floor・csink）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HoleFeature {
    pub sketch: String,
    pub kind: HoleKind,
    /// "M6" など。寸法を直したら "custom"。
    pub size: String,
    pub end: HoleEnd,
    pub depth: f64,
    pub diameter: f64,
    pub cbore_diameter: f64,
    pub cbore_depth: f64,
    pub csink_diameter: f64,
    pub csink_angle: f64,
    pub tip_angle: f64,
    pub reverse: bool,
}

impl Default for HoleFeature {
    fn default() -> Self {
        HoleFeature {
            sketch: String::new(),
            kind: HoleKind::Cbore,
            size: "M6".into(),
            end: HoleEnd::Blind,
            depth: 15.0,
            diameter: 6.6,
            cbore_diameter: 11.0,
            cbore_depth: 6.5,
            csink_diameter: 12.6,
            csink_angle: 90.0,
            tip_angle: 118.0,
            reverse: false,
        }
    }
}

impl HoleFeature {
    /// 種類・サイズから規格の寸法を入れる。入れた寸法の名前を返す。
    pub fn apply_standard(&mut self) -> Vec<&'static str> {
        let standard = standard_dims(self.kind, &self.size);
        for &(key, value) in &standard {
            if let Some(dim) = self.dim_mut(key) {
                *dim = value;
            }
        }
        standard.into_iter().map(|(key, _)| key).collect()
    }

    /// 位置のスケッチの平面と、穴の中心。中心 = ほかの要素に使われていない点（固定点 = 原点の印は除く）。
    pub fn positions(&self, ctx: &Context) -> Result<(Plane, Vec<P2>)> {
        let (feature, data) = ctx.sketch(&self.sketch, "穴の位置のスケッチ")?;
        let entities = &feature.sketch.entities;
        let used: HashSet<&str> = entities.values().flat_map(Entity::points).collect();
        let free = |(id, e): (&String, &Entity)| match *e {
            Entity::Point {
                x, y, fixed: false, ..
            } if !used.contains(id.as_str()) => Some([x, y]),
            _ => None,
        };
        let centers: Vec<P2> = entities.iter().filter_map(free).collect();
        if centers.is_empty() {
            fail!("穴の位置がありません（位置のスケッチに点を置いてください）");
        }
        Ok((data.profile.plane, centers))
    }

    fn check(&self) -> Result<()> {
        if self.diameter <= 0.0 || (self.end == HoleEnd::Blind && self.depth <= 0.0) {
            fail!("直径・深さは正の値にしてください");
        }
        if self.kind == HoleKind::Cbore && (self.cbore_diameter <= self.diameter || self.cbore_depth <= 0.0) {
            fail!("ザグリの径は穴より大きく、深さは正にしてください");
        }
        let angle_ok = 0.0 < self.csink_angle && self.csink_angle < 180.0;
        if self.kind == HoleKind::Csink && (self.csink_diameter <= self.diameter || !angle_ok) {
            fail!("皿の径は穴より大きく、角度は 0〜180° にしてください");
        }
        Ok(())
    }

    fn inward(&self, plane: &Plane) -> P3 {
        scale(plane.normal, if self.reverse { 1.0 } else { -1.0 })
    }

    /// `center` から `inward` へ向かう穴 1 つ分の形。軸まわりの断面を回転して作る。
    fn drill(&self, ctx: &Context, center: P3, x_dir: P3, inward: P3) -> Result<Made> {
        let through = self.end == HoleEnd::Through;
        let mut depth = self.depth;
        if through {
            let (lo, hi) = ctx.extent(&Plane {
                origin: center,
                x_dir,
                normal: inward,
            })?;
            if hi <= 1e-9 {
                fail!("その向きには貫通するボディがありません（向きを反転してください）");
            }
            depth = hi + (0.01 * (hi - lo)).max(1e-3);
        }
        let widest = match self.kind {
            HoleKind::Cbore => self.diameter.max(self.cbore_diameter),
            HoleKind::Csink => self.diameter.max(self.csink_diameter),
            _ => self.diameter,
        };
        let section = Section {
            kind: self.kind,
            radius: self.diameter / 2.0,
            depth,
            through,
            tip_angle: self.tip_angle,
            cbore_radius: self.cbore_diameter / 2.0,
            cbore_depth: self.cbore_depth,
            csink_radius: self.csink_diameter / 2.0,
            csink_angle: self.csink_angle,
            above: (0.05 * widest).max(0.05), // 入口の面より手前まで抜く
        };
        let profile = Profile {
            // 断面の平面: u = 軸から離れる向き、v = 奥へ。法線 = u × v
            plane: Plane {
                origin: center,
                x_dir,
                normal: cross(x_dir, inward),
            },
            loops: vec![section.outline()?],
        };
        ctx.kernel.revolve(&profile, [[0.0, 0.0], [0.0, 1.0]], 360.0)
    }
}

impl Behavior for HoleFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("kind", OptionKind::Choice(&KINDS)),
                ("size", OptionKind::Choice(&SIZES)),
                (
                    "end",
                    OptionKind::Choice(&[("blind", "ブラインド"), ("through", "全貫通")]),
                ),
                ("reverse", OptionKind::Bool),
            ],
            option_labels: &[("end", "終了条件")],
            ..Info::new("穴ウィザード", "Hole")
        };
        &INFO
    }

    dims!(
        depth,
        diameter,
        cbore_diameter,
        cbore_depth,
        csink_diameter,
        csink_angle,
        tip_angle
    );

    fn deps(&self) -> BTreeSet<&str> {
        [self.sketch.as_str()].into()
    }

    fn hidden_dims(&self) -> Vec<&'static str> {
        let mut hidden = vec![];
        if self.end == HoleEnd::Through {
            hidden.extend(["depth", "tip_angle"]);
        }
        if self.kind != HoleKind::Cbore {
            hidden.extend(["cbore_diameter", "cbore_depth"]);
        }
        if self.kind != HoleKind::Csink {
            hidden.extend(["csink_diameter", "csink_angle"]);
        }
        hidden
    }

    fn option_changed(&mut self, key: &str) -> Vec<&'static str> {
        match key {
            "kind" | "size" => self.apply_standard(),
            _ => vec![],
        }
    }

    fn dim_edited(&mut self, key: &str) {
        if matches!(
            key,
            "diameter" | "cbore_diameter" | "cbore_depth" | "csink_diameter"
        ) {
            self.size = CUSTOM.into(); // 規格の寸法を直したらカスタム（一般的な 3D CAD の「カスタムサイズ」）
        }
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        if ctx.body.is_none() {
            fail!("穴を開けるボディがありません");
        }
        let name = |i: usize| match i {
            0 => id.to_owned(),
            _ => format!("{id}~{}", i + 1),
        };
        let tools = self.tools(ctx, None)?;
        let tools: Vec<_> = tools.into_iter().enumerate().map(|(i, t)| (name(i), t)).collect();
        ctx.combine_all(Op::Cut, &tools)
    }

    fn dimension_lines(&self, ctx: &Context, _own: &Output) -> Result<Vec<(&'static str, [P3; 2])>> {
        let (plane, centers) = self.positions(ctx)?;
        let (mouth, inward) = (plane.to_world(centers[0]), self.inward(&plane));
        let line = |key, depth| (key, [mouth, along(mouth, inward, depth)]);
        Ok(vec![
            line("depth", self.depth),
            line("cbore_depth", self.cbore_depth),
        ])
    }

    fn tool_op(&self) -> Option<Op> {
        Some(Op::Cut)
    }

    fn tools(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Vec<Made>> {
        self.check()?;
        let (plane, centers) = self.positions(ctx)?;
        let still = Placement::translate([0.0; 3]);
        let by = placement.unwrap_or(&still);
        let (x_dir, inward) = (by.vector(plane.x_dir), by.vector(self.inward(&plane)));
        centers
            .iter()
            .map(|&c| self.drill(ctx, by.point(plane.to_world(c)), x_dir, inward))
            .collect()
    }
}
