//! 図面の用紙に直接描く線（2 次元 CAD としての作図。D115）。
//!
//! 作図の中身は、パートのスケッチと同じ [`Sketch`]（要素・拘束・寸法）。座標は実寸の mm で、原点は用紙の中央に置き、シートの
//! 縮尺を掛けて描く。スケッチに無い「図面としての見た目」（ハッチング・寸法の前後の文字と公差）をここに持つ。
//! 線の種類は `Sketch::styles`。寸法の文字の位置と文字の高さは、縮尺を変えても用紙の上で同じ大きさになるように直す。

use std::collections::BTreeMap;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::region::region;
use super::render::{angular_dim, corner_at, linear_dim, radial_dim, value_text, Align, Item, Label, Layer};
use super::section::hatch_lines;
use super::view::Segment;
use super::{dot2, left_of, length2, minus, plus, short, times};
use crate::curves2::{distance, Curve, P2};
use crate::drawing::document::Direction;
use crate::error::{fail, Result};
use crate::sketch::{self, Constraint, Entity, Lettering, LineStyle, Sketch, Solved};

/// 文字の位置を決めていない寸法の、形からの離れ（用紙の mm）。
const DIM_GAP: f64 = 10.0;
/// 中心マークを円からはみ出させる長さ。
const CENTER_OVER: f64 = 2.5;
/// 文字の行の間隔（大文字の高さに対する比）。
const LINE_PITCH: f64 = 1.67;

/// 寸法の値の前後の文字と、公差。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DimText {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suffix: String,
    /// 上と下の許容差（+0.1・−0.2 なら 0.1・-0.2）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<[f64; 2]>,
}

impl DimText {
    pub fn is_empty(&self) -> bool {
        *self == DimText::default()
    }

    pub fn check(&self) -> Result<()> {
        match self.tolerance {
            Some([upper, lower]) if !(upper.is_finite() && lower.is_finite() && upper > lower) => {
                fail!("公差は、上の許容差を下の許容差より大きくしてください")
            }
            _ => Ok(()),
        }
    }

    /// 値の文字 `value` に付ける。
    pub fn label(&self, value: &str) -> Label {
        let main = format!("{}{value}{}", self.prefix, self.suffix);
        let signed = |v: f64| match short(v.abs(), 4) {
            zero if zero == "0" => zero,
            text => format!("{}{text}", if v > 0.0 { "+" } else { "-" }),
        };
        match self.tolerance {
            None => main.into(),
            Some([upper, lower]) if upper == -lower => format!("{main}±{}", short(upper, 4)).into(),
            Some(both) => Label {
                main,
                tolerance: Some(both.map(signed)),
            },
        }
    }
}

/// ハッチング: 点 `at`（作図の座標）を囲む領域を塗る。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hatch {
    pub at: P2,
    /// 度。
    pub angle: f64,
    /// 線の間隔（用紙の mm）。
    pub pitch: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub sketch: Sketch,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub hatches: IndexMap<String, Hatch>,
    /// 寸法（拘束の ID）の前後の文字と公差。
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<String, DimText>,
    /// 円に中心マークを描くか。
    pub centers: bool,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            sketch: Sketch::default(),
            hatches: IndexMap::new(),
            texts: BTreeMap::new(),
            centers: true,
        }
    }
}

/// 描いた寸法。座標は用紙の mm。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftDim {
    pub id: String,
    pub items: Vec<Item>,
    /// 文字の箱（つかむ所）。
    #[serde(rename = "box")]
    pub frame: [f64; 4],
    pub text: String,
    /// 見せている値（角度は、文字のある側の角）。
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftHatch {
    pub id: String,
    pub angle: f64,
    pub pitch: f64,
    pub segs: Vec<Segment>,
}

/// 描いた作図。
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DraftLook {
    /// 作図の原点の、用紙での位置。
    pub origin: P2,
    /// 作図の mm → 用紙の mm の倍率。
    pub k: f64,
    pub items: Vec<Item>,
    /// 円の中心マーク。
    pub marks: Option<Item>,
    pub hatches: Vec<DraftHatch>,
    pub dims: Vec<DraftDim>,
}

