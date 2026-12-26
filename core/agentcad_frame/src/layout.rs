//! 線に断面を当てはめ、接続部での切り口を決める。
//!
//! 線が材の中心を通る。線の端が集まる点（接続部）では、材に順番があり、先の材が通って、あとの材はその側面に突き当たる。
//! 留めにした 2 本は、間の角を半分に分ける平面で切る。線の途中に端が乗っているときは、途中の線の材がいつも通る。
//! 材は外形の箱として扱い、断面の形は見ない。だから断面を差し替えても、決まりは同じ。

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::solid::{Plane, Solid};
use crate::wire::Wire;
use crate::{add, cross, dot, norm, scale, sub, unit, Axis, Result, P3, PARALLEL, SAME};

/// 当てはめる線。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub points: IndexMap<String, P3>,
    /// 線 → 両端の点
    pub lines: IndexMap<String, [String; 2]>,
}

impl From<&Wire> for Path {
    fn from(w: &Wire) -> Path {
        Path {
            points: w.points.iter().map(|(id, p)| (id.clone(), p.at)).collect(),
            lines: w.lines.clone(),
        }
    }
}

/// 1 本ごとの断面。`key` は断面の名前（切断リストで分ける）。
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub key: String,
    /// 外形の幅と高さ
    pub size: [f64; 2],
    /// 線のまわりに回す角度（度）
    pub angle: f64,
}

/// 接続部 1 つの決まり。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Joint {
    /// 先に通す順の材。書かないものは、そのあとに、全体の決まりの順で続く。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// 初めの 2 本を、留め（角を半分ずつ斜めに切る）にする。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub miter: bool,
}

/// 材の端。
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    /// 接続部の点
    pub node: String,
    /// 切り口（2 本に突き当たるときは 2 枚）
    pub cuts: Vec<Plane>,
}

/// 置いた材 1 本。
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// 線の ID
    pub id: String,
    pub label: String,
    /// 線の始めの点と、始めから終わりへの向き
    pub from: P3,
    pub along: P3,
    /// 断面の幅と高さの向き。`wide × high = along`
    pub wide: P3,
    pub high: P3,
    pub bar: Bar,
    pub ends: [End; 2],
    pub solid: Solid,
}

impl Member {
    /// 側面: 名前と平面。
    pub fn sides(&self) -> [(&'static str, Plane); 4] {
        sides(self.from, self.wide, self.high, self.bar.size)
    }

    /// 線の始めの点から測った、材の始めと終わり（いちばん長い所）。
    pub fn span(&self) -> [f64; 2] {
        let start = dot(self.from, self.along);
        self.solid.range(self.along).map(|v| v - start)
    }

    pub fn length(&self) -> f64 {
        let [a, b] = self.span();
        b - a
    }

    /// 両端の切り口の、直角からの傾き（度）。
    pub fn slants(&self) -> [f64; 2] {
        [0, 1].map(|k| {
            let slant = |c: &Plane| dot(c.out, self.along).abs().min(1.0).acos().to_degrees();
            self.ends[k].cuts.iter().map(slant).fold(0.0, f64::max)
        })
    }
}

/// 接続部の様子。
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub at: P3,
    /// ここを途中で通り抜ける材
    pub passing: Vec<String>,
    /// ここに端がある材（通す順）
    pub members: Vec<String>,
    pub miter: bool,
    /// 留めを選べるか（初めの 2 本が、まっすぐ並んでいない）
    pub can_miter: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub members: Vec<Member>,
    pub nodes: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// 接続部で先に通す材の向き
    pub first: Axis,
    /// 点 → その接続部だけの決まり
    pub joints: IndexMap<String, Joint>,
}

/// 材の数の上限。
pub const MOST: usize = 200;

