//! 中心の跡: 両側の壁から決まった高さだけ離れた点の列。丸みの円の中心は、ここを通る。
//!
//! 跡の上の点では、進む向きは 2 つの壁の法線の両方に直角になる。曲がり方もねじれも、壁の法線の変わり方
//! （[`super::Form::swinging`]）だけから決まるので、跡がどの種類の曲線かは問わない。管（[`super::Canal`]）と、管に沿った線
//! （[`super::Rail`]）は、どちらもこの上に立つ。

use std::f64::consts::TAU;

use super::{Curve, Surface};
use crate::error::{Error, Result};
use crate::math::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    curve: Curve,
    /// 使う範囲。無ければ、曲線の全部
    window: Option<(f64, f64)>,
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
    t: f64,
    /// 始まりから節を結んだ長さ
    s: f64,
    center: P3,
    ahead: P3,
    bend: P3,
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

impl Track {
    /// `curve` は、それぞれの壁から、組になった高さだけ離れた線（壁をずらした面どうしの交線）。
    pub fn new(curve: Curve, walls: [(Surface, f64); 2]) -> Result<Track> {
        let ts = curve.stops();
        if ts.is_empty() {
            return Err(Error::Unsupported("終わりのない跡の管"));
        }
        Track::through(curve, walls, None, ts)
    }

    /// 曲線の `lo` から `hi` までだけを使う、開いた跡。使わない所がどう曲がっていても構わない。1 周する曲線では、
    /// 範囲は始まりをまたいでもよいが、1 周より短い。
    pub fn between(curve: Curve, walls: [(Surface, f64); 2], (lo, hi): (f64, f64)) -> Result<Track> {
        const PARTS: u32 = 8;
        let inside = curve.pieces((lo, hi)).into_iter().map(|piece| piece.0);
        let mut ts: Vec<f64> = match curve {
            // まっすぐでも、壁の側の曲がり方は変わっていく
            Curve::Line { .. } => {
                let at = |k: u32| lo + (hi - lo) * f64::from(k) / f64::from(PARTS);
                (0..PARTS).map(at).collect()
            }
            _ => inside.collect(),
        };
        ts.push(hi);
        Track::through(curve, walls, Some((lo, hi)), ts)
    }

    fn through(
        curve: Curve,
        walls: [(Surface, f64); 2],
        window: Option<(f64, f64)>,
        ts: Vec<f64>,
    ) -> Result<Track> {
        const DEPTH: u32 = 8;
        let heights = [walls[0].1, walls[1].1];
        let mut out = Track {
            curve,
            window,
            walls: walls.map(|w| w.0),
            heights,
            sign: 1.0,
            nodes: vec![],
            seams: vec![],
        };
        let (p, velocity) = out.curve.passing(ts[0]);
        out.sign = dot(out.spot(p).ahead, velocity).signum();
        let node = |t: f64| -> Result<Node> {
            let ([g, h], [a, b]) = out.off(out.curve.point(t));
            if g.abs().max(h.abs()) > TOLERANCE {
                return Err(Error::Unsupported("壁からの離れが途中で変わる跡"));
            }
            if norm(cross(a, b)) < 1e-3 {
                return Err(Error::Unsupported("両側の面がほとんどなめらかにつながる縁の丸み"));
            }
            let spot = out.at(t);
            Ok(Node {
                t,
                s: 0.0,
                center: spot.center,
                ahead: spot.ahead,
                bend: out.change(&spot).bend,
            })
        };
        let mut nodes = vec![node(ts[0])?];
        for w in ts.windows(2) {
            let mut left = vec![(node(w[1])?, 0)];
            while let Some(&(next, depth)) = left.last() {
                let last = nodes[nodes.len() - 1];
                if depth < DEPTH && dot(last.ahead, next.ahead) < STEP.cos() {
                    left.push((node((last.t + next.t) / 2.0)?, depth + 1));
                    continue;
                }
                let s = last.s + distance(last.center, next.center);
                nodes.push(Node { s, ..next });
                left.pop();
            }
        }
        let piece = |t: f64| {
            let p = out.curve.point(t);
            [0, 1].map(|k| out.walls[k].piece(p))
        };
        // 節の両脇で壁の区画が違えば、継ぎ目
        let beside = 1e-7 * TAU;
        let is_seam = |n: &&Node| {
            let ends = !out.is_closed() && (n.t == nodes[0].t || n.t == nodes[nodes.len() - 1].t);
            !ends && piece(n.t - beside) != piece(n.t + beside)
        };
        let seams = nodes.iter().filter(is_seam).map(|n| n.s).collect();
        (out.nodes, out.seams) = (nodes, seams);
        Ok(out)
    }

    pub fn curve(&self) -> &Curve {
        &self.curve
    }

    pub fn walls(&self) -> &[Surface; 2] {
        &self.walls
    }

    pub fn heights(&self) -> [f64; 2] {
        self.heights
    }

    pub fn is_closed(&self) -> bool {
        self.window.is_none() && self.curve.is_periodic()
    }

    pub fn seams(&self) -> &[f64] {
        &self.seams
    }

