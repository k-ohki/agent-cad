//! ロフト。平行な平面にある断面を、並びの順につなぐ。
//!
//! 1. 全部の断面を 1 つの座標に移し、進む向きから見て反時計回りにそろえる（[`gather`]）
//! 2. 断面の角どうしを対応させ、どの断面も同じ数の要素の、同じ所から始まる輪にする（[`pair_up`]）
//! 3. 対応する要素の組から側面を 1 枚ずつ作り、最初と最後の断面でふたをする（[`Skin`]）

use std::sync::Arc;

use crate::error::{Error, Result};
use crate::geom::section::{is_simple, validate, Loop, Region, Segment, View};
use crate::geom::{Across, Chain, Lofted, Plane, Surface};
use crate::math::*;
use crate::op::extrude::lifted;
use crate::op::outline::{backward, forward, Made, Origin};
use crate::op::revolve::swept;
use crate::topo::{Draft, EdgeId, VertexId};

/// 断面 1 つ。
struct Section {
    height: f64,
    /// 共通の座標での輪
    outline: Loop,
    /// 要素ごとの、入力での番号
    from: Vec<usize>,
}

/// 断面（平面と、反時計回りの輪）を順につなぐ。`straight` なら隣どうしを直線で、でなければ全部をなめらかに通る面でつなぐ。
///
/// 側面の由来は、最初の断面の要素の番号で答える。
pub fn loft(sections: &[(Frame, Loop)], straight: bool) -> Result<Made> {
    let (frame, mut sections) = gather(sections)?;
    pair_up(&mut sections)?;
    let mut skin = Skin {
        frame,
        draft: Draft::default(),
        origins: vec![],
        rims: vec![],
        names: sections[0].from.clone(),
    };
    // まっすぐなら隣どうし、なめらかなら全部で 1 枚の側面。縁のエッジは、側面の端になる断面にだけ要る
    let spans: Vec<&[Section]> = match straight {
        true => sections.windows(2).collect(),
        false => vec![&sections],
    };
    skin.rim(&sections[0]);
    for span in spans {
        skin.rim(&span[span.len() - 1]);
        skin.walls(span)?;
    }
    skin.close(&sections)
}

/// 断面を、最初の平面の座標に移す。z は最初の断面から次の断面へ向ける。
fn gather(sections: &[(Frame, Loop)]) -> Result<(Frame, Vec<Section>)> {
    let [(first, _), (second, _), ..] = sections else {
        return Err(Error::Invalid("ロフトには、断面が 2 つ以上いります"));
    };
    let is_ahead = dot(sub(second.origin, first.origin), first.z) > 0.0;
    let frame = match is_ahead {
        true => *first,
        false => Frame::new(first.origin, first.x, scale(first.y, -1.0)),
    };
    let mut out: Vec<Section> = Vec::with_capacity(sections.len());
    for (plane, outline) in sections {
        let region = Region {
            outer: outline.clone(),
            holes: vec![],
        };
        validate(std::slice::from_ref(&region))?;
        if !is_simple(&[region]) {
            return Err(Error::Unsupported("自分と触れ合う断面のロフト"));
        }
        if norm(cross(plane.z, frame.z)) > 1e-9 {
            return Err(Error::Unsupported("平行でない断面のロフト"));
        }
        let [x, y, height] = frame.local(plane.origin);
        if out.last().is_some_and(|last| height < last.height + TOLERANCE) {
            return Err(Error::Unsupported("行き来する断面のロフト"));
        }
        let flat = |d: P3| [dot(d, frame.x), dot(d, frame.y)];
        let view = View {
            origin: [x, y],
            x: flat(plane.x),
            y: flat(plane.y),
        };
        let (outline, from) = view.outline(outline);
        out.push(Section {
            height,
            outline,
            from,
        });
    }
    Ok((frame, out))
}

/// 輪の真ん中（長さで重みを付けた平均）。
fn center(outline: &Loop) -> P2 {
    const PARTS: usize = 32;
    let on = |s: &Segment| -> Vec<P2> { (0..=PARTS).map(|k| s.point(k as f64 / PARTS as f64)).collect() };
    let (mut sum, mut length) = ([0.0; 2], 0.0);
    for w in outline
        .iter()
        .map(on)
        .flat_map(|p| p.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>())
    {
        let d = distance2(w[0], w[1]);
        sum = along2(along2(sum, w[0], d / 2.0), w[1], d / 2.0);
        length += d;
    }
    sum.map(|v| v / length)
}

