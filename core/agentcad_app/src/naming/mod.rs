//! トポロジカルネーミング（永続名）と参照の解決（D154）。
//!
//! 名前は「由来」と、同じ由来のものが複数あるときの「条件」でできている。
//!
//! 由来（カーネルの履歴から決まる。条件は入らない）
//! - 押し出し / 回転の側面: `<feature>/side/<スケッチの要素の ID>`
//! - 端面: `<feature>/start` | `<feature>/end`
//! - 変形して残った面: 入力の側の由来を引き継ぐ
//! - フィレットの面: `<feature>/fillet/<エッジの由来>`
//! - エッジ: `E[<面の由来 a>|<面の由来 b>]`（名前の順）
//!
//! 1 枚の面が分かれるなどして、同じ由来のものが複数できたら、見分ける条件を後ろに付ける（[`condition`]）。
//! 例: `Extrude1/end{Extrude1/side/L3}` は「`Extrude1/end` のうち、側面 L3 に接するもの」。
//!
//! 参照（フィーチャー・合致・図面・色が覚えている名前）は、作り直すたびに今の形で条件を確かめて解決する。だから、
//! 条件の書かれていない参照は、その由来の全部を指す（分かれた面・エッジの、どの部分も）。
//!
//! 参照の解決（[`TopoNames::find_faces`]・[`TopoNames::find_edges`]。参照は必ずここを通す）
//! 1. 由来が同じもののうち、条件に合うもの全部
//! 2. 由来が無ければ、ほかの面と 1 枚にまとまって使われなくなった由来を探す（同じ平面に並ぶ面など）
//! 3. 合うものが無く、条件に出てくる面がモデルから消えていれば、その条件を外す（溝を消して、分かれていた面が
//!    1 枚に戻ったときなど）。1 つに決まれば採用し、付け替えたことを知らせる
//! 4. それ以外はエラー（候補つき）。似たものを黙って選ばない

mod condition;
mod numbered;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

use agentcad_core::polyline::chain;

use crate::error::{Error, Result};
use crate::geom::{along, distance, scale, P3};
use crate::kernel::facemesh::Groups;
use crate::kernel::{Made, Origin, Shape};
use condition::{distinguish, Name, Traits};

pub use condition::base_name;

/// 参照の相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topo {
    Face,
    Edge,
}

/// 由来の名前。
type Base = Arc<str>;

/// 面 1 枚の由来。
#[derive(Clone, Debug, Default, PartialEq)]
struct Roots {
    /// 名前に使う由来と、1 枚にまとまって使われなくなった由来。
    own: Vec<Base>,
    /// 丸み・面取りの面なら、間を埋めている 2 枚の面。縁を丸めても「隣の面」が変わらないように、隣を調べるときに使う。
    between: Vec<Base>,
}

impl Roots {
    fn base(&self) -> &Base {
        &self.own[0]
    }

    fn all(&self) -> impl Iterator<Item = &Base> {
        self.own.iter().chain(&self.between)
    }
}

/// 立体の面・エッジの名前。番号は [`Shape`] の面・エッジの番号。
#[derive(Clone, Debug)]
pub struct TopoNames {
    shape: Arc<Shape>,
    roots: Vec<Roots>,
    // 途中の形の名前は使わないことが多いので、要るときに作る
    edge_bases: OnceLock<Vec<String>>,
    face_labels: OnceLock<Vec<String>>,
    edge_labels: OnceLock<Vec<String>>,
    around: OnceLock<Around>,
    numbered: numbered::Names,
}

/// 見つかった面・エッジ。
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// 1 つ以上。
    pub items: Vec<usize>,
    /// 条件を外して見つけた。
    pub repaired: bool,
    /// 複数あって、参照と関係の無いものが混ざっているかもしれない。ほかの面とまとまった面は、元の面より広いので、その縁や、
    /// 分かれた部分には、元は触れていなかった所も入る。どれも同じ平面・直線の上にあることだけを使うなら困らない。
    pub mixed: bool,
}

