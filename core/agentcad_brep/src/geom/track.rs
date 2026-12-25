//! 中心の跡: 両側の壁から決まった高さだけ離れた点の列。丸みの円の中心は、ここを通る。
//!
//! 跡の上の点では、進む向きは 2 つの壁の法線の両方に直角になる。曲がり方もねじれも、壁の法線の変わり方
//! （[`super::Form::swinging`]）だけから決まる。管（[`super::Canal`]）と、管に沿った線（[`super::Rail`]）は、どちらもこの上に立つ。
//!
//! 跡は、壁を高さの分だけずらした 2 枚の面の交線でもある。だが、ずらした面は作らない。スプラインの傾いた壁では、ずらした面は式で
//! 書けず、写し取ると大きくなる。壁からの高さを見れば足り、点はいつも壁からちょうど決まった高さにある。

use std::f64::consts::TAU;

use super::{wrap, Surface};
use crate::error::{Error, Result};
use crate::math::*;

/// パラメータは、開いた跡では始まりからの長さ、1 周する跡では全体で 0〜2π。
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// 1 周するか
    closed: bool,
    walls: [Surface; 2],
    /// 壁から跡までの高さ（壁の法線の側が正）
    heights: [f64; 2],
    /// 進む向きが、壁の法線の外積（先 × 後）と同じか（1）逆か（−1）
    sign: f64,
    /// 閉じた跡では、最後の節は最初の節と同じ点
    nodes: Vec<Node>,
    /// 壁の曲がり方が跳ぶ所（始まりからの長さ）
    seams: Vec<f64>,
}

/// 近い点を探す見当にする、跡の上の点。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Node {
    /// 始まりから節を結んだ長さ
    s: f64,
    center: P3,
    ahead: P3,
    bend: P3,
}

impl Node {
    /// 1 歩で進んでよい長さ。向きが `STEP` より変わらないようにする。
    fn reach(&self) -> f64 {
        0.8 * STEP / norm(self.bend).max(1e-300)
    }
}

/// 跡の上の 1 点。
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub center: P3,
    /// 進む向き
    pub ahead: P3,
    /// 壁へ下ろした足の向き
    pub feet: [P3; 2],
}

/// 跡に沿って 1 進むごとの変わり方。
#[derive(Clone, Copy, Debug)]
pub struct Change {
    /// 進む向きの変わり方（曲がる側を向き、長さは曲がりの大きさ）
    pub bend: P3,
    /// 足の向きの変わり方
    pub feet: [P3; 2],
}

impl Spot {
    /// 断面の円の上の向き: 2 つの足の真ん中と、そこから上（管を外から見て、進む向きを右としたときの上）。
    pub fn axes(&self) -> [P3; 2] {
        let middle = unit(add(self.feet[0], self.feet[1]));
        [middle, cross(middle, self.ahead)]
    }

    /// 足の真ん中から足までの角度。
    pub fn half(&self) -> f64 {
        let [a, b] = self.feet;
        norm(sub(a, b)).atan2(norm(add(a, b)))
    }
}

impl Change {
    /// 足の真ん中の向きが、進むにつれて管のまわりを上へ回る速さ。
    pub fn twist(&self, spot: &Spot) -> f64 {
        let whole = norm(add(spot.feet[0], spot.feet[1]));
        dot(add(self.feet[0], self.feet[1]), spot.axes()[1]) / whole
    }
}

/// 跡の点が、壁からの決まった高さに乗ったとみなすずれ（mm）。
const EXACT: f64 = 1e-11;
/// 節から節までに変わってよい向き（rad）。
const STEP: f64 = 0.25;
/// 跡の全体を、少なくともこれだけの節に分ける。
const PARTS: f64 = 32.0;
const LARGE: Error = Error::Unsupported("半径が、面の曲がり方より大きい形");

impl Track {
    /// 2 つの壁が出会う縁 `edge`（0〜1）の脇を通る跡。壁の組は、それぞれ (曲面, 高さ)。`closed` は、縁が 1 周するか。
    ///
    /// 開いた跡は、縁の両端に向かい合う所から `margin` だけ先まで延ばす。延ばした先で管が裏返るなら、その手前まで。2 つ目の値は、
    /// 縁の始まりと終わりに向かい合う所のパラメータ。
    pub fn beside(
        edge: impl Fn(f64) -> P3,
        closed: bool,
        walls: [(Surface, f64); 2],
        margin: f64,
    ) -> Result<(Track, (f64, f64))> {
        Track::through(edge, closed, walls, margin, Track::grown)
    }

