//! スケッチ拘束の種類の表。
//!
//! 種類ごとに、参照できる要素の組み合わせと、その場合の残差（`agentcad_core::kinds`）・変数・定数、寸法なら今の形での
//! 値の測り方、解の枝（どちら側か）の決め方を持つ。種類を足すときは `kinds.rs` に残差を、[`TYPES`] に 1 項目を足す。

use std::collections::{BTreeSet, HashMap};

use agentcad_core::kinds::{self, KindDef};
use serde::{Deserialize, Serialize};

use super::Sketch;
use crate::curves2::{distance, P2};
use crate::error::{fail, Error, Result};
use crate::geom::OtherEnd;

fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    #[serde(rename = "type")]
    pub kind: String,
    pub refs: Vec<String>,
    #[serde(default)]
    pub value: Option<f64>,
    /// 解の枝（正接の側、距離の向きなど）。作ったときの形から決めて保持する。
    #[serde(default = "one")]
    pub sign: f64,
    /// fix の固定座標 / 円どうしの正接の係数（外接 [1,1]、内接 [1,-1] か [-1,1]）/ 投影した座標。
    #[serde(default)]
    pub data: Option<Vec<f64>>,
    /// 式（例 "width/2"）。あれば再生成のときに value を上書きする。
    #[serde(default)]
    pub expr: Option<String>,
    /// 寸法の文字の位置（既定の位置からのずれ、スケッチの座標）。
    #[serde(default)]
    pub label: Option<[f64; 2]>,
    /// 投影元（on_edge・外部参照）: モデルのエッジの永続名など。
    #[serde(default)]
    pub source: Option<String>,
    /// 投影元がエッジの端（`edge:…@vertex`）のときの、反対の端（スケッチの座標）。
    #[serde(default, skip_serializing_if = "OtherEnd::is_none")]
    pub other: OtherEnd<P2>,
    /// 参照寸法: 形を決めず、今の形を測った値を見せるだけ（図面の作図で、もう決まっている所に付けた寸法。D115）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub driven: bool,
}

impl Constraint {
    pub fn new(kind: &str, refs: Vec<String>, value: Option<f64>) -> Self {
        Constraint {
            kind: kind.into(),
            refs,
            value,
            sign: 1.0,
            data: None,
            expr: None,
            label: None,
            source: None,
            other: OtherEnd(None),
            driven: false,
        }
    }

    fn first(&self) -> &str {
        &self.refs[0]
    }
}

// ---------------------------------------------------------------- ソルバの変数

/// 要素 → ソルバの変数の番号。点は x の位置（y は +1）、円・円弧は半径の位置。
pub(super) struct Unknowns<'a> {
    pub sketch: &'a Sketch,
    pub index: HashMap<String, usize>,
}

impl Unknowns<'_> {
    pub fn point(&self, id: &str) -> [usize; 2] {
        let i = self.index[id];
        [i, i + 1]
    }

    /// 線・円・円弧が参照する点（線: 両端 / 円: 中心 / 円弧: 中心・始点・終点）。
    pub fn points(&self, id: &str) -> Vec<usize> {
        let points = self.sketch.entities[id].points();
        points.into_iter().flat_map(|p| self.point(p)).collect()
    }

    pub fn radius(&self, id: &str) -> usize {
        self.index[id]
    }

    fn center(&self, id: &str) -> [usize; 2] {
        self.point(self.sketch.entities[id].center().unwrap_or(id))
    }

    /// 要素を無限の直線・円とみなした形（点: x, y / 線: 両端 / 円・円弧: 中心, 半径）。
    pub fn shape(&self, id: &str) -> Vec<usize> {
        let e = &self.sketch.entities[id];
        if e.is_point() {
            self.point(id).to_vec()
        } else if e.is_line() {
            self.points(id)
        } else {
            let [x, y] = self.center(id);
            vec![x, y, self.radius(id)]
        }
    }
}

// ---------------------------------------------------------------- 表

/// 参照できる要素。
#[derive(Clone, Copy, PartialEq)]
enum Ref {
    Point,
    Line,
    Circle,
    Arc,
    /// 円か円弧
    Round,
}