/// 断面どうしの対応を付ける。
///
/// - 角の数が同じ: 真ん中から見た位置がいちばん近くなるように、始まりを回す
/// - 角の無い輪（円・閉じたスプライン）: 相手に角があれば、角と同じ向きの所で分ける。どれにも角が無ければ、始まりを、
///   1 つ前の輪の始まりと同じ向きの所へ移す（いちばん近い所にすると、大きさの違う楕円どうしの間で面がねじれる）
fn pair_up(sections: &mut [Section]) -> Result<()> {
    let is_ring = |s: &Section| s.outline.len() == 1;
    let Some(first) = sections.iter().position(|s| !is_ring(s)) else {
        for k in 1..sections.len() {
            let start = seen(&sections[k - 1])[0];
            let own = &mut sections[k];
            let t = toward(&own.outline[0], center(&own.outline), start).ok_or(HIDDEN)?;
            own.outline = vec![turned(&own.outline[0], t)];
        }
        return Ok(());
    };
    // 角のある最初の断面から、前と後ろへ順にそろえる
    let order = (first + 1..sections.len()).map(|k| (k - 1, k));
    for (known, k) in order.chain((0..first).rev().map(|k| (k + 1, k))) {
        let corners = seen(&sections[known]);
        let own = &mut sections[k];
        if own.outline.len() == 1 {
            divide(own, &corners)?;
        }
        if own.outline.len() != corners.len() {
            return Err(Error::Unsupported("角の数が違う断面のロフト"));
        }
        let n = corners.len();
        let mine = seen(own);
        let apart = |turn: usize| -> f64 {
            let gap = |i: usize| distance2(corners[i], mine[(i + turn) % n]).powi(2);
            (0..n).map(gap).sum()
        };
        let turn = (0..n).min_by(|&a, &b| apart(a).total_cmp(&apart(b))).unwrap_or(0);
        own.outline.rotate_left(turn);
        own.from.rotate_left(turn);
    }
    Ok(())
}

/// 要素の始まりの、断面の真ん中から見た位置。
fn seen(section: &Section) -> Vec<P2> {
    let middle = center(&section.outline);
    let start = |s: &Segment| sub2(s.point(0.0), middle);
    section.outline.iter().map(start).collect()
}

/// 1 周する要素の上で、`to` にいちばん近い所（0〜1）。
fn nearest(ring: &Segment, to: P2) -> f64 {
    match ring {
        &Segment::Arc {
            center, start, sweep, ..
        } => {
            let d = sub2(to, center);
            ((d[1].atan2(d[0]) - start) / sweep).rem_euclid(1.0)
        }
        Segment::Spline(chain) => chain.parameter(to) / chain.span(),
        Segment::Line { .. } => 0.0,
    }
}

/// 始まりを t の所へ移した、1 周する要素。
fn turned(ring: &Segment, t: f64) -> Segment {
    match ring {
        &Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => Segment::Arc {
            center,
            radius,
            start: start + sweep * t,
            sweep,
        },
        Segment::Spline(chain)
            if t * chain.length() > TOLERANCE && (1.0 - t) * chain.length() > TOLERANCE =>
        {
            let at = t * chain.span();
            let mut points = chain.part(at, chain.span()).points().to_vec();
            points.extend(&chain.part(0.0, at).points()[1..]);
            // 移した始まりと終わりを、ぴったり同じ点にする
            points[0] = points[points.len() - 1];
            Segment::Spline(Chain::new(points))
        }
        _ => ring.clone(),
    }
}

const HIDDEN: Error = Error::Unsupported("真ん中から見通せない断面のロフト");

/// 1 周する要素の上で、`middle` から見て `d` の向きにある所（0〜1）。
fn toward(ring: &Segment, middle: P2, d: P2) -> Option<f64> {
    const STEPS: usize = 256;
    let side = |t: f64| cross2(d, sub2(ring.point(t), middle));
    let ahead = |t: f64| dot2(d, sub2(ring.point(t), middle)) > 0.0;
    let step = |k: usize| k as f64 / STEPS as f64;
    let k = (0..STEPS).find(|&k| side(step(k)) <= 0.0 && side(step(k + 1)) > 0.0 && ahead(step(k)))?;
    Some(bisect(side, step(k), step(k + 1), true))
}

/// 1 周する輪を、真ん中から見て `corners` と同じ向きの所で分ける。
fn divide(section: &mut Section, corners: &[P2]) -> Result<()> {
    let ring = section.outline[0].clone();
    let middle = center(&section.outline);
    let stops: Option<Vec<f64>> = corners.iter().map(|&c| toward(&ring, middle, c)).collect();
    let stops = stops.ok_or(HIDDEN)?;
    let n = stops.len();
    let part = |i: usize| -> Result<Segment> {
        let width = (stops[(i + 1) % n] - stops[i]).rem_euclid(1.0);
        if width < 1e-6 {
            return Err(Error::Unsupported("角の近すぎる断面のロフト"));
        }
        Ok(match turned(&ring, stops[i]) {
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => Segment::Arc {
                center,
                radius,
                start,
                sweep: sweep * width,
            },
            Segment::Spline(chain) => {
                // 分けた所からの割合は、始まりを移したあとの列で測り直す
                let end = nearest(&Segment::Spline(chain.clone()), ring.point(stops[(i + 1) % n]));
                Segment::Spline(chain.part(0.0, end * chain.span()))
            }
            line => line,
        })
    };
    let outline: Vec<Segment> = (0..n).map(part).collect::<Result<_>>()?;
    section.outline = outline;
    section.from = vec![section.from[0]; n];
    Ok(())
}

