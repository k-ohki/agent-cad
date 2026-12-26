//! 3D スケッチ（D170）の API。作るのは `feature.add`（type = "wire"）、寸法の値と式は `feature.edit`。
//! ここにあるのは、点と線を描く・動かす・消す操作。

use agentcad_frame::wire::{Spot, Wire};
use agentcad_frame::Axis;
use serde::{Deserialize, Serialize};

use super::state::Reply;
use super::{Api, Item};
use crate::error::{fail, Error, Result};
use crate::expr::references;
use crate::geom::{distance, P3};
use crate::history::Undoable;
use crate::part::{Kind, PartDocument};
use crate::wire::WireFeature;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DrawLine {
    doc: String,
    id: String,
    from: Spot,
    to: Spot,
    axis: Option<Axis>,
    /// 長さの寸法も付ける。
    length: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DrawBox {
    doc: String,
    id: String,
    #[serde(default)]
    at: P3,
    size: P3,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Measure {
    doc: String,
    id: String,
    between: [String; 2],
    axis: Option<Axis>,
    value: Option<f64>,
    expr: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Align {
    doc: String,
    id: String,
    line: String,
    axis: Option<Axis>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DragPoint {
    doc: String,
    id: String,
    point: String,
    to: P3,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Remove {
    doc: String,
    id: String,
    ids: Vec<String>,
}

#[derive(Serialize)]
struct PointRow {
    id: String,
    at: P3,
    fixed: bool,
    /// まだ動くか
    loose: bool,
    /// 乗っている線
    on: Option<String>,
}

#[derive(Serialize)]
struct LineRow {
    id: String,
    ends: [String; 2],
    axis: Option<Axis>,
    length: f64,
}

#[derive(Serialize)]
struct DimRow {
    id: String,
    between: [String; 2],
    axis: Option<Axis>,
    value: f64,
    expr: Option<String>,
}

#[derive(Serialize)]
pub(super) struct WireState {
    points: Vec<PointRow>,
    lines: Vec<LineRow>,
    dims: Vec<DimRow>,
    /// 残りの自由度。0 なら、全部決まっている。
    dof: Option<usize>,
}

fn wire_of<'a>(d: &'a PartDocument, id: &str) -> Result<&'a Wire> {
    match &d.get(id)?.kind {
        Kind::Wire(w) => Ok(&w.wire),
        _ => fail!("{id} は 3D スケッチではありません"),
    }
}

/// 寸法の画面の名前。箱の 3 つが、幅・高さ・奥行と読めるようにする。
pub(super) fn dim_name(wire: &Wire, key: &str) -> String {
    let what = match wire.dims.get(key).and_then(|d| d.axis) {
        Some(Axis::X) => "幅 X",
        Some(Axis::Y) => "高さ Y",
        Some(Axis::Z) => "奥行 Z",
        None => "長さ",
    };
    format!("{what} ({key})")
}

fn state_of(wire: &Wire, exprs: impl Fn(&str) -> Option<String>) -> WireState {
    let freedom = wire.freedom().ok();
    let point = |(id, p): (&String, &agentcad_frame::wire::Point)| PointRow {
        id: id.clone(),
        at: p.at,
        fixed: p.fixed,
        loose: freedom.as_ref().is_some_and(|f| f.loose.contains(id)),
        on: wire.on.get(id).cloned(),
    };
    let line = |(id, ends): (&String, &[String; 2])| {
        let [a, b] = ends.each_ref().map(|p| wire.points[p].at);
        LineRow {
            id: id.clone(),
            ends: ends.clone(),
            axis: wire.along.get(id).copied(),
            length: distance(a, b),
        }
    };
    let dim = |(id, d): (&String, &agentcad_frame::wire::Dim)| DimRow {
        id: id.clone(),
        between: d.between.clone(),
        axis: d.axis,
        value: d.value,
        expr: exprs(id),
    };
    WireState {
        points: wire.points.iter().map(point).collect(),
        lines: wire.lines.iter().map(line).collect(),
        dims: wire.dims.iter().map(dim).collect(),
        dof: freedom.map(|f| f.dof),
    }
}

impl Api {
    pub(super) fn wire_state(&mut self, p: Item) -> Result<WireState> {
        let d = self.ws.part(&p.doc)?;
        let exprs = &d.get(&p.id)?.exprs;
        Ok(state_of(wire_of(d, &p.id)?, |id| exprs.get(id).cloned()))
    }

    /// 写しの上で変え、できたら 1 つの操作として記録する。`change` の戻り値は、作ったものの ID。
    fn wire_change(
        &mut self,
        doc: &str,
        id: &str,
        label: &str,
        change: impl FnOnce(&mut Wire) -> std::result::Result<Vec<String>, String>,
    ) -> Result<Reply<'_>> {
        let d = self.ws.part_mut(doc)?;
        let mut wire = wire_of(d, id)?.clone();
        let made = change(&mut wire).map_err(Error)?;
        d.transaction(label, |d| {
            let f = d.edit(id)?;
            // 無くなった寸法の式は残さない
            f.exprs.retain(|key, _| wire.dims.contains_key(key));
            f.kind = Kind::Wire(WireFeature { wire });
            Ok(())
        })?;
        Ok(self.state(doc)?.created(made))
    }

    /// 線を引く。作ったものは [線, 始めの点, 終わりの点]。
    pub(super) fn wire_draw(&mut self, p: DrawLine) -> Result<Reply<'_>> {
        self.wire_change(&p.doc, &p.id, "3D の線", |w| {
            let line = w.draw(&p.from, &p.to, p.axis)?;
            let ends = w.lines[&line].clone();
            if let Some(length) = p.length {
                let axis = w.along.get(&line).copied();
                // もう決まっていても、同じ長さならよい（今ある点に届いた）
                let [a, b] = ends.each_ref().map(|p| w.points[p].at);
                let is_same = (distance(a, b) - length).abs() < 1e-6;
                if w.measure(ends.clone(), axis, Some(length))?.is_none() && !is_same {
                    return Err("線の長さは、もう決まっています".into());
                }
            }
            let [a, b] = ends;
            Ok(vec![line, a, b])
        })
    }

    pub(super) fn wire_box(&mut self, p: DrawBox) -> Result<Reply<'_>> {
        self.wire_change(&p.doc, &p.id, "3D の箱", |w| {
            w.draw_box(p.at, p.size).map(|()| vec![])
        })
    }

    /// 2 点の間の寸法。
    pub(super) fn wire_measure(&mut self, p: Measure) -> Result<Reply<'_>> {
        let expr = p.expr.as_deref().map(str::trim).filter(|e| !e.is_empty());
        if let Some(expr) = expr {
            references(expr)?;
        }
        let (expr, value) = (expr.map(String::from), p.value);
        let d = self.ws.part_mut(&p.doc)?;
        let mut wire = wire_of(d, &p.id)?.clone();
        let Some(dim) = wire.measure(p.between, p.axis, value).map_err(Error)? else {
            fail!("その長さは、もう決まっています（ほかの寸法か、線の向きで決まります）");
        };
        let made = dim.clone();
        d.transaction("3D スケッチの寸法", |d| {
            let f = d.edit(&p.id)?;
            f.kind = Kind::Wire(WireFeature { wire });
            if let Some(expr) = expr {
                f.exprs.insert(dim, expr);
            }
            Ok(())
        })?;
        Ok(self.state(&p.doc)?.created(vec![made]))
    }

    /// 線を軸に沿わせる・やめる。
    pub(super) fn wire_align(&mut self, p: Align) -> Result<Reply<'_>> {
        self.wire_change(&p.doc, &p.id, "3D の線の向き", |w| {
            w.align(&p.line, p.axis).map(|()| vec![])
        })
    }

    /// ドラッグの途中。何も変えずに、動かした形を返す。
    pub(super) fn wire_try_drag(&mut self, p: DragPoint) -> Result<WireState> {
        let d = self.ws.part(&p.doc)?;
        let mut wire = wire_of(d, &p.id)?.clone();
        wire.drag(&p.point, p.to).map_err(Error)?;
        let exprs = &d.get(&p.id)?.exprs;
        Ok(state_of(&wire, |id| exprs.get(id).cloned()))
    }

    pub(super) fn wire_drag(&mut self, p: DragPoint) -> Result<Reply<'_>> {
        self.wire_change(&p.doc, &p.id, "3D の点を移動", |w| {
            w.drag(&p.point, p.to).map(|()| vec![])
        })
    }

    pub(super) fn wire_delete(&mut self, p: Remove) -> Result<Reply<'_>> {
        self.wire_change(&p.doc, &p.id, "3D の線を削除", |w| {
            w.remove(&p.ids).map(|()| vec![])
        })
    }
}
