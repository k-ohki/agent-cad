//! プーリーに掛けたテープ（D168）の API。

use agentcad_tape::Passed;
use serde::{Deserialize, Serialize};

use super::state::{Mesh, Reply};
use super::Api;
use crate::error::Result;
use crate::geom::P3;
use crate::history::Undoable;
use crate::quat;
use crate::tape::{Stop, Tape, Threaded, NAME};

/// 状態に載せる、テープの通り道と様子。
#[derive(Serialize)]
pub(super) struct TapeRow<'a> {
    #[serde(flatten)]
    tape: &'a Tape,
    /// 掛からない理由（形は、前のまま）。
    error: Option<String>,
    length: Option<f64>,
    notes: Vec<String>,
    passed: Vec<PassedRow>,
}

#[derive(Serialize)]
struct PassedRow {
    wrap: f64,
    lean: f64,
    offset: [f64; 2],
    twist: f64,
    radius: f64,
}

impl PassedRow {
    fn of(p: &Passed) -> PassedRow {
        PassedRow {
            wrap: p.wrap,
            lean: p.lean,
            offset: p.offset,
            twist: p.twist,
            radius: p.radius,
        }
    }
}

impl TapeRow<'_> {
    pub(super) fn of<'a>(tape: &'a Tape, made: Option<&Result<Threaded>>) -> TapeRow<'a> {
        let good = made.and_then(|m| m.as_ref().ok());
        TapeRow {
            tape,
            error: made.and_then(|m| m.as_ref().err()).map(|e| e.0.clone()),
            length: good.map(|t| t.length),
            notes: good.map(|t| t.notes.clone()).unwrap_or_default(),
            passed: good
                .map(|t| t.stops.iter().map(PassedRow::of).collect())
                .unwrap_or_default(),
        }
    }
}

fn width() -> f64 {
    30.0
}

fn thickness() -> f64 {
    0.1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetTape {
    doc: String,
    /// 変えるテープの部品。省くと、新しく作る。
    id: Option<String>,
    stops: Vec<Stop>,
    #[serde(default = "width")]
    width: f64,
    #[serde(default = "thickness")]
    thickness: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TryTape {
    doc: String,
    stops: Vec<Stop>,
    #[serde(default = "width")]
    width: f64,
    #[serde(default = "thickness")]
    thickness: f64,
}

#[derive(Serialize)]
pub(super) struct Tried {
    width: f64,
    thickness: f64,
    stops: Vec<Stop>,
    error: Option<String>,
    length: Option<f64>,
    notes: Vec<String>,
    passed: Vec<PassedRow>,
    /// テープの両側の線。
    rails: [Vec<P3>; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RunTape {
    doc: String,
    id: String,
    #[serde(default)]
    by: f64,
}

/// 通り道の 1 か所の、軸と回転。
#[derive(Serialize)]
struct TurnRow {
    comp: String,
    origin: P3,
    dir: P3,
    /// 外側の半径。
    radius: f64,
    angle: f64,
    pace: f64,
}

#[derive(Serialize)]
pub(super) struct Ran {
    range: [f64; 2],
    wound: [f64; 2],
    length: f64,
    turns: Vec<TurnRow>,
    mesh: Mesh<'static>,
}

impl Api {
    /// テープを作るか、通り道を変える。掛からない通り道は断る。
    pub(super) fn asm_tape(&mut self, p: SetTape) -> Result<Reply<'_>> {
        let mut tape = Tape {
            width: p.width,
            thickness: p.thickness,
            stops: p.stops,
        };
        self.ws.assembly(&p.doc)?.solve()?;
        let made = self.ws.thread_tape(&p.doc, &mut tape)?;
        if let Some(id) = p.id {
            self.ws.assembly(&p.doc)?.component(&id)?;
            self.ws.assembly(&p.doc)?.transaction("テープを変更", |a| {
                a.component_mut(&id)?.tape = Some(tape);
                Ok(())
            })?;
            return self.state(&p.doc);
        }
        let part = self.ws.new_tape_part(&made)?;
        let id = self.ws.assembly(&p.doc)?.transaction("テープ", |a| {
            let id = a.free_id(NAME);
            a.add(&id, &part, [0.0; 3], quat::IDENTITY, Some(true));
            a.component_mut(&id)?.tape = Some(tape);
            Ok(id)
        })?;
        Ok(self.state(&p.doc)?.created(vec![id]))
    }

    /// 何も変えずに試す（画面の下見）。
    pub(super) fn asm_tape_try(&mut self, p: TryTape) -> Result<Tried> {
        let mut tape = Tape {
            width: p.width,
            thickness: p.thickness,
            stops: p.stops,
        };
        self.ws.assembly(&p.doc)?.solve()?;
        let made = self.ws.thread_tape(&p.doc, &mut tape);
        let row = TapeRow::of(&tape, Some(&made));
        let (error, length, notes, passed) = (row.error, row.length, row.notes, row.passed);
        Ok(Tried {
            error,
            length,
            notes,
            passed,
            rails: made.map(|t| t.rails).unwrap_or_default(),
            width: tape.width,
            thickness: tape.thickness,
            stops: tape.stops,
        })
    }

    /// テープを送った様子（「動かしてみる」。D169）。何も変えない。
    pub(super) fn asm_tape_run(&mut self, p: RunTape) -> Result<Ran> {
        let now = self.ws.run_tape(&p.doc, &p.id, p.by)?;
        let stops = now.comps.into_iter().zip(now.pulleys).zip(&now.run.turns);
        let turns = stops
            .zip(&now.run.tape.stops)
            .map(|(((comp, pulley), turn), passed)| TurnRow {
                comp,
                origin: pulley.center,
                dir: pulley.axis,
                radius: passed.radius,
                angle: turn.angle,
                pace: turn.pace,
            });
        Ok(Ran {
            range: now.range,
            wound: now.run.wound,
            length: now.run.tape.length,
            turns: turns.collect(),
            mesh: Mesh::of(&now.mesh, "", vec![]),
        })
    }
}
