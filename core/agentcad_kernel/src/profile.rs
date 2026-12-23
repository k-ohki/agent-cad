//! スケッチの要素（平面座標）と平面を、solidcore の 2D・3D の曲線にする。

use agentcad_core::bezier;
use cad_values::profile::{Loop2, Region2, Seg2};
use cad_values::{Plane, Vec2, Vec3};
use solidcore_ops::prism;
use solidcore_ops::sweep::{join_profile_pieces, Curve};

use crate::curve2::{Segment, P2};
use crate::error::{Context, Error, Result};
use crate::vec3::{add, cross, scale, unit, P3};

/// 平面の座標系: (原点, x 軸, y 軸)。
pub type Frame = (P3, P3, P3);

/// 平面の座標の点 → ワールドの点。
pub fn to_world((origin, x, y): Frame, [u, v]: P2) -> P3 {
    add(origin, add(scale(x, u), scale(y, v)))
}

/// 要素を、solidcore の 2D の曲線にする（スプラインはベジェ 1 本ずつ）。
pub fn seg2(s: &Segment) -> Vec<Seg2> {
    let v = |[x, y]: P2| Vec2::new(x, y);
    match s {
        &Segment::Line(ax, ay, bx, by) => vec![Seg2::Line {
            a: v([ax, ay]),
            b: v([bx, by]),
        }],
        &Segment::Arc(cx, cy, radius, start, sweep) => vec![Seg2::Arc {
            center: v([cx, cy]),
            radius,
            start,
            sweep,
        }],
        Segment::Spline(points) => (0..bezier::count(points))
            .map(|i| Seg2::Cubic {
                p0: v(points[3 * i]),
                p1: v(points[3 * i + 1]),
                p2: v(points[3 * i + 2]),
                p3: v(points[3 * i + 3]),
            })
            .collect(),
    }
}

pub fn plane((origin, x, y): Frame) -> Plane {
    let v = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
    Plane {
        origin: v(origin),
        x: v(x),
        y: v(y),
    }
}

fn to_loop(segs: &[Segment]) -> Loop2 {
    Loop2 {
        segs: segs.iter().flat_map(seg2).collect(),
    }
}

/// 断面の領域（外形は反時計回り、穴は時計回り）。
pub fn region(outer: &[Segment], holes: &[Vec<Segment>]) -> Region2 {
    Region2 {
        outer: to_loop(outer),
        holes: holes.iter().map(|h| to_loop(h)).collect(),
    }
}

/// 輪郭どうしがこれ（mm）より近ければ、接しているかもしれないとみなす。
const CLEARANCE: f64 = 1e-3;

/// どの輪郭も自分と交わらず、輪郭どうしも離れているか。カーネルが判定できなければ `false`。
pub fn loops_apart(regions: &[(Vec<Segment>, Vec<Vec<Segment>>)]) -> bool {
    let loops: Vec<&[Segment]> = regions
        .iter()
        .flat_map(|(outer, holes)| std::iter::once(outer).chain(holes).map(Vec::as_slice))
        .collect();
    let curved = |s: &Segment| matches!(s, Segment::Spline(_));
    if loops.iter().any(|l| l.iter().any(curved)) {
        return lines_apart(&loops);
    }
    let loops: Vec<Loop2> = loops.into_iter().map(to_loop).collect();
    let simple = |lp: &Loop2| prism::loop_crosses_itself(lp, prism::EXTRUDE_TOLERANCE) == Some(false);
    let apart = |a: &Loop2, b: &Loop2| prism::loop_distance(a, b, CLEARANCE).is_some_and(|d| d > CLEARANCE);
    loops.iter().all(simple)
        && loops
            .iter()
            .enumerate()
            .all(|(i, a)| loops[i + 1..].iter().all(|b| apart(a, b)))
}

