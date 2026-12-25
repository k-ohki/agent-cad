//! ファイルの線と点を、両側の曲面にきちんと乗せ直す。
//!
//! ほかのソフトの許容誤差は、このカーネルよりずっと粗いことがある（1e-3 mm など）。ファイルの曲線をそのまま使うと、面から
//! 浮いた線になり、後の演算がうまくいかない。そこで、ファイルの曲線は道案内とだけ考え、線は両側の曲面から求め直す。
//!
//! 曲面どうしが接する縁（丸めの端など）だけは、交線として解けないので、ファイルの曲線が許容誤差の中にあるときに限って使う。

use std::f64::consts::TAU;

use crate::error::{Error, Result};
use crate::geom::bspline::Strip;
use crate::geom::meet::{known, Meet, Near};
use crate::geom::{fit, Curve, Free, Surface, Traced};
use crate::math::*;

/// ファイルの線と、求め直した線の離れの上限（mm）。これより粗いファイルは、どの線のことか決められない。
const COARSE: f64 = 0.02;

const LOOSE: Error = Error::Unsupported("線が面から離れている（精度の粗い）ファイル");

/// ファイルの曲線の、使う部分。
#[derive(Clone, Debug)]
pub struct Guide {
    pub curve: Curve,
    pub range: (f64, f64),
}

impl Guide {
    /// a から b へ。`forward` は、曲線の進む向きと同じか。
    pub fn new(curve: Curve, [a, b]: [P3; 2], is_closed: bool, forward: bool) -> Guide {
        let range = match (&curve, curve.is_periodic()) {
            (Curve::Line { .. }, _) => (curve.parameter(a), curve.parameter(b)),
            (_, true) => {
                let from = curve.parameter(a);
                let ahead = (curve.parameter(b) - from).rem_euclid(TAU);
                let ahead = match (is_closed, forward) {
                    (true, true) => TAU,
                    (true, false) => -TAU,
                    (false, true) => ahead,
                    (false, false) => ahead - TAU,
                };
                (from, from + ahead)
            }
            (_, false) => {
                let end = |p: P3, other: f64| {
                    // 始まりと終わりが同じ点の、角のある曲線
                    let returns = distance(curve.point(0.0), curve.point(TAU)) < COARSE;
                    match returns && distance(curve.point(0.0), p) < COARSE {
                        true => other,
                        false => curve.parameter(p),
                    }
                };
                match forward {
                    true => (end(a, 0.0), end(b, TAU)),
                    false => (end(a, TAU), end(b, 0.0)),
                }
            }
        };
        Guide { curve, range }
    }

    pub fn point(&self, s: f64) -> P3 {
        self.curve.point(self.range.0 + (self.range.1 - self.range.0) * s)
    }

    /// 進む向きの単位ベクトル（s = 0 か 1）。
    pub fn heading(&self, s: f64) -> P3 {
        let (from, to) = self.range;
        unit(scale(
            self.curve.velocity(from + (to - from) * s),
            (to - from).signum(),
        ))
    }

    pub fn reversed(&self) -> Guide {
        Guide {
            curve: self.curve.clone(),
            range: (self.range.1, self.range.0),
        }
    }

    fn is_conic(&self) -> bool {
        matches!(self.curve, Curve::Line { .. } | Curve::Ellipse { .. })
    }

    /// 向きが少しずつしか変わらない点の列。
    pub fn path(&self) -> Vec<P3> {
        /// 点と点の間で変わってよい向き（rad）
        const BEND: f64 = 0.12;
        let (from, to) = self.range;
        if matches!(self.curve, Curve::Line { .. }) {
            return (0..=4).map(|k| self.point(f64::from(k) / 4.0)).collect();
        }
        // 細かく見て、向きが変わった所だけを残す（細かく分かれすぎた曲線が多い）
        let mut fine: Vec<(P3, P3)> = Vec::new();
        for (a, b) in self.curve.pieces(self.range) {
            let own = (48.0 * ((b - a) / (to - from)).abs()).ceil().max(2.0) as u32;
            fine.extend((0..own).map(|k| self.curve.passing(a + (b - a) * f64::from(k) / f64::from(own))));
        }
        fine.push(self.curve.passing(to));
        let long: f64 = fine.windows(2).map(|w| distance(w[0].0, w[1].0)).sum();
        let mut out = vec![fine[0].0];
        let (mut heading, mut gone) = (unit(fine[0].1), 0.0);
        for w in fine.windows(2) {
            gone += distance(w[0].0, w[1].0);
            let d = unit(w[1].1);
            if gone > long / 12.0 || gone > 1e-3 * long && dot(d, heading) < BEND.cos() {
                out.push(w[1].0);
                (heading, gone) = (d, 0.0);
            }
        }
        if gone > 0.0 {
            out.push(fine[fine.len() - 1].0);
        }
        out
    }
}

