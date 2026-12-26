//! プーリーに掛けたテープ（D168）のつなぎ。経路と形の計算は、本体を知らない別のクレート `agentcad_tape` にある。
//!
//! テープはアセンブリの部品 1 つで、通り道（[`Tape`]）は部品が持ち、形は取り込んだメッシュと同じパート（`ImportFeature`）に入れる。
//! だから表示・色・保存・書き出し・図面は、普通の部品と同じに働く。プーリーが動いたら [`Workspace::follow_tapes`] が形を作り直す。

use std::collections::HashMap;
use std::sync::Arc;

use agentcad_tape::run::{range, run, Run};
use agentcad_tape::{thread_choosing, Mesh, Pulley};
use serde::{Deserialize, Serialize};

use crate::assembly::Geometry;
use crate::display::DisplayMesh;
use crate::error::{fail, Error, Result};
use crate::geom::{along, dot, norm, sub, P3};
use crate::kernel::meshbody::Triangles;
use crate::kernel::Kernel;
use crate::naming::name_result;
use crate::part::context::Body;
use crate::part::feature::{Feature, Kind};
use crate::part::features::ImportFeature;
use crate::quat;
use crate::workspace::Workspace;

/// テープの通り道。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tape {
    pub width: f64,
    pub thickness: f64,
    /// 通る順。最初と最後はリール。
    pub stops: Vec<Stop>,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// 掛ける円筒の面。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub comp: String,
    pub face: String,
    /// 回る向き（面の軸のまわりに 1 / -1）。`None` なら、作るときに決める。
    #[serde(default)]
    pub side: Option<i8>,
    /// 余分に巻く回数。
    #[serde(default, skip_serializing_if = "is_default")]
    pub turns: u32,
    /// 手前で裏返す。
    #[serde(default, skip_serializing_if = "is_default")]
    pub flip: bool,
    /// リールに巻いてある長さ（mm）。
    #[serde(default, skip_serializing_if = "is_default")]
    pub wound: f64,
}

/// パートと部品の名前。
pub const NAME: &str = "テープ";
/// 余分に巻く回数の上限（多いと、形が重くなるだけ）。
const MOST_TURNS: u32 = 100;
/// 保存した形と比べるときに、同じとみなす頂点の差（mm。計算の丸めは、PC の種類で違う）。
const SAME: f64 = 1e-3;

/// 計算の結果。
pub type Threaded = agentcad_tape::Tape;

/// 送っている途中のテープ（D169）。`comps`・`pulleys`・`run.turns` は、通る順。
pub struct Running {
    pub range: [f64; 2],
    pub comps: Vec<String>,
    pub pulleys: Vec<Pulley>,
    pub run: Run,
    pub mesh: DisplayMesh,
}

fn triangles(mesh: &Mesh) -> Triangles {
    Triangles {
        pos: mesh.positions.clone(),
        tri: mesh.triangles.clone(),
    }
}

/// テープの形のフィーチャー。
fn shape_feature(mesh: &Triangles) -> Result<ImportFeature> {
    let made = ImportFeature::of_mesh(NAME, mesh)?;
    Ok(ImportFeature { smooth: true, ..made })
}

fn is_same(a: &Triangles, b: &Triangles) -> bool {
    let near = |(p, q): (&P3, &P3)| norm(sub(*p, *q)) <= SAME;
    a.tri == b.tri && a.pos.len() == b.pos.len() && a.pos.iter().zip(&b.pos).all(near)
}

