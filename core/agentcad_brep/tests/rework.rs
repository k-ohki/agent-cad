//! 縁を丸めた形を、さらに加工する。
//!
//! 丸みの面（縁に沿って断面の変わる管と、変わらない管）が、ほかの演算の材料としても正しいことを、体積の間で必ず成り立つ関係で
//! 確かめる。形はどれも乱数で決める。
//!
//! - 切る・足す: 切った残りと切り取った分の和は、もとの体積。足した体積は、2 つの和から重なりを引いたもの。
//! - シェル: 丸めてから厚さ t のシェルにした形は、先にシェルにして、外の縁を半径 r、中の縁を半径 r ∓ t で丸めた形と同じ。

mod common;

use std::f64::consts::TAU;

use agentcad_brep::error::{Error, Result};
use agentcad_brep::geom::section::{Loop, Segment};
use agentcad_brep::geom::Surface;
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::loft::loft;
use agentcad_brep::op::shell::shell;
use agentcad_brep::query::{mass::volume, mesh::mesh};
use agentcad_brep::topo::{Body, EdgeId, FaceId};
use common::*;

/// 丸める前の形と、丸める縁と半径。
struct Blank {
    body: Body,
    rim: EdgeId,
    r: f64,
    /// 出っぱった縁なら 1（肉が減る）、へこんだ縁なら −1
    side: f64,
}

/// 両端が同じ頂点の縁のうち、全部の点が条件に合う 1 本。
fn ring(body: &Body, is_on: impl Fn(P3) -> bool) -> EdgeId {
    let all = (0..body.edges().len() as u32).map(EdgeId);
    let is_wanted = |&e: &EdgeId| {
        let edge = body.edge(e);
        edge.ends[0] == edge.ends[1] && (0..=6).all(|k| is_on(edge.point(f64::from(k) / 6.0)))
    };
    let found: Vec<EdgeId> = all.filter(is_wanted).collect();
    assert_eq!(found.len(), 1, "{body}");
    found[0]
}

