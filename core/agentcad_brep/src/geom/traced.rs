//! 2 つの曲面の両方に乗る線。円や楕円のような式が無い交線は、これで表す。
//!
//! 目印の点（節）の列を持つが、間を補間するのではない。節と節の間の点は、弦に直角な平面と 2 つの曲面の 3 つが交わる点を
//! そのつど解いて求める。だから、節の数によらず、どの点も本当に両方の曲面の上にある。
//!
//! 曲面のことは、高さと法線しか知らない。種類の組ごとの公式が要らないので、曲面が増えてもこのファイルは変わらない。
//!
//! 2 つの曲面が 1 点で接する所では、交線が X の形に交差する（同じ太さの丸棒を直角に組んだときなど）。その点を「くびれ」と
//! 呼び、線はそこで終わりにする。4 本の線の端が集まるので、使う側には、ふつうの線の端と同じに見える。

use std::f64::consts::TAU;

use super::{Crossings, Curve, Surface};
use crate::error::{Error, Result};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Traced {
    surfaces: [Surface; 2],
    /// 曲線の上の点。閉じた線では、最後の点の次は最初の点
    knots: Vec<P3>,
    closed: bool,
    /// 始まりと終わりが、くびれか
    pinched: [bool; 2],
}

impl Traced {
    pub fn surfaces(&self) -> &[Surface; 2] {
        &self.surfaces
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// 線の端になっている、くびれの点。
    pub fn pinches(&self) -> impl Iterator<Item = P3> + '_ {
        let ends = [self.knots[0], self.knots[self.knots.len() - 1]];
        ends.into_iter().zip(self.pinched).filter(|e| e.1).map(|e| e.0)
    }

    fn spans(&self) -> usize {
        self.knots.len() - usize::from(!self.closed)
    }

    /// 節のパラメータ。全体で 0〜2π。
    pub fn stops(&self) -> impl Iterator<Item = f64> + '_ {
        (0..=self.spans()).map(|i| TAU * i as f64 / self.spans() as f64)
    }

    fn knot(&self, i: usize) -> P3 {
        self.knots[i % self.knots.len()]
    }

    /// パラメータの入る区間と、その中の割合。
    fn within(&self, t: f64) -> (usize, f64) {
        let n = self.spans();
        let x = t / TAU * n as f64;
        let x = if self.closed { x.rem_euclid(n as f64) } else { x };
        let i = (x.floor().max(0.0) as usize).min(n - 1);
        (i, x - i as f64)
    }

    /// くびれに着く最後の区間か。ごく短いので、まっすぐとみなす（2 つの曲面がほとんど平行で、交点を解けない）。
    fn is_straight(&self, span: usize) -> bool {
        self.pinched[0] && span == 0 || self.pinched[1] && span + 1 == self.spans()
    }

    pub fn point(&self, t: f64) -> P3 {
        let (i, s) = self.within(t);
        let (a, b) = (self.knot(i), self.knot(i + 1));
        let chord = sub(b, a);
        let guess = along(a, chord, s);
        if self.is_straight(i) {
            return guess;
        }
        settle(&self.surfaces, guess, unit(chord)).unwrap_or(guess)
    }

    pub fn velocity(&self, t: f64) -> P3 {
        let (i, _) = self.within(t);
        let chord = scale(sub(self.knot(i + 1), self.knot(i)), self.spans() as f64 / TAU);
        if self.is_straight(i) {
            return chord;
        }
        let tangent = tangent(&self.surfaces, self.point(t));
        // 弦の向きに測った速さは一定
        match dot(tangent, chord) {
            d if d.abs() < 1e-12 * dot(chord, chord) => chord,
            d => scale(tangent, dot(chord, chord) / d),
        }
    }

    pub fn parameter(&self, p: P3) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        for i in 0..self.spans() {
            let (a, b) = (self.knot(i), self.knot(i + 1));
            let chord = sub(b, a);
            let raw = dot(sub(p, a), chord) / dot(chord, chord);
            let s = raw.clamp(0.0, 1.0);
            let off = distance(along(a, chord, s), p);
            if off < best.0 {
                best = (off, i as f64 + s);
            }
        }
        let t = best.1 / self.spans() as f64 * TAU;
        if self.closed {
            super::curve::wrap(t)
        } else {
            t
        }
    }

    pub fn describe(&self) -> String {
        let [a, b] = &self.surfaces;
        format!("{} ∩ {}", a.describe(), b.describe())
    }
}

/// 交線の向き（2 つの法線の両方に直角）。長さは、面の交わる角の正弦。
fn tangent([a, b]: &[Surface; 2], p: P3) -> P3 {
    cross(a.normal(p), b.normal(p))
}

