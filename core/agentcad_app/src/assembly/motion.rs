//! 手で動かすときの動き（D173）: 扉・引き出し・ボタンと、光る部品。
//!
//! 合致とは別のもの。合致は部品の位置を決め、動きは、決まった位置（値 0）からどう動くかを決める。CAD データの姿勢は変えない。
//! 軸は面の名前で覚えるので、部品の寸法を変えても付いてくる。使うのは画面での試しと、Vision Pro 向けの書き出し（[`crate::cadscene`]）。

use std::collections::{HashSet, VecDeque};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::{Assembly, Geometry, Joint, Mate, MateKind, Ref};
use crate::error::{fail, Error, Result};
use crate::geom::{add, along, cross, dot, norm, scale, sub, unit, P3};
use crate::part::appearance::normalized_color;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionKind {
    /// 軸のまわりに回る。値は度
    Hinge,
    /// 向きに沿って滑る。値は mm
    Slide,
    /// `max` まで押し込め、離すと戻る。値は mm
    Button,
}

/// 光る部品。ボタンなら入っている間、扉・引き出しなら開いている間、その色で光る。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lamp {
    pub part: String,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub name: String,
    pub kind: MotionKind,
    /// いっしょに動く部品。
    pub parts: Vec<String>,
    /// 載っている相手の動き（扉に付いたボタンなら、その扉）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// 軸・向きを決める面。円筒 1 つ（軸）、平面 1 つ（法線）、平面 2 つ（交わる線）。空なら、合致が残している動き
    #[serde(default)]
    pub axis: Vec<Ref>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub min: f64,
    pub max: f64,
    /// ひとりでに動くときの速さ（1 秒に進む量）。無ければ、端から端まで決まった時間で動く。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// 押しつける力の上限（N·mm。回る動きだけ）。付けると、部品は力で動き、物に当たると止まる（つかむ爪など。D175）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<f64>,
    /// ボタンを押すたびに、入・切が替わる。
    #[serde(default)]
    pub latching: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lamps: Vec<Lamp>,
    /// ボタンで開け閉めする扉・引き出しの動き。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drives: Vec<String>,
}

/// 合致だけで組んだ部品の動き方（[`Assembly::mated_moves`]）。
pub struct MatedMove {
    /// 合致が残している動き。無ければ、`on` にくっついて動くだけ。
    pub joint: Option<Joint>,
    /// 載っている相手（合致でつながった、固定した部品に近い側の部品）。
    pub on: String,
}

/// 平面 2 つの交わる線（通る点は、1 つ目の平面の原点にいちばん近い所）。平行なら `None`。
fn crossing((o1, n1): (P3, P3), (o2, n2): (P3, P3)) -> Option<(P3, P3)> {
    let (n1, n2) = (unit(n1), unit(n2));
    let u = cross(n1, n2);
    let square = dot(u, u);
    if square < 1e-6 {
        return None;
    }
    let (d1, d2) = (dot(n1, o1), dot(n2, o2));
    let at = add(scale(cross(n2, u), d1 / square), scale(cross(u, n1), d2 / square));
    Some((along(at, u, dot(sub(o1, at), u) / square), unit(u)))
}

