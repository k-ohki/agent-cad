//! スケッチの編集操作。
//!
//! どれも定義（要素と拘束）を書き換えるだけで、求解はしない。呼ぶ側が続けて `solve` する。

mod copies;
mod corner;
mod cut;
mod draw;
mod offset;
mod shapes;
mod smart;

pub use copies::PatternKind;
pub use corner::corner_lines;
pub use draw::{drawing, DrawOptions, Drawing, PointRef};

use super::{Entity, Lettering, Sketch};
use crate::error::{fail, Result};

const EPS: f64 = 1e-9;

/// 種類は問わない、要素の写し（書き換えながら参照するため）。
fn owned(ids: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    ids.into_iter().map(|i| i.as_ref().to_owned()).collect()
}

/// 重複を除く（順番は保つ）。
fn unique(ids: &[String]) -> Vec<String> {
    let set: indexmap::IndexSet<&String> = ids.iter().collect();
    set.into_iter().cloned().collect()
}

impl Sketch {
    /// 点を使っている要素の数。
    fn users(&self, point: &str) -> usize {
        self.entities
            .values()
            .filter(|e| e.points().contains(&point))
            .count()
    }

    fn is_constrained(&self, point: &str) -> bool {
        self.constraints
            .values()
            .any(|c| c.refs.iter().any(|r| r == point))
    }

    /// どの要素からも使われなくなった点を消す。
    fn drop_orphan(&mut self, point: &str) -> Result<()> {
        match self.entities.contains_key(point) && self.users(point) == 0 {
            true => self.delete(point),
            false => Ok(()),
        }
    }

    /// 線の長さ寸法を消す（端が動いて意味が変わるとき）。
    fn drop_length(&mut self, line: &str) {
        self.constraints
            .retain(|_, c| !(c.kind == "length" && c.refs == [line]));
    }

    /// 点を要素の上に拘束する。スプライン・楕円の上には拘束できないので、その場に置くだけにする。
    fn put_on(&mut self, point: &str, id: &str) -> Result<()> {
        if self.entity(id)?.is_free() {
            return Ok(());
        }
        let kind = match self.entity(id)?.is_line() {
            true => "point_on_line",
            false => "point_on_circle",
        };
        self.constrain(kind, &[point, id], None).map(|_| ())
    }

    /// `ids` のうち、今ある点以外の要素。
    fn curve_ids(&self, ids: &[String]) -> Vec<String> {
        let mut found = unique(ids);
        found.retain(|i| self.entities.get(i).is_some_and(|e| !e.is_point()));
        found
    }

    /// 線・円・円弧だけにできる編集で、ほかの要素を断る。
    fn only_simple<'a>(&self, ids: impl IntoIterator<Item = &'a String>, what: &str) -> Result<()> {
        for id in ids {
            if self.entity(id)?.is_free() {
                fail!("スプライン・楕円・文字は{what}できません（線・円・円弧だけです）");
            }
        }
        Ok(())
    }

    fn line_entity(&self, id: &str) -> Option<&Entity> {
        self.entities.get(id).filter(|e| e.is_line())
    }
}
