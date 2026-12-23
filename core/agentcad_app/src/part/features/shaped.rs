//! ロフト・抜き勾配・リブ（D106〜D108）。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::path::sweep_path;
use crate::curves2::{Curve, P2};
use crate::error::{fail, Result};
use crate::geom::{along, cross, distance, dot, norm, sub, Placement, Plane, P3};
use crate::kernel::profile::{Profile, Segment, SegmentKind};
use crate::kernel::{traced_through, Boolean, Made, Origin, Shape};
use crate::naming::name_result;
use crate::part::context::{Context, Output};
use crate::part::feature::{dims, Behavior, Info, Op, OptionKind, PlaneRef, OPS};

fn placed(profile: &Profile, by: Option<&Placement>) -> Profile {
    by.map_or_else(|| profile.clone(), |by| profile.placed(by))
}

/// ロフト: いくつかのスケッチの輪郭を、並びの順につなぐ。面の名前: `<ID>/start`・`<ID>/end`（最初と最後の断面）、
/// `<ID>/side/<最初の断面の要素>`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoftFeature {
    /// 断面のスケッチ（つなぐ順）。
    pub sections: Vec<String>,
    /// 断面どうしを直線でつなぐ。`false` なら、全部の断面をなめらかに通る。
    pub straight: bool,
    pub op: Op,
}

impl Default for LoftFeature {
    fn default() -> Self {
        LoftFeature {
            sections: vec![],
            straight: false,
            op: Op::Add,
        }
    }
}

impl LoftFeature {
    fn tool(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Made> {
        if self.sections.len() < 2 {
            fail!("ロフトには、断面のスケッチが 2 つ以上いります");
        }
        let mut sections: Vec<Profile> = Vec::with_capacity(self.sections.len());
        for id in &self.sections {
            let profile = ctx.profile(id)?;
            if profile.loops.len() != 1 {
                fail!(
                    "ロフトの断面 {id} の輪郭は 1 つだけにしてください（穴は、別のロフトのカットで作ります）"
                );
            }
            let next = placed(profile, placement);
            if let Some(last) = sections.last() {
                let apart = last.plane.height(next.plane.origin).abs() > 1e-6;
                if !apart && norm(cross(last.plane.normal, next.plane.normal)) < 1e-9 {
                    fail!("ロフトの断面 {id} が、1 つ前の断面と同じ平面にあります");
                }
            }
            sections.push(next);
        }
        ctx.kernel.loft(&sections, self.straight)
    }
}

impl Behavior for LoftFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("sections", OptionKind::Sketches),
                ("straight", OptionKind::Bool),
                ("op", OptionKind::Choice(OPS)),
            ],
            ..Info::new("ロフト", "Loft")
        };
        &INFO
    }

    fn deps(&self) -> BTreeSet<&str> {
        self.sections.iter().map(String::as_str).collect()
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

/// 抜き勾配: 選んだ面を、中立面と交わる線のまわりに倒す。中立面からボディの側へ離れるほど細くなる
/// （`reverse` で広がる）。面の名前は変わらない。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DraftFeature {
    pub faces: Vec<String>,
    pub neutral: PlaneRef,
    pub angle: f64,
    pub reverse: bool,
}

impl Default for DraftFeature {
    fn default() -> Self {
        DraftFeature {
            faces: vec![],
            neutral: PlaneRef::Plane("Front".into()),
            angle: 3.0,
            reverse: false,
        }
    }
}

/// 勾配の角度に使える大きさ（度）。
pub const STEEPEST: f64 = 80.0;

impl Behavior for DraftFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[
                ("neutral", OptionKind::Plane),
                ("faces", OptionKind::Faces),
                ("reverse", OptionKind::Bool),
            ],
            option_labels: &[("faces", "勾配を付ける面"), ("reverse", "外側へ広げる")],
            ..Info::new("抜き勾配", "Draft")
        };
        &INFO
    }

    dims!(angle);

    fn deps(&self) -> BTreeSet<&str> {
        self.neutral.feature().into_iter().collect()
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        let Some(body) = &ctx.body else {
            fail!("ボディがありません");
        };
        if self.faces.is_empty() {
            fail!("勾配を付ける面を選んでください");
        }
        if !(self.angle > 0.0 && self.angle <= STEEPEST) {
            fail!("角度は 0 より大きく {STEEPEST} 度以下にしてください");
        }
        let faces: Vec<usize> = self
            .faces
            .iter()
            .map(|f| Ok(ctx.face(f)?.1))
            .collect::<Result<_>>()?;
        let mut neutral = ctx.plane(&self.neutral)?;
        // 抜く向きは、中立面からボディのある側（面の法線は外向きなので、そのままでは逆になる）
        let (lo, hi) = ctx.extent(&neutral)?;
        if hi.abs() < lo.abs() {
            neutral.normal = neutral.normal.map(|v| -v);
        }
        let angle = if self.reverse { -self.angle } else { self.angle };
        let made = ctx.kernel.draft(&body.shape, &faces, &neutral, angle)?;
        let names = name_result(id, &made, &[&body.names]);
        Ok(Output::body(made.shape, names))
    }
}

