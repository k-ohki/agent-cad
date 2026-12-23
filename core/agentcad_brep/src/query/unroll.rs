//! 面を平らに広げた図（横が u、縦が v）。
//!
//! 曲面の (u, v) は、1 周する所で値が飛び、極では u が決まらない。輪に沿って値をつなぎ直し、面が 1 枚の多角形（と穴）に
//! なるように並べるのが、ここの仕事。曲面の種類は見分けず、[`Form`](crate::geom::Form) の答えること（横と縦の周期、極）だけを使う。
//!
//! | 縁 | 広げ方 |
//! |---|---|
//! | ふつうの外形と穴 | そのまま写す |
//! | 1 周する輪が 2 つ（帯） | 下の縁から上の縁へ切れ目を入れて、長方形のように開く |
//! | 1 周する輪が 1 つ（球のふた・円すい） | 足りないほうの縁を、極の 1 点を引き伸ばした線で補う |
//! | 外形が無い（球やトーラスのほとんど全部） | 両方の縁を、極か、適当な高さの線で補う |

use std::f64::consts::PI;

use crate::error::{Error, Result};
use crate::math::*;
use crate::query::locate::Span;
use crate::topo::{Body, Coedge, Face};

/// 面を平らに広げた図。外から見た向き（裏返しの面では上下が逆）で、外形が反時計回りになる。
pub struct Map {
    pub at: Vec<P2>,
    /// 図の点ごとの、メッシュの点の番号。切れ目の上の点は、図に 2 回現れる
    pub number: Vec<usize>,
    /// 先頭が外形
    pub loops: Vec<Vec<usize>>,
    view: View,
}

/// 図の座標と (u, v) の対応。
#[derive(Clone, Copy)]
struct View {
    flipped: bool,
    /// 縦に 1 周する輪で縁取られた面（管の輪切り）では、図を 90° 回し、1 周を横に見る
    turned: bool,
}

impl View {
    fn place(self, [u, v]: P2) -> P2 {
        let v = if self.flipped { -v } else { v };
        if self.turned {
            [v, -u]
        } else {
            [u, v]
        }
    }

    fn uv(self, [x, y]: P2) -> P2 {
        let [u, v] = if self.turned { [-y, x] } else { [x, y] };
        [u, if self.flipped { -v } else { v }]
    }
}

/// 図に写した輪。`turns` は、進む間に横に何周したか。
#[derive(Clone)]
struct Ring {
    at: Vec<P2>,
    number: Vec<usize>,
    turns: i32,
}

impl Ring {
    fn area(&self) -> f64 {
        let n = self.at.len();
        let part = |i: usize| cross2(self.at[i], self.at[(i + 1) % n]);
        (0..n).map(part).sum::<f64>() / 2.0
    }

    /// `ring` を点 `from` から 1 周した点を足す。始まりの点は、最後にもう一度入る。
    fn follow(&mut self, ring: &Ring, from: usize, by: f64, period: f64) {
        let n = ring.at.len();
        for k in from..=from + n {
            let gone = f64::from(ring.turns) * period * (k / n) as f64;
            let [x, y] = ring.at[k % n];
            self.at.push([x + by + gone, y]);
            self.number.push(ring.number[k % n]);
        }
    }

    fn shifted(mut self, by: P2) -> Ring {
        self.at.iter_mut().for_each(|p| *p = [p[0] + by[0], p[1] + by[1]]);
        self
    }

    fn middle(&self) -> f64 {
        self.at.iter().map(|p| p[1]).sum::<f64>() / self.at.len() as f64
    }
}

/// `value` に周期を足し引きして、`last` にいちばん近くする。
pub fn near(value: f64, last: f64, period: Option<f64>) -> f64 {
    match period {
        Some(period) => value - ((value - last) / period).round() * period,
        None => value,
    }
}

/// 図を作るときに要るもの。
struct Sheet<'a> {
    face: &'a Face,
    view: View,
    /// 横・縦の 1 周分
    period: Option<f64>,
    lap: Option<f64>,
    /// 下の端・上の端の極の高さ
    poles: [Option<f64>; 2],
    /// 弦の離れを守れる、辺の幅と高さ
    fine: P2,
}