impl Assembly {
    /// 動きの軸・向き（ワールドの座標）: 通る点と、値の増える向きの単位ベクトル。
    pub fn motion_axis(&self, m: &Motion) -> Result<(P3, P3)> {
        let faces: Vec<Geometry> = m.axis.iter().map(|r| self.world(r)).collect::<Result<_>>()?;
        let (origin, direction) = match (&faces[..], m.kind) {
            ([], kind) => {
                let slides = kind != MotionKind::Hinge;
                let found = self.joints()?.into_iter();
                let mut found = found.filter(|j| j.slides == slides && m.parts.contains(&j.comp));
                match found.next() {
                    Some(j) => (j.origin, unit(j.direction)),
                    None if slides => fail!("動く向きの面を選んでください"),
                    None => fail!("回る軸の面を選んでください（円筒の面 1 つか、平らな面 2 つ）"),
                }
            }
            (
                [Geometry::Axis {
                    origin, direction, ..
                }],
                _,
            ) => (*origin, unit(*direction)),
            ([Geometry::Plane { .. }], MotionKind::Hinge) => {
                fail!("回る軸には、もう 1 つ平らな面を選んでください（2 つの面の交わる線が軸になります）")
            }
            // 面をクリックした向き: 引き出しは手前へ出て、ボタンは奥へ入る
            ([Geometry::Plane { origin, normal }], MotionKind::Slide) => (*origin, unit(*normal)),
            ([Geometry::Plane { origin, normal }], MotionKind::Button) => {
                (*origin, scale(unit(*normal), -1.0))
            }
            (
                [Geometry::Plane {
                    origin: o1,
                    normal: n1,
                }, Geometry::Plane {
                    origin: o2,
                    normal: n2,
                }],
                _,
            ) => match crossing((*o1, *n1), (*o2, *n2)) {
                Some(line) => line,
                None => fail!("2 つの面が平行なので、軸が決まりません"),
            },
            _ => fail!("軸には、円筒の面 1 つか、平らな面 1 つか 2 つを選んでください"),
        };
        Ok((origin, if m.flip { scale(direction, -1.0) } else { direction }))
    }

    /// 動きの設定が無いときの動き（D178）: 固定した部品から合致をたどり、部品ごとに、先にたどった部品に対して残っている動きを 1 つ選ぶ。
    /// 先の部品は手前の部品に載る（腕を回すと、手も付いてくる）。輪になったリンクは解かない。固定した部品から続いていない部品は、
    /// つながりの中の最初の部品を固定とみなす。たどる順（`on` がいつも先）に返す。
    pub fn mated_moves(&self) -> IndexMap<String, MatedMove> {
        let d = &self.definition;
        let other = |m: &Mate, id: &str| m.refs[usize::from(m.refs[0].0 == id)].0.clone();
        // 軸でつながった部品を先にたどる。端面を枠に合わせただけの歯車が、軸の持ち主より先にならないように
        let (mut by_axis, mut by_face) = (VecDeque::new(), VecDeque::new());
        let fixed = d.components.iter().filter(|(_, c)| c.fixed);
        by_axis.extend(fixed.map(|(id, _)| id.clone()));
        let mut starts = d.components.keys().cloned();
        let mut seen: HashSet<String> = by_axis.iter().cloned().collect();
        let mut out = IndexMap::new();
        while let Some(id) = by_axis
            .pop_front()
            .or_else(|| by_face.pop_front())
            .or_else(|| starts.next())
        {
            let is_new = seen.insert(id.clone());
            if !is_new && !d.components[&id].fixed {
                continue;
            }
            let mates = d.mates.values().filter(|m| !m.suppressed && m.touches(&id));
            let (mut inner, outer): (Vec<&Mate>, Vec<&Mate>) =
                mates.partition(|m| seen.contains(&other(m, &id)));
            for m in outer {
                let is_axis = matches!(m.kind, MateKind::Concentric | MateKind::Lock);
                let queue = if is_axis { &mut by_axis } else { &mut by_face };
                queue.push_back(other(m, &id));
            }
            // 固定した部品だけで場所が決まるなら（シリンダーの中のピストンなど）、ほかの動く部品には載せない
            let ground = inner.iter().copied();
            let ground: Vec<&Mate> = ground.filter(|m| d.components[&other(m, &id)].fixed).collect();
            if self.holds(&ground) {
                inner = ground;
            }
            let axis = inner.iter().find(|m| m.kind == MateKind::Concentric);
            if let Some(base) = axis.or(inner.first()).filter(|_| is_new) {
                let (joint, on) = (self.left_to_move(&id, &inner), other(base, &id));
                out.insert(id, MatedMove { joint, on });
            }
        }
        out
    }

    /// 相手の軸か、平行でない 2 つの平面で、横の位置を決めているか。
    fn holds(&self, mates: &[&Mate]) -> bool {
        let is_place = |m: &&&Mate| matches!(m.kind, MateKind::Coincident | MateKind::Distance);
        let normals: Vec<P3> = mates
            .iter()
            .filter(is_place)
            .flat_map(|m| self.normals(m))
            .collect();
        let crosses = |n: &P3| normals.iter().any(|o| norm(cross(*n, *o)) > 0.05);
        mates.iter().any(|m| m.kind == MateKind::Concentric) || normals.iter().any(crosses)
    }

