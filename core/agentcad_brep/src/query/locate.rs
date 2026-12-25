//! 点が面・立体のどこにあるか。
//!
//! 面の中かどうかは、点から曲面の「縦の線」を下へたどり、縁を横切る回数の偶奇で決める。極のある曲面や縦にも 1 周する曲面では
//! 数え始めが決まらないので、最初に当たった縁のどちら側にいるかで決める。立体の中かどうかは、
//! 半直線を飛ばして最初に当たった面の表裏で決める。どちらも、曲面の種類を知らずに書ける。

use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;

use super::unroll::difference;
use crate::error::{Error, Result};
use crate::geom::{Crossings, Curve, Surface};
use crate::math::*;
use crate::topo::{Body, Coedge, Face, FaceId};

/// 縁の一部。曲線を `range.0` から `range.1` へ進む（減る向きでもよい）。端の座標は頂点のものを使い、隣と必ずそろえる。
#[derive(Clone, Debug)]
pub struct Span<'a> {
    pub curve: &'a Curve,
    pub range: (f64, f64),
    pub ends: [P3; 2],
    /// 直前に聞かれた向きと、折り返す所。平面やロフトの面では縦の線の向きがどこでも同じなので、点をいくつ調べても 1 回で済む
    turned: RefCell<Option<(P3, Turns)>>,
}

/// 折り返す所の、パラメータと点（進む順）。
type Turns = Rc<[(f64, P3)]>;

/// 高さの表を作るときの、縁の分け方。
const STEPS: usize = 32;

/// 縦の線が縁を横切る所。
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub v: f64,
    /// 縁が右（u の増える向き）へ進んでいるか。面の内側は縁の左なので、右へ進む縁の上側が内側
    pub rightward: bool,
}

