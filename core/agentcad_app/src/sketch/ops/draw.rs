//! 作図ツール: クリックした点の列から要素を作る。
//!
//! 点は、既にある点の ID（共有する）か座標。種類ごとの描き方は [`DRAWINGS`] の表。

use super::{Entity, Lettering, Sketch, EPS};
use crate::curves2::{circle_center, distance, Curve, P2};
use crate::error::{fail, Error, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum PointRef {
    Id(String),
    At(P2),
}

impl From<&String> for PointRef {
    fn from(id: &String) -> Self {
        PointRef::Id(id.clone())
    }
}

impl From<&PointRef> for PointRef {
    fn from(p: &PointRef) -> Self {
        p.clone()
    }
}

impl From<P2> for PointRef {
    fn from(at: P2) -> Self {
        PointRef::At(at)
    }
}

#[derive(Clone, Debug)]
pub struct DrawOptions {
    /// 円・スロット（省くと点から測る）。
    pub radius: Option<f64>,
    /// 作図線（中心線）として作る: 線・折れ線・円・円弧。
    pub construction: bool,
    /// 多角形の辺の数。
    pub sides: usize,
    /// 折れ線・スプラインを閉じるか。
    pub closed: bool,
    /// 線の作図中の推測 (種類, 相手)（[`Sketch::infer_relations`]）。
    pub relations: Vec<(String, String)>,
    /// 文字の中身（種類が文字のとき）。
    pub lettering: Option<Lettering>,
}

impl Default for DrawOptions {
    fn default() -> Self {
        DrawOptions {
            radius: None,
            construction: false,
            sides: 6,
            closed: true,
            relations: Vec::new(),
            lettering: None,
        }
    }
}

type Make = fn(&mut Sketch, &[PointRef], &DrawOptions) -> Result<Vec<String>>;

pub struct Drawing {
    name: &'static str,
    label: &'static str,
    make: Make,
    /// クリックする点の数。
    count: usize,
    /// スケッチの点になるクリックの番号。それ以外（円の半径など）は座標だけ使う。
    anchors: &'static [usize],
}

impl Drawing {
    /// 画面の名前。
    pub fn label(&self) -> &'static str {
        self.label
    }

    pub fn keeps_point(&self, i: usize) -> bool {
        // 折れ線・スプラインはクリックがいくつでも、すべて点になる
        matches!(self.name, "polyline" | "spline") || self.anchors.contains(&i)
    }
}

const fn tool(
    name: &'static str,
    label: &'static str,
    make: Make,
    count: usize,
    anchors: &'static [usize],
) -> Drawing {
    Drawing {
        name,
        label,
        make,
        count,
        anchors,
    }
}

static DRAWINGS: &[Drawing] = &[
    tool("point", "点", point, 1, &[0]),
    tool("line", "線", line, 2, &[0, 1]),
    tool("polyline", "折れ線", polyline, 2, &[]),
    tool("rect", "矩形", rect, 2, &[0, 1]),               // 対角の 2 点
    tool("crect", "中心矩形", center_rect, 2, &[0, 1]),   // 中心, 角
    tool("circle", "円", circle, 2, &[0]),                // 中心, 円の上の点
    tool("arc", "円弧", arc, 3, &[0, 1, 2]),              // 中心, 始点, 終点
    tool("arc3", "3 点円弧", arc_through, 3, &[0, 1, 2]), // 始点, 終点, 通る点
    tool("tarc", "正接円弧", tangent_arc, 2, &[1]),       // 線・円弧の端点, 終点
    tool("slot", "スロット", slot, 3, &[0, 1]),           // 中心 1, 中心 2, 幅を決める点
    tool("spline", "スプライン", spline, 2, &[]),         // 通る点
    tool("ellipse", "楕円", ellipse, 3, &[0, 1]),         // 中心, 長軸の端, 短軸の長さを決める点
    tool("text", "文字", text, 1, &[0]),                  // 1 行目の下端の、そろえる位置
    tool("polygon", "多角形", polygon, 2, &[0, 1]),       // 中心, 頂点
];