impl Map {
    /// `edges` はエッジごとの折れ線、`fine` は (u, v) の向きに辺がまたいでよい長さ。切れ目や極の点は `points` に足す。
    ///
    /// 縁の折れ線が粗すぎて輪の向きが本当の縁と逆に見えるときは `None`。
    pub fn unrolled(
        body: &Body,
        face: &Face,
        edges: &[Vec<usize>],
        points: &mut Vec<P3>,
        fine: P2,
    ) -> Result<Option<Map>> {
        let surface = &face.surface;
        let upright = View {
            flipped: face.flipped,
            turned: false,
        };
        let mut sheet = Sheet {
            face,
            view: upright,
            period: surface.period(),
            lap: surface.lap(),
            poles: match (surface.poles(), face.flipped) {
                (poles, false) => poles,
                ([a, b], true) => [b.map(|v| -v), a.map(|v| -v)],
            },
            fine,
        };
        let rings =
            |s: &Sheet| -> Vec<Ring> { face.loops.iter().map(|l| s.ring(l, edges, points)).collect() };
        let mut all = rings(&sheet);
        if sheet.lap.is_some() && !all.is_empty() && all.iter().all(|r| r.turns == 0) {
            sheet.view.turned = true;
            std::mem::swap(&mut sheet.period, &mut sheet.lap);
            sheet.fine = [fine[1], fine[0]];
            let turned = rings(&sheet);
            // どちら向きにも 1 周する輪が無ければ、穴のあいだに切る線の通るほうの向き
            let is_open = |all: &[Ring], lap: Option<f64>| {
                all.iter().any(|r| r.area() > 0.0) || lap.is_some_and(|lap| free_level(all, lap).is_some())
            };
            let better = !is_open(&all, sheet.period) && is_open(&turned, sheet.lap);
            match better || turned.iter().any(|r| r.turns != 0) {
                true => all = turned,
                false => {
                    sheet.view = upright;
                    std::mem::swap(&mut sheet.period, &mut sheet.lap);
                    sheet.fine = fine;
                }
            }
        }
        // 球やトーラスでは、輪が外形か穴かを向きだけで決める
        let is_closed = sheet.lap.is_some() || sheet.poles.iter().all(Option::is_some);
        let is_sound = |(l, ring): (&Vec<Coedge>, &Ring)| {
            let true_area = sheet.area(l.iter().map(|&c| body.run(c)));
            ring.turns != 0 || true_area.is_none_or(|a| (a > 0.0) == (ring.area() > 0.0))
        };
        if is_closed && !face.loops.iter().zip(&all).all(is_sound) {
            return Ok(None);
        }
        sheet.lay(all, points).map(Some)
    }

    pub fn uv(&self, at: P2) -> P2 {
        self.view.uv(at)
    }
}

