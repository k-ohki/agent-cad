//! テストで使う形と、突き合わせ。
#![allow(dead_code)] // どのテストも、このうちの一部だけを使う

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

use agentcad_brep::geom::section::{area, Loop, Region, Segment};
use agentcad_brep::geom::Chain;
use agentcad_brep::math::*;
use agentcad_brep::query::mass;
use agentcad_brep::query::mesh::{mesh, Mesh};
use agentcad_brep::topo::Body;

pub fn polygon(points: &[P2]) -> Loop {
    let next = |i: usize| points[(i + 1) % points.len()];
    points
        .iter()
        .enumerate()
        .map(|(i, &start)| Segment::Line { start, end: next(i) })
        .collect()
}

pub fn rect([x, y]: P2, [w, h]: P2) -> Loop {
    polygon(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

pub fn circle(center: P2, radius: f64, sweep: f64) -> Loop {
    vec![Segment::Arc {
        center,
        radius,
        start: 0.3,
        sweep,
    }]
}

/// 点を順に通る、なめらかな曲線の制御点（各点での向きは、前後の点を結ぶ向き）。
pub fn through(points: &[P2], closed: bool) -> Vec<P2> {
    let n = points.len();
    let at = |i: isize| match closed {
        true => points[i.rem_euclid(n as isize) as usize],
        false => points[i.clamp(0, n as isize - 1) as usize],
    };
    let slope = |i: isize| sub2(at(i + 1), at(i - 1)).map(|v| v / 6.0);
    let mut out = vec![points[0]];
    for i in 0..if closed { n } else { n - 1 } as isize {
        let (a, b) = (at(i), at(i + 1));
        out.extend([along2(a, slope(i), 1.0), along2(b, slope(i + 1), -1.0), b]);
    }
    out
}

/// 中心のまわりを 1 周する、なめらかな輪。`radii` は等しい角度ごとの半径。
pub fn blob(center: P2, radii: &[f64]) -> Loop {
    let point = |(i, r): (usize, &f64)| {
        let (sin, cos) = (std::f64::consts::TAU * i as f64 / radii.len() as f64).sin_cos();
        [center[0] + r * cos, center[1] + r * sin]
    };
    let points: Vec<P2> = radii.iter().enumerate().map(point).collect();
    vec![Segment::Spline(Chain::new(through(&points, true)))]
}

/// 点を順に通るなめらかな曲線を、直線の列 `back` で始まりへ戻した輪。
pub fn arch(points: &[P2], back: &[P2]) -> Loop {
    let mut out = vec![Segment::Spline(Chain::new(through(points, false)))];
    let corners = [&points[points.len() - 1..], back, &points[..1]].concat();
    out.extend(corners.windows(2).map(|w| Segment::Line {
        start: w[0],
        end: w[1],
    }));
    out
}

pub fn solid(outer: Loop) -> Region {
    Region { outer, holes: vec![] }
}

pub fn flat() -> Frame {
    Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
}

/// 原点から遠い、傾いた平面。
pub fn tilted() -> Frame {
    let (sin, cos) = 0.7f64.sin_cos();
    Frame::new(
        [1000.0, -2000.0, 500.0],
        [cos, sin, 0.0],
        [-sin * 0.6, cos * 0.6, 0.8],
    )
}

/// 三角形の辺がどれも、両方の向きに同じ回数だけ使われる（水が漏れない）。
pub fn assert_watertight(mesh: &Mesh) {
    let mut uses: HashMap<(usize, usize), i32> = HashMap::new();
    for &[a, b, c] in mesh.faces.iter().flatten() {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            *uses.entry((p, q)).or_default() += 1;
        }
    }
    for (&(p, q), &n) in &uses {
        assert_eq!(Some(&n), uses.get(&(q, p)), "辺 {p}-{q}");
    }
}

pub fn mesh_volume(mesh: &Mesh) -> f64 {
    let from = mesh.points[0];
    let part = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| sub(mesh.points[i], from));
        dot(a, cross(b, c)) / 6.0
    };
    mesh.faces.iter().flatten().map(part).sum()
}

