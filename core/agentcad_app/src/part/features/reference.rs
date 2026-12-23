//! 参照ジオメトリ: 参照平面。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::geom::P3;
use crate::part::context::{Context, Data, Output};
use crate::part::feature::{dims, Behavior, Info, OptionKind, PlaneRef};

/// 参照平面: 基準の平面（標準平面・平らな面・ほかの参照平面）から、法線の向きに `offset` だけ離れた平面。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaneFeature {
    pub base: PlaneRef,
    pub offset: f64,
    pub reverse: bool,
}

impl Default for PlaneFeature {
    fn default() -> Self {
        PlaneFeature {
            base: PlaneRef::Plane("Front".into()),
            offset: 10.0,
            reverse: false,
        }
    }
}

impl Behavior for PlaneFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("base", OptionKind::Plane), ("reverse", OptionKind::Bool)],
            makes_body: false,
            ..Info::new("参照平面", "Plane")
        };
        &INFO
    }

    dims!(offset);

    fn uses_body(&self) -> bool {
        self.base.is_face()
    }

    fn deps(&self) -> BTreeSet<&str> {
        self.base.feature().into_iter().collect()
    }

    fn build(&mut self, _id: &str, ctx: &Context) -> Result<Output> {
        let offset = if self.reverse { -self.offset } else { self.offset };
        Ok(Output::data(Data::Plane(ctx.plane(&self.base)?.raised(offset))))
    }

    fn dimension_lines(&self, ctx: &Context, own: &Output) -> Result<Vec<(&'static str, [P3; 2])>> {
        let base = ctx.plane(&self.base)?;
        Ok(match &own.data {
            Some(Data::Plane(plane)) => vec![("offset", [base.origin, plane.origin])],
            _ => vec![],
        })
    }
}
