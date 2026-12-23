//! 図面を「描く要素の一覧」にする（D60）。画面（drawing.js）・PDF・DXF が同じ一覧を使う。
//!
//! ビューと寸法の要素は、ビューの位置からの相対座標（画面でビューをドラッグしている間、サーバに聞かずに動かせる）。
//! [`flatten`] で用紙の座標にする。

use std::sync::Arc;

use serde::Serialize;

use super::document::{
    Detail, Dim, DimKind, Direction, Drawing, DrawnFor, Scale, Section, Side, View, MARGIN, TITLE,
};
use super::draft::{DimText, DraftLook};
use super::pdf::length;
use super::view::{Form, Line, Segment, Snap, ViewGeometry};
use super::{dot2, left_of, length2, minus, plus, short, times};
use crate::curves2::P2;
use crate::error::Result;
use crate::geom::scale;

/// 寸法の文字の高さ。
const TEXT_H: f64 = 3.5;
const ARROW: P2 = [3.0, 1.0];
/// 寸法補助線の、形とのすき間と、寸法線からのはみ出し。
const EXTENSION_GAP: f64 = 1.0;
const EXTENSION_OVER: f64 = 2.0;
/// 断面図・詳細図の記号の高さ。
const LABEL_H: f64 = 5.0;
/// 中心線を形からはみ出させる長さ。
const CENTER_OVER: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// 図枠
    Frame,
    /// 表題欄
    Title,
    /// 外形線
    Visible,
    /// 隠線
    Hidden,
    /// 寸法
    Dim,
    /// 切り口の輪郭と、切断線の端
    Section,
    Hatch,
    /// 中心線・中心マーク・切断線（一点鎖線）
    Center,
    /// 細線・文字（用紙に描いた線。D115）
    Thin,
    /// 想像線（二点鎖線）
    Phantom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Align {
    #[serde(rename = "l")]
    Left,
    #[serde(rename = "c")]
    Center,
    #[serde(rename = "r")]
    Right,
}

/// 描く要素。座標は mm、角度は度（反時計回り）。
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Item {
    Lines {
        layer: Layer,
        segs: Vec<Segment>,
    },
    Circle {
        layer: Layer,
        c: P2,
        r: f64,
    },
    Arc {
        layer: Layer,
        c: P2,
        r: f64,
        a0: f64,
        a1: f64,
    },
    /// 折れ線（スプライン・楕円）
    Path {
        layer: Layer,
        pts: Vec<P2>,
    },
    /// 塗りつぶし（矢印）
    Poly {
        layer: Layer,
        pts: [P2; 3],
    },
    /// `p` は下端の基準点、`h` は文字の高さ
    Text {
        layer: Layer,
        p: P2,
        h: f64,
        s: String,
        align: Align,
        angle: f64,
    },
}

impl Item {
    pub fn layer(&self) -> Layer {
        match self {
            Item::Lines { layer, .. }
            | Item::Circle { layer, .. }
            | Item::Arc { layer, .. }
            | Item::Path { layer, .. }
            | Item::Poly { layer, .. }
            | Item::Text { layer, .. } => *layer,
        }
    }

    /// `by` ずらして `k` 倍する。
    fn moved(&self, by: P2, k: f64) -> Item {
        let at = |p: P2| times(plus(p, by, 1.0), k);
        let mut item = self.clone();
        match &mut item {
            Item::Lines { segs, .. } => {
                for s in segs {
                    let ([a, b], [c, d]) = (at([s[0], s[1]]), at([s[2], s[3]]));
                    *s = [a, b, c, d];
                }
            }
            Item::Circle { c, r, .. } | Item::Arc { c, r, .. } => (*c, *r) = (at(*c), *r * k),
            Item::Path { pts, .. } => pts.iter_mut().for_each(|p| *p = at(*p)),
            Item::Poly { pts, .. } => *pts = pts.map(at),
            Item::Text { p, h, .. } => (*p, *h) = (at(*p), *h * k),
        }
        item
    }
}

/// 寸法の値の文字（小数 2 桁まで）。
pub fn value_text(v: f64) -> String {
    short(v, 2)
}

/// 文字の幅の見積もり（半角 0.6 em、全角 1 em）。
fn text_width(s: &str, h: f64) -> f64 {
    s.chars().map(|c| if c > '\u{2E7F}' { h } else { 0.6 * h }).sum()
}

fn segment(a: P2, b: P2) -> Segment {
    [a[0], a[1], b[0], b[1]]
}