/// p を通って `across` に直角な平面の上の、両方の曲面に乗る点。
fn settle(surfaces: &[Surface; 2], guess: P3, across: P3) -> Option<P3> {
    let mut p = guess;
    for _ in 0..30 {
        let [(g, m), (h, n)] = [&surfaces[0], &surfaces[1]].map(|s| (s.height(p), s.normal(p)));
        let k = dot(sub(p, guess), across);
        // m·d = −g, n·d = −h, across·d = −k
        let (mn, na, am) = (cross(m, n), cross(n, across), cross(across, m));
        let volume = dot(mn, across);
        if volume.abs() < 1e-9 {
            return None;
        }
        let step = scale(
            add(add(scale(na, -g), scale(am, -h)), scale(mn, -k)),
            1.0 / volume,
        );
        p = add(p, step);
        if norm(step) < 1e-12 * (1.0 + norm(sub(p, guess))) {
            return Some(p);
        }
    }
    let off = surfaces.iter().map(|s| s.height(p).abs()).fold(0.0, f64::max);
    (off < TOLERANCE * 1e-2).then_some(p)
}

/// 2 つの曲面の交線を、箱 (`center`, `reach`) の中で全部追う。
///
/// `lines` は片方の曲面の上に張った網の線。もう片方の曲面を通る点が、追い始めの種になる。
pub fn trace(a: &Surface, b: &Surface, lines: &[Curve], center: P3, reach: f64) -> Result<Vec<Curve>> {
    let surfaces = [a.clone(), b.clone()];
    let mut found: Vec<Traced> = Vec::new();
    for line in lines {
        let Crossings::At(at) = b.crossings(line) else {
            continue;
        };
        let mut seeds: Vec<P3> = at.into_iter().map(|t| line.point(t)).collect();
        seeds.retain(|&p| distance(p, center) <= reach && a.height(p).abs() <= TOLERANCE);
        while let Some(p) = seeds.pop() {
            // もう追った線の上か
            let on = |c: &Traced| distance(c.point(c.parameter(p)), p) < 1e-4 * (1.0 + reach).min(1.0);
            if found.iter().any(on) {
                continue;
            }
            if norm(tangent(&surfaces, p)) < 1e-6 {
                continue; // 1 点で接しているだけの所。線があれば、ほかの種が見つける
            }
            let curve = follow(&surfaces, p, center, reach)?;
            // くびれからは、ほかの線も出ている
            seeds.extend(
                curve
                    .pinches()
                    .flat_map(|p| branches(&surfaces, p, 2e-3 * (1.0 + reach))),
            );
            found.push(curve);
        }
    }
    Ok(found.into_iter().map(|c| Curve::Traced(Box::new(c))).collect())
}

/// 追うのをやめた理由。
#[derive(Clone, Copy, PartialEq)]
enum Stop {
    /// 1 周した
    Closed,
    /// 箱を出た
    Outside,
    Pinch,
}

/// 種から両方の向きへ、1 周するか、箱を出るか、くびれに着くまで追う。
fn follow(surfaces: &[Surface; 2], seed: P3, center: P3, reach: f64) -> Result<Traced> {
    let (ahead, last) = walk(surfaces, seed, 1.0, center, reach)?;
    if last == Stop::Closed {
        return Ok(Traced {
            surfaces: surfaces.clone(),
            knots: ahead,
            closed: true,
            pinched: [false; 2],
        });
    }
    let (back, first) = walk(surfaces, seed, -1.0, center, reach)?;
    Ok(Traced {
        surfaces: surfaces.clone(),
        knots: back.into_iter().skip(1).rev().chain(ahead).collect(),
        closed: false,
        pinched: [first, last].map(|s| s == Stop::Pinch),
    })
}

/// p から d の向きに `within` まで進む間にある、くびれ。
///
/// くびれは、片方の曲面の上で見た、もう片方の高さの鞍点。「高さが 0」と「2 つの法線が平行」の 3 つの式をニュートン法で解く。
/// 交線を求めるときと違って、くびれのそばでも式の条件が悪くならない。
fn pinch(surfaces: &[Surface; 2], p: P3, d: P3, within: f64) -> Option<P3> {
    const H: f64 = 1e-5;
    let [a, b] = surfaces;
    let n = a.normal(p);
    let (x, y) = (sideways(n), cross(n, sideways(n)));
    let f = |p: P3| {
        let t = tangent(surfaces, p);
        [a.height(p), dot(t, x), dot(t, y)]
    };
    let mut q = along(p, d, within / 2.0);
    for _ in 0..30 {
        // 列は、座標を 1 つ動かしたときの変わり方
        let columns: [P3; 3] = std::array::from_fn(|k| {
            let mut step = [0.0; 3];
            step[k] = H;
            scale(sub(f(add(q, step)), f(sub(q, step))), 0.5 / H)
        });
        let [u, v, w] = columns;
        let volume = dot(u, cross(v, w));
        if volume.abs() < 1e-12 {
            return None; // 線に沿って接している
        }
        let now = f(q);
        let step = [cross(v, w), cross(w, u), cross(u, v)].map(|c| -dot(now, c) / volume);
        q = add(q, step);
        if distance(q, p) > 2.0 * within {
            return None;
        }
        if norm(step) < 1e-11 * (1.0 + norm(sub(q, p))) {
            let is_ahead = dot(sub(q, p), d) > 0.0;
            return (is_ahead && b.height(q).abs() < TOLERANCE * 1e-2).then_some(q);
        }
    }
    None
}

