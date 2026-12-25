//! 再生成のときにフィーチャーから見えるもの。参照の解決と、ボディの合成もここにある。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;

use super::feature::{DirRef, Feature, Op, PlaneRef};
use super::features::SketchFeature;
use crate::curves2::P2;
use crate::error::{fail, Result};
use crate::geom::{cross, dot, norm, standard_plane, sub, unit, Plane, P3};
use crate::kernel::profile::Profile;
use crate::kernel::{straight_edge, Boolean, Cylinder, Kernel, Made, Shape};
use crate::naming::{name_result, Found, TopoNames};
use crate::sketch::Solved;

/// 形と、面・エッジの名前。
#[derive(Clone, Debug)]
pub struct Body {
    pub shape: Arc<Shape>,
    pub names: Arc<TopoNames>,
}

/// 分かれた部分のそれぞれから取った形が、どれも同じなら、その形。
fn agreed<T: Copy>(
    parts: &[usize],
    shape: impl Fn(usize) -> Option<T>,
    same: impl Fn(&T, &T) -> bool,
) -> Agreed<T> {
    let all: Option<Vec<T>> = parts.iter().map(|&i| shape(i)).collect();
    match all.as_deref() {
        Some([first, rest @ ..]) if rest.iter().all(|other| same(first, other)) => Agreed::Same(*first),
        Some(_) => Agreed::Differs,
        None => Agreed::NotSuch,
    }
}

enum Agreed<T> {
    Same(T),
    /// 部分ごとに違う
    Differs,
    /// その種類の形ではない
    NotSuch,
}

impl Body {
    /// 参照の指す面が、ある平面・軸の上にあるか。参照が複数に分かれた面を指していても、同じ平面・軸なら使える。
    /// どちらでもなければ `None`。
    pub fn plane_of(&self, faces: &[usize], name: &str) -> Result<Option<Plane>> {
        let tolerance = self.shape.flatness();
        let same = |a: &Plane, b: &Plane| {
            dot(a.normal, b.normal) > 1.0 - 1e-9 && a.height(b.origin).abs() <= tolerance
        };
        self.one(agreed(faces, |f| self.shape.face_plane(f), same), faces, name)
    }

    pub fn cylinder_of(&self, faces: &[usize], name: &str) -> Result<Option<Cylinder>> {
        let tolerance = self.shape.flatness();
        let same = |a: &Cylinder, b: &Cylinder| {
            let away = cross(sub(b.point, a.point), unit(a.direction));
            dot(unit(a.direction), unit(b.direction)).abs() > 1.0 - 1e-9
                && norm(away) <= tolerance
                && (a.radius - b.radius).abs() <= tolerance
        };
        self.one(
            agreed(faces, |f| self.shape.face_cylinder(f).copied(), same),
            faces,
            name,
        )
    }

    fn one<T>(&self, found: Agreed<T>, faces: &[usize], name: &str) -> Result<Option<T>> {
        match found {
            Agreed::Same(shape) => Ok(Some(shape)),
            Agreed::NotSuch => Ok(None),
            Agreed::Differs => {
                let names = faces.iter().map(|&f| self.names.face_label(f));
                fail!("{}", ambiguous("面", name, names))
            }
        }
    }
}

fn ambiguous<'a>(kind: &str, name: &str, candidates: impl Iterator<Item = &'a str>) -> String {
    let candidates: Vec<&str> = candidates.collect();
    format!(
        "{kind} {name} は {} つに分かれているので、1 つに決まりません（候補: {}）",
        candidates.len(),
        candidates.join("、")
    )
}

/// 再生成したスケッチ。
#[derive(Clone, Debug)]
pub struct SketchData {
    pub profile: Profile,
    /// 作図線（回転軸に使える）の両端。
    pub axes: IndexMap<String, [P2; 2]>,
    pub solve: Solved,
}

#[derive(Clone, Debug)]
pub enum Data {
    Sketch(Box<SketchData>),
    Plane(Plane),
}

/// フィーチャーの結果。
#[derive(Clone, Debug, Default)]
pub struct Output {
    /// ボディを出すフィーチャーだけ。
    pub body: Option<Body>,
    /// スケッチ・参照平面。
    pub data: Option<Data>,
    pub error: Option<String>,
    pub warning: Option<String>,
}

pub type Results = HashMap<String, Arc<Output>>;

