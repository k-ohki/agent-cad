// フィーチャーの寸法を 3D に出して、ダブルクリックで直す（D88）。
// 何を出すかはサーバの feature.dims（自分の寸法 dims と、使っているスケッチ sketches）。ここは描くのと、値の入力だけ。
import { $, act, app, featureOfFace, rpc, sketch, toast, viewer } from "./core.js";
import { dimensionShape, dimensionText } from "./sketch_dims.js";
import { drawDimensionLines, drawLabel, editValue, labelWidth } from "./dim_label.js";
import { add2, dot2, len2, mul2, perp2, sub2, unit2 } from "./vec2.js";

const COLOR = { own: "#1e4fd0", sketch: "#4a5b70", hover: "#18a058" };
const OUT_PX = 30, NOTE_PX = 20;
const PREFIX = { radius: "R", diameter: "⌀", cbore_diameter: "ザグリ ⌀", csink_diameter: "皿 ⌀" };

let shown = null;      // 出している寸法: feature.dims の戻り値
let hits = [];         // 描いた文字: { owner, dim, box, center }
let hover = null;      // カーソルの下の寸法（"持ち主:キー"）
/** モデルの中心。寸法は、ここから見て外側に出す。 */
const center = () => viewer.span()?.center || [0, 0, 0];
const idOf = (h) => `${h.owner}:${h.dim.key}`;

/** 描いた寸法の文字（画面の確認用）。 */
export const dimLabels = () => hits;
export const dimsShown = () => shown?.id ?? null;

export function hideDims() {
  if (!shown) return;
  shown = null; hits = []; hover = null;
  viewer.redraw();
}

/** フィーチャー id の寸法を出す。出すものが無ければ false。 */
export async function showDims(id) {
  let r;
  try { r = await rpc("feature.dims", { id }); } catch (e) { toast(e.message, true); return false; }
  if (sketch.active || app.state?.kind !== "part") return false;
  if (!r.dims.length && !r.sketches.some((s) => s.constraints.length)) {
    hideDims(); toast(`${r.name} に、直せる寸法はありません`); return false;
  }
  shown = r;
  viewer.redraw();
  return true;
}

/** 形が変わったあと（render から）: 出している寸法を取り直す。フィーチャーが見えなくなっていれば消す。 */
export async function refreshDims() {
  if (!shown) return;
  const t = app.state?.kind === "part" && !app.state.sketch && app.state.tree.find((x) => x.id === shown.id);
  if (!t || ["rolled_back", "suppressed"].includes(t.state)) { hideDims(); return; }
  const id = shown.id;
  try { const r = await rpc("feature.dims", { id }); if (shown?.id === id) { shown = r; viewer.redraw(); } } catch { hideDims(); }
}

// ---------------------------------------------------------------- 描く
export function drawDims() {
  hits = [];
  if (!shown || sketch.active || app.state?.kind !== "part") return;
  const ctx = $("#overlay").getContext("2d");
  for (const s of shown.sketches) drawSketchDims(ctx, s);
  drawOwnDims(ctx);
}

/** 文字を at に描く。先に描いた文字と重なるときは、上下の空いている所へずらす。 */
function label(ctx, owner, dim, text, [x, y0], color) {
  const w = labelWidth(ctx, text);
  const free = (y) => !hits.some(({ box: b }) => Math.abs(b[0] + b[2] / 2 - x) < (b[2] + w) / 2 && Math.abs(b[1] + b[3] / 2 - y) < NOTE_PX - 1);
  let y = y0;
  for (let k = 1; !free(y) && k < 20; k++) y = y0 + (k % 2 ? -1 : 1) * Math.ceil(k / 2) * NOTE_PX;
  const h = { owner, dim, center: [x, y] }, hot = hover === idOf(h);
  h.box = drawLabel(ctx, text, x, y, { color: hot ? COLOR.hover : color, fill: hot ? "#e8f6ee" : undefined });
  hits.push(h);
}

/** スケッチの寸法: スケッチの編集中と同じ形・同じ位置。 */
function drawSketchDims(ctx, s) {
  const { origin, x, y } = s.plane, E = Object.fromEntries(s.entities.map((e) => [e.id, e]));
  const project = (p) => viewer.project([0, 1, 2].map((i) => origin[i] + p[0] * x[i] + p[1] * y[i]));
  for (const c of s.constraints) {
    const g = dimensionShape(E, c.type, c.refs, c.label, viewer.pixelSize()), at = g && project(g.T);
    if (!at) continue;
    drawDimensionLines(ctx, g, project, COLOR.sketch);
    label(ctx, s.id, { ...c, key: c.id }, dimensionText(c.type, c.value, c.expr), at, COLOR.sketch);
  }
}

