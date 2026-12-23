// スケッチのツールと拘束の一覧（名前・キー・説明・記号）、作図中の下描きの形。操作と描画は sketch.js。
import { ellipsePoints, splinePoints } from "./sketch_curves.js";
import { add2, circumcenter, cross2, len2, mul2, perp2, polar2, sub2, unit2 } from "./vec2.js";

const TAU = 2 * Math.PI;

export const GLYPH = { horizontal: "H", vertical: "V", parallel: "∥", perpendicular: "⊥", equal: "=", tangent: "T",
  concentric: "◎", midpoint: "M", point_on_line: "◦", point_on_circle: "◦", symmetric: "⇋", fix: "⚓",
  coincident: "●", on_edge: "⊡", collinear: "⋯", ext_point: "⊙", ext_line: "⊡" };
export const TOOLS = [
  ["select", "選択", ""], ["line", "線", "L"], ["cline", "中心線", ""], ["rect", "矩形", "R"], ["crect", "中心矩形", ""],
  ["circle", "円", "C"], ["arc", "円弧", "A"], ["arc3", "3 点円弧", ""], ["tarc", "正接円弧", ""], ["slot", "スロット", ""],
  ["polygon", "多角形", ""], ["spline", "スプライン", ""], ["ellipse", "楕円", ""], ["text", "文字", ""], ["point", "点", "P"], ["dim", "寸法", "D"], ["trim", "トリム", "T"], ["extend", "延長", ""],
  ["fillet", "フィレット", ""], ["chamfer", "面取り", ""], ["offset", "オフセット", "O"],
  ["hatch", "ハッチング", ""],
];
/** ツールごとの説明（ステータスバーに出す）。 */
export const TOOL_HINT = {
  line: "始点・終点をクリック（続けて描けます。長さは数字を打って Enter。Esc / ダブルクリックで終了）", cline: "中心線（作図線）: 始点・終点をクリック",
  rect: "対角の 2 点をクリック（大きさは「40, 25」のように打って Enter でも）", crect: "中心 → 角 をクリック", circle: "中心 → 円周上の点 をクリック（直径は数字を打って Enter でも）",
  arc: "中心 → 始点 → 終点 をクリック", arc3: "始点 → 終点 → 円弧が通る点 をクリック",
  tarc: "線か円弧の端点 → 終点 をクリック（端点で正接する円弧）", slot: "中心 1 → 中心 2 → 幅 をクリック",
  polygon: "中心 → 頂点 をクリック",
  spline: "通る点を順にクリック（Enter・Esc・ダブルクリックで終了。最初の点をクリックすると閉じます）",
  ellipse: "中心 → 長軸の端 → 短軸の長さ をクリック", text: "文字を置く位置（1 行目の左下）をクリックして、文字を入力",
  point: "点を置く位置をクリック", dim: "要素をクリック（2 つまで。ほかのスケッチ・モデルの点やエッジも可）→ 置く位置をクリック",
  trim: "消したい部分をクリック", extend: "伸ばしたい線の端の近くをクリック",
  fillet: "角の点（または線を 2 本）をクリック", chamfer: "角の点（または線を 2 本）をクリック",
  hatch: "線で囲まれた所の中をクリック",
  offset: "要素をクリックして選び、オフセットする側の何もない所をクリック",
};
/** ツールを選んだときに値を聞くもの: ツール → [質問, 設定の名前] */
export const TOOL_VALUE = { fillet: ["フィレットの半径（mm）", "filletR"], chamfer: ["面取りの距離（mm）", "chamferD"],
  offset: ["オフセットの距離（mm）", "offsetD"], polygon: ["辺の数", "polySides"] };
export const DRAW_NEED = { line: 2, cline: 2, rect: 2, crect: 2, circle: 2, arc: 3, arc3: 3, tarc: 2, slot: 3, polygon: 2,
  spline: Infinity, ellipse: 3, text: 1, point: 1 };
/** 作図中に数字を打って決められる値: ツール → [説明, 値 → 確定する点（始めの点 a、カーソル q、値）] */
export const TYPED = {
  line: ["長さ", (a, q, [l]) => add2(a, mul2(unit2(sub2(q, a)), l))],
  circle: ["直径", (a, q, [d]) => add2(a, mul2(unit2(sub2(q, a)), d / 2))],
  rect: ["横, 縦", (a, q, [w, h]) => [a[0] + Math.sign(q[0] - a[0] || 1) * w, a[1] + Math.sign(q[1] - a[1] || 1) * h]],
  crect: ["横, 縦", (a, q, [w, h]) => [a[0] + Math.sign(q[0] - a[0] || 1) * w / 2, a[1] + Math.sign(q[1] - a[1] || 1) * h / 2]],
};
TYPED.cline = TYPED.line;
/** 作図中の今の大きさ（カーソルのそばに出す文字）。 */
export function sizeText(tool, a, q) {
  const d = sub2(q, a), f = (v) => (Math.round(Math.abs(v) * 100) / 100).toString();
  if (tool === "line" || tool === "cline") return f(len2(d));
  if (tool === "circle") return `⌀${f(2 * len2(d))}`;
  const k = tool === "crect" ? 2 : 1;
  return tool === "rect" || tool === "crect" ? `${f(k * d[0])} × ${f(k * d[1])}` : "";
}
export const PICK_TOOLS = ["select", "dim", "trim", "extend", "fillet", "chamfer", "offset"];
export const CONSTRAINTS = [
  ["coincident", "一致"], ["horizontal", "水平"], ["vertical", "垂直"], ["parallel", "平行"],
  ["perpendicular", "直角"], ["tangent", "正接"], ["equal", "等しい"], ["concentric", "同心"],
  ["midpoint", "中点"], ["symmetric", "対称"], ["fix", "固定"],
];