/// リブ: 開いた線のスケッチから、ボディの壁に届くまでの板を作る。線の両端は壁まで延びる。厚さはスケッチ平面の
/// 両側に半分ずつ。材料は、線からボディで囲まれた側へ付く（両側とも囲まれていれば `reverse` で選ぶ）。
/// 面の名前: `<ID>/side/<線>`、`<ID>/start`・`<ID>/end`（板の両面）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RibFeature {
    pub sketch: String,
    pub thickness: f64,
    pub reverse: bool,
}

impl Default for RibFeature {
    fn default() -> Self {
        RibFeature {
            sketch: String::new(),
            thickness: 3.0,
            reverse: false,
        }
    }
}

/// 延ばした先の、囲いになる辺の名前。この面が残れば、リブがボディで閉じていない。
const OUTSIDE: &str = "";

impl RibFeature {
    fn tool(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Made> {
        let Some(body) = &ctx.body else {
            fail!("リブを付けるボディがありません");
        };
        if self.thickness <= 0.0 {
            fail!("厚さは正の値にしてください");
        }
        let path = sweep_path(ctx, &self.sketch, placement, [0.0; 3])?;
        let chain = &path.loops[0];
        let (Some(first), Some(last)) = (chain.first(), chain.last()) else {
            fail!("リブのスケッチに線がありません");
        };
        let (Some([start, _]), Some([_, end])) = (first.ends(), last.ends()) else {
            fail!("リブのスケッチは、開いた線にしてください");
        };
        if distance2(start, end) < 1e-9 {
            fail!("リブのスケッチは、開いた線にしてください（閉じた輪郭は押し出しで作ります）");
        }
        // ボディとスケッチを確かに越える長さ
        let far = |plane: &Plane| ctx.extent(plane).map(|(lo, hi)| lo.abs().max(hi.abs()));
        let across = |normal: P3| Plane { normal, ..path.plane };
        let reach = far(&across(path.plane.x_dir))? + far(&across(path.plane.y_dir()))?;
        let size = chain
            .iter()
            .flat_map(|s| &s.points)
            .flatten()
            .fold(reach, |a, v| a.max(v.abs()));
        let reach = 4.0 * size.max(1.0);
        let middle = &chain[chain.len() / 2];
        let seed = path.plane.to_world(middle.curve().point_at(0.5));
        let mut refused = None;
        for left in [!self.reverse, self.reverse] {
            let outline = enclosed(chain, start, end, reach, left);
            let profile = Profile {
                plane: path.plane.raised(-self.thickness / 2.0),
                loops: vec![outline],
            };
            match filled(ctx, &profile, self.thickness, &body.shape, &middle.tag, seed) {
                Ok(made) => return Ok(made),
                Err(e) => refused = refused.or(Some(e)),
            }
        }
        match refused {
            Some(e) => Err(e),
            None => fail!("リブを作れません"),
        }
    }
}

fn distance2(a: P2, b: P2) -> f64 {
    crate::curves2::distance(a, b)
}

/// 線の両端を `reach` だけ延ばし、`left`（進む向きの左）か右を大きく囲んだ輪郭。
fn enclosed(chain: &[Segment], start: P2, end: P2, reach: f64, left: bool) -> Vec<Segment> {
    let ahead = |c: &Curve, t: f64, by: f64| -> P2 {
        let (p, d) = (c.point_at(t), c.tangent_at(t));
        [p[0] + by * d[0], p[1] + by * d[1]]
    };
    let mut out = chain.to_vec();
    let last = out.len() - 1;
    let (head, tail) = (
        ahead(&out[0].curve(), 0.0, -reach),
        ahead(&out[last].curve(), 1.0, reach),
    );
    // 直線は長くするだけにし、曲線には接線の向きの直線を足す
    if out[last].kind == SegmentKind::Line {
        out[last].points[1] = tail;
    } else {
        let tag = out[last].tag.clone();
        out.push(Segment::line(&tag, end, tail));
    }
    if out[0].kind == SegmentKind::Line {
        out[0].points[0] = head;
    } else {
        let tag = out[0].tag.clone();
        out.insert(0, Segment::line(&tag, head, start));
    }
    let chord = [tail[0] - head[0], tail[1] - head[1]];
    let turn = if left { 2.0 } else { -2.0 } * reach / chord[0].hypot(chord[1]).max(1e-9);
    let away = [-turn * chord[1], turn * chord[0]];
    let corner = |p: P2| [p[0] + away[0], p[1] + away[1]];
    out.push(Segment::line(OUTSIDE, tail, corner(tail)));
    out.push(Segment::line(OUTSIDE, corner(tail), corner(head)));
    out.push(Segment::line(OUTSIDE, corner(head), head));
    out
}

/// 囲んだ板からボディを抜き、スケッチの線（`tag` の `seed` の所）に接する固まりだけを取り出す。
fn filled(
    ctx: &Context,
    profile: &Profile,
    thickness: f64,
    body: &Shape,
    tag: &str,
    seed: P3,
) -> Result<Made> {
    let slab = ctx.kernel.extrude(profile, thickness)?;
    let mut rest = ctx.kernel.boolean(Boolean::Cut, &[&slab.shape, body])?;
    rest.history = rest
        .history
        .iter()
        .map(|o| match o {
            Origin::Kept { input: 0, .. } => traced_through(std::slice::from_ref(o), &[&slab]).remove(0),
            _ => Origin::New,
        })
        .collect();
    rest.absorbed.clear();
    let touching = |made: &Made| {
        let own = made.history.iter().zip(made.shape.faces());
        let own = own.filter(|(o, _)| **o == Origin::Side(tag.into()));
        own.flat_map(|(_, f)| f.tri.iter().map(|t| t.map(|i| f.pos[i])))
            .map(|t| to_triangle(seed, t))
            .fold(f64::INFINITY, f64::min)
    };
    let lumps = ctx.kernel.lumps(&rest)?;
    let Some(lump) = lumps.into_iter().find(|l| touching(l) <= l.shape.closeness()) else {
        fail!("リブの線がボディの中にあります（壁と壁の間の、空いている所に描いてください）");
    };
    if lump.history.contains(&Origin::Side(OUTSIDE.into())) {
        fail!("リブがボディの壁に届きません（線を延ばした先と、材料の側が、どちらも壁に当たるようにしてください）");
    }
    Ok(lump)
}

/// 点から三角形までの距離。
fn to_triangle(p: P3, [a, b, c]: [P3; 3]) -> f64 {
    let normal = cross(sub(b, a), sub(c, a));
    let size = norm(normal);
    if size > 0.0 {
        let height = dot(sub(p, a), normal) / size;
        let foot = along(p, normal, -height / size);
        let inside = |s: P3, e: P3| dot(cross(sub(e, s), sub(foot, s)), normal) >= 0.0;
        if inside(a, b) && inside(b, c) && inside(c, a) {
            return height.abs();
        }
    }
    let to_side = |(s, e): (P3, P3)| {
        let d = sub(e, s);
        let t = (dot(sub(p, s), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
        distance(p, along(s, d, t))
    };
    [(a, b), (b, c), (c, a)]
        .map(to_side)
        .into_iter()
        .fold(f64::INFINITY, f64::min)
}

impl Behavior for RibFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("sketch", OptionKind::Sketch), ("reverse", OptionKind::Bool)],
            option_labels: &[("sketch", "線のスケッチ"), ("reverse", "材料の側を反転")],
            ..Info::new("リブ", "Rib")
        };
        &INFO
    }

    dims!(thickness);

    fn deps(&self) -> BTreeSet<&str> {
        [self.sketch.as_str()].into()
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        ctx.combine(id, Op::Add, &self.tool(ctx, None)?)
    }

    fn tool_op(&self) -> Option<Op> {
        Some(Op::Add)
    }

    fn tools(&self, ctx: &Context, placement: Option<&Placement>) -> Result<Vec<Made>> {
        Ok(vec![self.tool(ctx, placement)?])
    }
}