    /// 中心の見当 `guide`（0〜1）のそばを通る跡。見当は、跡から少し離れていてよい（ファイルから読んだ管など）。ほかは [`Track::beside`] と同じ。
    pub fn near(
        guide: impl Fn(f64) -> P3,
        closed: bool,
        walls: [(Surface, f64); 2],
        margin: f64,
    ) -> Result<(Track, (f64, f64))> {
        Track::through(guide, closed, walls, margin, |track, p| track.onto(p))
    }

    /// 道案内 `guide` に沿う跡。`find` は、道案内の点に向かい合う跡の点。
    fn through(
        guide: impl Fn(f64) -> P3,
        closed: bool,
        walls: [(Surface, f64); 2],
        margin: f64,
        find: impl Fn(&mut Track, P3) -> Option<Spot>,
    ) -> Result<(Track, (f64, f64))> {
        let heights = [walls[0].1, walls[1].1];
        let mut out = Track {
            closed,
            walls: walls.map(|w| w.0),
            heights,
            sign: 1.0,
            nodes: vec![],
            seams: vec![],
        };
        let [start, end] = [0.0, 1.0].map(&guide);
        let own = out.seen(start, out.off(start).1);
        out.sign = dot(own.ahead, sub(guide(1e-4), start)).signum();
        let first = find(&mut out, start).ok_or(LARGE)?;
        let last = if closed {
            first
        } else {
            find(&mut out, end).ok_or(LARGE)?
        };
        out.nodes.push(out.node(&first)?);
        let along_guide = |k: u32| guide(f64::from(k) / 32.0);
        let length = (0..32)
            .map(|k| distance(along_guide(k), along_guide(k + 1)))
            .sum();
        out.walk(&last, length)?;
        // 半径が大きいと、跡がつなぎ替わって、縁とは別の物のまわりを回ることがある
        for share in [0.25, 0.5, 0.75] {
            let c = find(&mut out, guide(share)).ok_or(LARGE)?.center;
            if distance(out.nearest(c).center, c) > TOLERANCE {
                return Err(LARGE);
            }
        }
        let (mut from, mut to) = (0, out.nodes.len() - 1);
        if !closed {
            let margin = out.room(margin);
            let before = out.beyond(out.nodes[from], -margin);
            let after = out.beyond(out.nodes[to], margin);
            (from, to) = (before.len(), before.len() + to);
            let own = std::mem::take(&mut out.nodes);
            out.nodes = before.into_iter().rev().chain(own).chain(after).collect();
        }
        let ends = [from, to].map(|i| out.nodes[i].center);
        out.split_at_seams();
        let range = match closed {
            true => (0.0, TAU),
            false => {
                let [a, b] = ends.map(|c| out.parameter(&out.spot(c)));
                (a, b)
            }
        };
        Ok((out, range))
    }

    /// 縁の点 `p` に向かい合う跡の点。高さを 0（縁そのもの）から育てるので、離れた所にある別の跡へは飛ばない。
    fn grown(&mut self, p: P3) -> Option<Spot> {
        const STEPS: u32 = 16;
        let whole = self.heights;
        let mut found = Some(self.seen(p, self.off(p).1));
        for k in 1..=STEPS {
            self.heights = whole.map(|h| h * f64::from(k) / f64::from(STEPS));
            found = found.and_then(|spot| self.facing(p, spot.center));
        }
        self.heights = whole;
        found
    }

    /// `near` のそばの跡の点。跡が p から遠ざかるほうへ曲がっていれば、p にいちばん近い点は 1 つに決まるので、そこへ寄せる。
    fn facing(&self, p: P3, near: P3) -> Option<Spot> {
        let spot = self.onto(near)?;
        let (bend, to) = (self.change(&spot).bend, sub(p, spot.center));
        match dot(to, bend) < 0.0 {
            true => self.solve(p, spot.center, bend, norm(to)),
            false => Some(spot),
        }
    }

    /// p のそばの跡の点。跡に直角に動いて、高さだけを合わせる。
    fn onto(&self, p: P3) -> Option<Spot> {
        let mut c = p;
        for _ in 0..30 {
            let (off, normals) = self.off(c);
            if norm(cross(normals[0], normals[1])) < 1e-9 {
                return None;
            }
            let step = self.toward(off, normals);
            c = add(c, step);
            if norm(step) < EXACT {
                return Some(self.seen(c, normals));
            }
        }
        self.arrived(c)
    }

