//! 図面の CAD データ（D60）: シート（用紙・縮尺）、ビュー（モデルの投影図）、寸法。
//!
//! - 座標は用紙の mm（原点 = 左下、y は上向き）。ビューの位置 (x, y) は「ワールドの原点の投影」を置く場所なので、
//!   投影図（親から派生したビュー）は親と x か y をそろえるだけで位置が合う
//! - 投影図の向きは、親の向きを 90° 回したもの（第三角法: 右に置けば右から見た図）
//! - 断面図・詳細図も向きと切る位置（詳細図は円）を自分で持つ。親は、切断線・円の印を描く相手と、位置をそろえる相手（D92）
//! - 寸法の相手はモデルのエッジの永続名（`edge:名前@vertex|mid|center`、円は `edge:名前`）。モデルが変わると値も位置も追従する
//! - 形（投影）は保存しない。モデルの今の表示メッシュから作り、メッシュが同じ間は使い回す

use std::sync::{Arc, Mutex, MutexGuard};

use agentcad_core::polyline::{edge_shapes, fit_circle};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{json, Value};

use super::draft::{DimText, Draft, Hatch};
use super::render::{value_text, Drawn};
use super::section::CutPlane;
use super::view::{clip_to_circle, project, At, Frame, Shapes, ViewGeometry};
use super::{dot2, minus, plus, times};
use crate::curves2::{distance, P2};
use crate::display::DisplayMesh;
use crate::error::{fail, Error, Result};
use crate::geom::{self, add, along, cross, dot, scale, OtherEnd, P3};
use crate::history::{History, Undoable};
use crate::naming::base_name;
use crate::part::features::renamed_edge;
use crate::sketch::{Sketch, Solved};

/// 版は、面・エッジの名前の付け方を表す（パートと同じ。D154）。
pub const FORMAT: &str = "agentcad.drawing/2";
/// 用紙（横置きの幅・高さ mm）。
pub const SHEETS: [(&str, P2); 5] = [
    ("A4", [297.0, 210.0]),
    ("A3", [420.0, 297.0]),
    ("A2", [594.0, 420.0]),
    ("A1", [841.0, 594.0]),
    ("A0", [1189.0, 841.0]),
];
/// 選べる縮尺（大きい順）。
pub const SCALES: [Scale; 10] = [
    Scale(10.0, 1.0),
    Scale(5.0, 1.0),
    Scale(2.0, 1.0),
    Scale(1.0, 1.0),
    Scale(1.0, 2.0),
    Scale(1.0, 5.0),
    Scale(1.0, 10.0),
    Scale(1.0, 20.0),
    Scale(1.0, 50.0),
    Scale(1.0, 100.0),
];
/// ハッチングの間隔（用紙の mm）。
const HATCH: f64 = 2.5;
/// 枠の余白。
pub const MARGIN: f64 = 10.0;
/// 表題欄の幅・高さ。
pub const TITLE: P2 = [170.0, 32.0];

// ---------------------------------------------------------------- 定義

/// 縮尺（分子・分母）。
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(try_from = "Value")]
pub struct Scale(pub f64, pub f64);

impl Scale {
    pub fn ratio(self) -> f64 {
        self.0 / self.1
    }
}

impl Serialize for Scale {
    /// 整数なら整数で書く。
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let number = |v: f64| match v.fract() == 0.0 && v.abs() < 1e15 {
            true => json!(v as i64),
            false => json!(v),
        };
        [number(self.0), number(self.1)].serialize(s)
    }
}

impl std::fmt::Display for Scale {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", value_text(self.0), value_text(self.1))
    }
}

impl TryFrom<Value> for Scale {
    type Error = Error;

    /// `[分子, 分母]` か `"1:2"` の文字。
    fn try_from(value: Value) -> Result<Scale> {
        let number = |v: &Value| match v {
            Value::String(s) => s.trim().parse().ok(),
            v => v.as_f64(),
        };
        let parts = match &value {
            Value::String(s) => {
                let parts: Vec<Value> = s.replace('：', ":").split(':').map(Value::from).collect();
                if parts.len() != 2 {
                    fail!("縮尺は 1:2 のように書いてください: {s}");
                }
                parts
            }
            Value::Array(parts) => parts.clone(),
            _ => vec![],
        };
        let of = |i: usize| parts.get(i).and_then(number);
        let (Some(n), Some(d)) = (of(0), of(1)) else {
            fail!("縮尺が不正です: {value}");
        };
        if !(n > 0.0 && d > 0.0) {
            fail!("縮尺は正の数にしてください");
        }
        Ok(Scale(n, d))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub size: String,
    pub landscape: bool,
    pub scale: Scale,
}

/// 親のどちら側に置くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
pub enum Side {
    Right,
    Left,
    Up,
    Down,
}

impl TryFrom<String> for Side {
    type Error = Error;

    fn try_from(name: String) -> Result<Side> {
        Ok(match name.as_str() {
            "right" => Side::Right,
            "left" => Side::Left,
            "up" => Side::Up,
            "down" => Side::Down,
            _ => fail!("未知の向き: {name}"),
        })
    }
}

/// 断面図の切り方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    /// 切る位置（見る人の向きの座標）。
    pub plane: f64,
    /// 親の図の切断線（親の図の座標。モデルの mm）。
    pub line: [P2; 2],
    pub side: Side,
    /// 切らない部品。
    #[serde(default)]
    pub uncut: Vec<String>,
    /// ハッチングの間隔（用紙の mm。0 で描かない）。
    pub hatch: f64,
}

