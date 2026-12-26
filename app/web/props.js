// 右のパネル（フィーチャーの寸法・設定）と、参照の選び直し、作成直後の ✓ / ✗。
import { $, act, app, el, fill, rpc, sketch, toast, ui, viewer } from "./core.js";
import { faceEdges } from "./select.js";

// ---------------------------------------------------------------- プロパティ（通常）
export function clearProps() {
  $("#prop-title").textContent = "プロパティ";
  $("#prop").replaceChildren(el("div", { class: "howto" }, "フィーチャーツリーで項目を選ぶと、ここで寸法やパラメータを編集できます。"));
}

export async function loadProps(id) {
  let p;
  try { p = await rpc("feature.params", { id }); } catch (e) { toast(e.message, true); return; }
  if (app.selected !== id || sketch.active) return;
  if (app.pickFor?.id === id && app.pickFor.multi) showList(p.options[app.pickFor.key] || []);
  $("#prop-title").textContent = `${p.type_label}: ${p.name}`;
  const box = $("#prop");
  fill(box);
  if (app.pending === id) box.append(el("div", { class: "confirm" },       // PropertyManager の ✓ / ✗
    el("button", { class: "ok", id: "btn-confirm", title: "確定 (Enter)", onclick: () => confirmPending(true) }, "✓ OK"),
    el("button", { class: "cancel", id: "btn-cancel", title: "取り消して削除 (Esc)", onclick: () => confirmPending(false) }, "✗ キャンセル")));
  if (app.pickFor?.id === id) box.append(el("div", { class: "picking" }, app.pickFor.key === "edges"
    ? "3D ビューでエッジか面をクリックしてください（もう一度クリックで外す。面はまわりのエッジ全部）"
    : "3D ビューで対象をクリックしてください（Esc で取り消し）"));
  if (p.state === "error" || p.state === "warning") box.append(el("div", { class: `state ${p.state}` }, p.message));
  if (p.type === "sketch") {
    const vis = ui.sketchShowItem(id);
    box.append(el("div", { class: "btns" },
      el("button", { class: "primary", onclick: () => act("sketch.begin", { id }) }, "✎ スケッチを編集"),
      vis ? el("button", { id: "btn-sketch-visible", title: "3D に常に表示するか（選んでいる間はいつも表示）", onclick: vis.onclick }, vis.label) : null));
  }
  const first = (x) => x.kind === "choice" && ["kind", "size", "end"].includes(x.key);   // 種類・サイズ・押し出し状態を先に
  for (const m of p.option_meta.filter(first)) box.append(optionRow(id, m));
  if (!p.params.length && !p.option_meta.length) box.append(el("div", {}, "編集できる寸法はありません。"));
  for (const q of p.params) box.append(paramRow(id, q));
  for (const m of p.option_meta.filter((x) => !first(x))) box.append(optionRow(id, m));
  ui.panels[p.type]?.(id, box);
  const sup = el("input", { type: "checkbox", checked: p.suppressed });
  sup.addEventListener("change", () => act("feature.suppress", { id, value: sup.checked }));
  const idx = app.state.tree.findIndex((t) => t.id === id);
  box.append(el("div", { class: "actions" },
    el("label", {}, sup, "抑制する"),
    el("button", { onclick: () => act("rollback.set", { index: idx + 1 }) }, "このフィーチャーの後までロールバック"),
    el("button", { onclick: () => act("rollback.set", { index: null }) }, "ロールバックを解除（最後まで）"),
    el("button", { onclick: () => ui.deleteFeature(id) }, "このフィーチャーを削除")));
  box.append(el("div", { class: "hint howto" },
    "数値を入れて Enter で確定。式を入れると値は式で決まります（例: width / 2、Sketch1.K7 * 2）。式を空にすると解除。"));
}

const AXIS_CHOICES = [["X", "X 軸"], ["Y", "Y 軸"], ["Z", "Z 軸"]];