    fn node(&self, spot: &Spot) -> Result<Node> {
        let [a, b] = spot.feet;
        if norm(cross(a, b)) < 1e-3 {
            return Err(Error::Unsupported("両側の面がほとんどなめらかにつながる縁の丸み"));
        }
        Ok(Node {
            s: 0.0,
            center: spot.center,
            ahead: spot.ahead,
            bend: self.change(spot).bend,
        })
    }

    /// 跡に沿って、`end` に着くまで歩く。`length` は縁の長さ。
    fn walk(&mut self, end: &Spot, length: f64) -> Result<()> {
        let size = self.heights[0].abs().max(self.heights[1].abs());
        // 外側を回る跡は縁より長いが、半径の円 1 周分より大きくは延びない
        let (mut left, most) = (2.0 * length + 2.0 * TAU * size, length / PARTS);
        let end = self.node(end)?;
        while left > 0.0 {
            let last = self.nodes[self.nodes.len() - 1];
            let step = last.reach().min(most);
            let to = sub(end.center, last.center);
            let is_ahead = dot(to, last.ahead) > 0.0 && dot(last.ahead, end.ahead) > STEP.cos();
            if is_ahead && norm(to) < 1.2 * step {
                if !self.is_whole(self.spot(last.center), self.spot(end.center), last.bend) {
                    return Err(LARGE);
                }
                self.nodes.push(end);
                return Ok(());
            }
            let (next, gone) = self.stride(&last, step, |_| true).ok_or(LARGE)?;
            left -= gone;
            let node = self.node(&next)?;
            self.nodes.push(node);
        }
        Err(LARGE)
    }

    /// 節 `from` から跡に沿って `step`（戻るほうは負）だけ進んだ点と、進んだ長さ。着かない所や、`is_good` でない所なら縮める。
    fn stride(&self, from: &Node, step: f64, is_good: impl Fn(&Spot) -> bool) -> Option<(Spot, f64)> {
        const HALVINGS: i32 = 10;
        (0..=HALVINGS).find_map(|k| {
            let step = step * f64::from(-k).exp2();
            let on = along(along(from.center, from.ahead, step), from.bend, step * step / 2.0);
            let spot = self.solve(on, on, from.bend, step.abs())?;
            let is_near =
                dot(spot.ahead, from.ahead) > STEP.cos() && distance(spot.center, on) < 0.3 * step.abs();
            let start = self.spot(from.center);
            (is_near && is_good(&spot) && self.is_whole(start, spot, from.bend)).then_some((spot, step.abs()))
        })
    }

    /// a から b まで、足が跳ばずに動くか。壁の曲がりより大きい玉は、曲がった所で 2 か所に同時に触れ、そこで跡が折れる。
    /// なめらかなら、間を半分にするたびに足の動きも半分になる。折れ目を挟んでいれば、いくら縮めても残る。
    fn is_whole(&self, mut a: Spot, mut b: Spot, bend: P3) -> bool {
        /// 足の向きが、これより変わらなければ、なめらかとみなす（rad）
        const ABRUPT: f64 = 1e-2;
        const HALVINGS: u32 = 12;
        let apart = |a: &Spot, b: &Spot| (0..2).map(|k| distance(a.feet[k], b.feet[k])).fold(0.0, f64::max);
        for _ in 0..HALVINGS {
            if apart(&a, &b) < ABRUPT {
                return true;
            }
            let p = scale(add(a.center, b.center), 0.5);
            let Some(middle) = self.solve(p, p, bend, distance(a.center, b.center)) else {
                return false;
            };
            // 大きく動くほうの半分を追う
            match apart(&a, &middle) > apart(&middle, &b) {
                true => b = middle,
                false => a = middle,
            }
        }
        false
    }

    /// 両端から先へ延ばせる長さ。1 周する跡の一部だけを使うとき、延ばした先どうしが重ならないようにする。
    fn room(&self, margin: f64) -> f64 {
        let (first, last) = (self.nodes[0], self.nodes[self.nodes.len() - 1]);
        let mut gone = 0.0;
        let mut at = last;
        for next in self.beyond(last, 2.0 * margin) {
            let step = distance(at.center, next.center);
            let [here, there] = [at, next].map(|n| sub(first.center, n.center));
            // 始まりの真横を通り過ぎたか
            if dot(here, at.ahead) >= 0.0 && dot(there, next.ahead) <= 0.0 && norm(here) < 1.2 * step {
                return margin.min(0.45 * (gone + norm(here)));
            }
            gone += step;
            at = next;
        }
        margin
    }