/// [`loops_apart`] を、弦の離れが `CLEARANCE` の半分以下の折れ線で確かめる（スプラインは solidcore の判定が
/// 答えないため）。
fn lines_apart(loops: &[&[Segment]]) -> bool {
    const SAG: f64 = CLEARANCE / 2.0;
    struct Chord {
        ends: [P2; 2],
        owner: usize,
        index: usize,
    }
    let mut chords = Vec::new();
    let mut sizes = Vec::new();
    for (owner, segs) in loops.iter().enumerate() {
        let mut index = 0;
        for seg in *segs {
            let n = match seg {
                Segment::Line(..) => 1,
                Segment::Arc(_, _, r, _, sweep) => {
                    let step = 2.0 * (1.0 - SAG / r.max(SAG)).acos();
                    (sweep.abs() / step).ceil().clamp(2.0, 2000.0) as usize
                }
                Segment::Spline(points) => {
                    bezier::count(points) * bezier::steps_for(points, SAG).clamp(2, 400)
                }
            };
            for i in 0..n {
                let ends = [i, i + 1].map(|k| seg.point_at(k as f64 / n as f64));
                chords.push(Chord { ends, owner, index });
                index += 1;
            }
        }
        sizes.push(index);
    }
    let low = |c: &Chord, k: usize| c.ends[0][k].min(c.ends[1][k]);
    let high = |c: &Chord, k: usize| c.ends[0][k].max(c.ends[1][k]);
    chords.sort_by(|a, b| low(a, 0).total_cmp(&low(b, 0)));
    const REACH: f64 = CLEARANCE + 2.0 * SAG;
    for (i, a) in chords.iter().enumerate() {
        let right = high(a, 0) + REACH;
        for b in chords[i + 1..].iter().take_while(|b| low(b, 0) <= right) {
            if low(b, 1) > high(a, 1) + REACH || low(a, 1) > high(b, 1) + REACH {
                continue;
            }
            if a.owner == b.owner {
                // 隣どうしは端でつながっている
                let gap = a.index.abs_diff(b.index);
                if gap > 1 && gap + 1 < sizes[a.owner] && crosses(a.ends, b.ends) {
                    return false;
                }
            } else if crosses(a.ends, b.ends) || gap_between(a.ends, b.ends) <= REACH {
                return false;
            }
        }
    }
    true
}

/// 線分どうしが交わるか（端が載っているだけでも交わるとみなす）。
fn crosses([a, b]: [P2; 2], [c, d]: [P2; 2]) -> bool {
    let turn = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    turn(a, b, c) * turn(a, b, d) <= 0.0 && turn(c, d, a) * turn(c, d, b) <= 0.0
}

/// 交わらない線分どうしの距離。
fn gap_between([a, b]: [P2; 2], [c, d]: [P2; 2]) -> f64 {
    let to = |p: P2, a: P2, b: P2| Segment::line(a, b).distance_to(p);
    [to(a, c, d), to(b, c, d), to(c, a, b), to(d, a, b)]
        .into_iter()
        .fold(f64::INFINITY, f64::min)
}

/// 輪郭の始まりと、穴・領域の並びを、断面を渡す順によらないようにそろえる。立体の面の順（まとまった面の名前が
/// 決まる）がこれで決まる。`extrude_planar_regions` と同じく、始点の x、y がいちばん小さい所から始め、その順に並べる。
pub fn in_order(regions: Vec<(Vec<Segment>, Vec<Vec<Segment>>)>) -> Vec<(Vec<Segment>, Vec<Vec<Segment>>)> {
    let by_corner = |a: &[Segment], b: &[Segment]| {
        let (a, b) = (first_corner(a).1, first_corner(b).1);
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
    };
    let turned = |mut segs: Vec<Segment>| {
        let first = first_corner(&segs).0;
        segs.rotate_left(first);
        segs
    };
    let mut out: Vec<_> = regions
        .into_iter()
        .map(|(outer, holes)| {
            let mut holes: Vec<_> = holes.into_iter().map(turned).collect();
            holes.sort_by(|a, b| by_corner(a, b));
            (turned(outer), holes)
        })
        .collect();
    out.sort_by(|a, b| by_corner(&a.0, &b.0));
    out
}

/// いちばん小さい始点（x、同じなら y）の要素の番号と、その点。円は左右の端の 2 点を始点とみなす。
fn first_corner(segs: &[Segment]) -> (usize, [f64; 2]) {
    let grid = |v: f64| (v / prism::EXTRUDE_TOLERANCE).round() + 0.0;
    segs.iter()
        .enumerate()
        .map(|(i, s)| {
            let [x, y] = match s {
                &Segment::Line(x, y, ..) => [x, y],
                &Segment::Arc(cx, cy, r, ..) if segs.len() == 1 => [cx - r, cy],
                &Segment::Arc(cx, cy, r, start, _) => [cx + r * start.cos(), cy + r * start.sin()],
                Segment::Spline(points) => points[0],
            };
            (i, [grid(x), grid(y)])
        })
        .min_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))
        .unwrap_or((0, [0.0; 2]))
}

/// 平面を法線の向きに `height` だけ動かしたもの、と単位法線。
pub fn raised((origin, x, y): Frame, height: f64) -> (Frame, P3) {
    let normal = unit(cross(x, y));
    ((add(origin, scale(normal, height)), x, y), normal)
}

/// 平面の上の要素の列を 3D の曲線の列にする。スプラインは 1 本にまとめる（側面が 1 枚になる）。
pub fn curves(frame: Frame, segs: &[Segment]) -> Result<Vec<Curve>> {
    let plane = plane(frame);
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let pieces: Vec<Curve> = seg2(seg)
            .iter()
            .map(|s| Curve::from_seg2(s, &plane).ok_or_else(|| Error::new("長さが 0 の線・円弧があります")))
            .collect::<Result<_>>()?;
        match seg {
            Segment::Spline(_) => out.push(join_profile_pieces(&pieces).context("スプライン")?),
            _ => out.extend(pieces),
        }
    }
    Ok(out)
}