impl<'a> Span<'a> {
    pub fn new(curve: &'a Curve, range: (f64, f64), ends: [P3; 2]) -> Span<'a> {
        Span {
            curve,
            range,
            ends,
            turned: RefCell::new(None),
        }
    }

    pub fn point(&self, s: f64) -> P3 {
        self.curve.point(self.range.0 + (self.range.1 - self.range.0) * s)
    }

    /// 点がこの縁の上にあるか。
    pub fn touches(&self, p: P3) -> bool {
        if self.ends.iter().any(|&e| distance(e, p) < TOLERANCE) {
            return true;
        }
        let t = self.curve.parameter(p);
        self.curve.ahead(self.range, t) <= (self.range.1 - self.range.0).abs()
            && self.curve.ahead(self.range, t) >= 0.0
            && distance(self.curve.point(t), p) < TOLERANCE
    }

    /// 途中で通る極の所（0〜1、進む順）。
    fn passes(&self, poles: &[P3]) -> Vec<f64> {
        let length = (self.range.1 - self.range.0).abs();
        let on = |&pole: &P3| {
            let t = self.curve.parameter(pole);
            let s = self.curve.ahead(self.range, t) / length;
            let is_inside = s > 0.0 && s < 1.0 && self.ends.iter().all(|&e| distance(e, pole) > TOLERANCE);
            (is_inside && distance(self.curve.point(t), pole) < TOLERANCE).then_some(s)
        };
        let mut out: Vec<f64> = poles.iter().filter_map(on).collect();
        out.sort_by(f64::total_cmp);
        out
    }

    /// 極で区切った縁。極に着く端は、ほんの少し手前で止める（`ends` は極のまま）。
    ///
    /// 極では横の位置 u が決まらない。手前で止めれば、どの縁の u も端まで決まり、極のまわりに残る扇形（[`fans_out`]）と
    /// ぴったりつながる。
    pub fn between_poles(&self, poles: &[P3]) -> Vec<Self> {
        /// 極から離しておく長さ。近すぎると、座標の丸めが u の大きなずれになる。離れたことによる体積の誤差は、この 3 乗ほど
        const GAP: f64 = 1e3 * TOLERANCE;
        let is_pole = |p: P3| poles.iter().any(|&o| distance(o, p) < TOLERANCE);
        if poles.is_empty() {
            return vec![self.clone()];
        }
        let t = |s: f64| self.range.0 + (self.range.1 - self.range.0) * s;
        let stops: Vec<(f64, P3)> = std::iter::once((0.0, self.ends[0]))
            .chain(self.passes(poles).into_iter().map(|s| (s, self.point(s))))
            .chain([(1.0, self.ends[1])])
            .collect();
        let part = |w: &[(f64, P3)]| {
            let ((a, p), (b, q)) = (w[0], w[1]);
            let middle = (a + b) / 2.0;
            let clear = |from: f64, pole: P3| {
                if !is_pole(pole) {
                    return from;
                }
                let far = |k: f64| distance(self.point(from + (middle - from) * k), pole);
                // 短い縁は、全部が `GAP` より近くにあることもある
                let gap = GAP.min(far(1.0) / 2.0);
                from + (middle - from) * bisect(|k| far(k) - gap, 0.0, 1.0, true)
            };
            Span::new(self.curve, (t(clear(a, p)), t(clear(b, q))), [p, q])
        };
        stops.windows(2).map(part).collect()
    }

    /// `pieces` 等分に、曲面 `surface` の上で横の向きが急に変わる所を足した分け方（0〜1。両端も入る）。
    ///
    /// 縁が極のすぐそばを通ると、u は短い間に半周ほど回る。1 歩で回る角度が大きいと、どちら回りかを取り違える。
    pub fn steps(&self, surface: &Surface, pieces: usize) -> Vec<f64> {
        /// 1 歩で回ってよい角度（rad）
        const TURN: f64 = 1.0;
        let even = |k: usize| k as f64 / pieces as f64;
        if surface.poles() == [None, None] || surface.period().is_none() {
            return (0..=pieces).map(even).collect();
        }
        let poles = poles(surface);
        let is_pole = |p: P3| poles.iter().any(|&o| distance(o, p) < TOLERANCE);
        let at = |s: f64| (s, self.point(s));
        let mut stops: Vec<f64> = (1..=pieces).map(even).chain(self.passes(&poles)).collect();
        stops.sort_by(f64::total_cmp);
        let mut out = vec![0.0];
        let mut from = at(0.0);
        for stop in stops {
            // まだ見ていない、先の点の山
            let mut ahead = vec![at(stop)];
            while let Some(&to) = ahead.last() {
                let turn = difference(surface.uv(to.1)[0], surface.uv(from.1)[0], surface.period());
                // 極では u が決まらない
                let is_known = !is_pole(from.1) && !is_pole(to.1);
                if is_known && turn.abs() > TURN && distance(from.1, to.1) > TOLERANCE {
                    ahead.push(at((from.0 + to.0) / 2.0));
                } else {
                    out.push(to.0);
                    from = to;
                    ahead.pop();
                }
            }
        }
        out
    }

    pub fn bounds(&self) -> Bounds {
        let mut out = Bounds::EMPTY;
        self.ends.iter().for_each(|&p| out.include(p));
        for k in 0..3 {
            let mut axis = [0.0; 3];
            axis[k] = 1.0;
            self.turns(axis).iter().for_each(|t| out.include(t.1));
        }
        out
    }

    /// n の向きに測って折り返す所のうち、範囲の中のもの。
    fn turns(&self, n: P3) -> Turns {
        if let Some((_, turns)) = self.turned.borrow().as_ref().filter(|t| t.0 == n) {
            return turns.clone();
        }
        let (length, sign) = (
            (self.range.1 - self.range.0).abs(),
            (self.range.1 - self.range.0).signum(),
        );
        let turns = self.curve.turns(n).into_iter();
        let mut at: Vec<f64> = turns
            .map(|t| self.curve.ahead(self.range, t))
            .filter(|&a| a > 0.0 && a < length)
            .collect();
        at.sort_by(f64::total_cmp);
        let at = at.into_iter().map(|a| self.range.0 + sign * a);
        let turns: Turns = at.map(|t| (t, self.curve.point(t))).collect();
        *self.turned.borrow_mut() = Some((n, turns.clone()));
        turns
    }

    /// 等間隔に [`STEPS`] に分けた所の高さ。[`Span::levels`] に渡す。
    pub fn heights(&self, surface: &Surface) -> Vec<f64> {
        let at = |i: usize| surface.uv(self.point(i as f64 / STEPS as f64))[1];
        (0..=STEPS).map(at).collect()
    }

    /// 高さ v の横の線との交わり: (u, 縁が上へ進んでいるか)。縦にも 1 周する曲面だけで使う。
    pub fn levels(&self, surface: &Surface, heights: &[f64], v: f64) -> Vec<(f64, bool)> {
        let level = |s: f64| difference(surface.uv(self.point(s))[1], v, surface.lap());
        let at = |i: usize| i as f64 / STEPS as f64;
        let mut out = Vec::new();
        for i in 0..STEPS {
            let [a, b] = [heights[i], heights[i + 1]].map(|h| difference(h, v, surface.lap()));
            // 裏側で −π から π へ飛ぶ所は、横切りではない
            if (a > 0.0) != (b > 0.0) && (a - b).abs() < 2.0 {
                let s = bisect(level, at(i), at(i + 1), b > 0.0);
                out.push((surface.uv(self.point(s))[0], b > 0.0));
            }
        }
        out
    }

    /// p を通る縦の線との交わり。折り返しの無い区間に分け、両端がちょうど線の上でも片側に数える。
    ///
    /// `corners` には、始まりの点と折り返す点を足す。縦の線がここをかすめると、縁に当たったかどうかが丸めで決まってしまう。
    ///
    /// 極 `poles` にはどの縦の線も集まるので、そこに着く縁は横切りに数えない。極のまわりは [`fans_out`] が見分ける。
    pub fn hits(
        &self,
        surface: &Surface,
        poles: &[P3],
        (p, right): (P3, P3),
        out: &mut Vec<Hit>,
        corners: &mut Vec<P3>,
    ) {
        let side = |q: P3| dot(sub(q, p), right);
        let is_pole = |q: P3| poles.iter().any(|&o| distance(o, q) < TOLERANCE);
        let mut from = (self.range.0, side(self.ends[0]), is_pole(self.ends[0]));
        corners.push(self.ends[0]);
        if self.curve.is_beside(p, right) {
            return;
        }
        let turns = self.turns(right);
        let stops = turns.iter().map(|&(t, q)| {
            corners.push(q);
            (t, side(q), is_pole(q))
        });
        for to in stops.chain([(self.range.1, side(self.ends[1]), is_pole(self.ends[1]))]) {
            // 折り返しの無い区間が極に着くなら、区間の全部が片側にある
            if !from.2 && !to.2 && (from.1 >= 0.0) != (to.1 >= 0.0) {
                let t = match self.curve {
                    Curve::Line { .. } => from.0 + (to.0 - from.0) * from.1 / (from.1 - to.1),
                    _ => bisect(|t| side(self.curve.point(t)), from.0, to.0, to.1 >= 0.0),
                };
                let q = self.curve.point(t);
                if surface.is_above(p, q) {
                    out.push(Hit {
                        v: surface.uv(q)[1],
                        rightward: to.1 >= 0.0,
                    });
                }
            }
            from = to;
        }
    }
}

/// 続いた縁を、極で区切る。
pub fn between_poles<'a>(ring: &[Span<'a>], poles: &[P3]) -> Vec<Span<'a>> {
    ring.iter().flat_map(|s| s.between_poles(poles)).collect()
}