/** 選んだ要素の種類（point / line / round）から、付けられる拘束（一般的な 3D CAD の「拘束の追加」に出るもの）。 */
export function applicableConstraints(kinds) {
  const k = kinds.map((t) => (t === "circle" || t === "arc" ? "round" : t === "origin" ? "point" : t));
  const n = (t) => k.filter((x) => x === t).length, all = (t) => k.every((x) => x === t);
  const out = new Set();
  if (!k.length || k.includes("constraint")) return out;
  out.add("fix");
  if (all("line")) { out.add("horizontal"); out.add("vertical"); }
  if (k.length === 2) {
    const key = [...k].sort().join("+");
    if (key === "point+point") ["coincident", "horizontal", "vertical"].forEach((t) => out.add(t));
    if (key === "line+point") ["coincident", "midpoint"].forEach((t) => out.add(t));
    if (key === "point+round") out.add("coincident");
    if (key === "line+line") ["parallel", "perpendicular", "equal"].forEach((t) => out.add(t));
    if (key === "line+round") out.add("tangent");
    if (key === "round+round") ["tangent", "equal", "concentric"].forEach((t) => out.add(t));
  }
  if (k.length === 3 && n("point") === 2 && n("line") === 1) out.add("symmetric");
  if (kinds.includes("origin")) out.delete("fix");
  return out;
}

// ------------------------------------------------------------ 作図中の下描き

const angleOf = (c, p) => Math.atan2(p[1] - c[1], p[0] - c[0]);
const arcPoints = (c, r, start, sweep, n = 32) =>
  Array.from({ length: n + 1 }, (_, i) => polar2(c, r, start + sweep * i / n));
const circlePoints = (c, r) => arcPoints(c, r, 0, TAU, 64);
const rectPoints = ([x0, y0], [x1, y1]) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const segment = ([a], q) => [a, q];

/** 端点 a・b と、間に通る点 q の円弧。 */
function arcThrough([a, b], q) {
  const c = circumcenter(a, b, q);
  if (!c) return [a, b];
  const start = angleOf(c, a), ccw = (p) => (angleOf(c, p) - start + 2 * TAU) % TAU;
  return arcPoints(c, len2(sub2(a, c)), start, ccw(q) <= ccw(b) ? ccw(b) : ccw(b) - TAU);
}

function slotPoints([a, b], q) {
  const d = sub2(b, a);
  if (len2(d) <= 1e-9) return [];
  const u = unit2(d), n = perp2(u), r = Math.abs(cross2(u, sub2(q, a))), t = Math.atan2(n[1], n[0]);
  return [...arcPoints(b, r, t - Math.PI, Math.PI), ...arcPoints(a, r, t, Math.PI), add2(b, mul2(n, -r))];
}

/** ツール → クリック済みの点の数 → 下描きの折れ線 (点の列, カーソル q, 多角形の辺の数) */
const PREVIEW = {
  line: { 1: segment }, cline: { 1: segment }, tarc: { 1: segment },
  arc3: { 1: segment, 2: arcThrough },
  slot: { 1: segment, 2: slotPoints },
  rect: { 1: ([a], q) => rectPoints(a, q) },
  crect: { 1: ([c], q) => rectPoints(sub2(mul2(c, 2), q), q) },
  circle: { 1: ([c], q) => circlePoints(c, len2(sub2(q, c))) },
  arc: { 1: ([c], q) => circlePoints(c, len2(sub2(q, c))), 2: ([c, a]) => circlePoints(c, len2(sub2(a, c))) },
  ellipse: { 1: segment, 2: ([c, a], q) => ellipsePoints(c, a, q) },
  polygon: { 1: ([c], q, sides) => arcPoints(c, len2(sub2(q, c)), angleOf(c, q), TAU, sides) },
};

export function previewPath(tool, points, q, sides) {
  if (tool === "spline") return points.length ? splinePoints([...points, q], false) : [];
  return PREVIEW[tool]?.[points.length]?.(points, q, sides) ?? [];
}
