//! `.cadscene`: Vision Pro のアプリ（`vision/`）で、部屋に置いて手で動かすためのファイル（D173）。
//!
//! 圧縮しない zip に、形の `model.usdz` と、動きの `motion.json` を入れたもの。`motion.json` の書き方は vision/README.md。
//! 読む側は、部品を `model.usdz` の中の名前で探す。
//!
//! 動きは「動きの設定」から。設定がどこにも無ければ、合致が残している動きで動くものにする（D178）。

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::assembly::{Component, MotionKind, Step};
use crate::error::{fail, Error, Result};
use crate::geom::{dot, unit, P3};
use crate::meshio::usdz::{self, stored};
use crate::meshio::MeshObject;
use crate::quat;
use crate::workspace::Workspace;

pub const EXTENSION: &str = "cadscene";
const FORMAT: &str = "agentcad.motion/1";
/// 合致から決めた回転の範囲（度）。ちょうど 1 回転なので、アプリでは止まらずに回り続ける。
const TURN: f64 = 180.0;

/// 書き出しているもの。
struct Scene<'a> {
    objects: &'a [MeshObject],
    names: Vec<String>,
    /// 物体を動かす動きの ID（`joints` の `id`）。深いアセンブリの動きほど優先する。
    owners: Vec<Option<String>>,
    /// 合致から動きを決めるか。
    by_mates: bool,
    joints: Vec<Value>,
    lights: Vec<Value>,
    actions: Vec<Value>,
    bodies: Vec<Value>,
    steps: Vec<Value>,
}

/// アセンブリの中のものの、書き出すときの名前。`at` は、そのアセンブリが入っている部品（いちばん上なら無い）。
fn full(at: Option<&Component>, id: &str) -> String {
    at.map_or_else(|| id.into(), |c| format!("{}/{id}", c.id))
}