/// 式の変数。
#[derive(Clone, Copy)]
enum Pick {
    Shapes,
    Centers,
    Radii,
    CentersAndRadii,
    /// 参照している点だけ（円弧の半径は使わない）
    Points,
}

type Constants = fn(&Constraint) -> Vec<f64>;
type Measure = fn(&Sketch, &[String]) -> f64;
type Branch = fn(&Sketch, &mut Constraint);

/// 参照の型の組み合わせ 1 つと、その場合の式。
pub struct Form {
    refs: &'static [Ref],
    residual: &'static str,
    constants: Constants,
    pick: Pick,
    /// 正接で、2 要素が共有する点（接点）が分かっているときの式。
    /// 「距離 = 半径」型の式は、共有する点があると重根になりヤコビアンが 0 になる（自由度を誤判定する）。
    at_contact: Option<&'static str>,
}

pub struct ConstraintType {
    name: &'static str,
    forms: &'static [Form],
    /// 今の形での値。あれば寸法拘束。
    pub measure: Option<Measure>,
    /// 解の枝を、今の形から決めて拘束に書き込む。
    pub(super) branch: Option<Branch>,
}

const fn form(refs: &'static [Ref], residual: &'static str, constants: Constants, pick: Pick) -> Form {
    Form {
        refs,
        residual,
        constants,
        pick,
        at_contact: None,
    }
}

const fn geometry(name: &'static str, forms: &'static [Form], branch: Option<Branch>) -> ConstraintType {
    ConstraintType {
        name,
        forms,
        measure: None,
        branch,
    }
}

const fn dimension(
    name: &'static str,
    forms: &'static [Form],
    measure: Measure,
    branch: Option<Branch>,
) -> ConstraintType {
    ConstraintType {
        name,
        forms,
        measure: Some(measure),
        branch,
    }
}

const NONE: Constants = |_| Vec::new();
const VALUE: Constants = |c| vec![c.value.unwrap_or(0.0)];
const VALUE_AND_SIGN: Constants = |c| vec![c.value.unwrap_or(0.0), c.sign];
const DATA: Constants = |c| c.data.clone().unwrap_or_default();

