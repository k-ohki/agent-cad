// フレーム（D170・D171）の画面。3D スケッチの線か、立体の辺に断面を当てはめ、接続部ごとに通す材と切り方を選ぶ。
// 計算は本体の側（frame.state で様子、frame.set で変更）で、ここは設定を集めるだけ。
//
// 本体の画面とは、右のパネルの続き（ui.panels.frame）と、3D への重ね描き・クリック（ui.overlay・ui.pick）だけでつながる。
import { $, act, app, el, fill, pickPath, rpc, toast, ui, viewer } from "./core.js";
import { drawLabel } from "./dim_label.js";
import { showDims } from "./feature_dims.js";
import { paramRow } from "./props.js";

const num = (v) => String(+v.toFixed(3));
const SOLID = "@body";                    // 線のスケッチの代わりに、立体の辺（frame.rs の SOLID）
const THROUGH = "#e0701a", BUTT = "#1e6fff";

let state = null;                        // 出しているフレームの様子（frame.state）
let marked = [];                         // 橙で囲む材・線の ID
let shown = null, node = null;           // パネルに設定を出している材・接続部の ID

/** 面の名前 → 材の ID。金具・フレームの外の面なら null。 */
export function memberOf(face, id) {
  const tag = face?.startsWith(`${id}/side/`) && face.slice(id.length + 6).split(/[{#|]/)[0];
  return tag && !tag.startsWith("brk.") ? tag.slice(0, tag.indexOf(".")) : null;
}
/** 3D で選んでいる材の ID。溝のエッジは細かく、面のつもりでもエッジに当たるので、エッジからも材を引く。 */
function pickedMember() {
  if (!state || app.selected !== state.id) return null;
  const edge = [...app.selEdges].pop();
  return memberOf(app.pickedName || (edge?.startsWith("E[") && edge.slice(2)), state.id);
}
const member = (id) => state?.members.find((m) => m.id === id);
/** 橙で描く線: 材の外形。材を置いていない線なら、線そのもの。 */
const outline = (id) => member(id)?.edges || state.lines.filter((l) => l.id === id).map((l) => l.ends);
const nodeOf = (id) => state?.nodes.find((n) => n.id === id);
const mark = (ids) => { marked = ids; viewer.redraw(); };
/** 接続部を出しているか: フレームを選んでいる間だけ。 */
const isOpen = () => state && app.state?.kind === "part" && app.state.doc === state.doc && app.selected === state.id && !app.command && !ui.tool && !!$("#frame-panel");

// ---------------------------------------------------------------- 3D への重ね描きとクリック
ui.overlay = () => {
  if (!isOpen()) return;
  const now = pickedMember();
  if (now !== shown) { if (now) node = null; renderPanel(); }
  const ctx = $("#overlay").getContext("2d");
  ctx.save(); ctx.setLineDash([]);
  ctx.strokeStyle = THROUGH; ctx.lineWidth = 2;
  for (const id of [...marked, now].filter(Boolean)) {
    ctx.beginPath();
    for (const [a, b] of outline(id).map((e) => e.map((p) => viewer.project(p)))) if (a && b) { ctx.moveTo(...a); ctx.lineTo(...b); }
    ctx.stroke();
  }
  for (const n of state.nodes) {
    const p = viewer.project(n.at); if (!p) continue;
    ctx.beginPath(); ctx.arc(...p, n.id === node ? 8 : 5, 0, 7);
    ctx.fillStyle = n.id === node ? THROUGH : "#fff"; ctx.fill();
    ctx.strokeStyle = n.id === node ? "#fff" : THROUGH; ctx.lineWidth = 2; ctx.stroke();
  }
  if (nodeOf(node)) drawJoint(ctx, nodeOf(node));
  ctx.restore();
};

/** 選んだ接続部: 通る材は端まで伸びる橙の線、突き当たる材は接続部へ向かう青の矢印、留めは両方とも橙。 */
function drawJoint(ctx, n) {
  const at = viewer.project(n.at); if (!at) return;
  const far = (m, id) => nodeOf(member(m)?.nodes.find((x) => x !== id))?.at;
  const arm = (to, through, text) => {
    const q = to && viewer.project(to); if (!q) return;
    const run = [q[0] - at[0], q[1] - at[1]], l = Math.hypot(...run); if (l < 20) return;
    const u = run.map((v) => v / l), go = (d) => [at[0] + u[0] * d, at[1] + u[1] * d], reach = Math.min(0.45 * l, 105), near = through ? 0 : 26;
    ctx.strokeStyle = ctx.fillStyle = through ? THROUGH : BUTT; ctx.lineWidth = 4;
    ctx.beginPath(); ctx.moveTo(...go(near)); ctx.lineTo(...go(reach)); ctx.stroke();
    if (!through) {
      const tip = go(near - 10), base = go(near + 4), w = [-u[1] * 8, u[0] * 8];
      ctx.beginPath(); ctx.moveTo(...tip); ctx.lineTo(base[0] + w[0], base[1] + w[1]); ctx.lineTo(base[0] - w[0], base[1] - w[1]); ctx.closePath(); ctx.fill();
    }
    drawLabel(ctx, text, ...go(reach + 14), { color: through ? THROUGH : BUTT });
  };
  for (const m of n.passing) for (const id of member(m)?.nodes || []) arm(nodeOf(id)?.at, true, "通し");
  n.members.forEach((m, i) => {
    const miter = n.miter && i < 2, through = miter || (!i && !n.passing.length);         // 留めは、初めの 2 本
    arm(far(m, n.id), through, miter ? "留め" : through ? "1 通し" : `${i + 1 + (n.passing.length ? 1 : 0)} 突き当て`);
  });
}

/** 3D のクリック: 接続部の丸の上なら、その設定を出して true。 */
ui.pick = (pos) => {
  if (!isOpen()) return false;
  const away = (n) => { const p = viewer.project(n.at); return p ? Math.hypot(p[0] - pos[0], p[1] - pos[1]) : Infinity; };
  const hit = state.nodes.filter((n) => away(n) < 9).sort((a, b) => away(a) - away(b))[0];
  if (!hit) return false;
  node = hit.id;
  app.pickedName = null; app.selEdges.clear(); viewer.setSelected(-1);
  renderPanel(); viewer.redraw();
  return true;
};

// ---------------------------------------------------------------- 右のパネル
const set = (change) => act("frame.set", { id: state.id, ...change });
const select = (attrs, choices, value, go) => el("select", { ...attrs, onchange: (e) => go(e.target.value) },
  choices.map(([v, label]) => el("option", { value: v, selected: v === value }, label)));
const param = (label, ...rest) => el("div", { class: "param" }, el("label", {}, label), ...rest);
const sectionChoices = () => state.sections.map((s) => [JSON.stringify(s.value), s.label]);

/** 3D で選んでいる材の設定。 */
function memberCard(m) {
  const own = state.own[m.id] || {}, change = (c) => set({ own: { ...state.own, [m.id]: { ...own, ...c } } });
  const angle = el("input", { type: "text", id: "frame-angle", size: 6, value: num(own.angle || 0), onchange: (e) => {
    const v = Number(e.target.value);
    if (e.target.value.trim() !== "" && Number.isFinite(v)) change({ angle: v }); else e.target.value = num(own.angle || 0);
  } });
  const remove = () => {
    app.pickedName = null; app.selEdges.clear(); viewer.setSelected(-1);
    set({ without: [...state.without, m.id] });
  };
  return el("div", { id: "frame-member", class: "card" }, el("h3", {}, `選んだ材: ${m.label}（${num(m.length)} mm）`),
    param("断面", select({ id: "frame-own" }, [["", "フレームと同じ"], ...sectionChoices()], own.section ? JSON.stringify(own.section) : "", (v) => change({ section: v ? JSON.parse(v) : null }))),
    param("断面を回す", el("div", { class: "row" }, angle, el("span", { class: "unit" }, "°"), el("button", { onclick: () => change({ angle: ((own.angle || 0) + 90) % 360 }) }, "＋90°"))),
    el("button", { id: "frame-remove", onclick: remove }, "この線に材を置かない"));
}

/** 3D で選んだ接続部の設定: 突き当て（通す順）か、留めか。 */
function nodeCard(n) {
  const joint = (c) => set({ joints: { ...state.joints, [n.id]: { order: n.members, miter: n.miter, ...c } } });
  const first = (m) => joint({ order: [m, ...n.members.filter((x) => x !== m)] });
  const row = (m, i) => el("li", { onmouseenter: () => mark([m]), onmouseleave: () => mark([]) },
    el("span", { class: "name" }, member(m)?.label || m),
    n.miter && i < 2 ? el("b", { class: "through" }, "留め") : !i && !n.passing.length ? el("b", { class: "through" }, "通し") : el("span", { class: "tag" }, "突き当て"),
    n.members.length > 1 ? el("button", { "data-through": m, disabled: i < (n.miter ? 2 : 1), title: n.miter ? "留めにする 2 本に入れる" : "ほかの材より先に通す", onclick: () => first(m) }, n.miter ? "留めにする" : "先に通す") : null);
  const { [n.id]: own, ...rest } = state.joints;
  return el("div", { id: "frame-node", class: "card" }, el("h3", {}, `選んだ接続部: ${n.id}`),
    n.can_miter ? param("切り方", el("div", { class: "row" },
      el("button", { "data-joint": "butt", class: n.miter ? null : "on", onclick: () => joint({ miter: false }) }, "突き当て"),
      el("button", { "data-joint": "miter", class: n.miter ? "on" : null, onclick: () => joint({ miter: true }) }, "留め（斜めに半分ずつ）"))) : null,
    el("ul", { class: "facelist" },
      n.passing.map((m) => el("li", {}, el("span", { class: "name" }, member(m)?.label || m), el("b", { class: "through" }, "通し"))), n.members.map(row)),
    own ? el("button", { id: "frame-node-reset", onclick: () => set({ joints: rest }) }, "既定に戻す") : null);
}

/** 切断リストを CSV に書き出す。 */
async function exportList() {
  const st = app.state, path = await pickPath("save", `${st.path ? st.path.replace(/\.[^.\\/]+$/, "") : st.name}_切断リスト.csv`, "切断リストの保存先のパス（CSV）", "csv");
  if (!path) return;
  try { toast(`保存しました: ${(await rpc("frame.export", { id: state.id, path })).path}`); } catch (e) { toast(e.message, true); }
}

function listTable() {
  const ends = (r) => (r.slants.some((v) => v) ? r.slants.map((v) => `${+v.toFixed(1)}°`).join(" / ") : "");
  const row = (r) => el("tr", { onmouseenter: () => mark(r.members), onmouseleave: () => mark([]) },
    el("td", {}, r.section), el("td", { class: "num" }, num(r.length)), el("td", { class: "num" }, ends(r)), el("td", { class: "num" }, String(r.count)));
  const part = (b) => el("tr", {}, el("td", { colspan: 3 }, b.label), el("td", { class: "num" }, String(b.count)));
  return el("table", { id: "frame-list" }, el("tr", {}, el("th", {}, "品名"), el("th", { class: "num" }, "長さ"), el("th", { class: "num", title: "両端の切り口の、直角からの傾き" }, "切り口"), el("th", { class: "num" }, "数")),
    state.list.map(row), state.brackets.map(part));
}

ui.panels.frame = async (id, box) => {
  const place = el("div", { id: "frame-panel" }), { doc } = app;
  box.append(place);
  let got;
  try { got = await rpc("frame.state", { id }); } catch (e) { toast(e.message, true); return; }
  if (!place.isConnected) return;                       // 待つ間に、ほかのものを選んだ
  state = { doc, id, ...got }; marked = [];
  renderPanel();
  viewer.redraw();
};

/** 線の一覧。指すと、3D でその線が橙になる。 */
const lineList = (ids, name, label, go) => el("ul", { class: "facelist" }, ids.map((id) => el("li", { onmouseenter: () => mark([id]), onmouseleave: () => mark([]) },
  el("span", { class: "name" }, name(id)), el("button", { "data-line": id, onclick: () => go(id) }, label))));

/** 組めないとき: 当たる材を外せるように、線を短い順に並べる。 */
function troubled() {
  const long = (l) => Math.hypot(...l.ends[0].map((v, k) => v - l.ends[1][k])), size = Object.fromEntries(state.lines.map((l) => [l.id, long(l)]));
  const left = state.lines.map((l) => l.id).filter((id) => !state.without.includes(id)).sort((a, b) => size[a] - size[b]);
  return left.length ? [el("h3", {}, "材を置く線（短い順）"), lineList(left, (id) => `${id}（${num(size[id])} mm）`, "置かない", (id) => set({ without: [...state.without, id] }))] : [];
}

function renderPanel() {
  const box = $("#frame-panel"); if (!box) return;
  shown = pickedMember();
  const picked = member(shown), joint = nodeOf(node);
  fill(box,
    el("div", { class: "btns" }, state.path === SOLID
      ? el("button", { id: "frame-dims", title: "立体の寸法を変えると、材が付いてきます", onclick: () => showDims(state.id) }, "立体の寸法を出す")
      : el("button", { id: "frame-lines", onclick: () => ui.editSketch(state.path) }, "✎ 線を足す・直す")),
    state.paths.length > 1 ? param("線", select({ id: "frame-path" }, state.paths.map((p) => [p.id, p.name]), state.path, (v) => set({ path: v }))) : null,
    param("断面", select({ id: "frame-section" }, sectionChoices(), JSON.stringify(state.section), (v) => set({ section: JSON.parse(v) }))),
    picked ? memberCard(picked) : joint ? nodeCard(joint)
      : state.error ? el("div", {}, troubled()) : el("div", { class: "picking howto" }, "丸印をクリックすると、その接続部で通す材と切り方を選べます。材をクリックすると、その材だけの断面を選べます。"),
    ...state.dims.map((q) => paramRow(q.owner, q)),
    ...(state.without.length ? [el("h3", {}, "材を置かない線"), lineList(state.without, (w) => w, "戻す", (w) => set({ without: state.without.filter((x) => x !== w) }))] : []),
    el("h3", {}, `切断リスト（${state.members.length} 本・計 ${num(state.total / 1000)} m）`),
    state.list.length ? listTable() : null,
    el("button", { id: "frame-export", disabled: !state.list.length, onclick: exportList }, "CSV に書き出す"),
    el("div", { class: "hint" }, `${state.path === SOLID ? "立体のまっすぐな辺" : "線"}が材の中心です。${state.size ? `外形は ${state.size.map(num).join(" × ")} mm。` : ""}標準の断面と金具は一般的な寸法です。発注の前に、使う材の図面と比べてください。`));
}

/** フレームを作る: 立体があれば、その辺に。無ければ、選んだ線のスケッチか、まだ使っていない 3D スケッチがあれば、その線に。無ければ箱から始める。 */
$("#btn-frame").onclick = async () => {
  if (ui.tool) await ui.finishWire();
  const st = app.state, chosen = st.tree.find((t) => t.id === app.selected && ["wire", "sketch"].includes(t.type));
  if (st.has_body) {
    if (chosen) { toast("スケッチの線のフレームは、まだ形の無いパートに作ってください。立体の辺に材を付けるなら、スケッチの選択を外してください", true); return; }
    if (!(await ui.addFeature("frame"))) return;
    const made = app.state.tree.find((t) => t.id === app.selected);
    if (made?.type !== "frame" || made.state === "error") return;
    await showDims(made.id);
    toast(`${made.message ? `${made.message}。` : ""}立体の寸法をダブルクリックして変えると、材が付いてきます`);
    return;
  }
  const found = chosen?.id || st.sketches.filter((s) => !s.used && !s.plane).pop()?.id;
  if (found) { ui.addFeature("frame", { sketch: found }); return; }
  const id = (await act("frame.box"))?.created?.[0];
  if (!id) return;
  await ui.selectFeature(id, true);
  viewer.fit(); await showDims(id);
  toast("寸法をダブルクリックすると、幅・高さ・奥行を変えられます。斜めの材などは「線を足す・直す」から");
};