    /// 合致の平面の向き。
    fn normals(&self, m: &Mate) -> Vec<P3> {
        let ends = m.refs.iter().filter_map(|r| self.world(r).ok());
        let normals = ends.filter_map(|g| match g {
            Geometry::Plane { normal, .. } => Some(unit(normal)),
            _ => None,
        });
        normals.collect()
    }

    /// `mates` が残している動きのうち、いちばんありそうなもの。残っていないか、合致の相手の面が無ければ `None`。
    fn left_to_move(&self, id: &str, mates: &[&Mate]) -> Option<Joint> {
        if mates.iter().any(|m| m.kind == MateKind::Lock) {
            return None;
        }
        let joints = self.joints_left(id, mates.iter().copied()).ok()?;
        let joint = joints.into_iter().next()?;
        // 「動かしてみる」は、端面が付いていても軸に沿って動かせる。ここでは、付いているものは外さない
        let is_stopped = |m: &&Mate| {
            m.kind == MateKind::Coincident
                && self
                    .normals(m)
                    .iter()
                    .any(|n| dot(*n, unit(joint.direction)).abs() > 0.05)
        };
        (!joint.slides || !mates.iter().any(is_stopped)).then_some(joint)
    }

    pub fn motion(&self, id: &str) -> Result<&Motion> {
        let found = self.definition.motions.get(id);
        found.ok_or_else(|| Error(format!("動き {id} がありません")))
    }

    /// 動きを入れる（`id` を省くと、新しく作る）。つじつまの合わないものは断る。戻り値は ID。
    pub fn set_motion(&mut self, id: Option<&str>, mut m: Motion) -> Result<String> {
        if let Some(id) = id {
            self.motion(id)?;
        }
        self.check_motion(id, &mut m)?;
        self.motion_axis(&m)?;
        let id = id.map_or_else(|| self.free_motion(), String::from);
        self.definition.motions.insert(id.clone(), m);
        Ok(id)
    }

    fn free_motion(&self) -> String {
        let mut ids = (1..).map(|n| format!("Motion{n}"));
        ids.find(|id| !self.definition.motions.contains_key(id))
            .unwrap_or_default()
    }