fn sides(at: P3, wide: P3, high: P3, [w, h]: [f64; 2]) -> [(&'static str, Plane); 4] {
    let side = |name, out: P3, half: f64| {
        let at = add(at, scale(out, half));
        (name, Plane { at, out })
    };
    [
        side("w+", wide, w / 2.0),
        side("w-", scale(wide, -1.0), w / 2.0),
        side("h+", high, h / 2.0),
        side("h-", scale(high, -1.0), h / 2.0),
    ]
}

/// 断面の向き: 高さは上（柱では手前）を向く。そこから `angle` 度回す。
fn upright(along: P3, angle: f64) -> (P3, P3) {
    let up = match along[1].abs() > PARALLEL {
        true => [0.0, 0.0, 1.0],
        false => [0.0, 1.0, 0.0],
    };
    let high = unit(sub(up, scale(along, dot(up, along))));
    let wide = cross(high, along);
    let (sin, cos) = angle.to_radians().sin_cos();
    // 90° の倍数で、丸めの誤差を残さない
    let [sin, cos] = [sin, cos].map(|v| if v.abs() < 1e-12 { 0.0 } else { v });
    let turned = |a: P3, b: P3| add(scale(a, cos), scale(b, sin));
    (turned(wide, high), turned(high, scale(wide, -1.0)))
}

fn label(id: &str, along: P3) -> String {
    let is = |k: usize| along[k].abs() > PARALLEL;
    let kind = match (is(1), is(0), is(2)) {
        (true, ..) => "支柱",
        (_, true, _) => "横材",
        (.., true) => "奥行材",
        _ => "斜材",
    };
    format!("{kind} {id}")
}

/// 切り口を決める前の材。
struct Raw {
    id: String,
    label: String,
    from: P3,
    to: P3,
    along: P3,
    wide: P3,
    high: P3,
    bar: Bar,
    nodes: [String; 2],
    ends: [Vec<Plane>; 2],
}

/// 接続部に集まる端 1 つ。
#[derive(Clone, Copy)]
struct Tip {
    member: usize,
    end: usize,
}

impl Raw {
    fn sides(&self) -> [(&'static str, Plane); 4] {
        sides(self.from, self.wide, self.high, self.bar.size)
    }

    /// 材の長手の 4 本の角の、線からのずれ。
    fn ridges(&self) -> [P3; 4] {
        let [w, h] = self.bar.size.map(|v| v / 2.0);
        [[w, h], [w, -h], [-w, h], [-w, -h]].map(|[a, b]| add(scale(self.wide, a), scale(self.high, b)))
    }

    /// 端 `end` の接続部から離れる向き。
    fn away(&self, end: usize) -> P3 {
        scale(self.along, [1.0, -1.0][end])
    }

    /// 線の端で、まっすぐ切る平面。
    fn square(&self, end: usize) -> Plane {
        Plane {
            at: [self.from, self.to][end],
            out: scale(self.away(end), -1.0),
        }
    }

    fn solid(&self, ends: [&[Plane]; 2]) -> Solid {
        let sides = self.sides().map(|(_, s)| s);
        Solid::of(sides.into_iter().chain(ends.concat()).collect())
    }

    /// 端 `end` を `cuts` で切り、反対の端は線の端までとした形。接続部のまわりで、当たるかを見るのに使う。
    fn near(&self, end: usize, cuts: &[Plane]) -> Solid {
        let far = [self.square(1 - end)];
        match end {
            0 => self.solid([cuts, &far]),
            _ => self.solid([&far, cuts]),
        }
    }

    /// `u` の向きから突き当たる材を、受ける側面。
    fn faced(&self, u: P3) -> Plane {
        let sides = self.sides().map(|(_, s)| s);
        let toward = |s: &&Plane| dot(s.out, u);
        *sides
            .iter()
            .max_by(|a, b| toward(a).total_cmp(&toward(b)))
            .unwrap_or(&sides[0])
    }
}

/// 相手の側面を、突き当たる材の切り口にする。
fn against(face: Plane) -> Plane {
    Plane {
        at: face.at,
        out: scale(face.out, -1.0),
    }
}

/// 材を全部置く。`bar` は、線の ID → 断面。`without` は材を置かない線。
pub fn lay(path: &Path, without: &[String], rules: &Rules, bar: impl Fn(&str) -> Bar) -> Result<Laid> {
    let mut raws = Vec::new();
    // 同じ位置の点は、先のものにまとめる
    let same = |id: &String| -> Result<(String, P3)> {
        let at = *path
            .points
            .get(id)
            .ok_or_else(|| format!("点 {id} がありません"))?;
        let found = path.points.iter().find(|(_, &p)| norm(sub(p, at)) < SAME);
        Ok(found.map_or((id.clone(), at), |(id, p)| (id.clone(), *p)))
    };
    for (id, [a, b]) in path.lines.iter().filter(|(id, _)| !without.contains(id)) {
        let ((a, from), (b, to)) = (same(a)?, same(b)?);
        let run = sub(to, from);
        if norm(run) < SAME {
            return Err(format!("線 {id} の長さがありません"));
        }
        let (along, bar) = (unit(run), bar(id));
        if !(bar.size.iter().all(|v| v.is_finite() && *v > 0.0) && bar.angle.is_finite()) {
            return Err(format!("材 {id} の断面か角度が使えません"));
        }
        let (wide, high) = upright(along, bar.angle);
        raws.push(Raw {
            id: id.clone(),
            label: label(id, along),
            from,
            to,
            along,
            wide,
            high,
            bar,
            nodes: [a, b],
            ends: [vec![], vec![]],
        });
    }
    if raws.is_empty() {
        return Err("材にする線がありません".into());
    }
    if raws.len() > MOST {
        return Err(format!("材が多すぎます（{MOST} 本まで）"));
    }
    let mut tips: IndexMap<String, Vec<Tip>> = IndexMap::new();
    for (member, raw) in raws.iter().enumerate() {
        for (end, node) in raw.nodes.iter().enumerate() {
            tips.entry(node.clone()).or_default().push(Tip { member, end });
        }
    }
    let mut nodes = Vec::new();
    for (id, tips) in tips {
        nodes.push(join(&mut raws, id, tips, rules)?);
    }
    let members: Vec<Member> = raws.into_iter().map(finished).collect::<Result<_>>()?;
    for (i, a) in members.iter().enumerate() {
        if let Some(b) = members[..i].iter().find(|b| a.solid.enters(&b.solid)) {
            return Err(format!(
                "「{}」と「{}」がぶつかります（交わる所に点を置いて線を分けるか、接続部の通す順を変えてください）",
                b.label, a.label
            ));
        }
    }
    Ok(Laid { members, nodes })
}

/// 接続部 1 つの切り口を、材の `ends` に入れる。
fn join(raws: &mut [Raw], id: String, mut tips: Vec<Tip>, rules: &Rules) -> Result<Node> {
    let at = {
        let t = tips[0];
        [raws[t.member].from, raws[t.member].to][t.end]
    };
    let joint = rules.joints.get(&id).cloned().unwrap_or_default();
    let place = |t: &Tip| {
        let raw = &raws[t.member];
        let listed = joint.order.iter().position(|m| *m == raw.id);
        // 軸に沿う材が先で、斜めの材（筋交い）はあと。その中では、決まりの向きに近いものから。残りは、縦・横の順
        let slanted = raw.along.iter().all(|v| v.abs() <= PARALLEL);
        let lean = [rules.first.index(), 1, 0].map(|k| (-raw.along[k].abs() * 1e6).round() as i64);
        (listed.unwrap_or(usize::MAX), slanted, lean, t.member)
    };
    tips.sort_by_key(place);
    let passing: Vec<usize> = (0..raws.len())
        .filter(|&i| {
            let r = &raws[i];
            let (t, end) = (dot(sub(at, r.from), r.along), norm(sub(r.to, r.from)));
            t > SAME && t < end - SAME && norm(sub(at, add(r.from, scale(r.along, t)))) < SAME
        })
        .collect();
    let lined = |a: P3, b: P3| dot(a, b).abs() > PARALLEL;
    let away = |t: Tip| raws[t.member].away(t.end);
    let can_miter = passing.is_empty() && tips.len() > 1 && !lined(away(tips[0]), away(tips[1]));
    let miter = joint.miter && can_miter;

    let mut done: Vec<(Tip, Vec<Plane>)> = Vec::new();
    for (i, &tip) in tips.iter().enumerate() {
        let (raw, u) = (&raws[tip.member], away(tip));
        let mut cuts: Vec<Plane> = Vec::new();
        if miter && i < 2 {
            let out = unit(sub(away(tips[1 - i]), u));
            cuts.push(Plane { at, out });
        } else {
            // 先の材の側面で切る。2 つ目からは、まだ当たるときだけ
            let through = passing.iter().map(|&k| {
                let r = &raws[k];
                (r, r.solid([&[r.square(0)], &[r.square(1)]]))
            });
            let before = done.iter().map(|(t, cuts)| {
                let r = &raws[t.member];
                (r, r.near(t.end, cuts))
            });
            for (other, solid) in through.chain(before) {
                if lined(other.along, u) {
                    continue;
                }
                if cuts.is_empty() || raw.near(tip.end, &cuts).enters(&solid) {
                    cuts.push(against(other.faced(u)));
                }
            }
        }
        if cuts.is_empty() {
            let mut end = raw.square(tip.end);
            // 通る材は、突き当たる材の外側の面まで伸ばす。まっすぐ続く相手がいれば、そこで分ける
            let others = tips.iter().filter(|t| t.member != tip.member);
            if passing.is_empty() && !others.clone().any(|&t| lined(away(t), u)) {
                let reach = others.flat_map(|&t| {
                    let (b, v) = (&raws[t.member], away(t));
                    let face = raw.faced(v);
                    b.ridges().map(|r| {
                        let p = add(at, r);
                        dot(sub(add(p, scale(v, face.reach(p, v))), at), u)
                    })
                });
                end.at = add(at, scale(u, reach.fold(0.0, f64::min)));
            }
            cuts.push(end);
        }
        done.push((tip, cuts));
    }
    let node = Node {
        id,
        at,
        passing: passing.iter().map(|&i| raws[i].id.clone()).collect(),
        members: tips.iter().map(|t| raws[t.member].id.clone()).collect(),
        miter,
        can_miter,
    };
    for (tip, cuts) in done {
        raws[tip.member].ends[tip.end] = cuts;
    }
    Ok(node)
}

fn finished(raw: Raw) -> Result<Member> {
    // 長手の角のどれもが、始めの切り口から終わりの切り口まで残っていること
    let kept = |ridge: P3| {
        let from = add(raw.from, ridge);
        let reach = |cuts: &[Plane]| -> Vec<f64> { cuts.iter().map(|c| c.reach(from, raw.along)).collect() };
        let start = reach(&raw.ends[0]).into_iter().fold(f64::NEG_INFINITY, f64::max);
        let end = reach(&raw.ends[1]).into_iter().fold(f64::INFINITY, f64::min);
        end - start > SAME
    };
    if !raw.ridges().into_iter().all(kept) {
        return Err(format!(
            "「{}」の長さが残りません（線を長くするか、細い断面にしてください）",
            raw.label
        ));
    }
    let solid = raw.solid([&raw.ends[0], &raw.ends[1]]);
    let [a, b] = raw.ends;
    let [start, end] = raw.nodes;
    Ok(Member {
        id: raw.id,
        label: raw.label,
        from: raw.from,
        along: raw.along,
        wide: raw.wide,
        high: raw.high,
        bar: raw.bar,
        ends: [End { node: start, cuts: a }, End { node: end, cuts: b }],
        solid,
    })
}