/// 作図の種類。無ければ `None`。
pub fn drawing(name: &str) -> Option<&'static Drawing> {
    DRAWINGS.iter().find(|d| d.name == name)
}

impl Sketch {
    /// 要素を作り、作った要素の ID を返す。
    pub fn draw(&mut self, kind: &str, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
        let Some(tool) = drawing(kind) else {
            fail!("未知の要素: {kind}");
        };
        let has_radius = matches!(kind, "circle" | "slot") && options.radius.is_some();
        let needed = tool.count - usize::from(has_radius);
        if points.len() < needed {
            fail!("{}には点が {needed} つ以上いります", tool.label);
        }
        for p in points {
            match p {
                PointRef::Id(id) if !self.entities.get(id).is_some_and(Entity::is_point) => {
                    fail!("点 {id} がありません")
                }
                PointRef::At(at) if !at.iter().all(|v| v.is_finite()) => fail!("座標が数値ではありません"),
                _ => {}
            }
        }
        (tool.make)(self, points, options)
    }

    pub(super) fn at(&self, p: &PointRef) -> P2 {
        match p {
            PointRef::Id(id) => self.xy(id),
            PointRef::At(at) => *at,
        }
    }

    /// 水平・垂直に描いた線（既存の点で閉じた場合のわずかな誤差も含む）なら、その拘束を付ける。
    fn level(&mut self, line: &str) -> Result<bool> {
        let curve = self.curve(line);
        let (a, b) = (curve.start(), curve.end());
        let tol = 1e-5 * curve.length();
        let kind = if (b[1] - a[1]).abs() <= tol {
            "horizontal"
        } else if (b[0] - a[0]).abs() <= tol {
            "vertical"
        } else {
            return Ok(false);
        };
        self.constrain(kind, &[line], None).map(|_| true)
    }

