//! インポート: STL・3MF・OBJ から取り込んだ三角形メッシュ（D71）か、STEP から取り込んだ立体（D89）のボディ。
//!
//! メッシュは定義の中に持つ（zlib + base64。元のファイルが無くなっても開ける）。面は `kernel::meshbody` が三角形の向きから
//! 作る。ボディは表示・計測・面上スケッチ・合致・図面に使えるが、形を変えるフィーチャーの相手にはできない（カーネルがエラーに
//! する）。STEP の立体は定義の中に STEP のまま持ち、普通のボディと同じに扱える。

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{fail, Error, Result};
use crate::kernel::meshbody::{pack, unpack, Triangles};
use crate::kernel::{Kernel, Made};
use crate::naming::name_result;
use crate::part::context::{Context, Output};
use crate::part::feature::{Behavior, Info};

fn is_empty(text: &Arc<str>) -> bool {
    text.is_empty()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportFeature {
    /// 取り込んだファイルの名前（表示用）。
    pub source: String,
    /// [`Triangles::encode`] の文字列。
    pub mesh: Arc<str>,
    /// なめらかにつながる所を、平らな所と曲がった所で面に分けない（計算で作ったメッシュ。D168）。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub smooth: bool,
    /// 詰めた STEP（`mesh` と、どちらか一方）。メッシュだけの CAD データは、前の版でも開けるままにする。
    #[serde(skip_serializing_if = "is_empty")]
    pub step: Arc<str>,
}

impl ImportFeature {
    pub fn of_mesh(source: &str, mesh: &Triangles) -> Result<ImportFeature> {
        Ok(ImportFeature {
            source: source.into(),
            mesh: mesh.encode()?.into(),
            smooth: false,
            step: "".into(),
        })
    }

    pub fn of_step(source: &str, text: &str) -> Result<ImportFeature> {
        Ok(ImportFeature {
            source: source.into(),
            mesh: "".into(),
            smooth: false,
            step: pack(text.as_bytes())?.into(),
        })
    }

    fn solid(&self, kernel: Kernel) -> Result<Made> {
        let text = String::from_utf8(unpack(&self.step)?).map_err(|e| Error::new(e.to_string()))?;
        kernel.imported_solid(&text)
    }

    fn mesh_body(&self) -> Result<Made> {
        Kernel::imported_mesh(&Triangles::decode(&self.mesh)?, self.smooth)
    }
}

impl Behavior for ImportFeature {
    fn info(&self) -> &'static Info {
        const INFO: Info = Info::new("インポート", "Import");
        &INFO
    }

    fn uses_body(&self) -> bool {
        false
    }

    fn build(&mut self, id: &str, ctx: &Context) -> Result<Output> {
        if ctx.body.is_some() {
            fail!("インポートはパートの最初のボディにしてください（ほかのボディとは組み合わせられません）");
        }
        let made = match self.step.is_empty() {
            true => self
                .mesh_body()
                .map_err(|e| Error(format!("メッシュを読めません: {e}")))?,
            false => self
                .solid(ctx.kernel)
                .map_err(|e| Error(format!("取り込んだ形を作れません: {e}")))?,
        };
        let names = name_result(id, &made, &[]);
        Ok(Output::body(made.shape, names))
    }
}
