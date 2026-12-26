//! `.cadscene`: Vision Pro のアプリ（`vision/`）で、部屋に置いて手で動かすためのファイル（D173）。
//!
//! 圧縮しない zip に、形の `model.usdz` と、動きの `motion.json` を入れたもの。`motion.json` の書き方は vision/README.md。
//! 読む側は、部品を `model.usdz` の中の名前で探す。

use serde_json::{json, Value};

use crate::assembly::{Assembly, MotionKind, Step};
use crate::error::{fail, Error, Result};
use crate::meshio::usdz::{self, stored};
use crate::meshio::MeshObject;

pub const EXTENSION: &str = "cadscene";
const FORMAT: &str = "agentcad.motion/1";

fn motion_text(name: &str, objects: &[MeshObject], assembly: Option<&Assembly>) -> Result<Value> {
    let names = usdz::names(objects);
    // サブアセンブリの部品は、中の部品（`<部品>/<中の部品>`）に分かれて書き出される
    let inside = |part: &str, id: &str| {
        id.strip_prefix(part)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let of = |part: &str| -> Vec<&String> {
        let pairs = objects.iter().zip(&names);
        pairs
            .filter(|(o, _)| inside(part, &o.name))
            .map(|(_, n)| n)
            .collect()
    };
    let (mut joints, mut lights, mut actions) = (Vec::new(), Vec::new(), Vec::new());
    let all = assembly.iter();
    for (a, (id, m)) in all.flat_map(|&a| a.definition.motions.iter().map(move |m| (a, m))) {
        let axis = a.motion_axis(m);
        let (origin, direction) = axis.map_err(|e| Error(format!("動き「{}」: {e}", m.name)))?;
        let mut joint = json!({
            "id": id, "name": m.name, "kind": m.kind,
            "parts": m.parts.iter().flat_map(|p| of(p)).collect::<Vec<_>>(),
            "axis": direction, "min": m.min, "max": m.max,
        });
        if let Some(on) = &m.on {
            joint["on"] = json!(on);
        }
        let mut when = "open";
        match m.kind {
            MotionKind::Hinge => joint["origin"] = json!(origin),
            MotionKind::Button => {
                joint["latching"] = json!(m.latching);
                let waited = a.definition.sequence.iter().any(|s| s.button() == Some(id));
                when = if waited { "turn" } else { "button" };
            }
            MotionKind::Slide => {}
        }
        if let Some(speed) = m.speed {
            joint["speed"] = json!(speed);
        }
        if let Some(force) = m.force {
            joint["force"] = json!(force);
        }
        joints.push(joint);
        for lamp in &m.lamps {
            let lit = of(&lamp.part).into_iter();
            lights.extend(lit.map(|part| json!({"part": part, "color": lamp.color, "when": {when: id}})));
        }
        actions.extend(m.drives.iter().map(|to| json!({"button": id, "joint": to})));
    }
    let mut out =
        json!({"format": FORMAT, "name": name, "joints": joints, "lights": lights, "actions": actions});
    if let Some(a) = assembly.filter(|a| !a.definition.sequence.is_empty()) {
        let steps = a.definition.sequence.iter().map(|step| {
            let mut out = json!(step);
            if let Step::Coin {
                display: Some(face), ..
            } = step
            {
                let (origin, normal) = a.display(face)?;
                let parts = of(&face.0);
                let [part] = parts[..] else {
                    fail!(
                        "数を映す面は、パートの部品から選んでください（{} は 1 つの形ではありません）",
                        face.0
                    );
                };
                out["display"] = json!({"part": part, "origin": origin, "normal": normal});
            }
            Ok(out)
        });
        out["steps"] = json!(steps.collect::<Result<Vec<_>>>()?);
    }
    let loose = assembly.iter().flat_map(|a| &a.definition.loose);
    let bodies = loose.map(|(part, density)| {
        let own = objects.iter().filter(|o| inside(part, &o.name));
        let mass = own.map(MeshObject::volume).sum::<f64>() * density * 1e-6; // mm³ × g/cm³ → kg
        if mass <= 0.0 {
            fail!("自由な部品 {part} の重さが決まりません（閉じた立体にしてください）");
        }
        Ok(json!({"parts": of(part), "mass": mass}))
    });
    let bodies = bodies.collect::<Result<Vec<_>>>()?;
    if !bodies.is_empty() {
        out["bodies"] = json!(bodies);
    }
    Ok(out)
}

/// `objects` は、今の位置に置いた部品（値 0 の位置）。パートだけなら `assembly` は無く、置いて眺めるだけのものになる。
pub fn written(name: &str, objects: &[MeshObject], assembly: Option<&Assembly>) -> Result<Vec<u8>> {
    let motion = motion_text(name, objects, assembly)?;
    let motion = serde_json::to_vec_pretty(&motion).map_err(|e| Error(e.to_string()))?;
    stored(&[("model.usdz", &usdz::written(objects)?), ("motion.json", &motion)])
}
