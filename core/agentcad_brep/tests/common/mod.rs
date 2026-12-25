//! テストで使う形と、突き合わせ。
#![allow(dead_code)] // どのテストも、このうちの一部だけを使う

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

use agentcad_brep::geom::section::{area, Loop, Region, Segment};
use agentcad_brep::geom::Chain;
use agentcad_brep::math::*;
use agentcad_brep::op::boolean::{boolean, Operation};
use agentcad_brep::op::extrude::extrude;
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
    let bends = body
        .faces()
        .iter()
        .any(|f| f.surface.tallest(Fineness::within(1.0)).is_finite());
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

/// 平面の多角形（反時計回り）から、辺ごとの帯と、すき間の開く角の凧形を引いた（足した）面積。帯は辺に直角に `t` の幅。
///
/// 縦の線で細かく分けると、どの短冊の中でも切り口の長さはまっすぐ変わるので、真ん中の長さ × 幅で正確に求まる。
pub fn moved_area(corners: &[P2], t: f64, grows: bool) -> f64 {
    let n = corners.len();
    let way = if grows { -t } else { t };
    let side = |k: usize| [corners[k % n], corners[(k + 1) % n]];
    let inward = |[a, b]: [P2; 2]| {
        let d = unit2(sub2(b, a));
        [-d[1] * way, d[0] * way]
    };
    let mut bands: Vec<Vec<P2>> = Vec::new();
    for k in 0..n {
        let (one, two) = (side(k + n - 1), side(k));
        let (m, l) = (inward(one), inward(two));
        let [a, b] = two;
        bands.push(vec![a, b, along2(b, l, 1.0), along2(a, l, 1.0)]);
        let turn = cross2(sub2(one[1], one[0]), sub2(two[1], two[0]));
        if (turn > 0.0) == grows {
            // 2 本の離した線の出会う点は、両方の法線の向きに同じだけ離れている
            let both = [m[0] + l[0], m[1] + l[1]];
            let tip = along2(a, both, 2.0 * t * t / dot2(both, both));
            bands.push(vec![a, along2(a, m, 1.0), tip, along2(a, l, 1.0)]);
        }
    }
    let edges: Vec<[P2; 2]> = (bands.iter())
        .chain([&corners.to_vec()])
        .flat_map(|c| sides(c))
        .collect();
    let mut stops: Vec<f64> = edges.iter().map(|e| e[0][0]).collect();
    for (i, [a, b]) in edges.iter().enumerate() {
        for [c, d] in &edges[..i] {
            let (u, v) = (sub2(*b, *a), sub2(*d, *c));
            let s = cross2(sub2(*c, *a), v) / cross2(u, v);
            if (0.0..=1.0).contains(&s) {
                stops.push(a[0] + u[0] * s);
            }
        }
    }
    stops.sort_by(f64::total_cmp);
    let mut area = 0.0;
    for w in stops.windows(2) {
        let x = (w[0] + w[1]) / 2.0;
        if w[1] - w[0] < 1e-13 {
            continue;
        }
        let crossings = |c: &[P2]| {
            let mut at: Vec<f64> = sides(c)
                .iter()
                .filter(|[a, b]| (a[0] < x) != (b[0] < x))
                .map(|[a, b]| a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]))
                .collect();
            at.sort_by(f64::total_cmp);
            at
        };
        let own = crossings(corners);
        let cut: Vec<Vec<f64>> = bands.iter().map(|b| crossings(b)).collect();
        let mut all: Vec<f64> = own.iter().chain(cut.iter().flatten()).copied().collect();
        all.sort_by(f64::total_cmp);
        let is_in = |c: &[f64], y: f64| c.iter().filter(|&&v| v < y).count() % 2 == 1;
        for h in all.windows(2) {
            let y = (h[0] + h[1]) / 2.0;
            let banded = cut.iter().any(|c| is_in(c, y));
            if if grows {
                is_in(&own, y) || banded
            } else {
                is_in(&own, y) && !banded
            } {
                area += (h[1] - h[0]) * (w[1] - w[0]);
            }
        }
    }
    area
}

