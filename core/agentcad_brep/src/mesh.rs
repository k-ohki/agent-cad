//! 三角形のメッシュ。
//!
//! 先にエッジを折れ線にし、両側の面が同じ点を使う。だから、面を 1 枚ずつ別々に分けてもすき間ができない。

use crate::body::{Body, Coedge, Face};
use crate::error::{Error, Result};
use crate::geom::{Curve, Surface};
use crate::math::*;
use crate::section::steps;
use crate::triangulate::triangulate;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<P3>,
    /// 面ごとの三角形（点の番号。外から見て反時計回り）
    pub faces: Vec<Vec<[usize; 3]>>,
    /// エッジごとの折れ線（点の番号）
    pub edges: Vec<Vec<usize>>,
}

/// `chord` は、本当の曲面からの離れの上限。
pub fn mesh(body: &Body, chord: f64) -> Result<Mesh> {
    // 頂点の番号は立体の頂点と同じ。その後ろに、エッジの途中の点が続く
    let mut points = body.vertices().to_vec();
    let edges: Vec<Vec<usize>> = body
        .edges()
        .iter()
        .map(|e| {
            let n = match &e.curve {
                Curve::Line { .. } => 1,
                Curve::Circle { radius, .. } => steps(*radius, e.range.1 - e.range.0, chord),
            };
            let first = points.len();
            points.extend((1..n).map(|i| e.point(i as f64 / n as f64)));
            let [a, b] = e.ends.map(|v| v.index());
            std::iter::once(a)
                .chain(first..points.len())
                .chain(std::iter::once(b))
                .collect()
        })
        .collect();
    let faces = body
        .faces()
        .iter()
        .map(|f| face_triangles(body, f, &points, &edges))
        .collect::<Result<_>>()?;
    Ok(Mesh { points, faces, edges })
}

/// 輪の進む向きの折れ線。
fn path(c: Coedge, edges: &[Vec<usize>]) -> Vec<usize> {
    let mut path = edges[c.edge.index()].clone();
    if !c.forward {
        path.reverse();
    }
    path
}

fn face_triangles(body: &Body, face: &Face, points: &[P3], edges: &[Vec<usize>]) -> Result<Vec<[usize; 3]>> {
    match &face.surface {
        Surface::Plane(frame) => {
            let flat: Vec<P2> = points
                .iter()
                .map(|&p| {
                    let [x, y, _] = frame.local(p);
                    [x, if face.flipped { -y } else { y }]
                })
                .collect();
            // 要素の終点は次の要素の始点なので、1 つずつ除く
            let ring = |l: &Vec<Coedge>| {
                let open = |&c: &Coedge| {
                    let mut path = path(c, edges);
                    path.pop();
                    path
                };
                l.iter().flat_map(open).collect()
            };
            let loops: Vec<Vec<usize>> = face.loops.iter().map(ring).collect();
            triangulate(&flat, &loops).ok_or_else(|| Error::Broken("平面の面を三角形に分けられません".into()))
        }
        // 円筒は、向かい合う 2 本の円弧の間に帯を張る
        Surface::Cylinder { .. } => {
            let is_arc = |c: &&Coedge| matches!(body.edge(c.edge).curve, Curve::Circle { .. });
            let arcs = face.loops.iter().flatten().filter(is_arc);
            let rails: Vec<Vec<usize>> = arcs.map(|&c| path(c, edges)).collect();
            match rails.as_slice() {
                [a, b] if a.len() == b.len() => {
                    let last = a.len() - 1;
                    let quad = |i: usize| {
                        let (p, q, r, s) = (a[i], a[i + 1], b[last - i - 1], b[last - i]);
                        [[p, q, r], [p, r, s]]
                    };
                    Ok((0..last).flat_map(quad).collect())
                }
                _ => Err(Error::Unsupported("帯でない円筒の面のメッシュ")),
            }
        }
    }
}
