//! 同じ曲面で隣り合う面をまとめる。
//!
//! solidcore は円柱の側面を半分ずつ 2 枚に分け、積み重ねた押し出しの側面も別々の面のまま残す。
//! スケッチの 1 要素が 1 枚の面に見えるよう（名前・選択・合致の単位）、面を共有する稜線をたどってまとめる。

use std::cell::OnceCell;

use cad_values::brep::{Brep, Loop};
use solidcore::geom::datum::{surface::analytic_of, Analytic as Datum};
use solidcore::geom::extent3d::Extent3d;
use solidcore::kernel::Kernel;
use solidcore::query::same_surface::{same_revolution, same_surface, Analytic};
use solidcore::surface::face_surface::recognise_revolved;

/// B-rep の記録の面 → まとめた面。
pub struct FaceGroups {
    /// 記録の面ごとの、まとめた面の番号（最初に現れた順）。
    pub of_record: Vec<u32>,
    pub count: usize,
}

impl FaceGroups {
    /// `bounds` は立体の外接箱、`tol` は同じ曲面とみなす距離。
    pub fn new(record: &Brep, (lo, hi): ([f64; 3], [f64; 3]), tol: f64) -> FaceGroups {
        let region = Extent3d::from_bounds(lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]);
        let kernel = Kernel::default();
        let forms: Vec<OnceCell<Form>> = vec![OnceCell::new(); record.faces.len()];
        let form = |i: usize| forms[i].get_or_init(|| Form::of(&kernel, record, i));
        let mut sets = DisjointSets::new(record.faces.len());
        for [a, b] in neighbours(record) {
            if sets.root(a) != sets.root(b) && form(a).same_surface(form(b), tol, &region) {
                sets.join(a, b);
            }
        }
        sets.into_groups()
    }

    /// まとめた面 `group` に入る記録の面。
    pub fn members(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.of_record.len()).filter(move |&i| self.of_record[i] as usize == group)
    }

    /// 記録の面ごとの値 `of(i)` を、まとめた面ごとに集める（昇順・重複なし）。
    pub fn collect<I: IntoIterator<Item = u32>>(&self, of: impl Fn(usize) -> I) -> Vec<Vec<u32>> {
        let mut out = vec![Vec::new(); self.count];
        for (i, &g) in self.of_record.iter().enumerate() {
            out[g as usize].extend(of(i));
        }
        for values in &mut out {
            values.sort_unstable();
            values.dedup();
        }
        out
    }
}

/// 稜線をはさんで隣り合う面の組（ちょうど 2 面の稜線だけ）。
fn neighbours(record: &Brep) -> Vec<[usize; 2]> {
    let mut faces_of_edge = vec![Vec::new(); record.edges.len()];
    for (i, face) in record.faces.iter().enumerate() {
        for lp in &face.loops {
            if let Loop::Edges { edges } = lp {
                for e in edges {
                    faces_of_edge[e.edge as usize].push(i);
                }
            }
        }
    }
    faces_of_edge
        .iter()
        .filter_map(|faces| match faces[..] {
            [a, b] if a != b => Some([a, b]),
            _ => None,
        })
        .collect()
}

/// 面の曲面を、比べられる形にしたもの。
#[derive(Clone)]
enum Form {
    /// 平面・円柱・円錐・球・トーラス（B スプラインで書かれたものも、そうだと証明できればここに入る）。
    Analytic(Analytic),
    /// ほかの曲面（一般の回転面・自由曲面）。
    Free(solidcore::eval::Surface),
    /// solidcore の評価用の形にできない曲面。どの面ともまとめない。
    Unknown,
}

impl Form {
    fn of(kernel: &Kernel, record: &Brep, face: usize) -> Form {
        let face = &record.faces[face];
        let Ok(surface) = solidcore_convert::surface(&face.surface) else {
            return Form::Unknown;
        };
        let recognised = match recognise_revolved(kernel, &surface, face.domain) {
            Ok(Some((found, _))) => analytic_of(&found),
            _ => analytic_of(&surface),
        };
        match recognised {
            Ok(a) => Form::Analytic(analytic(a)),
            Err(_) => Form::Free(surface),
        }
    }

    fn same_surface(&self, other: &Form, tol: f64, region: &Extent3d) -> bool {
        match (self, other) {
            (Form::Analytic(a), Form::Analytic(b)) => same_surface(a, b, tol, region).unwrap_or(false),
            // 曲面の向き（材料の側）は問わない: 隣り合う面なので、曲面が同じなら折り返しではない
            (Form::Free(a), Form::Free(b)) => {
                a == b
                    || [true, false]
                        .into_iter()
                        .any(|out| same_revolution(a, true, b, out, tol).unwrap_or(false))
            }
            _ => false,
        }
    }
}

/// 円筒の面なら、軸の上の点・軸の向き・半径。
pub fn cylinder(record: &Brep, face: usize) -> Option<([f64; 3], [f64; 3], f64)> {
    match Form::of(&Kernel::default(), record, face) {
        Form::Analytic(Analytic::Cylinder { origin, axis, radius }) => {
            Some(([origin.x, origin.y, origin.z], [axis.x, axis.y, axis.z], radius))
        }
        _ => None,
    }
}

fn analytic(a: Datum) -> Analytic {
    match a {
        Datum::Plane { point, normal } => Analytic::Plane { point, normal },
        Datum::Cylinder { origin, axis, radius } => Analytic::Cylinder { origin, axis, radius },
        Datum::Cone {
            apex,
            axis,
            half_angle,
        } => Analytic::Cone {
            apex,
            axis,
            half_angle,
        },
        Datum::Sphere { centre, radius } => Analytic::Sphere { centre, radius },
        Datum::Torus {
            centre,
            axis,
            major,
            minor,
        } => Analytic::Torus {
            centre,
            axis,
            major,
            minor,
        },
    }
}

/// 素集合（union-find）。
pub struct DisjointSets(Vec<usize>);

impl DisjointSets {
    pub fn new(n: usize) -> Self {
        DisjointSets((0..n).collect())
    }

    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    /// 代表は番号の小さいほう。
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }

    fn into_groups(mut self) -> FaceGroups {
        let mut number = vec![None; self.0.len()];
        let mut count = 0;
        let of_record = (0..self.0.len())
            .map(|i| {
                *number[self.root(i)].get_or_insert_with(|| {
                    count += 1;
                    count - 1
                })
            })
            .collect();
        FaceGroups {
            of_record,
            count: count as usize,
        }
    }
}
