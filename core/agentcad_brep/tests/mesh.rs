//! メッシュの細かさの指定。円を n 等分した角柱の体積（理論値）と比べる。

mod common;

use std::f64::consts::TAU;

use agentcad_brep::math::*;
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::op::revolve::revolve;
use agentcad_brep::query::mesh::{mesh, mesh_as_fine};
use common::*;

/// ずれの上限を決めず、1 つの弦が見込む角だけで分ける。
fn by_turn(degrees: f64) -> Fineness {
    Fineness {
        chord: f64::INFINITY,
        turn: degrees.to_radians(),
    }
}

#[test]
fn a_cylinder_is_divided_by_the_angle() {
    let (radius, height) = (3.0, 5.0);
    let (rod, _) = extrude(&tilted(), &[solid(circle([1.0, 2.0], radius, TAU))], 0.0, height).unwrap();
    for (degrees, sides) in [(90.0, 4.0), (60.0, 6.0), (15.0, 24.0), (5.0, 72.0)] {
        // 割り切れる角では、丸めで 1 つ増えないように、わずかに広く渡す
        let made = mesh_as_fine(&rod, by_turn(degrees + 1e-9)).unwrap();
        assert_watertight(&made);
        let expected = sides / 2.0 * (TAU / sides).sin() * radius * radius * height;
        let volume = mesh_volume(&made);
        assert!(
            (volume - expected).abs() < 1e-9 * expected,
            "{degrees}°: {volume} / {expected}"
        );
    }
}

#[test]
fn the_distance_limit_holds_even_when_the_angle_is_wide() {
    let (rod, _) = extrude(&tilted(), &[solid(circle([0.0, 0.0], 100.0, TAU))], 0.0, 5.0).unwrap();
    // 弦の離れ r (1 - cos(θ/2)) が 0.1 以下: θ ≤ 2 acos(1 - 0.001)
    let sides = (TAU / (2.0 * 0.999f64.acos())).ceil();
    let fineness = Fineness {
        chord: 0.1,
        turn: TAU / 4.0,
    };
    let volume = mesh_volume(&mesh_as_fine(&rod, fineness).unwrap());
    let expected = sides / 2.0 * (TAU / sides).sin() * 1e4 * 5.0;
    assert!(
        (volume - expected).abs() < 1e-9 * expected,
        "{volume} / {expected}"
    );
}

/// どの細かさでも、面とエッジの番号は変わらず、すき間ができない（画面は、番号が同じものとして入れ替える）。
#[test]
fn faces_and_edges_keep_their_numbers() {
    let axis = [[0.0, 0.0], [0.0, 1.0]];
    let ring = revolve(&tilted(), &[solid(circle([5.0, 0.0], 2.0, TAU))], axis, 4.0)
        .unwrap()
        .0;
    let usual = mesh(&ring, 0.01).unwrap();
    let mut counts = Vec::new();
    for (chord, degrees) in [(0.12, 90.0), (0.03, 60.0), (0.003, 5.0)] {
        let turn = f64::to_radians(degrees);
        let made = mesh_as_fine(&ring, Fineness { chord, turn }).unwrap();
        assert_watertight(&made);
        assert_eq!(
            (made.faces.len(), made.edges.len()),
            (usual.faces.len(), usual.edges.len())
        );
        for (a, b) in made.edges.iter().zip(&usual.edges) {
            let ends = |m: &agentcad_brep::query::mesh::Mesh, e: &[usize]| {
                [m.points[e[0]], m.points[e[e.len() - 1]]]
            };
            assert_eq!(ends(&made, a), ends(&usual, b));
        }
        counts.push(made.faces.iter().map(Vec::len).sum::<usize>());
    }
    assert!(counts.windows(2).all(|w| w[0] < w[1]), "{counts:?}");
}