/** フィーチャー自身の寸法: 測る 2 点（a・b）があれば寸法線、無ければフィーチャーのそばに文字だけ。 */
function drawOwnDims(ctx) {
  const same = (p) => p, middle = viewer.project(center()) || [0, 0], notes = [];
  let k = 0;
  for (const d of shown.dims) {
    const a = d.a && viewer.project(d.a), b = d.b && viewer.project(d.b);
    if (!a || !b || len2(sub2(b, a)) < 6) { notes.push(d); continue; }           // 視線の向きの寸法は線にできない
    const u = unit2(sub2(b, a)), mid = mul2(add2(a, b), 0.5);
    let n = perp2(u); if (dot2(n, sub2(mid, middle)) < 0) n = mul2(n, -1);        // モデルの外側へ
    const off = mul2(n, OUT_PX * ++k), p = add2(a, off), q = add2(b, off), over = mul2(n, 4);
    drawDimensionLines(ctx, { segs: [[a, add2(p, over)], [b, add2(q, over)], [p, q]], arrows: [[p, mul2(u, -1)], [q, u]] }, same, COLOR.own);
    label(ctx, d.owner || shown.id, d, text(d), mul2(add2(p, q), 0.5), COLOR.own);
  }
  if (!notes.length) return;
  const at = viewer.project(noteAnchor()); if (!at) return;
  const side = at[0] < middle[0] ? -1 : 1, x = at[0] + side * 110, y = at[1] - 40;
  drawDimensionLines(ctx, { segs: [[at, [x, y]]], arrows: [[at, unit2(sub2(at, [x, y]))]] }, same, COLOR.own);
  notes.forEach((d, i) => label(ctx, d.owner || shown.id, d, text(d), [x, y - NOTE_PX * (notes.length - 1 - i)], COLOR.own));
}

function text(d) {
  const v = Math.round(d.value * 1000) / 1000, fx = d.expr ? " ƒ" : "";
  if (d.key in PREFIX) return `${PREFIX[d.key]}${v}${fx}`;
  return `${d.a ? "" : `${d.label} `}${v}${d.unit === "mm" ? "" : d.unit}${fx}`;
}

/** 文字だけの寸法の引き出し先: このフィーチャーが作った面の上の点（形が変わらない限り同じ点）。 */
function noteAnchor() {
  const m = app.mesh; if (!m) return center();
  if (shown.anchorOf === m) return shown.anchor;
  const face = m.faceNames.findIndex((n) => featureOfFace(n) === shown.id), P = m.positions, I = m.indices;
  const t = face < 0 ? -1 : m.faceOfTriangle.indexOf(face);
  shown.anchor = t < 0 ? viewer.center : [0, 1, 2].map((k) => (P[3 * I[3 * t] + k] + P[3 * I[3 * t + 1] + k] + P[3 * I[3 * t + 2] + k]) / 3);
  shown.anchorOf = m;
  return shown.anchor;
}

// ---------------------------------------------------------------- 操作
function hitAt(pos) {
  return pos && [...hits].reverse().find(({ box: [x, y, w, h] }) => pos[0] >= x && pos[0] <= x + w && pos[1] >= y && pos[1] <= y + h);
}

/** カーソルの下に寸法があるか（あれば光らせる）。 */
export function hoverDims(pos) {
  const h = hitAt(pos), id = h ? idOf(h) : null;
  if (id !== hover) { hover = id; viewer.redraw(); }
  if (h) $("#status-pick").textContent = `寸法: ${h.dim.label && typeof h.dim.label === "string" ? h.dim.label : h.dim.key}（ダブルクリックで変更）`;
  return !!h;
}
export const dimsAt = (pos) => !!hitAt(pos);
/** カーソルの下の寸法のキー。 */
export const dimAt = (pos) => hitAt(pos)?.dim.key;

/** ダブルクリックした寸法の値を直す。寸法の上でなければ false。 */
export function editDimsAt(pos) {
  const h = hitAt(pos); if (!h) return false;
  editValue($("#overlay"), h.center, h.dim, (params) => act("feature.edit", { id: h.owner, key: h.dim.key, ...params }), toast);
  return true;
}
