//! 3D スケッチ（D170）のつなぎ。点と線・決まり・求解は、本体を知らない別のクレート `agentcad_frame` の `wire` にある。
//!
//! 寸法はフィーチャーの寸法として見せる。だから式・3D での表示とダブルクリックでの変更・`Sketch3D1.D1` での参照は、
//! ほかのフィーチャーと同じに働く。

use agentcad_frame::wire::{Dim, Wire};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::geom::P3;
use crate::part::context::{Context, Output};
use crate::part::feature::{Behavior, Info};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WireFeature {
    pub wire: Wire,
}

impl Behavior for WireFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            makes_body: false,
            ..Info::new("3D スケッチ", "Sketch3D")
        };
        &INFO
    }

    fn dims(&self) -> Vec<(&str, f64)> {
        let dims = self.wire.dims.iter();
        dims.map(|(id, d)| (id.as_str(), d.value)).collect()
    }

    fn dim_mut(&mut self, key: &str) -> Option<&mut f64> {
        self.wire.dims.get_mut(key).map(|d| &mut d.value)
    }

    fn build(&mut self, _id: &str, _ctx: &Context) -> Result<Output> {
        self.wire.solve().map_err(Error)?;
        Ok(Output::default())
    }

    fn dimension_lines(&self, _ctx: &Context, _own: &Output) -> Result<Vec<(&str, [P3; 2])>> {
        let ends = |d: &Dim| {
            let [a, mut b] = d.between.each_ref().map(|p| self.wire.points[p].at);
            if let Some(axis) = d.axis {
                // その向きだけを測る
                let to = b[axis.index()];
                b = a;
                b[axis.index()] = to;
            }
            [a, b]
        };
        let dims = self.wire.dims.iter();
        Ok(dims.map(|(id, d)| (id.as_str(), ends(d))).collect())
    }
}
