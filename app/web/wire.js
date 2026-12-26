// 3D スケッチ（D170）の画面。空間に点と線を描く。点と線・決まり・寸法は本体の側（wire.*）にあり、ここは指した所を決めて描くだけ。
//
// 本体の画面とは、右のパネルの続き（ui.panels.wire）、編集中の道具（ui.tool: キー・右クリック・重ね描き）、viewer.interceptor でつながる。
import { $, act, app, el, fill, rpc, showMenu, toast, ui, viewer } from "./core.js";
import { drawLabel, editValue, typeValues } from "./dim_label.js";
import { dimAt, editDimsAt, hideDims, hoverDims, showDims } from "./feature_dims.js";

const COLOR = { under: "#1f5fd6", full: "#15181d", sel: "#ff8a00", hover: "#18a058", preview: "#6b7380" };
const AXES = [["x", "#d23c3c"], ["y", "#2f9a44"], ["z", "#2b62d9"]];
/** 描く平面: 名前と、動かない向き。 */
const PLANES = [["XY", 2], ["YZ", 0], ["XZ", 1]];
const TOOLS = [["select", "選択", "点や線を選びます。点はドラッグで動かせます"], ["line", "線 (L)", "続けてクリックして線をつなぎます。数字を打つと長さが決まります"],
  ["box", "箱", "角をクリックして、幅・高さ・奥行を打ちます"], ["dim", "寸法 (D)", "線を 1 本か、点を 2 つクリックします"]];
const NEAR = 10, ON_LINE = 7;            // 点・線に吸い付く距離（px）

let edit = null;       // 編集中: { doc, id, tool, plane, from, aim, sel, hover, drag, first, rolled }
let data = null;       // 編集中の 3D スケッチ（wire.state）
let queue = Promise.resolve();           // クリックは 1 つずつ順に（前の線ができてから、次の点を決める）

// ---------------------------------------------------------------- 計算
const add = (a, b, k = 1) => [0, 1, 2].map((i) => a[i] + k * b[i]);
const sub = (a, b) => add(a, b, -1);
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const size = (a) => Math.hypot(...a);
const unit = (k) => [0, 1, 2].map((i) => (i === k ? 1 : 0));
const gap = (p, q) => (p && q ? Math.hypot(p[0] - q[0], p[1] - q[1]) : Infinity);
/** 直線 p + t·u の上で、直線 q + s·v にいちばん近い所の t。平行なら null。 */
function nearest(p, u, q, v) {
  const a = dot(u, u), b = dot(u, v), c = dot(v, v), w = sub(p, q), det = a * c - b * b;
  return det < 1e-9 * a * c ? null : (b * dot(v, w) - c * dot(u, w)) / det;
}
/** 画面の点と線分の距離。 */
function gapToSegment(pos, a, b) {
  if (!a || !b) return Infinity;
  const d = [b[0] - a[0], b[1] - a[1]], l = d[0] ** 2 + d[1] ** 2;
  const t = l ? Math.max(0, Math.min(1, ((pos[0] - a[0]) * d[0] + (pos[1] - a[1]) * d[1]) / l)) : 0;
  return gap(pos, [a[0] + t * d[0], a[1] + t * d[1]]);
}
/** a から b が軸の向きに並ぶなら、その軸。 */
const axisOf = (a, b) => { const off = AXES.filter((_, i) => Math.abs(b[i] - a[i]) > 1e-7); return off.length === 1 ? off[0][0] : null; };
const round = (v, step) => +(Math.round(v / step) * step).toFixed(9);
/** 画面の細かさに合った、きりのよい刻み（mm）。 */
const step = () => [0.1, 0.5, 1, 5, 10, 50, 100, 500].find((s) => s >= 6 * viewer.pixelSize()) || 1000;

const pointOf = (id) => data?.points.find((p) => p.id === id);
const ends = (l) => l.ends.map((p) => pointOf(p).at);
const lineOf = (id) => data?.lines.find((l) => l.id === id);

/** カーソルの下: { at, point?, on?, axis?, mark }。base（座標）からの線なら、X・Y・Z の向きと、ほかの点の並びにそろえる。
 *  吸い付く順は、点 → 原点 → 線の上 → 軸の向き → 今の平面の上。skip = 相手にしない点。 */
