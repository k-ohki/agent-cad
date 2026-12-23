//! カーネルの中をひと回りする。`cargo run -p agentcad-brep --example tour`
//!
//! 穴のあいた板を押し出し、できた位相・体積・メッシュを書き出す。読み物は `docs/kernel-book/`。

use agentcad_brep::geom::section::{Region, Segment};
use agentcad_brep::math::Frame;
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::query::{mass, mesh};
use std::f64::consts::TAU;

fn main() -> agentcad_brep::error::Result<()> {
    let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [0.0, 6.0]];
    let side = |i: usize| Segment::Line {
        start: corners[i],
        end: corners[(i + 1) % 4],
    };
    let hole = Segment::Arc {
        center: [5.0, 3.0],
        radius: 2.0,
        start: 0.0,
        sweep: -TAU,
    };
    let plate = Region {
        outer: (0..4).map(side).collect(),
        holes: vec![vec![hole]],
    };
    let plane = Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let (body, origins) = extrude(&plane, &[plate], 0.0, 2.0)?;

    println!("{body}");
    for (i, origin) in origins.iter().enumerate() {
        println!("face {i} <- {origin:?}");
    }
    println!("\nvolume = {}", mass::volume(&body));
    for chord in [0.5, 0.05, 0.005] {
        let mesh = mesh::mesh(&body, chord)?;
        let triangles: usize = mesh.faces.iter().map(Vec::len).sum();
        println!(
            "chord {chord}: {} points, {triangles} triangles",
            mesh.points.len()
        );
    }
    Ok(())
}