static TYPES: &[ConstraintType] = &[
    geometry(
        "coincident",
        &[form(&[Ref::Point, Ref::Point], "coincident", NONE, Pick::Shapes)],
        None,
    ),
    geometry(
        "horizontal",
        &[
            form(&[Ref::Line], "horizontal", NONE, Pick::Shapes),
            form(&[Ref::Point, Ref::Point], "horizontal", NONE, Pick::Shapes),
        ],
        None,
    ),
    geometry(
        "vertical",
        &[
            form(&[Ref::Line], "vertical", NONE, Pick::Shapes),
            form(&[Ref::Point, Ref::Point], "vertical", NONE, Pick::Shapes),
        ],
        None,
    ),
    geometry(
        "parallel",
        &[form(&[Ref::Line, Ref::Line], "parallel", NONE, Pick::Shapes)],
        None,
    ),
    geometry(
        "perpendicular",
        &[form(&[Ref::Line, Ref::Line], "perpendicular", NONE, Pick::Shapes)],
        None,
    ),
    geometry(
        "equal",
        &[
            form(&[Ref::Line, Ref::Line], "equal_len", NONE, Pick::Shapes),
            form(&[Ref::Round, Ref::Round], "equal_param", NONE, Pick::Radii),
        ],
        None,
    ),
    geometry(
        "point_on_line",
        &[form(
            &[Ref::Point, Ref::Line],
            "point_on_line",
            NONE,
            Pick::Shapes,
        )],
        None,
    ),
    geometry(
        "point_on_circle",
        &[form(
            &[Ref::Point, Ref::Round],
            "point_on_circle",
            NONE,
            Pick::Shapes,
        )],
        None,
    ),
    geometry(
        "midpoint",
        &[form(&[Ref::Point, Ref::Line], "midpoint", NONE, Pick::Shapes)],
        None,
    ),
    geometry(
        "tangent",
        &[
            Form {
                at_contact: Some("tangent_at"),
                ..form(
                    &[Ref::Line, Ref::Round],
                    "tangent",
                    |c| vec![c.sign],
                    Pick::Shapes,
                )
            },
            Form {
                at_contact: Some("tangent_cc_at"),
                ..form(
                    &[Ref::Round, Ref::Round],
                    "tangent_cc",
                    DATA,
                    Pick::CentersAndRadii,
                )
            },
        ],
        Some(tangent_side),
    ),
    geometry(
        "concentric",
        &[form(&[Ref::Round, Ref::Round], "coincident", NONE, Pick::Centers)],
        None,
    ),
    geometry(
        "symmetric",
        &[form(
            &[Ref::Point, Ref::Point, Ref::Line],
            "symmetric",
            NONE,
            Pick::Shapes,
        )],
        None,
    ),
    // 3 点が一直線（オフセットした円弧の端点を、元の端点と中心を結ぶ線の上に保つ）
    geometry(
        "collinear",
        &[form(
            &[Ref::Point, Ref::Point, Ref::Point],
            "collinear3",
            NONE,
            Pick::Shapes,
        )],
        None,
    ),
    geometry(
        "fix",
        &[form(&[Ref::Point], "fix", DATA, Pick::Shapes)],
        Some(|sk, c| c.data = Some(sk.xy(c.first()).to_vec())),
    ),
    // 外部参照（ほかのスケッチ）: 点を、ほかのスケッチの点（source = "スケッチID:点ID"）の投影に一致させる /
    // ほかのスケッチの線（"スケッチID:線ID"）の投影の上に置く。data は投影した座標（再生成で更新）
    geometry(
        "ext_point",
        &[form(&[Ref::Point], "fix", DATA, Pick::Shapes)],
        None,
    ),
    geometry(
        "ext_line",
        &[form(&[Ref::Point], "on_fixed_line", DATA, Pick::Shapes)],
        None,
    ),
    dimension(
        "distance",
        &[
            form(&[Ref::Point, Ref::Point], "dist_pp", VALUE, Pick::Shapes),
            form(&[Ref::Point, Ref::Line], "dist_pl", VALUE_AND_SIGN, Pick::Shapes),
        ],
        |sk, r| match sk.entities[&r[1]].is_line() {
            true => signed_distance(sk, sk.xy(&r[0]), &r[1]).abs(),
            false => distance(sk.xy(&r[0]), sk.xy(&r[1])),
        },
        Some(|sk, c| {
            if sk.entities[&c.refs[1]].is_line() {
                c.sign = sign(signed_distance(sk, sk.xy(c.first()), &c.refs[1]));
            }
        }),
    ),
    dimension(
        "hdistance",
        &[form(
            &[Ref::Point, Ref::Point],
            "hdist",
            VALUE_AND_SIGN,
            Pick::Shapes,
        )],
        |sk, r| delta(sk, r, 0).abs(),
        Some(|sk, c| c.sign = sign(delta(sk, &c.refs, 0))),
    ),
    dimension(
        "vdistance",
        &[form(
            &[Ref::Point, Ref::Point],
            "vdist",
            VALUE_AND_SIGN,
            Pick::Shapes,
        )],
        |sk, r| delta(sk, r, 1).abs(),
        Some(|sk, c| c.sign = sign(delta(sk, &c.refs, 1))),
    ),
    dimension(
        "length",
        &[form(&[Ref::Line], "length", VALUE, Pick::Shapes)],
        |sk, r| sk.curve(&r[0]).length(),
        None,
    ),
    dimension(
        "radius",
        &[form(&[Ref::Round], "param_value", VALUE, Pick::Radii)],
        |sk, r| radius(sk, &r[0]),
        None,
    ),
    dimension(
        "diameter",
        &[form(
            &[Ref::Round],
            "param_value",
            |c| vec![c.value.unwrap_or(0.0) / 2.0],
            Pick::Radii,
        )],
        |sk, r| 2.0 * radius(sk, &r[0]),
        None,
    ),
    // オフセット（円・円弧）: 半径の差 = 値。refs = [新しい方, 元]（線のオフセットは 平行 + 距離 で表す）
    dimension(
        "offset",
        &[form(
            &[Ref::Round, Ref::Round],
            "param_diff",
            |c| vec![c.sign * c.value.unwrap_or(0.0)],
            Pick::Radii,
        )],
        |sk, r| (radius(sk, &r[0]) - radius(sk, &r[1])).abs(),
        Some(|sk, c| c.sign = sign(radius(sk, &c.refs[0]) - radius(sk, &c.refs[1]))),
    ),
    // 投影（エンティティ変換）: 要素をモデルのエッジ（source）の投影に固定する。data は投影した形
    geometry(
        "on_edge",
        &[
            form(&[Ref::Line], "fix_line", DATA, Pick::Shapes),
            form(&[Ref::Circle], "fix_circle", DATA, Pick::Shapes),
            form(&[Ref::Arc], "fix_arc", DATA, Pick::Points),
        ],
        Some(|sk, c| {
            if c.data.is_none() {
                c.data = Some(sk.geometry(c.first()));
            }
        }),
    ),
    dimension(
        "angle",
        &[form(
            &[Ref::Line, Ref::Line],
            "angle",
            |c| vec![c.value.unwrap_or(0.0).to_radians()],
            Pick::Shapes,
        )],
        measure_angle,
        None,
    ),
];