/// 面の輪を、極で区切ったもの。
pub fn rings<'a>(body: &'a Body, face: &Face, poles: &[P3]) -> Vec<Vec<Span<'a>>> {
    let ring = |l: &Vec<Coedge>| l.iter().flat_map(|&c| body.run(c).between_poles(poles)).collect();
    face.loops.iter().map(ring).collect()
}

/// 曲面の極の点。
pub fn poles(surface: &Surface) -> Vec<P3> {
    let at = surface.poles().into_iter().flatten();
    at.map(|v| surface.point([0.0, v])).collect()
}

/// 縁が下の極（`up` なら上の極）を通ると、極のまわりは扇形に分かれる。輪の左にある扇形の、(始まりの向き, 広さ)。
///
/// `ring` は、極で区切った輪（[`Span::between_poles`]）。
pub fn fans(surface: &Surface, ring: &[Span], up: bool) -> Vec<(f64, f64)> {
    let Some(v) = surface.poles()[usize::from(up)] else {
        return vec![];
    };
    let pole = surface.point([0.0, v]);
    let angle = |s: &Span, k: f64| surface.uv(s.point(k))[0];
    let fan = |(i, inward): (usize, &Span)| {
        if distance(inward.ends[1], pole) > TOLERANCE {
            return None;
        }
        // 下の極では入った線から右へ、上の極では左へ、出る線まで
        let (a, b) = (angle(inward, 1.0), angle(&ring[(i + 1) % ring.len()], 0.0));
        let (from, to) = if up { (b, a) } else { (a, b) };
        // 同じ向きへ引き返すなら、極のまわり全部
        let wide = (to - from).rem_euclid(TAU);
        Some((from, if wide < 1e-6 { TAU } else { wide }))
    };
    ring.iter().enumerate().filter_map(fan).collect()
}