impl Sheet<'_> {
    fn ring(&self, l: &[Coedge], edges: &[Vec<usize>], points: &[P3]) -> Ring {
        let mut number: Vec<usize> = Vec::new();
        for c in l {
            // 要素の終点は次の要素の始点なので、1 つずつ除く
            let path = &edges[c.edge.index()];
            let inner = path.len() - 1;
            match c.forward {
                true => number.extend(&path[..inner]),
                false => number.extend(path[1..].iter().rev()),
            }
        }
        let mut at: Vec<P2> = number
            .iter()
            .map(|&k| self.view.place(self.face.surface.uv(points[k])))
            .collect();
        self.open_poles(&mut at, &mut number);
        for i in 1..at.len() {
            // 極の上を渡る所は、向きの決まった長さなので、つなぎ直さない
            if number[i] != number[i - 1] {
                at[i][0] = near(at[i][0], at[i - 1][0], self.period);
            } else {
                at[i][0] = self.across_pole(at[i], at[i - 1]);
            }
            at[i][1] = near(at[i][1], at[i - 1][1], self.lap);
        }
        // 極を引き伸ばした線にも、細かさを守って点を置く
        for i in (1..at.len()).rev().filter(|_| self.period.is_some()) {
            if number[i] == number[i - 1] {
                let (from, to, k) = (at[i - 1], at[i], number[i]);
                let n = ((to[0] - from[0]) / self.fine[0]).abs().ceil().max(1.0) as usize;
                let step = |j: usize| [from[0] + (to[0] - from[0]) * j as f64 / n as f64, from[1]];
                at.splice(i..i, (1..n).map(step));
                number.splice(i..i, (1..n).map(|_| k));
            }
        }
        let (first, last) = (at[0], at[at.len() - 1]);
        let turns = match self.period {
            Some(period) => ((near(first[0], last[0], self.period) - first[0]) / period).round() as i32,
            None => 0,
        };
        Ring { at, number, turns }
    }

    /// 本当の縁が図で囲む面積。極を通る輪では `None`。
    fn area<'b>(&self, spans: impl Iterator<Item = Span<'b>>) -> Option<f64> {
        const PIECES: usize = 24;
        let on = |s: &Span, k: usize| {
            self.view
                .place(self.face.surface.uv(s.point(k as f64 / PIECES as f64)))
        };
        let mut at: Vec<P2> = spans
            .flat_map(|s| (0..PIECES).map(|k| on(&s, k)).collect::<Vec<_>>())
            .collect();
        if at.iter().any(|p| self.pole_at(p[1]).is_some()) {
            return None;
        }
        for i in 1..at.len() {
            let last = at[i - 1];
            at[i] = [
                near(at[i][0], last[0], self.period),
                near(at[i][1], last[1], self.lap),
            ];
        }
        // 大きさの近い数の引き算にならないよう、最初の点から測る
        let from = *at.first()?;
        let part = |w: &[P2]| cross2(sub2(w[0], from), sub2(w[1], from));
        Some(at.windows(2).map(part).sum::<f64>() / 2.0)
    }

    fn pole_at(&self, y: f64) -> Option<usize> {
        let close = |k: &usize| self.poles[*k].is_some_and(|v| (v - y).abs() < 1e-7);
        [0, 1].into_iter().find(close)
    }

    /// 極を通る輪では、極の点を 2 つに分ける。入ってきた縦の線の下端と、出ていく縦の線の下端。
    fn open_poles(&self, at: &mut Vec<P2>, number: &mut Vec<usize>) {
        let mut i = 0;
        while i < at.len() {
            if self.pole_at(at[i][1]).is_some() && at.len() > 1 {
                let n = at.len();
                let (before, after) = (at[(i + n - 1) % n][0], at[(i + 1) % n][0]);
                let y = at[i][1];
                at[i][0] = before;
                at.insert(i + 1, [after, y]);
                number.insert(i + 1, number[i]);
                i += 1;
            }
            i += 1;
        }
    }

    /// 極を渡った先の横の位置。面は左にあるので、下の極では右へ、上の極では左へ渡る。
    fn across_pole(&self, [x, y]: P2, [from, _]: P2) -> f64 {
        let Some(period) = self.period else { return x };
        match self.pole_at(y) {
            Some(0) => from + (x - from).rem_euclid(period),
            _ => from - (from - x).rem_euclid(period),
        }
    }

    /// 輪を並べて、外形 1 つと穴にする。
    fn lay(&self, rings: Vec<Ring>, points: &mut Vec<P3>) -> Result<Map> {
        let (around, mut rest): (Vec<Ring>, Vec<Ring>) = rings.into_iter().partition(|r| r.turns != 0);
        let most = (0..rest.len()).max_by(|&i, &j| rest[i].area().total_cmp(&rest[j].area()));
        let is_closed = self.lap.is_some() || self.poles.iter().all(Option::is_some);
        let outer = match most {
            Some(i) if around.is_empty() && (!is_closed || rest[i].area() > 0.0) => rest.swap_remove(i),
            _ => self.band(around, &mut rest, points)?,
        };
        let mut map = Map {
            at: vec![],
            number: vec![],
            loops: vec![],
            view: self.view,
        };
        const LAPS: [f64; 5] = [0.0, 1.0, -1.0, 2.0, -2.0];
        let (width, height) = (self.period.unwrap_or(0.0), self.lap.unwrap_or(0.0));
        let holes: Vec<Ring> = rest
            .into_iter()
            .map(|hole| {
                let shifts = LAPS.iter().flat_map(|i| LAPS.map(|j| [i * width, j * height]));
                let p = hole.at[0];
                let fits = |by: &P2| winds_around(&outer.at, [p[0] + by[0], p[1] + by[1]]);
                let by = shifts.into_iter().find(fits).unwrap_or([0.0; 2]);
                hole.shifted(by)
            })
            .collect();
        for ring in std::iter::once(outer).chain(holes) {
            let first = map.at.len();
            map.at.extend(ring.at);
            map.number.extend(ring.number);
            map.loops.push((first..map.at.len()).collect());
        }
        Ok(map)
    }

    /// 1 周する帯を、切り開いて 1 つの輪にする。
    fn band(&self, around: Vec<Ring>, rest: &mut Vec<Ring>, points: &mut Vec<P3>) -> Result<Ring> {
        let broken = || Error::Broken("1 周する面の縁がそろっていません".into());
        let period = self.period.ok_or_else(broken)?;
        let (lows, highs): (Vec<Ring>, Vec<Ring>) = around.into_iter().partition(|r| r.turns > 0);
        let sound = |r: &[Ring]| r.len() <= 1 && r.iter().all(|r| r.turns.abs() == 1);
        if !sound(&lows) || !sound(&highs) {
            return Err(broken());
        }
        let (mut low, high) = match (lows.into_iter().next(), highs.into_iter().next(), self.lap) {
            (Some(low), Some(high), None) => (low, high),
            (Some(low), Some(high), Some(lap)) => {
                let gap = high.middle() - low.middle();
                (low, high.shifted([0.0, gap.rem_euclid(lap) - gap]))
            }
            (None, None, Some(lap)) => {
                let low = self.level(rest, lap, period, points)?;
                let mut high = low.clone().shifted([0.0, lap]);
                high.at.reverse();
                high.number.reverse();
                high.turns = -1;
                (low, high)
            }
            (low, high, None) => {
                let mut pole = |k: usize, like: Option<&Ring>| -> Result<Ring> {
                    let y = self.poles[k].ok_or_else(broken)?;
                    let number = points.len();
                    points.push(self.face.surface.point(self.view.uv([0.0, y])));
                    let turns = if k == 0 { 1 } else { -1 };
                    // 向かいの縁と同じ所に点を置くと、極に集まる三角形がきれいに並ぶ
                    let mut at: Vec<P2> = match like {
                        Some(ring) => one_way(ring.at.iter().rev().map(|p| p[0]), f64::from(turns), period)
                            .map(|x| [x, y])
                            .collect(),
                        None => self.steps(period).map(|x| [x, y]).collect(),
                    };
                    if like.is_none() && k == 1 {
                        at.reverse();
                    }
                    Ok(Ring {
                        number: vec![number; at.len()],
                        at,
                        turns,
                    })
                };
                match (low, high) {
                    (Some(low), None) => {
                        let high = pole(1, Some(&low))?;
                        (low, high)
                    }
                    (None, Some(high)) => (pole(0, Some(&high))?, high),
                    _ => (pole(0, None)?, pole(1, None)?),
                }
            }
            _ => return Err(broken()),
        };
        if let Some(lap) = self.lap {
            // 穴も、下の縁のすぐ上の 1 周に入れる
            for hole in rest.iter_mut() {
                let [x, y] = hole.at[0];
                if let Some((up, from)) = above(&low, [x, y], period, lap) {
                    hole.at.iter_mut().for_each(|p| p[1] += from + up - y);
                }
            }
        }
        loop {
            if let Some(ring) = self.slit(&low, &high, rest, period, points) {
                return Ok(ring);
            }
            // 穴がほとんど 1 周していて、まっすぐ届かない。穴を下の縁につないで、そこから見る
            self.absorb(&mut low, &high, rest, period, points)
                .ok_or_else(|| Error::Broken("1 周する面を切り開けません".into()))?;
        }
    }

    /// 1 周を、細かさを守って等分した横の位置。
    fn steps(&self, period: f64) -> impl Iterator<Item = f64> {
        let n = (period / self.fine[0]).ceil().max(3.0) as usize;
        (0..n).map(move |i| period * i as f64 / n as f64)
    }

    /// どの穴も横切らない高さの線。
    fn level(&self, holes: &[Ring], lap: f64, period: f64, points: &mut Vec<P3>) -> Result<Ring> {
        let y = free_level(holes, lap).ok_or(Error::Unsupported("穴が縦に 1 周するほど並んだトーラス"))?;
        let first = points.len();
        let at: Vec<P2> = self.steps(period).map(|x| [x, y]).collect();
        points.extend(at.iter().map(|&p| self.face.surface.point(self.view.uv(p))));
        Ok(Ring {
            number: (first..points.len()).collect(),
            at,
            turns: 1,
        })
    }

    /// p から q までの途中の点。長い切れ目は曲面から離れるので、細かく分ける。
    fn between(&self, p: P2, q: P2, points: &mut Vec<P3>) -> Vec<(P2, usize)> {
        let size = ((q[0] - p[0]) / self.fine[0])
            .abs()
            .max(((q[1] - p[1]) / self.fine[1]).abs());
        let n = size.ceil().max(1.0) as usize;
        let step = |i: usize| {
            let s = i as f64 / n as f64;
            let at = [p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s];
            points.push(self.face.surface.point(self.view.uv(at)));
            (at, points.len() - 1)
        };
        (1..n).map(step).collect()
    }

    /// 下の縁を 1 周 → 切れ目 → 上の縁を 1 周 → 切れ目。
    fn slit(
        &self,
        low: &Ring,
        high: &Ring,
        holes: &[Ring],
        period: f64,
        points: &mut Vec<P3>,
    ) -> Option<Ring> {
        let walls: Vec<&Ring> = [low, high].into_iter().chain(holes).collect();
        let (i, j, by) = sight(low, high, &walls, period)?;
        let top = [high.at[j][0] + by, high.at[j][1]];
        let cut = self.between(low.at[i], top, points);
        let mut out = Ring {
            at: vec![],
            number: vec![],
            turns: 0,
        };
        // 下は右へ、上は左へ 1 周する。始まりの点を、最後にもう一度置く
        out.follow(low, i, 0.0, period);
        for &([x, y], k) in &cut {
            out.at.push([x + period, y]);
            out.number.push(k);
        }
        out.follow(high, j, by + period, period);
        for &(p, k) in cut.iter().rev() {
            out.at.push(p);
            out.number.push(k);
        }
        Some(out)
    }

    /// 見える所にある穴を 1 つ、下の縁につなぐ。下の縁 → 橋 → 穴を 1 周 → 橋 → 下の縁の続き。
    fn absorb(
        &self,
        low: &mut Ring,
        high: &Ring,
        holes: &mut Vec<Ring>,
        period: f64,
        points: &mut Vec<P3>,
    ) -> Option<()> {
        let walls: Vec<&Ring> = [&*low, high].into_iter().chain(&*holes).collect();
        let found = |(h, hole): (usize, &Ring)| Some((h, sight(low, hole, &walls, period)?));
        let (h, (i, j, by)) = holes.iter().enumerate().find_map(found)?;
        let hole = holes.swap_remove(h);
        let cut = self.between(low.at[i], [hole.at[j][0] + by, hole.at[j][1]], points);
        let mut out = Ring {
            at: low.at[..=i].to_vec(),
            number: low.number[..=i].to_vec(),
            turns: low.turns,
        };
        let add = |out: &mut Ring, (p, k): (P2, usize)| {
            out.at.push(p);
            out.number.push(k);
        };
        cut.iter().for_each(|&c| add(&mut out, c));
        out.follow(&hole, j, by, period);
        cut.iter().rev().for_each(|&c| add(&mut out, c));
        out.at.extend(&low.at[i..]);
        out.number.extend(&low.number[i..]);
        *low = out;
        Some(())
    }
}