/// p を、集まる曲面すべての上へ、いちばん小さく動かす。
pub fn settled(surfaces: &[&Surface], p: P3) -> Result<P3> {
    let off = |p: P3| surfaces.iter().map(|s| s.height(p).abs()).fold(0.0, f64::max);
    // もう乗っている点は動かさない。曲面が接する所では、わずかな離れを消すために、横へ大きく動いてしまう
    if off(p) < 0.5 * TOLERANCE {
        return Ok(p);
    }
    let mut q = p;
    for _ in 0..60 {
        if off(q) < 1e-11 {
            break;
        }
        // 法線の張る向きだけに動く最小二乗解。わずかな重しで、接する曲面でも式が解けるようにする
        let (mut m, mut r) = ([[0.0; 3]; 3], [0.0; 3]);
        for s in surfaces {
            let (h, n) = s.near(q);
            for i in 0..3 {
                r[i] -= h * n[i];
                (0..3).for_each(|j| m[i][j] += n[i] * n[j]);
            }
        }
        (0..3).for_each(|i| m[i][i] += 1e-9);
        let [a, b, c] = m;
        let volume = dot(a, cross(b, c));
        let step = scale(
            add(
                add(scale(cross(b, c), r[0]), scale(cross(c, a), r[1])),
                scale(cross(a, b), r[2]),
            ),
            1.0 / volume,
        );
        if !step.iter().all(|v| v.is_finite()) {
            break;
        }
        q = add(q, step);
        if norm(step) < 1e-14 {
            break;
        }
    }
    if off(p) < 5.0 * TOLERANCE {
        // ほとんど乗っている点は、許される所まで来たら止める（曲面が接する所で、横へ大きく動かさない）
        let (mut from, mut to) = (0.0, 1.0);
        for _ in 0..20 {
            let middle = (from + to) / 2.0;
            let fits = off(along(p, sub(q, p), middle)) < 0.5 * TOLERANCE;
            if fits {
                to = middle
            } else {
                from = middle
            }
        }
        q = along(p, sub(q, p), to);
    }
    let moved = distance(p, q);
    if moved < COARSE && off(q) < 0.5 * TOLERANCE {
        return Ok(q);
    }
    if off(p) < TOLERANCE {
        Ok(p)
    } else {
        Err(LOOSE)
    }
}

/// 2 つの曲面が、線に沿って確かに交わっているか（接していないか）。端では接していてもよい。
pub fn is_crossing([a, b]: [&Surface; 2], guides: &[Guide]) -> bool {
    let inner = guides
        .iter()
        .flat_map(|g| [0.12, 0.37, 0.5, 0.71, 0.9].map(|s| g.point(s)));
    inner
        .into_iter()
        .all(|p| norm(cross(a.normal(p), b.normal(p))) > 1e-3)
}

/// 2 つの曲面の交わりが式で求まり、`guides` が全部その 1 本の線の上にあるか。
pub fn is_one_line([a, b]: [&Surface; 2], guides: &[Guide], near: Near) -> bool {
    let Ok(Some(Meet::Along(curves))) = known(a, b, near) else {
        return false;
    };
    let points: Vec<P3> = guides.iter().flat_map(Guide::path).collect();
    let is_on = |c: &Curve| {
        let off = |&p: &P3| distance(c.point(c.parameter(p)), p);
        points.iter().all(|p| off(p) < slack(near))
    };
    curves.iter().any(is_on)
}

/// ファイルの線と、求め直した線の離れの上限。小さな立体では、別の線と取り違えないように狭める。
fn slack(near: Near) -> f64 {
    COARSE.min(0.05 * near.reach)
}