function aimAt(pos, base = null, skip = null) {
  const ray = viewer.ray(...pos), near = (p, r) => gap(pos, viewer.project(p)) < r;
  const seen = (a) => ({ ...a, axis: base && axisOf(base, a.at) });
  const points = data.points.filter((p) => p.id !== skip);
  const best = points.map((p) => [gap(pos, viewer.project(p.at)), p]).sort((a, b) => a[0] - b[0])[0];
  if (!skip && best && best[0] < NEAR) return seen({ at: best[1].at, point: best[1].id, mark: "point" });
  if (near([0, 0, 0], NEAR)) return seen({ at: [0, 0, 0], mark: "point" });
  if (!skip) for (const l of data.lines) {
    const [a, b] = ends(l), run = sub(b, a);
    if (gapToSegment(pos, viewer.project(a), viewer.project(b)) > ON_LINE) continue;
    const on = (t, mark) => seen({ at: add(a, run, t), on: l.id, mark });
    if (base) for (let k = 0; k < 3; k++) {                    // 軸の向きと、この線が交わる所
      const t = nearest(a, run, base, unit(k));
      if (t > 1e-9 && t < 1 - 1e-9 && axisOf(base, add(a, run, t)) && near(add(a, run, t), 1.5 * NEAR)) return on(t, "line");
    }
    if (near(add(a, run, 0.5), NEAR)) return on(0.5, "mid");
    const t = nearest(a, run, ray.o, ray.d), length = size(run);
    if (t > 0 && t < 1) return on(Math.min(Math.max(round(t * length, step()), step() / 10), length - step() / 10) / length, "line");
  }
  if (base) {
    const tries = [0, 1, 2].map((k) => {
      let t = nearest(base, unit(k), ray.o, ray.d);
      if (t === null) return null;
      const p = (v) => add(base, unit(k), v), off = gap(pos, viewer.project(p(t)));
      const lined = points.filter((q) => Math.abs(q.at[k] - base[k]) > 1e-7 && gap(viewer.project(p(q.at[k] - base[k])), viewer.project(p(t))) < NEAR)[0];
      t = lined ? lined.at[k] - base[k] : round(t, step());
      return t && { off, aim: { at: p(t), axis: AXES[k][0], guide: lined?.at } };
    }).filter((x) => x && x.off < 14).sort((a, b) => a.off - b.off);
    if (tries.length) return tries[0].aim;
  }
  const k = PLANES[edit.plane][1], o = base || [0, 0, 0];
  if (Math.abs(ray.d[k]) < 0.05) return null;                   // 平面を真横から見ている
  const at = add(ray.o, ray.d, (o[k] - ray.o[k]) / ray.d[k]).map((v, i) => (i === k ? o[k] : round(v, step())));
  return seen({ at, plane: true });
}

/** カーソルの下の点か線の ID。 */
function under(pos) {
  const point = data.points.find((p) => gap(pos, viewer.project(p.at)) < NEAR);
  return point?.id || data.lines.find((l) => gapToSegment(pos, ...ends(l).map((p) => viewer.project(p))) < ON_LINE)?.id || null;
}

// ---------------------------------------------------------------- 編集の始めと終わり
const run = (method, params) => act(method, { id: edit.id, ...params });

async function load() {
  const id = edit?.id;
  if (!id) return;
  try { const got = await rpc("wire.state", { id }); if (edit?.id !== id) return; data = got; } catch (e) { toast(e.message, true); return; }
  if (edit.from?.point && !pointOf(edit.from.point)) edit.from = null;           // 元に戻して、描き始めの点が消えた
  for (const x of [...edit.sel]) if (!pointOf(x) && !lineOf(x) && !data.dims.some((d) => d.id === x)) edit.sel.delete(x);
  viewer.interceptor = tool;
  renderPanel(); viewer.redraw();
}

/** 3D スケッチの編集を始める。あとのフィーチャーは、終えるまで表示しない。 */
ui.editWire = async (id, first = "select") => {
  await finish();
  if (app.command) app.command = null;
  edit = { doc: app.doc, id, tool: first, plane: 0, from: null, aim: null, sel: new Set(), hover: null, drag: null, first: null, rolled: false };
  ui.tool = tool; data = null;
  const next = app.state.tree[app.state.tree.findIndex((t) => t.id === id) + 1];
  app.selected = id;
  if (next) { edit.rolled = true; await act("view.rollback", { id: next.id }); } else await ui.selectFeature(id, true);
  await load();
  if (edit && data?.dims.length) await showDims(id);
  if (data?.lines.length) viewer.fit(); else viewer.animateTo({ dist: 2500, target: [300, 300, 200], yaw: 35, pitch: 25 });
};