/// 試した結果の数。
#[derive(Default)]
pub struct Tally {
    pub made: u32,
    pub refused: u32,
    pub wrong: Vec<String>,
}

/// 種を手分けして試し、おかしなものが無く、作れる形も断る形も十分に試したことを確かめる。
pub fn try_all(seeds: u64, trial: impl Fn(u64, &mut Tally) + Sync) {
    let [made, refused] = try_each(seeds, trial);
    assert!(made > 100 && refused > 0, "どちらも試す");
}

/// 種を手分けして試し、おかしなものが無いことを確かめる。作れた数と断った数を返す。
pub fn try_each(seeds: u64, trial: impl Fn(u64, &mut Tally) + Sync) -> [u32; 2] {
    const HANDS: u64 = 8;
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let hands = (0..HANDS).map(|hand| {
            let trial = &trial;
            scope.spawn(move || {
                let mut tally = Tally::default();
                (hand..seeds)
                    .step_by(HANDS as usize)
                    .for_each(|seed| trial(seed, &mut tally));
                tally
            })
        });
        let hands: Vec<_> = hands.collect();
        hands.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let made: u32 = tallies.iter().map(|t| t.made).sum();
    let refused: u32 = tallies.iter().map(|t| t.refused).sum();
    let wrong: Vec<String> = tallies.into_iter().flat_map(|t| t.wrong).collect();
    println!("作れた {made}・断った {refused}");
    assert!(wrong.is_empty(), "{} 組\n{}", wrong.len(), wrong.join("\n"));
    [made, refused]
}

pub const SIDE: usize = 3;

/// 箱を積んだ形。どのます目に材料があるかと、ます目の境の位置。
pub struct Blocks {
    pub full: [[[bool; SIDE]; SIDE]; SIDE],
    pub stops: [Vec<f64>; 3],
}

impl Blocks {
    pub fn random(dice: &mut Dice) -> Blocks {
        let mut full = [[[false; SIDE]; SIDE]; SIDE];
        full.iter_mut()
            .flatten()
            .flatten()
            .for_each(|c| *c = dice.roll(0.0, 1.0) < 0.6);
        let stops = [0, 1, 2].map(|_| {
            let mut at = 0.0;
            let steps = (0..SIDE).map(|_| {
                at += dice.roll(1.0, 6.0);
                at
            });
            std::iter::once(0.0).chain(steps.collect::<Vec<_>>()).collect()
        });
        Blocks { full, stops }
    }

    pub fn is_full(&self, [i, j, k]: [i32; 3]) -> bool {
        let n = SIDE as i32;
        [i, j, k].iter().all(|v| (0..n).contains(v)) && self.full[i as usize][j as usize][k as usize]
    }

    /// 縁や角だけで触れ合う所が無いか。
    pub fn is_plain(&self) -> bool {
        let n = SIDE as i32;
        let near = |[i, j, k]: [i32; 3]| {
            [0, 1, 2, 3, 4, 5, 6, 7].map(|b| self.is_full([i + (b & 1), j + (b >> 1 & 1), k + (b >> 2 & 1)]))
        };
        // 角のまわりの 8 ますで、材料も空気も、それぞれ面でつながっている
        let is_joined = |cells: [bool; 8], kind: bool| {
            let own: Vec<usize> = (0..8).filter(|&b| cells[b] == kind).collect();
            let Some(&first) = own.first() else { return true };
            let mut seen = vec![first];
            let mut at = 0;
            while at < seen.len() {
                let b = seen[at];
                seen.extend(
                    (0..3)
                        .map(|k| b ^ (1 << k))
                        .filter(|c| own.contains(c) && !seen.contains(c))
                        .collect::<Vec<_>>(),
                );
                at += 1;
            }
            seen.len() == own.len()
        };
        let all = (-1..n).flat_map(|i| (-1..n).flat_map(move |j| (-1..n).map(move |k| [i, j, k])));
        all.map(near).all(|c| is_joined(c, true) && is_joined(c, false))
    }

