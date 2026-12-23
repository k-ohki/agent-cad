//! エンティティ オフセット: つながった線・円弧を、同じ側へ一定の距離だけ離して写す。

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::{owned, Entity, Sketch, EPS};
use crate::curves2::{distance as length_between, Curve, P2};
use crate::error::{fail, Result};

/// 要素と、鎖の進行方向（+1: 要素の定義どおり / −1: 逆向き）。
type Chain = Vec<(String, f64)>;

/// 新しい端点。
#[derive(Default)]
struct Ends {
    /// (要素, 元の端点) → 新しい点
    new: HashMap<(String, String), String>,
    /// 正接でつながる元の端点 → 2 つの要素（片方は必ず円弧）
    smooth: HashMap<String, [String; 2]>,
}

impl Sketch {
    /// 要素を `distance` だけ離して写す（一般的な 3D CAD のエンティティ オフセット）。新しい要素の ID を返す。
    /// - つながった線・円弧は鎖として同じ側へオフセットし、端点は新しい交点で共有する
    /// - 線は「平行 + 元の線からの距離」、円・円弧は中心を共有して「半径の差」（offset 拘束）
    /// - 正接でつながる所（線と円弧、円弧と円弧）は、交点が重根になって解が不安定になるので別の形で決める:
    ///   新しい端点を「元の端点と円弧の中心を結ぶ線の上」に置き（collinear）、その端点を通る線からは距離を
    ///   （両端とも正接なら平行も）外し、後から処理する円弧からは半径の差を外す（D45）
    /// - 最初の寸法が親。`link`（"<フィーチャーID>." の形）を渡すと、残りは親を式で参照する（1 つ変えれば全部変わる）
    /// - `side`: オフセットする側の点。省くと進行方向の左（`reverse` で右）
    ///
    /// つながっていない端は線・円弧に沿って動ける（未定義のまま）。
    pub fn offset(
        &mut self,
        ids: &[String],
        distance: f64,
        side: Option<P2>,
        reverse: bool,
        link: Option<&str>,
    ) -> Result<Vec<String>> {
        if distance <= 0.0 {
            fail!("オフセットの距離は正の値にしてください");
        }
        let ids = self.curve_ids(ids);
        if ids.is_empty() {
            fail!("オフセットする線・円・円弧を選んでください");
        }
        self.only_simple(&ids, "オフセット")?;
        let mut shifted = HashMap::new();
        for chain in self.chains(&ids) {
            let turn = match side {
                Some(p) => self.side_of(&chain, p),
                None if reverse => -1.0,
                None => 1.0,
            };
            for (id, direction) in chain {
                let curve = self.shifted(&id, turn * direction * distance)?;
                shifted.insert(id, curve);
            }
        }
        let curves: IndexMap<String, Curve> = ids.iter().map(|i| (i.clone(), shifted[i].clone())).collect();
        let Ends { new: ends, smooth } = self.new_ends(&curves, distance);

        let mut dimensions = Vec::new();
        let mut settled: HashSet<&String> = HashSet::new(); // 処理の済んだ円弧
        let mut created = Vec::new();
        for i in &ids {
            let e = self.entities[i].clone();
            let end = |p: &str| &ends[&(i.clone(), p.to_owned())];
            let new = match &e {
                Entity::Line { p1, p2, construction } => {
                    let new = self.line(end(p1), end(p2), *construction);
                    let tangent = [p1, p2].into_iter().filter(|p| smooth.contains_key(*p)).count();
                    if tangent < 2 {
                        self.constrain("parallel", &[&new, i], None)?;
                    }
                    if tangent == 0 {
                        dimensions.push(self.constrain("distance", &[end(p1), i], Some(distance))?);
                    }
                    new
                }
                Entity::Arc {
                    center,
                    start,
                    end: last,
                    construction,
                    ..
                } => {
                    let new = self.arc(center, end(start), end(last), *construction);
                    self.entities[&new].set_radius(radius(&curves[i]));
                    let joined = || [start, last].into_iter().filter(|p| smooth.contains_key(*p));
                    let is_open = |p: &&String| smooth[*p].iter().all(|j| j == i || !settled.contains(j));
                    let open: Vec<&String> = joined().filter(is_open).collect();
                    if open.len() == joined().count() {
                        // 先に処理した円弧と正接なら、半径はその端点から決まる
                        dimensions.push(self.constrain("offset", &[&new, i], Some(distance))?);
                    }
                    for p in open {
                        self.constrain("collinear", &[center, p, end(p)], None)?;
                    }
                    settled.insert(i);
                    new
                }
                _ => {
                    let center = e.center().unwrap_or_default().to_owned();
                    let new = self.circle(&center, radius(&curves[i]), e.construction());
                    dimensions.push(self.constrain("offset", &[&new, i], Some(distance))?);
                    new
                }
            };
            self.copy_style(i, &new);
            created.push(new);
        }
        if let (Some(link), Some((parent, rest))) = (link, dimensions.split_first()) {
            for d in rest {
                self.constraints[d].expr = Some(format!("{link}{parent}"));
            }
        }
        Ok(created)
    }