/// 面・エッジのまわり（条件を確かめるのに使う）。
#[derive(Clone, Debug)]
struct Around {
    /// 面 → 隣の面
    faces: Vec<BTreeSet<usize>>,
    /// エッジ → 折れ線の始まりと終わりで接している、ほかの面。輪になったエッジは `None`。
    ends: Vec<Option<[BTreeSet<usize>; 2]>>,
}

pub fn edge_name(a: &str, b: &str) -> String {
    format!("E[{}|{}]", a.min(b), a.max(b))
}

/// 名前の頭の、フィーチャーの ID。
fn feature_of(base: &str) -> &str {
    base.split('/').next().unwrap_or_default()
}

/// 由来が同じものごとの番号。
fn groups<'a>(bases: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, Vec<usize>> {
    let mut out: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, base) in bases.enumerate() {
        out.entry(base).or_default().push(i);
    }
    out
}

/// 折れ線の重心。
fn middle(segments: &[[P3; 2]]) -> P3 {
    let (mut sum, mut total) = ([0.0; 3], 0.0);
    for &[a, b] in segments {
        let length = distance(a, b);
        sum = along(along(sum, a, 0.5 * length), b, 0.5 * length);
        total += length;
    }
    scale(sum, 1.0 / total.max(f64::MIN_POSITIVE))
}

/// 折れ線の両端と、そこから 1 つ内側の点。輪になっていれば `None`。
fn open_ends(segments: &[[P3; 2]]) -> Option<[(P3, P3); 2]> {
    // カーネルのエッジは順に並んでいる。面のメッシュから求めたエッジは、並べ直す
    let in_order = segments.windows(2).all(|w| w[0][1] == w[1][0]);
    let (first, last) = if in_order {
        (*segments.first()?, *segments.last()?)
    } else {
        let line = chain(segments);
        let n = line.len();
        ([line[0], line[1]], [line[n - 2], line[n - 1]])
    };
    (first[0] != last[1]).then_some([(first[0], first[1]), (last[1], last[0])])
}

/// 折れ線が `p` から `q` へ進むとき、面 `face` が左にあるか。その線分が面の三角形の辺でなければ `None`。
fn is_left(shape: &Shape, face: usize, [p, q]: [P3; 2]) -> Option<bool> {
    let mesh = &shape.faces()[face];
    let mut sides = mesh.corners().flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]]);
    sides.find_map(|[a, b]| match (a == p && b == q, a == q && b == p) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    })
}

impl TopoNames {
    fn new(shape: Arc<Shape>, roots: Vec<Roots>, numbered: numbered::Names) -> TopoNames {
        TopoNames {
            shape,
            roots,
            edge_bases: OnceLock::new(),
            face_labels: OnceLock::new(),
            edge_labels: OnceLock::new(),
            around: OnceLock::new(),
            numbered,
        }
    }

    fn face_base(&self, face: usize) -> &str {
        self.roots[face].base()
    }

    fn edge_bases(&self) -> &[String] {
        self.edge_bases.get_or_init(|| {
            let edges = self.shape.edges().iter();
            let name = edges.map(|e| edge_name(self.face_base(e.faces.0), self.face_base(e.faces.1)));
            name.collect()
        })
    }

    /// 番号ごとの面の名前。同じ名前は 2 つ無い。
    pub fn face_labels(&self) -> &[String] {
        self.face_labels.get_or_init(|| {
            let bases = (0..self.roots.len()).map(|f| self.face_base(f));
            labels(bases, |f, _| self.face_traits(f), |_| false)
        })
    }

    pub fn edge_labels(&self) -> &[String] {
        self.edge_labels.get_or_init(|| {
            let bases = self.edge_bases().iter().map(String::as_str);
            labels(
                bases,
                |e, directed| self.edge_traits(e, directed),
                |e| !self.hidden_owners(e).is_empty(),
            )
        })
    }