pub fn mesh_area(mesh: &Mesh) -> f64 {
    let part = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| mesh.points[i]);
        norm(cross(sub(b, a), sub(c, a))) / 2.0
    };
    mesh.faces.iter().flatten().map(part).sum()
}

/// 体積（公式）= 断面積 × 高さ、メッシュは閉じていて、細かくすると体積が近づく。
pub fn assert_sound(body: &Body, expected: f64) {
    // 等しく離れたスプラインは 5e-8 mm までの当てはめなので、丸めの大きさまでは合わない
    assert_sound_within(body, expected, 2e-9 * expected);
}

/// 体積の差を `slack` まで許す。B スプラインに写した面では、写しの離れの上限（1e-7 mm）× 表面積。
pub fn assert_sound_within(body: &Body, expected: f64, slack: f64) {
    let volume = mass::volume(body);
    assert!((volume - expected).abs() <= slack, "{volume} != {expected}");
    let error = |chord: f64| {
        let mesh = mesh(body, chord).unwrap_or_else(|e| panic!("{e}\n{body}"));
        assert_watertight(&mesh);
        // 粗いほうの誤りは、出っ張りとへこみで打ち消し合って、たまたま小さいことがある。理論の上限（弦の離れ × 表面積）の
        // 1 割までは、誤りと区別しない
        let layer = 0.1 * chord * mesh_area(&mesh) / expected;
        ((mesh_volume(&mesh) - expected).abs() / expected, layer)
    };
    // 縦にも曲がる面は点の数が細かさに反比例して増えるので、ほどほどにする
    let bends = body.faces().iter().any(|f| f.surface.tallest(1.0).is_finite());
    let (coarse, _) = error(1e-1);
    let (fine, layer) = error(if bends { 3e-3 } else { 1e-4 });
    assert!(
        fine <= coarse.max(layer) + 1e-12 && fine < if bends { 1e-2 } else { 1e-3 } + 1e-2 / expected,
        "{coarse} -> {fine}"
    );
}

/// 決まった種から作る乱数（どの機械でも同じ形になる）。
pub struct Dice(pub u64);