/// 2 つの曲面の間のエッジの曲線と範囲。`ends` は、もう乗せ直した両端。
pub fn edge(
    surfaces: [&Surface; 2],
    guides: &[Guide],
    ends: [P3; 2],
    near: Near,
) -> Result<(Curve, (f64, f64))> {
    let path = || guides.iter().flat_map(|g| g.path()).collect::<Vec<P3>>();
    let off = |p: P3| surfaces.iter().map(|s| s.height(p).abs()).fold(0.0, f64::max);
    let is_closed = distance(ends[0], ends[1]) < TOLERANCE && {
        let long: f64 = path().windows(2).map(|w| distance(w[0], w[1])).sum();
        long > 10.0 * TOLERANCE
    };
    let ranged = |curve: Curve| {
        let range = range_of(&curve, guides, ends, is_closed);
        (curve, range)
    };
    let first = &guides[0];
    let reaches = |curve: &Curve| {
        ends.iter()
            .all(|&p| distance(curve.point(curve.parameter(p)), p) < TOLERANCE)
    };
    let is_one = guides.iter().all(|g| g.curve.same(&first.curve));
    if first.is_conic()
        && is_one
        && reaches(&first.curve)
        && path().into_iter().all(|p| off(p) < 0.1 * TOLERANCE)
    {
        return Ok(ranged(first.curve.clone()));
    }
    // 式で求まる組
    let path = path();
    let slack = slack(near);
    if let Ok(Some(Meet::Along(curves))) = known(surfaces[0], surfaces[1], near) {
        let away = |c: &Curve| {
            path.iter()
                .map(|&p| distance(c.point(c.parameter(p)), p))
                .fold(0.0, f64::max)
        };
        let best = curves
            .into_iter()
            .map(|c| (away(&c), c))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, curve)) = best.filter(|(d, c)| *d < slack && reaches(c)) {
            return Ok(ranged(curve));
        }
    }
    // 端で曲面が接する線は、そこで解き直しの精度が落ちる。ファイルの線が十分に近ければ、そのまま使う
    let touches = |p: &P3| norm(cross(surfaces[0].normal(*p), surfaces[1].normal(*p))) < 1e-4;
    if let [only] = guides {
        let is_close = || path.iter().all(|&p| off(p) < 0.2 * TOLERANCE);
        if ends.iter().any(touches) && reaches(&only.curve) && is_close() {
            return Ok(ranged(only.curve.clone()));
        }
    }
    if is_crossing(surfaces, guides) {
        let own = surfaces.map(Surface::clone);
        if let Some(curve) = Traced::through(&own, &path, ends, is_closed, slack) {
            let curve = Curve::Traced(Box::new(curve));
            let range = match is_closed {
                true => range_of(&curve, guides, ends, true),
                false => (0.0, TAU),
            };
            return Ok((curve, range));
        }
    }
    // 接する縁。ファイルの線を信じる
    if path.iter().any(|&p| off(p) > TOLERANCE) || guides.len() > 1 {
        return laid(surfaces, guides, ends);
    }
    let only = first;
    if reaches(&only.curve) {
        return Ok(ranged(only.curve.clone()));
    }
    let range = range_of(&only.curve, guides, ends, is_closed);
    let curve = nudged(&only.curve, range, ends)?;
    match (0..=8).all(|k| off(curve.point(TAU * f64::from(k) / 8.0)) < TOLERANCE) {
        true => Ok((curve, (0.0, TAU))),
        false => Err(LOOSE),
    }
}