    /// 端点でつながった要素の組。
    fn chains(&self, ids: &[String]) -> Vec<Chain> {
        let ends = |id: &str| self.entities[id].ends();
        let mut chains = Vec::new();
        let mut left = ids.to_vec();
        while !left.is_empty() {
            let first = (left.remove(0), 1.0);
            let (mut chain, mut todo) = (vec![first.clone()], vec![first]);
            while let Some((a, direction)) = todo.pop() {
                let Some(ends_a) = ends(&a) else { continue };
                left.retain(|b| {
                    let shared = ends(b).and_then(|e| Some((ends_a.into_iter().find(|p| e.contains(p))?, e)));
                    let Some((shared, ends_b)) = shared else {
                        return true;
                    };
                    let leaves_a = (shared == ends_a[1]) == (direction > 0.0); // a の進行方向の先でつながる
                    let next = if (shared == ends_b[0]) == leaves_a {
                        1.0
                    } else {
                        -1.0
                    }; // なら、b はそこから始まる
                    chain.push((b.clone(), next));
                    todo.push((b.clone(), next));
                    false
                });
            }
            chains.push(chain);
        }
        chains
    }

    /// 点が鎖の進行方向の左（+1）か右（−1）か。いちばん近い要素で決める。
    fn side_of(&self, chain: &Chain, p: P2) -> f64 {
        let far = |id: &str| self.curve(id).distance_to(p);
        let nearest = chain.iter().min_by(|a, b| far(&a.0).total_cmp(&far(&b.0)));
        let Some((id, direction)) = nearest else {
            return 1.0;
        };
        let curve = self.curve(id);
        let left = match curve {
            Curve::Line { start, .. } => {
                let t = curve.tangent_at(0.0);
                t[0] * (p[1] - start[1]) - t[1] * (p[0] - start[0]) > 0.0
            }
            // 反時計回りなので、内側が左
            Curve::Arc { center, radius, .. } => length_between(p, center) < radius,
            Curve::Spline(_) => true,
        };
        if left {
            *direction
        } else {
            -direction
        }
    }

    /// 要素を、定義の向きの左へ `shift` だけずらした曲線。
    fn shifted(&self, id: &str, shift: f64) -> Result<Curve> {
        let mut curve = self.curve(id);
        match &mut curve {
            Curve::Line { start, end } => {
                if length_between(*start, *end) < EPS {
                    fail!("長さ 0 の線はオフセットできません");
                }
                let [tx, ty] = Curve::line(*start, *end).tangent_at(0.0);
                for p in [start, end] {
                    *p = [p[0] - ty * shift, p[1] + tx * shift];
                }
            }
            Curve::Arc { radius, .. } => {
                *radius -= shift;
                if *radius <= EPS {
                    fail!("オフセットが大きすぎます（円・円弧の半径が 0 以下になります）");
                }
            }
            Curve::Spline(_) => {}
        }
        Ok(curve)
    }

    fn new_ends(&mut self, curves: &IndexMap<String, Curve>, distance: f64) -> Ends {
        let mut ends = Ends::default();
        for i in curves.keys() {
            for p in owned(self.entities[i].ends().into_iter().flatten()) {
                let key = |id: &String| (id.clone(), p.clone());
                if ends.new.contains_key(&key(i)) {
                    continue;
                }
                let others: Vec<&String> = curves
                    .keys()
                    .filter(|j| *j != i && self.entities[*j].has_end(&p))
                    .collect();
                let mut meeting = None;
                if let [j] = others[..] {
                    if self.is_tangent(i, j, &p, curves) {
                        ends.smooth.insert(p.clone(), [i.clone(), j.clone()]);
                        let arc = if self.entities[i].is_line() { j } else { i };
                        meeting = Some((j, self.own_end(arc, curves, &p)));
                    } else {
                        meeting = self.meeting_point(i, j, &p, curves, distance).map(|at| (j, at));
                    }
                }
                match meeting {
                    Some((j, at)) => {
                        let new = self.point(at);
                        ends.new.insert(key(j), new.clone());
                        ends.new.insert(key(i), new);
                    }
                    // つながっていないか、離れてしまう: 別々の端にする
                    None => {
                        let new = self.point(self.own_end(i, curves, &p));
                        ends.new.insert(key(i), new);
                    }
                }
            }
        }
        ends
    }

    /// 端点 `p` の、要素の上の位置（始点 0 / 終点 1）。
    fn end_parameter(&self, id: &str, p: &str) -> f64 {
        match self.entities[id].ends() {
            Some([start, _]) if start == p => 0.0,
            _ => 1.0,
        }
    }

    /// 要素だけをずらしたときの、端点 `p` の行き先。
    fn own_end(&self, id: &str, curves: &IndexMap<String, Curve>, p: &str) -> P2 {
        curves[id].point_at(self.end_parameter(id, p))
    }

    /// 少なくとも片方が円弧で、端点 `p` で滑らかにつながるか。
    fn is_tangent(&self, i: &str, j: &str, p: &str, curves: &IndexMap<String, Curve>) -> bool {
        if self.entities[i].is_line() && self.entities[j].is_line() {
            return false;
        }
        let [a, b] = [i, j].map(|k| curves[k].tangent_at(self.end_parameter(k, p)));
        (a[0] * b[1] - a[1] * b[0]).abs() < 1e-7
    }

    fn meeting_point(
        &self,
        i: &str,
        j: &str,
        p: &str,
        curves: &IndexMap<String, Curve>,
        distance: f64,
    ) -> Option<P2> {
        let origin = self.xy(p);
        let hits = curves[i].intersections(&curves[j]);
        let near = |h: &P2| length_between(*h, origin);
        hits.into_iter()
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .or_else(|| {
                let (a, b) = (self.own_end(i, curves, p), self.own_end(j, curves, p));
                (length_between(a, b) < 1e-9 * distance.max(1.0)).then_some(a) // 一直線につながる 2 本
            })
    }
}

fn radius(curve: &Curve) -> f64 {
    match curve {
        Curve::Arc { radius, .. } => *radius,
        _ => 0.0,
    }
}
