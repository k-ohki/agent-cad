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
    /// [`Traced::nodes`] での進む向き。折り返す所を何度も探すので、先に求めておく
    headings: Vec<P3>,
    sag: f64,
}

impl Traced {
    fn new(surfaces: &[Surface; 2], knots: Vec<P3>, closed: bool, pinched: [bool; 2]) -> Traced {
        let mut out = Traced {
            surfaces: surfaces.clone(),
            knots,
            closed,
            pinched,
            headings: vec![],
            sag: 0.0,
        };
        out.split_at_seams();
        out.headings = out.nodes().into_iter().map(|t| unit(out.velocity(t))).collect();
        let longest = (0..out.spans()).map(|i| distance(out.knot(i), out.knot(i + 1)));
        out.sag = 0.1 * longest.fold(0.0, f64::max);
        out
    }

    /// 道案内の点の列 `path`（始めから終わりまで。閉じた線では、終わりは始めと同じ点）に沿う交線。`ends` は両端の点。
    ///
    /// 点は 1 つずつ両方の曲面の上へ寄せる。寄せられないか、`slack` より大きく動くなら `None`。
    pub fn through(
        surfaces: &[Surface; 2],
        path: &[P3],
        ends: [P3; 2],
        closed: bool,
        slack: f64,
    ) -> Option<Traced> {
        /// くびれの手前の、まっすぐとみなす長さ
        const STRAIGHT: f64 = 1e-4;
        let last = path.len().checked_sub(1).filter(|&n| n > 1)?;
        let mut knots = vec![ends[0]];
        for i in 1..last {
            let p = settle(surfaces, path[i], unit(sub(path[i + 1], path[i - 1])))?;
            if distance(p, path[i]) > slack {
                return None;
            }
            // 両端や前の点に近すぎる点は使わない
            let long = distance(path[i + 1], path[i - 1]);
            let gap = distance(p, knots[knots.len() - 1]).min(distance(p, ends[1]));
            if gap > 0.1 * long {
                knots.push(p);
            }
        }
        if knots.len() < 3 && closed {
            return None;
        }
        // 端で曲面が接していれば、そこはくびれ
        let touches = ends.map(|p| !closed && norm(tangent(surfaces, p)) < 1e-6);
        let before = |end: P3, next: P3| {
            let d = unit(sub(next, end));
            settle(
                surfaces,
                along(end, d, STRAIGHT.min(0.02 * distance(end, next))),
                d,
            )
        };
        if touches[1] {
            knots.push(before(ends[1], knots[knots.len() - 1])?);
        }
        if touches[0] {
            let next = knots.get(1).copied().unwrap_or(ends[1]);
            knots.insert(1, before(ends[0], next)?);
        }
        if !closed {
            knots.push(ends[1]);
        }
        Some(Traced::new(surfaces, knots, closed, touches))
    }

    /// 曲面の区画の境目に節を足す。節と節の間では、曲がり方がなめらかに変わるようになる（積分が正確になる）。
    fn split_at_seams(&mut self) {
        let pieces = |p: P3| [self.surfaces[0].piece(p), self.surfaces[1].piece(p)];
        let known: Vec<[usize; 2]> = self.knots.iter().map(|&p| pieces(p)).collect();
        let mut knots = Vec::with_capacity(self.knots.len());
        for i in 0..self.spans() {
            let (a, b) = (self.knot(i), self.knot(i + 1));
            knots.push(a);
            let chord = sub(b, a);
            if self.is_straight(i) {
                continue;
            }
            let at = |s: f64| settle(&self.surfaces, along(a, chord, s), unit(chord));
            let mut from = (0.0, known[i]);
            let end = known[(i + 1) % known.len()];
            // 次の境目を挟んでは、その先へ進む
            for _ in 0..64 {
                if from.1 == end {
                    break;
                }
                let (mut lo, mut hi) = (from.0, 1.0);
                let mut beyond = end;
                for _ in 0..44 {
                    let middle = (lo + hi) / 2.0;
                    match at(middle).map(pieces) {
                        Some(here) if here != from.1 => (hi, beyond) = (middle, here),
                        _ => lo = middle,
                    }
                }
                let far = (hi * norm(chord)).min((1.0 - hi) * norm(chord));
                if let Some(p) = at(hi).filter(|_| far > 10.0 * TOLERANCE) {
                    knots.push(p);
                }
                from = (hi, beyond);
            }
        }
        if !self.closed {
            knots.extend(self.knots.last());
        }
        self.knots = knots;
    }

