//! 形を作るフィーチャー: 押し出し / カット、回転、スイープ（D58）。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::path::sweep_path;
use super::shaped::STEEPEST;
use crate::curves2::{Curve, P2};
use crate::error::{fail, Result};
use crate::geom::{along, distance, dot, Placement, Plane, P3};
use crate::kernel::profile::Profile;
use crate::kernel::{traced_through, Boolean, Made, Origin};
use crate::part::context::{Context, Output};
use crate::part::feature::{dims, Behavior, Choices, Info, Op, OptionKind, OPS};

fn placed(profile: &Profile, by: Option<&Placement>) -> Profile {
    by.map_or_else(|| profile.clone(), |by| profile.placed(by))
}

/// 押し出し状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// 距離
    Blind,
    /// 中間平面（スケッチ平面の両側に、距離の半分ずつ）
    Mid,
    /// 全貫通（向きの側のボディを抜けるまで）
    Through,
    ThroughBoth,
}

pub const ENDS: Choices = &[
    ("blind", "ブラインド"),
    ("mid", "中間平面"),
    ("through", "全貫通"),
    ("through_both", "全貫通（両側）"),
];

/// 押し出し / カット。向き: 追加は平面の法線の向き、カットはその逆（材料の中へ）。`reverse` で反転。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtrudeFeature {
    pub sketch: String,
    pub distance: f64,
    pub op: Op,
    pub reverse: bool,
    pub end: End,
    /// 壁の勾配（度。0 なら無し）。スケッチ平面から離れるほど細くなる。
    #[serde(skip_serializing_if = "is_zero")]
    pub draft: f64,
    /// 細くする代わりに広げる。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub draft_outward: bool,
}

/// 勾配の無い押し出しの定義は、前の版と同じ形で保存する。
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for ExtrudeFeature {
    fn default() -> Self {
        ExtrudeFeature {
            sketch: String::new(),
            distance: 10.0,
            op: Op::Add,
            reverse: false,
            end: End::Blind,
            draft: 0.0,
            draft_outward: false,
        }
    }
}

impl ExtrudeFeature {
    /// (始まりの位置, 長さ)。どちらもスケッチ平面の法線の向きが正。
    fn extent(&self, ctx: &Context, plane: &Plane) -> Result<(f64, f64)> {
        let backward = self.reverse != (self.op == Op::Cut);
        let sign = if backward { -1.0 } else { 1.0 };
        if matches!(self.end, End::Blind | End::Mid) {
            if self.distance <= 0.0 {
                fail!("距離は正の値にしてください");
            }
            let length = sign * self.distance;
            return Ok((if self.end == End::Mid { -length / 2.0 } else { 0.0 }, length));
        }
        let (lo, hi) = ctx.extent(plane)?;
        let margin = (0.01 * (hi - lo)).max(1e-3); // 面と面が重ならないよう少し突き抜ける
        if self.end == End::ThroughBoth {
            return Ok((lo - margin, (hi - lo) + 2.0 * margin));
        }
        let far = if backward { lo } else { hi };
        if sign * far <= 1e-6 * (hi - lo).max(1.0) {
            fail!("その向きには貫通するボディがありません（向きを反転してください）");
        }
        Ok((0.0, far + sign * margin))
    }

    /// 勾配の付いた形。両側へ押し出すときは、スケッチ平面から両側へ細くなる。
    fn drafted(&self, ctx: &Context, profile: &Profile, start: f64, length: f64) -> Result<Made> {
        if !(self.draft > 0.0 && self.draft <= STEEPEST) {
            fail!("勾配は 0〜{STEEPEST} 度にしてください");
        }
        let angle = if self.draft_outward {
            -self.draft
        } else {
            self.draft
        };
        let side = |length: f64| ctx.kernel.extrude_drafted(profile, length, angle);
        if start == 0.0 {
            return side(length);
        }
        let ends = [start, start + length];
        let (mut first, mut second) = (side(ends[0])?, side(ends[1])?);
        let swap = |o: &mut Origin, from, to| {
            if *o == Origin::Cap(from) {
                *o = Origin::Cap(to);
            }
        };
        // 両端の蓋を、始まりと終わりと呼ぶ（スケッチ平面の上の蓋は、合わせると消える）
        first.history.iter_mut().for_each(|o| swap(o, "end", "start"));
        second.history.iter_mut().for_each(|o| swap(o, "start", "end"));
        let mut both = ctx
            .kernel
            .boolean(Boolean::Union, &[&first.shape, &second.shape])?;
        both.history = traced_through(&both.history, &[&first, &second]);
        both.absorbed.clear();
        Ok(both)
    }