/// 詳細図の円（親の図の座標）。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    pub center: P2,
    pub r: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    #[serde(flatten)]
    pub frame: Frame,
    pub parent: Option<String>,
    /// 親とそろえる側（モデルビュー・詳細図・斜めの断面図には無い）。
    pub side: Option<Side>,
    /// `None` はシートの縮尺。
    pub scale: Option<Scale>,
    /// 隠線を描くか。
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
    /// 断面図・詳細図の記号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 中心線・中心マークを描くか。
    #[serde(default)]
    pub centers: bool,
    pub x: f64,
    pub y: f64,
}

/// 寸法の相手。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub src: String,
    /// 最後に見つけた位置（ワールド座標）。どちらの端かを決めるのと、名前が変わったときに探すのに使う。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<P3>,
    #[serde(default, skip_serializing_if = "OtherEnd::is_none")]
    pub other: OtherEnd<P3>,
}

/// 長さ寸法の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    H,
    V,
    Aligned,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum DimKind {
    Linear {
        a: Anchor,
        b: Anchor,
        dir: Direction,
    },
    Diameter {
        a: Anchor,
    },
    Radius {
        a: Anchor,
    },
    /// 注記（自由な文字。室名など。D73）。`h` は文字の高さ
    Note {
        text: String,
        h: f64,
        /// 引出線の先（`pos` と同じ座標）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leader: Option<P2>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dim {
    /// 空なら、ビューでなく用紙に付いた注記。
    pub view: String,
    #[serde(flatten)]
    pub kind: DimKind,
    /// 文字の位置（ビューの位置からの用紙の mm）。
    pub pos: P2,
    /// 値の前後の文字と公差。
    #[serde(default, skip_serializing_if = "DimText::is_empty")]
    pub mark: DimText,
}

/// 表題欄に書くこと（空の欄は描かない）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleBlock {
    /// 図番
    pub number: String,
    /// 材質
    pub material: String,
    /// 作成者
    pub author: String,
}

impl TitleBlock {
    pub fn is_empty(&self) -> bool {
        *self == TitleBlock::default()
    }
}

/// 保存する内容。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    pub format: String,
    /// モデルの CAD データの ID（ファイルの中では、モデルのファイルの相対パス）。空なら、モデルの無い図面（D115）。
    #[serde(default)]
    pub model: String,
    pub sheet: Sheet,
    /// 空ならモデルの名前。
    #[serde(default)]
    pub title: String,
    pub views: IndexMap<String, View>,
    pub dims: IndexMap<String, Dim>,
    /// 用紙に直接描いた線（D115）。
    #[serde(default, skip_serializing_if = "Draft::is_empty")]
    pub draft: Draft,
    #[serde(default, skip_serializing_if = "TitleBlock::is_empty")]
    pub block: TitleBlock,
    #[serde(default)]
    seq: u64,
}

// ---------------------------------------------------------------- 編集の指定

