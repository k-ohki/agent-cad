//! 写しを作る操作: ミラーとパターン。

use std::collections::HashMap;

use super::{owned, unique, Entity, PointRef, Sketch, EPS};
use crate::curves2::{distance, P2};
use crate::error::{fail, Result};

const MAX_COPIES: usize = 500;

/// パターンの並べ方。
#[derive(Clone, Copy, Debug)]
pub enum PatternKind {
    /// 向き `angle`（度、u 軸から反時計回り）に `spacing` ずつ。
    Linear { spacing: f64, angle: f64 },
    /// `center` の周り。`total`（度）が 360 なら等間隔、それ以外は個数 − 1 で等分。
    Circular { center: P2, total: f64 },
}

impl PatternKind {
    fn check(&self) -> Result<()> {
        match self {
            PatternKind::Linear { spacing, .. } if spacing.abs() < EPS => {
                fail!("間隔を 0 以外にしてください")
            }
            PatternKind::Circular { total, .. } if total.abs() < EPS => fail!("角度を 0 以外にしてください"),
            _ => Ok(()),
        }
    }

    /// `k` 番目の写しが回る角度（度）。
    fn turned(&self, k: usize, count: usize) -> f64 {
        match *self {
            PatternKind::Linear { .. } => 0.0,
            PatternKind::Circular { total, .. } => {
                let full = (total.abs() - 360.0).abs() < 1e-9;
                k as f64 * total / if full { count } else { count - 1 } as f64
            }
        }
    }

    /// 点 `p` の、`k` 番目の写しの位置。
    fn place(&self, k: usize, count: usize, p: P2) -> P2 {
        match *self {
            PatternKind::Linear { spacing, angle } => {
                let k = k as f64;
                let (sin, cos) = angle.to_radians().sin_cos();
                [p[0] + k * spacing * cos, p[1] + k * spacing * sin]
            }
            PatternKind::Circular { center, .. } => {
                let (sin, cos) = self.turned(k, count).to_radians().sin_cos();
                let [x, y] = [p[0] - center[0], p[1] - center[1]];
                [center[0] + cos * x - sin * y, center[1] + sin * x + cos * y]
            }
        }
    }
}

impl Sketch {
    /// 要素を線 `axis` について鏡映コピーし、対称拘束でつなぐ（一般的な 3D CAD のエンティティのミラー）。
    /// - 点は 対称（元, 写し, 軸）。軸の上にある点は写しを作らず共有する（輪郭がつながる）
    /// - 円は中心の対称 + 半径が等しい。円弧は中心・両端の対称（向きを保つため始点と終点を入れ替える）
    /// - 鏡映しても自分自身に重なる要素（軸上の線、中心が軸上の円）は作らない
    ///
    /// 作った要素（線・円・円弧・単独の点）の ID を返す。
    pub fn mirror(&mut self, ids: &[String], axis: &str) -> Result<Vec<String>> {
        if self.line_entity(axis).is_none() {
            fail!("ミラーの軸には線（作図線）を選んでください");
        }
        let line = self.curve(axis);
        if line.length().powi(2) < EPS {
            fail!("軸の線の長さが 0 です");
        }
        let tol = 1e-7 * line.length().max(1.0);
        let mut images: HashMap<String, String> = HashMap::new();
        let mut image = |sk: &mut Sketch, p: &str| -> Result<String> {
            if let Some(found) = images.get(p) {
                return Ok(found.clone());
            }
            let at = sk.xy(p);
            let foot = line.point_at(line.parameter(at));
            let copy = if distance(at, foot) <= tol {
                p.to_owned() // 軸上: 共有
            } else {
                let copy = sk.point([2.0 * foot[0] - at[0], 2.0 * foot[1] - at[1]]);
                sk.constrain("symmetric", &[p, &copy, axis], None)?;
                copy
            };
            images.insert(p.to_owned(), copy.clone());
            Ok(copy)
        };

        let mut created = Vec::new();
        for id in unique(ids) {
            let Some(e) = self.entities.get(&id).cloned() else {
                continue;
            };
            if id == axis || (e.is_point() && self.users(&id) > 0) {
                continue;
            }
            if e.is_point() {
                let copy = image(self, &id)?;
                if copy != id {
                    created.push(copy);
                }
                continue;
            }
            if let Entity::Text { .. } = e {
                fail!("文字はミラーできません（読めなくなります）");
            }
            let mut points = owned(e.points());
            if let Entity::Arc { .. } = e {
                points.swap(1, 2); // 鏡映で向きが逆になる
            }
            let copies = points
                .iter()
                .map(|p| image(self, p))
                .collect::<Result<Vec<_>>>()?;
            if copies != points {
                let copy = self.copy_of(&e, &copies);
                self.copy_style(&id, &copy);
                if let Entity::Circle { .. } = e {
                    self.constrain("equal", &[&id, &copy], None)?;
                }
                created.push(copy);
            }
        }
        if created.is_empty() {
            fail!("ミラーする要素を選んでください（軸以外の線・円・円弧）");
        }
        Ok(created)
    }