    pub fn face_label(&self, face: usize) -> &str {
        &self.face_labels()[face]
    }

    pub fn edge_label(&self, edge: usize) -> &str {
        &self.edge_labels()[edge]
    }

    /// フィーチャー `id` の作った面があるか。
    pub fn has_faces_of(&self, id: &str) -> bool {
        (0..self.roots.len()).any(|f| feature_of(self.face_base(f)) == id)
    }

    // ------------------------------------------------------------ まわりの面
    fn around(&self) -> &Around {
        self.around.get_or_init(|| self.look_around())
    }

    fn look_around(&self) -> Around {
        let edges = self.shape.edges();
        let mut faces = vec![BTreeSet::new(); self.roots.len()];
        for e in edges {
            faces[e.faces.0].insert(e.faces.1);
            faces[e.faces.1].insert(e.faces.0);
        }
        // 端の点を共有するエッジの、両側の面
        let mut points: Vec<P3> = Vec::new();
        let mut open: Vec<Option<usize>> = Vec::with_capacity(edges.len()); // エッジ → points の始まり
        for e in edges {
            let ends = open_ends(&e.segments);
            open.push(ends.map(|_| points.len()));
            points.extend(ends.into_iter().flatten().map(|(p, _)| p));
        }
        let mut near = Groups::of_near(&points, self.shape.flatness());
        let mut touching: HashMap<usize, BTreeSet<usize>> = HashMap::new();
        for (e, at) in edges.iter().zip(&open) {
            for end in at.iter().flat_map(|&at| [at, at + 1]) {
                let faces = touching.entry(near.root(end)).or_default();
                faces.extend([e.faces.0, e.faces.1]);
            }
        }
        let ends = edges.iter().zip(&open).map(|(e, at)| {
            let at = (*at)?;
            Some([at, at + 1].map(|end| {
                let mut faces = touching[&near.root(end)].clone();
                faces.remove(&e.faces.0);
                faces.remove(&e.faces.1);
                faces
            }))
        });
        Around {
            faces,
            ends: ends.collect(),
        }
    }

    /// 名前の小さいほうの面を左に見て進むと、エッジの折れ線の始まりから進むことになるか。両側の由来が同じなら決まらない。
    fn runs_forward(&self, edge: usize) -> Option<bool> {
        let e = &self.shape.edges()[edge];
        let (a, b) = e.faces;
        let (first, second) = (self.face_base(a), self.face_base(b));
        if first == second {
            return None;
        }
        let [(p, q), _] = open_ends(&e.segments)?;
        is_left(&self.shape, if first < second { a } else { b }, [p, q])
    }

    /// 面の由来。`own`（調べている面・エッジの両側の面）の由来は、見分ける役に立たないので除く。
    fn bases_of<'a>(&'a self, faces: &'a BTreeSet<usize>, own: &[usize]) -> BTreeSet<&'a str> {
        let all = faces.iter().flat_map(|&f| self.roots[f].all());
        all.filter(|b| own.iter().all(|&f| self.roots[f].base() != *b))
            .map(|b| &**b)
            .collect()
    }

