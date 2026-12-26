//! 手で動かすときの動き（D173）の API。

use serde::{Deserialize, Serialize};

use super::state::Reply;
use super::Api;
use crate::assembly::{Assembly, Lamp, Motion, MotionKind, Ref, Step};
use crate::error::Result;
use crate::geom::P3;
use crate::history::Undoable;

/// 状態に載せる動きと、今の軸（ワールドの座標）。
#[derive(Serialize)]
pub(super) struct MotionRow<'a> {
    id: &'a str,
    #[serde(flatten)]
    motion: &'a Motion,
    #[serde(flatten)]
    axis: AxisRow,
}

#[derive(Serialize)]
pub(super) struct AxisRow {
    origin: Option<P3>,
    dir: Option<P3>,
    /// 軸が決まらない理由。
    error: Option<String>,
}

impl AxisRow {
    fn of(a: &Assembly, m: &Motion) -> AxisRow {
        let (axis, error) = match a.motion_axis(m) {
            Ok(axis) => (Some(axis), None),
            Err(e) => (None, Some(e.0)),
        };
        AxisRow {
            origin: axis.map(|a| a.0),
            dir: axis.map(|a| a.1),
            error,
        }
    }
}

pub(super) fn rows(a: &Assembly) -> Vec<MotionRow<'_>> {
    let rows = a.definition.motions.iter().map(|(id, motion)| MotionRow {
        id,
        motion,
        axis: AxisRow::of(a, motion),
    });
    rows.collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetMotion {
    doc: String,
    /// 変える動き。省くと、新しく作る。
    id: Option<String>,
    kind: MotionKind,
    parts: Vec<String>,
    name: Option<String>,
    on: Option<String>,
    #[serde(default)]
    axis: Vec<Ref>,
    #[serde(default)]
    flip: bool,
    #[serde(default)]
    min: f64,
    max: Option<f64>,
    speed: Option<f64>,
    force: Option<f64>,
    #[serde(default)]
    latching: bool,
    #[serde(default)]
    lamps: Vec<Lamp>,
    #[serde(default)]
    drives: Vec<String>,
}

impl SetMotion {
    fn motion(self) -> Motion {
        let (name, max) = match self.kind {
            MotionKind::Hinge => ("扉", 90.0),
            MotionKind::Slide => ("引き出し", 300.0),
            MotionKind::Button => ("ボタン", 3.0),
        };
        Motion {
            name: self.name.unwrap_or(name.into()),
            kind: self.kind,
            parts: self.parts,
            on: self.on,
            axis: self.axis,
            flip: self.flip,
            min: self.min,
            max: self.max.unwrap_or(max),
            speed: self.speed,
            force: self.force,
            latching: self.latching,
            lamps: self.lamps,
            drives: self.drives,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetSequence {
    doc: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetLoose {
    doc: String,
    parts: Vec<String>,
    /// g/cm³。`null` なら、自由な部品でなくする。
    density: Option<f64>,
}

impl Api {
    /// 手順を入れ替える（D175）。
    pub(super) fn asm_sequence(&mut self, p: SetSequence) -> Result<Reply<'_>> {
        let a = self.ws.assembly(&p.doc)?;
        a.transaction("手順を変更", |a| a.set_sequence(p.steps))?;
        self.state(&p.doc)
    }

    /// 自由に動く部品を決める（D175）。
    pub(super) fn asm_loose(&mut self, p: SetLoose) -> Result<Reply<'_>> {
        let a = self.ws.assembly(&p.doc)?;
        a.transaction("自由な部品を変更", |a| a.set_loose(&p.parts, p.density))?;
        self.state(&p.doc)
    }

    pub(super) fn asm_motion(&mut self, mut p: SetMotion) -> Result<Reply<'_>> {
        let (doc, id) = (std::mem::take(&mut p.doc), p.id.take());
        let label = if id.is_some() {
            "動きを変更"
        } else {
            "動きを追加"
        };
        let motion = p.motion();
        let a = self.ws.assembly(&doc)?;
        let id = a.transaction(label, |a| a.set_motion(id.as_deref(), motion))?;
        Ok(self.state(&doc)?.created(vec![id]))
    }

    /// 軸だけを、何も変えずに調べる（画面で選んでいる途中）。
    pub(super) fn asm_motion_try(&mut self, mut p: SetMotion) -> Result<AxisRow> {
        let doc = std::mem::take(&mut p.doc);
        Ok(AxisRow::of(self.ws.assembly(&doc)?, &p.motion()))
    }
}