fn unit2(d: P2) -> P2 {
    times(d, 1.0 / length2(d))
}

fn lines(layer: Layer, segs: Vec<Segment>) -> Item {
    Item::Lines { layer, segs }
}

fn text(layer: Layer, p: P2, h: f64, s: impl Into<String>, align: Align) -> Item {
    Item::Text {
        layer,
        p,
        h,
        s: s.into(),
        align,
        angle: 0.0,
    }
}

/// 図の名前・記号（下端の中央が `p`）。
fn label(s: impl Into<String>, p: P2, h: f64) -> Item {
    text(Layer::Dim, p, h, s, Align::Center)
}

fn arrow(tip: P2, d: P2) -> Item {
    let (back, side) = (plus(tip, d, -ARROW[0]), left_of(d));
    Item::Poly {
        layer: Layer::Dim,
        pts: [
            tip,
            plus(back, side, ARROW[1] / 2.0),
            plus(back, side, -ARROW[1] / 2.0),
        ],
    }
}

/// 画面へ送る線は、小数 5 桁に丸める。
fn rounded(s: Segment) -> Segment {
    s.map(|v| (v * 1e5).round_ties_even() / 1e5)
}

/// 円を線分で（画面・PDF・DXF で同じ見た目に）。
fn round(c: P2, r: f64) -> Item {
    let at = |i: usize| {
        let (sin, cos) = (std::f64::consts::TAU * i as f64 / 72.0).sin_cos();
        plus(c, [cos, sin], r)
    };
    let segs = (0..72).map(|i| rounded(segment(at(i), at(i + 1)))).collect();
    lines(Layer::Dim, segs)
}

fn box_around(m: P2, r: f64) -> [f64; 4] {
    [m[0] - r, m[1] - r, m[0] + r, m[1] + r]
}

// ---------------------------------------------------------------- 寸法

/// 寸法の文字。上下の許容差は、値の右に小さく 2 段で書く。
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub main: String,
    pub tolerance: Option<[String; 2]>,
}

impl From<String> for Label {
    fn from(main: String) -> Label {
        Label {
            main,
            tolerance: None,
        }
    }
}

impl From<&str> for Label {
    fn from(main: &str) -> Label {
        main.to_owned().into()
    }
}

/// 許容差の文字の高さ。
const TOLERANCE_H: f64 = 2.5;

impl Label {
    /// 1 行の文字にしたもの。
    pub fn plain(&self) -> String {
        match &self.tolerance {
            Some([upper, lower]) => format!("{} {upper}/{lower}", self.main),
            None => self.main.clone(),
        }
    }

    /// 値の部分と、許容差の部分の幅。
    fn widths(&self) -> P2 {
        match &self.tolerance {
            None => [text_width(&self.main, TEXT_H), 0.0],
            Some(both) => {
                let widest = both.iter().map(|s| length(s, TOLERANCE_H)).fold(0.0, f64::max);
                [length(&self.main, TEXT_H), widest + 1.0]
            }
        }
    }

    fn width(&self) -> f64 {
        let [main, tolerance] = self.widths();
        main + tolerance
    }

    /// 下端の中央を `p` に置く。
    fn items(self, p: P2, angle: f64) -> Vec<Item> {
        let [main, extra] = self.widths();
        let (sin, cos) = angle.to_radians().sin_cos();
        let at = |x: f64, y: f64| [p[0] + x * cos - y * sin, p[1] + x * sin + y * cos];
        let item = |p: P2, h: f64, s: String, align: Align| Item::Text {
            layer: Layer::Dim,
            p,
            h,
            s,
            align,
            angle,
        };
        let mut items = vec![item(at(-extra / 2.0, 0.0), TEXT_H, self.main, Align::Center)];
        if let Some([upper, lower]) = self.tolerance {
            let x = (main - extra) / 2.0 + 1.0;
            let middle = TEXT_H / 2.0;
            items.push(item(at(x, middle + 0.3), TOLERANCE_H, upper, Align::Left));
            items.push(item(
                at(x, middle - 0.3 - TOLERANCE_H),
                TOLERANCE_H,
                lower,
                Align::Left,
            ));
        }
        items
    }
}

/// 文字は下から読める向きにする（度）。
fn readable(u: P2) -> f64 {
    let angle = u[1].atan2(u[0]).to_degrees();
    if angle > 90.0 {
        angle - 180.0
    } else if angle <= -90.0 {
        angle + 180.0
    } else {
        angle
    }
}