/** 編集を終える。 */
async function finish(go = false) {
  if (!edit) return;
  const { id, rolled, doc } = edit, empty = data && !data.lines.length;
  edit = null; ui.tool = null;
  if (viewer.interceptor === tool) viewer.interceptor = null;
  document.querySelector(".dim-editor")?.remove();
  hideDims();
  if (app.doc !== doc) return;
  if (rolled) await act("view.rollback", { id: null });
  updateButton();
  if (go && empty) { await act("feature.delete", { id }); return; }             // 何も描かなかった
  if (app.selected === id) await ui.selectFeature(id, true);
}
ui.finishWire = () => finish(true);

function setTool(name) {
  Object.assign(edit, { tool: name, from: null, first: null, aim: null }); edit.sel.clear();
  renderPanel(); viewer.redraw();
}

// ---------------------------------------------------------------- 描く・選ぶ
/** 点の指し方を、API の形にする。 */
const spot = (a) => (a.point ? { point: a.point } : { at: a.at, ...(a.on ? { on: a.on } : {}) });

async function drawTo(a, length) {
  const { from } = edit, st = await run("wire.draw", { from: spot(from), to: spot(a), axis: a.axis, length });
  if (!st || !edit) return;
  await load();
  const end = st.created[2];
  edit.from = a.point ? null : { point: end, at: pointOf(end).at };              // 今ある点につないだら、そこで終わり
  edit.aim = null;
  if (length && data.dims.length === 1) await showDims(edit.id);
  const c = viewer.canvas, q = viewer.project(pointOf(end).at);
  if (!q || q[0] < 40 || q[1] < 60 || q[0] > c.clientWidth - 40 || q[1] > c.clientHeight - 40) viewer.fit();
}

async function click(pos) {
  await new Promise((r) => setTimeout(r));                       // クリックの処理が終わってから（値の入力欄が、フォーカスを失って消えないように）
  if (!edit || !data) return;
  if (edit.tool === "line") {
    const a = aimAt(pos, edit.from?.at);
    if (!a) { toast("今の平面は、この向きからは描けません（Tab で平面を替えます）", true); return; }
    if (!edit.from) { edit.from = a; viewer.redraw(); return; }
    if ((a.point && a.point === edit.from.point) || !size(sub(a.at, edit.from.at))) { edit.from = null; viewer.redraw(); return; }
    await drawTo(a);
  } else if (edit.tool === "box") {
    const a = aimAt(pos);
    if (a) typeValues($("#overlay"), pos, "幅, 高さ, 奥行", "", 3, async (v) => {
      if (!(await run("wire.box", { at: a.at, size: v }))) return;
      setTool("select"); await load(); await showDims(edit.id); viewer.fit();
    }, toast);
  } else {
    const id = under(pos), line = lineOf(id);
    if (!id) { toast("線を 1 本か、点を 2 つクリックしてください", true); return; }
    if (!line && !edit.first) { edit.first = id; viewer.redraw(); return; }
    const between = line ? line.ends : [edit.first, id], [a, b] = between.map((p) => pointOf(p).at);
    edit.first = null;
    if (between[0] === between[1]) { viewer.redraw(); return; }
    const st = await run("wire.measure", { between, axis: axisOf(a, b) });
    if (!st) return;
    await load(); await showDims(edit.id);
    const key = st.created[0], id0 = edit.id, dim = data.dims.find((d) => d.id === key);
    editValue($("#overlay"), viewer.project(add(a, sub(b, a), 0.5)), dim, (params) => act("feature.edit", { id: id0, key, ...params }), toast);
  }
}

function removeSelected() {
  const ids = [...edit.sel];
  if (ids.length) { edit.sel.clear(); run("wire.delete", { ids }); }
}