/** 数値以外の設定 1 つ分（選択肢 / チェック / 平面・向き・軸の参照）。 */
function optionRow(id, m) {
  const set = (value) => act("feature.set", { id, key: m.key, value });
  if (m.kind === "bool") {
    const cb = el("input", { type: "checkbox", checked: !!m.value, "data-opt": m.key });
    cb.addEventListener("change", () => set(cb.checked));
    return el("div", { class: "param" }, el("label", { style: "display:flex;gap:6px;align-items:center" }, cb, m.label));
  }
  if (m.kind === "choice") {
    const sel = el("select", { "data-opt": m.key }, m.choices.map(([v, l]) => el("option", { value: v, selected: m.value === v }, l)));
    sel.addEventListener("change", () => set(sel.value));
    return el("div", { class: "param" }, el("label", {}, m.label), sel);
  }
  if (m.kind === "faces" || m.kind === "edges") {         // シェルの取り除く面、フィレットのエッジ: 一覧 + 3D で足す / 外す
    const edges = m.kind === "edges", shell = app.state.tree.find((t) => t.id === id)?.type === "shell";
    const list = m.value || [];
    const rows = list.map((f) => el("li", {}, el("span", { class: "name" }, f),
      el("button", { title: "外す", onclick: () => set(list.filter((x) => x !== f)) }, "×")));
    const add = el("button", { "data-pick": m.key, title: `3D で${edges ? "エッジか面" : "面"}をクリックして足します（もう一度クリックで外す）。Esc で終了` },
      app.pickFor?.id === id && app.pickFor.key === m.key ? "選んでいます…（Esc で終了）" : edges ? "エッジ・面を選ぶ" : "面を選ぶ");
    add.addEventListener("click", () => pickList(id, m.key));
    return el("div", { class: "param" }, el("label", {}, `${m.label}（${list.length}）`),
      list.length ? el("ul", { class: "facelist" }, rows) : el("div", { class: "hint" }, !shell ? "なし（3D で選んでください）" : "なし（閉じた中空の立体になります）"),
      el("div", { class: "row" }, add, el("button", { disabled: !list.length, onclick: () => set([]) }, "すべて外す")));
  }
  if (m.kind === "sketches") {                            // ロフトの断面: つなぐ順の一覧（並べ替え・外す・足す）
    const list = m.value || [], name = (i) => m.choices.find(([v]) => v === i)?.[1] || i;
    const raised = (i) => [...list.slice(0, i - 1), list[i], list[i - 1], ...list.slice(i + 1)];
    const rows = list.map((s, i) => el("li", { "data-section": s }, el("span", { class: "name" }, `${i + 1}. ${name(s)}`),
      el("button", { title: "前へ", disabled: !i, onclick: () => set(raised(i)) }, "↑"),
      el("button", { title: "外す", onclick: () => set(list.filter((x) => x !== s)) }, "×")));
    const rest = m.choices.filter(([v]) => !list.includes(v));
    const add = el("select", { "data-opt": m.key, disabled: !rest.length },
      el("option", { value: "" }, "断面を足す…"), rest.map(([v, l]) => el("option", { value: v }, l)));
    add.addEventListener("change", () => add.value && set([...list, add.value]));
    return el("div", { class: "param" }, el("label", {}, `${m.label}（${list.length}）`), el("ul", { class: "facelist" }, rows), add);
  }
  if (m.kind === "seeds") {
    const names = (m.value || []).map((i) => app.state.tree.find((t) => t.id === i)?.name || i);
    return el("div", { class: "param" }, el("label", {}, m.label), el("div", {}, names.join("、") || "（なし）"));
  }
  // 参照: 決まった選択肢（平面の一覧 / X・Y・Z）＋ 3D で選ぶ
  const v = m.value, cur = v ? JSON.stringify(v) : "";
  const opts = [];
  if (m.kind === "dir?") opts.push(["", "なし（1 方向）"]);
  if (m.kind === "plane") {
    for (const p of app.state.planes) if (p.ref.feature !== id) opts.push([JSON.stringify(p.ref), p.name]);
  } else {
    for (const [a, l] of AXIS_CHOICES) opts.push([JSON.stringify({ axis: a }), l]);
  }
  if (v && !opts.some(([k]) => k === cur)) opts.push([cur, v.face ? `面: ${v.face}` : v.edge ? `エッジ: ${v.edge}` : cur]);
  const sel = el("select", { "data-opt": m.key }, opts.map(([k, l]) => el("option", { value: k, selected: k === cur }, l)));
  sel.addEventListener("change", () => set(sel.value ? JSON.parse(sel.value) : null));
  const want = { plane: ["face", "plane"], dir: ["edge"], "dir?": ["edge"], axis: ["face", "edge"] }[m.kind];
  const label = { plane: "面を選ぶ", dir: "エッジを選ぶ", "dir?": "エッジを選ぶ", axis: "円筒面・エッジを選ぶ" }[m.kind];
  const pick = el("button", { "data-pick": m.key, title: "3D ビューでクリックして指定します" }, label);
  pick.addEventListener("click", async () => {
    // このフィーチャーの直前の形を見せて選ばせる（後のフィーチャーで面やエッジの名前が変わるため）
    app.pickFor = { id, key: m.key, want }; app.selEdges.clear();
    await act("view.rollback", { id });
    ui.showPick(-1, false);
  });
  return el("div", { class: "param" }, el("label", {}, m.label), el("div", { class: "row" }, sel, pick));
}