    /// スケッチの直線パターン / 円形パターン（一般的な 3D CAD の「直線スケッチパターン」「円形スケッチパターン」）。
    /// `count` は元を含む個数。写しは元と同じ形（円・円弧・線は元と「等しい」、直線パターンの線は元と「平行」も）。
    /// スプライン・楕円の写しは拘束しない。写しの位置は拘束しない（寸法で決める）。選んだ要素どうしで共有している点は、写しでも共有する。
    /// 作った要素の ID を返す。
    pub fn pattern(&mut self, ids: &[String], kind: PatternKind, count: usize) -> Result<Vec<String>> {
        if count < 2 {
            fail!("個数は 2 以上にしてください");
        }
        if count > MAX_COPIES {
            fail!("個数が多すぎます（{MAX_COPIES} まで）");
        }
        let curves = self.curve_ids(ids);
        let mut singles = unique(ids);
        singles.retain(|i| self.entities.get(i).is_some_and(Entity::is_point) && self.users(i) == 0);
        if curves.is_empty() && singles.is_empty() {
            fail!("パターンにする要素（線・円・円弧・点）を選んでください");
        }
        kind.check()?;
        let linear = matches!(kind, PatternKind::Linear { .. });
        let mut created = Vec::new();
        for k in 1..count {
            let mut images: HashMap<String, String> = HashMap::new();
            let mut image = |sk: &mut Sketch, p: &str| -> String {
                if let Some(found) = images.get(p) {
                    return found.clone();
                }
                let copy = sk.point(kind.place(k, count, sk.xy(p)));
                let construction = sk.entities[p].construction();
                sk.entities[&copy].set_construction(construction);
                images.insert(p.to_owned(), copy.clone());
                copy
            };
            for id in &curves {
                let e = self.entities[id].clone();
                let points: Vec<String> = e.points().into_iter().map(|p| image(self, p)).collect();
                let copy = self.copy_of(&e, &points);
                self.copy_style(id, &copy);
                if !e.is_free() {
                    self.constrain("equal", &[id, &copy], None)?;
                }
                if let (Entity::Text { lettering, .. }, PatternKind::Circular { .. }) =
                    (&mut self.entities[&copy], kind)
                {
                    lettering.angle += kind.turned(k, count);
                }
                if linear && e.is_line() {
                    self.constrain("parallel", &[id, &copy], None)?;
                }
                created.push(copy);
            }
            created.extend(singles.iter().map(|p| image(self, p)));
        }
        Ok(created)
    }

    /// `e` と同じ種類・大きさの要素を、別の点（`e.points()` の並び）で作る。
    fn copy_of(&mut self, e: &Entity, points: &[String]) -> String {
        let construction = e.construction();
        let refs = || points.iter().map(PointRef::from).collect::<Vec<_>>();
        match (e.radius(), points) {
            _ if matches!(e, Entity::Spline { .. }) => {
                let closed = matches!(e, Entity::Spline { closed: true, .. });
                self.spline(&refs(), closed, construction)
            }
            (None, [center, major, minor]) => self.ellipse(center, major, minor, construction),
            (None, [at]) => match e {
                Entity::Text { lettering, .. } => self.text(at, lettering.clone(), construction),
                _ => at.clone(),
            },
            (_, [center, start, end]) => self.arc(center, start, end, construction),
            (Some(radius), [center]) => self.circle(center, radius, construction),
            (_, points) => self.line(&points[0], &points[1], construction),
        }
    }
}