    /// 節のパラメータ。
    pub fn stops(&self) -> impl Iterator<Item = f64> + '_ {
        self.nodes.iter().map(|n| n.t)
    }

    /// 節の、始まりからの長さ。
    pub fn lengths(&self) -> impl Iterator<Item = f64> + '_ {
        self.nodes.iter().map(|n| n.s)
    }

    pub fn length(&self) -> f64 {
        self.nodes[self.nodes.len() - 1].s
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
        self.settled(self.curve.point(t))
    }

    /// パラメータの所の様子と、進む速さ。
    ///
    /// 曲線は、壁をずらした面が当てはめで求まるとき、壁からの高さがわずかに（5e-8 mm まで）波打つ。点はいつも壁に合わせ直し、
    /// [`Track::nearest`] の答える中心と食い違わないようにする。
    pub fn passing(&self, t: f64) -> (Spot, f64) {
        let (p, velocity) = self.curve.passing(t);
        let spot = self.settled(p);
        let off = sub(p, spot.center);
        let speed = dot(velocity, spot.ahead);
        match norm(off) < EXACT {
            true => (spot, speed),
            // 離れた線は、曲がりの内側なら短く進む
            false => (spot, speed / (1.0 - dot(self.change(&spot).bend, off))),
        }
    }

    /// p を通って跡に直角な平面の上の、跡の点。
    fn settled(&self, p: P3) -> Spot {
        let mut c = p;
        for _ in 0..8 {
            let (off, normals) = self.off(c);
            let step = self.toward(off, normals);
            if norm(step) < EXACT {
                return self.seen(c, normals);
            }
            c = add(c, step);
        }
        self.spot(c)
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
    fn beside(&self, p: P3) -> (usize, f64) {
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
    ///
    /// 「2 つの壁からの高さ」と「p への向きが進む向きに直角」の 3 つを、空間の中で直に解く。跡を交線として解きながらその上を
    /// 探すと、解くのが二重になる。
    pub fn nearest(&self, p: P3) -> Spot {
        let (i, s) = self.beside(p);
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let (chord, r) = (sub(b.center, a.center), 1.0 - s);
        let long = norm(chord);
        // 両端での向きに合わせた 3 次式
        let lean = |n: &Node| sub(scale(n.ahead, long), chord);
        let bulge = sub(scale(lean(a), s * r * r), scale(lean(b), s * s * r));
        let mut c = add(along(a.center, chord, s), bulge);
        let bend = add(scale(a.bend, r), scale(b.bend, s));
        for _ in 0..30 {
            let (off, normals) = self.off(c);
            let ahead = unit(cross(normals[0], normals[1]));
            let to = sub(p, c);
            // 曲がりの内側では、進んだ分より速く近づく
            let forward = dot(to, ahead) / (1.0 - dot(to, bend)).max(0.1);
            // 遠い点では、見当の曲がり方が当てにならない
            let forward = forward.clamp(-long, long);
            let step = along(self.toward(off, normals), ahead, forward);
            c = add(c, step);
            if dot(step, step) < 1e-20 {
                return self.seen(c, normals);
            }
        }
        self.spot(c)
    }

    /// 跡の上の点のパラメータ。
    pub fn parameter(&self, center: P3) -> f64 {
        let t = self.curve.parameter(center);
        match self.window {
            Some((lo, hi)) if self.curve.is_periodic() => t + (((lo + hi) / 2.0 - t) / TAU).round() * TAU,
            _ => t,
        }
    }

    /// 開いた跡の端から、先へ出た長さ（始まりの側は負。端までなら 0）。
    pub fn over(&self, center: P3) -> f64 {
        if self.is_closed() {
            return 0.0;
        }
        let (i, s) = self.beside(center);
        let off = |n: &Node| dot(sub(center, n.center), n.ahead);
        match (i, s) {
            (0, 0.0) => off(&self.nodes[0]).min(0.0),
            (i, 1.0) if i + 2 == self.nodes.len() => off(&self.nodes[i + 1]).max(0.0),
            _ => 0.0,
        }
    }

    /// パラメータの所の、始まりからの長さ（節の間では、パラメータに比例させる）。端の先も同じ調子で続く。
    pub fn length_at(&self, t: f64) -> f64 {
        let t = if self.is_closed() { t.rem_euclid(TAU) } else { t };
        let i = self.span_of(|n| n.t <= t);
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        a.s + (b.s - a.s) * (t - a.t) / (b.t - a.t)
    }

    /// [`Track::length_at`] の逆と、長さが 1 増えたときのパラメータの進み。
    pub fn parameter_at(&self, s: f64) -> (f64, f64) {
        let s = if self.is_closed() {
            s.rem_euclid(self.length())
        } else {
            s
        };
        let i = self.span_of(|n| n.s <= s);
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let pace = (b.t - a.t) / (b.s - a.s);
        (a.t + (s - a.s) * pace, pace)
    }

    fn span_of(&self, is_before: impl Fn(&Node) -> bool) -> usize {
        self.nodes
            .partition_point(is_before)
            .clamp(1, self.nodes.len() - 1)
            - 1
    }
}
