//! 仕上げのフィーチャー: フィレット、面取り、シェル（D48）。

use serde::{Deserialize, Serialize};

use crate::error::{fail, Result};
use crate::kernel::{Kernel, Made, Shape};
use crate::naming::name_result;
use crate::part::context::{Body, Context, Output};
use crate::part::feature::{dims, Behavior, Info, OptionKind};

fn body<'a>(ctx: &'a Context) -> Result<&'a Body> {
    match &ctx.body {
        Some(body) => Ok(body),
        None => fail!("ボディがありません"),
    }
}

fn blended(
    id: &str,
    ctx: &Context,
    edges: &[String],
    blend: impl Fn(Kernel, &Shape, &[usize]) -> Result<Made>,
) -> Result<Output> {
    let body = body(ctx)?;
    let edges: Vec<usize> = edges.iter().map(|e| Ok(ctx.edge(e)?.1)).collect::<Result<_>>()?;
    let made = blend(ctx.kernel, &body.shape, &edges)?;
    let names = name_result(id, &made, &[&body.names]);
    Ok(Output::body(made.shape, names))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilletFeature {
    /// エッジの永続名
    pub edges: Vec<String>,
    pub radius: f64,
}

impl Default for FilletFeature {
    fn default() -> Self {
        FilletFeature {
            edges: vec![],
            radius: 1.0,
        }
    }
}

impl Behavior for FilletFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("edges", OptionKind::Edges)],
            ..Info::new("フィレット", "Fillet")
        };
        &INFO
    }

    dims!(radius);

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        body(ctx)?;
        if self.edges.is_empty() {
            fail!("フィレットするエッジを選んでください");
        }
        blended(id, ctx, &self.edges, |k, shape, edges| {
            k.fillet(shape, edges, self.radius)
        })
    }
}

/// 面取り（等距離）。`distance` は各面の後退量（90° のエッジのとき。一般的な 3D CAD の「距離」）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChamferFeature {
    pub edges: Vec<String>,
    pub distance: f64,
}

impl Default for ChamferFeature {
    fn default() -> Self {
        ChamferFeature {
            edges: vec![],
            distance: 1.0,
        }
    }
}

impl Behavior for ChamferFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("edges", OptionKind::Edges)],
            ..Info::new("面取り", "Chamfer")
        };
        &INFO
    }

    dims!(distance);

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        body(ctx)?;
        if self.edges.is_empty() {
            fail!("面取りするエッジを選んでください");
        }
        if self.distance <= 0.0 {
            fail!("距離は正の値にしてください");
        }
        blended(id, ctx, &self.edges, |k, shape, edges| {
            k.chamfer(shape, edges, self.distance)
        })
    }
}

/// シェル: `faces` を取り除き、残りを厚さ `thickness` の壁にする。`faces` が空なら中空の閉じた立体。
/// 既定は内側へ（一般的な 3D CAD と同じ）。`outward` で外側へ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellFeature {
    pub faces: Vec<String>,
    pub thickness: f64,
    pub outward: bool,
}

impl Default for ShellFeature {
    fn default() -> Self {
        ShellFeature {
            faces: vec![],
            thickness: 2.0,
            outward: false,
        }
    }
}

impl Behavior for ShellFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info {
            options: &[("faces", OptionKind::Faces), ("outward", OptionKind::Bool)],
            ..Info::new("シェル", "Shell")
        };
        &INFO
    }

    dims!(thickness);

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        let body = body(ctx)?;
        if self.thickness <= 0.0 {
            fail!("厚さは正の値にしてください");
        }
        let faces: Vec<usize> = self
            .faces
            .iter()
            .map(|f| Ok(ctx.face(f)?.1))
            .collect::<Result<_>>()?;
        let thickness = if self.outward {
            self.thickness
        } else {
            -self.thickness
        };
        let made = ctx.kernel.shell(&body.shape, &faces, thickness)?;
        let names = name_result(id, &made, &[&body.names]);
        Ok(Output::body(made.shape, names))
    }
}