/** 編集中の道具（viewer.interceptor と ui.tool）。 */
const tool = {
  get id() { return edit?.id; },
  down(e, pos) {
    if (!data) return true;
    if (edit.tool !== "select") { queue = queue.then(() => click(pos)).catch((x) => toast(x.message, true)); return true; }
    const id = dimAt(pos) || under(pos);
    if (!e.ctrlKey) edit.sel.clear();
    if (id) { edit.sel.has(id) ? edit.sel.delete(id) : edit.sel.add(id); if (pointOf(id)) edit.drag = { id, pos, at: pointOf(id).at }; }
    renderPanel(); viewer.redraw();
    return !!id;
  },
  move(e, pos) {
    if (!data) return;
    const d = edit.drag;
    if (d) {
      if (!d.to && gap(pos, d.pos) < 4) return;
      const a = aimAt(pos, d.at, d.id);
      if (!a) return;
      d.to = a.at;
      if (d.busy) return;
      d.busy = true;
      rpc("wire.try_drag", { id: edit.id, point: d.id, to: d.to }).then((got) => { if (edit?.drag === d) { data = got; viewer.redraw(); } })
        .catch(() => {}).finally(() => { d.busy = false; });
      return;
    }
    const inDim = hoverDims(pos);
    edit.hover = inDim || edit.tool === "box" || edit.tool === "line" ? null : under(pos);
    edit.aim = edit.tool === "line" || edit.tool === "box" ? aimAt(pos, edit.from?.at) : null;
    edit.pos = pos;
    viewer.redraw();
  },
  up() {
    const d = edit.drag; edit.drag = null;
    if (d?.to) run("wire.drag", { point: d.id, to: d.to });
  },
  dblclick(e, pos) { if (edit.tool === "select") editDimsAt(pos); },
  /** キー。処理したら true。 */
  key(e) {
    const key = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
    if (mod && key === "enter") { finish(true); return true; }
    if (mod) return false;
    if (key === "escape") {
      if (edit.from || edit.first) { edit.from = edit.first = null; viewer.redraw(); }
      else if (edit.tool !== "select") setTool("select");
      else { edit.sel.clear(); renderPanel(); viewer.redraw(); }
      return true;
    }
    if (key === "enter") { if (edit.from) { edit.from = null; viewer.redraw(); } return true; }
    if (key === "tab") { edit.plane = (edit.plane + 1) % 3; if (edit.pos) edit.aim = aimAt(edit.pos, edit.from?.at); renderPanel(); viewer.redraw(); return true; }
    if (key === "l") { setTool("line"); return true; }
    if (key === "d") { setTool("dim"); return true; }
    if (key === "delete" || key === "backspace") { removeSelected(); return true; }
    if (/^[0-9.]$/.test(key) && edit.tool === "line" && edit.from && edit.aim) {
      const { from, aim } = edit, away = sub(aim.at, from.at), l = size(away);
      if (l) typeValues($("#overlay"), viewer.project(aim.at), "長さ", key, 1, ([v]) => {
        const at = add(from.at, away, v / l).map((x, i) => (Math.abs(away[i]) < 1e-9 ? from.at[i] : x));
        return drawTo({ at, axis: aim.axis }, v);
      }, toast);
      return true;
    }
    return false;
  },
  menu(x, y, more) {
    showMenu(x, y, [...TOOLS.map(([name, label]) => ({ label, onclick: () => setTool(name) })), "-",
      { label: "削除", key: "Del", disabled: !edit.sel.size, onclick: removeSelected },
      { label: "3D スケッチ終了", key: "Ctrl+Enter", onclick: () => finish(true) }, "-", ...more]);
  },
  draw,
};

// ---------------------------------------------------------------- 重ね描き
function draw() {
  if (app.doc !== edit.doc || app.selected !== edit.id || app.command || app.state?.sketch) { setTimeout(finish, 0); return; }   // ほかのことを始めた
  if (!data) return;
  viewer.interceptor = tool;
  const ctx = $("#overlay").getContext("2d"), P = (p) => viewer.project(p);
  const stroke = (a, b, color, width = 2, dash = []) => {
    const [p, q] = [P(a), P(b)];
    if (!p || !q) return;
    ctx.strokeStyle = color; ctx.lineWidth = width; ctx.setLineDash(dash);
    ctx.beginPath(); ctx.moveTo(...p); ctx.lineTo(...q); ctx.stroke(); ctx.setLineDash([]);
  };
  const px = viewer.pixelSize();
  AXES.forEach(([, color], k) => stroke([0, 0, 0], add([0, 0, 0], unit(k), 45 * px), color, 1));
  const hot = (id, state) => (edit.sel.has(id) || edit.first === id ? COLOR.sel : edit.hover === id ? COLOR.hover : state);
  const loose = (id) => (pointOf(id).loose ? COLOR.under : COLOR.full);
  for (const l of data.lines) stroke(...ends(l), hot(l.id, l.ends.some((p) => pointOf(p).loose) ? COLOR.under : COLOR.full), edit.sel.has(l.id) ? 3 : 2);
  for (const p of data.points) {
    const q = P(p.at); if (!q) continue;
    ctx.fillStyle = hot(p.id, loose(p.id)); ctx.fillRect(q[0] - 3, q[1] - 3, 6, 6);
    if (p.fixed) { ctx.strokeStyle = ctx.fillStyle; ctx.lineWidth = 1; ctx.strokeRect(q[0] - 6, q[1] - 6, 12, 12); }
  }
  const { aim, from } = edit;
  if (from) { const q = P(from.at); if (q) { ctx.fillStyle = COLOR.sel; ctx.fillRect(q[0] - 3, q[1] - 3, 6, 6); } }
  if (!aim) return;
  const q = P(aim.at); if (!q) return;
  if (aim.guide) stroke(aim.guide, aim.at, "#8794a6", 1, [3, 3]);
  if (from) {
    const color = AXES.find(([k]) => k === aim.axis)?.[1] || COLOR.preview, length = size(sub(aim.at, from.at));
    stroke(from.at, aim.at, color, 1.8, aim.axis ? [] : [5, 4]);
    drawLabel(ctx, `${aim.axis ? `${aim.axis.toUpperCase()} ` : ""}${+length.toFixed(2)}`, q[0] + 46, q[1] - 18, { color });
  }
  if (aim.mark) { ctx.strokeStyle = COLOR.hover; ctx.lineWidth = 2; ctx.beginPath(); ctx.arc(q[0], q[1], aim.mark === "line" ? 5 : 7, 0, 7); ctx.stroke(); }
  if (aim.plane) { ctx.fillStyle = COLOR.preview; ctx.font = "11px sans-serif"; ctx.textAlign = "left"; ctx.fillText(`${PLANES[edit.plane][0]} 平面`, q[0] + 12, q[1] + 16); }
}