    /// 端の節 `from` から、壁に沿って `margin`（始まりの側へは負）だけ先までの節。管が裏返る所の手前で止まる。
    fn beyond(&self, from: Node, margin: f64) -> Vec<Node> {
        const PARTS: f64 = 8.0;
        let size = self.heights[0].abs().max(self.heights[1].abs());
        let is_open = |spot: &Spot| !self.is_folded(spot, &self.change(spot), size);
        let (mut out, mut last, mut left) = (vec![], from, margin.abs());
        while left > 1e-3 * margin.abs() {
            let step = last.reach().min(margin.abs() / PARTS).min(left);
            let next = self.stride(&last, step * margin.signum(), is_open);
            let Some((node, gone)) = next.and_then(|(spot, gone)| Some((self.node(&spot).ok()?, gone)))
            else {
                break;
            };
            out.push(node);
            (last, left) = (node, left - gone);
        }
        out
    }

    /// 壁の曲がり方が跳ぶ所に、節を足す。節と節の間では、曲がり方がなめらかに変わるようになる（積分が正確になる）。
    fn split_at_seams(&mut self) {
        /// 節の脇を見る、割合での幅
        const ASIDE: f64 = 1e-6;
        let mut out: Vec<(Node, bool)> = vec![];
        let mut before = None;
        for (i, w) in self.nodes.windows(2).enumerate() {
            let at = |s: f64| {
                let p = self.rough(i, s).0;
                self.settled(p, p, (i, s))
            };
            let pieces = |s: f64| {
                let c = at(s).center;
                [0, 1].map(|k| self.walls[k].piece(c))
            };
            let (mut from, end) = ((ASIDE, pieces(ASIDE)), pieces(1.0 - ASIDE));
            out.push((w[0], before.is_some_and(|b| b != from.1)));
            // 次の境目を挟んでは、その先へ進む
            for _ in 0..64 {
                if from.1 == end {
                    break;
                }
                let (mut lo, mut hi, mut beyond) = (from.0, 1.0 - ASIDE, end);
                while hi - lo > 1e-9 {
                    let middle = (lo + hi) / 2.0;
                    let here = pieces(middle);
                    if here == from.1 {
                        lo = middle;
                    } else {
                        (hi, beyond) = (middle, here);
                    }
                }
                let spot = at(hi);
                match self.node(&spot) {
                    Ok(node) if hi > 1e-3 && hi < 1.0 - 1e-3 => out.push((node, true)),
                    _ => {}
                }
                from = (hi, beyond);
            }
            before = Some(end);
        }
        let last = self.nodes[self.nodes.len() - 1];
        out.push((last, false));
        // 1 周する跡では、始まりの両脇も見る
        if self.closed {
            let first = {
                let p = self.rough(0, ASIDE).0;
                let c = self.settled(p, p, (0, ASIDE)).center;
                [0, 1].map(|k| self.walls[k].piece(c))
            };
            out[0].1 = before != Some(first);
        }
        for i in 1..out.len() {
            out[i].0.s = out[i - 1].0.s + distance(out[i - 1].0.center, out[i].0.center);
        }
        let seams = out.iter().filter(|n| n.1).map(|n| n.0.s);
        self.seams = seams.collect();
        self.nodes = out.into_iter().map(|n| n.0).collect();
    }

    /// 太さ `radius` の管が、跡の内側で自分に食い込むか。使う所（足から足まで）で、いちばん曲がりの内側になる向きを見る。
    pub fn is_folded(&self, spot: &Spot, change: &Change, radius: f64) -> bool {
        let [x, y] = spot.axes();
        let toward = dot(change.bend, y).atan2(dot(change.bend, x));
        let v = toward.clamp(-spot.half(), spot.half());
        radius * norm(change.bend) * (toward - v).cos() > 1.0 - 1e-6
    }

    pub fn walls(&self) -> &[Surface; 2] {
        &self.walls
    }

    pub fn heights(&self) -> [f64; 2] {
        self.heights
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn seams(&self) -> &[f64] {
        &self.seams
    }

    /// 節のパラメータ。
    pub fn stops(&self) -> impl Iterator<Item = f64> + '_ {
        self.nodes.iter().map(|n| n.s / self.pace())
    }

    /// 節を結んだ長さ。
    pub fn length(&self) -> f64 {
        self.nodes[self.nodes.len() - 1].s
    }