/** 面・エッジの一覧（key = "faces" / "edges"）を 3D で選び始める。Esc か ✓ まで続く。auto = 作った直後に自動で始めた（Esc で作るのをやめる）。 */
export async function pickList(id, key, auto = false) {
  const cur = (await rpc("feature.params", { id })).options[key] || [];
  app.pickFor = { id, key, want: key === "edges" ? ["edge", "face"] : ["face"], multi: true, auto };
  app.selEdges.clear();
  await act("view.rollback", { id });
  showList(cur);
}

/** 選ぶ途中の一覧を 3D に示す（エッジは橙色）。 */
function showList(list) {
  app.selEdges.clear();
  if (app.pickFor?.key === "edges") for (const n of list) if (app.mesh?.edgeNames.includes(n)) app.selEdges.add(n);
  ui.showPick(-1, false); viewer.redraw();
}

/** 選ぶのを終えて、全体の形に戻す。 */
export async function endPick() {
  app.pickFor = null; app.selEdges.clear();
  await act("view.rollback", {});
  ui.showPick(-1, false);
}

/** 3D（またはツリーの平面）で選んだものを、フィーチャーの設定に入れる。 */
export async function finishPick(ref) {
  const pf = app.pickFor;
  viewer.setSelected(-1);
  if (!pf) return;
  if (pf.multi) {                                         // 足す / 外す。Esc か ✓ まで選び続ける
    const edges = pf.key === "edges";
    if (!ref || !(ref.face || (edges && ref.edge))) { toast(edges ? "エッジか面をクリックしてください" : "面をクリックしてください", true); return; }
    const hit = !edges ? [ref.face] : ref.edge ? [ref.edge]
      : faceEdges(app.mesh, app.mesh.faceNames.indexOf(ref.face)).map((i) => app.mesh.edgeNames[i]);
    const cur = (await rpc("feature.params", { id: pf.id })).options[pf.key] || [];
    const next = hit.every((n) => cur.includes(n)) ? cur.filter((n) => !hit.includes(n)) : [...new Set([...cur, ...hit])];
    const ok = await act("feature.set", { id: pf.id, key: pf.key, value: next, keep_view: true });
    showList(ok ? next : cur);
    return;
  }
  app.pickFor = null;
  const kind = ref && Object.keys(ref)[0];
  if (!ref || !(pf.want.includes(kind) || (pf.want.includes("plane") && (kind === "plane" || kind === "feature")))) {
    toast("ここでは使えません。選び直してください", true);
    await act("view.rollback", {}); ui.showPick(-1, false); return;
  }
  if (!(await act("feature.set", { id: pf.id, key: pf.key, value: ref }))) await act("view.rollback", {});
  ui.showPick(-1, false);
}

/** 作ったばかりのフィーチャーを確定する / 取り消して削除する。 */
export async function confirmPending(ok) {
  const id = app.pending; if (!id) return;
  if (ok) {
    const p = await rpc("feature.params", { id });
    if (p.type === "draft" && !p.options.faces.length) { toast("勾配を付ける面を選んでください（やめるときは ✗）", true); return; }
    if (p.options.edges && !p.options.edges.length) { toast("エッジか面を選んでください（やめるときは ✗）", true); return; }
  }
  const picking = !!app.pickFor;
  app.pending = null;
  if (picking) await endPick();
  if (ok) {
    loadProps(id);
    const t = app.state.tree.find((x) => x.id === id);
    if (picking && t?.state === "error") toast(`${t.name}: ${t.message}`, true);
    return;
  }
  await act("feature.delete", { id });
}

export function paramRow(id, q) {
  const fmt = (v) => (Math.round(v * 1e6) / 1e6).toString();
  const val = el("input", { class: "value" + (q.expr ? " driven" : ""), type: "text", inputmode: "decimal", value: fmt(q.value),
    title: q.expr ? "式で決まっています（数値を入れると式は解除されます）" : "" });
  const expr = el("input", { class: "expr", type: "text", value: q.expr ?? "", placeholder: "式", spellcheck: "false" });
  val.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      const v = Number(val.value);
      if (!Number.isFinite(v)) { toast("数値を入れてください", true); return; }
      act("feature.edit", { id, key: q.key, value: v });
    } else if (e.key === "Escape") val.value = fmt(q.value);
  });
  expr.addEventListener("keydown", (e) => {
    if (e.key === "Enter") act("feature.edit", { id, key: q.key, expr: expr.value });
    else if (e.key === "Escape") expr.value = q.expr ?? "";
  });
  return el("div", { class: "param" }, el("label", {}, q.label),
    el("div", { class: "row" }, val, el("span", { class: "unit" }, q.unit), expr));
}