impl Output {
    pub fn body(shape: Arc<Shape>, names: TopoNames) -> Output {
        let names = Arc::new(names);
        Output {
            body: Some(Body { shape, names }),
            ..Output::default()
        }
    }

    pub fn data(data: Data) -> Output {
        Output {
            data: Some(data),
            ..Output::default()
        }
    }

    pub fn failed(error: String) -> Output {
        Output {
            error: Some(error),
            ..Output::default()
        }
    }

    pub fn sketch(&self) -> Option<&SketchData> {
        match &self.data {
            Some(Data::Sketch(s)) => Some(s),
            _ => None,
        }
    }
}

fn certain<'a>(kind: &str, name: &str, found: Found, label: impl Fn(usize) -> &'a str) -> Result<Vec<usize>> {
    if found.mixed {
        fail!("{}", ambiguous(kind, name, found.items.iter().map(|&i| label(i))));
    }
    Ok(found.items)
}

/// 集めて、同じものは 1 つにする。
fn distinct(lists: impl Iterator<Item = Result<Vec<usize>>>) -> Result<Vec<usize>> {
    let mut out: Vec<usize> = Vec::new();
    for list in lists {
        for i in list? {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    Ok(out)
}

pub struct Context<'a> {
    pub kernel: Kernel,
    /// 直前のボディ（このフィーチャーより前で、最後にボディを出したフィーチャーの結果）。
    pub body: Option<Body>,
    results: &'a Results,
    features: &'a [Arc<Feature>],
    /// 作っている間の警告（参照の付け替えなど）。
    notes: Rc<RefCell<Vec<String>>>,
}

impl<'a> Context<'a> {
    pub fn new(
        kernel: Kernel,
        body: Option<Body>,
        results: &'a Results,
        features: &'a [Arc<Feature>],
    ) -> Context<'a> {
        Context {
            kernel,
            body,
            results,
            features,
            notes: Rc::default(),
        }
    }

    /// 直前のボディだけを替えたもの。警告は同じ所にたまる。
    fn with_body(&self, body: Option<Body>) -> Context<'a> {
        Context {
            body,
            notes: self.notes.clone(),
            ..*self
        }
    }

    pub fn note(&self, text: String) {
        self.notes.borrow_mut().push(text);
    }

    pub fn take_notes(&self) -> Vec<String> {
        self.notes.take()
    }

    pub fn feature(&self, id: &str) -> Option<&'a Feature> {
        self.features.iter().find(|f| f.id == id).map(|f| &**f)
    }

    /// 使える結果（エラーの無いもの）。
    fn result(&self, id: &str) -> Option<&'a Output> {
        self.results.get(id).map(|r| &**r).filter(|r| r.error.is_none())
    }

    // ------------------------------------------------------------ 参照の解決
    fn body_with(&self, kind: &str, name: &str) -> Result<&Body> {
        match &self.body {
            Some(body) => Ok(body),
            None => fail!("{kind} {name} が見つかりません（ボディがありません）"),
        }
    }

    /// 面の参照 → 直前のボディと、見つかった面（分かれていれば複数）。条件を外して見つけたら警告を残す。
    fn faces(&self, name: &str) -> Result<(&Body, Found)> {
        let body = self.body_with("面", name)?;
        let found = body.names.find_faces(name)?;
        self.note_repaired(name, &found, |f| body.names.face_label(f));
        Ok((body, found))
    }

    fn edges(&self, name: &str) -> Result<(&Body, Found)> {
        let body = self.body_with("エッジ", name)?;
        let found = body.names.find_edges(name)?;
        self.note_repaired(name, &found, |e| body.names.edge_label(e));
        Ok((body, found))
    }

    fn note_repaired<'n>(&self, name: &str, found: &Found, label: impl Fn(usize) -> &'n str) {
        if found.repaired {
            self.note(format!(
                "参照 {name} を {} に付け替えました",
                label(found.items[0])
            ));
        }
    }

    /// 面の参照の一覧の指す面の全部（重なりは除く）。関係の無い面が混ざるかもしれないときは断る。
    pub fn all_faces(&self, names: &[String]) -> Result<Vec<usize>> {
        let of = |name: &String| {
            let (body, found) = self.faces(name)?;
            certain("面", name, found, |f| body.names.face_label(f))
        };
        distinct(names.iter().map(of))
    }

    pub fn all_edges(&self, names: &[String]) -> Result<Vec<usize>> {
        let of = |name: &String| {
            let (body, found) = self.edges(name)?;
            certain("エッジ", name, found, |e| body.names.edge_label(e))
        };
        distinct(names.iter().map(of))
    }

    /// 1 本に決まるエッジ。
    fn edge(&self, name: &str) -> Result<(&Body, usize)> {
        let (body, Found { items: edges, .. }) = self.edges(name)?;
        match edges[..] {
            [edge] => Ok((body, edge)),
            _ => {
                let names = edges.iter().map(|&e| body.names.edge_label(e));
                fail!("{}", ambiguous("エッジ", name, names))
            }
        }
    }

    /// エッジの折れ線の線分。
    pub fn edge_segments(&self, name: &str) -> Result<&[[P3; 2]]> {
        let (body, edge) = self.edge(name)?;
        Ok(&body.shape.edges()[edge].segments)
    }

    pub fn plane(&self, reference: &PlaneRef) -> Result<Plane> {
        match reference {
            PlaneRef::Plane(name) => match standard_plane(name) {
                Some(plane) => Ok(plane),
                None => fail!("平面 {name} はありません"),
            },
            PlaneRef::Feature(id) => match self.result(id).and_then(|r| r.data.as_ref()) {
                Some(Data::Plane(plane)) => Ok(*plane),
                _ => fail!("参照平面 {id} が無効です"),
            },
            PlaneRef::Face(name) => {
                let (body, Found { items: faces, .. }) = self.faces(name)?;
                match body.plane_of(&faces, name)? {
                    Some(plane) => Ok(plane),
                    None => fail!("面 {name} は平面ではありません"),
                }
            }
        }
    }

    /// 直線のエッジ → (上の点, 方向)。分かれていても、1 本の直線に並んでいれば使える。
    fn edge_line(&self, name: &str) -> Result<(P3, P3)> {
        let (body, Found { items: edges, .. }) = self.edges(name)?;
        let tolerance = body.shape.flatness();
        let same = |a: &(P3, P3), b: &(P3, P3)| {
            dot(a.1, b.1).abs() > 1.0 - 1e-9 && norm(cross(sub(b.0, a.0), a.1)) <= tolerance
        };
        match agreed(&edges, |e| straight_edge(&body.shape.edges()[e]), same) {
            Agreed::Same(line) => Ok(line),
            Agreed::NotSuch => fail!("エッジ {name} は直線ではありません"),
            Agreed::Differs => {
                let names = edges.iter().map(|&e| body.names.edge_label(e));
                fail!("{}", ambiguous("エッジ", name, names))
            }
        }
    }

    pub fn direction(&self, reference: &DirRef) -> Result<P3> {
        match reference {
            DirRef::Axis(name) => match name.as_str() {
                "X" => Ok([1.0, 0.0, 0.0]),
                "Y" => Ok([0.0, 1.0, 0.0]),
                "Z" => Ok([0.0, 0.0, 1.0]),
                _ => fail!("軸 {name} はありません（X / Y / Z）"),
            },
            DirRef::Edge(name) => Ok(self.edge_line(name)?.1),
            DirRef::Face(_) => fail!("向きには X / Y / Z か直線のエッジを指定してください"),
        }
    }

    /// 回転軸 → (軸の上の点, 方向)。
    pub fn axis(&self, reference: &DirRef) -> Result<(P3, P3)> {
        match reference {
            DirRef::Axis(_) => Ok(([0.0; 3], self.direction(reference)?)),
            DirRef::Edge(name) => self.edge_line(name),
            DirRef::Face(name) => {
                let (body, Found { items: faces, .. }) = self.faces(name)?;
                match body.cylinder_of(&faces, name)? {
                    Some(c) => Ok((c.point, c.direction)),
                    None => fail!("面 {name} は円筒面ではありません"),
                }
            }
        }
    }

    /// 再生成したスケッチの結果。
    pub fn sketch_result(&self, id: &str) -> Result<&'a SketchData> {
        match self.result(id).and_then(Output::sketch) {
            Some(data) => Ok(data),
            None => fail!("スケッチ {id} が無効です"),
        }
    }

    /// 押し出し・回転・スイープの断面。
    pub fn profile(&self, sketch: &str) -> Result<&'a Profile> {
        let profile = &self.sketch_result(sketch)?.profile;
        if profile.loops.is_empty() {
            fail!("閉じたプロファイルがありません");
        }
        Ok(profile)
    }

    /// スケッチの定義と、再生成の結果。`what` はエラーでの呼び方。
    pub fn sketch(&self, id: &str, what: &str) -> Result<(&'a SketchFeature, &'a SketchData)> {
        let feature = self.feature(id).and_then(Feature::sketch);
        match (feature, self.result(id).and_then(Output::sketch)) {
            (Some(feature), Some(data)) => Ok((feature, data)),
            _ => fail!("{what} {id} が無効です"),
        }
    }

    /// 直前のボディが、平面の法線の向きに占める範囲（平面の原点からの距離の最小・最大）。
    pub fn extent(&self, plane: &Plane) -> Result<(f64, f64)> {
        match self.body.as_ref().and_then(|b| b.shape.extent(plane)) {
            Some(extent) => Ok(extent),
            None => fail!("全貫通の相手になるボディがありません"),
        }
    }

    // ------------------------------------------------------------ ボディの合成
    /// 同じ操作のツールの形（面の名前の頭, 形）を、まとめて 1 回の演算で直前のボディと合成する（D80）。
    /// 1 つずつ重ねると、そのたびに大きくなったボディ全体を計算し直すことになる。
    pub fn combine_all(&self, op: Op, tools: &[(String, Made)]) -> Result<Output> {
        let boolean = match op {
            Op::Add => Boolean::Union,
            Op::Cut => Boolean::Cut,
            Op::Common | Op::New => return self.combine_each(op, tools),
        };
        let Some(body) = self.body.as_ref().filter(|_| tools.len() > 1) else {
            return self.combine_each(op, tools);
        };
        let shapes: Vec<&Shape> = std::iter::once(&*body.shape)
            .chain(tools.iter().map(|(_, t)| &*t.shape))
            .collect();
        // まとめると断られる形でも、1 つずつなら作れることがある。だめなら、そちらのエラーを返す
        let Ok(made) = self.kernel.boolean(boolean, &shapes) else {
            return self.combine_each(op, tools);
        };
        let names: Vec<TopoNames> = tools.iter().map(|(id, t)| name_result(id, t, &[])).collect();
        let inputs: Vec<&TopoNames> = std::iter::once(&*body.names).chain(&names).collect();
        let named = name_result(&tools[0].0, &made, &inputs);
        Ok(Output::body(made.shape, named))
    }

    fn combine_each(&self, op: Op, tools: &[(String, Made)]) -> Result<Output> {
        let mut last = Output {
            body: self.body.clone(),
            ..Output::default()
        };
        for (id, tool) in tools {
            last = self.with_body(last.body).combine(id, op, tool)?;
        }
        Ok(last)
    }

    /// 新しいツールの形を直前のボディと合成し、永続名を付ける。
    pub fn combine(&self, id: &str, op: Op, tool: &Made) -> Result<Output> {
        let names = name_result(id, tool, &[]);
        let (boolean, body) = match (op, &self.body) {
            (Op::Add, Some(body)) => (Boolean::Union, body),
            (Op::Cut, Some(body)) => (Boolean::Cut, body),
            (Op::Common, Some(body)) => (Boolean::Common, body),
            (Op::Common, None) => fail!("重なりを残す相手のボディがありません"),
            (Op::Cut, None) => fail!("切り取る対象のボディがありません"),
            _ => return Ok(Output::body(tool.shape.clone(), names)),
        };
        let made = self.kernel.boolean(boolean, &[&body.shape, &tool.shape])?;
        let named = name_result(id, &made, &[&body.names, &names]);
        // 結果にこのフィーチャーの面が 1 つも無い = 形が変わっていない（ボディの中に埋まった追加・材料に届かないカット）。
        // カーネルはエラーにしないので、気づけるように警告にする（D68）。パターンの複製（ID に "~"）は、既存の形と
        // ちょうど重なることがよくあるので対象にしない
        let unchanged = !id.contains('~') && !made.shape.faces().is_empty() && !named.has_faces_of(id);
        let mut out = Output::body(made.shape, named);
        out.warning = unchanged.then(|| {
            "形が変わりませんでした（追加した形がボディの中に埋まっている、またはカットが材料に届いていない、共通部分の形がボディを丸ごと囲んでいる）。\
             位置と向きを確かめてください（カットはスケッチ平面の法線と逆向きに掘ります）"
                .into()
        });
        Ok(out)
    }

    /// ツールの形を順に重ねていく（追加とカットが混ざるパターン用）。
    pub fn after(&self, output: Output) -> Context<'a> {
        self.with_body(output.body)
    }
}