    fn face_traits(&self, face: usize) -> Traits<'_> {
        Traits {
            home: [feature_of(self.roots[face].base()); 2],
            touches: self.bases_of(&self.around().faces[face], &[face]),
            ends: None,
            part_of: BTreeSet::new(),
            at: self.shape.faces()[face].centroid(),
            tolerance: self.shape.closeness(),
        }
    }

    /// `directed`: 進む向きも調べる（面のメッシュを見るので、要るときだけ）。
    fn edge_traits(&self, edge: usize, directed: bool) -> Traits<'_> {
        let e = &self.shape.edges()[edge];
        let ends = self.around().ends[edge].as_ref();
        let ends = ends.map(|ends| [&ends[0], &ends[1]].map(|f| self.bases_of(f, &[e.faces.0, e.faces.1])));
        let forward = if directed { self.runs_forward(edge) } else { None };
        Traits {
            home: [e.faces.0, e.faces.1].map(|f| feature_of(self.roots[f].base())),
            touches: ends.iter().flatten().flatten().copied().collect(),
            ends: ends
                .zip(forward)
                .map(|([a, b], forward)| if forward { [a, b] } else { [b, a] }),
            part_of: self.hidden_owners(edge),
            at: middle(&e.segments),
            tolerance: self.shape.closeness(),
        }
    }

    /// ほかの面とまとまった面の縁のうち、名前に残らなかったほうの部分にあるもの: その部分を作ったフィーチャー。
    ///
    /// 溝 X と溝 Y の底が 1 枚になると、名前は「X の底」になり、Y の側の縁まで「X の底の縁」と呼ばれる。そのままでは、Y が
    /// 消えたときに別の縁を指しかねないので、Y の面に接することを、いつも条件に書く。
    fn hidden_owners(&self, edge: usize) -> BTreeSet<&str> {
        let (a, b) = self.shape.edges()[edge].faces;
        let mut out = BTreeSet::new();
        for (face, other) in [(a, b), (b, a)] {
            if !self.is_merged(face) {
                continue;
            }
            let near = self.makers_near(edge, face);
            let (named, other) = (
                feature_of(self.face_base(face)),
                feature_of(self.face_base(other)),
            );
            let hidden = self.roots[face].own.iter().map(|b| feature_of(b));
            let hidden: BTreeSet<&str> = hidden.filter(|&h| h != named).collect();
            // 反対側の面で、どちらの部分かが分かるなら要らない
            if !near.contains(named) && !hidden.contains(other) {
                out.extend(hidden.intersection(&near));
            }
        }
        out
    }

    /// エッジのまわりの、`face` でない面を作ったフィーチャー。
    fn makers_near(&self, edge: usize, face: usize) -> BTreeSet<&str> {
        let (a, b) = self.shape.edges()[edge].faces;
        let other = if face == a { b } else { a };
        let ends = self.around().ends[edge].iter().flatten().flatten();
        let faces = ends.copied().chain([other]);
        faces.map(|f| feature_of(self.face_base(f))).collect()
    }

    /// `edge` が、使われなくなった由来で `wanted` と呼べるか。まとまった面の、別の部分の縁なら呼べない。
    fn was_called(&self, edge: usize, wanted: &str) -> bool {
        let (a, b) = self.shape.edges()[edge].faces;
        if !self.is_merged(a) && !self.is_merged(b) {
            return false;
        }
        let in_part = |face: usize, base: &str| {
            let near = self.makers_near(edge, face);
            let known = self.roots[face].own.iter().any(|b| near.contains(feature_of(b)));
            !self.is_merged(face) || !known || near.contains(feature_of(base))
        };
        let (of_a, of_b) = (&self.roots[a].own, &self.roots[b].own);
        let mut pairs = of_a.iter().flat_map(|x| of_b.iter().map(move |y| (x, y)));
        pairs.any(|(x, y)| edge_name(x, y) == wanted && in_part(a, x) && in_part(b, y))
    }

    // ------------------------------------------------------------ 参照の解決
    pub fn find_faces(&self, name: &str) -> Result<Found> {
        let wanted = Name::parse(name);
        let all = 0..self.roots.len();
        let mut same: Vec<usize> = all
            .clone()
            .filter(|&f| self.face_base(f) == wanted.base)
            .collect();
        if same.is_empty() {
            let merged = |f: &usize| self.roots[*f].own.iter().any(|b| **b == *wanted.base);
            same = all.filter(merged).collect();
        }
        self.pick(&wanted, &same, |f| self.face_traits(f), |f| self.is_merged(f))
            .ok_or_else(|| missing("面", name, same.iter().map(|&f| self.face_label(f))))
    }

    pub fn find_edges(&self, name: &str) -> Result<Found> {
        let wanted = Name::parse(name);
        let edges = self.shape.edges();
        let all = 0..edges.len();
        let mut same: Vec<usize> = all
            .clone()
            .filter(|&e| self.edge_bases()[e] == wanted.base)
            .collect();
        let is_merged = |e: usize| self.is_merged(edges[e].faces.0) || self.is_merged(edges[e].faces.1);
        let gone = same.is_empty();
        if gone {
            same = all.filter(|&e| self.was_called(e, &wanted.base)).collect();
        }
        let directed = wanted.condition.is_directed();
        let traits = |e: usize| {
            let mut traits = self.edge_traits(e, directed);
            if gone {
                traits.part_of.clear(); // どの部分のものかは、もう確かめた
            }
            traits
        };
        self.pick(&wanted, &same, traits, is_merged)
            .ok_or_else(|| missing("エッジ", name, same.iter().map(|&e| self.edge_label(e))))
    }

    /// ほかの由来の面とまとまった面か。
    fn is_merged(&self, face: usize) -> bool {
        self.roots[face].own.len() > 1
    }

    /// `same`（由来が同じもの）のうち、条件に合うもの。
    fn pick<'a>(
        &'a self,
        wanted: &Name,
        same: &[usize],
        traits: impl Fn(usize) -> Traits<'a>,
        is_merged: impl Fn(usize) -> bool,
    ) -> Option<Found> {
        let found = |items: Vec<usize>, repaired: bool| Found {
            mixed: items.len() > 1 && items.iter().any(|&i| is_merged(i)),
            items,
            repaired,
        };
        let condition = &wanted.condition;
        let all = same.iter().map(|&i| (i, traits(i)));
        let all: Vec<(usize, Traits)> = all.filter(|(_, t)| condition.tells_part(t)).collect();
        let exact = condition.choose(&all);
        if !exact.is_empty() {
            return Some(found(exact, false));
        }
        // モデルから消えた面についての条件は、もう確かめようがないので外す
        let exists = |base: &str| self.roots.iter().any(|r| r.all().any(|b| **b == *base));
        let left = condition.without(|base| !exists(base))?;
        let items = left.choose(&all);
        (items.len() == 1).then(|| found(items, true))
    }

    /// 由来が `name` のものだけを見た、条件に合う面（色を引くとき。まとまって使われなくなった名前は探さない）。
    pub fn own_faces(&self, name: &str) -> Vec<usize> {
        let base = base_name(name);
        let found = self.find_faces(name).map(|f| f.items).unwrap_or_default();
        found
            .into_iter()
            .filter(|&f| **self.roots[f].base() == *base)
            .collect()
    }

    /// 参照の一覧が指すものの、今の名前。見つからない参照は、そのまま残す。
    pub fn current(&self, topo: Topo, references: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for name in references {
            let (found, labels) = match topo {
                Topo::Face => (self.find_faces(name), self.face_labels()),
                Topo::Edge => (self.find_edges(name), self.edge_labels()),
            };
            let now = match found {
                Ok(found) => found.items.iter().map(|&i| labels[i].clone()).collect(),
                Err(_) => vec![name.clone()],
            };
            for name in now {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        out
    }

    // ------------------------------------------------------------ 以前の名前
    /// 番号（`#2`）で見分けていたころの名前 → 今の名前。古い CAD データを開くときだけ使う。
    pub fn renamed(&self, topo: Topo, old: &str) -> Option<&str> {
        match topo {
            Topo::Face => self.numbered.face(old).map(|f| self.face_label(f)),
            Topo::Edge => self.numbered.edge(old).map(|e| self.edge_label(e)),
        }
    }
}

fn missing<'a>(kind: &str, name: &str, candidates: impl Iterator<Item = &'a str>) -> Error {
    let candidates: Vec<&str> = candidates.collect();
    let hint = match candidates.is_empty() {
        true => String::new(),
        false => format!("（候補: {}）", candidates.join("、")),
    };
    Error(format!("{kind} {name} が見つかりません{hint}"))
}