    fn check_motion(&self, id: Option<&str>, m: &mut Motion) -> Result<()> {
        let is_button = m.kind == MotionKind::Button;
        m.name = m.name.trim().into();
        if m.name.is_empty() {
            fail!("動きの名前を入れてください");
        }
        if m.parts.is_empty() {
            fail!("動かす部品を選んでください");
        }
        let others = || {
            self.definition
                .motions
                .iter()
                .filter(|(other, _)| Some(other.as_str()) != id)
        };
        for (i, part) in m.parts.iter().enumerate() {
            self.component(part)?;
            if m.parts[..i].contains(part) {
                fail!("部品 {part} が 2 回入っています");
            }
            if let Some((_, other)) = others().find(|(_, o)| o.parts.contains(part)) {
                fail!("部品 {part} は、もう「{}」で動きます", other.name);
            }
        }
        if !m.min.is_finite() || !m.max.is_finite() || m.min > 0.0 || m.max <= 0.0 {
            fail!("動く範囲は、最小 ≦ 0 < 最大 にしてください（今の位置が 0）");
        }
        if is_button && m.min != 0.0 {
            fail!("ボタンの最小は 0 にしてください");
        }
        if !is_button && (m.latching || !m.drives.is_empty()) {
            fail!("入・切の切り替えと、ほかを動かすことは、ボタンだけに付けられます");
        }
        let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(m.speed) || !positive(m.force) {
            fail!("速さと力の上限は、0 より大きくしてください");
        }
        if m.force.is_some() && m.kind != MotionKind::Hinge {
            fail!("力の上限は、回る動きだけに付けられます");
        }
        if let Some(part) = m.parts.iter().find(|p| self.definition.loose.contains_key(*p)) {
            fail!("部品 {part} は自由に動く部品なので、動きは付けられません");
        }
        for (i, lamp) in m.lamps.iter_mut().enumerate() {
            self.component(&lamp.part)?;
            let taken = |(_, o): &(&String, &Motion)| o.lamps.iter().any(|l| l.part == lamp.part);
            if let Some((_, other)) = others().find(taken) {
                fail!("部品 {} は、もう「{}」で光ります", lamp.part, other.name);
            }
            let Some(color) = normalized_color(&serde_json::json!(lamp.color))? else {
                fail!("ランプ {} の色を決めてください", i + 1);
            };
            lamp.color = color;
        }
        for (i, lamp) in m.lamps.iter().enumerate() {
            if m.lamps[..i].iter().any(|l| l.part == lamp.part) {
                fail!("ランプ {} が 2 回入っています", lamp.part);
            }
        }
        for target in &m.drives {
            if self.motion(target)?.kind == MotionKind::Button {
                fail!("ボタンで動かせるのは、扉と引き出しだけです");
            }
        }
        // 種類を変えると、ほかのボタンの「動かす相手」がボタンになることがある
        if let (true, Some(id)) = (is_button, id) {
            if let Some((_, other)) = others().find(|(_, o)| o.drives.iter().any(|d| d == id)) {
                fail!("「{}」が動かす相手なので、ボタンにはできません", other.name);
            }
        }
        if let Some(id) = id {
            self.check_in_sequence(id, m)?;
            if let (Some(_), Some((_, other))) =
                (m.force, others().find(|(_, o)| o.on.as_deref() == Some(id)))
            {
                fail!("「{}」が載っているので、力の上限は付けられません", other.name);
            }
        }
        if let Some(base) = m.on.as_deref() {
            if self.motion(base)?.force.is_some() {
                fail!("力の上限を付けた動きには、ほかの動きを載せられません");
            }
        }
        let mut next = m.on.as_deref();
        while let Some(base) = next {
            if Some(base) == id {
                fail!("載っている相手をたどると、自分に戻ります");
            }
            next = self.motion(base)?.on.as_deref();
        }
        Ok(())
    }

    /// 部品か動きが消えたあとの片付け。動かす部品が無くなった動きも消す。
    /// 軸の面の部品が消えた動きは、黙って別の軸にせず残す（状態に理由が出る）。
    pub(super) fn prune_motions(&mut self) {
        let d = &mut self.definition;
        for m in d.motions.values_mut() {
            m.parts.retain(|p| d.components.contains_key(p));
            m.lamps.retain(|l| d.components.contains_key(&l.part));
        }
        d.motions.retain(|_, m| !m.parts.is_empty());
        let left: Vec<String> = d.motions.keys().cloned().collect();
        for m in d.motions.values_mut() {
            m.drives.retain(|t| left.contains(t));
            m.on.take_if(|on| !left.contains(on));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_planes_cross_in_a_line() {
        // x = 30 の面と、z = -5 の面 → (30, y, -5) を通る縦の線。点は 1 つ目の原点の高さ
        let (at, u) = crossing(
            ([30.0, 7.0, 99.0], [2.0, 0.0, 0.0]),
            ([1.0, 2.0, -5.0], [0.0, 0.0, 1.0]),
        )
        .unwrap();
        assert!(norm(sub(at, [30.0, 7.0, -5.0])) < 1e-12, "{at:?}");
        assert!(norm(sub(u, [0.0, -1.0, 0.0])) < 1e-12, "{u:?}");
        // 斜めの面: 60° 傾いた面どうしでも、両方の面の上にある
        let (n1, n2) = ([1.0, 1.0, 0.5], [0.2, -1.0, 3.0]);
        let (o1, o2) = ([4.0, 5.0, 6.0], [-7.0, 8.0, 9.0]);
        let (at, u) = crossing((o1, n1), (o2, n2)).unwrap();
        for (o, n) in [(o1, n1), (o2, n2)] {
            assert!(dot(sub(at, o), n).abs() < 1e-9 && dot(u, n).abs() < 1e-9);
        }
        assert!(crossing(([0.0; 3], [0.0, 1.0, 0.0]), ([9.0; 3], [0.0, -1.0, 0.0])).is_none());
    }
}