/// くびれから出る線の上の、`size` だけ離れた点。
fn branches(surfaces: &[Surface; 2], pinch: P3, size: f64) -> Vec<P3> {
    const LOOKS: usize = 90;
    let [a, b] = surfaces;
    let n = a.normal(pinch);
    let (x, y) = (sideways(n), cross(n, sideways(n)));
    let on_first = |t: f64| {
        let mut p = along(along(pinch, x, size * t.cos()), y, size * t.sin());
        for _ in 0..4 {
            p = along(p, a.normal(p), -a.height(p));
        }
        p
    };
    let turn = |k: usize| TAU * (k as f64 + 0.3) / LOOKS as f64;
    let above = |t: f64| b.height(on_first(t)) > 0.0;
    let ends = (0..LOOKS).filter(|&k| above(turn(k)) != above(turn(k + 1)));
    ends.map(|k| {
        let (mut lo, mut hi) = (turn(k), turn(k + 1));
        for _ in 0..60 {
            let middle = (lo + hi) / 2.0;
            if above(middle) == above(lo) {
                lo = middle;
            } else {
                hi = middle;
            }
        }
        on_first(lo)
    })
    .collect()
}

fn walk(surfaces: &[Surface; 2], seed: P3, sign: f64, center: P3, reach: f64) -> Result<(Vec<P3>, Stop)> {
    const MOST: usize = 20_000;
    /// 1 歩で変わってよい向き（rad）
    const BEND: f64 = 0.12;
    /// くびれの手前の、まっすぐとみなす長さ
    const STRAIGHT: f64 = 1e-4;
    const TOUCHING: Error = Error::Unsupported("曲面が接しながら交わる形");
    let heading = |p: P3| {
        let t = tangent(surfaces, p);
        (norm(t) > 1e-5).then(|| scale(t, sign / norm(t)))
    };
    let longest = reach / 12.0;
    let mut out = vec![seed];
    let (mut p, mut d) = (seed, heading(seed).ok_or(TOUCHING)?);
    let first = d;
    let mut step = longest / 8.0;
    while out.len() < MOST {
        let next = settle(surfaces, along(p, d, step), d)
            .filter(|&q| distance(q, p) < 1.5 * step)
            .map(|q| (q, heading(q)));
        // 向きが無くなるか逆を向いたら、くびれに着いたか、通り越したか
        if next.is_some_and(|(_, e)| e.is_none_or(|e| dot(d, e) < 0.0)) {
            if let Some(end) = pinch(surfaces, p, d, 1.5 * step) {
                // 円弧とみなすと、くびれでの向きは、手前の向きを弦で折り返したもの
                let chord = unit(sub(end, p));
                let arriving = sub(scale(chord, 2.0 * dot(chord, d)), d);
                let near = STRAIGHT.min(0.02 * distance(end, p));
                let before = settle(surfaces, along(end, arriving, -near), arriving);
                out.push(before.ok_or(TOUCHING)?);
                out.push(end);
                return Ok((out, Stop::Pinch));
            }
        }
        let next = next.and_then(|(q, e)| Some((q, e?)));
        let Some((q, e)) = next.filter(|&(_, e)| dot(d, e) > (2.0 * BEND).cos()) else {
            step /= 2.0;
            if step < 1e-3 * TOLERANCE.max(reach * 1e-9) {
                return Err(TOUCHING);
            }
            continue;
        };
        // 1 周したか: 種を通る、向きに直角な平面を、種のすぐそばで越えた
        let (before, after) = (dot(sub(p, seed), first), dot(sub(q, seed), first));
        let gap = distance(p, seed);
        if out.len() > 2 && before < 0.0 && after >= 0.0 && gap < 1.5 * step && dot(first, d) > 0.5 {
            if gap < 0.3 * distance(q, p) && out.len() > 8 {
                out.pop(); // 短すぎる最後の 1 歩は、前とつなげる
            }
            return Ok((out, Stop::Closed));
        }
        out.push(q);
        if distance(q, center) > reach {
            return Ok((out, Stop::Outside));
        }
        let bend = dot(d, e).clamp(-1.0, 1.0).acos();
        step = (step * (BEND / bend.max(1e-6)).clamp(0.5, 1.6)).min(longest);
        (p, d) = (q, e);
    }
    Err(Error::Unsupported("長すぎる交線"))
}
