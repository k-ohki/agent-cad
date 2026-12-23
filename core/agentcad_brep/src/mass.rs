//! 体積。メッシュにせず、面の縁だけから正確に求める。
//!
//! 発散定理: 体積 = ⅓ Σ ∬ p·n dA（p は面の上の点、n は外向きの法線）。面ごとの二重積分は、グリーンの定理で縁の
//! 積分になる。輪は「外から見て内側が左」なので、裏返しの面（穴の壁）でも符号の場合分けが要らない。

use crate::body::{Body, Coedge, Face, FaceId};
use crate::geom::{Curve, Surface};
use crate::math::*;

pub fn volume(body: &Body) -> f64 {
    body.shells().iter().map(|s| shell_volume(body, s)).sum()
}

pub fn shell_volume(body: &Body, shell: &[FaceId]) -> f64 {
    let Some(first) = shell.first() else { return 0.0 };
    let start = body.faces()[first.index()].loops[0][0];
    // 原点から遠い形で桁落ちしないよう、殻の上の点から測る
    let from = body.vertex(body.ends(start)[0]);
    let part = |f: &FaceId| flux(body, &body.faces()[f.index()], from);
    shell.iter().map(part).sum::<f64>() / 3.0
}

/// ∬ (p − from)·n dA
fn flux(body: &Body, face: &Face, from: P3) -> f64 {
    let around = face.loops.iter().flatten();
    match &face.surface {
        // 平面では (p − from)·n が一定なので、面積を掛けるだけ
        Surface::Plane(frame) => {
            let height = dot(sub(frame.origin, from), frame.z);
            height * around.map(|&c| swept_area(body, c, frame)).sum::<f64>()
        }
        // 円筒を (角度 u, 高さ v) に広げると (p − from)·n は u だけの関数 g(u)。∬ g du dv = −∮ v·g du
        Surface::Cylinder { frame, radius } => {
            let [x, y, _] = scale(frame.local(from), -1.0);
            let along_edge = |&c: &Coedge| {
                let edge = body.edge(c.edge);
                let Curve::Circle { frame: on, .. } = &edge.curve else {
                    return 0.0; // 軸に平行な線では u が変わらない
                };
                let turn = turn(edge.range, c.forward) * dot(on.z, frame.z).signum();
                let [px, py, v] = frame.local(body.vertex(body.ends(c)[0]));
                let (u0, u1) = (py.atan2(px), py.atan2(px) + turn);
                let g = radius * turn + x * (u1.sin() - u0.sin()) - y * (u1.cos() - u0.cos());
                -v * radius * g
            };
            around.map(along_edge).sum()
        }
    }
}

fn turn(range: (f64, f64), forward: bool) -> f64 {
    let turn = range.1 - range.0;
    if forward {
        turn
    } else {
        -turn
    }
}

/// frame の平面で、原点と縁の間に挟まれた面積（反時計回りなら正）。輪の 1 周で足すと面積になる。
fn swept_area(body: &Body, c: Coedge, frame: &crate::math::Frame) -> f64 {
    let flat = |p: P3| {
        let [x, y, _] = frame.local(p);
        [x, y]
    };
    let [a, b] = body.ends(c).map(|v| flat(body.vertex(v)));
    let edge = body.edge(c.edge);
    match &edge.curve {
        Curve::Line { .. } => cross2(a, b) / 2.0,
        Curve::Circle { frame: on, radius } => {
            let turn = turn(edge.range, c.forward) * dot(on.z, frame.z).signum();
            (cross2(flat(on.origin), sub2(b, a)) + radius * radius * turn) / 2.0
        }
    }
}