/// 少し浮いた線を、両側の曲面に寄せて引き直す。
///
/// 接する 2 つの曲面は交線が決まらないが、線の近くには、どちらからも許容誤差の中に収まる所がある。そこへ点を寄せて、なめらかにつなぐ。
fn laid(surfaces: [&Surface; 2], guides: &[Guide], ends: [P3; 2]) -> Result<(Curve, (f64, f64))> {
    const MOST: usize = 256;
    let mut parts = 8;
    while parts <= MOST {
        let mut points = vec![ends[0]];
        for g in guides {
            let inner = (1..=parts).map(|k| settled(&surfaces, g.point(k as f64 / parts as f64)));
            points.extend(inner.collect::<Result<Vec<P3>>>()?);
        }
        let last = points.len() - 1;
        points[last] = ends[1];
        // 進む向きは、両隣の点を通る放物線の接線
        let gap = |i: usize| distance(points[i], points[i + 1]).max(1e-300);
        let chord = |i: usize| scale(sub(points[i + 1], points[i]), 1.0 / gap(i));
        let is_closed = distance(ends[0], ends[1]) < TOLERANCE;
        let heading = |i: usize| {
            let (before, after) = match i {
                0 if is_closed => (last - 1, 0),
                0 => (0, 1),
                i if i == last && is_closed => (last - 1, 0),
                i if i == last => (last - 2, last - 1),
                i => (i - 1, i),
            };
            let (a, b) = (gap(before), gap(after));
            let (p, q) = (chord(before), chord(after));
            let middle = scale(add(scale(p, b), scale(q, a)), 1.0 / (a + b));
            match i {
                0 if !is_closed => unit(sub(scale(p, 2.0), middle)),
                i if i == last && !is_closed => unit(sub(scale(q, 2.0), middle)),
                _ => unit(middle),
            }
        };
        let (mut control, mut starts) = (vec![points[0]], vec![0.0]);
        for i in 0..last {
            let third = gap(i) / 3.0;
            control.extend([
                along(points[i], heading(i), third),
                along(points[i + 1], heading(i + 1), -third),
                points[i + 1],
            ]);
            starts.push(starts[i] + gap(i));
        }
        let curve = Free::new(Strip::of_cubics(&control, &starts));
        let fits = |p: P3| surfaces.iter().all(|s| s.height(p).abs() < 0.9 * TOLERANCE);
        if (0..4 * last).all(|k| fits(curve.passing(TAU * (k as f64 + 0.5) / (4 * last) as f64).0)) {
            return Ok((Curve::Free(Box::new(curve)), (0.0, TAU)));
        }
        parts *= 2;
    }
    Err(LOOSE)
}

/// 両端が `ends` に届くように、曲線を少しだけずらす。ずれは、線に沿ってならす。
fn nudged(curve: &Curve, range: (f64, f64), ends: [P3; 2]) -> Result<Curve> {
    let gaps = [(range.0, ends[0]), (range.1, ends[1])].map(|(t, p)| sub(p, curve.point(t)));
    if gaps.iter().any(|&g| norm(g) > COARSE) {
        return Err(LOOSE);
    }
    let mut strip = fit::strip(curve, range)?;
    let last = (strip.points.len() - 1) as f64;
    for (i, p) in strip.points.iter_mut().enumerate() {
        let s = i as f64 / last;
        (0..3).for_each(|k| p[k] += p[3] * ((1.0 - s) * gaps[0][k] + s * gaps[1][k]));
    }
    Ok(Curve::Free(Box::new(Free::new(strip))))
}

/// 端から端まで、道案内と同じ側を通る範囲。
fn range_of(curve: &Curve, guides: &[Guide], [a, b]: [P3; 2], is_closed: bool) -> (f64, f64) {
    let (from, to) = (curve.parameter(a), curve.parameter(b));
    if !curve.is_periodic() {
        let head = guides[0].point(0.1);
        return match is_closed {
            // 始まりと終わりが同じ点の、角のある曲線
            true if curve.parameter(head) < TAU / 2.0 => (0.0, TAU),
            true => (TAU, 0.0),
            false => (from, to),
        };
    }
    // 途中の点が、a から b まで進む間にあるか
    let ahead = |p: P3| (curve.parameter(p) - from).rem_euclid(TAU);
    if is_closed {
        let forward = ahead(guides[0].point(if guides.len() > 1 { 0.5 } else { 0.1 })) < TAU / 2.0;
        return (from, if forward { from + TAU } else { from - TAU });
    }
    let lap = (to - from).rem_euclid(TAU);
    let middle = guides[guides.len() / 2].point(if guides.len() % 2 == 1 { 0.5 } else { 0.0 });
    match ahead(middle) < lap {
        true => (from, from + lap),
        false => (from, from + lap - TAU),
    }
}