// ---------------------------------------------------------------- 右のパネル
const param = (label, ...rest) => el("div", { class: "param" }, el("label", {}, label), ...rest);
const choice = (attrs, choices, value, go) => el("select", { ...attrs, onchange: (e) => go(e.target.value) },
  choices.map(([v, label]) => el("option", { value: v, selected: v === value }, label)));

ui.panels.wire = (id, box) => {
  box.prepend(el("div", { id: "wire-panel" }));
  if (edit?.id === id) { load(); renderPanel(); return; }
  const used = app.state.sketches.find((s) => s.id === id)?.used;
  fill($("#wire-panel"), el("div", { class: "btns" },
    el("button", { class: "primary", id: "btn-wire-edit", onclick: () => ui.editWire(id) }, "✎ 3D スケッチを編集"),
    used ? null : el("button", { id: "btn-wire-frame", title: "線に断面を当てはめる", onclick: () => $("#btn-frame").click() }, "フレームを作る")));
};

function renderPanel() {
  updateButton();
  const box = $("#wire-panel");
  if (!box || !edit || !data) return;
  const line = edit.sel.size === 1 && lineOf([...edit.sel][0]);
  const loose = data.points.filter((p) => p.loose).length;
  fill(box,
    el("div", { class: "confirm" }, el("button", { class: "ok", id: "btn-wire-end", title: "Ctrl+Enter", onclick: () => finish(true) }, "✓ 3D スケッチ終了")),
    el("div", { class: "btns", id: "wire-tools" }, TOOLS.map(([name, label]) => el("button", { "data-wire": name, class: edit.tool === name ? "on" : null, onclick: () => setTool(name) }, label))),
    el("div", { class: "picking" }, TOOLS.find(([name]) => name === edit.tool)[2]),
    param("描く平面（Tab）", choice({ id: "wire-plane" }, PLANES.map(([name], i) => [String(i), name]), String(edit.plane), (v) => { edit.plane = Number(v); viewer.redraw(); })),
    line ? el("div", { id: "wire-line", class: "card" }, el("h3", {}, `選んだ線: ${line.id}（${+line.length.toFixed(3)} mm）`),
      param("向き", choice({ id: "wire-axis" }, [["", "決めない"], ["x", "X に沿う"], ["y", "Y（上下）に沿う"], ["z", "Z に沿う"]], line.axis || "", (v) => run("wire.align", { line: line.id, axis: v || null }))),
      el("button", { onclick: removeSelected }, "この線を消す")) : null,
    el("div", { id: "wire-dof" }, !data.lines.length ? "線がありません" : data.dof ? `未定義（動く点 ${loose} 個）` : "完全定義"));
}

function updateButton() {
  $("#btn-wire .lbl").innerHTML = edit ? "3D スケッチ<br>終了" : "3D<br>スケッチ";
}

/** 新しい 3D スケッチを描き始める。 */
ui.newWire = async () => {
  const id = (await act("feature.add", { type: "wire" }))?.created?.[0];
  if (id) await ui.editWire(id, "line");
};
$("#btn-wire").onclick = () => (edit ? finish(true) : ui.newWire());