/// 拘束の種類。無ければ `None`。
pub fn find_type(name: &str) -> Option<&'static ConstraintType> {
    TYPES.iter().find(|t| t.name == name)
}

/// 寸法（値のある拘束）か。
pub fn is_dimension(name: &str) -> bool {
    find_type(name).is_some_and(|t| t.measure.is_some())
}

impl Ref {
    fn accepts(self, type_name: &str) -> bool {
        match self {
            Ref::Point => type_name == "point",
            Ref::Line => type_name == "line",
            Ref::Circle => type_name == "circle",
            Ref::Arc => type_name == "arc",
            Ref::Round => matches!(type_name, "circle" | "arc"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Ref::Point => "Point",
            Ref::Line => "Line",
            Ref::Circle => "Circle",
            Ref::Arc => "Arc",
            Ref::Round => "Circle|Arc",
        }
    }
}

/// 拘束の参照に合う組み合わせ。
pub(super) fn form_of(sk: &Sketch, c: &Constraint) -> Result<&'static Form> {
    let Some(spec) = find_type(&c.kind) else {
        fail!("unknown constraint {}", c.kind);
    };
    let mut types = Vec::with_capacity(c.refs.len());
    for r in &c.refs {
        match sk.entities.get(r) {
            Some(e) => types.push(e.type_name()),
            None => fail!("エンティティ {r} がありません"),
        }
    }
    let fits =
        |f: &&Form| f.refs.len() == types.len() && f.refs.iter().zip(&types).all(|(r, t)| r.accepts(t));
    spec.forms.iter().find(fits).ok_or_else(|| {
        let names = |f: &Form| f.refs.iter().map(|r| r.name()).collect::<Vec<_>>().join(",");
        let needed: Vec<String> = spec.forms.iter().map(names).collect();
        Error(format!(
            "{} の参照が不正です（必要: {}）",
            c.kind,
            needed.join(" / ")
        ))
    })
}

pub(super) type Equation = (&'static KindDef, Vec<usize>, Vec<f64>);

pub(super) fn residual(name: &str) -> Result<&'static KindDef> {
    kinds::find(name).ok_or_else(|| Error(format!("拘束の式 {name} がありません")))
}

/// 拘束の式・変数・定数。
pub(super) fn equation(v: &Unknowns, c: &Constraint) -> Result<Equation> {
    let form = form_of(v.sketch, c)?;
    let contact = form
        .at_contact
        .and_then(|name| Some((name, contact_point(v.sketch, c)?)));
    if let Some((name, contact)) = contact {
        let (a, b) = (&c.refs[0], &c.refs[1]);
        let mut variables = match v.sketch.entities[a].is_line() {
            true => v.points(a),
            false => v.center(a).to_vec(),
        };
        variables.extend(v.center(b));
        variables.extend(v.point(&contact));
        return Ok((residual(name)?, variables, Vec::new()));
    }
    let refs = || c.refs.iter();
    let variables = match form.pick {
        Pick::Shapes => refs().flat_map(|r| v.shape(r)).collect(),
        Pick::Centers => refs().flat_map(|r| v.center(r)).collect(),
        Pick::Radii => refs().map(|r| v.radius(r)).collect(),
        Pick::CentersAndRadii => refs()
            .flat_map(|r| v.center(r))
            .chain(refs().map(|r| v.radius(r)))
            .collect(),
        Pick::Points => refs().flat_map(|r| v.points(r)).collect(),
    };
    let (kind, constants) = (residual(form.residual)?, (form.constants)(c));
    if constants.len() < kind.n_consts {
        fail!("{} の座標がありません", c.kind);
    }
    Ok((kind, variables, constants))
}

