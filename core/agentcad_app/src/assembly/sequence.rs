//! 手順どおりの動きと、自由に動く部品（D175）。動き（[`super::motion`]）を組み合わせて、クレーンゲームや装置のように、
//! ボタンの順番待ちと自動の動きがつながったものを表す。
//!
//! 動かすのは Vision Pro のアプリ。ここでは、CAD データに持つ内容と、つじつまの検査だけを受け持つ。

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::{Assembly, Geometry, Motion, MotionKind, Ref};
use crate::error::{fail, Result};
use crate::geom::P3;

/// 手順の 1 つ。上から順に進み、最後まで行くと初めに戻る。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum Step {
    /// ボタンが押されるのを待つ。
    Press { button: String },
    /// ボタンが押されるのを待ち、押している間だけ最大へ動かす。離すか、端に着くと次へ進む。
    Hold { button: String, motion: String },
    /// 決まった所へ（いくつかを同時に）動かし、全部が着くまで待つ。
    Move { to: IndexMap<String, f64> },
    /// 決まった時間だけ待つ。
    Wait { seconds: f64 },
    /// コインが入るのを待ち、1 つ使って次へ進む（D177）。`button` は、いつ押してもコインが 1 つ増える。
    /// `display` は、残りの数を映す平らな面。
    Coin {
        button: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display: Option<Ref>,
    },
}

impl Step {
    fn uses(&self, id: &str) -> bool {
        match self {
            Step::Press { button } | Step::Coin { button, .. } => button == id,
            Step::Hold { button, motion } => button == id || motion == id,
            Step::Move { to } => to.contains_key(id),
            Step::Wait { .. } => false,
        }
    }

    pub fn button(&self) -> Option<&str> {
        match self {
            Step::Press { button } | Step::Hold { button, .. } | Step::Coin { button, .. } => Some(button),
            Step::Move { .. } | Step::Wait { .. } => None,
        }
    }
}

impl Assembly {
    fn check_step(&self, step: &Step) -> Result<()> {
        let button = |id: &str| -> Result<()> {
            if self.motion(id)?.kind != MotionKind::Button {
                fail!("待つ相手は、ボタンにしてください");
            }
            Ok(())
        };
        let moving = |id: &str| -> Result<&Motion> {
            let m = self.motion(id)?;
            if m.kind == MotionKind::Button {
                fail!("手順で動かせるのは、扉と引き出しの動きだけです（ボタンは手で押すもの）");
            }
            Ok(m)
        };
        match step {
            Step::Press { button: id } => button(id)?,
            Step::Coin { button: id, display } => {
                button(id)?;
                if let Some(face) = display {
                    self.display(face)?;
                }
            }
            Step::Hold { button: id, motion } => {
                button(id)?;
                if moving(motion)?.force.is_some() {
                    fail!("力の上限を付けた動きは、押している間だけ動かすことはできません");
                }
            }
            Step::Move { to } => {
                if to.is_empty() {
                    fail!("動かす相手を選んでください");
                }
                for (id, value) in to {
                    let m = moving(id)?;
                    if !(m.min..=m.max).contains(value) {
                        fail!("「{}」の行き先は {} 〜 {} にしてください", m.name, m.min, m.max);
                    }
                }
            }
            Step::Wait { seconds } => {
                if !(seconds.is_finite() && *seconds > 0.0) {
                    fail!("待つ時間は 0 より大きくしてください");
                }
            }
        }
        Ok(())
    }

    /// 数を映す面の上の点と、外を向く向き（ワールドの座標）。
    pub fn display(&self, face: &Ref) -> Result<(P3, P3)> {
        match self.world(face)? {
            Geometry::Plane { origin, normal } => Ok((origin, normal)),
            _ => fail!("数を映す所には、平らな面を選んでください"),
        }
    }

    /// 手順を入れ替える。空なら、手順なし（扉やボタンを自由に動かす）。
    pub fn set_sequence(&mut self, steps: Vec<Step>) -> Result<()> {
        for (i, step) in steps.iter().enumerate() {
            let checked = self.check_step(step);
            checked.map_err(|e| crate::error::Error(format!("手順 {}: {e}", i + 1)))?;
        }
        if !steps.is_empty() && steps.iter().all(|s| s.button().is_none()) {
            fail!("手順には、ボタンを待つ所を 1 つは入れてください");
        }
        self.definition.sequence = steps;
        Ok(())
    }

    /// 部品を自由にする（物理で転がり、手で持てる）。`density` は g/cm³、`None` なら元に戻す。
    pub fn set_loose(&mut self, parts: &[String], density: Option<f64>) -> Result<()> {
        if density.is_some_and(|d| !d.is_finite() || d <= 0.0) {
            fail!("密度は 0 より大きくしてください");
        }
        for part in parts {
            self.component(part)?;
            let Some(density) = density else {
                self.definition.loose.shift_remove(part);
                continue;
            };
            let mut motions = self.definition.motions.values();
            if let Some(m) = motions.find(|m| m.parts.contains(part)) {
                fail!("部品 {part} は「{}」で動くので、自由にはできません", m.name);
            }
            self.definition.loose.insert(part.clone(), density);
        }
        Ok(())
    }

    /// 部品か動きが消えたあとの片付け。相手の消えた手順だけを抜く。
    pub(super) fn prune_sequence(&mut self) {
        let d = &mut self.definition;
        d.loose.retain(|part, _| d.components.contains_key(part));
        let gone = |id: &String| !d.motions.contains_key(id);
        for step in &mut d.sequence {
            match step {
                Step::Move { to } => to.retain(|id, _| !gone(id)),
                Step::Coin { display, .. } => {
                    display.take_if(|face| !d.components.contains_key(&face.0));
                }
                _ => {}
            }
        }
        d.sequence.retain(|step| match step {
            Step::Press { button } | Step::Coin { button, .. } => !gone(button),
            Step::Hold { button, motion } => !gone(button) && !gone(motion),
            Step::Move { to } => !to.is_empty(),
            Step::Wait { .. } => true,
        });
        if d.sequence.iter().all(|s| s.button().is_none()) {
            d.sequence.clear();
        }
    }

    /// 動き `id` を `next` に変えても、手順とつじつまが合うか。
    pub(super) fn check_in_sequence(&self, id: &str, next: &Motion) -> Result<()> {
        for step in self.definition.sequence.iter().filter(|s| s.uses(id)) {
            let (is_button, waits) = (next.kind == MotionKind::Button, step.button() == Some(id));
            if is_button != waits {
                fail!("手順で使っているので、種類は変えられません");
            }
            match step {
                Step::Hold { .. } if next.force.is_some() => {
                    fail!("手順で押している間だけ動かすので、力の上限は付けられません")
                }
                Step::Move { to } if to.get(id).is_some_and(|v| !(next.min..=next.max).contains(v)) => {
                    fail!("手順の行き先が、動く範囲の外になります")
                }
                _ => {}
            }
        }
        Ok(())
    }
}
