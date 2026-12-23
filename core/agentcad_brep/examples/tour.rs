//! カーネルの中をひと回りする。`cargo run -p agentcad-brep --example tour`
//!
//! 穴のあいた板を押し出し、できた位相・体積・メッシュを書き出す。最後に、板の右半分を上から 1 mm 削る（5 章）。読み物は `docs/kernel-book/`。

use agentcad_brep::geom::section::{Region, Segment};
use agentcad_brep::math::Frame;
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::query::{mass, mesh};
use std::f64::consts::TAU;

fn main() -> agentcad_brep::error::Result<()> {
    let rectangle = |[x0, y0]: [f64; 2], [x1, y1]: [f64; 2]| -> Vec<Segment> {
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let side = |i: usize| Segment::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        };
        (0..4).map(side).collect()
    };
    let hole = Segment::Arc {
        center: [5.0, 3.0],
        radius: 2.0,
        start: 0.0,
        sweep: -TAU,
    };
    let plate = Region {
        outer: rectangle([0.0, 0.0], [10.0, 6.0]),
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

    let cutter = Region {
        outer: rectangle([5.0, -1.0], [11.0, 7.0]),
        holes: vec![],
    };
    let (cutter, _) = extrude(&plane, &[cutter], 1.0, 3.0)?;
    let (stepped, sources) = boolean(Operation::Cut, &[&body, &cutter])?;
    println!("\n{stepped}");
    for (i, from) in sources.iter().enumerate() {
        println!("face {i} <- {from:?}");
    }
    println!("\nvolume = {}", mass::volume(&stepped));
    Ok(())
}