    /// 作図中の推測で吸い付いた関係 (種類, 相手) を、作った線に付ける。種類は perpendicular / parallel（相手は線）、
    /// tangent（相手は円弧・円）。形が実際にそうなっているとき（ずれが小さいとき）だけ付ける。
    fn infer_relations(&mut self, line: &str, relations: &[(String, String)]) -> Result<()> {
        let curve = self.curve(line);
        let u = curve.tangent_at(0.0);
        for (kind, other) in relations {
            if !matches!(kind.as_str(), "perpendicular" | "parallel" | "tangent") {
                fail!("未知の推測: {kind}");
            }
            let holds = match self.entities.get(other) {
                Some(Entity::Circle { center, radius, .. } | Entity::Arc { center, radius, .. })
                    if kind == "tangent" =>
                {
                    let center = self.xy(center);
                    let away = distance(center, curve.point_at(curve.parameter(center))); // 線（の延長）まで
                    (away - radius).abs() < 1e-4 * radius.max(1.0)
                }
                Some(Entity::Line { .. }) if kind != "tangent" && self.curve(other).length() > 1e-12 => {
                    let w = self.curve(other).tangent_at(0.0);
                    let off = match kind.as_str() {
                        "perpendicular" => u[0] * w[0] + u[1] * w[1],
                        _ => u[0] * w[1] - u[1] * w[0],
                    };
                    off.abs() < 1e-4
                }
                _ => false,
            };
            if holds {
                self.constrain(kind, &[line, other], None)?;
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- 種類ごとの描き方

fn point(sk: &mut Sketch, points: &[PointRef], _: &DrawOptions) -> Result<Vec<String>> {
    Ok(match &points[0] {
        PointRef::Id(_) => vec![],
        PointRef::At(at) => vec![sk.point(*at)],
    })
}

fn line(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    if distance(sk.at(&points[0]), sk.at(&points[1])) < EPS {
        fail!("長さ 0 の線は作れません");
    }
    let line = sk.line(&points[0], &points[1], options.construction);
    if !sk.level(&line)? {
        sk.infer_relations(&line, &options.relations)?;
    }
    Ok(vec![line])
}

/// 折れ線（点を共有する線の列）。閉じるなら、最後の点から最初の点へも引く（D67）。
fn polyline(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let mut corners: Vec<String> = points.iter().map(|p| sk.as_point(p)).collect();
    if options.closed && corners.len() >= 3 {
        corners.push(corners[0].clone());
    }
    let mut lines = Vec::new();
    for pair in corners.windows(2) {
        if distance(sk.xy(&pair[0]), sk.xy(&pair[1])) >= EPS {
            let line = sk.line(&pair[0], &pair[1], options.construction);
            sk.level(&line)?;
            lines.push(line);
        }
    }
    Ok(lines)
}

/// 点を順に通る曲線。最後に最初の点を選べば閉じる。続けて同じ所にある点は 1 つにまとめる。
fn spline(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let mut through: Vec<PointRef> = Vec::with_capacity(points.len());
    for p in points {
        if through
            .last()
            .is_none_or(|last| distance(sk.at(last), sk.at(p)) >= EPS)
        {
            through.push(p.clone());
        }
    }
    let mut closed = options.closed;
    if through.len() > 2 && distance(sk.at(&through[0]), sk.at(&through[through.len() - 1])) < EPS {
        through.pop();
        closed = true;
    }
    if through.len() < if closed { 3 } else { 2 } {
        fail!(
            "スプラインには、離れた点が {} つ以上いります",
            if closed { 3 } else { 2 }
        );
    }
    Ok(vec![sk.spline(&through, closed, options.construction)])
}

fn ellipse(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let [c, a, b] = [0, 1, 2].map(|i| sk.at(&points[i]));
    let major = [a[0] - c[0], a[1] - c[1]];
    let length = major[0].hypot(major[1]);
    if length < EPS {
        fail!("大きさ 0 の楕円は作れません");
    }
    // 3 点目は、長軸からの離れだけを使う
    let across = [-major[1] / length, major[0] / length];
    let minor = (b[0] - c[0]) * across[0] + (b[1] - c[1]) * across[1];
    if minor.abs() < EPS {
        fail!("楕円の短いほうの軸の長さが 0 です");
    }
    let end = [c[0] + minor * across[0], c[1] + minor * across[1]];
    Ok(vec![sk.ellipse(
        &points[0],
        &points[1],
        end,
        options.construction,
    )])
}

fn text(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    match &options.lettering {
        Some(lettering) => Ok(vec![sk.text(&points[0], lettering.clone(), options.construction)]),
        None => fail!("文字を入力してください"),
    }
}

fn corners_of(sk: &Sketch, points: &[PointRef]) -> Result<(P2, P2)> {
    let (a, b) = (sk.at(&points[0]), sk.at(&points[1]));
    if (b[0] - a[0]).abs() < EPS || (b[1] - a[1]).abs() < EPS {
        fail!("大きさ 0 の矩形は作れません");
    }
    Ok((a, b))
}

fn rect(sk: &mut Sketch, points: &[PointRef], _: &DrawOptions) -> Result<Vec<String>> {
    corners_of(sk, points)?;
    sk.rect(&points[0], &points[1])
}

fn center_rect(sk: &mut Sketch, points: &[PointRef], _: &DrawOptions) -> Result<Vec<String>> {
    corners_of(sk, points)?;
    sk.center_rect(&points[0], &points[1])
}

fn circle(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let radius = match options.radius {
        Some(r) => r,
        None => distance(sk.at(&points[0]), sk.at(&points[1])),
    };
    if radius <= 0.0 {
        fail!("半径は正の値にしてください");
    }
    Ok(vec![sk.circle(&points[0], radius, options.construction)])
}

/// o から見て、b が a の左（反時計回りの側。一直線も含む）にあるか。
fn turns_left(o: P2, a: P2, b: P2) -> bool {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]) >= 0.0
}

/// 中心・始点・終点。終点は円の上へ寄せる。近い方の向き（180° 以下）に回る。
fn arc(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let [center, start, end] = [0, 1, 2].map(|i| sk.at(&points[i]));
    let radius = distance(center, start);
    if radius <= 0.0 {
        fail!("半径は正の値にしてください");
    }
    let (sin, cos) = (end[1] - center[1]).atan2(end[0] - center[0]).sin_cos();
    let on_circle = [center[0] + radius * cos, center[1] + radius * sin];
    let last = match &points[2] {
        PointRef::At(_) => PointRef::At(on_circle),
        id => id.clone(),
    };
    let (from, to) = match turns_left(center, start, on_circle) {
        true => (&points[1], &last),
        false => (&last, &points[1]),
    };
    Ok(vec![sk.arc(&points[0], from, to, options.construction)])
}

/// 始点・終点・通る点。
fn arc_through(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let [start, end, middle] = [0, 1, 2].map(|i| sk.at(&points[i]));
    let Some(center) = circle_center(start, end, middle) else {
        fail!("3 点が一直線上にあるので円弧になりません");
    };
    let (from, to) = match turns_left(start, end, middle) {
        true => (&points[1], &points[0]),
        false => (&points[0], &points[1]),
    };
    Ok(vec![sk.arc(center, from, to, options.construction)])
}

/// 既存の線・円弧の端点から、そこで正接して終点に至る円弧（一般的な 3D CAD の正接円弧）。
fn tangent_arc(sk: &mut Sketch, points: &[PointRef], _: &DrawOptions) -> Result<Vec<String>> {
    let (start, end) = (&points[0], &points[1]);
    let usable = |e: &Entity| !e.is_line() || !e.construction();
    let found = match start {
        PointRef::Id(id) => sk.entities.iter().find(|(_, e)| e.has_end(id) && usable(e)),
        PointRef::At(_) => None,
    };
    let Some((host, e)) = found.map(|(host, e)| (host.clone(), e)) else {
        fail!("正接円弧は、線か円弧の端点から描き始めます");
    };
    let leaves_end = e
        .ends()
        .is_some_and(|[_, last]| *start == PointRef::Id(last.into()));
    // 始点の側から描くときは、線・円弧を逆にたどった先へ伸びる
    let curve = if leaves_end {
        sk.curve(&host)
    } else {
        sk.curve(&host).reversed()
    };
    let t = curve.tangent_at(1.0);
    let (p, q) = (sk.at(start), sk.at(end));
    let side = (q[1] - p[1]) * t[0] - (q[0] - p[0]) * t[1]; // 終点が進行方向の左にどれだけ離れているか
    let chord2 = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
    if chord2 < 1e-18 || side.abs() < 1e-9 * chord2.sqrt() {
        fail!("終点が接線の上にあるので円弧になりません");
    }
    let k = chord2 / (2.0 * side); // 進行方向の左を正とした半径
    let (from, to) = if side > 0.0 { (start, end) } else { (end, start) };
    let arc = sk.arc([p[0] - t[1] * k, p[1] + t[0] * k], from, to, false);
    sk.constrain("tangent", &[&host, &arc], None)?;
    Ok(vec![arc])
}

fn slot(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    let axis = Curve::line(sk.at(&points[0]), sk.at(&points[1]));
    if axis.length() < EPS {
        fail!("長さ 0 のスロットは作れません");
    }
    let radius = match options.radius {
        Some(r) => r,
        None => {
            let edge = sk.at(&points[2]);
            distance(edge, axis.point_at(axis.parameter(edge)))
        }
    };
    let created = sk.slot(&points[0], &points[1], radius)?;
    let axis = created.last().ok_or_else(|| Error::new("スロットを作れません"))?;
    sk.level(axis)?;
    Ok(created)
}

fn polygon(sk: &mut Sketch, points: &[PointRef], options: &DrawOptions) -> Result<Vec<String>> {
    sk.polygon(&points[0], &points[1], options.sides)
}