impl Dice {
    /// 続いた番号ごとの乱数。番号をよく混ぜて種にする（小さな種のままだと、初めの値がどれも 0 に近い）。
    pub fn of(number: u64) -> Dice {
        let z = (number + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Dice(z ^ (z >> 31))
    }

    pub fn roll(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// 輪郭を i だけ内側へ縮めた面積の係数 [i⁰, i¹, i²]。角は折れたまま、弧は半径だけが変わる。
pub fn shrinking(outline: &Loop) -> [f64; 3] {
    let ends = |s: &Segment| -> ([P2; 2], f64, f64) {
        match s {
            Segment::Line { start, end } => {
                let d = unit2(sub2(*end, *start));
                ([d, d], distance2(*start, *end), 0.0)
            }
            Segment::Arc {
                radius, start, sweep, ..
            } => {
                let along = |a: f64| [-a.sin() * sweep.signum(), a.cos() * sweep.signum()];
                (
                    [along(*start), along(start + sweep)],
                    radius * sweep.abs(),
                    *sweep,
                )
            }
            Segment::Spline(c) => {
                let turning = gauss_all(c, |x| c.curvature(x) * norm2(c.velocity(x)));
                ([c.tangent(0.0), c.tangent(c.span())], c.length(), turning)
            }
        }
    };
    let n = outline.len();
    let (mut round, mut turn) = (0.0, 0.0);
    for i in 0..n {
        let ([_, out], length, sweep) = ends(&outline[i]);
        let ([into, _], ..) = ends(&outline[(i + 1) % n]);
        round += length;
        turn += sweep / 2.0 + (cross2(out, into).atan2(dot2(out, into)) / 2.0).tan();
    }
    [area(outline), -round, turn]
}

/// ベジェごとに足した積分。
pub fn gauss_all(c: &Chain, f: impl Fn(f64) -> f64) -> f64 {
    let part = |w: &[f64]| {
        (0..8)
            .map(|k| {
                let at = |k: i32| w[0] + (w[1] - w[0]) * f64::from(k) / 8.0;
                gauss((at(k), at(k + 1)), &f)
            })
            .sum::<f64>()
    };
    c.starts().windows(2).map(part).sum()
}

pub fn unit2(a: P2) -> P2 {
    [a[0] / norm2(a), a[1] / norm2(a)]
}

/// 角丸の長方形。
pub fn rounded([w, h]: P2, r: f64) -> Loop {
    let mut out = vec![];
    let corners = [[w - r, r], [w - r, h - r], [r, h - r], [r, r]];
    for (k, center) in corners.into_iter().enumerate() {
        let start = FRAC_PI_2 * (k as f64 - 1.0);
        let next = corners[(k + 1) % 4];
        let at = |c: P2| along2(c, [(start + FRAC_PI_2).cos(), (start + FRAC_PI_2).sin()], r);
        out.push(Segment::Arc {
            center,
            radius: r,
            start,
            sweep: FRAC_PI_2,
        });
        out.push(Segment::Line {
            start: at(center),
            end: at(next),
        });
    }
    out
}

/// 点から線分までの距離。
pub fn gap(p: P2, [a, b]: [P2; 2]) -> f64 {
    let d = sub2(b, a);
    let t = (dot2(sub2(p, a), d) / dot2(d, d)).clamp(0.0, 1.0);
    distance2(p, along2(a, d, t))
}

/// 多角形の辺。
pub fn sides(corners: &[P2]) -> Vec<[P2; 2]> {
    let n = corners.len();
    (0..n).map(|k| [corners[k], corners[(k + 1) % n]]).collect()
}

/// 半径 r の円が、多角形（反時計回り）の内側に離れて収まるか。
pub fn holds(corners: &[P2], center: P2, r: f64) -> bool {
    let turn = |[a, b]: [P2; 2]| {
        let (u, v) = (sub2(a, center), sub2(b, center));
        cross2(u, v).atan2(dot2(u, v))
    };
    let around: f64 = sides(corners).into_iter().map(turn).sum();
    around > PI && sides(corners).into_iter().all(|s| gap(center, s) > r)
}

/// 辺を i だけ内側へ動かした多角形。角は、隣り合う 2 本の交点。
pub fn inset(corners: &[P2], i: f64) -> Vec<P2> {
    let n = corners.len();
    let dir = |k: usize| unit2(sub2(corners[(k + 1) % n], corners[k % n]));
    let corner = |k: usize| {
        let (into, out) = (dir(k + n - 1), dir(k));
        // 角から、両方の辺の内向きの法線の和に沿って動く
        let normals = [-into[1] - out[1], into[0] + out[0]];
        along2(corners[k], normals, i / (1.0 + dot2(into, out)))
    };
    (0..n).map(corner).collect()
}

/// 幅 size の丸みが、多角形と丸い穴の縁に収まるか。
pub fn fits(corners: &[P2], center: P2, r: f64, size: f64) -> bool {
    let stays = |k: u32| {
        let i = size * f64::from(k) / 50.0;
        holds(&inset(corners, i), center, r + i)
    };
    shrinks(corners, size) && (1..=50).all(stays)
}

/// 多角形を size まで縮めていく途中で、辺が消えず、離れた辺にぶつからないか。
pub fn shrinks(corners: &[P2], size: f64) -> bool {
    let crosses = |[a, b]: [P2; 2], [c, d]: [P2; 2]| {
        let side = |p: P2, q: P2, x: P2| cross2(sub2(q, p), sub2(x, p)) > 0.0;
        side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
    };
    let old = sides(corners);
    (1..=50).all(|k| {
        let i = size * f64::from(k) / 50.0;
        let small = inset(corners, i);
        let new = sides(&small);
        let n = new.len();
        let keeps = |k: usize| dot2(sub2(new[k][1], new[k][0]), sub2(old[k][1], old[k][0])) > 0.0;
        let apart = |j: usize, k: usize| k - j < 2 || (j == 0 && k == n - 1) || !crosses(new[j], new[k]);
        (0..n).all(keeps) && (0..n).all(|j| (j + 1..n).all(|k| apart(j, k)))
    })
}