/// 断面を次の断面へつなぐ道のり（全体を 1 とした割合の平均）。面のどこを通っても、同じくらいの速さで進むようにする。
fn steps(sections: &[Section]) -> Vec<f64> {
    const PARTS: usize = 24;
    let on = |s: &Section| -> Vec<P3> {
        let along = |c: &Segment| {
            (0..PARTS)
                .map(|k| c.point(k as f64 / PARTS as f64))
                .collect::<Vec<_>>()
        };
        let lift = |p: P2| [p[0], p[1], s.height];
        s.outline.iter().flat_map(along).map(lift).collect()
    };
    let rows: Vec<Vec<P3>> = sections.iter().map(on).collect();
    let mut out = vec![0.0; sections.len() - 1];
    for i in 0..rows[0].len() {
        let gaps: Vec<f64> = rows.windows(2).map(|w| distance(w[0][i], w[1][i])).collect();
        let whole: f64 = gaps.iter().sum();
        out.iter_mut().zip(gaps).for_each(|(o, g)| *o += g / whole);
    }
    out
}

/// 組み立て中の立体。
struct Skin {
    frame: Frame,
    draft: Draft,
    origins: Vec<Origin>,
    /// 側面の端になる断面ごとの、角とエッジ
    rims: Vec<(Vec<VertexId>, Vec<EdgeId>)>,
    /// 要素ごとの、最初の断面での番号
    names: Vec<usize>,
}

impl Skin {
    /// 断面の縁。
    fn rim(&mut self, section: &Section) {
        let (frame, z, n) = (self.frame, section.height, section.outline.len());
        let corners: Vec<VertexId> = section
            .outline
            .iter()
            .map(|s| self.draft.vertex(frame.point(s.point(0.0), z)))
            .collect();
        let edges = section.outline.iter().enumerate().map(|(i, s)| {
            let (curve, range) = lifted(&frame, s, z);
            self.draft.edge(curve, range, [corners[i], corners[(i + 1) % n]])
        });
        let edges = edges.collect();
        self.rims.push((corners, edges));
    }

    /// 最後に作った 2 つの縁の間の側面。
    fn walls(&mut self, part: &[Section]) -> Result<()> {
        let heights: Vec<f64> = part.iter().map(|s| s.height).collect();
        let across = Arc::new(Across::new(&heights, &steps(part)));
        let n = part[0].outline.len();
        let column = |i: usize| -> Vec<&Segment> { part.iter().map(|s| &s.outline[i]).collect() };
        let lofted: Vec<Lofted> = (0..n)
            .map(|i| Lofted::new(self.frame, &column(i), across.clone()))
            .collect();
        if !stays_apart(&lofted) {
            return Err(Error::Unsupported("側面が自分と交わるロフト"));
        }
        let [.., (bottom, below), (top, above)] = self.rims.as_slice() else {
            unreachable!("側面の前に、両端の縁を作る");
        };
        let posts: Vec<EdgeId> = match n {
            1 => vec![], // 角が無いので、継ぎ目も無い
            _ => (0..n)
                .map(|i| {
                    let (curve, range) = lofted[i].rail(0.0);
                    self.draft.edge(curve, range, [bottom[i], top[i]])
                })
                .collect(),
        };
        for (i, wall) in lofted.into_iter().enumerate() {
            let loops = match posts.as_slice() {
                [] => vec![vec![forward(below[i])], vec![backward(above[i])]],
                posts => vec![vec![
                    forward(below[i]),
                    forward(posts[(i + 1) % n]),
                    backward(above[i]),
                    backward(posts[i]),
                ]],
            };
            let (surface, flipped) =
                plain(&self.frame, &column(i), &heights).unwrap_or((Surface::Lofted(wall), false));
            self.draft.face(surface, flipped, loops);
            self.origins.push(Origin::Side {
                region: 0,
                outline: 0,
                segment: self.names[i],
            });
        }
        Ok(())
    }

