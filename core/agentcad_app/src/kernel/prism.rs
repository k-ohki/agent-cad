//! 押し出しだけの簡易カーネル（開発・UI の確認用）。solidcore が無い環境でも、画面に形を出せるようにする。
//!
//! - 押し出し: 凸でも凹でもよい多角形（円・円弧は折れ線で近似）。穴は未対応
//! - 和: 面を並べるだけ（重なりは処理しない）
//! - ほかの演算: 未対応（そのフィーチャーがエラー表示になる）

use super::facemesh::FaceMesh;
use super::profile::{outline, polygon, Profile, Region};
use super::Origin;
use crate::curves2::P2;
use crate::error::{fail, Result};
use crate::geom::along;

/// 反時計回りの単純な多角形を三角形に分ける（耳刈り）。
fn ear_clip(poly: &[P2]) -> Vec<[usize; 3]> {
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut rest: Vec<usize> = (0..poly.len()).collect();
    let mut out = Vec::new();
    while rest.len() > 3 {
        let n = rest.len();
        let corner = |k: usize| [rest[(k + n - 1) % n], rest[k], rest[(k + 1) % n]];
        let is_ear = |t: [usize; 3]| {
            let [a, b, c] = t.map(|i| poly[i]);
            let holds = |p: P2| cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0;
            cross(a, b, c) > 1e-15 && !rest.iter().any(|j| !t.contains(j) && holds(poly[*j]))
        };
        let Some(k) = (0..n).find(|&k| is_ear(corner(k))) else {
            return out; // 自己交差などで耳が無い: 残りはあきらめる
        };
        out.push(corner(k));
        rest.remove(k);
    }
    if let [a, b, c] = rest[..] {
        out.push([a, b, c]);
    }
    out
}

/// 押し出した形の面と、面ごとの由来。
pub fn extrude(profile: &Profile, regions: &[Region], distance: f64) -> Result<(Vec<FaceMesh>, Vec<Origin>)> {
    let (mut faces, mut origins) = (Vec::new(), Vec::new());
    for region in regions {
        if !region.holes.is_empty() {
            fail!("簡易カーネルは穴のある押し出しに対応していません");
        }
        let around = outline(region.outer, true);
        let per_turn = if around.len() == 1 { 64 } else { 32 };
        let (poly, owner) = polygon(around.iter().map(|(_, c)| c.clone()), per_turn);
        let n = poly.len();
        let base = poly.iter().map(|&p| profile.plane.to_world(p));
        let mut pos: Vec<_> = base.collect();
        pos.extend_from_within(..);
        for p in &mut pos[n..] {
            *p = along(*p, profile.plane.normal, distance);
        }
        let cap = ear_clip(&poly);
        let mut parts = vec![
            cap.iter().map(|&[a, b, c]| [c, b, a]).collect::<Vec<_>>(),
            cap.iter().map(|t| t.map(|i| i + n)).collect(),
        ];
        // 円弧を近似した複数の辺も、スケッチの要素ごとに 1 面にまとめる
        for k in 0..around.len() {
            let sides = (0..n).filter(|&i| owner[i] == k).map(|i| (i, (i + 1) % n));
            parts.push(
                sides
                    .flat_map(|(i, j)| [[i, j, n + j], [i, n + j, n + i]])
                    .collect(),
            );
        }
        for mut tri in parts {
            if distance < 0.0 {
                tri.iter_mut().for_each(|t| t.reverse());
            }
            faces.push(FaceMesh {
                pos: pos.clone(),
                tri,
            });
        }
        origins.extend([Origin::Cap("start"), Origin::Cap("end")]);
        origins.extend(around.iter().map(|(s, _)| Origin::Side(s.tag.clone())));
    }
    Ok((faces, origins))
}