impl DraftLook {
    /// 紙に出すもの。
    pub fn drawn(&self) -> impl Iterator<Item = Item> + '_ {
        let hatch = |h: &DraftHatch| Item::Lines {
            layer: Layer::Hatch,
            segs: h.segs.clone(),
        };
        let dims = self.dims.iter().flat_map(|d| d.items.iter().cloned());
        self.hatches
            .iter()
            .map(hatch)
            .chain(self.items.iter().chain(&self.marks).cloned())
            .chain(dims)
    }
}

fn layer(style: LineStyle) -> Layer {
    match style {
        LineStyle::Visible => Layer::Visible,
        LineStyle::Thin => Layer::Thin,
        LineStyle::Hidden => Layer::Hidden,
        LineStyle::Center => Layer::Center,
        LineStyle::Phantom => Layer::Phantom,
    }
}

/// 寸法の形: 作図の座標での、文字の位置の基準と、寸法線を引く相手。
enum Shape {
    /// 2 点と、寸法補助線を出す元の線（垂線の足が線の外にあるとき）。
    Linear([P2; 2], Direction, Option<[P2; 2]>),
    Round(P2, f64, bool),
    /// 中心と、2 つの半径
    Offset(P2, [f64; 2]),
    Angle([[P2; 2]; 2], P2),
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.sketch.entities.is_empty() && self.hatches.is_empty() && self.centers
    }

    /// 編集の後始末: 解いて、新しい寸法の文字の位置を決め、消えた寸法の文字を片付ける。
    pub fn settle(&mut self, k: f64) -> Result<Solved> {
        let solved = self.sketch.solve()?;
        let alive = &self.sketch.constraints;
        self.texts.retain(|id, _| alive.contains_key(id));
        let new = alive
            .iter()
            .filter(|(_, c)| c.value.is_some() && c.label.is_none());
        let placed: Vec<(String, P2)> = new
            .filter_map(|(id, c)| Some((id.clone(), self.default_label(c, k)?)))
            .collect();
        for (id, label) in placed {
            self.sketch.constraints[&id].label = Some(label);
        }
        Ok(solved)
    }

    /// 縮尺が `ratio` 倍になったとき、文字と寸法の位置を用紙の上で同じ大きさに保つ。
    pub fn rescale(&mut self, ratio: f64) {
        for c in self.sketch.constraints.values_mut() {
            c.label = c.label.map(|l| times(l, 1.0 / ratio));
        }
        for e in self.sketch.entities.values_mut() {
            if let Entity::Text { lettering, .. } = e {
                lettering.height /= ratio;
            }
        }
    }

    // ------------------------------------------------------------ 寸法
    fn shape(&self, c: &Constraint) -> Option<Shape> {
        let sk = &self.sketch;
        let ends = |id: &str| match sk.curve(id) {
            Curve::Line { start, end } => Some([start, end]),
            _ => None,
        };
        let refs: Vec<&str> = c.refs.iter().map(String::as_str).collect();
        let round = |id: &str| {
            let e = &sk.entities[id];
            Some((sk.xy(e.center()?), e.radius()?))
        };
        Some(match (c.kind.as_str(), refs.as_slice()) {
            ("length", [line]) => Shape::Linear(ends(line)?, Direction::Aligned, None),
            ("hdistance", [a, b]) => Shape::Linear([sk.xy(a), sk.xy(b)], Direction::H, None),
            ("vdistance", [a, b]) => Shape::Linear([sk.xy(a), sk.xy(b)], Direction::V, None),
            ("distance", [a, b]) if sk.entities[*b].is_line() => {
                let (p, line, curve) = (sk.xy(a), ends(b)?, sk.curve(b));
                let t = curve.parameter(p);
                let foot = curve.point_at(t);
                let near = line[usize::from(t > 0.5)];
                let extension = (!(0.0..=1.0).contains(&t)).then_some([near, foot]);
                Shape::Linear([p, foot], Direction::Aligned, extension)
            }
            ("distance", [a, b]) => Shape::Linear([sk.xy(a), sk.xy(b)], Direction::Aligned, None),
            ("radius" | "diameter", [id]) => {
                let (center, r) = round(id)?;
                Shape::Round(center, r, c.kind == "diameter")
            }
            ("offset", [a, b]) => {
                let ((center, r1), (_, r0)) = (round(a)?, round(b)?);
                Shape::Offset(center, [r0, r1])
            }
            ("angle", [a, b]) => {
                let (la, lb) = (ends(a)?, ends(b)?);
                let (da, db) = (minus(la[1], la[0]), minus(lb[1], lb[0]));
                let cross = da[0] * db[1] - da[1] * db[0];
                if cross.abs() < 1e-12 * length2(da) * length2(db) {
                    return None; // 平行（角度 0・180°）は描かない
                }
                let w = minus(lb[0], la[0]);
                let at = plus(la[0], da, (w[0] * db[1] - w[1] * db[0]) / cross);
                Shape::Angle([la, lb], at)
            }
            _ => return None,
        })
    }

    /// 画面（sketch_dims.js）と同じ、文字の位置の基準の点。
    fn anchor(shape: &Shape) -> P2 {
        match shape {
            Shape::Linear([a, b], ..) => times(plus(*a, *b, 1.0), 0.5),
            Shape::Round(center, ..) | Shape::Offset(center, _) | Shape::Angle(_, center) => *center,
        }
    }

    /// 位置を決めていない寸法の、文字の位置（基準の点から）。長さは図の外側に置く。
    fn default_label(&self, c: &Constraint, k: f64) -> Option<P2> {
        let gap = DIM_GAP / k;
        let diagonal = [std::f64::consts::FRAC_1_SQRT_2; 2];
        Some(match self.shape(c)? {
            Shape::Linear([a, b], direction, _) => {
                let u = match direction {
                    Direction::H => [1.0, 0.0],
                    Direction::V => [0.0, 1.0],
                    Direction::Aligned => unit(minus(b, a))?,
                };
                let (n, middle) = (left_of(u), times(plus(a, b, 1.0), 0.5));
                let points = self.sketch.entities.iter().filter(|(_, e)| e.is_point());
                let along = points.map(|(id, _)| dot2(minus(self.sketch.xy(id), middle), n));
                let (low, high) = along.fold((0.0f64, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
                // 近いほうの外側へ
                times(n, if high <= -low { high + gap } else { low - gap })
            }
            // 円弧は、弧のある側へ
            Shape::Round(_, r, _) => match self.sketch.curve(&c.refs[0]) {
                arc if !arc.closed() => times(unit(minus(arc.point_at(0.5), arc_center(&arc)?))?, r + gap),
                _ => times(diagonal, r + gap),
            },
            Shape::Offset(_, [a, b]) => times([diagonal[0], -diagonal[1]], a.max(b) + gap),
            Shape::Angle(lines, at) => {
                let far = |[a, b]: [P2; 2]| if distance(a, at) > distance(b, at) { a } else { b };
                let [u, v] = lines.map(|l| unit(minus(far(l), at)));
                times(unit(plus(u?, v?, 1.0)).unwrap_or(left_of(u?)), 2.0 * gap)
            }
        })
    }

    /// 画面で打った値 → 拘束の値。角度は、見せている角の大きさから、2 本の線の向きどうしの角度にする。
    pub fn typed_value(&self, id: &str, value: f64) -> f64 {
        let Some(c) = self.sketch.constraints.get(id) else {
            return value;
        };
        let (Some(Shape::Angle(lines, vertex)), Some(now)) = (self.shape(c), c.value) else {
            return value;
        };
        let at = plus(vertex, c.label.unwrap_or_default(), 1.0);
        let shown = corner_at(lines, vertex, at).1.to_degrees();
        let same = (shown - now.abs()).abs() < 1e-3;
        (if same { value } else { 180.0 - value }).copysign(now)
    }

    fn dim_look(&self, id: &str, c: &Constraint, place: &impl Fn(P2) -> P2, k: f64) -> Option<DraftDim> {
        let (shape, mut value) = (self.shape(c)?, c.value?.abs());
        let at = plus(Self::anchor(&shape), c.label.unwrap_or_default(), 1.0);
        if let Shape::Angle(lines, vertex) = &shape {
            value = corner_at(*lines, *vertex, at).1.to_degrees();
        }
        let text = match c.kind.as_str() {
            "radius" => format!("R{}", value_text(value)),
            "diameter" => format!("Ø{}", value_text(value)),
            "angle" => format!("{}°", value_text(value)),
            _ => value_text(value),
        };
        let label = self
            .texts
            .get(id)
            .map_or_else(|| text.as_str().into(), |t| t.label(&text));
        let shown = label.plain();
        let pos = place(at);
        let mut extra = Vec::new();
        let (mut items, frame) = match shape {
            Shape::Linear(ends, direction, extension) => {
                let [a, b] = ends.map(place);
                if distance(a, b) < 1e-9 {
                    return None;
                }
                extra.extend(
                    extension
                        .map(|e| e.map(place))
                        .map(|[a, b]| [a[0], a[1], b[0], b[1]]),
                );
                linear_dim(a, b, direction, pos, label)
            }
            Shape::Round(center, r, diameter) => radial_dim(place(center), r * k, pos, label, diameter),
            Shape::Offset(center, radii) => {
                let center = place(center);
                let u = unit(minus(pos, center)).unwrap_or([1.0, 0.0]);
                let [a, b] = radii.map(|r| plus(center, u, r * k));
                if distance(a, b) < 1e-9 {
                    return None;
                }
                linear_dim(a, b, Direction::Aligned, pos, label)
            }
            Shape::Angle(lines, at) => angular_dim(lines.map(|l| l.map(place)), place(at), pos, label)?,
        };
        if !extra.is_empty() {
            items.push(Item::Lines {
                layer: Layer::Dim,
                segs: extra,
            });
        }
        Some(DraftDim {
            id: id.into(),
            items,
            frame,
            text: shown,
            value,
        })
    }

    // ------------------------------------------------------------ 描く
    /// 描く。`origin` は原点の用紙での位置、`k` は倍率。
    pub fn look(&self, origin: P2, k: f64) -> DraftLook {
        let place = |p: P2| plus(origin, p, k);
        let sk = &self.sketch;
        let mut items = Vec::new();
        for (id, e) in sk
            .entities
            .iter()
            .filter(|(_, e)| !e.is_point() && !e.construction())
        {
            let layer = layer(sk.style(id));
            match e {
                Entity::Text { at, lettering, .. } => {
                    items.extend(text_items(place(sk.xy(at)), lettering, k))
                }
                _ => match (curve_item(layer, &sk.curve(id), &place, k), items.last_mut()) {
                    // 続く線は 1 つにまとめる（つながった破線が途切れない）
                    (Item::Lines { segs: new, .. }, Some(Item::Lines { layer: last, segs }))
                        if *last == layer =>
                    {
                        segs.extend(new);
                    }
                    (item, _) => items.push(item),
                },
            }
        }
        let hatches = self.hatches.iter().map(|(id, h)| DraftHatch {
            id: id.clone(),
            angle: h.angle,
            pitch: h.pitch,
            segs: self.hatch_segments(h, &place, k).unwrap_or_default(),
        });
        let dims = sk.constraints.iter().filter(|(_, c)| c.value.is_some());
        DraftLook {
            origin,
            k,
            items,
            marks: self.center_marks(&place, k).filter(|_| self.centers),
            hatches: hatches.collect(),
            dims: dims
                .filter_map(|(id, c)| self.dim_look(id, c, &place, k))
                .collect(),
        }
    }

    /// 円の中心の十字。同じ中心の円は、いちばん大きいものだけ。
    fn center_marks(&self, place: &impl Fn(P2) -> P2, k: f64) -> Option<Item> {
        let mut marks: Vec<(P2, f64)> = Vec::new();
        for (id, e) in &self.sketch.entities {
            let (
                Entity::Circle { center, radius, .. },
                LineStyle::Visible | LineStyle::Thin | LineStyle::Hidden,
            ) = (e, self.sketch.style(id))
            else {
                continue;
            };
            if e.construction() {
                continue;
            }
            let (c, r) = (place(self.sketch.xy(center)), radius * k);
            match marks.iter_mut().find(|(other, _)| distance(*other, c) < 1e-6) {
                Some((_, largest)) => *largest = largest.max(r),
                None => marks.push((c, r)),
            }
        }
        let cross = |([x, y], r): (P2, f64)| {
            let r = r + CENTER_OVER;
            [[x - r, y, x + r, y], [x, y - r, x, y + r]]
        };
        (!marks.is_empty()).then(|| Item::Lines {
            layer: Layer::Center,
            segs: marks.into_iter().flat_map(cross).collect(),
        })
    }

    /// ハッチングの線。囲まれていなければ `None`。
    pub fn hatch_segments(&self, h: &Hatch, place: &impl Fn(P2) -> P2, k: f64) -> Option<Vec<Segment>> {
        let sk = &self.sketch;
        let mut lines = Vec::new();
        for (id, e) in &sk.entities {
            let drawn = matches!(sk.style(id), LineStyle::Visible | LineStyle::Thin);
            if e.is_point() || e.construction() || !drawn || matches!(e, Entity::Text { .. }) {
                continue;
            }
            let points = sampled(&sk.curve(id), k);
            lines.extend(points.windows(2).map(|w| [place(w[0]), place(w[1])]));
        }
        let edges = region(&lines, place(h.at))?;
        let segs = hatch_lines(&edges, h.angle, h.pitch).into_iter();
        Some(segs.map(|[a, b]| [a[0], a[1], b[0], b[1]]).collect())
    }
}

fn arc_center(curve: &Curve) -> Option<P2> {
    match curve {
        Curve::Arc { center, .. } => Some(*center),
        _ => None,
    }
}

fn unit(d: P2) -> Option<P2> {
    let l = length2(d);
    (l > 1e-12).then(|| times(d, 1.0 / l))
}

/// 用紙の上でなめらかに見える細かさの折れ線。
fn sampled(curve: &Curve, k: f64) -> Vec<P2> {
    curve.sample(((curve.length() * k * 2.0) as usize).clamp(72, 720))
}

fn curve_item(layer: Layer, curve: &Curve, place: &impl Fn(P2) -> P2, k: f64) -> Item {
    match *curve {
        Curve::Line { start, end } => {
            let (a, b) = (place(start), place(end));
            Item::Lines {
                layer,
                segs: vec![[a[0], a[1], b[0], b[1]]],
            }
        }
        Curve::Arc { center, radius, .. } if curve.closed() => Item::Circle {
            layer,
            c: place(center),
            r: radius * k,
        },
        Curve::Arc {
            center,
            radius,
            start_angle,
            sweep,
        } => Item::Arc {
            layer,
            c: place(center),
            r: radius * k,
            a0: start_angle.min(start_angle + sweep).to_degrees(),
            a1: start_angle.max(start_angle + sweep).to_degrees(),
        },
        Curve::Spline(_) => Item::Path {
            layer,
            pts: sampled(curve, k).into_iter().map(place).collect(),
        },
    }
}

/// 文字は、行ごとに文字のまま出す（PDF・DXF で文字として読める）。
fn text_items(at: P2, l: &Lettering, k: f64) -> Vec<Item> {
    let (sin, cos) = l.angle.to_radians().sin_cos();
    let h = l.height * k;
    let line = |(i, s): (usize, &str)| Item::Text {
        layer: Layer::Thin,
        p: plus(at, [sin, -cos], i as f64 * LINE_PITCH * h),
        h,
        s: s.into(),
        align: match l.align {
            sketch::Align::Left => Align::Left,
            sketch::Align::Center => Align::Center,
            sketch::Align::Right => Align::Right,
        },
        angle: l.angle,
    };
    l.text.lines().enumerate().map(line).collect()
}