/// 由来に、必要なら条件を付けて、1 つずつ違う名前にする。`traits` の 2 つ目の値は、エッジの向きも調べるか。`partial` は、
/// 1 つしか無くても条件の要るもの。
fn labels<'a, 'b>(
    bases: impl Iterator<Item = &'a str> + Clone,
    traits: impl Fn(usize, bool) -> Traits<'b>,
    partial: impl Fn(usize) -> bool,
) -> Vec<String> {
    let mut out: Vec<String> = bases.clone().map(String::from).collect();
    for (base, members) in groups(bases) {
        if members.len() == 1 && !partial(members[0]) {
            continue;
        }
        let named = |directed: bool| -> Vec<Name> {
            let all: Vec<Traits> = members.iter().map(|&i| traits(i, directed)).collect();
            (0..all.len()).map(|k| distinguish(base, &all, k)).collect()
        };
        let mut names = named(false);
        if names.iter().any(|n| n.condition.is_ranked()) {
            names = named(true);
        }
        for (&i, name) in members.iter().zip(&names) {
            out[i] = name.to_string();
        }
    }
    out
}

/// フィーチャー `id` の演算の結果に名前を付ける。`inputs` は、演算に渡した形の名前（渡した順）。
pub fn name_result(id: &str, made: &Made, inputs: &[&TopoNames]) -> TopoNames {
    let kept = |origin: &Origin| match *origin {
        Origin::Kept { input, face } => inputs.get(input).and_then(|names| names.roots.get(face)),
        _ => None,
    };
    let new = |base: String| Roots {
        own: vec![base.into()],
        between: vec![],
    };
    let root = |(i, origin): (usize, &Origin)| match origin {
        Origin::Side(tag) => new(format!("{id}/side/{tag}")),
        Origin::Cap(end) => new(format!("{id}/{end}")),
        Origin::Kept { .. } => kept(origin).cloned().unwrap_or_else(|| new(format!("{id}/?"))),
        Origin::Blend { chamfer, edge } => {
            let kind = if *chamfer { "chamfer" } else { "fillet" };
            let before = inputs.first();
            let base = before.and_then(|n| n.edge_bases().get(*edge));
            let sides = before.and_then(|n| Some((n, n.shape.edges().get(*edge)?.faces)));
            let sides = sides.map(|(n, (a, b))| [a, b].map(|f| n.roots[f].base().clone()));
            Roots {
                between: sides.into_iter().flatten().collect(),
                ..new(format!("{id}/{kind}/{}", base.map_or("?", String::as_str)))
            }
        }
        // シェルの内側（外側）の壁: 元の面の由来で呼ぶ
        Origin::Wall(from) => {
            let from = from.and_then(|f| inputs.first()?.roots.get(f));
            new(format!("{id}/wall/{}", from.map_or("?", |r| r.base())))
        }
        Origin::Imported => new(format!("{id}/F{}", i + 1)),
        Origin::New => new(format!("{id}/new")),
    };
    let mut roots: Vec<Roots> = made.history.iter().enumerate().map(root).collect();
    for (i, origin) in &made.absorbed {
        for base in kept(origin).into_iter().flat_map(|r| &r.own) {
            if !roots[*i].own.contains(base) {
                roots[*i].own.push(base.clone());
            }
        }
    }
    let before: Vec<&numbered::Names> = inputs.iter().map(|n| &n.numbered).collect();
    let numbered = numbered::name_result(id, made, &before);
    TopoNames::new(made.shape.clone(), roots, numbered)
}

#[cfg(test)]
mod tests;