/// 置くビュー。
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NewView {
    pub orient: Option<String>,
    /// 図の中心を置く位置。省くと用紙の中央（投影図は親の隣）。
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub parent: Option<String>,
    pub side: Option<Side>,
    pub section: Option<NewSection>,
    pub detail: Option<Detail>,
    pub centers: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewSection {
    pub line: [P2; 2],
    pub uncut: Option<Vec<String>>,
    pub hatch: Option<f64>,
}

/// ビューの設定の変更（`None` は変えない）。
#[derive(Clone, Debug, Default)]
pub struct ViewChange {
    pub scale: Option<Option<Scale>>,
    pub hidden: Option<bool>,
    pub centers: Option<bool>,
    pub plane: Option<f64>,
    pub uncut: Option<Vec<String>>,
    pub hatch: Option<f64>,
    pub radius: Option<f64>,
}

// ---------------------------------------------------------------- 向き

/// 親の向きから、`side` に置く投影図の向き（第三角法）。
pub fn projected_frame(parent: Frame, side: Side) -> Frame {
    let toward = parent.toward();
    let away = scale(toward, -1.0);
    let Frame { right, up } = parent;
    match side {
        Side::Right => Frame { right: away, up },
        Side::Left => Frame { right: toward, up },
        Side::Up => Frame { right, up: away },
        Side::Down => Frame { right, up: toward },
    }
}

/// 断面図の向き・切る位置と、親とそろえる側（斜めの切断線なら無し）。親の図の上の切断線を、`side` の側から見る。
pub fn section_frame(parent: Frame, line: [P2; 2], side: Side) -> Result<(Frame, f64, Option<Side>)> {
    let [a, b] = line;
    let length = distance(a, b);
    if length < 1e-9 {
        fail!("切断線の 2 点が同じ位置です");
    }
    let t = times(minus(b, a), 1.0 / length);
    let toward = match side {
        Side::Right => [1.0, 0.0],
        Side::Left => [-1.0, 0.0],
        Side::Up => [0.0, 1.0],
        Side::Down => [0.0, -1.0],
    };
    let mut m = [t[1], -t[0]]; // 切断線に垂直で、見る人の側を向く
    if dot2(m, toward).abs() < 1e-9 {
        fail!("切断線と平行な側には断面図を置けません");
    }
    if dot2(m, toward) < 0.0 {
        m = m.map(|v| -v);
    }
    let world = |[x, y]: P2| add(scale(parent.right, x), scale(parent.up, y));
    let (normal, along) = (world(m), world(t));
    let forward = |positive: bool| if positive { along } else { scale(along, -1.0) };
    let frame = if m[0].abs() >= m[1].abs() {
        // 左右に置く: 切断線の向きが図の上
        let up = forward(t[1] > 0.0);
        Frame {
            right: cross(up, normal),
            up,
        }
    } else {
        let right = forward(t[0] > 0.0);
        Frame {
            right,
            up: cross(normal, right),
        }
    };
    let square = m[0].abs().min(m[1].abs()) < 1e-9;
    Ok((frame, dot2(a, m), square.then_some(side)))
}

/// 文字の位置から寸法の向きを決める（一般的な 3D CAD のスマート寸法と同じ考え方）: 2 点の x の範囲の上下に置けば水平、
/// y の範囲の左右に置けば垂直、それ以外（斜めの外）は近いほうの辺で決める。
pub fn auto_direction(a: P2, b: P2, pos: P2) -> Direction {
    let range = |k: usize| (a[k].min(b[k]), a[k].max(b[k]));
    let inside = |k: usize| range(k).0 <= pos[k] && pos[k] <= range(k).1;
    let gap = |k: usize| (pos[k] - range(k).0).abs().min((pos[k] - range(k).1).abs());
    let (in_x, in_y) = (inside(0), inside(1));
    if (a[1] - b[1]).abs() < 1e-9 || (in_x && !in_y) {
        Direction::H
    } else if (a[0] - b[0]).abs() < 1e-9 || (in_y && !in_x) {
        Direction::V
    } else if in_x && in_y {
        Direction::Aligned
    } else if gap(1) > gap(0) {
        Direction::H
    } else {
        Direction::V
    }
}

/// 覚えていた位置から、動いていないとみなせるか。
fn is_near(p: P3, known: P3) -> bool {
    geom::distance(p, known) <= 1e-6 * known.iter().fold(1.0, |m: f64, v| m.max(v.abs()))
}

/// エッジの折れ線の上の、寸法を付ける点と、`Vertex` なら反対の端。
///
/// `Vertex` は、覚えていた 2 つの端と同じ向きに並ぶほうの端。反対の端を覚えていなければ、`hint` に近いほうの端。
pub(super) fn anchor_point(
    points: &[P3],
    at: At,
    hint: P3,
    other: OtherEnd<P3>,
) -> Option<(P3, OtherEnd<P3>)> {
    let (a, b) = (points[0], points[points.len() - 1]);
    match at {
        At::Vertex => {
            let (own, far) = geom::same_end([a, b], hint, other);
            Some((own, OtherEnd(Some(far))))
        }
        At::Mid => Some((along(scale(a, 0.5), b, 0.5), OtherEnd(None))),
        At::Center => fit_circle(points).map(|c| (c.0, OtherEnd(None))),
    }
}

/// `edge:名前@種類` → (名前, 種類)。
fn split_source(src: &str) -> (&str, Option<At>) {
    let (edge, at) = src.split_once('@').unwrap_or((src, ""));
    (edge.strip_prefix("edge:").unwrap_or(edge), At::by_name(at))
}

fn note_text(text: &str) -> Result<String> {
    match text.trim() {
        "" => fail!("注記の文字が空です"),
        text => Ok(text.into()),
    }
}

fn note_height(h: f64) -> Result<f64> {
    if !(0.5..=50.0).contains(&h) {
        fail!("文字の高さは 0.5〜50 mm にしてください");
    }
    Ok(h)
}

fn detail_radius(r: f64) -> Result<f64> {
    if r.is_nan() || r <= 0.0 {
        fail!("詳細図の円の半径は正の数にしてください");
    }
    Ok(r)
}

// ---------------------------------------------------------------- CAD データ

/// 投影したビューの形と、描く要素。
pub struct Projected {
    pub geometry: ViewGeometry,
    /// 縮尺・設定ごとの、描く要素（編集のたびに全部のビューを作り直さない）。
    pub drawn: Mutex<Vec<(DrawnFor, Arc<Drawn>)>>,
}

/// 描く要素が変わる設定。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnFor {
    pub scale: f64,
    pub hidden: bool,
    pub centers: bool,
    /// 円・円弧を、線分でなく円・円弧で描く（DXF）。
    pub curves: bool,
}

#[derive(Clone, PartialEq)]
struct Look {
    frame: Frame,
    cut: Option<CutPlane>,
    detail: Option<Detail>,
}

/// モデルのメッシュから作ったもの。
struct Cache {
    mesh: Arc<DisplayMesh>,
    shapes: Arc<Shapes>,
    views: Vec<(Look, Arc<Projected>)>,
}

pub struct Drawing {
    pub definition: Definition,
    /// モデルの今の表示メッシュ。作業場（`Workspace::drawing`）が、使う前に新しくする。無ければその理由。
    pub mesh: Result<Arc<DisplayMesh>>,
    /// 寸法の相手が以前の名前（書式の版が 1）のまま。作業場が、モデルを開いたあとで書き換える。
    pub outdated: bool,
    history: History<Definition>,
    /// 作図のスケッチと、その診断（状態を返すたびに解き直さない）。
    solved: Option<(Sketch, Solved)>,
    cache: Mutex<Option<Cache>>,
}

impl Undoable for Drawing {
    type Snapshot = Definition;

    fn past(&self) -> &History<Definition> {
        &self.history
    }

    fn history(&mut self) -> &mut History<Definition> {
        &mut self.history
    }

    fn snapshot(&self) -> Definition {
        self.definition.clone()
    }

    fn restore(&mut self, snapshot: Definition) {
        self.definition = snapshot;
    }

    fn changed(&mut self) {}
}