impl Workspace {
    /// 通り道の円筒を、今の姿勢で読む。
    fn pulley(&mut self, doc: &str, stop: &Stop) -> Result<Pulley> {
        let a = self.assembly(doc)?;
        let c = a.component(&stop.comp)?.clone();
        if c.tape.is_some() {
            fail!("テープには、テープを掛けられません");
        }
        let world = a.world(&(stop.comp.clone(), stop.face.clone()))?;
        let Geometry::Axis {
            origin,
            direction,
            radius: Some(radius),
        } = world
        else {
            fail!(
                "{} の {} は円筒の面ではありません（プーリーの、テープが触れる面を選んでください）",
                stop.comp,
                stop.face
            );
        };
        let Some(mesh) = self.mesh(&c.source) else {
            fail!("{} に形状がありません", stop.comp);
        };
        // 面の幅。名前が変わって見つからなければ、同じ円筒の上にある面で測る
        let named = mesh.face_names.iter().position(|n| *n == stop.face);
        let heights = |on: &dyn Fn(usize, &[P3; 3]) -> bool| {
            let placed = mesh.triangles().map(|t| t.map(|p| c.place(p))).enumerate();
            let points = placed.filter(|(i, t)| on(*i, t)).flat_map(|(_, t)| t);
            points.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], p| {
                let z = dot(sub(p, origin), direction);
                [low.min(z), high.max(z)]
            })
        };
        let distance = |p: P3| {
            let d = sub(p, origin);
            norm(along(d, direction, -dot(d, direction)))
        };
        let [low, high] = match named {
            Some(face) => heights(&|i, _| mesh.face_of_triangle[i] as usize == face),
            None => heights(&|_, t| t.iter().all(|&p| (distance(p) - radius).abs() < 1e-3 * radius)),
        };
        if low >= high {
            fail!("{} の {} の幅が分かりません", stop.comp, stop.face);
        }
        Ok(Pulley {
            center: along(origin, direction, (low + high) / 2.0),
            axis: direction,
            radius,
            width: high - low,
        })
    }

    fn stops_of(&mut self, doc: &str, tape: &Tape) -> Result<Vec<agentcad_tape::Stop>> {
        let mut stops = Vec::new();
        for s in &tape.stops {
            if s.turns > MOST_TURNS {
                fail!("余分に巻く回数は {MOST_TURNS} までです");
            }
            stops.push(agentcad_tape::Stop {
                pulley: self.pulley(doc, s)?,
                side: s.side.map_or(1.0, |v| if v < 0 { -1.0 } else { 1.0 }),
                turns: s.turns,
                flip: s.flip,
                wound: s.wound,
            });
        }
        Ok(stops)
    }

    /// 部品 `id` のテープを `by`（mm）だけ送った様子（D169）。何も変えない。
    pub fn run_tape(&mut self, doc: &str, id: &str, by: f64) -> Result<Running> {
        let Some(tape) = self.assembly(doc)?.component(id)?.tape.clone() else {
            fail!("{id} はテープではありません");
        };
        let stops = self.stops_of(doc, &tape)?;
        let run = run(&stops, tape.width, tape.thickness, by).map_err(Error)?;
        let made = Kernel::imported_mesh(&triangles(&run.tape.mesh), true)?;
        let names = Arc::new(name_result("Import1", &made, &[]));
        let shape = made.shape;
        let mut mesh = DisplayMesh::of_body(&Body { shape, names });
        // 目印は、最初のエッジの線に加える（画面では、エッジと同じ線で描かれる）
        mesh.edge_of_segment.extend(run.marks.iter().map(|_| 0));
        mesh.edges.extend(&run.marks);
        Ok(Running {
            range: range(&stops),
            comps: tape.stops.into_iter().map(|s| s.comp).collect(),
            pulleys: stops.into_iter().map(|s| s.pulley).collect(),
            run,
            mesh,
        })
    }

    /// テープを掛ける計算。決まっていない回る向きも決めて、`tape` に書く。
    pub fn thread_tape(&mut self, doc: &str, tape: &mut Tape) -> Result<Threaded> {
        let mut stops = self.stops_of(doc, tape)?;
        let free: Vec<bool> = tape.stops.iter().map(|s| s.side.is_none()).collect();
        let made = thread_choosing(&mut stops, &free, tape.width, tape.thickness).map_err(Error)?;
        for (s, found) in tape.stops.iter_mut().zip(&stops) {
            s.side = Some(if found.side < 0.0 { -1 } else { 1 });
        }
        Ok(made)
    }

    /// テープの形のパート（未保存）を作る。
    pub fn new_tape_part(&mut self, made: &Threaded) -> Result<String> {
        let doc = self.new_part(NAME);
        let part = self.part_mut(&doc)?;
        part.add(Feature::new(shape_feature(&triangles(&made.mesh))?));
        part.definition.appearance.part = Some("#c5c9ce".into());
        part.regenerate();
        Ok(doc)
    }

    /// アセンブリの中のテープを、プーリーの今の位置に合わせる。返り値は、部品の ID → 計算の結果。
    /// 掛からなくなったテープは、前の形のまま理由を返す（画面がエラーを出す）。形が同じなら何も変えない。
    pub fn follow_tapes(&mut self, doc: &str) -> HashMap<String, Result<Threaded>> {
        let Ok(a) = self.assembly(doc) else {
            return HashMap::new();
        };
        let mut tapes = Vec::new();
        for c in a.definition.components.values_mut() {
            if let Some(tape) = &c.tape {
                tapes.push((c.id.clone(), c.source.clone(), tape.clone()));
                // 形はワールドの座標で作るので、部品は原点に固定しておく
                (c.position, c.rotation, c.fixed) = ([0.0; 3], quat::IDENTITY, true);
            }
        }
        let follow = |(id, source, mut tape): (String, String, Tape)| {
            let made = self.thread_tape(doc, &mut tape);
            let made = made.and_then(|made| self.reshape_tape(&source, &made).map(|()| made));
            (id, made)
        };
        tapes.into_iter().map(follow).collect()
    }

    fn reshape_tape(&mut self, source: &str, made: &Threaded) -> Result<()> {
        let part = self.part_mut(source)?;
        let Some(id) = part.features().first().map(|f| f.id.clone()) else {
            fail!("テープのパートに形がありません");
        };
        let Kind::Import(old) = &part.get(&id)?.kind else {
            fail!("テープのパートの最初のフィーチャーが、テープの形ではありません");
        };
        let shape = triangles(&made.mesh);
        if Triangles::decode(&old.mesh).is_ok_and(|old| is_same(&old, &shape)) {
            return Ok(());
        }
        part.edit(&id)?.kind = Kind::Import(shape_feature(&shape)?);
        part.regenerate();
        Ok(())
    }
}
