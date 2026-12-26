//! 触れ合う立体を、合わせずに 1 つに集めた形（フレームの材など）。どの答えも、寸法から計算した体積と比べる。

mod common;

use std::f64::consts::PI;

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::Region;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation, Sources};
use agentcad_brep::op::extrude::extrude;
use agentcad_brep::query::mass::volume;
use agentcad_brep::step;
use agentcad_brep::topo::{Body, EdgeId};
use common::*;

fn block(at: P3, size: P3) -> Body {
    let plane = Frame::new(at, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let outer = rect([0.0; 2], [size[0], size[1]]);
    extrude(&plane, &[Region { outer, holes: vec![] }], 0.0, size[2])
        .unwrap()
        .0
}

/// 柱（10 × 10 × 50）と、その横に突き当てた梁（40 × 10 × 10）。柱と梁の側面はそろっている。
fn joint() -> Body {
    Body::gathered(&[
        block([0.0; 3], [10.0, 10.0, 50.0]),
        block([10.0, 0.0, 20.0], [40.0, 10.0, 10.0]),
    ])
}

const POST: f64 = 5000.0;
const BEAM: f64 = 4000.0;

fn run(operation: Operation, tool: &Body) -> Result<(Vec<f64>, Sources), Error> {
    let (body, sources) = boolean(operation, &[&joint(), tool])?;
    assert_eq!(sources.len(), body.faces().len());
    let mut volumes: Vec<f64> = body.lumps()?.iter().map(|(b, _)| volume(b)).collect();
    volumes.sort_by(f64::total_cmp);
    Ok((volumes, sources))
}

fn close(found: &[f64], want: &[f64]) {
    assert_eq!(found.len(), want.len(), "{found:?} {want:?}");
    assert!(
        found.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9 * b),
        "{found:?} {want:?}"
    );
}

#[test]
fn touching_bodies_stay_apart() {
    let body = joint();
    assert_eq!(body.lumps().unwrap().len(), 2);
    assert!((volume(&body) - POST - BEAM).abs() < 1e-9);
}

/// 触れた所をまたぐ穴は、両方の固まりに開く。
#[test]
fn a_cut_across_the_contact_cuts_both() {
    let through = block([5.0, 3.0, 22.0], [10.0, 4.0, 5.0]);
    let (volumes, sources) = run(Operation::Cut, &through).unwrap();
    close(&volumes, &[BEAM - 100.0, POST - 100.0]);
    // 穴の壁は、道具の面（通し番号は、柱と梁の 12 枚のあと）から生まれる
    assert!(sources.iter().filter(|s| s[0] >= 12).count() >= 8);
    close(&run(Operation::Common, &through).unwrap().0, &[100.0, 100.0]);

    // 柱を貫く丸い穴は、柱だけを切る
    let plane = Frame::new([5.0, -1.0, 40.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let hole = Region {
        outer: circle([0.0; 2], 2.0, 2.0 * PI),
        holes: vec![],
    };
    let hole = extrude(&plane, &[hole], -20.0, 20.0).unwrap().0;
    close(&run(Operation::Cut, &hole).unwrap().0, &[BEAM, POST - 40.0 * PI]);

    // 梁を丸ごと取り除く。全部なくなるカットと、触れるだけの共通部分は断る
    close(
        &run(Operation::Cut, &block([10.0, -1.0, 0.0], [90.0; 3]))
            .unwrap()
            .0,
        &[POST],
    );
    let refused = |operation, tool| matches!(run(operation, &tool), Err(Error::Invalid(_)));
    assert!(refused(Operation::Cut, block([-1.0; 3], [90.0; 3])));
    assert!(refused(Operation::Common, block([0.0, 0.0, 50.0], [9.0; 3])));
}

/// 縁だけで接する固まりは、ふつうの立体として扱う: 両方に触れる箱を足せば、1 つになる。
#[test]
fn bodies_that_meet_along_an_edge_are_not_kept_apart() {
    let corners = [block([0.0; 3], [10.0; 3]), block([10.0, 10.0, 0.0], [10.0; 3])];
    let bridge = block([10.0, 0.0, 0.0], [10.0; 3]);
    let [a, b] = &corners;
    let (apart, _) = boolean(Operation::Union, &[a, b]).unwrap();
    assert_eq!(apart.lumps().unwrap().len(), 2);
    let (body, _) = boolean(Operation::Union, &[&apart, &bridge]).unwrap();
    assert_eq!(body.lumps().unwrap().len(), 1);
    close(&[volume(&body)], &[3000.0]);
}

/// 追加は、食い込んだ固まりとだけ 1 つになり、触れただけなら別の固まりになる。2 つに食い込む追加は断る。
#[test]
fn an_addition_joins_only_the_body_it_enters() {
    let (volumes, _) = run(Operation::Union, &block([2.0, 2.0, 45.0], [4.0, 4.0, 10.0])).unwrap();
    close(&volumes, &[BEAM, POST + 80.0]);
    let (volumes, sources) = run(Operation::Union, &block([0.0, 0.0, 50.0], [50.0, 10.0, 2.0])).unwrap();
    close(&volumes, &[1000.0, BEAM, POST]);
    assert_eq!(sources, (0..18).map(|f| vec![f]).collect::<Vec<_>>());
    let both = run(Operation::Union, &block([5.0, 3.0, 22.0], [10.0, 4.0, 5.0]));
    assert!(matches!(both, Err(Error::Unsupported(_))), "{both:?}");
}

#[test]
fn edges_can_be_rounded_and_step_keeps_the_lumps() {
    let body = joint();
    for e in 0..body.edges().len() as u32 {
        let long = distance(body.edge(EdgeId(e)).point(0.0), body.edge(EdgeId(e)).point(1.0));
        let (made, _) = blend(&body, &[EdgeId(e)], 1.0, Kind::Round).unwrap();
        close(&[volume(&made)], &[POST + BEAM - long * (1.0 - PI / 4.0)]);
    }
    let part = step::Part {
        name: "継手".into(),
        body: &body,
        color: None,
        face_colors: vec![],
    };
    let (found, refused) = step::read(&step::write("継手", &[part], &[]).unwrap()).unwrap();
    assert!(refused.is_empty(), "{refused:?}");
    close(&[found.iter().map(|f| volume(&f.body)).sum()], &[POST + BEAM]);
}
