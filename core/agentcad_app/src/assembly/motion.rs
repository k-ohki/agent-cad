//! 手で動かすときの動き（D173）: 扉・引き出し・ボタンと、光る部品。
//!
//! 合致とは別のもの。合致は部品の位置を決め、動きは、決まった位置（値 0）からどう動くかを決める。CAD データの姿勢は変えない。
//! 軸は面の名前で覚えるので、部品の寸法を変えても付いてくる。使うのは画面での試しと、Vision Pro 向けの書き出し（[`crate::cadscene`]）。

use serde::{Deserialize, Serialize};

use super::{Assembly, Geometry, Ref};
use crate::error::{fail, Error, Result};
use crate::geom::{add, along, cross, dot, scale, sub, unit, P3};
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
    use crate::geom::norm;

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