/// どの穴も横切らない高さ。
fn free_level(holes: &[Ring], lap: f64) -> Option<f64> {
    const TRIES: usize = 48;
    let spans: Vec<P2> = holes
        .iter()
        .map(|h| {
            let heights = h.at.iter().map(|p| p[1]);
            heights.fold([f64::MAX, f64::MIN], |[lo, hi], y| [lo.min(y), hi.max(y)])
        })
        .collect();
    let is_free = |y: &f64| {
        spans
            .iter()
            .all(|[lo, hi]| (y - lo).rem_euclid(lap) > hi - lo + 1e-3)
    };
    (0..TRIES).map(|k| lap * k as f64 / TRIES as f64).find(is_free)
}

/// 点 p のすぐ下（縦に何周分ずれていてもよい）で、1 周する輪 `low` を横切る所からの高さと、その横切りの高さ。
fn above(low: &Ring, p: P2, period: f64, lap: f64) -> Option<(f64, f64)> {
    let n = low.at.len();
    let crossing = |i: usize| {
        let (a, mut b) = (low.at[i], low.at[(i + 1) % n]);
        if i + 1 == n {
            b[0] += f64::from(low.turns) * period;
        }
        let x = p[0] + ((a[0].min(b[0]) - p[0]) / period).ceil() * period;
        let y = a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]);
        (x <= a[0].max(b[0]) && a[0] != b[0]).then(|| ((p[1] - y).rem_euclid(lap), y))
    };
    (0..n).filter_map(crossing).min_by(|a, b| a.0.total_cmp(&b.0))
}

