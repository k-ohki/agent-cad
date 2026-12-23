//! ほかの要素との交点で切る・伸ばす: トリムと延長。

use std::cmp::Ordering;

use super::{owned, Entity, Sketch};
use crate::curves2::{Curve, P2};
use crate::error::{fail, Result};

/// 曲線の上の位置（0〜1）の許容差。
const TOL: f64 = 1e-7;

#[derive(Clone)]
struct Hit {
    /// 切る側の曲線の上の位置（始点 0 → 終点 1）。
    t: f64,
    point: P2,
    /// 相手の要素。
    other: String,
}

impl Hit {
    fn order(&self, o: &Hit) -> Ordering {
        let numbers = |h: &Hit| [h.t, h.point[0], h.point[1]];
        let (a, b) = (numbers(self), numbers(o));
        let first = (0..3).map(|k| a[k].total_cmp(&b[k])).find(|c| c.is_ne());
        first.unwrap_or_else(|| self.other.cmp(&o.other))
    }
}

impl Sketch {
    /// ほかの要素（の実際にある範囲）と、延長も含めた `curve` との交点。`curve` の上の順。
    fn hits(&self, id: &str, curve: &Curve) -> Vec<Hit> {
        let mut found = Vec::new();
        for (other, _) in self
            .entities
            .iter()
            .filter(|(k, e)| *k != id && !e.is_point() && !matches!(e, Entity::Text { .. }))
        {
            let target = self.curve(other);
            let there = |p: &P2| target.closed() || (-TOL..=1.0 + TOL).contains(&target.parameter(*p));
            found.extend(
                curve
                    .intersections(&target)
                    .into_iter()
                    .filter(there)
                    .map(|p| Hit {
                        t: curve.parameter(p),
                        point: p,
                        other: other.clone(),
                    }),
            );
        }
        found.sort_by(Hit::order);
        found
    }

    /// `at` 付近の区間を、他の要素との交点まで切り取る（一般的な 3D CAD のパワートリム相当）。
    /// 残った要素の ID を返す。
    /// - 交点が無ければ要素ごと削除
    /// - 片側だけに交点があれば端点をそこへ移す
    /// - 両側にあれば 2 つに分ける（線: 同一直線上、円弧: 同心・等半径の拘束を付ける）
    /// - 円は交点が 2 つ以上あれば円弧になる（ID は同じ）
    /// - 新しい端点は、切った相手の上に拘束する
    /// - 切られた線の長さ寸法は意味が変わるので削除する
    pub fn trim(&mut self, id: &str, at: P2) -> Result<Vec<String>> {
        if self.entity(id)?.is_point() {
            fail!("点はトリムできません");
        }
        self.only_simple([&id.to_owned()], "トリム")?;
        let curve = self.curve(id);
        let hits = self.hits(id, &curve);
        let t = curve.parameter(at);
        if curve.closed() && !self.entities[id].is_line() {
            return self.trim_circle(id, &hits, t);
        }
        let t = t.clamp(0.0, 1.0);
        let inside = || hits.iter().filter(|h| TOL < h.t && h.t < 1.0 - TOL);
        let before = inside().rfind(|h| h.t < t);
        let after = inside().find(|h| h.t > t);
        if before.is_none() && after.is_none() {
            self.remove(id)?;
            return Ok(vec![]);
        }
        if self.entities[id].is_line() {
            self.drop_length(id);
        }
        let rest = match (before, after) {
            (Some(before), Some(after)) => Some(self.split(id, before, after)?),
            (Some(hit), None) => self.move_end(id, 1, hit).map(|_| None)?,
            (None, Some(hit)) => self.move_end(id, 0, hit).map(|_| None)?,
            (None, None) => None,
        };
        Ok([Some(id.to_owned()), rest].into_iter().flatten().collect())
    }

    /// 線の `at` に近い側の端を、その先で最初に当たる要素まで伸ばす。端点は相手の上に拘束する。
    pub fn extend(&mut self, id: &str, at: P2) -> Result<String> {
        let Some([p1, p2]) = self.line_entity(id).and_then(|e| e.ends()) else {
            fail!("延長できるのは線です");
        };
        let curve = self.curve(id);
        let forward = curve.parameter(at) >= 0.5;
        let end = if forward { p2 } else { p1 }.to_owned();
        if self.users(&end) > 1 {
            fail!("この端点はほかの要素につながっているので延長できません");
        }
        let ahead = |h: &Hit| if forward { h.t - 1.0 } else { -h.t };
        let hits = self.hits(id, &curve);
        let nearest = hits
            .iter()
            .filter(|h| ahead(h) > TOL)
            .min_by(|a, b| ahead(a).total_cmp(&ahead(b)));
        let Some(hit) = nearest else {
            fail!("延長した先に当たる要素がありません");
        };
        self.move_point(&end, hit.point);
        self.drop_length(id);
        self.put_on(&end, &hit.other)?;
        Ok(id.to_owned())
    }

    fn trim_circle(&mut self, id: &str, hits: &[Hit], t: f64) -> Result<Vec<String>> {
        let (Some(first), Some(last), true) = (hits.first(), hits.last(), hits.len() >= 2) else {
            self.remove(id)?;
            return Ok(vec![]);
        };
        // 端まで行ったら 1 周して戻る
        let before = hits.iter().rfind(|h| h.t < t).unwrap_or(last);
        let after = hits.iter().find(|h| h.t > t).unwrap_or(first);
        let (start, end) = (self.end_at(after)?, self.end_at(before)?);
        let e = &self.entities[id];
        let arc = Entity::Arc {
            center: e.center().unwrap_or_default().to_owned(),
            start,
            end,
            radius: e.radius().unwrap_or_default(),
            construction: e.construction(),
        };
        self.entities.insert(id.to_owned(), arc);
        Ok(vec![id.to_owned()])
    }

    /// `before`〜`after` を抜いて 2 つに分け、後ろ側の新しい要素の ID を返す。
    fn split(&mut self, id: &str, before: &Hit, after: &Hit) -> Result<String> {
        let e = self.entities[id].clone();
        let old_end = e.ends().map(|[_, last]| last.to_owned()).unwrap_or_default();
        let cut = self.end_at(before)?;
        self.entities[id].set_end(1, cut);
        let start = self.end_at(after)?;
        let rest = match e.center() {
            None => {
                let rest = self.line(&start, &old_end, e.construction());
                self.constrain("point_on_line", &[&start, id], None)?;
                self.constrain("point_on_line", &[&old_end, id], None)?;
                rest
            }
            Some(center) => {
                let rest = self.arc(&center.to_owned(), &start, &old_end, e.construction());
                self.constrain("equal", &[id, &rest], None)?;
                rest
            }
        };
        self.copy_style(id, &rest);
        Ok(rest)
    }

    fn remove(&mut self, id: &str) -> Result<()> {
        let points = owned(self.entities[id].points());
        self.delete(id)?;
        points.iter().try_for_each(|p| self.drop_orphan(p))
    }

    fn move_end(&mut self, id: &str, which: usize, hit: &Hit) -> Result<()> {
        let old = self.entities[id].ends().map(|ends| ends[which].to_owned());
        let new = self.end_at(hit)?;
        self.entities[id].set_end(which, new);
        old.map_or(Ok(()), |old| self.drop_orphan(&old))
    }

    /// 交点に、切った相手の上に拘束した新しい端点を作る。
    fn end_at(&mut self, hit: &Hit) -> Result<String> {
        let p = self.point(hit.point);
        self.put_on(&p, &hit.other)?;
        Ok(p)
    }
}