impl Blank {
    /// 丸棒の横に付けた丸棒の付け根か、横にあけた穴の口。
    fn crossing(dice: &mut Dice, side: f64) -> Blank {
        let (wide, narrow) = (dice.roll(5.0, 7.0), dice.roll(1.5, 2.5));
        let aside = dice.roll(-1.0, 1.0);
        let post = extrude(&flat(), &[solid(circle([0.0; 2], wide, TAU))], -10.0, 10.0)
            .unwrap()
            .0;
        let across = Frame::new([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let rod = extrude(&across, &[solid(circle([aside, 0.0], narrow, TAU))], 0.0, 14.0)
            .unwrap()
            .0;
        let operation = if side < 0.0 {
            Operation::Union
        } else {
            Operation::Cut
        };
        let body = boolean(operation, &[&post, &rod]).unwrap().0;
        let is_on =
            |[x, y, z]: P3| ((y - aside).hypot(z) - narrow).abs() < 1e-6 && (x.hypot(y) - wide).abs() < 1e-6;
        Blank {
            rim: ring(&body, is_on),
            body,
            r: dice.roll(0.5, 1.0),
            side,
        }
    }

    /// 波打つ輪郭の柱の上の口。壁は、まっすぐ・一定の勾配・場所で変わる傾き。半径は、上の口のいちばんきつい曲がりに収める。
    fn mouth(dice: &mut Dice, lean: u64) -> Blank {
        const TALL: f64 = 9.0;
        let tightest = |outline: &Loop| match &outline[0] {
            Segment::Spline(chain) => chain.tightest(),
            _ => panic!("スプライン"),
        };
        let radii: Vec<f64> = (0..5).map(|_| dice.roll(6.0, 7.5)).collect();
        let outline: Loop = blob([0.0; 2], &radii);
        let own = tightest(&outline);
        let (made, tight) = match lean {
            0 => (extrude(&flat(), &[solid(outline)], 0.0, TALL), own),
            1 => {
                let angle = dice.roll(0.03, 0.12);
                let made = extrude_tapered(&flat(), &[solid(outline)], TALL, angle);
                (made, own - TALL * angle.tan())
            }
            _ => {
                let above = Frame::new([0.0, 0.0, TALL], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
                let small: Vec<f64> = radii.iter().map(|r| r * dice.roll(0.8, 0.9)).collect();
                let small = blob([0.0; 2], &small);
                let tight = tightest(&small);
                (loft(&[(flat(), outline), (above, small)], false), tight)
            }
        };
        let body = made.unwrap().0;
        Blank {
            rim: ring(&body, |p| (p[2] - TALL).abs() < 1e-6),
            body,
            r: dice.roll(0.5, 1.0) * (0.8 * tight).min(1.0),
            side: 1.0,
        }
    }

    fn of(seed: u64) -> (Blank, Dice) {
        let mut dice = Dice::of(seed);
        let blank = match seed % 5 {
            0 => Blank::crossing(&mut dice, -1.0),
            1 => Blank::crossing(&mut dice, 1.0),
            lean => Blank::mouth(&mut dice, lean - 2),
        };
        (blank, dice)
    }

    fn rounded(&self) -> Result<Body> {
        Ok(blend(&self.body, &[self.rim], self.r, Kind::Round)?.0)
    }
}

/// 傾けて置いた角材か丸棒。縁のそばの 1 点を通り、丸みを横切る。
fn cutter(dice: &mut Dice, blank: &Blank) -> Body {
    let near = blank.body.edge(blank.rim).point(dice.roll(0.0, 1.0));
    let axis = unit(std::array::from_fn(|_| dice.roll(-1.0, 1.0)));
    let plane = Frame::new(near, sideways(axis), cross(axis, sideways(axis)));
    let outline = if dice.roll(0.0, 1.0) < 0.5 {
        rect(
            [dice.roll(-1.5, -0.3), dice.roll(-1.5, -0.3)],
            [dice.roll(1.8, 4.0), dice.roll(1.8, 4.0)],
        )
    } else {
        circle([dice.roll(-0.5, 0.5), 0.0], dice.roll(0.8, 2.0), TAU)
    };
    extrude(
        &plane,
        &[solid(outline)],
        dice.roll(-12.0, -2.0),
        dice.roll(2.0, 12.0),
    )
    .unwrap()
    .0
}

/// 下を向いた平らな面。
fn is_floor(body: &Body, f: FaceId) -> bool {
    let face = &body.faces()[f.index()];
    let out = if face.flipped { -1.0 } else { 1.0 };
    matches!(&face.surface, Surface::Plane(plane) if plane.0.z[2] * out < -0.999)
}

/// 1 つの種で試した結果: 断った理由か、おかしなこと。
enum Odd {
    Refused(String),
    Wrong(String),
}

fn judged(seed: u64, trial: impl Fn(u64) -> Result<Option<String>>) -> Option<Odd> {
    match trial(seed) {
        Ok(None) => None,
        Ok(Some(why)) => Some(Odd::Wrong(format!("種 {seed}: {why}"))),
        Err(Error::Unsupported(why)) => Some(Odd::Refused(format!("種 {seed}: {why}"))),
        Err(e) => Some(Odd::Wrong(format!("種 {seed}: {e}"))),
    }
}

/// 種を手分けして試し、おかしなものが無いことを確かめる。断ったものを返す。
fn try_all(usual: u64, trial: impl Fn(u64) -> Result<Option<String>> + Sync) -> Vec<String> {
    let seeds: u64 = std::env::var("AGENTCAD_SEEDS").map_or(usual, |s| s.parse().unwrap());
    const HANDS: u64 = 4;
    let trial = &trial;
    let share = |hand: u64| {
        let own = (hand..seeds).step_by(HANDS as usize);
        own.filter_map(|seed| judged(seed, trial)).collect::<Vec<Odd>>()
    };
    let odd: Vec<Odd> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..HANDS).map(|h| scope.spawn(move || share(h))).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let (mut refused, mut wrong) = (vec![], vec![]);
    for one in odd {
        match one {
            Odd::Refused(why) => refused.push(why),
            Odd::Wrong(why) => wrong.push(why),
        }
    }
    println!(
        "{seeds} 組のうち断ったもの {}\n{}",
        refused.len(),
        refused.join("\n")
    );
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    refused
}

/// 体積の差が、面の写しと交線の許容から出る大きさを越えていれば、その説明。
fn differs(what: &str, own: f64, expected: f64) -> Option<String> {
    ((own - expected).abs() > 1e-6 * expected.abs().max(1.0)).then(|| format!("{what}: {own} != {expected}"))
}

#[test]
fn rounded_shapes_are_cut_and_joined() {
    let refused = try_all(40, |seed| {
        let (blank, mut dice) = Blank::of(seed);
        let body = blank.rounded()?;
        let tool = cutter(&mut dice, &blank);
        let made = |operation| Ok(boolean(operation, &[&body, &tool])?.0);
        let (left, taken, both) = (
            made(Operation::Cut)?,
            made(Operation::Common)?,
            made(Operation::Union)?,
        );
        for piece in [&left, &taken, &both] {
            assert_watertight(&mesh(piece, 0.1)?);
        }
        let (whole, added, shared) = (volume(&body), volume(&tool), volume(&taken));
        let split = differs("切り分け", volume(&left) + shared, whole);
        Ok(split.or_else(|| differs("足し合わせ", volume(&both), whole + added - shared)))
    });
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn a_shell_of_a_rounded_shape_is_the_rounded_shell() {
    let refused = try_all(10, |seed| {
        let (blank, mut dice) = Blank::of(seed);
        let t = blank.r * dice.roll(0.2, 0.7);
        // 半分は、底を開ける
        let is_open = dice.roll(0.0, 1.0) < 0.5;
        let floor = |body: &Body| -> Vec<FaceId> {
            let faces = (0..body.faces().len() as u32).map(FaceId);
            faces.filter(|&f| is_open && is_floor(body, f)).collect()
        };
        let round = blank.rounded()?;
        let own = shell(&round, &floor(&round), -t)?.0;
        assert_watertight(&mesh(&own, 0.1)?);
        // 先にシェルにして、外の縁と、それを t だけ中へ動かした縁を、別々に丸める
        let hollow = shell(&blank.body, &floor(&blank.body), -t)?.0;
        let outer = blank.body.edge(blank.rim).point(0.3);
        let nearest = |body: &Body, is_other: &dyn Fn(f64) -> bool| {
            let away = |e: EdgeId| {
                let at = |k: u32| distance(body.edge(e).point(f64::from(k) / 400.0), outer);
                (0..=400).map(at).fold(f64::INFINITY, f64::min)
            };
            let all = (0..body.edges().len() as u32).map(EdgeId).map(|e| (away(e), e));
            let wanted = all.filter(|(d, _)| is_other(*d));
            wanted.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
        };
        let rim = nearest(&hollow, &|_| true);
        let inner = nearest(&hollow, &|d| d > 0.5 * t);
        let expected = blend(&hollow, &[inner], blank.r - blank.side * t, Kind::Round)?.0;
        let gained = volume(&expected) - volume(&hollow);
        let lost = volume(&hollow) - volume(&blend(&hollow, &[rim], blank.r, Kind::Round)?.0);
        Ok(differs("シェル", volume(&own), volume(&hollow) + gained - lost))
    });
    assert!(refused.is_empty(), "{refused:?}");
}