    pub fn body(&self) -> Option<Body> {
        let mut boxes = Vec::new();
        for (i, plate) in self.full.iter().enumerate() {
            for (j, row) in plate.iter().enumerate() {
                for k in (0..SIDE).filter(|&k| row[k]) {
                    let [x, y, z] = &self.stops;
                    let outline = rect([x[i], y[j]], [x[i + 1] - x[i], y[j + 1] - y[j]]);
                    boxes.push(extrude(&tilted(), &[solid(outline)], z[k], z[k + 1]).unwrap().0);
                }
            }
        }
        let all: Vec<&Body> = boxes.iter().collect();
        (!all.is_empty()).then(|| boolean(Operation::Union, &all).unwrap().0)
    }

    /// 1 辺 2t の立方体が、中にすっぽり入る点（`grows` なら、材料に触れる点）の集まりの体積。
    pub fn moved(&self, t: f64, grows: bool) -> f64 {
        let cuts = self.stops.clone().map(|s| {
            let mut all: Vec<f64> = s.iter().flat_map(|v| [v - t, v + t]).collect();
            all.sort_by(f64::total_cmp);
            all
        });
        let cells = |axis: usize, p: f64| -> Vec<i32> {
            let s = &self.stops[axis];
            let at = |v: f64| s.iter().filter(|&&x| x < v).count() as i32 - 1;
            (at(p - t)..=at(p + t)).collect()
        };
        let mut sum = 0.0;
        for x in cuts[0].windows(2) {
            for y in cuts[1].windows(2) {
                for z in cuts[2].windows(2) {
                    let size: f64 = [x, y, z].iter().map(|w| w[1] - w[0]).product();
                    if size < 1e-12 {
                        continue;
                    }
                    let [a, b, c] = [x, y, z].map(|w| (w[0] + w[1]) / 2.0);
                    let (a, b, c) = (cells(0, a), cells(1, b), cells(2, c));
                    let mut all = a
                        .iter()
                        .flat_map(|&i| b.iter().flat_map(move |&j| [(i, j)]).collect::<Vec<_>>());
                    let is_full = |(i, j): (i32, i32)| {
                        let mut row = c.iter().map(|&k| self.is_full([i, j, k]));
                        if grows {
                            row.any(|f| f)
                        } else {
                            row.all(|f| f)
                        }
                    };
                    let is_in = if grows { all.any(is_full) } else { all.all(is_full) };
                    if is_in {
                        sum += size;
                    }
                }
            }
        }
        sum
    }

    /// 高さ `z` の切り口の、1 辺 2t の正方形が中に入る点（`grows` なら、材料に触れる点）の集まりの面積。
    pub fn moved_slice(&self, z: f64, t: f64, grows: bool) -> f64 {
        let level = self.stops[2].iter().filter(|&&s| s < z).count() as i32 - 1;
        let cuts = [0, 1].map(|axis: usize| {
            let mut all: Vec<f64> = self.stops[axis].iter().flat_map(|v| [v - t, v + t]).collect();
            all.sort_by(f64::total_cmp);
            all
        });
        let cells = |axis: usize, p: f64| {
            let at = |v: f64| self.stops[axis].iter().filter(|&&x| x < v).count() as i32 - 1;
            at(p - t)..=at(p + t)
        };
        let mut sum = 0.0;
        for x in cuts[0].windows(2) {
            for y in cuts[1].windows(2) {
                let [a, b] = [(0, x), (1, y)].map(|(axis, w)| cells(axis, (w[0] + w[1]) / 2.0));
                let mut all = a.flat_map(|i| b.clone().map(move |j| self.is_full([i, j, level])));
                if if grows { all.any(|f| f) } else { all.all(|f| f) } {
                    sum += (x[1] - x[0]) * (y[1] - y[0]);
                }
            }
        }
        sum
    }
}