/// 動きの設定が、中のアセンブリも含めて、どこかにあるか。
fn has_settings(ws: &mut Workspace, doc: &str) -> Result<bool> {
    let d = &ws.assembly(doc)?.definition;
    if !d.motions.is_empty() || !d.loose.is_empty() {
        return Ok(true);
    }
    let sources: Vec<String> = d.components.values().map(|c| c.source.clone()).collect();
    for source in sources {
        if ws.kind(&source)? == "assembly" && has_settings(ws, &source)? {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Scene<'_> {
    /// 部品 `part` の物体の番号。サブアセンブリなら、中の部品（`<部品>/<中の部品>`）全部。
    fn of(&self, part: &str) -> Vec<usize> {
        let inside = |id: &str| {
            id.strip_prefix(part)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let all = self.objects.iter().enumerate();
        all.filter(|(_, o)| inside(&o.name)).map(|(i, _)| i).collect()
    }

    fn names_of(&self, part: &str) -> Vec<&String> {
        self.of(part).into_iter().map(|i| &self.names[i]).collect()
    }

    fn carry(&mut self, part: &str, joint: &str) {
        for i in self.of(part) {
            self.owners[i] = Some(joint.into());
        }
    }

    /// `part` の、向き `along` に測った長さ。
    fn length(&self, part: &str, along: P3) -> f64 {
        let points = self.of(part).into_iter().flat_map(|i| &self.objects[i].pos);
        let ends = points.map(|p| dot(*p, along));
        let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
        high - low
    }

    /// アセンブリ `doc` の動きを足す。`at` は、いちばん上から見た置き場所。`on` は、`doc` 全体を動かす動き。
    fn add(&mut self, ws: &mut Workspace, doc: &str, at: Option<&Component>, on: Option<&str>) -> Result<()> {
        let a = &*ws.assembly(doc)?;
        let d = &a.definition;
        let world = |(origin, direction): (P3, P3)| match at {
            Some(c) => (c.place(origin), quat::rotate(c.rotation, direction)),
            None => (origin, direction),
        };
        // 部品 → それを動かす動き
        let mut carriers: HashMap<String, String> = HashMap::new();
        for (id, m) in &d.motions {
            let axis = a.motion_axis(m);
            let axis = axis.map_err(|e| Error(format!("動き「{}」: {e}", full(at, &m.name))))?;
            let ((origin, direction), own) = (world(axis), full(at, id));
            let mut joint = json!({
                "id": own, "name": full(at, &m.name), "kind": m.kind, "axis": direction, "min": m.min, "max": m.max,
            });
            if let Some(on) = m.on.as_ref().map(|on| full(at, on)).or(on.map(String::from)) {
                joint["on"] = json!(on);
            }
            let mut when = "open";
            match m.kind {
                MotionKind::Hinge => joint["origin"] = json!(origin),
                MotionKind::Button => {
                    joint["latching"] = json!(m.latching);
                    // 中のアセンブリの手順は書き出さない
                    let waited = at.is_none() && d.sequence.iter().any(|s| s.button() == Some(id));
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
            for part in &m.parts {
                if self.of(&full(at, part)).is_empty() {
                    fail!(
                        "動き「{}」の部品 {part} に、書き出せる形がありません",
                        full(at, &m.name)
                    );
                }
                self.carry(&full(at, part), &own);
                carriers.insert(part.clone(), own.clone());
            }
            self.joints.push(joint);
            for lamp in &m.lamps {
                let lit = self.names_of(&full(at, &lamp.part)).into_iter();
                let lit = lit.map(|part| json!({"part": part, "color": lamp.color, "when": {when: own}}));
                let lit: Vec<Value> = lit.collect();
                self.lights.extend(lit);
            }
            let drives = m.drives.iter();
            self.actions
                .extend(drives.map(|to| json!({"button": own, "joint": full(at, to)})));
        }
        for (part, moves) in if self.by_mates {
            a.mated_moves()
        } else {
            Default::default()
        } {
            let own = full(at, &part);
            let base = carriers.get(&moves.on).cloned().or(on.map(String::from));
            let joint = moves.joint.filter(|_| !self.of(&own).is_empty());
            let Some(j) = joint else {
                if let Some(base) = base {
                    self.carry(&own, &base);
                    carriers.insert(part, base);
                }
                continue;
            };
            let (origin, direction) = world((j.origin, unit(j.direction)));
            let (kind, reach) = match j.slides {
                // 自分の長さまで（引き出しなら、奥行きの分）
                true => (MotionKind::Slide, self.length(&own, direction).max(1.0)),
                false => (MotionKind::Hinge, TURN),
            };
            let mut joint = json!({
                "id": own, "name": own, "kind": kind, "axis": direction, "min": -reach, "max": reach,
            });
            if !j.slides {
                joint["origin"] = json!(origin);
            }
            if let Some(base) = base {
                joint["on"] = json!(base);
            }
            self.joints.push(joint);
            self.carry(&own, &own);
            carriers.insert(part, own);
        }
        for (part, density) in &d.loose {
            let own = self.of(&full(at, part));
            let mass = own.iter().map(|i| self.objects[*i].volume()).sum::<f64>() * density * 1e-6; // mm³ × g/cm³ → kg
            if mass <= 0.0 {
                fail!(
                    "自由な部品 {} の重さが決まりません（閉じた立体にしてください）",
                    full(at, part)
                );
            }
            let parts: Vec<&String> = own.iter().map(|i| &self.names[*i]).collect();
            self.bodies.push(json!({"parts": parts, "mass": mass}));
            own.into_iter().for_each(|i| self.owners[i] = None);
        }
        let sequence = d.sequence.iter().filter(|_| at.is_none());
        let steps = sequence.map(|step| {
            let mut out = json!(step);
            if let Step::Coin {
                display: Some(face), ..
            } = step
            {
                let (origin, normal) = a.display(face)?;
                let parts = self.names_of(&face.0);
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
        let steps = steps.collect::<Result<Vec<_>>>()?;
        self.steps.extend(steps);
        // 中のアセンブリ。1 つの塊として転がるものと、力で動くものに載るものは、中を動かさない
        let is_pushed = |id: &String| {
            self.joints
                .iter()
                .any(|j| j["id"] == json!(id) && j.get("force").is_some())
        };
        let inner = d.components.values().filter(|c| !d.loose.contains_key(&c.id));
        let inner = inner.map(|c| (c.clone(), carriers.get(&c.id).cloned().or(on.map(String::from))));
        let inner: Vec<(Component, Option<String>)> = inner
            .filter(|(_, on)| !on.as_ref().is_some_and(is_pushed))
            .collect();
        for (c, on) in inner {
            if ws.kind(&c.source)? == "assembly" {
                let placed = at.map_or_else(|| c.clone(), |at| at.within(&c));
                self.add(ws, &c.source, Some(&placed), on.as_deref())?;
            }
        }
        Ok(())
    }

    fn motion(mut self, name: &str) -> Value {
        for joint in &mut self.joints {
            let owned = self.names.iter().zip(&self.owners);
            let owned = owned.filter(|(_, owner)| owner.as_deref() == joint["id"].as_str());
            joint["parts"] = json!(owned.map(|(name, _)| name).collect::<Vec<_>>());
        }
        let mut out = json!({
            "format": FORMAT, "name": name, "joints": self.joints, "lights": self.lights, "actions": self.actions,
        });
        if !self.steps.is_empty() {
            out["steps"] = json!(self.steps);
        }
        if !self.bodies.is_empty() {
            out["bodies"] = json!(self.bodies);
        }
        out
    }
}

/// `objects` は、`doc` の部品を今の位置（値 0 の位置）に置いたもの。パートなら、置いて眺めるだけのものになる。
/// 戻り値は、ファイルの中身と、手で動かせる所の数。
pub fn written(ws: &mut Workspace, doc: &str, mut objects: Vec<MeshObject>) -> Result<(Vec<u8>, usize)> {
    objects.retain(|o| !o.tri.is_empty()); // 形の無いものは USDZ に入らないので、動きからも外す
    let is_assembly = ws.kind(doc)? == "assembly";
    let mut scene = Scene {
        names: usdz::names(&objects),
        owners: vec![None; objects.len()],
        objects: &objects,
        by_mates: is_assembly && !has_settings(ws, doc)?,
        joints: vec![],
        lights: vec![],
        actions: vec![],
        bodies: vec![],
        steps: vec![],
    };
    if is_assembly {
        scene.add(ws, doc, None, None)?;
    }
    let movable = scene.joints.len() + scene.bodies.len();
    let motion = scene.motion(&ws.entry(doc)?.name);
    let motion = serde_json::to_vec_pretty(&motion).map_err(|e| Error(e.to_string()))?;
    let files = [
        ("model.usdz", &usdz::written(&objects)?[..]),
        ("motion.json", &motion),
    ];
    Ok((stored(&files)?, movable))
}