    /// 零点を探すときに値を見る所。節の間隔は曲がり方に合わせてあるが、相手の細かさは知らないので、もう 2 つずつに分ける。
    /// 閉じていない線では、終わりも入る。
    pub fn nodes(&self) -> Vec<f64> {
        let n = 2 * self.spans();
        let count = if self.closed { n } else { n + 1 };
        (0..count).map(|i| TAU * i as f64 / n as f64).collect()
    }

    pub fn knots(&self) -> &[P3] {
        &self.knots
    }

    /// 節を結ぶ折れ線からの離れの上限。1 歩で向きは 0.24 rad までしか変わらないので、弦の 0.03 倍ほどになる
    pub fn sag(&self) -> f64 {
        self.sag
    }

    pub fn headings(&self) -> &[P3] {
        &self.headings
    }

    pub fn surfaces(&self) -> &[Surface; 2] {
        &self.surfaces
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// くびれから出て、同じくびれへ戻る線か。1 周するが、つなぎ目は角になっている。
    pub fn returns(&self) -> bool {
        self.pinched == [true; 2] && distance(self.knots[0], self.knots[self.knots.len() - 1]) < TOLERANCE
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

    /// 弦の上の割合 s の、曲線の見当。両端での向きに合わせた 3 次式で、弦に直角な平面からは外れない。
    fn guess(&self, span: usize, s: f64) -> P3 {
        let a = self.knot(span);
        let chord = sub(self.knot(span + 1), a);
        let on_chord = along(a, chord, s);
        // 作っている途中は、まだ向きを知らない
        let n = self.headings.len();
        if n == 0 {
            return on_chord;
        }
        let lean = |node: usize| {
            let d = self.headings[node % n];
            let ahead = dot(d, chord);
            match ahead > 0.1 * norm(chord) {
                true => sub(scale(d, dot(chord, chord) / ahead), chord),
                false => [0.0; 3],
            }
        };
        let r = 1.0 - s;
        let bulge = sub(
            scale(lean(2 * span), s * r * r),
            scale(lean(2 * span + 2), s * s * r),
        );
        add(on_chord, bulge)
    }

    pub fn point(&self, t: f64) -> P3 {
        let (i, s) = self.within(t);
        let chord = sub(self.knot(i + 1), self.knot(i));
        if self.is_straight(i) {
            return along(self.knot(i), chord, s);
        }
        let guess = self.guess(i, s);
        settle(&self.surfaces, guess, unit(chord)).unwrap_or(guess)
    }

    pub fn velocity(&self, t: f64) -> P3 {
        self.passing(t).1
    }

    /// 位置と速さ。
    pub fn passing(&self, t: f64) -> (P3, P3) {
        let (i, _) = self.within(t);
        let (p, chord) = (self.point(t), sub(self.knot(i + 1), self.knot(i)));
        let chord = scale(chord, self.spans() as f64 / TAU);
        if self.is_straight(i) {
            return (p, chord);
        }
        let tangent = tangent(&self.surfaces, p);
        // 弦の向きに測った速さは一定
        let velocity = match dot(tangent, chord) {
            d if d.abs() < 1e-12 * dot(chord, chord) => chord,
            d => scale(tangent, dot(chord, chord) / d),
        };
        (p, velocity)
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
        let [(g, m), (h, n)] = [&surfaces[0], &surfaces[1]].map(|s| s.near(p));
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
        // ニュートン法の誤差は 1 回ごとに 2 乗になる。2 つの面が浅く交わるほど、縮み方は鈍い
        if norm(step) < 1e-9 * volume.abs().max(1e-3) {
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
        let is_there = |p: P3| overrun(&surfaces, p) < BRINK && a.height(p).abs() <= TOLERANCE;
        seeds.retain(|&p| distance(p, center) <= reach && is_there(p));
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
            for p in curve.pinches() {
                let out = branches(&surfaces, p, 2e-3 * (1.0 + reach));
                // X の形なら 4 本。2 本しか無いのは、線に沿って接している所の端で、交線がとがっている
                if out.len() < 4 {
                    return Err(TOUCHING);
                }
                seeds.extend(out);
            }
            found.push(curve);
        }
    }
    Ok(found.into_iter().map(|c| Curve::Traced(Box::new(c))).collect())
}

const TOUCHING: Error = Error::Unsupported("曲面が接しながら交わる形");

/// 曲面の終わりから、これだけ先へ出たら止める。
const BRINK: f64 = 10.0 * TOLERANCE;

fn overrun(surfaces: &[Surface; 2], p: P3) -> f64 {
    surfaces[0].overrun(p).max(surfaces[1].overrun(p))
}

/// 追うのをやめた理由。
#[derive(Clone, Copy, PartialEq)]
enum Stop {
    /// 1 周した
    Closed,
    /// 箱か、曲面の終わりを出た
    Outside,
    Pinch,
}

/// 種から両方の向きへ、1 周するか、箱を出るか、くびれに着くまで追う。
fn follow(surfaces: &[Surface; 2], seed: P3, center: P3, reach: f64) -> Result<Traced> {
    let (ahead, last) = walk(surfaces, seed, 1.0, center, reach)?;
    if last == Stop::Closed {
        return Ok(Traced::new(surfaces, ahead, true, [false; 2]));
    }
    let (back, first) = walk(surfaces, seed, -1.0, center, reach)?;
    let knots = back.into_iter().skip(1).rev().chain(ahead).collect();
    Ok(Traced::new(
        surfaces,
        knots,
        false,
        [first, last].map(|s| s == Stop::Pinch),
    ))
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
            // 曲面の終わりの先は、すぐそこまでしか当てにならない
            .filter(|&q| distance(q, p) < 1.5 * step && overrun(surfaces, q) < 1e-3 * reach + BRINK)
            .map(|q| (q, heading(q)));
        // 向きが無くなるか逆を向いたら、くびれに着いたか、通り越したか。枝が浅く交わる所では、向きがあまり変わらないまま
        // 隣の枝へ乗り移ることもあるので、2 つの面が平行に近ければ、進む道のすぐ脇も確かめる
        let turned = next.is_some_and(|(_, e)| e.is_none_or(|e| dot(d, e) < 0.0));
        let beside = |end: P3| {
            next.is_some_and(|(q, _)| {
                let (chord, to) = (unit(sub(q, p)), sub(end, p));
                norm(cross(to, chord)) < 0.1 * step && dot(to, chord) < 1.2 * step
            })
        };
        let is_shallow = |p: P3| norm(tangent(surfaces, p)) < 0.2;
        if turned || is_shallow(p) || next.is_some_and(|(q, _)| is_shallow(q)) {
            if let Some(end) = pinch(surfaces, p, d, 1.5 * step).filter(|&end| turned || beside(end)) {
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
        if distance(q, center) > reach || overrun(surfaces, q) > BRINK {
            return Ok((out, Stop::Outside));
        }
        let bend = dot(d, e).clamp(-1.0, 1.0).acos();
        step = (step * (BEND / bend.max(1e-6)).clamp(0.5, 1.6)).min(longest);
        (p, d) = (q, e);
    }
    Err(Error::Unsupported("長すぎる交線"))
}
