//! テストで使う形と、突き合わせ。
#![allow(dead_code)] // どのテストも、このうちの一部だけを使う

use std::collections::HashMap;

use agentcad_brep::geom::section::{Loop, Region, Segment};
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
        (mesh_volume(&mesh) - expected).abs() / expected
    };
    // 縦にも曲がる面は点の数が細かさに反比例して増えるので、ほどほどにする
    let bends = body.faces().iter().any(|f| f.surface.tallest(1.0).is_finite());
    let (coarse, fine) = (error(1e-1), error(if bends { 3e-3 } else { 1e-4 }));
    assert!(
        fine <= coarse + 1e-12 && fine < if bends { 1e-2 } else { 1e-3 } + 1e-2 / expected,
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