/// 縁 a の点 i から、縁 b の点 j（横に `by` ずらした所）が、どの縁にもさえぎられずに見える組 (i, j, by)。
fn sight(a: &Ring, b: &Ring, walls: &[&Ring], period: f64) -> Option<(usize, usize, f64)> {
    let lap = |i: usize, j: usize| ((a.at[i][0] - b.at[j][0]) / period).round() * period;
    let aside = |i: usize, j: usize| (a.at[i][0] - b.at[j][0] - lap(i, j)).abs();
    let (n, m) = (a.at.len(), b.at.len());
    // a の点ごとに、いちばん横にずれない b の点を試す。どれもだめなら、総当たり
    let nearest = |i: usize| (0..m).min_by(|&j, &k| aside(i, j).total_cmp(&aside(i, k)));
    let straight = (0..n).filter_map(|i| Some((i, nearest(i)?)));
    let mut pairs = straight.chain((0..n).flat_map(|i| (0..m).map(move |j| (i, j))));
    let crosses = |p: P2, q: P2, ring: &Ring| {
        let n = ring.at.len();
        (0..n).any(|i| {
            let (r, mut s) = (ring.at[i], ring.at[(i + 1) % n]);
            if i + 1 == n {
                s[0] += f64::from(ring.turns) * period;
            }
            // 何周目に写したかで、ずれているかもしれない
            [-2.0, -1.0, 0.0, 1.0, 2.0].into_iter().any(|k| {
                let shift = |c: P2| [c[0] + k * period, c[1]];
                segments_cross(p, q, shift(r), shift(s))
            })
        })
    };
    let (i, j) = pairs.find(|&(i, j)| {
        let (p, q) = (a.at[i], [b.at[j][0] + lap(i, j), b.at[j][1]]);
        p[1] < q[1] && !walls.iter().any(|r| crosses(p, q, r))
    })?;
    Some((i, j, lap(i, j)))
}

