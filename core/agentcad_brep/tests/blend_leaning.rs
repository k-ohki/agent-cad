//! 傾いたスプラインの壁・ロフトの壁の縁の丸み。
//!
//! 正解はカーネルを使わずに出す。勾配付きの柱の口では断面がどこでも同じなので、断面の面積とモーメントから（パップス・ギュルダンの
//! 定理）。壁の傾きが場所で変わる形では、玉の中心の線を壁の式から解いて、それに直角な断面の中を細かく足す。

mod common;

use std::f64::consts::TAU;

use agentcad_brep::error::Error;
use agentcad_brep::geom::section::{Loop, Segment};
use agentcad_brep::geom::{Chain, Surface};
use agentcad_brep::math::*;
use agentcad_brep::op::blend::{blend, Kind};
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::{extrude, extrude_tapered};
use agentcad_brep::op::loft::loft;
use agentcad_brep::query::mass::volume;
use agentcad_brep::step::{self, Part};
use agentcad_brep::topo::{Body, EdgeId, Face};
use common::*;

fn seat(z: f64) -> Frame {
    Frame::new([0.0, 0.0, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
}

fn chain(of: &Loop) -> &Chain {
    match &of[0] {
        Segment::Spline(chain) => chain,
        _ => panic!("スプライン"),
    }
}

fn scale2([x, y]: P2, s: f64) -> P2 {
    [x * s, y * s]
}

/// 区間を `parts` 個に分けた、ガウスの求積法。
fn sum(parts: u32, (from, to): (f64, f64), f: impl Fn(f64) -> f64) -> f64 {
    let at = |k: u32| from + (to - from) * f64::from(k) / f64::from(parts);
    (0..parts).map(|k| gauss((at(k), at(k + 1)), &f)).sum()
}

/// f の符号が変わる所（両端で符号が違うこと）。はさみうち法で、片側が動かなくなったら重みを半分にする。
fn root(f: impl Fn(f64) -> f64, (mut a, mut b): (f64, f64)) -> f64 {
    let (mut fa, mut fb) = (f(a), f(b));
    assert!(fa * fb <= 0.0, "{fa} と {fb} の間に 0 が無い");
    for _ in 0..80 {
        if fb == 0.0 || (b - a).abs() < 1e-14 * (a.abs() + b.abs()) {
            break;
        }
        let c = b - fb * (b - a) / (fb - fa);
        let fc = f(c);
        if fc * fb < 0.0 {
            (a, fa) = (b, fb);
        } else {
            fa /= 2.0;
        }
        (b, fb) = (c, fc);
    }
    b
}

fn edges(body: &Body, is_wanted: impl Fn(&dyn Fn(f64) -> P3) -> bool) -> Vec<EdgeId> {
    let all = (0..body.edges().len() as u32).map(EdgeId);
    all.filter(|&e| is_wanted(&|s| body.edge(e).point(s))).collect()
}

/// 全部の点が高さ z にあるエッジ。
fn rims(body: &Body, z: f64) -> Vec<EdgeId> {
    let is_level = |at: &dyn Fn(f64) -> P3| (0..=4).all(|k| (at(f64::from(k) / 4.0)[2] - z).abs() < 1e-6);
    edges(body, is_level)
}

/// 中心のまわりを 1 周する口。
fn mouth(body: &Body, z: f64) -> EdgeId {
    let is_round = |&e: &EdgeId| body.edge(e).ends[0] == body.edge(e).ends[1];
    let all: Vec<EdgeId> = rims(body, z).into_iter().filter(is_round).collect();
    assert_eq!(all.len(), 1);
    all[0]
}

fn rounded(body: &Body, edge: EdgeId, r: f64) -> Body {
    blend(body, &[edge], r, Kind::Round).unwrap().0
}

/// 丸めて減った体積が理論値と合い、メッシュも閉じている。
fn assert_removed(body: &Body, edge: EdgeId, r: f64, expected: f64, about: &str) {
    let out = rounded(body, edge, r);
    let own = volume(body) - volume(&out);
    println!("{about}: {own} {expected} {:.1e}", (own / expected - 1.0).abs());
    assert!(
        (own / expected - 1.0).abs() < 1e-6,
        "{about}: {own} != {expected}"
    );
    assert_sound_within(&out, volume(body) - expected, 1e-5);
}

/// 角の頂点から `u` と `w`（単位ベクトル）の向きへ延びる 2 辺と、両方に触れる半径 r の円とにはさまれた所の (面積, x のモーメント)。
fn crescent(u: P2, w: P2, r: f64) -> P2 {
    let half = dot2(u, w).acos() / 2.0;
    let (reach, far) = (r / half.tan(), r / half.sin());
    let center = scale2([u[0] + w[0], u[1] + w[1]], far / (2.0 * half.cos()));
    // 頂点・触れる点・中心の三角形 2 つから、中心の側の扇形を引く
    let kite = r * reach;
    let kite_x = kite * (reach * (u[0] + w[0]) / 2.0 + center[0]) / 3.0;
    let open = TAU / 4.0 - half;
    let fan = r * r * open;
    let fan_x = fan * center[0] * (1.0 - 2.0 * r * open.sin() / (3.0 * open) / far);
    [kite - fan, kite_x - fan_x]
}

/// 勾配付きの柱の上下の口と、同じ形の穴の上下の口。壁の傾きが一定なので、断面はどこでも同じ。輪郭から外へ x 離れた線の長さは、
/// 輪郭の長さ + 2πx になる。
#[test]
fn mouths_of_a_drafted_post_are_rounded() {
    let (tall, angle) = (10.0, 0.1f64);
    let outline = blob([0.0; 2], &[6.0, 7.0, 6.5, 7.5, 6.5]);
    let around = chain(&outline);
    let speed = |x: f64| norm2(around.velocity(x));
    let pieces = around.starts().windows(2);
    let length: f64 = pieces.map(|w| sum(8, (w[0], w[1]), speed)).sum();
    let (post, _) = extrude_tapered(&flat(), &[solid(outline.clone())], tall, angle).unwrap();
    let (block, _) = extrude(&flat(), &[solid(rect([-12.0; 2], [24.0; 2]))], 0.0, tall).unwrap();
    let (bore, _) = boolean(Operation::Cut, &[&block, &post]).unwrap();
    let (sin, cos) = angle.sin_cos();
    let top = length - TAU * tall * angle.tan();
    for r in [0.4, 0.8] {
        for (body, inward) in [(&post, -1.0), (&bore, 1.0)] {
            for (z, length, wall) in [(0.0, length, [-sin, cos]), (tall, top, [sin, -cos])] {
                let [area, moment] = crescent([inward, 0.0], wall, r);
                let expected = area * length + TAU * moment;
                let about = format!("半径 {r}・高さ {z}・{inward}");
                assert_removed(body, mouth(body, z), r, expected, &about);
            }
        }
    }
}

/// 高さごとに (点, 外向きの法線) がわかる壁。
trait Leaning {
    /// t の範囲。曲がり方が跳ぶ所で分けてある。
    fn pieces(&self) -> Vec<(f64, f64)>;
    fn at(&self, t: f64, z: f64) -> (P3, P3);
    /// 壁の外なら正。`t` は、そばの所の見当。
    fn outside(&self, q: P3, t: f64) -> f64;
}

/// 相似な 2 つの断面の間のロフト: 高さ z の断面は、輪郭の `size(z)` 倍。
struct Shrinking {
    outline: Chain,
    tall: f64,
    top: f64,
}

impl Shrinking {
    fn new(radii: &[f64], top: f64) -> Shrinking {
        let outline = chain(&blob([0.0; 2], radii)).clone();
        Shrinking {
            outline,
            tall: 9.0,
            top,
        }
    }

    fn size(&self, z: f64) -> f64 {
        1.0 + (self.top - 1.0) * z / self.tall
    }

    fn body(&self) -> Body {
        let ring = |s: f64| vec![Segment::Spline(self.outline.mapped(|p| scale2(p, s)))];
        let sections = [(seat(0.0), ring(1.0)), (seat(self.tall), ring(self.top))];
        loft(&sections, false).unwrap().0
    }

    /// 平面 n·q = d の上側を切り落とした形と、その口。
    fn cut(&self, n: P3, d: f64) -> (Body, EdgeId) {
        let plane = Frame::new(scale(n, d), sideways(n), cross(n, sideways(n)));
        let (below, _) = extrude(&plane, &[solid(rect([-40.0; 2], [80.0; 2]))], -40.0, 0.0).unwrap();
        let (body, _) = boolean(Operation::Common, &[&self.body(), &below]).unwrap();
        let is_mouth =
            |at: &dyn Fn(f64) -> P3| (0..=4).all(|k| (dot(at(f64::from(k) / 4.0), n) - d).abs() < 1e-6);
        let edge = edges(&body, is_mouth)[0];
        (body, edge)
    }
}

impl Leaning for Shrinking {
    fn pieces(&self) -> Vec<(f64, f64)> {
        self.outline.starts().windows(2).map(|w| (w[0], w[1])).collect()
    }

    fn at(&self, t: f64, z: f64) -> (P3, P3) {
        let ([x, y], [dx, dy]) = (self.outline.point(t), self.outline.velocity(t));
        let (s, slope) = (self.size(z), (self.top - 1.0) / self.tall);
        let up = [x * slope, y * slope, 1.0];
        ([x * s, y * s, z], unit(cross([dx, dy, 0.0], up)))
    }

    fn outside(&self, [x, y, z]: P3, t: f64) -> f64 {
        // 中心から見て同じ向きにある、輪郭の点と比べる
        let span = self.outline.span();
        let point = |t: f64| self.outline.point(t.rem_euclid(span));
        let aside = |t: f64| {
            let [a, b] = point(t);
            (a * y - b * x) / norm2([a, b])
        };
        let edge = point(root(aside, (t - 0.2 * span, t + 0.2 * span)));
        norm2([x, y]) - self.size(z) * norm2(edge)
    }
}

/// z 軸のまわりの回転体。値は、高さごとの半径。
struct Turned<F: Fn(f64) -> f64>(F);

impl<F: Fn(f64) -> f64> Leaning for Turned<F> {
    fn pieces(&self) -> Vec<(f64, f64)> {
        vec![(0.0, TAU)]
    }

    fn at(&self, t: f64, z: f64) -> (P3, P3) {
        let ((sin, cos), h) = (t.sin_cos(), 1e-4);
        let slope = ((self.0)(z + h) - (self.0)(z - h)) / (2.0 * h);
        let r = (self.0)(z);
        ([r * cos, r * sin, z], unit([cos, sin, -slope]))
    }

    fn outside(&self, [x, y, z]: P3, _: f64) -> f64 {
        norm2([x, y]) - (self.0)(z)
    }
}

/// 平面 n·q = d（n は外向き）で切った口を、半径 r の玉で丸めて減る体積。`side` が −1 なら、壁の外と平面の外にはさまれた隅を
/// 埋めて増える体積。`heights` は、玉が壁に触れる所を探す高さの範囲。
///
/// 中心の線を C(t) とすると、それに直角な断面の中で中心から e の向きに ρ 離れた所は、1 − ρ κ·e 倍の速さで進む。
fn rolled(wall: &impl Leaning, (n, d): (P3, f64), r: f64, side: f64, heights: (f64, f64)) -> f64 {
    let touch = |t: f64| {
        let center = |z: f64| {
            let (p, out) = wall.at(t, z);
            along(p, out, -side * r)
        };
        let z = root(|z| dot(center(z), n) - (d - side * r), heights);
        (center(z), scale(wall.at(t, z).1, side))
    };
    let slice = |t: f64| {
        let (c, to_wall) = touch(t);
        // 中心の線の、1 階と 2 階の微分（4 次の差分）
        let h = 1e-3;
        let [a2, a, b, b2] = [-2.0, -1.0, 1.0, 2.0].map(|k| touch(t + k * h).0);
        let first: P3 = std::array::from_fn(|k| (8.0 * (b[k] - a[k]) - (b2[k] - a2[k])) / (12.0 * h));
        let second: P3 =
            std::array::from_fn(|k| (16.0 * (a[k] + b[k]) - (a2[k] + b2[k]) - 30.0 * c[k]) / (12.0 * h * h));
        let bend = scale(second, 1.0 / dot(first, first));
        // 平面に下ろした足から、壁に下ろした足まで
        let to_flat = scale(n, side);
        let open = dot(to_flat, to_wall).acos();
        let aside = unit(along(to_wall, to_flat, -dot(to_wall, to_flat)));
        let ray = |v: f64| along(scale(to_flat, v.cos()), aside, v.sin());
        let to_plane = |v: f64| r / v.cos();
        let beyond = |v: f64, far: f64| side * wall.outside(along(c, ray(v), far), t);
        // 平面に先に当たる向きと、壁に先に当たる向きの境目（口の縁）
        let edge = root(|v| beyond(v, to_plane(v)), (0.0, open.min(1.3)));
        let part = |v: f64, far: f64| {
            let k = dot(bend, ray(v));
            (far * far - r * r) / 2.0 - k * (far.powi(3) - r.powi(3)) / 3.0
        };
        let flat = sum(2, (0.0, edge), |v| part(v, to_plane(v)));
        let leaning = sum(2, (edge, open), |v| {
            part(v, root(|far| beyond(v, far), (0.9 * r, 1.1 * to_plane(edge))))
        });
        norm(first) * (flat + leaning)
    };
    wall.pieces().into_iter().map(|piece| sum(4, piece, slice)).sum()
}

const WAVY: [f64; 5] = [6.0, 7.0, 5.5, 8.0, 6.5];
const DOWN: (P3, f64) = ([0.0, 0.0, -1.0], 0.0);
const UP: (P3, f64) = ([0.0, 0.0, 1.0], 9.0);

/// 壁の傾きが場所で変わる柱の、上下の口。広がる柱と狭まる柱で。
#[test]
fn mouths_of_a_lofted_post_are_rounded() {
    for top in [0.6, 1.5] {
        let wall = Shrinking::new(&WAVY, top);
        let body = wall.body();
        for r in [0.4, 0.7] {
            let floor = rolled(&wall, DOWN, r, 1.0, (0.0, 5.0));
            assert_removed(
                &body,
                mouth(&body, 0.0),
                r,
                floor,
                &format!("{top} の下の口・{r}"),
            );
            let roof = rolled(&wall, UP, r, 1.0, (4.0, 9.0));
            assert_removed(&body, mouth(&body, 9.0), r, roof, &format!("{top} の上の口・{r}"));
        }
    }
}

/// 斜めに切った口。縁は、傾いた壁と斜めの平面の交線になる。
#[test]
fn a_slanting_mouth_of_a_lofted_post_is_rounded() {
    let wall = Shrinking::new(&WAVY, 0.7);
    let n = unit([-0.3, 0.2, 1.0]);
    let d = 5.0 * n[2];
    let (body, edge) = wall.cut(n, d);
    for r in [0.5, 1.0] {
        let expected = rolled(&wall, (n, d), r, 1.0, (0.1, 8.5));
        assert_removed(&body, edge, r, expected, &format!("半径 {r}"));
    }
}

/// 壁が B スプラインの写しでも、同じ丸みができる。STEP に書いて読み戻すと、ロフトの壁は写しになる。
#[test]
fn mouths_of_a_spline_copy_are_rounded() {
    let wall = Shrinking::new(&WAVY, 0.6);
    let part = Part {
        name: "柱".into(),
        body: &wall.body(),
        color: None,
        face_colors: vec![],
    };
    let (found, _) = step::read(&step::write("柱", &[part], &[]).unwrap()).unwrap();
    let body = &found[0].body;
    let is_copy = |f: &Face| matches!(f.surface, Surface::Nurbs(_));
    assert!(body.faces().iter().any(is_copy));
    for r in [0.4, 0.7] {
        for (z, plane, heights) in [(0.0, DOWN, (0.0, 5.0)), (9.0, UP, (4.0, 9.0))] {
            let expected = rolled(&wall, plane, r, 1.0, heights);
            assert_removed(
                body,
                mouth(body, z),
                r,
                expected,
                &format!("写しの高さ {z} の口・{r}"),
            );
        }
    }
}

/// 板に立てたロフトの付け根。へこんだ縁なので、体積が増える。
#[test]
fn the_foot_of_a_lofted_boss_is_filled() {
    let (plate, _) = extrude(&flat(), &[solid(rect([-15.0; 2], [30.0; 2]))], -3.0, 0.0).unwrap();
    for top in [0.6, 1.3] {
        let wall = Shrinking::new(&WAVY, top);
        let (body, _) = boolean(Operation::Union, &[&plate, &wall.body()]).unwrap();
        for r in [0.5, 1.2] {
            let added = rolled(&wall, ([0.0, 0.0, 1.0], 0.0), r, -1.0, (0.0, 5.0));
            assert_removed(&body, mouth(&body, 0.0), r, -added, &format!("{top}・{r}"));
        }
    }
}

/// 3 つの円の間のロフトは、縦にも曲がった回転体になる。子午線の形は面から測り、丸みの体積はそこから計算する。
#[test]
fn mouths_of_a_barrel_are_rounded() {
    let ring = |r: f64| circle([0.0; 2], r, TAU);
    let sections = [
        (seat(0.0), ring(5.0)),
        (seat(4.0), ring(6.5)),
        (seat(9.0), ring(4.0)),
    ];
    let (body, _) = loft(&sections, false).unwrap();
    let is_wall = |f: &&Face| !matches!(f.surface, Surface::Plane(_));
    let wall = &body.faces().iter().find(is_wall).unwrap().surface;
    let turned = Turned(|z: f64| root(|x| wall.height([x, 0.0, z]), (3.0, 8.0)));
    for r in [0.5, 1.2] {
        let floor = rolled(&turned, DOWN, r, 1.0, (0.01, 3.9));
        assert_removed(&body, mouth(&body, 0.0), r, floor, &format!("下の口・{r}"));
        let roof = rolled(&turned, UP, r, 1.0, (4.1, 8.99));
        assert_removed(&body, mouth(&body, 9.0), r, roof, &format!("上の口・{r}"));
    }
}

/// 四角から円へのロフト。90° 回すと重なるので、4 つの縁は同じだけ減る。丸みの帯は円の弧の終わりを越えて延び、そこで壁の曲がり方が
/// 跳ぶ（継ぎ目にしないと、体積が縁ごとにばらつく）。
#[test]
fn a_duct_from_square_to_round_keeps_its_symmetry() {
    let sections = [
        (seat(0.0), rect([-5.0; 2], [10.0; 2])),
        (seat(9.0), circle([0.0; 2], 4.0, TAU)),
    ];
    let (body, _) = loft(&sections, false).unwrap();
    for z in [0.0, 9.0] {
        let removed = |e: EdgeId| volume(&body) - volume(&rounded(&body, e, 0.6));
        let all: Vec<f64> = rims(&body, z).into_iter().map(removed).collect();
        assert_eq!(all.len(), 4);
        let is_same = |v: &f64| (v / all[0] - 1.0).abs() < 3e-7;
        assert!(all.iter().all(is_same), "{all:?}");
    }
    // 縦の縁は、円に着くとなめらかになって消える
    let upright = edges(&body, |at| (at(0.0)[2] - at(1.0)[2]).abs() > 1.0);
    let refused = blend(&body, &upright[..1], 0.6, Kind::Round);
    assert!(matches!(refused, Err(Error::Unsupported(_))), "{refused:?}");
}

/// 断面の曲がりの半径より大きい丸みは断る。
#[test]
fn a_radius_larger_than_the_wall_bends_is_refused() {
    let wall = Shrinking::new(&WAVY, 0.6);
    let body = wall.body();
    let rim = mouth(&body, 9.0);
    let slanting = wall.cut(unit([-0.3, 0.2, 1.0]), 4.7);
    for (body, edge, size) in [
        (&body, rim, wall.size(9.0)),
        (&slanting.0, slanting.1, wall.size(5.0)),
    ] {
        for over in [1.2, 1.5, 2.0] {
            let refused = blend(body, &[edge], over * size * wall.outline.tightest(), Kind::Round);
            assert!(
                matches!(refused, Err(Error::Unsupported(_))),
                "{over} {refused:?}"
            );
        }
    }
}

/// 輪郭・傾き・切る平面・半径を乱数で決めた柱の口を、理論値と比べる。
fn try_one(seed: u64) -> Option<String> {
    let mut dice = Dice::of(seed);
    let radii: Vec<f64> = (0..5).map(|_| dice.roll(5.5, 8.0)).collect();
    let wall = Shrinking::new(&radii, dice.roll(0.6, 1.5));
    let n = unit([dice.roll(-0.3, 0.3), dice.roll(-0.3, 0.3), 1.0]);
    let d = 5.0 * n[2];
    let (body, edge) = wall.cut(n, d);
    if body.edge(edge).ends[0] != body.edge(edge).ends[1] {
        return None; // 平面が上の面にも掛かった形。口が 1 周しないので、理論値の式が当てはまらない
    }
    // 縮んだ断面での、いちばんきつい曲がりより小さく
    let r = dice.roll(0.1, 0.5) * wall.top.min(1.0) / wall.outline.tightest();
    let expected = rolled(&wall, (n, d), r, 1.0, (0.05, 8.9));
    match blend(&body, &[edge], r, Kind::Round) {
        Ok((out, _)) => {
            let own = volume(&body) - volume(&out);
            let is_close = (own / expected - 1.0).abs() < 1e-5;
            (!is_close).then(|| format!("種 {seed} 半径 {r}: {own} != {expected}"))
        }
        Err(e) => Some(format!("種 {seed} 半径 {r}: 断った: {e}")),
    }
}

#[test]
fn random_leaning_mouths_match_a_rolling_ball() {
    let seeds: u64 = std::env::var("AGENTCAD_SEEDS").map_or(80, |s| s.parse().unwrap());
    const HANDS: u64 = 4;
    let share = |hand: u64| -> Vec<String> {
        (hand..seeds)
            .step_by(HANDS as usize)
            .filter_map(try_one)
            .collect()
    };
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..HANDS).map(|h| scope.spawn(move || share(h))).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
}