    fn tool(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Made> {
        let mut profile = placed(ctx.profile(&self.sketch)?, placement);
        let (start, length) = self.extent(ctx, &profile.plane)?;
        if self.draft != 0.0 {
            return self.drafted(ctx, &profile, start, length);
        }
        if start != 0.0 {
            profile.plane = profile.plane.raised(start);
        }
        ctx.kernel.extrude(&profile, length)
    }
}

impl Behavior for ExtrudeFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("end", OptionKind::Choice(ENDS)),
                ("op", OptionKind::Choice(OPS)),
                ("reverse", OptionKind::Bool),
                ("draft_outward", OptionKind::Bool),
            ],
            ..Info::new("押し出し", "Extrude")
        };
        &INFO
    }

    dims!(distance, draft);

    fn deps(&self) -> BTreeSet<&str> {
        [self.sketch.as_str()].into()
    }

    fn hidden_dims(&self) -> Vec<&'static str> {
        match self.end {
            End::Through | End::ThroughBoth => vec!["distance"],
            _ => vec![],
        }
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        ctx.combine(id, self.op, &self.tool(ctx, None)?)
    }

    fn dimension_lines(&self, ctx: &Context, _own: &Output) -> Result<Vec<(&'static str, [P3; 2])>> {
        let profile = ctx.profile(&self.sketch)?;
        let (start, length) = self.extent(ctx, &profile.plane)?;
        let foot = profile.plane.to_world(profile.far_corner());
        let at = |height: f64| along(foot, profile.plane.normal, height);
        Ok(vec![("distance", [at(start), at(start + length)])])
    }

    fn tool_op(&self) -> Option<Op> {
        self.op.repeatable()
    }

    fn tools(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Vec<Made>> {
        Ok(vec![self.tool(ctx, placement)?])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RevolveFeature {
    pub sketch: String,
    /// スケッチの中の作図線の ID。
    pub axis_line: String,
    pub angle: f64,
    pub op: Op,
}

impl Default for RevolveFeature {
    fn default() -> Self {
        RevolveFeature {
            sketch: String::new(),
            axis_line: String::new(),
            angle: 360.0,
            op: Op::Add,
        }
    }
}

impl RevolveFeature {
    fn tool(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Made> {
        let profile = placed(ctx.profile(&self.sketch)?, placement);
        let Some(&[a, b]) = ctx.sketch_result(&self.sketch)?.axes.get(&self.axis_line) else {
            fail!("回転軸 {} が見つかりません（作図線を指定）", self.axis_line);
        };
        // 鏡映は v を反転し、回る向きも逆にする（軸の向きを入れ替える）
        let flip = |[x, y]: P2| [x, -y];
        let axis = match placement.is_some_and(Placement::is_mirror) {
            true => [flip(b), flip(a)],
            false => [a, b],
        };
        ctx.kernel.revolve(&profile, axis, self.angle)
    }
}

impl Behavior for RevolveFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("op", OptionKind::Choice(OPS))],
            ..Info::new("回転", "Revolve")
        };
        &INFO
    }

    dims!(angle);

    fn deps(&self) -> BTreeSet<&str> {
        [self.sketch.as_str()].into()
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        ctx.combine(id, self.op, &self.tool(ctx, None)?)
    }

    fn tool_op(&self) -> Option<Op> {
        self.op.repeatable()
    }

    fn tools(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Vec<Made>> {
        Ok(vec![self.tool(ctx, placement)?])
    }
}

/// スイープ（一般的な 3D CAD のスイープ ボス / スイープ カット）。断面のスケッチ（閉じた輪郭）を、経路のスケッチ（平面の上で
/// 1 本につながった線・円弧）に沿って掃引する。断面は経路の始点に置いて描く（中心が始点からずれていると、中心を始点へ
/// 動かして掃引し、警告を出す）。面の名前: `<ID>/start`・`<ID>/end`（端の蓋）、`<ID>/side/<断面の要素>`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SweepFeature {
    pub profile: String,
    pub path: String,
    pub op: Op,
}

impl Default for SweepFeature {
    fn default() -> Self {
        SweepFeature {
            profile: String::new(),
            path: String::new(),
            op: Op::Add,
        }
    }
}

/// 点の広がり（縦横の大きいほう）。1 より小さければ 1。
fn spread(curves: &[Curve]) -> f64 {
    let points: Vec<P2> = curves.iter().flat_map(|c| c.sample(32)).collect();
    let range = |k: usize| {
        let values = points.iter().map(|p| p[k]);
        let start = (f64::INFINITY, f64::NEG_INFINITY);
        let (lo, hi) = values.fold(start, |(lo, hi), v| (lo.min(v), hi.max(v)));
        hi - lo
    };
    range(0).max(range(1)).max(1.0)
}

impl SweepFeature {
    fn tool(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Made> {
        if self.profile == self.path {
            fail!("断面と経路は別のスケッチにしてください");
        }
        let profile = placed(ctx.profile(&self.profile)?, placement);
        let center = profile.center();
        let path = sweep_path(ctx, &self.path, placement, center)?;
        let steps: Vec<Curve> = path.segments().map(|s| s.curve()).collect();
        let first = &steps[0];
        if distance(center, path.plane.to_world(first.start())) > 1e-4 * spread(&steps) {
            ctx.note("断面の中心が経路の始点からずれています（中心を始点に移して掃引しました）".into());
        }
        let [u, v] = first.tangent_at(0.0);
        let heading = along(along([0.0; 3], path.plane.x_dir, u), path.plane.y_dir(), v);
        if dot(heading, profile.plane.normal).abs() < 0.999 {
            ctx.note("断面が経路の始点で経路に垂直ではありません".into());
        }
        ctx.kernel.sweep(&profile, &path)
    }
}

impl Behavior for SweepFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("profile", OptionKind::Sketch),
                ("path", OptionKind::Sketch),
                ("op", OptionKind::Choice(OPS)),
            ],
            ..Info::new("スイープ", "Sweep")
        };
        &INFO
    }

    fn deps(&self) -> BTreeSet<&str> {
        [self.profile.as_str(), self.path.as_str()].into()
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        ctx.combine(id, self.op, &self.tool(ctx, None)?)
    }

    fn tool_op(&self) -> Option<Op> {
        self.op.repeatable()
    }

    fn tools(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Vec<Made>> {
        Ok(vec![self.tool(ctx, placement)?])
    }
}