/// 極のまわりの向き u が、輪の左にあるか。輪が極を通らなければ `None`。
pub fn fans_out(surface: &Surface, ring: &[Span], up: bool, u: f64) -> Option<bool> {
    let fans = fans(surface, ring, up);
    (!fans.is_empty()).then(|| fans.iter().any(|(from, wide)| (u - from).rem_euclid(TAU) < *wide))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    In,
    Out,
    /// 面では縁の上、立体では表面の上
    On,
}

/// 面と、その縁。
pub struct Patch<'a> {
    pub surface: &'a Surface,
    pub flipped: bool,
    pub spans: Vec<Span<'a>>,
    /// 極で区切った輪
    rings: Vec<Vec<Span<'a>>>,
    poles: Vec<P3>,
    pub bounds: Bounds,
}

impl<'a> Patch<'a> {
    pub fn new(body: &'a Body, id: FaceId) -> Patch<'a> {
        let face = &body.faces()[id.index()];
        let coedges = face.loops.iter().flatten();
        let spans: Vec<Span> = coedges.map(|&c| body.run(c)).collect();
        // 縦の線がまっすぐな曲面では、面は縁（と極）の箱に収まる
        let mut bounds = spans.iter().fold(Bounds::EMPTY, |b, s| b.join(&s.bounds()));
        let poles = poles(&face.surface);
        match face.surface.bounds() {
            Some(whole) => bounds = whole,
            None => poles.iter().for_each(|&p| bounds.include(p)),
        }
        Patch {
            rings: rings(body, face, &poles),
            poles,
            surface: &face.surface,
            flipped: face.flipped,
            spans,
            bounds,
        }
    }

    /// 曲面の上の点が、面のどこにあるか。
    pub fn locate(&self, p: P3) -> Place {
        if !self.bounds.holds(p) {
            return Place::Out;
        }
        if self.spans.iter().any(|s| s.touches(p)) {
            return Place::On;
        }
        match self.is_inside(p, true) {
            true => Place::In,
            false => Place::Out,
        }
    }

    /// 縦の線を下（無ければ上）へたどって最初に当たる縁の、内側にいるか。
    fn is_inside(&self, p: P3, may_move: bool) -> bool {
        let surface = self.surface;
        let v = surface.uv(p)[1];
        let (p, hits) = self.upright(p);
        let [bottom, top] = surface.poles();
        if surface.lap().is_none() && bottom.is_none() && top.is_none() {
            return hits.iter().filter(|h| h.v < v).count() % 2 == 1;
        }
        let gap = |h: &Hit| match surface.lap() {
            Some(lap) => (v - h.v).rem_euclid(lap),
            None if h.v < v => v - h.v,
            None => f64::INFINITY,
        };
        let below = hits.iter().filter(|h| gap(h).is_finite());
        if let Some(h) = below.min_by(|a, b| gap(a).total_cmp(&gap(b))) {
            return h.rightward != self.flipped;
        }
        if let Some(h) = hits.iter().min_by(|a, b| a.v.total_cmp(&b.v)) {
            return h.rightward == self.flipped;
        }
        // この縦の線は縁に当たらない
        if self.spans.is_empty() {
            return true;
        }
        // 極まで同じ側にある。極を縁が通っていれば、どの扇形に入るか
        let u = surface.uv(p)[0];
        if let Some(is_left) = [false, true].into_iter().find_map(|up| self.at_pole(up, u)) {
            return is_left != self.flipped;
        }
        if bottom.is_some() && top.is_some() {
            // 下の極から、縁に当たる別の縦の線を上へたどる
            let up = |s: &Span| {
                let (_, hits) = self.upright(s.point(0.5));
                hits.into_iter().min_by(|a, b| a.v.total_cmp(&b.v))
            };
            return self
                .spans
                .iter()
                .find_map(up)
                .is_some_and(|h| h.rightward == self.flipped);
        }
        surface.lap().is_some() && may_move && self.is_inside_sideways(p)
    }

    /// p のすぐそばの縦の線が縁を横切る所と、その線の通る点。
    ///
    /// 縦の線が縁の角や折り返しに重なると、当たったかどうかが丸めで決まる。縁の上に無い点は、どの縁からも `TOLERANCE` より
    /// 離れているので、それより短いずれなら縁をまたがない。角にかからない線を、その中から選ぶ。極ではどの向きへ動くかで
    /// 縦の線が決まるので、動く向きも変えて試す。
    fn upright(&self, p: P3) -> (P3, Vec<Hit>) {
        // (右, 上) へのずれ
        const TRIES: [P2; 9] = [
            [0.0, 0.0],
            [0.31, 0.0],
            [-0.31, 0.4],
            [0.53, 0.2],
            [-0.53, -0.3],
            [0.17, -0.6],
            [-0.17, 0.6],
            [0.71, 0.3],
            [-0.71, -0.1],
        ];
        let ahead = self.surface.rightward(p);
        let up = cross(self.surface.normal(p), ahead);
        let (mut hits, mut corners) = (Vec::new(), Vec::new());
        let mut at = p;
        for [x, y] in TRIES {
            at = along(along(p, ahead, x * TOLERANCE), up, y * TOLERANCE);
            let right = self.surface.rightward(at);
            hits.clear();
            corners.clear();
            for s in self.rings.iter().flatten() {
                s.hits(self.surface, &self.poles, (at, right), &mut hits, &mut corners);
            }
            let is_pole = |q: P3| self.poles.iter().any(|&o| distance(o, q) < TOLERANCE);
            let grazes = |&q: &P3| dot(sub(q, at), right).abs() < 0.02 * TOLERANCE && !is_pole(q);
            if !corners.iter().any(grazes) {
                break;
            }
        }
        (at, hits)
    }

    /// 極のまわりの扇形のうち、向き u の所が、輪の左の側か。極を縁が通らなければ `None`。
    fn at_pole(&self, up: bool, u: f64) -> Option<bool> {
        let rings = self.rings.iter();
        rings
            .filter_map(|ring| fans_out(self.surface, ring, up, u))
            .reduce(|a, b| a || b)
    }

    /// 縦に 1 周しても縁に当たらないとき: 横へ進んで最初に当たる縁を見る。それも無ければ、縁のある縦の線まで横へ移る。
    fn is_inside_sideways(&self, p: P3) -> bool {
        /// 上へのずれ（`TOLERANCE` の何倍か）。横の線も、縁の角に重ならないものを選ぶ（[`Patch::upright`] と同じ理由）
        const TRIES: [f64; 5] = [0.0, 0.31, -0.31, 0.62, -0.62];
        let surface = self.surface;
        let [u, v] = surface.uv(p);
        let corners: Vec<f64> = self
            .spans
            .iter()
            .flat_map(|s| s.ends.map(|q| surface.uv(q)[1]))
            .collect();
        let climb = surface.climb();
        let is_clear = |v: &f64| {
            let grazes = |&c: &f64| difference(c, *v, surface.lap()).abs() * climb < 0.02 * TOLERANCE;
            !corners.iter().any(grazes)
        };
        let shifted = TRIES.iter().map(|y| v + y * TOLERANCE / climb);
        let v = shifted.into_iter().find(is_clear).unwrap_or(v);
        let levels = |s: &Span| s.levels(surface, &s.heights(surface), v);
        let all: Vec<(f64, bool)> = self.spans.iter().flat_map(levels).collect();
        let ahead = |w: f64| match surface.period() {
            Some(period) => (w - u).rem_euclid(period),
            None if w > u => w - u,
            None => f64::INFINITY,
        };
        match all.iter().min_by(|a, b| ahead(a.0).total_cmp(&ahead(b.0))) {
            // 横に 1 周しない曲面で、右に縁が無ければ外
            Some(&(w, rising)) => ahead(w).is_finite() && rising != self.flipped,
            None => {
                let q = surface.uv(self.spans[0].point(0.5));
                self.is_inside(surface.point([q[0], v]), false)
            }
        }
    }

    /// 外向きの法線。
    pub fn outward(&self, p: P3) -> P3 {
        scale(self.surface.normal(p), if self.flipped { -1.0 } else { 1.0 })
    }
}

/// 点の位置を何度も調べるための、立体（か、その殻）の面の一覧。
pub struct Scene<'a> {
    pub patches: Vec<Patch<'a>>,
}

