//! 直角に突き当たる角の内側に付ける、L 形の金具（形は見た目の目安）。
//!
//! 置ける側を形から探す: 片方の脚が材の側面に、もう片方が相手の側面に、はみ出さずに付き、ほかの材や金具に当たらない所。

use crate::layout::Member;
use crate::solid::{Plane, Solid};
use crate::{add, cross, dot, scale, sub, P3, PARALLEL, SAME};

/// 置いた金具。角の点から、`arms` の 2 つの向きへ脚が伸びる。
#[derive(Clone, Debug, PartialEq)]
pub struct Bracket {
    /// 名前: `<材の ID>.<端 0 / 1><側>`
    pub id: String,
    /// 角の点（幅の中央）
    pub corner: P3,
    /// 材に沿う脚と、相手に沿う脚の向き（単位ベクトル）
    pub arms: [P3; 2],
    /// 脚の長さ
    pub leg: f64,
    pub width: f64,
}

/// 脚の板の厚さと、両側のリブの厚さ（脚の長さに対する比）。
pub const PLATE: f64 = 0.15;
pub const RIB: f64 = 0.1;
/// 金具の幅（いちばん細い材の幅に対する比）。
const WIDTH: f64 = 0.9;

impl Bracket {
    fn solid(&self) -> Solid {
        let [a, b] = self.arms;
        let n = cross(a, b);
        let side = |at: P3, out: P3| Plane { at, out };
        let shifted = |by: P3, s: f64| add(self.corner, scale(by, s));
        Solid::of(vec![
            side(self.corner, scale(a, -1.0)),
            side(self.corner, scale(b, -1.0)),
            side(shifted(a, self.leg), a),
            side(shifted(b, self.leg), b),
            side(shifted(n, self.width / 2.0), n),
            side(shifted(n, -self.width / 2.0), scale(n, -1.0)),
        ])
    }

    /// 脚 `arm` の付く面が、`solid` からはみ出さないか。
    fn rests(&self, arm: usize, solid: &Solid) -> bool {
        let n = cross(self.arms[0], self.arms[1]);
        [0.0, self.leg].into_iter().all(|t| {
            [-0.5, 0.5].into_iter().all(|s| {
                let p = add(self.corner, scale(self.arms[arm], t));
                solid.holds(add(p, scale(n, s * self.width)))
            })
        })
    }
}

/// 端 1 つに、`each` 個（2 まで）ずつ付ける。
pub fn brackets(members: &[Member], each: usize) -> Vec<Bracket> {
    let mut out: Vec<Bracket> = Vec::new();
    let mut taken: Vec<Solid> = Vec::new();
    // 骨組みの中央の側を先に使う
    let middle = [0, 1, 2].map(|k| {
        let mut along = [0.0; 3];
        along[k] = 1.0;
        let ranges = members.iter().map(|m| m.solid.range(along));
        let whole = ranges.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| {
            [a.min(c), b.max(d)]
        });
        (whole[0] + whole[1]) / 2.0
    });
    for m in members {
        for end in 0..2 {
            let [cut] = m.ends[end].cuts[..] else {
                continue;
            };
            if dot(cut.out, m.along).abs() < PARALLEL {
                continue;
            }
            let mut count = 0;
            for (name, side) in sides(m, middle) {
                if count == each {
                    break;
                }
                let Some(found) = fitted(members, m, cut, side) else {
                    continue;
                };
                let solid = found.solid();
                let is_free = |s: &Solid| !s.enters(&solid);
                if !members.iter().all(|m| is_free(&m.solid)) || !taken.iter().all(is_free) {
                    continue;
                }
                out.push(Bracket {
                    id: format!("{}.{end}{name}", m.id),
                    ..found
                });
                taken.push(solid);
                count += 1;
            }
        }
    }
    out
}

/// 金具を付ける側の候補。上下を先に、同じくらいの傾きでは骨組みの中央の側を先に。
fn sides(m: &Member, middle: P3) -> Vec<(&'static str, Plane)> {
    let mut all = m.sides().to_vec();
    all.sort_by_key(|(_, s)| {
        let level = (-s.out[1].abs() * 1e6).round() as i64;
        let toward = dot(sub(middle, m.from), s.out);
        (level, (-toward * 1e3).round() as i64)
    });
    all
}

/// 切り口 `cut` の角の `side` 側に付けた金具。相手の材に付かなければ `None`。
fn fitted(members: &[Member], m: &Member, cut: Plane, side: Plane) -> Option<Bracket> {
    let corner = add(side.at, scale(m.along, cut.reach(side.at, m.along)));
    let thin = |m: &Member| m.bar.size[0].min(m.bar.size[1]);
    members.iter().filter(|o| o.id != m.id).find_map(|other| {
        // 相手の側面が、切り口と背中合わせに重なっている
        let is_met = |s: &Plane| dot(s.out, cut.out) < -PARALLEL && s.height(corner).abs() < SAME;
        if !other.sides().iter().any(|(_, s)| is_met(s)) {
            return None;
        }
        let leg = thin(m).min(thin(other));
        let found = Bracket {
            id: String::new(),
            corner,
            arms: [scale(cut.out, -1.0), side.out],
            leg,
            width: WIDTH * leg,
        };
        (found.rests(0, &m.solid) && found.rests(1, &other.solid)).then_some(found)
    })
}