    /// 両端のふた。
    fn close(mut self, sections: &[Section]) -> Result<Made> {
        let (first, last) = (&self.rims[0].1, &self.rims[self.rims.len() - 1].1);
        let bottom = first.iter().rev().map(|&e| backward(e)).collect();
        let top = last.iter().map(|&e| forward(e)).collect();
        let f = &self.frame;
        let below = Frame::new(f.origin, f.x, scale(f.y, -1.0));
        let above = f.moved_to(f.point([0.0; 2], sections[sections.len() - 1].height));
        self.draft.face(Surface::Plane(Plane(below)), false, vec![bottom]);
        self.draft.face(Surface::Plane(Plane(above)), false, vec![top]);
        self.origins
            .extend([Origin::Bottom { region: 0 }, Origin::Top { region: 0 }]);
        Ok((self.draft.finish()?, self.origins))
    }
}

/// 側面が、平面・円筒・円すいになるなら、その曲面と、裏返しか。式のある曲面のほうが、ほかの面との交わりが確かに求まる。
fn plain(frame: &Frame, column: &[&Segment], heights: &[f64]) -> Option<(Surface, bool)> {
    let ends = |s: &Segment, z: f64| [0.0, 1.0].map(|t| frame.point(s.point(t), z));
    let is_line = |s: &&Segment| matches!(s, Segment::Line { .. });
    if column.iter().all(is_line) {
        let points: Vec<P3> = column
            .iter()
            .zip(heights)
            .flat_map(|(s, &z)| ends(s, z))
            .collect();
        let side = unit(sub(points[1], points[0]));
        let up = sub(points[points.len() - 2], points[0]);
        let plane = Plane(Frame::new(points[0], side, unit(along(up, side, -dot(up, side)))));
        let n = plane.0.z;
        let is_flat = points
            .iter()
            .all(|&p| dot(sub(p, points[0]), n).abs() < 0.1 * TOLERANCE);
        return is_flat.then_some((Surface::Plane(plane), false));
    }
    let (&[a, b], &[low, high]) = (column, heights) else {
        return None;
    };
    match (a, b) {
        (
            &Segment::Arc {
                center: c,
                radius: r,
                start: s,
                sweep,
            },
            &Segment::Arc {
                center: d,
                radius: q,
                start: t,
                sweep: turn,
            },
        ) if distance2(c, d) < 1e-9 && (s - t).abs() + (sweep - turn).abs() < 1e-12 => {
            let axis = frame.moved_to(frame.point(c, 0.0));
            let slant = Segment::Line {
                start: [r, low],
                end: [q, high],
            };
            let (surface, flipped) = swept(&axis, &slant);
            Some((surface, flipped != (sweep < 0.0)))
        }
        _ => None,
    }
}

/// どの高さの切り口も自分と交わらず、途中で裏返りもしないか。
///
/// 間のあいた断面をなめらかにつなぐと、行き過ぎて大きさが 0 を通り越すことがある。その先の切り口は半回転した形なので、1 つだけ
/// 見ても分からない。すぐ下の切り口と、真ん中から見た向きを比べる。
fn stays_apart(walls: &[Lofted]) -> bool {
    let rows: Vec<Vec<&[P3]>> = walls.iter().map(|w| w.outlines().collect()).collect();
    let slice = |k: usize| -> Vec<P2> {
        let own = rows.iter().flat_map(|r| r[k][..r[k].len() - 1].iter());
        own.map(|&p| walls[0].flat(p)).collect()
    };
    let slices: Vec<Vec<P2>> = (0..rows[0].len()).map(slice).collect();
    let from_middle = |points: &[P2]| -> Vec<P2> {
        let sum = points.iter().fold([0.0; 2], |sum, &p| along2(sum, p, 1.0));
        let middle = sum.map(|v| v / points.len() as f64);
        points.iter().map(|&p| sub2(p, middle)).collect()
    };
    let keeps_facing = |w: &[Vec<P2>]| {
        let (below, above) = (from_middle(&w[0]), from_middle(&w[1]));
        below.iter().zip(&above).map(|(&a, &b)| dot2(a, b)).sum::<f64>() > 0.0
    };
    slices.windows(2).all(keeps_facing) && !slices.iter().any(|s| is_tangled(s))
}

/// 折れ線の輪が、自分と交わるか。
fn is_tangled(points: &[P2]) -> bool {
    let n = points.len();
    let turn = |a: P2, b: P2, c: P2| cross2(sub2(b, a), sub2(c, a));
    let span = |i: usize| {
        let (p, q) = (points[i], points[(i + 1) % n]);
        (p[0].min(q[0]), p[0].max(q[0]))
    };
    // 左の端の順に並べ、横に重なる組だけを調べる
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| span(i).0.total_cmp(&span(j).0));
    order.iter().enumerate().any(|(k, &i)| {
        let right = span(i).1;
        let beside = order[k + 1..].iter().take_while(|&&j| span(j).0 <= right);
        beside.copied().any(|j| {
            if (i + 1) % n == j || (j + 1) % n == i {
                return false;
            }
            let (a, b, c, d) = (points[i], points[(i + 1) % n], points[j], points[(j + 1) % n]);
            turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
        })
    })
}