impl Drawing {
    /// CAD データ `model` の、まだビューの無い図面。`model` が空なら、用紙に直接描くだけの図面。
    pub fn new(model: &str) -> Drawing {
        Drawing::from_definition(Definition {
            format: FORMAT.into(),
            model: model.into(),
            sheet: Sheet {
                size: "A3".into(),
                landscape: true,
                scale: Scale(1.0, 1.0),
            },
            title: String::new(),
            views: IndexMap::new(),
            dims: IndexMap::new(),
            draft: Draft::default(),
            block: TitleBlock::default(),
            seq: 0,
        })
    }

    fn from_definition(definition: Definition) -> Drawing {
        Drawing {
            definition,
            mesh: Err(Error::new("モデルにボディがありません")),
            history: History::default(),
            outdated: false,
            solved: None,
            cache: Mutex::new(None),
        }
    }

    pub fn from_value(value: Value) -> Result<Drawing> {
        let definition = serde_json::from_value(value);
        let definition: Definition = definition.map_err(|e| Error(format!("図面の定義を読めません: {e}")))?;
        definition.draft.sketch.check()?;
        let mut drawing = Drawing::from_definition(definition);
        drawing.outdated = drawing.definition.format != FORMAT;
        drawing.definition.format = FORMAT.into();
        Ok(drawing)
    }

    /// 寸法の相手のエッジの名前を書き換える。
    pub fn rename_edges(&mut self, rename: impl Fn(&str) -> Option<String>) {
        for dim in self.definition.dims.values_mut() {
            let anchors = match &mut dim.kind {
                DimKind::Linear { a, b, .. } => vec![a, b],
                DimKind::Diameter { a } | DimKind::Radius { a } => vec![a],
                DimKind::Note { .. } => vec![],
            };
            for anchor in anchors {
                if let Some(new) = renamed_edge(&anchor.src, &rename) {
                    anchor.src = new;
                }
            }
        }
    }

    // ------------------------------------------------------------ シート
    /// 用紙の幅・高さ。
    pub fn size(&self) -> P2 {
        let sheet = &self.definition.sheet;
        let found = SHEETS.iter().find(|(name, _)| *name == sheet.size);
        let [w, h] = found.map_or(SHEETS[1].1, |(_, size)| *size);
        if sheet.landscape {
            [w, h]
        } else {
            [h, w]
        }
    }

    pub fn set_sheet(
        &mut self,
        size: Option<&str>,
        landscape: Option<bool>,
        scale: Option<Scale>,
    ) -> Result<()> {
        let (center, ratio) = (self.center(), self.definition.sheet.scale.ratio());
        let sheet = &mut self.definition.sheet;
        if let Some(size) = size {
            if !SHEETS.iter().any(|(name, _)| *name == size) {
                fail!("未知の用紙: {size}");
            }
            sheet.size = size.into();
        }
        sheet.landscape = landscape.unwrap_or(sheet.landscape);
        sheet.scale = scale.unwrap_or(sheet.scale);
        self.follow_sheet(center, ratio);
        Ok(())
    }

    /// 用紙の中央（用紙に描いた線の原点）。
    pub fn center(&self) -> P2 {
        self.size().map(|v| v / 2.0)
    }

    pub fn has_model(&self) -> bool {
        !self.definition.model.is_empty()
    }

    /// 用紙・縮尺が変わる前の中央 `center`・倍率 `ratio` から、用紙に描いた線の文字と、用紙に付いた注記を合わせる。
    fn follow_sheet(&mut self, center: P2, ratio: f64) {
        let (now, k) = (self.center(), self.definition.sheet.scale.ratio() / ratio);
        if k != 1.0 {
            self.definition.draft.rescale(k);
        }
        if k == 1.0 && now == center {
            return;
        }
        let moved = |p: P2| plus(now, minus(p, center), k);
        for dim in self.definition.dims.values_mut().filter(|d| d.view.is_empty()) {
            let DimKind::Note { leader, .. } = &mut dim.kind else {
                continue;
            };
            // 引出線の先は図に、文字はその先からの離れを保つ
            dim.pos = match *leader {
                Some(tip) => plus(moved(tip), minus(dim.pos, tip), 1.0),
                None => moved(dim.pos),
            };
            *leader = leader.map(moved);
        }
    }

    fn scale_of(&self, view: &View) -> Scale {
        view.scale.unwrap_or(self.definition.sheet.scale)
    }

    pub fn ratio_of(&self, view: &View) -> f64 {
        self.scale_of(view).ratio()
    }

    /// 標準 3 面図が用紙に入る、いちばん大きい標準の縮尺。
    pub fn auto_scale(&self) -> Result<Scale> {
        let mesh = self.mesh.as_ref().map_err(Clone::clone)?;
        let [dx, dy, dz] = match mesh.positions.is_empty() {
            true => [1.0; 3],
            false => {
                let (low, high) = mesh.bounds();
                geom::sub(high, low)
            }
        };
        let need = [dx + dz, dy + dz]; // 正面 + 右側面 / 正面 + 平面
        let [w, h] = self.size();
        // 寸法を書く余白を残す: ビューの間隔と、使える範囲の 7 割まで
        let free = [w - 2.0 * MARGIN - 30.0, h - 2.0 * MARGIN - TITLE[1] - 30.0].map(|v| v * 0.7);
        let fits = |s: &&Scale| (0..2).all(|k| need[k] * s.0 / s.1 <= free[k]);
        let smallest = SCALES[SCALES.len() - 1];
        Ok(SCALES.iter().find(fits).copied().unwrap_or(smallest))
    }