/// 長さ寸法の要素と、文字の箱。
pub(super) fn linear_dim(
    p1: P2,
    p2: P2,
    direction: Direction,
    pos: P2,
    value: Label,
) -> (Vec<Item>, [f64; 4]) {
    let u = match direction {
        Direction::H => [1.0, 0.0],
        Direction::V => [0.0, 1.0],
        Direction::Aligned => unit2(minus(p2, p1)),
    };
    let (p1, p2) = if dot2(minus(p2, p1), u) < 0.0 {
        (p2, p1)
    } else {
        (p1, p2)
    };
    let n = left_of(u);
    let foot = |p: P2| plus(p, n, dot2(minus(pos, p), n));
    let (e1, e2) = (foot(p1), foot(p2));
    let length = dot2(minus(e2, e1), u);
    let mut segs = Vec::new();
    for (p, e) in [(p1, e1), (p2, e2)] {
        // 寸法補助線
        let d = dot2(minus(e, p), n);
        if d.abs() > EXTENSION_GAP {
            let s = d.signum();
            segs.push(segment(
                plus(p, n, s * EXTENSION_GAP),
                plus(e, n, s * EXTENSION_OVER),
            ));
        }
    }
    let width = value.width();
    let t = dot2(minus(pos, e1), u);
    let outside = length < 2.0 * ARROW[0] + 2.0; // 狭い: 矢印を外から向ける
    let (mut a, mut b) = (e1, e2);
    if outside {
        (a, b) = (plus(e1, u, -(ARROW[0] + 2.0)), plus(e2, u, ARROW[0] + 2.0));
    }
    if t < 0.0 {
        a = plus(e1, u, t - width / 2.0);
    } else if t > length {
        b = plus(e1, u, t + width / 2.0);
    }
    segs.push(segment(a, b));
    let back = times(u, -1.0);
    let (first, second) = if outside { (u, back) } else { (back, u) };
    let angle = readable(u);
    let (sin, cos) = angle.to_radians().sin_cos();
    let up = [-sin, cos];
    let p = plus(plus(e1, u, t), up, 1.0);
    let mut items = vec![lines(Layer::Dim, segs), arrow(e1, first), arrow(e2, second)];
    items.extend(value.items(p, angle));
    let middle = plus(p, up, TEXT_H / 2.0);
    (items, box_around(middle, width.max(TEXT_H) / 2.0 + 1.0))
}

/// 直径・半径寸法。`r` は用紙での半径。
pub(super) fn radial_dim(c: P2, r: f64, pos: P2, value: Label, diameter: bool) -> (Vec<Item>, [f64; 4]) {
    let d = length2(minus(pos, c));
    let u = if d > 1e-9 {
        times(minus(pos, c), 1.0 / d)
    } else {
        [1.0, 0.0]
    };
    let (near, far) = (plus(c, u, -r), plus(c, u, r));
    let end = if d > r { plus(c, u, d) } else { far };
    let mut segs = vec![segment(if diameter { near } else { c }, end)];
    let width = value.width();
    let p = if d > r {
        // 外: 水平の棚を付けて、その上に文字
        let side = if u[0] >= 0.0 { 1.0 } else { -1.0 };
        segs.push(segment(end, plus(end, [side, 0.0], width + 2.0)));
        plus(end, [side * (width / 2.0 + 1.0), 1.0], 1.0)
    } else {
        plus(pos, [0.0, 1.0], 1.0)
    };
    let mut items = vec![lines(Layer::Dim, segs), arrow(far, u)];
    if diameter {
        items.push(arrow(near, times(u, -1.0)));
    }
    items.extend(value.items(p, 0.0));
    let middle = [p[0], p[1] + TEXT_H / 2.0];
    (items, box_around(middle, width.max(TEXT_H) / 2.0 + 1.0))
}

