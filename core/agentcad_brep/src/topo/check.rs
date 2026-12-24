//! 立体の検査。[`super::Draft::finish`] が、できた形すべてにかける。
//!
//! 演算の途中の間違いは、ずっと後の別の演算で変な形になって現れる。作った所で落とせば、原因の場所で分かる。

use super::{Body, Coedge, Draft};
use crate::math::*;
use crate::query::locate::{Place, Scene};
use crate::query::mass;

/// 番号がどれも範囲の中にあるか。
pub fn references(draft: &Draft) -> Result<(), String> {
    for (i, e) in draft.edges.iter().enumerate() {
        if e.ends.iter().any(|v| v.index() >= draft.vertices.len()) {
            return Err(format!("エッジ {i} の頂点がありません"));
        }
    }
    for (i, face) in draft.faces.iter().enumerate() {
        let missing = |c: &Coedge| c.edge.index() >= draft.edges.len();
        if face.loops.iter().flatten().any(missing) {
            return Err(format!("面 {i} のエッジがありません"));
        }
    }
    Ok(())
}

/// 見つけた問題（無ければ空）。
pub fn problems(body: &Body) -> Vec<String> {
    let mut out = Vec::new();
    ends_meet_vertices(body, &mut out);
    edges_are_used_twice(body, &mut out);
    loops_are_closed(body, &mut out);
    edges_lie_on_faces(body, &mut out);
    if out.is_empty() {
        encloses_material(body, &mut out); // 面のつながりが正しいときだけ意味がある
    }
    out
}

/// エッジの端が頂点の位置にあり、間に長さがある。
fn ends_meet_vertices(body: &Body, out: &mut Vec<String>) {
    for (i, e) in body.edges().iter().enumerate() {
        let off = |k: usize| distance(e.point(k as f64), body.vertex(e.ends[k]));
        if off(0).max(off(1)) > JOINT {
            out.push(format!("エッジ {i} の端が頂点から離れています"));
        }
        if distance(e.point(0.0), e.point(0.5)) < TOLERANCE / 2.0 {
            out.push(format!("エッジ {i} に長さがありません"));
        }
    }
}

/// どのエッジも、正の向きに 1 回、逆の向きに 1 回使われる（すき間も、3 枚の面の合わせ目も無い）。
fn edges_are_used_twice(body: &Body, out: &mut Vec<String>) {
    let mut uses = vec![[0; 2]; body.edges().len()];
    for c in body.faces().iter().flat_map(|f| f.loops.iter().flatten()) {
        uses[c.edge.index()][usize::from(!c.forward)] += 1;
    }
    for (i, [forward, back]) in uses.into_iter().enumerate() {
        if (forward, back) != (1, 1) {
            out.push(format!(
                "エッジ {i} の使われ方が 正 {forward} 回・逆 {back} 回です"
            ));
        }
    }
}

/// 輪の要素の終点が、次の要素の始点になっている。
fn loops_are_closed(body: &Body, out: &mut Vec<String>) {
    for (i, face) in body.faces().iter().enumerate() {
        let closed = |l: &Vec<Coedge>| {
            let next = |k: usize| l[(k + 1) % l.len()];
            !l.is_empty() && (0..l.len()).all(|k| body.ends(l[k])[1] == body.ends(next(k))[0])
        };
        // 輪が無くてよいのは、曲面だけで閉じているとき
        let is_whole = face.surface.lap().is_some() || face.surface.poles().iter().all(Option::is_some);
        if (face.loops.is_empty() && !is_whole) || !face.loops.iter().all(closed) {
            out.push(format!("面 {i} の輪が閉じていません"));
        }
    }
}

/// エッジが、使われている面の曲面の上にある。
///
/// ブーリアンの盤は `JOINT` まで離れた 2 本の線を 1 本にまとめるので、残った線は、消えた線の面から同じだけ離れてよい。
fn edges_lie_on_faces(body: &Body, out: &mut Vec<String>) {
    for (i, face) in body.faces().iter().enumerate() {
        for c in face.loops.iter().flatten() {
            let e = body.edge(c.edge);
            let off = |k: i32| face.surface.height(e.point(f64::from(k) / 8.0)).abs();
            if (0..=8).any(|k| off(k) > JOINT) {
                out.push(format!("エッジ {} が面 {i} から離れています", c.edge.0));
            }
        }
    }
}