    // ------------------------------------------------------------ 形
    /// 部品の名前（アセンブリの図面だけ。断面図で切らない部品を選ぶのに使う）。
    pub fn components(&self) -> &[String] {
        self.mesh.as_ref().map_or(&[], |m| &m.components)
    }

    /// 今のメッシュから作ったものの置き場所。メッシュが変わっていれば空にする。
    fn cache(&self) -> Result<(Arc<DisplayMesh>, MutexGuard<'_, Option<Cache>>)> {
        let mesh = self.mesh.clone()?;
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if !cache.as_ref().is_some_and(|c| Arc::ptr_eq(&c.mesh, &mesh)) {
            let owner = mesh.edge_of_segment.iter().map(|&e| i64::from(e));
            *cache = Some(Cache {
                shapes: Arc::new(edge_shapes(owner.zip(mesh.edges.iter().copied()))),
                mesh: mesh.clone(),
                views: vec![],
            });
        }
        Ok((mesh, cache))
    }

    fn shapes(&self) -> Result<(Arc<DisplayMesh>, Arc<Shapes>)> {
        let (mesh, cache) = self.cache()?;
        let shapes = cache.as_ref().map(|c| c.shapes.clone()).unwrap_or_default();
        Ok((mesh, shapes))
    }

    pub fn geometry(&self, view: &View) -> Result<Arc<Projected>> {
        let cut = view.section.as_ref().map(|s| CutPlane {
            at: s.plane,
            uncut: s.uncut.clone(),
            pitch: s.hatch / self.ratio_of(view),
        });
        let whole = Look {
            frame: view.frame,
            cut,
            detail: None,
        };
        let look = Look {
            detail: view.detail,
            ..whole.clone()
        };
        let (mesh, mut cache) = self.cache()?;
        let Some(Cache { shapes, views, .. }) = cache.as_mut() else {
            fail!("図の形がありません");
        };
        let mut made = |look: &Look, make: &dyn Fn() -> ViewGeometry| {
            if let Some((_, found)) = views.iter().find(|(l, _)| l == look) {
                return found.clone();
            }
            let projected = Arc::new(Projected {
                geometry: make(),
                drawn: Mutex::default(),
            });
            views.push((look.clone(), projected.clone()));
            projected
        };
        let full = made(&whole, &|| project(&mesh, look.frame, shapes, whole.cut.as_ref()));
        Ok(match look.detail {
            None => full,
            Some(d) => made(&look, &|| clip_to_circle(&full.geometry, d.center, d.r)),
        })
    }

    // ------------------------------------------------------------ ビュー
    pub fn view(&self, id: &str) -> Result<&View> {
        let found = self.definition.views.get(id);
        found.ok_or_else(|| Error(format!("ビュー {id} がありません")))
    }

    fn view_mut(&mut self, id: &str) -> Result<&mut View> {
        let found = self.definition.views.get_mut(id);
        found.ok_or_else(|| Error(format!("ビュー {id} がありません")))
    }

    fn new_id(&mut self, prefix: &str) -> String {
        self.definition.seq += 1;
        format!("{prefix}{}", self.definition.seq)
    }

    /// モデルビュー（`orient`）か、親 `parent` の `side` に置く投影図・断面図か、親の一部を大きくした詳細図（縮尺は親の 2 倍）。
    pub fn add_view(&mut self, new: NewView) -> Result<String> {
        let parent = match &new.parent {
            Some(id) => Some(self.view(id)?.clone()),
            None => None,
        };
        let side = new.side.unwrap_or(Side::Right);
        let blank = |frame: Frame| View {
            frame,
            parent: new.parent.clone(),
            side: None,
            scale: parent.as_ref().and_then(|p| p.scale),
            hidden: false,
            detail: None,
            section: None,
            label: None,
            centers: new.centers,
            x: 0.0,
            y: 0.0,
        };
        let mut view = match (&parent, new.detail, &new.section) {
            (None, Some(_), _) | (None, _, Some(_)) => {
                fail!("断面図・詳細図の元にするビューを指定してください")
            }
            (Some(p), Some(detail), _) => {
                detail_radius(detail.r)?;
                let Scale(n, d) = self.scale_of(p);
                let twice = if d == 1.0 {
                    Scale(2.0 * n, d)
                } else {
                    Scale(n, d / 2.0)
                };
                View {
                    scale: Some(twice),
                    hidden: p.hidden,
                    detail: Some(detail),
                    section: p.section.clone(),
                    label: Some(self.next_label()),
                    ..blank(p.frame)
                }
            }
            (Some(p), None, Some(cut)) => {
                let (frame, plane, aligned) = section_frame(p.frame, cut.line, side)?;
                let section = Section {
                    plane,
                    line: cut.line,
                    side,
                    uncut: self.known_components(cut.uncut.as_deref().unwrap_or_default())?,
                    hatch: hatch_pitch(cut.hatch.unwrap_or(HATCH))?,
                };
                View {
                    side: aligned,
                    section: Some(section),
                    label: Some(self.next_label()),
                    ..blank(frame)
                }
            }
            (Some(p), None, None) => View {
                side: Some(side),
                hidden: p.hidden,
                ..blank(projected_frame(p.frame, side))
            },
            (None, None, None) => {
                let orient = new.orient.as_deref().unwrap_or("None");
                let Some(frame) = Frame::by_name(orient) else {
                    fail!("未知の向き: {orient}");
                };
                blank(frame)
            }
        };
        let [w, h] = self.size();
        (view.x, view.y) = (new.x.unwrap_or(w / 2.0), new.y.unwrap_or(h / 2.0));
        let placed = new.x.is_some() && new.y.is_some();
        if placed {
            // 指定した位置に、図の中心が来るように
            let [x0, y0, x1, y1] = self.geometry(&view)?.geometry.bbox;
            let s = self.ratio_of(&view);
            view.x -= (x0 + x1) / 2.0 * s;
            view.y -= (y0 + y1) / 2.0 * s;
        }
        if let (Some(p), false) = (&parent, placed) {
            self.place_beside(&mut view, p)?;
        }
        let id = self.new_id("View");
        self.definition.views.insert(id.clone(), view);
        self.align(&id);
        Ok(id)
    }