/// 2 つの線分が、端以外で交わるか触れるか。
fn segments_cross(p: P2, q: P2, r: P2, s: P2) -> bool {
    let turn = |a: P2, b: P2, c: P2| cross2(sub2(b, a), sub2(c, a));
    let (a, b) = (turn(p, q, r), turn(p, q, s));
    let (c, d) = (turn(r, s, p), turn(r, s, q));
    if [p, q].iter().any(|e| *e == r || *e == s) {
        return false;
    }
    a * b <= 0.0 && c * d <= 0.0 && (a != b || c != d)
}

/// 点が輪の中にあるか（横切りの偶奇）。
fn winds_around(ring: &[P2], p: P2) -> bool {
    let n = ring.len();
    let crossed = (0..n).filter(|&i| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossed.count() % 2 == 1
}

/// 横の位置のうち、`sign` の向きへ 1 周の中で進むものだけ。縁が行って戻る所は飛ばす。
fn one_way(at: impl Iterator<Item = f64>, sign: f64, period: f64) -> impl Iterator<Item = f64> {
    let mut reach: Option<(f64, f64)> = None;
    at.filter(move |&x| {
        let ahead = |from: f64| (x - from) * sign;
        let is_next = reach.is_none_or(|(first, last)| ahead(last) > 1e-9 && ahead(first) < period - 1e-9);
        if is_next {
            reach = Some((reach.map_or(x, |r| r.0), x));
        }
        is_next
    })
}

/// 角度の差を −π 以上 π 未満にする（1 周しない向きでは、そのまま）。
pub fn difference(a: f64, b: f64, period: Option<f64>) -> f64 {
    match period {
        Some(period) => (a - b + PI).rem_euclid(period) - PI,
        None => a - b,
    }
}