/// 円・円弧の上にあると分かっている点（円弧の端点、点-円上拘束、それらと一致する点）。
fn points_on<'a>(sk: &'a Sketch, id: &str) -> BTreeSet<&'a str> {
    let mut on: BTreeSet<&str> = sk.entities[id].ends().into_iter().flatten().collect();
    let constraints = sk.constraints.values();
    on.extend(
        constraints
            .clone()
            .filter(|c| c.kind == "point_on_circle" && c.refs[1] == id)
            .map(Constraint::first),
    );
    for _ in 0..2 {
        for c in constraints.clone().filter(|c| c.kind == "coincident") {
            if c.refs.iter().any(|r| on.contains(r.as_str())) {
                on.extend(c.refs.iter().map(String::as_str));
            }
        }
    }
    on
}

/// 正接する 2 要素が共有する点（接点）。分からなければ `None`。
fn contact_point(sk: &Sketch, c: &Constraint) -> Option<String> {
    let (a, b) = (&c.refs[0], &c.refs[1]);
    let on_a = match &sk.entities[a] {
        e if e.is_line() => e.ends().into_iter().flatten().collect(),
        _ => points_on(sk, a),
    };
    on_a.intersection(&points_on(sk, b)).next().map(|p| p.to_string())
}

// ---------------------------------------------------------------- 測定と、解の枝

fn sign(v: f64) -> f64 {
    if v >= 0.0 {
        1.0
    } else {
        -1.0
    }
}

fn radius(sk: &Sketch, id: &str) -> f64 {
    sk.entities[id].radius().unwrap_or(0.0)
}

fn delta(sk: &Sketch, refs: &[String], axis: usize) -> f64 {
    sk.xy(&refs[1])[axis] - sk.xy(&refs[0])[axis]
}

/// 点の、線からの符号付き距離（線の左側が正）。
fn signed_distance(sk: &Sketch, p: [f64; 2], line: &str) -> f64 {
    let curve = sk.curve(line);
    let (a, b) = (curve.start(), curve.end());
    let length = distance(a, b);
    let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    cross / if length == 0.0 { 1.0 } else { length }
}

/// 線 1 → 線 2 の符号付き角度（度）。
fn measure_angle(sk: &Sketch, refs: &[String]) -> f64 {
    let direction = |r: &String| {
        let c = sk.curve(r);
        let (a, b) = (c.start(), c.end());
        [b[0] - a[0], b[1] - a[1]]
    };
    let (u, w) = (direction(&refs[0]), direction(&refs[1]));
    (u[0] * w[1] - u[1] * w[0])
        .atan2(u[0] * w[0] + u[1] * w[1])
        .to_degrees()
}

fn tangent_side(sk: &Sketch, c: &mut Constraint) {
    let (a, b) = (&c.refs[0], &c.refs[1]);
    let center = |id: &str| sk.xy(sk.entities[id].center().unwrap_or(id));
    if sk.entities[a].is_line() {
        c.sign = sign(signed_distance(sk, center(b), a));
        return;
    }
    let (d, ra, rb) = (distance(center(a), center(b)), radius(sk, a), radius(sk, b));
    c.data = Some(if (d - (ra + rb)).abs() <= (d - (ra - rb).abs()).abs() {
        vec![1.0, 1.0] // 外接
    } else if ra >= rb {
        vec![1.0, -1.0] // 内接
    } else {
        vec![-1.0, 1.0]
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_uses_a_known_residual() {
        for t in TYPES {
            for f in t.forms {
                assert!(residual(f.residual).is_ok(), "{}", t.name);
                assert!(f.at_contact.is_none_or(|n| residual(n).is_ok()), "{}", t.name);
            }
        }
    }
}