    /// 断面図・詳細図の記号（A, B, …, Z, AA, …）。使っていない最初のもの。
    fn next_label(&self) -> String {
        let letters = || ('A'..='Z').map(String::from);
        let pairs = letters().flat_map(|a| letters().map(move |b| format!("{a}{b}")));
        let used = |s: &String| {
            self.definition
                .views
                .values()
                .any(|v| v.label.as_ref() == Some(s))
        };
        letters().chain(pairs).find(|s| !used(s)).unwrap_or_default()
    }

    /// 部品の名前を確かめて、並べ直す。
    fn known_components(&self, names: &[String]) -> Result<Vec<String>> {
        let mut names = names.to_vec();
        names.sort();
        names.dedup();
        let known = self.components();
        let unknown: Vec<&str> = names
            .iter()
            .filter(|n| !known.contains(n))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            fail!("部品がありません: {}", unknown.join(", "));
        }
        Ok(names)
    }

    /// 親の隣に、外接箱が 15 mm 離れるように置く。
    fn place_beside(&self, view: &mut View, parent: &View) -> Result<()> {
        const GAP: f64 = 15.0;
        let scaled = |v: &View| -> Result<[f64; 4]> {
            let s = self.ratio_of(v);
            Ok(self.geometry(v)?.geometry.bbox.map(|c| c * s))
        };
        let (a, b) = (scaled(parent)?, scaled(view)?);
        (view.x, view.y) = (parent.x, parent.y);
        match view.side {
            Some(Side::Right) => view.x += a[2] + GAP - b[0],
            Some(Side::Left) => view.x += a[0] - GAP - b[2],
            Some(Side::Up) => view.y += a[3] + GAP - b[1],
            Some(Side::Down) => view.y += a[1] - GAP - b[3],
            // 詳細図・斜めの断面図: 右に、中心の高さをそろえて
            None => {
                view.x += a[2] + GAP - b[0];
                view.y += (a[1] + a[3]) / 2.0 - (b[1] + b[3]) / 2.0;
            }
        }
        Ok(())
    }

    /// 投影図は親と位置をそろえる（左右の図は y、上下の図は x）。
    fn align(&mut self, id: &str) {
        let views = &mut self.definition.views;
        let of = |v: &View| Some((v.side?, v.parent.clone()?));
        let Some((side, parent)) = views.get(id).and_then(of) else {
            return;
        };
        let Some((x, y)) = views.get(&parent).map(|p| (p.x, p.y)) else {
            return;
        };
        if let Some(v) = views.get_mut(id) {
            match side {
                Side::Right | Side::Left => v.y = y,
                Side::Up | Side::Down => v.x = x,
            }
        }
    }

    pub fn move_view(&mut self, id: &str, x: f64, y: f64) -> Result<()> {
        let v = self.view_mut(id)?;
        (v.x, v.y) = (x, y);
        self.align(id);
        // 子（投影図）は、そろえる方向だけついてくる
        let child = |(cid, c): (&String, &View)| {
            (c.parent.as_deref() == Some(id) && c.side.is_some()).then(|| cid.clone())
        };
        let children: Vec<String> = self.definition.views.iter().filter_map(child).collect();
        children.iter().for_each(|c| self.align(c));
        Ok(())
    }

    pub fn set_view(&mut self, id: &str, change: ViewChange) -> Result<()> {
        let mut v = self.view(id)?.clone();
        if change.plane.is_some() || change.uncut.is_some() || change.hatch.is_some() {
            let parent = v.parent.as_ref().and_then(|p| self.definition.views.get(p));
            let (Some(cut), None) = (&mut v.section, &v.detail) else {
                fail!("断面図ではありません");
            };
            if let Some(uncut) = &change.uncut {
                cut.uncut = self.known_components(uncut)?;
            }
            if let Some(hatch) = change.hatch {
                cut.hatch = hatch_pitch(hatch)?;
            }
            if let Some(plane) = change.plane {
                if let Some(p) = parent {
                    // 親の図の切断線も動かす
                    let shift = p.frame.flat(scale(v.frame.toward(), plane - cut.plane));
                    cut.line = cut.line.map(|q| plus(q, shift, 1.0));
                }
                cut.plane = plane;
            }
            // この断面図の詳細図も、同じ切り口にする
            for c in self.definition.views.values_mut() {
                if c.parent.as_deref() == Some(id) && c.detail.is_some() {
                    c.section.clone_from(&v.section);
                }
            }
        }
        if let Some(radius) = change.radius {
            let Some(detail) = &mut v.detail else {
                fail!("詳細図ではありません");
            };
            detail.r = detail_radius(radius)?;
        }
        v.centers = change.centers.unwrap_or(v.centers);
        v.scale = change.scale.unwrap_or(v.scale);
        v.hidden = change.hidden.unwrap_or(v.hidden);
        *self.view_mut(id)? = v;
        Ok(())
    }

    /// 作図の診断。
    pub fn solved(&mut self) -> Result<Solved> {
        let sketch = &self.definition.draft.sketch;
        if let Some((_, solved)) = self.solved.as_ref().filter(|(of, _)| of == sketch) {
            return Ok(solved.clone());
        }
        let solved = sketch.clone().solve()?;
        self.solved = Some((sketch.clone(), solved.clone()));
        Ok(solved)
    }

    /// 作図のスケッチを取り替えて解く。
    pub fn set_draft(&mut self, sketch: Sketch) -> Result<()> {
        let k = self.definition.sheet.scale.ratio();
        let draft = &mut self.definition.draft;
        draft.sketch = sketch;
        let solved = draft.settle(k)?;
        self.solved = Some((draft.sketch.clone(), solved));
        Ok(())
    }

    /// 寸法の値の前後の文字と公差。`id` はビューの寸法か、作図の寸法。
    pub fn set_mark(&mut self, id: &str, mark: DimText) -> Result<()> {
        mark.check()?;
        let d = &mut self.definition;
        let is_note = |dim: &Dim| matches!(dim.kind, DimKind::Note { .. });
        if let Some(dim) = d.dims.get_mut(id).filter(|dim| !is_note(dim)) {
            dim.mark = mark;
        } else if d
            .draft
            .sketch
            .constraints
            .get(id)
            .is_some_and(|c| c.value.is_some())
        {
            match mark.is_empty() {
                true => drop(d.draft.texts.remove(id)),
                false => drop(d.draft.texts.insert(id.into(), mark)),
            }
        } else {
            fail!("寸法 {id} がありません");
        }
        Ok(())
    }

    /// ハッチングを足す。`at` は作図の座標。
    pub fn add_hatch(&mut self, hatch: Hatch) -> Result<String> {
        self.check_hatch(&hatch)?;
        let id = self.new_id("Hatch");
        self.definition.draft.hatches.insert(id.clone(), hatch);
        Ok(id)
    }

    pub fn check_hatch(&self, hatch: &Hatch) -> Result<()> {
        if hatch.pitch == 0.0 || !hatch.angle.is_finite() {
            fail!("ハッチングの間隔は正の値にしてください");
        }
        hatch_pitch(hatch.pitch)?;
        let k = self.definition.sheet.scale.ratio();
        let place = |p: P2| plus(self.center(), p, k);
        if self.definition.draft.hatch_segments(hatch, &place, k).is_none() {
            fail!("線で囲まれた領域がありません（すき間があると塗れません）");
        }
        Ok(())
    }

    /// ビュー（付いている寸法も）と寸法を消す。
    pub fn delete(&mut self, ids: &[String]) -> Result<()> {
        let d = &mut self.definition;
        for id in ids {
            if d.views.shift_remove(id).is_some() {
                for c in d.views.values_mut().filter(|c| c.parent.as_ref() == Some(id)) {
                    (c.parent, c.side) = (None, None); // 子は独立したビューになる
                }
                d.dims.retain(|_, dim| dim.view != *id);
            } else if d.dims.shift_remove(id).is_none() && d.draft.hatches.shift_remove(id).is_none() {
                fail!("{id} がありません");
            }
        }
        Ok(())
    }

    /// 標準 3 面図（第三角法）: 正面図、その上に平面図、右に右側面図。用紙の中ほどに並べる。
    pub fn standard_views(&mut self, centers: bool) -> Result<Vec<String>> {
        let front = self.add_view(NewView {
            orient: Some("front".into()),
            centers,
            ..NewView::default()
        })?;
        let mut beside = |side: Side| {
            self.add_view(NewView {
                parent: Some(front.clone()),
                side: Some(side),
                centers,
                ..NewView::default()
            })
        };
        let (top, right) = (beside(Side::Up)?, beside(Side::Right)?);
        let ids = vec![front, top, right];
        self.layout(&ids)?;
        Ok(ids)
    }

    /// ビューのまとまりを、枠と表題欄を避けた範囲の中央へ動かす。
    fn layout(&mut self, ids: &[String]) -> Result<()> {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for id in ids {
            let v = self.view(id)?;
            let (s, b) = (self.ratio_of(v), self.geometry(v)?.geometry.bbox);
            for (k, at) in [v.x, v.y].into_iter().enumerate() {
                low[k] = low[k].min(at + b[k] * s);
                high[k] = high[k].max(at + b[k + 2] * s);
            }
        }
        let [w, h] = self.size();
        let middle = [w / 2.0, (h + MARGIN + TITLE[1]) / 2.0]; // 表題欄の上
        let shift: P2 = std::array::from_fn(|k| middle[k] - (low[k] + high[k]) / 2.0);
        for id in ids {
            let v = self.view_mut(id)?;
            v.x += shift[0];
            v.y += shift[1];
        }
        Ok(())
    }

    // ------------------------------------------------------------ 寸法
    /// 寸法の相手の今の位置（ビュー座標、モデルの mm）と、見つかったか。見つかれば `anchor` に位置を覚え、
    /// 見つからなければ前の位置を返す。
    pub fn resolve(&self, view: &View, anchor: &mut Anchor) -> (P2, bool) {
        let hint = anchor.hint.unwrap_or_default();
        let found = self.shapes().ok().and_then(|(mesh, shapes)| {
            let (name, at) = split_source(&anchor.src);
            let at = at?;
            let index = mesh.find_edge(name);
            match index.and_then(|i| shapes.get(&(i as i64))) {
                Some(shape) => anchor_point(&shape.points, at, hint, anchor.other),
                None => {
                    // 由来が同じエッジが、前と同じ位置にあれば、そこへ付け替える（D80）
                    let hint = anchor.hint?;
                    let base = base_name(name);
                    let same = shapes.iter().filter_map(|(&i, shape)| {
                        let other = &mesh.edge_names[i as usize];
                        if base_name(other) != base {
                            return None;
                        }
                        let (p, end) = anchor_point(&shape.points, at, hint, OtherEnd(None))?;
                        let away = geom::distance(p, hint);
                        is_near(p, hint).then_some((away, other, (p, end)))
                    });
                    let (_, other, p) = same.min_by(|a, b| a.0.total_cmp(&b.0))?;
                    anchor.src = format!("edge:{other}@{}", at.name());
                    Some(p)
                }
            }
        });
        let found = found.map(|(p, other)| {
            anchor.other = other;
            p
        });
        // 計算の丸めの分しか違わないなら覚え直さない（開いただけで「変更あり」になる）
        if let Some(p) = found.filter(|&p| !anchor.hint.is_some_and(|known| is_near(p, known))) {
            anchor.hint = Some(p);
        }
        (view.frame.flat(found.unwrap_or(hint)), found.is_some())
    }

    /// 円・円弧のエッジの (中心（ビュー座標）, 半径, 閉じているか)。正面を向いていなければ `None`。
    pub fn circle_of(&self, view: &View, src: &str) -> Option<(P2, f64, bool)> {
        let (mesh, shapes) = self.shapes().ok()?;
        let name = split_source(src).0;
        let index = mesh.find_edge(name)?;
        let shape = shapes.get(&(index as i64))?;
        let (center, r, normal) = shape.circle?;
        let facing = dot(normal, view.frame.toward()).abs() >= 1.0 - 1e-9;
        facing.then(|| (view.frame.flat(center), r, shape.closed))
    }

    /// 寸法を付ける。`b` が無く `a` が円のエッジなら直径（円弧は半径）。`pos` は文字の位置。`direction` を省くと、文字の位置から
    /// 決める。
    pub fn add_dim(
        &mut self,
        view: &str,
        mut a: Anchor,
        b: Option<Anchor>,
        pos: P2,
        direction: Option<Direction>,
    ) -> Result<String> {
        let v = self.view(view)?;
        let kind = match b {
            None => {
                let Some((_, _, closed)) = self.circle_of(v, &a.src) else {
                    fail!("直径・半径の寸法は、正面を向いた円・円弧に付けてください");
                };
                let a = Anchor {
                    src: a.src.split('@').next().unwrap_or_default().into(),
                    hint: None,
                    other: OtherEnd(None),
                };
                match closed {
                    true => DimKind::Diameter { a },
                    false => DimKind::Radius { a },
                }
            }
            Some(mut b) => {
                let ((pa, found_a), (pb, found_b)) = (self.resolve(v, &mut a), self.resolve(v, &mut b));
                if !(found_a && found_b) {
                    fail!("寸法の相手が見つかりません");
                }
                if distance(pa, pb) < 1e-9 {
                    fail!("同じ位置の 2 点には寸法を付けられません");
                }
                let s = self.ratio_of(v);
                let auto = || auto_direction(times(pa, s), times(pb, s), pos);
                let dir = direction.unwrap_or_else(auto);
                DimKind::Linear { a, b, dir }
            }
        };
        Ok(self.insert_dim("Dim", view, kind, pos))
    }

    fn insert_dim(&mut self, prefix: &str, view: &str, kind: DimKind, pos: P2) -> String {
        let id = self.new_id(prefix);
        let dim = Dim {
            view: view.into(),
            kind,
            pos,
            mark: DimText::default(),
        };
        self.definition.dims.insert(id.clone(), dim);
        id
    }

    pub fn dim_mut(&mut self, id: &str) -> Result<&mut Dim> {
        let found = self.definition.dims.get_mut(id);
        found.ok_or_else(|| Error(format!("寸法 {id} がありません")))
    }

    /// 注記を付ける。`view` が空なら用紙に付ける。`pos` は文字の中心、`h` は文字の高さ（用紙の mm）、`leader` は引出線の先。
    pub fn add_note(
        &mut self,
        view: &str,
        text: &str,
        pos: P2,
        h: f64,
        leader: Option<P2>,
    ) -> Result<String> {
        if !view.is_empty() {
            self.view(view)?;
        }
        let kind = DimKind::Note {
            text: note_text(text)?,
            h: note_height(h)?,
            leader,
        };
        Ok(self.insert_dim("Note", view, kind, pos))
    }

    /// `new_leader` は引出線の先（`Some(None)` で引出線を消す）。
    pub fn set_note(
        &mut self,
        id: &str,
        new_text: Option<&str>,
        new_h: Option<f64>,
        new_leader: Option<Option<P2>>,
    ) -> Result<()> {
        let dim = self.definition.dims.get_mut(id).map(|d| &mut d.kind);
        let Some(DimKind::Note { text, h, leader }) = dim else {
            fail!("注記 {id} がありません");
        };
        if let Some(new) = new_text {
            *text = note_text(new)?;
        }
        if let Some(new) = new_h {
            *h = note_height(new)?;
        }
        *leader = new_leader.unwrap_or(*leader);
        Ok(())
    }
}

fn hatch_pitch(pitch: f64) -> Result<f64> {
    if pitch != 0.0 && !(0.3..=50.0).contains(&pitch) {
        fail!("ハッチングの間隔は 0.3〜50 mm（0 で描かない）にしてください");
    }
    Ok(pitch)
}