    /// パラメータが 1 増えたときの、節を結んだ長さ。
    pub fn pace(&self) -> f64 {
        match self.closed {
            true => self.length() / TAU,
            false => 1.0,
        }
    }

    /// 節の点。
    pub fn spots(&self) -> impl Iterator<Item = Spot> + '_ {
        self.nodes.iter().map(|n| self.spot(n.center))
    }

    /// 節を結ぶ折れ線からの離れの上限（少し大きめ）。
    pub fn sag(&self) -> f64 {
        let part = |w: &[Node]| distance(w[0].center, w[1].center) * norm(sub(w[0].ahead, w[1].ahead)) / 4.0;
        self.nodes.windows(2).map(part).fold(0.0, f64::max)
    }

    /// 中心 `center` での様子。
    pub fn spot(&self, center: P3) -> Spot {
        self.seen(center, [0, 1].map(|k| self.walls[k].normal(center)))
    }

    pub fn at(&self, t: f64) -> Spot {
        let (i, s) = self.within(t);
        let p = self.rough(i, s).0;
        self.settled(p, p, (i, s))
    }

    /// パラメータの所の様子と、その変わり方と、進む速さ。
    pub fn passing(&self, t: f64) -> (Spot, Change, f64) {
        let (i, s) = self.within(t);
        let (p, velocity) = self.rough(i, s);
        let spot = self.settled(p, p, (i, s));
        let change = self.change(&spot);
        // 離れた線は、曲がりの内側なら短く進む
        let stretch = 1.0 - dot(change.bend, sub(p, spot.center));
        let long = self.nodes[i + 1].s - self.nodes[i].s;
        let speed = dot(velocity, spot.ahead) / stretch / long * self.pace();
        (spot, change, speed)
    }

    /// パラメータの入る節の間の (番号, 割合)。開いた跡の端の先では、割合が 0〜1 の外になる。
    fn within(&self, t: f64) -> (usize, f64) {
        let s = match self.closed {
            true => t.rem_euclid(TAU) * self.pace(),
            false => t,
        };
        let i = self
            .nodes
            .partition_point(|n| n.s <= s)
            .clamp(1, self.nodes.len() - 1)
            - 1;
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        (i, (s - a.s) / (b.s - a.s))
    }

    /// 節の間の割合 s の、跡の見当と、s が 1 増えたときの進み。両端での向きに合わせた 3 次式で、端の先はまっすぐ続く。
    fn rough(&self, i: usize, s: f64) -> (P3, P3) {
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let chord = sub(b.center, a.center);
        let long = norm(chord);
        let straight = |n: &Node, over: f64| {
            let d = scale(n.ahead, long);
            (along(n.center, d, over), d)
        };
        if s < 0.0 {
            return straight(a, s);
        }
        if s > 1.0 {
            return straight(b, s - 1.0);
        }
        let r = 1.0 - s;
        let [p, q] = [a, b].map(|n| sub(scale(n.ahead, long), chord));
        let bulge = sub(scale(p, s * r * r), scale(q, s * s * r));
        let slope = sub(scale(p, r * (r - 2.0 * s)), scale(q, s * (2.0 * r - s)));
        (add(along(a.center, chord, s), bulge), add(chord, slope))
    }

    /// 壁からの高さの、決まった高さとの差と、壁の法線。
    fn off(&self, c: P3) -> (P2, [P3; 2]) {
        let [(g, m), (h, n)] = [0, 1].map(|k| self.walls[k].near(c));
        ([g - self.heights[0], h - self.heights[1]], [m, n])
    }

    /// 高さの差を無くす、跡に直角な向きの 1 歩。
    fn toward(&self, [g, h]: P2, [m, n]: [P3; 2]) -> P3 {
        let across = cross(m, n);
        let square = dot(across, across);
        add(
            scale(cross(n, across), -g / square),
            scale(cross(across, m), -h / square),
        )
    }

    fn seen(&self, center: P3, [a, b]: [P3; 2]) -> Spot {
        let foot = |n: P3, height: f64| scale(n, -height.signum());
        Spot {
            center,
            ahead: scale(unit(cross(a, b)), self.sign),
            feet: [foot(a, self.heights[0]), foot(b, self.heights[1])],
        }
    }

    pub fn change(&self, spot: &Spot) -> Change {
        let feet = [0, 1].map(|k| {
            let swing = self.walls[k].swinging(spot.center, spot.ahead);
            scale(swing, -self.heights[k].signum())
        });
        // 進む向きは、足の向きの外積をそろえたもの
        let across = cross(spot.feet[0], spot.feet[1]);
        let change = add(cross(feet[0], spot.feet[1]), cross(spot.feet[0], feet[1]));
        let bend = scale(change, 1.0 / dot(across, spot.ahead));
        Change {
            bend: along(bend, spot.ahead, -dot(bend, spot.ahead)),
            feet,
        }
    }

    /// p にいちばん近い、節の間の (番号, 割合)。
    fn closest(&self, p: P3) -> (usize, f64) {
        let (mut best, mut found) = (f64::INFINITY, (0, 0.0));
        for (i, w) in self.nodes.windows(2).enumerate() {
            let (chord, to) = (sub(w[1].center, w[0].center), sub(p, w[0].center));
            let s = (dot(to, chord) / dot(chord, chord)).clamp(0.0, 1.0);
            let off = sub(to, scale(chord, s));
            let off = dot(off, off);
            if off < best {
                (best, found) = (off, (i, s));
            }
        }
        found
    }

    /// p にいちばん近い点。開いた跡では、端の先も壁に沿って続くものとする。
    pub fn nearest(&self, p: P3) -> Spot {
        let (i, s) = self.closest(p);
        self.settled(p, self.rough(i, s).0, (i, s))
    }

    /// p を通って跡に直角な平面の上の、跡の点。`start` は見当で、`(i, s)` はそのそばの節の間。
    fn settled(&self, p: P3, start: P3, (i, s): (usize, f64)) -> Spot {
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let bend = add(scale(a.bend, 1.0 - s), scale(b.bend, s));
        // 継ぎ目のそばでは、節の間がごく短いことがある。1 歩の上限は、曲がり方でも決める
        let most = a.reach().min(b.reach()).min(self.length() / PARTS);
        let found = self.solve(p, start, bend, most.max(distance(a.center, b.center)));
        found.unwrap_or_else(|| self.spot(start))
    }

    /// 「2 つの壁からの高さ」と「p への向きが進む向きに直角」の 3 つを、空間の中で直に解く。`bend` は曲がり方の見当、
    /// `most` は 1 歩で前後へ進んでよい長さ。
    fn solve(&self, p: P3, start: P3, bend: P3, most: f64) -> Option<Spot> {
        let mut c = start;
        for _ in 0..30 {
            let (off, normals) = self.off(c);
            let across = cross(normals[0], normals[1]);
            if norm(across) < 1e-9 {
                return None;
            }
            let (ahead, to) = (unit(across), sub(p, c));
            // 曲がりの内側では、進んだ分より速く近づく
            let forward = dot(to, ahead) / (1.0 - dot(to, bend)).max(0.1);
            // 遠い点では、見当の曲がり方が当てにならない
            let step = along(self.toward(off, normals), ahead, forward.clamp(-most, most));
            c = add(c, step);
            if norm(step) < EXACT {
                return Some(self.seen(c, normals));
            }
        }
        self.arrived(c)
    }

    /// 1 歩の長さが丸めの雑音で止まらないだけなら、着いている。
    fn arrived(&self, c: P3) -> Option<Spot> {
        let (off, normals) = self.off(c);
        (off[0].abs().max(off[1].abs()) < TOLERANCE * 1e-3).then(|| self.seen(c, normals))
    }

    /// 跡の上の点のパラメータ（1 周する跡では −π〜π）。開いた跡の端の先では、範囲の外になる。
    pub fn parameter(&self, spot: &Spot) -> f64 {
        let (mut i, mut s) = self.closest(spot.center);
        let last = self.nodes.len() - 2;
        for _ in 0..20 {
            let (p, d) = self.rough(i, s);
            let step = dot(sub(spot.center, p), spot.ahead) / dot(d, spot.ahead);
            s += step;
            // 節のすぐそばでは、弦で見て近い所の隣にあることがある
            let next = match s {
                s if s < 0.0 && (i > 0 || self.closed) => Some(((i + last) % (last + 1), 1.0)),
                s if s > 1.0 && (i < last || self.closed) => Some(((i + 1) % (last + 1), 0.0)),
                _ => None,
            };
            if step.abs() < 1e-15 {
                break;
            }
            (i, s) = next.unwrap_or((i, s));
        }
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let t = (a.s + (b.s - a.s) * s) / self.pace();
        match self.closed {
            true => wrap(t),
            false => t,
        }
    }
}