impl<'a> Scene<'a> {
    pub fn new(body: &'a Body) -> Scene<'a> {
        let all: Vec<FaceId> = (0..body.faces().len() as u32).map(FaceId).collect();
        Scene::of(body, &all)
    }

    pub fn of(body: &'a Body, faces: &[FaceId]) -> Scene<'a> {
        Scene {
            patches: faces.iter().map(|&id| Patch::new(body, id)).collect(),
        }
    }

    /// 点の乗っている面。
    pub fn under(&self, p: P3) -> Option<&Patch<'a>> {
        self.patches
            .iter()
            .find(|f| f.bounds.holds(p) && f.surface.height(p).abs() < TOLERANCE && f.locate(p) != Place::Out)
    }

    pub fn locate(&self, p: P3) -> Result<Place> {
        if self.under(p).is_some() {
            return Ok(Place::On);
        }
        // 縁や、面にすれすれの所に当たったら、別の向きでやり直す
        const DIRECTIONS: [P3; 6] = [
            [0.267, 0.535, 0.802],
            [-0.707, 0.31, 0.636],
            [0.19, -0.93, 0.31],
            [0.81, 0.13, -0.57],
            [-0.33, -0.49, -0.81],
            [0.55, -0.23, 0.803],
        ];
        DIRECTIONS
            .iter()
            .find_map(|&d| self.look(p, unit(d)))
            .ok_or(Error::Unsupported("立体の内と外がはっきりしない形"))
    }

    /// 半直線が最初に当たる面の表裏。はっきりしなければ `None`。
    fn look(&self, p: P3, direction: P3) -> Option<Place> {
        let ray = Curve::Line { origin: p, direction };
        let mut first = (f64::INFINITY, Some(Place::Out));
        for face in self.patches.iter().filter(|f| f.bounds.is_hit_by(p, direction)) {
            let Crossings::At(at) = face.surface.crossings(&ray) else {
                return None;
            };
            for t in at {
                if t <= 0.0 || t >= first.0 {
                    continue;
                }
                let q = ray.point(t);
                let facing = dot(face.outward(q), direction);
                let found = match face.locate(q) {
                    Place::Out => continue,
                    Place::On => None,
                    Place::In if facing.abs() < 1e-4 => None,
                    Place::In if facing > 0.0 => Some(Place::In),
                    Place::In => Some(Place::Out),
                };
                first = (t, found);
            }
        }
        first.1
    }
}

/// 輪が (u, v) の図の上で囲む面積（目安）。外から見て反時計回り（外形）なら正、時計回り（穴）なら負。曲面を 1 周する輪は、
/// 面積を囲まないので `None`。
pub fn enclosed(body: &Body, id: FaceId, around: &[Coedge]) -> Option<f64> {
    let face = &body.faces()[id.index()];
    let runs = around.iter().map(|&c| body.run(c));
    let points = runs.flat_map(|s| {
        let steps = s.steps(&face.surface, 8);
        steps[1..].iter().map(|&k| s.point(k)).collect::<Vec<_>>()
    });
    let points: Vec<P2> = points.map(|p| face.surface.uv(p)).collect();
    let turns = [face.surface.period(), face.surface.lap()];
    // 1 周する向きでは、前の点からの差を足していく
    let (mut at, mut area) = ([0.0; 2], 0.0);
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        let next = [0, 1].map(|k| at[k] + difference(q[k], p[k], turns[k]));
        area += cross2(at, next) / 2.0;
        at = next;
    }
    let is_closed = norm2(at) < 1e-3 * (1.0 + points.iter().map(|&p| norm2(p)).fold(0.0, f64::max));
    is_closed.then_some(if face.flipped { -area } else { area })
}

