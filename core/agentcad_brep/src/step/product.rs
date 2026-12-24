//! 部品の構成: 名前・置き方・色。形そのものは [`super::write`]・[`super::read`]。
//!
//! ```text
//! PRODUCT ← PRODUCT_DEFINITION ← SHAPE_DEFINITION_REPRESENTATION → SHAPE_REPRESENTATION → 立体
//!                 ↑ 親と子
//! NEXT_ASSEMBLY_USAGE_OCCURRENCE ← CONTEXT_DEPENDENT_SHAPE_REPRESENTATION → 子の原点から親の中の座標系への移し方
//! ```

use super::p21::{list, real, text, Id, Sheet};
use super::write::{self, placement};
use super::{Part, Pose, Rgb, IDENTITY};
use crate::error::{Error, Result};
use crate::math::P3;
use crate::topo::check;

const SCHEMA: &str = "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }";

/// どの部品も指す、共通の記録。
struct Common {
    /// 単位と、同じ点とみなす距離
    context: Id,
    product: Id,
    definition: Id,
}

/// 部品 1 つの記録。
struct Product {
    definition: Id,
    shape: Id,
    /// 部品の座標系
    origin: Id,
}

/// `placed` は (部品の番号, 姿勢, 名前)。空なら最初の部品だけのファイル。
pub fn write(name: &str, parts: &[Part<'_>], placed: &[(usize, Pose, String)]) -> Result<String> {
    let mut out = Sheet::default();
    let common = common(&mut out);
    let count = if placed.is_empty() { 1 } else { parts.len() };
    let mut styled = Vec::new();
    let mut products = Vec::new();
    for part in &parts[..count.min(parts.len())] {
        let lumps = check::nesting(part.body).map_err(Error::Broken)?;
        let written = write::body(&mut out, part.body, &lumps)?;
        let origin = frame(&mut out, &IDENTITY);
        let items = list([origin].iter().chain(&written.solids));
        let shape = out.add(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION({},{items},{})",
            text(&part.name),
            common.context
        ));
        paint(&mut out, part, &written, &mut styled);
        products.push(product(&mut out, &common, &part.name, shape, origin));
    }
    if !placed.is_empty() {
        assembly(&mut out, &common, name, &products, placed);
    }
    if !styled.is_empty() {
        out.add(format!(
            "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',{},{})",
            list(styled),
            common.context
        ));
    }
    Ok(out.finish(name, SCHEMA))
}

fn common(out: &mut Sheet) -> Common {
    let app = out.add("APPLICATION_CONTEXT('managed model based 3d engineering')");
    out.add(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard',\
         'ap242_managed_model_based_3d_engineering',2014,{app})"
    ));
    let product = out.add(format!("PRODUCT_CONTEXT('',{app},'mechanical')"));
    let definition = out.add(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',{app},'design')"
    ));
    let length = out.add("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))");
    let angle = out.add("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))");
    let solid = out.add("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())");
    let near = out.add(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),{length},'distance_accuracy_value','')",
        real(crate::math::TOLERANCE)
    ));
    let context = out.add(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({near})) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT(({length},{angle},{solid})) REPRESENTATION_CONTEXT('',''))"
    ));
    Common {
        context,
        product,
        definition,
    }
}

fn product(out: &mut Sheet, common: &Common, name: &str, shape: Id, origin: Id) -> Product {
    let name = text(name);
    let product = out.add(format!("PRODUCT({name},{name},'',({}))", common.product));
    out.add(format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,({product}))"));
    let version = out.add(format!("PRODUCT_DEFINITION_FORMATION('','',{product})"));
    let definition = out.add(format!(
        "PRODUCT_DEFINITION('design','',{version},{})",
        common.definition
    ));
    let own = out.add(format!("PRODUCT_DEFINITION_SHAPE('','',{definition})"));
    out.add(format!("SHAPE_DEFINITION_REPRESENTATION({own},{shape})"));
    Product {
        definition,
        shape,
        origin,
    }
}

fn assembly(
    out: &mut Sheet,
    common: &Common,
    name: &str,
    products: &[Product],
    placed: &[(usize, Pose, String)],
) {
    let origin = frame(out, &IDENTITY);
    let places: Vec<Id> = placed.iter().map(|p| frame(out, &p.1)).collect();
    let shape = out.add(format!(
        "SHAPE_REPRESENTATION({},{},{})",
        text(name),
        list([origin].iter().chain(&places)),
        common.context
    ));
    let root = product(out, common, name, shape, origin);
    for (k, ((part, _, name), place)) in placed.iter().zip(places).enumerate() {
        let own = &products[*part];
        let used = out.add(format!(
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}',{},'',{},{},$)",
            k + 1,
            text(name),
            root.definition,
            own.definition
        ));
        let at = out.add(format!("PRODUCT_DEFINITION_SHAPE('','',{used})"));
        let moved = out.add(format!(
            "ITEM_DEFINED_TRANSFORMATION('','',{},{place})",
            own.origin
        ));
        let relation = out.add(format!(
            "(REPRESENTATION_RELATIONSHIP('','',{},{}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({moved}) \
             SHAPE_REPRESENTATION_RELATIONSHIP())",
            own.shape, root.shape
        ));
        out.add(format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION({relation},{at})"));
    }
}

fn frame(out: &mut Sheet, m: &Pose) -> Id {
    let column = |j: usize| -> P3 { [m[0][j], m[1][j], m[2][j]] };
    placement(out, column(3), column(2), column(0))
}

/// 部品の色と、それと違う面の色。
fn paint(out: &mut Sheet, part: &Part<'_>, written: &write::Written, styled: &mut Vec<Id>) {
    let mut known: Vec<(Rgb, Id)> = Vec::new();
    let mut style = |out: &mut Sheet, rgb: Rgb| {
        if let Some(found) = known.iter().find(|k| k.0 == rgb) {
            return found.1;
        }
        let [r, g, b] = rgb.map(|v| real(v.clamp(0.0, 1.0)));
        let color = out.add(format!("COLOUR_RGB('',{r},{g},{b})"));
        let fill = out.add(format!("FILL_AREA_STYLE_COLOUR('',{color})"));
        let area = out.add(format!("FILL_AREA_STYLE('',({fill}))"));
        let area = out.add(format!("SURFACE_STYLE_FILL_AREA({area})"));
        let side = out.add(format!("SURFACE_SIDE_STYLE('',({area}))"));
        let usage = out.add(format!("SURFACE_STYLE_USAGE(.BOTH.,{side})"));
        let made = out.add(format!("PRESENTATION_STYLE_ASSIGNMENT(({usage}))"));
        known.push((rgb, made));
        made
    };
    let mut base = None;
    if let Some(rgb) = part.color {
        let look = style(out, rgb);
        for solid in &written.solids {
            let item = out.add(format!("STYLED_ITEM('color',({look}),{solid})"));
            base = base.or(Some(item));
            styled.push(item);
        }
    }
    for &(face, rgb) in &part.face_colors {
        let (look, item) = (style(out, rgb), written.faces[face.index()]);
        styled.push(out.add(match base {
            Some(base) => format!("OVER_RIDING_STYLED_ITEM('color',({look}),{item},{base})"),
            None => format!("STYLED_ITEM('color',({look}),{item})"),
        }));
    }
}