/// 角度を -π〜π にする。
fn wrap(a: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

fn angle_of(d: P2) -> f64 {
    d[1].atan2(d[0])
}

/// 点 `at` で交わる 2 本の線がつくる 4 つの角のうち、`pos` のある角（始まりの向きと大きさ。rad）。
pub(super) fn corner_at(both: [[P2; 2]; 2], at: P2, pos: P2) -> (f64, f64) {
    use std::f64::consts::PI;
    let own = both.map(|[a, b]| angle_of(minus(b, a)));
    let toward = angle_of(minus(pos, at));
    let corner = |(s, t): (f64, f64)| {
        let (a, b) = (own[0] + s, own[1] + t);
        let sweep = wrap(b - a);
        if sweep >= 0.0 {
            (a, sweep)
        } else {
            (b, -sweep)
        }
    };
    let away = |c: &(f64, f64)| (wrap(toward - c.0 - c.1 / 2.0).abs() - c.1 / 2.0).max(0.0);
    let [first, rest @ ..] = [(0.0, 0.0), (0.0, PI), (PI, 0.0), (PI, PI)].map(corner);
    rest.into_iter()
        .fold(first, |best, c| if away(&c) < away(&best) { c } else { best })
}

/// 角度寸法。`both` は 2 本の線、`at` はその交点。文字のある側の角に弧を描く。
pub(super) fn angular_dim(both: [[P2; 2]; 2], at: P2, pos: P2, text: Label) -> Option<(Vec<Item>, [f64; 4])> {
    use std::f64::consts::PI;
    let r = length2(minus(pos, at));
    if r < 1e-6 {
        return None;
    }
    let own = both.map(|[a, b]| angle_of(minus(b, a)));
    let toward = angle_of(minus(pos, at));
    let (start, sweep) = corner_at(both, at, pos);
    let on = |a: f64| plus(at, [a.cos(), a.sin()], r);
    let mut segs = Vec::new();
    for ([a, b], own) in both.into_iter().zip(own) {
        // 弧の端が線の外なら、近いほうの端から補助線を引く
        let same = |a: f64, b: f64| wrap(a - b).abs() < 1e-6;
        for end in [start, start + sweep] {
            if !(same(end, own) || same(end, own + PI)) {
                continue;
            }
            let u = [end.cos(), end.sin()];
            let (near, far) = {
                let (s, t) = (dot2(minus(a, at), u), dot2(minus(b, at), u));
                (s.min(t), s.max(t))
            };
            if r > far + EXTENSION_GAP {
                let from = (far + EXTENSION_GAP).max(0.0);
                segs.push(segment(plus(at, u, from), plus(at, u, r + EXTENSION_OVER)));
            } else if r < near - EXTENSION_GAP {
                segs.push(segment(
                    plus(at, u, near - EXTENSION_GAP),
                    plus(at, u, r - EXTENSION_OVER),
                ));
            }
        }
    }
    // 文字が角の外にあれば、そこまで弧を延ばす
    let off = wrap(toward - start - sweep / 2.0);
    let (mut a0, mut a1) = (start, start + sweep);
    let narrow = sweep * r < 2.0 * ARROW[0] + 2.0;
    if narrow {
        let more = (ARROW[0] + 2.0) / r;
        (a0, a1) = (a0 - more, a1 + more);
    }
    let reach = start + sweep / 2.0 + off;
    (a0, a1) = (a0.min(reach), a1.max(reach));
    let tangent = |a: f64, s: f64| [-a.sin() * s, a.cos() * s];
    let s = if narrow { -1.0 } else { 1.0 };
    let mut items = vec![
        Item::Arc {
            layer: Layer::Dim,
            c: at,
            r,
            a0: a0.to_degrees(),
            a1: a1.to_degrees(),
        },
        arrow(on(start), tangent(start, -s)),
        arrow(on(start + sweep), tangent(start + sweep, s)),
    ];
    if !segs.is_empty() {
        items.push(lines(Layer::Dim, segs));
    }
    let angle = readable(tangent(toward, 1.0));
    let (sin, cos) = angle.to_radians().sin_cos();
    let up = [-sin, cos];
    let p = plus(pos, up, 1.0);
    let width = text.width();
    items.extend(text.items(p, angle));
    let middle = plus(p, up, TEXT_H / 2.0);
    Some((items, box_around(middle, width.max(TEXT_H) / 2.0 + 1.0)))
}

/// 注記: 中央ぞろえの文字（複数行も）と、あれば引出線（文字の下の棚から矢印まで）。
fn note(text: &str, h: f64, pos: P2, leader: Option<P2>) -> (Vec<Item>, [f64; 4]) {
    let rows: Vec<&str> = text.lines().collect();
    let [x, y] = pos;
    let half = rows.iter().map(|s| text_width(s, h)).fold(0.0, f64::max) / 2.0 + 1.0;
    let extra = (rows.len().max(1) - 1) as f64 * h * NOTE_PITCH / 2.0;
    let row = |(i, s): (usize, &&str)| label(*s, [x, y + extra - i as f64 * h * NOTE_PITCH - h / 2.0], h);
    let mut items: Vec<Item> = rows.iter().enumerate().map(row).collect();
    let bottom = y - extra - h / 2.0 - 1.0;
    if let Some(tip) = leader {
        let (near, far) = if tip[0] <= x {
            (x - half, x + half)
        } else {
            (x + half, x - half)
        };
        items.push(lines(
            Layer::Dim,
            vec![[far, bottom, near, bottom], [near, bottom, tip[0], tip[1]]],
        ));
        let d = minus(tip, [near, bottom]);
        if length2(d) > 1e-6 {
            items.push(arrow(tip, unit2(d)));
        }
    }
    (items, [x - half, bottom, x + half, y + extra + h / 2.0 + 1.0])
}

/// 注記の行の間隔（文字の高さに対する比）。
const NOTE_PITCH: f64 = 1.67;

/// 描いた寸法。
#[derive(Clone, Debug, Serialize)]
pub struct DimLook {
    pub id: String,
    pub view: String,
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub pos: P2,
    /// 注記の文字の高さ。
    pub h: Option<f64>,
    /// 注記の引出線の先。
    pub leader: Option<P2>,
    /// 値の前後の文字と公差。
    pub mark: DimText,
    pub items: Vec<Item>,
    /// 文字の箱（つかむ所）。
    #[serde(rename = "box")]
    pub frame: [f64; 4],
    pub value: Option<f64>,
    pub text: String,
    /// 相手が見つからないか。
    pub dangling: bool,
}

/// 寸法 1 つ分。寸法の相手の位置（ヒント）を新しくする。
fn dim_look(doc: &Drawing, id: &str, dim: &mut Dim, view: Option<&View>) -> DimLook {
    let pos = dim.pos;
    let [x, y] = view.map_or([0.0; 2], |v| [v.x, v.y]);
    let mut look = DimLook {
        id: id.into(),
        view: dim.view.clone(),
        kind: "note",
        x,
        y,
        pos,
        h: None,
        leader: None,
        mark: dim.mark.clone(),
        items: vec![],
        frame: box_around(pos, 3.0),
        value: None,
        text: "?".into(),
        dangling: false,
    };
    if let DimKind::Note { text, h, leader } = &dim.kind {
        (look.h, look.leader) = (Some(*h), *leader);
        (look.items, look.frame) = note(text, *h, pos, *leader);
        look.text.clone_from(text);
        return look;
    }
    let Some(view) = view else {
        look.dangling = true;
        return look;
    };
    let s = doc.ratio_of(view);
    let (src, diameter) = match &mut dim.kind {
        DimKind::Note { .. } => return look,
        DimKind::Linear { a, b, dir } => {
            let ((pa, found_a), (pb, found_b)) = (doc.resolve(view, a), doc.resolve(view, b));
            let d = minus(pb, pa);
            let value = match dir {
                Direction::H => d[0].abs(),
                Direction::V => d[1].abs(),
                Direction::Aligned => length2(d),
            };
            look.kind = "linear";
            look.value = Some(value);
            look.dangling = !(found_a && found_b);
            let text = dim.mark.label(&value_text(value));
            look.text = text.plain();
            (look.items, look.frame) = linear_dim(times(pa, s), times(pb, s), *dir, pos, text);
            return look;
        }
        DimKind::Diameter { a } => (&a.src, true),
        DimKind::Radius { a } => (&a.src, false),
    };
    look.kind = if diameter { "diameter" } else { "radius" };
    let Some((center, r, _)) = doc.circle_of(view, src) else {
        look.dangling = true;
        return look;
    };
    let value = if diameter { 2.0 * r } else { r };
    look.value = Some(value);
    let sign = if diameter { "Ø" } else { "R" };
    let text = dim.mark.label(&format!("{sign}{}", value_text(value)));
    look.text = text.plain();
    (look.items, look.frame) = radial_dim(times(center, s), r * s, pos, text, diameter);
    look
}

// ---------------------------------------------------------------- ビュー

/// 寸法を付けられるエッジ。
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum EdgeLook {
    Line { name: String, p1: P2, p2: P2 },
    Circle { name: String, c: P2, r: f64 },
    Arc { name: String, c: P2, r: f64 },
}

/// ビューの形（ほかのビュー・用紙によらない部分）。
#[derive(Clone, Debug, Serialize)]
pub struct Drawn {
    pub items: Vec<Item>,
    pub bbox: [f64; 4],
    pub snaps: Vec<Snap>,
    pub edges: Vec<EdgeLook>,
}

/// 描いたビュー。
#[derive(Clone, Debug, Serialize)]
pub struct ViewLook {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub scale: Option<Scale>,
    pub scale_text: Option<String>,
    /// モデルの mm → 用紙の mm の倍率。
    pub k: f64,
    pub hidden: bool,
    pub parent: Option<String>,
    pub side: Option<Side>,
    pub centers: bool,
    pub section: Option<Section>,
    pub detail: Option<Detail>,
    #[serde(flatten)]
    pub drawn: Drawn,
}

/// 図の名前。
fn view_label(v: &View) -> String {
    let letter = v.label.as_deref().unwrap_or_default();
    if v.detail.is_some() {
        format!("詳細 {letter}")
    } else if v.section.is_some() {
        format!("断面 {letter}-{letter}")
    } else {
        v.frame.label().into()
    }
}

fn view_look(doc: &Drawing, id: &str, v: &View, curves: bool) -> Result<ViewLook> {
    let projected = doc.geometry(v)?;
    let s = doc.ratio_of(v);
    let how = DrawnFor {
        scale: s,
        hidden: v.hidden,
        centers: v.centers,
        curves,
    };
    let shape = {
        let mut drawn = projected.drawn.lock().unwrap_or_else(|e| e.into_inner());
        match drawn.iter().find(|(h, _)| *h == how) {
            Some((_, found)) => found.clone(),
            None => {
                let made = Arc::new(shape_items(&projected.geometry, how));
                drawn.push((how, made.clone()));
                made
            }
        }
    };
    let mut drawn = Drawn::clone(&shape);
    drawn.items.extend(marks_of_children(doc, id, v, s));
    if let Some(d) = v.detail {
        drawn.items.push(round(times(d.center, s), d.r * s));
    }
    let sheet = doc.definition.sheet.scale;
    let own = v.scale.filter(|_| (s - sheet.ratio()).abs() > 1e-12); // シートと違う縮尺は書く
    let (middle, bottom) = ((drawn.bbox[0] + drawn.bbox[2]) / 2.0, drawn.bbox[1]);
    if v.label.is_some() {
        let scale = own.map(|s| format!("（{s}）")).unwrap_or_default();
        let name = view_label(v) + &scale;
        drawn
            .items
            .push(label(name, [middle, bottom - 6.0 - LABEL_H], LABEL_H));
    } else if let Some(scale) = own {
        drawn
            .items
            .push(label(format!("縮尺 {scale}"), [middle, bottom - 8.0], TEXT_H));
    }
    Ok(ViewLook {
        id: id.into(),
        label: view_label(v),
        x: v.x,
        y: v.y,
        scale: v.scale,
        scale_text: v.scale.map(|s| s.to_string()),
        k: s,
        hidden: v.hidden,
        parent: v.parent.clone(),
        side: v.side,
        centers: v.centers,
        section: v.section.clone(),
        detail: v.detail,
        drawn,
    })
}

fn shape_items(g: &ViewGeometry, how: DrawnFor) -> Drawn {
    let s = how.scale;
    let mut smooth = Vec::new();
    let mut skip = Vec::new();
    if how.curves {
        // 全部見えている円・円弧は、線分でなく円・円弧で出す
        for e in g.edges.iter().filter(|e| e.whole) {
            let layer = Layer::Visible;
            smooth.push(match e.form {
                Form::Circle { c, r } => Item::Circle {
                    layer,
                    c: times(c, s),
                    r: r * s,
                },
                Form::Arc { c, r, a0, a1 } => Item::Arc {
                    layer,
                    c: times(c, s),
                    r: r * s,
                    a0,
                    a1,
                },
                _ => continue,
            });
            skip.push(e.index); // 番号の小さい順に並ぶ
        }
    }
    let sized = |seg: Segment| rounded(seg.map(|v| v * s));
    let shown = |hidden: bool| {
        let own = |l: &&Line| l.hidden == hidden && skip.binary_search(&l.edge).is_err();
        g.lines.iter().filter(own).map(|l| sized(l.seg)).collect()
    };
    let mut items = Vec::new();
    if how.hidden {
        items.push(lines(Layer::Hidden, shown(true)));
    }
    items.push(lines(Layer::Visible, shown(false)));
    items.extend(smooth);
    for (layer, segs) in [(Layer::Hatch, &g.hatch), (Layer::Section, &g.section)] {
        if !segs.is_empty() {
            items.push(lines(layer, segs.iter().map(|&seg| sized(seg)).collect()));
        }
    }
    if how.centers {
        items.push(lines(Layer::Center, center_lines(g, s)));
    }
    let edge = |e: &super::view::EdgeView| {
        let name = e.name.clone();
        Some(match e.form {
            Form::Line { p1, p2 } => EdgeLook::Line {
                name,
                p1: times(p1, s),
                p2: times(p2, s),
            },
            Form::Circle { c, r } => EdgeLook::Circle {
                name,
                c: times(c, s),
                r: r * s,
            },
            Form::Arc { c, r, .. } => EdgeLook::Arc {
                name,
                c: times(c, s),
                r: r * s,
            },
            Form::Curve => return None,
        })
    };
    let snap = |p: &Snap| Snap {
        p: times(p.p, s),
        ..p.clone()
    };
    Drawn {
        items,
        bbox: g.bbox.map(|v| v * s),
        snaps: g.snaps.iter().map(snap).collect(),
        edges: g.edges.iter().filter_map(edge).collect(),
    }
}

/// 中心マーク（円の十字）と中心線（円筒の軸）。形からはみ出させる。
fn center_lines(g: &ViewGeometry, s: f64) -> Vec<Segment> {
    let cross = g.marks.iter().flat_map(|&(c, r)| {
        let ([x, y], r) = (times(c, s), r * s + CENTER_OVER);
        [[x - r, y, x + r, y], [x, y - r, x, y + r]]
    });
    let axes = g.axes.iter().map(|ends| {
        let [p, q] = ends.map(|p| times(p, s));
        let u = unit2(minus(q, p));
        segment(plus(p, u, -CENTER_OVER), plus(q, u, CENTER_OVER))
    });
    cross.chain(axes).collect()
}

/// このビューから作った断面図の切断線（端は太く、見る向きの矢印と記号）と、詳細図の円。
fn marks_of_children(doc: &Drawing, id: &str, v: &View, s: f64) -> Vec<Item> {
    let mut items = Vec::new();
    let views = doc.definition.views.values();
    for c in views.filter(|c| c.parent.as_deref() == Some(id)) {
        let letter = c.label.as_deref().unwrap_or_default();
        if let Some(d) = c.detail {
            let (at, r) = (times(d.center, s), d.r * s);
            let corner = r * 0.5f64.sqrt();
            items.push(round(at, r));
            items.push(label(
                letter,
                plus(at, [corner + 3.0, corner + 1.0], 1.0),
                LABEL_H,
            ));
        } else if let Some(cut) = &c.section {
            let [a, b] = cut.line.map(|p| times(p, s));
            let t = unit2(minus(b, a));
            let look = v.frame.flat(scale(c.frame.toward(), -1.0)); // 見る向き
            items.push(lines(Layer::Center, vec![segment(a, b)]));
            let ends = vec![segment(a, plus(a, t, 5.0)), segment(b, plus(b, t, -5.0))];
            items.push(lines(Layer::Section, ends));
            for (end, out) in [(a, -4.0), (b, 4.0)] {
                let tail = plus(end, look, -8.0); // 矢印は切断線の端に向ける
                items.push(lines(Layer::Dim, vec![segment(tail, end)]));
                items.push(arrow(end, look));
                let p = plus(tail, t, out);
                items.push(label(letter, [p[0], p[1] - LABEL_H / 2.0], LABEL_H));
            }
        }
    }
    items
}

// ---------------------------------------------------------------- 図面全体

/// 図枠と表題欄。
fn sheet_items(doc: &Drawing, name: &str) -> Vec<Item> {
    let [w, h] = doc.size();
    let (x0, y0, x1, y1) = (MARGIN, MARGIN, w - MARGIN, h - MARGIN);
    let frame = vec![
        [x0, y0, x1, y0],
        [x1, y0, x1, y1],
        [x1, y1, x0, y1],
        [x0, y1, x0, y0],
    ];
    let (left, top, column, row) = (x1 - TITLE[0], y0 + TITLE[1], x1 - 62.0, TITLE[1] / 4.0);
    let mut rules = vec![
        [left, top, x1, top],
        [left, y0, left, top],
        [column, y0, column, top],
    ];
    rules.extend([1.0, 2.0, 3.0].map(|i| [column, y0 + row * i, x1, y0 + row * i]));
    let sheet = &doc.definition.sheet;
    let title = match doc.definition.title.as_str() {
        "" => name,
        title => title,
    };
    let cell = |p: P2, h: f64, s: &str| text(Layer::Title, p, h, s, Align::Left);
    // 欄に入らない文字は、小さくする
    let fitted = |p: P2, h: f64, width: f64, s: &str| cell(p, h.min(h * width / length(s, h).max(1e-9)), s);
    let mut items = vec![cell([left + 3.0, top - 6.0], 2.5, "名称")];
    let block = &doc.definition.block;
    if block.is_empty() {
        items.push(fitted([left + 6.0, y0 + 9.0], 6.0, column - left - 9.0, title));
    } else {
        let middle = y0 + TITLE[1] / 2.0;
        items.push(fitted(
            [left + 6.0, middle + 2.5],
            5.0,
            column - left - 9.0,
            title,
        ));
        rules.push([left, middle, column, middle]);
        let fields = [
            ("図番", &block.number, 48.0),
            ("材質", &block.material, 30.0),
            ("作成者", &block.author, 30.0),
        ];
        let mut x = left;
        for (i, (key, value, width)) in fields.into_iter().enumerate() {
            if i > 0 {
                rules.push([x, y0, x, middle]);
            }
            items.push(cell([x + 3.0, middle - 5.0], 2.5, key));
            if !value.is_empty() {
                items.push(fitted([x + 4.0, y0 + 3.0], 4.0, width - 7.0, value));
            }
            x += width;
        }
    }
    items.splice(0..0, [lines(Layer::Frame, frame), lines(Layer::Title, rules)]);
    let cells = [
        ("縮尺", sheet.scale.to_string()),
        ("用紙", sheet.size.clone()),
        ("投影法", "第三角法".into()),
        ("日付", chrono::Local::now().format("%Y-%m-%d").to_string()),
    ];
    for (i, (key, value)) in cells.iter().enumerate() {
        let y = top - row * (i + 1) as f64 + 2.4;
        items.push(cell([column + 2.0, y], 2.5, key));
        items.push(cell([column + 18.0, y], 3.5, value));
    }
    items
}

/// 描いた図面。
#[derive(Clone, Debug, Serialize)]
pub struct Rendered {
    pub size: P2,
    pub sheet: Vec<Item>,
    pub views: Vec<ViewLook>,
    pub dims: Vec<DimLook>,
    /// 用紙に描いた線（D115）。
    pub draft: DraftLook,
    /// 図を描けない理由（図枠だけになる）。
    pub error: Option<String>,
}

impl Drawing {
    /// 図面全体を描く。寸法の相手の位置（名前が変わっていれば名前も）を覚え直す。`curves` は、円・円弧をそのまま描くか。
    pub fn render(&mut self, name: &str, curves: bool) -> Rendered {
        let mut out = Rendered {
            size: self.size(),
            sheet: sheet_items(self, name),
            views: vec![],
            dims: vec![],
            draft: self
                .definition
                .draft
                .look(self.center(), self.definition.sheet.scale.ratio()),
            error: None,
        };
        let views = self.definition.views.iter();
        match views.map(|(id, v)| view_look(self, id, v, curves)).collect() {
            Ok(views) => out.views = views,
            Err(e) => out.error = Some(e.to_string()),
        }
        if let (Err(e), true) = (&self.mesh, self.has_model()) {
            out.error = Some(e.to_string());
        }
        if out.error.is_some() {
            return out;
        }
        let mut dims = std::mem::take(&mut self.definition.dims);
        for (id, dim) in &mut dims {
            let view = self.definition.views.get(&dim.view);
            if view.is_some() || dim.view.is_empty() {
                out.dims.push(dim_look(self, id, dim, view));
            }
        }
        self.definition.dims = dims;
        out
    }
}

/// 描いた図面を、用紙の座標の要素の一覧にする。`k` は全体の倍率（DXF の実寸出力で 1 / 縮尺）。
pub fn flatten(r: &Rendered, k: f64, sheet: bool) -> Vec<Item> {
    let frame = r.sheet.iter().filter(|_| sheet).map(|i| i.moved([0.0; 2], k));
    let views = r
        .views
        .iter()
        .flat_map(|v| v.drawn.items.iter().map(move |i| i.moved([v.x, v.y], k)));
    let dims = r
        .dims
        .iter()
        .flat_map(|d| d.items.iter().map(move |i| i.moved([d.x, d.y], k)));
    let draft = r.draft.drawn().map(|i| i.moved([0.0; 2], k));
    frame.chain(views).chain(draft).chain(dims).collect()
}