/// 面の輪が、正しく入れ子になっているか。線が交わらなくても、広がった穴が外形やほかの穴を丸ごと飲み込んだり、1 周する 2 つの縁の
/// 上下が入れ替わったりすることがある。
///
/// 外形は、輪の並び順や大きさでなく、回る向きで見分ける（飲み込んだ穴は、外形より大きい）。
pub fn is_nested(body: &Body, id: FaceId) -> bool {
    let face = &body.faces()[id.index()];
    let surface = &face.surface;
    let areas: Vec<Option<f64>> = face.loops.iter().map(|l| enclosed(body, id, l)).collect();
    let is_flat = surface.period().or(surface.lap()).is_none();
    if is_flat && areas.iter().filter(|a| a.is_some_and(|a| a > 0.0)).count() != 1 {
        return false;
    }
    // 広さが輪だけで決まるのは、極を含まない面。極があっても、1 周する縁が上下にそろい、極に触れていなければ、極は外にある
    let ends = poles(surface);
    let is_between = || {
        let mut runs = face.loops.iter().flatten().map(|&c| body.run(c));
        let around = areas.iter().filter(|a| a.is_none()).count();
        around == 2 && runs.all(|s| !ends.iter().any(|&pole| s.touches(pole)))
    };
    let is_belt = surface.period().is_some() && surface.lap().is_none() && (ends.is_empty() || is_between());
    if is_belt && spread(body, id) <= 0.0 {
        return false;
    }
    let is_hole = |k: &usize| areas[*k].is_none_or(|a| a < 0.0) && (is_flat || areas[*k].is_some());
    (0..areas.len()).filter(is_hole).all(|k| {
        let others = face.loops.iter().enumerate().filter(|(i, _)| *i != k);
        let mut rest = Patch::new(body, id);
        let runs = others.map(|(_, l)| l.iter().map(|&c| body.run(c)).collect::<Vec<_>>());
        let runs: Vec<_> = runs.collect();
        rest.rings = runs.iter().map(|r| between_poles(r, &rest.poles)).collect();
        rest.spans = runs.concat();
        rest.locate(body.edge(face.loops[k][0].edge).point(0.5)) == Place::In
    })
}

/// 横にだけ 1 周する面の、(u, v) の図の上での広さ（目安）。上と下の縁が入れ替わっていれば負になる。
fn spread(body: &Body, id: FaceId) -> f64 {
    let face = &body.faces()[id.index()];
    let along = |s: Span| {
        let at = s.steps(&face.surface, 8);
        let at: Vec<P2> = at.iter().map(|&k| face.surface.uv(s.point(k))).collect();
        let strip =
            |w: &[P2]| -(w[0][1] + w[1][1]) / 2.0 * difference(w[1][0], w[0][0], face.surface.period());
        at.windows(2).map(strip).sum::<f64>()
    };
    let area: f64 = face.loops.iter().flatten().map(|&c| along(body.run(c))).sum();
    if face.flipped {
        -area
    } else {
        area
    }
}