/// 面が外を向いている。
fn encloses_material(body: &Body, out: &mut Vec<String>) {
    if let Err(problem) = nesting(body) {
        out.push(problem);
    }
}

/// 固まりごとの殻の番号。先頭が外の殻（体積が正）、残りはその中の空洞の殻（体積が負）。
pub fn nesting(body: &Body) -> Result<Vec<Vec<usize>>, String> {
    let volumes: Vec<f64> = body
        .shells()
        .iter()
        .map(|s| mass::shell_volume(body, s, false))
        .collect();
    let mut lumps: Vec<Vec<usize>> = Vec::new();
    for (i, &volume) in volumes.iter().enumerate() {
        if volume.is_nan() || volume == 0.0 {
            return Err(format!("殻 {i} の体積が {volume} です"));
        }
        if volume > 0.0 {
            lumps.push(vec![i]);
        }
    }
    for i in (0..volumes.len()).filter(|&i| volumes[i] < 0.0) {
        // 空洞が外の殻に触れていることもあるので、触れていない点で調べる
        let edges = body.shells()[i]
            .iter()
            .flat_map(|f| body.faces()[f.index()].loops.iter().flatten());
        let points: Vec<P3> = std::iter::once(body.point_on(body.shells()[i][0]))
            .chain(edges.flat_map(|&c| [0.37, 0.71].map(|s| body.run(c).point(s))))
            .collect();
        // 囲んでいる殻のうち、いちばん小さいもの
        let holds = |lump: &&mut Vec<usize>| {
            let scene = Scene::of(body, &body.shells()[lump[0]]);
            let places = points.iter().map(|&p| scene.locate(p));
            matches!(
                places.into_iter().find(|p| !matches!(p, Ok(Place::On))),
                Some(Ok(Place::In))
            )
        };
        let around = lumps
            .iter_mut()
            .filter(holds)
            .min_by(|a, b| volumes[a[0]].total_cmp(&volumes[b[0]]));
        match around {
            Some(lump) => lump.push(i),
            None => return Err(format!("殻 {i} が裏返っています")),
        }
    }
    Ok(lumps)
}

#[cfg(test)]
mod tests {
    use super::super::{EdgeId, VertexId};
    use super::*;
    use crate::error::Error;
    use crate::geom::section::{Region, Segment};
    use crate::op::extrude::extrude;

    /// 一辺 1 の立方体の部品。
    fn cube() -> Draft {
        let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let side = |i: usize| Segment::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        };
        let square = Region {
            outer: (0..4).map(side).collect(),
            holes: vec![],
        };
        let plane = Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let (body, _) = extrude(&plane, &[square], 0.0, 1.0).unwrap();
        Draft {
            vertices: body.vertices().to_vec(),
            edges: body.edges().to_vec(),
            faces: body.faces().to_vec(),
        }
    }

    /// わざと壊した立方体が、狙った検査に掛かる（検査が働いていることの検査）。
    #[test]
    fn every_kind_of_damage_is_found() {
        assert!(cube().finish().is_ok());
        type Damage = (&'static str, fn(&mut Draft));
        let damages: [Damage; 8] = [
            ("頂点がありません", |d| d.edges[0].ends[1] = VertexId(99)),
            ("のエッジがありません", |d| {
                d.faces[0].loops[0][0].edge = EdgeId(99)
            }),
            ("頂点から離れています", |d| d.vertices[0][0] += 0.1),
            ("長さがありません", |d| {
                d.edges[0].range.1 = d.edges[0].range.0
            }),
            ("使われ方が", |d| drop(d.faces.pop())),
            ("閉じていません", |d| d.faces[0].loops[0].swap(0, 1)),
            ("から離れています", |d| {
                d.faces[0].surface = d.faces[1].surface.clone();
            }),
            ("裏返っています", |d| {
                for l in d.faces.iter_mut().flat_map(|f| &mut f.loops) {
                    l.reverse();
                    l.iter_mut().for_each(|c| c.forward = !c.forward);
                }
            }),
        ];
        for (message, damage) in damages {
            let mut draft = cube();
            damage(&mut draft);
            let Err(Error::Broken(found)) = draft.finish() else {
                panic!("「{message}」が見つかりません");
            };
            assert!(found.contains(message), "{message}: {found}");
        }
    }
}
