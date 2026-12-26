// アセンブリの画面: 部品と合致の一覧、合致の手順（D51）、部品のパターン・干渉チェック（D56）、値の式（D110）、部品を隠す・出す（D112）。
import { setTab } from "./toolbar.js";
import { fmt } from "./select.js";
import { MATES, STATE_LABEL } from "./asm.js";
import { Placer } from "./place.js";
import { $, act, app, askText, asm, el, fill, iconEl, rpc, pickPath, sketch, toast, ui, viewer, withProgress } from "./core.js";
import { measureEnd } from "./evaluate.js";
import { docTitle, openDocWindow, setStale } from "./windows.js";

asm.onHover = (ref) => { $("#status-pick").textContent = ref ? `${ref[0]} / ${ref[1]}` : ""; };

// ---------------------------------------------------------------- アセンブリ
/** 値の欄に入れた文字 → API の引数。数ならその値、ほかは式（先頭の = は省ける）。空なら null。 */
function typed(text) {
  const t = text.trim().replace(/^=/, "").trim();
  return t === "" ? null : Number.isFinite(Number(t)) ? { value: Number(t) } : { expr: t };
}
const shownValue = (m) => (m.expr != null ? `=${m.expr}` : m.value != null ? String(+m.value.toFixed(4)) : "");
const hide = (comps, value) => act("asm.hide", { comps, value });

/** Tab: カーソルの下の部品を隠す。Shift+Tab: 隠した部品をすべて出す。何もしなければ false（ふつうのフォーカスの移動）。 */
export function hoverHide(show) {
  if (show) {
    const hidden = app.state.components.filter((c) => c.hidden).map((c) => c.id);
    if (hidden.length) hide(hidden, false);
    return hidden.length > 0;
  }
  const under = asm.faceRef[viewer.hover]?.[0];
  if (under) hide([under], true);
  return !!under;
}

export function renderAssembly(st, switching) {
  measureEnd(); if (!app.interf) $("#float-panel").hidden = true;
  sketch.set(null);
  $("#confirm-corner").hidden = true;
  setTab("assembly");
  app.mesh = null;
  docTitle(st);
  $("#btn-undo").disabled = !st.undo; $("#btn-undo").title = st.undo ? `元に戻す: ${st.undo} (Ctrl+Z)` : "元に戻す";
  $("#btn-redo").disabled = !st.redo; $("#btn-redo").title = st.redo ? `やり直し: ${st.redo} (Ctrl+Y)` : "やり直し";
  $("#kernel").textContent = `カーネル: ${st.kernel}`;
  if (switching) { placeEnd(); asm.tool?.end(); asm.mateMode = false; asm.pendingMate = null; asm.editing = null; asm.patternMode = null; app.interf = null; }
  if (asm.pendingMate && !st.mates.some((m) => m.id === asm.pendingMate)) asm.pendingMate = null;   // Undo などで消えた
  if (st.parts) setStale(false);                                   // 今の部品の形が届いた
  asm.set(st, { first: switching });
  $("#btn-asm-motion").classList.remove("on");                     // 新しい状態で「動かしてみる」は終わる
  if (asm.pendingMate) showMatePopup(); else hideMatePopup();
  const comps = $("#asm-comps");
  comps.replaceChildren(...st.components.map((c) => el("li", { class: c.hidden ? "hidden" : "" },
    el("span", { class: "ico", title: c.kind === "assembly" ? "サブアセンブリ" : "パート" }, c.kind === "assembly" ? "❖" : c.fixed ? "⚓" : "▣"),
    el("span", { class: "name", title: `元の${c.kind === "assembly" ? "アセンブリ" : "パート"}: ${c.part_name}`, ...(c.tape && { class: "name link", title: "クリックで、テープの通り道を編集", onclick: () => asm.editTool(c) }) }, c.id),
    c.tape?.error ? el("span", { class: "tag err", title: c.tape.error }, "掛かりません") : null,
    c.tape && !c.tape.error ? el("button", { class: "tape-play", title: "動かしてみる: テープを送り、リールとプーリーを回す", onclick: () => asm.playTool(c) }, "▶") : null,
    el("span", { class: "tag", title: "残りの自由度" }, c.fixed ? "固定" : `自由度 ${c.dof ?? "?"}`),
    el("span", { class: "acts" },
      el("button", { class: "ib", "data-act": "open", title: "開く: 部品を別の窓で開いて編集（一般的な 3D CAD の「部品を開く」）", onclick: () => openDocWindow(c.source) }, "↗"),
      el("button", { class: "ib", "data-act": "hide", title: c.hidden ? "表示する" : "隠す（3D でカーソルを合わせて Tab でも。Shift+Tab ですべて出す）", onclick: () => hide([c.id], !c.hidden) }, c.hidden ? "◌" : "👁"),
      el("button", { class: "ib", "data-act": "copy", title: "複製: 同じパートをもう 1 つ置く", onclick: () => act("asm.copy", { comp: c.id }) }, "⧉"),
      el("button", { class: "ib", "data-act": "fix", title: c.fixed ? "固定を外す" : "固定する", onclick: () => act("asm.fix", { comp: c.id, value: !c.fixed }) }, c.fixed ? "🔓" : "📌"),
      el("button", { class: "ib", "data-act": "delete", title: "削除（関係する合致も消えます）", onclick: () => act("asm.delete", { ids: [c.id] }) }, "×")))));
  if (!st.components.length) comps.append(el("li", { class: "tag howto" }, "下の「部品を追加」でパートやアセンブリを置きます"));
  const mates = $("#asm-mates");
  mates.replaceChildren(...st.mates.map((m) => el("li", { class: m.state, title: [m.refs[0].join(" / "), m.refs[1].join(" / "), m.expr != null && `= ${m.expr}`].filter(Boolean).join("\n") },
    el("span", { class: "name link", title: m.type === "lock" ? "" : "クリックで合致を編集（種類・値・整列）", onclick: () => mateEditStart(m) },
      `${m.label}${m.value != null ? ` ${+m.value.toFixed(4)}` : ""}（${m.refs[0][0]} – ${m.refs[1][0]}）`),
    m.error ? el("span", { class: "tag err", title: m.error }, "式エラー") : m.expr != null ? el("span", { class: "tag", title: `= ${m.expr}` }, "式") : null,
    el("span", { class: "tag" }, STATE_LABEL[m.state]),
    ["distance", "angle"].includes(m.type) ? el("button", { title: "値を変更", onclick: () => {
      askText(`${m.label}の値（数か、=gap * 2 のような式）`, shownValue(m)).then((v) => {
        const change = v !== null && typed(v);
        if (change) act("asm.edit", { id: m.id, ...change });
      });
    } }, "値") : null,
    m.type === "coincident" || m.type === "distance" ? el("button", { title: "向きを反転", onclick: () => act("asm.edit", { id: m.id, flip: true }) }, "反転") : null,
    el("button", { title: m.suppressed ? "抑制を解除" : "抑制", onclick: () => act("asm.edit", { id: m.id, suppressed: !m.suppressed }) }, m.suppressed ? "有効" : "抑制"),
    el("button", { title: "削除", onclick: () => act("asm.delete", { ids: [m.id] }) }, "×"))));
  if (!st.mates.length) mates.append(el("li", { class: "tag howto" }, "面を 2 つ選んで、右のボタンで合致を付けます"));
  const sel = $("#asm-add select[name=part]");
  sel.replaceChildren(...st.part_docs.map((p) => el("option", { value: p.doc }, p.kind === "assembly" ? `❖ ${p.name}` : p.name)));
  ui.renderVars(st);
  const s = st.solve;
  $("#status-info").textContent = st.error ? `エラー: ${st.error}` : s ? `${{ full: "完全定義", under: "未定義", over: "過剰定義" }[s.state]}（自由度 ${s.dof}）${s.status !== "ok" ? "：解けません" : ""}` : "";
  if (asm.tool && !asm.tool.busy) asm.tool.update();
  renderAsmProps();
}

/** ほかの操作（合致・配置・パターン・動かしてみる・道具）をやめる。 */
export async function asmIdle() {
  if (asm.motion) asm.stopMotion();
  $("#btn-asm-motion").classList.remove("on");
  if (asm.mateMode) await mateExit(true);
  placeEnd(); asm.tool?.end(); asm.patternMode = null; asm.sel = []; asm._highlight();
}

// ---------------------------------------------------------------- 合致（一般的な 3D CAD と同じ手順。D51）
// 合致 → 面を 2 つクリック → 既定の種類で合致が付いて部品が動く（プレビュー）→ ポップアップで種類・値・整列を変える
// → ✓（続けて次の合致）/ ✗（取り消して元の位置へ）。PropertyManager の ✓ で合致を終える。
const mateById = (id) => app.state?.mates?.find((m) => m.id === id);
const mateRefs = () => asm.sel.map((s) => [s.comp, s.face]);

export function mateEnter() {
  if (app.state?.kind !== "assembly") return;
  placeEnd(); asm.tool?.end();
  asm.mateMode = true;
  if (asm.sel.length === 2 && asm.sel[0].comp !== asm.sel[1].comp) mateStart();    // 先に選んだ 2 面で始める
  else { asm.sel = []; asm._highlight(); }
  renderAsmProps();
  $("#status-pick").textContent = "合致: 合わせる面を 2 つクリックしてください（別々の部品）";
}

export async function mateExit(ok) {
  if (asm.pendingMate) await (ok ? mateConfirm() : mateCancel());
  asm.mateMode = false; asm.sel = []; asm._highlight(); hideMatePopup(); renderAsmProps();
}

async function matePick(ref, pos) {
  if (asm.pendingMate) await mateConfirm();               // 次の面を選んだら、今の合致は確定
  const i = asm.sel.findIndex((s) => s.comp === ref.comp && s.face === ref.face);
  if (i >= 0) asm.sel.splice(i, 1);
  else {
    asm.sel = asm.sel.filter((s) => s.comp !== ref.comp);     // 同じ部品の面は置き換える
    asm.sel.push(ref);
    if (asm.sel.length > 2) asm.sel.shift();
  }
  app.matePos = pos;
  asm._highlight();
  if (asm.sel.length === 2) await mateStart();
  else renderAsmProps();
}

async function mateStart() {
  const [A, B] = mateRefs();
  try { app.mateOpts = await rpc("asm.mate_options", { a: A, b: B }); }
  catch (e) { toast(e.message, true); asm.sel.pop(); asm._highlight(); renderAsmProps(); return; }
  const st = await act("asm.mate", { type: app.mateOpts.default, a: A, b: B, pending: true });
  if (st?.created?.[0]) asm.pendingMate = st.created[0];
  renderAsmProps(); showMatePopup();
}

/** 作ったばかりの合致を変える（種類 / 値 / 整列）。 */
async function mateSet({ type, value, expr, aligned }) {
  const m = mateById(asm.pendingMate); if (!m) return;
  const t = type ?? m.type, same = t === m.type;
  const v = value ?? (same ? m.value : t === "distance" ? app.mateOpts?.distance : t === "angle" ? app.mateOpts?.angle : null);
  const formula = expr ?? (same && value == null ? m.expr : null);           // 値を入れたら、式はやめる
  const [A, B] = mateRefs();
  const st = await act("asm.mate_set", { id: m.id, type: t, a: A, b: B, value: v ?? undefined, expr: formula ?? undefined, aligned: aligned ?? (same ? m.aligned : undefined), pending: !asm.editing });
  if (st && asm.editing) asm.editing.n++;
  renderAsmProps(); showMatePopup();
}

export async function mateConfirm() {
  if (asm.editing) { asm.editing = null; asm.pendingMate = null; asm.mateMode = false; asm.sel = []; asm._highlight(); hideMatePopup(); renderAsmProps(); return; }
  const m = mateById(asm.pendingMate);
  asm.pendingMate = null; asm.sel = []; asm._highlight(); hideMatePopup(); renderAsmProps();
  if (m) toast(`${m.label}の合致を付けました（続けて面を選べます。終わるときは ✓）`);
}

export async function mateCancel() {
  if (asm.editing) {                                   // 編集の取り消し: 変えた分だけ元に戻す
    const n = asm.editing.n; asm.editing = null; asm.pendingMate = null; asm.mateMode = false; asm.sel = []; hideMatePopup();
    for (let k = 0; k < n; k++) await act("edit.undo");
    asm._highlight(); renderAsmProps(); return;
  }
  const id = asm.pendingMate;
  asm.pendingMate = null; asm.sel = []; hideMatePopup();
  if (id) await act("asm.mate_cancel", { id });
  asm._highlight(); renderAsmProps();
}

/** 付いている合致を編集する（合致の一覧で名前をクリック）。合致の PropertyManager を、その合致の面を選んだ状態で開く。 */
async function mateEditStart(m) {
  if (m.type === "lock") { toast("ロックの合致は編集できません（削除して付け直してください）", true); return; }
  if (asm.pendingMate) await mateConfirm();
  const [A, B] = m.refs;
  try { app.mateOpts = await rpc("asm.mate_options", { a: A, b: B }); } catch (e) { toast(e.message, true); return; }
  asm.mateMode = true; asm.editing = { id: m.id, n: 0 }; asm.pendingMate = m.id;
  asm.sel = [{ comp: A[0], face: A[1] }, { comp: B[0], face: B[1] }]; asm._highlight();
  app.matePos = null; renderAsmProps(); showMatePopup();
}

/** 種類・値・整列のボタン（ポップアップと PropertyManager で共用）。 */
function mateControls(prefix) {
  const m = mateById(asm.pendingMate), avail = new Set((app.mateOpts?.types || []).map((t) => t.type));
  const out = [el("div", { class: "mate-types" }, MATES.map(([t, label]) => el("button", {
    "data-mate": t, class: m?.type === t ? "on" : "", disabled: !m || !avail.has(t), title: label,
    onclick: () => mateSet({ type: t }) }, iconEl(`m_${t}`), label)))];
  if (m && ["distance", "angle"].includes(m.type)) {
    const inp = el("input", { type: "text", value: shownValue(m), size: 10, spellcheck: "false", class: m.error ? "err" : "", id: `${prefix}-value`,
      title: m.type === "distance" ? "距離（mm）。=gap * 2 のような式も使える。Enter で反映" : "角度（°）。=式 も使える。Enter で反映" });
    inp.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.stopPropagation();
      const change = typed(inp.value);
      if (change) mateSet(change);
    });
    out.push(el("div", { class: "row" }, el("label", {}, m.type === "distance" ? "距離 (mm)" : "角度 (°)"), inp));
    if (m.expr != null) out.push(el("div", { class: "tag" }, m.error || `= ${+m.value.toFixed(4)}`));
  }
  if (m && m.type !== "lock") out.push(el("div", { class: "row" }, el("label", {}, "整列"),
    el("button", { class: m.aligned ? "on" : "", title: "同方向（法線・軸の向きをそろえる）", onclick: () => mateSet({ aligned: true }) }, "同方向"),
    el("button", { class: m.aligned ? "" : "on", title: "反対方向（面を突き合わせる）", onclick: () => mateSet({ aligned: false }) }, "反対方向")));
  return out;
}

function showMatePopup() {
  const pop = $("#mate-popup");
  if (!asm.pendingMate || !mateById(asm.pendingMate)) { hideMatePopup(); return; }
  fill(pop, ...mateControls("pop"), el("div", { class: "row end" },
    el("button", { class: "ok", id: "mate-pop-ok", title: "この合致を確定 (Enter)", onclick: () => mateConfirm() }, "✓"),
    el("button", { class: "cancel", id: "mate-pop-cancel", title: "この合致を取り消す (Esc)", onclick: () => mateCancel() }, "✗")));
  pop.hidden = false;
  const vp = $("#viewport").getBoundingClientRect(), p = app.matePos || [vp.width / 2, vp.height / 2];
  pop.style.left = `${Math.max(4, Math.min(p[0] + 18, vp.width - pop.offsetWidth - 4))}px`;
  pop.style.top = `${Math.max(4, Math.min(p[1] + 18, vp.height - pop.offsetHeight - 4))}px`;
}
export function hideMatePopup() { const p = $("#mate-popup"); if (p) p.hidden = true; }

export function renderAsmProps() {
  const st = app.state; if (!st || st.kind !== "assembly") return;
  $("#btn-mate").classList.toggle("on", asm.mateMode);
  const box = $("#prop");
  $("#btn-place").classList.toggle("on", !!asm.placer);
  if (asm.placer) { renderPlacePM(); return; }
  if (asm.tool) { asm.tool.render(); return; }
  if (asm.patternMode) { renderPatternPM(); return; }
  if (asm.mateMode) {                                       // 合致の PropertyManager
    $("#prop-title").textContent = asm.editing ? `合致を編集: ${asm.editing.id}` : "合致";
    const m = mateById(asm.pendingMate);
    fill(box, 
      el("div", { class: "confirm" },
        el("button", { class: "ok", id: "btn-mate-ok", title: "合致を終える (Enter)", onclick: () => mateExit(true) }, "✓ OK"),
        el("button", { class: "cancel", id: "btn-mate-close", title: "作りかけの合致を取り消して終える (Esc)", onclick: () => mateExit(false) }, "✗ キャンセル")),
      el("h3", {}, "合致設定のエンティティ"),
      el("ul", { class: "facelist" }, asm.sel.length ? asm.sel.map((x, i) => el("li", {}, el("span", { class: "name" }, `${x.comp} / ${x.face}`),
        el("button", { title: "外す", onclick: async () => { if (asm.pendingMate) await mateCancel(); asm.sel.splice(i, 1); asm._highlight(); renderAsmProps(); } }, "×")))
        : el("li", { class: "tag" }, "3D で面をクリック（2 つ目は別の部品）")),
      el("h3", {}, "標準合致"),
      ...mateControls("pm"),
      el("div", { class: "hint howto" }, m ? "種類・値・整列を変えると部品がすぐ動きます。✓ で確定して次の合致へ、✗ で取り消し。"
        : "面を 2 つ選ぶと、合う種類（平面どうし → 一致、円筒どうし → 同心、平面と円筒 → 正接）で合致が付いて部品が動きます。"));
    return;
  }
  $("#prop-title").textContent = `アセンブリ: ${st.name}`;
  fill(box, 
    el("div", { class: "btns" }, el("button", { class: "primary", id: "btn-mate-start", onclick: () => mateEnter() }, iconEl("mate"), "合致")),
    asm.sel.length ? el("div", { class: "selfaces" }, asm.sel.map((x) => el("div", {}, `${x.comp} / ${x.face}`))) : null,
    el("div", { class: "hint howto" }, "「合致」を押して面を 2 つクリックすると合致が付きます（先に 2 面選んでから押しても同じ）。"
      + " 部品の面を左ドラッグするとその部品を動かせます（合致で許される方向にだけ動きます）。"
      + " 何もない所の左ドラッグで回転、右ドラッグで移動。部品は「開く」で別の窓に出して編集できます。ここへ戻ったときに反映します。"
      + " カーソルを合わせて Tab で部品を隠し、Shift+Tab ですべて出します。"),
  );
}
asm.onMatePick = (ref, pos) => matePick(ref, pos);

// ---------------------------------------------------------------- 配置（D162）
let lastPlace = {};                                         // 前に使ったきざみ
export async function placeToggle() {
  if (asm.placer) { placeEnd(); renderAsmProps(); return; }
  if (app.state?.kind !== "assembly") return;
  if (asm.motion) asm.stopMotion();
  $("#btn-asm-motion").classList.remove("on");
  const first = asm.sel[0]?.comp;
  asm.tool?.end();
  if (asm.mateMode) await mateExit(true);
  asm.patternMode = null; asm.sel = []; asm._highlight();
  asm.placer = Object.assign(new Placer(asm, { changed: renderAsmProps, moved: showPlace }), lastPlace);
  if (first) asm.placer.select(first);
  renderAsmProps(); viewer.redraw();
}

function placeEnd() {
  const P = asm.placer; if (!P) return;
  P.cancel(); lastPlace = { grid: P.grid, step: P.step, snap: P.snap };
  asm.placer = null; viewer.canvas.style.cursor = ""; $("#btn-place").classList.remove("on"); viewer.redraw();
}

/** 配置モードのキー。使ったら true。 */
export function placeKey(e) {
  const P = asm.placer; if (!P) return false;
  if (e.key === "Escape") { if (!P.cancel()) { if (P.comp) P.select(null); else placeToggle(); } return true; }
  if (e.key === "Enter") { placeToggle(); return true; }
  if (e.key.toLowerCase() === "r" && !e.ctrlKey && !e.metaKey) { P.turn(e.shiftKey ? -90 : 90); return true; }
  return false;
}

export function drawPlacer() { if (app.state?.kind === "assembly") asm.placer?.draw($("#overlay").getContext("2d")); }

const placeText = (v) => String(+v.toFixed(3));
/** ドラッグ中は、位置の数字だけを書き直す。 */
function showPlace() {
  const p = asm.placer?.pivot; if (!p) return;
  ["x", "y", "z"].forEach((n, k) => { const box = $(`#place-${n}`); if (box) box.value = placeText(p[k]); });
}

function renderPlacePM() {
  const P = asm.placer, p = P.pivot, c = P.comp && app.state.components.find((x) => x.id === P.comp);
  $("#prop-title").textContent = "配置";
  const number = (id, value, set, unit) => el("div", { class: "row" }, el("input", { type: "text", id, size: 8, value,
    onchange: (e) => { const v = Number(e.target.value); if (e.target.value.trim() !== "" && Number.isFinite(v)) set(v); else renderAsmProps(); } }), el("span", { class: "unit" }, unit));
  const button = (id, label, title, onclick, on = false) => el("button", { id, title, onclick, class: on ? "on" : "" }, label);
  fill($("#prop"),
    el("div", { class: "confirm" }, el("button", { class: "ok", id: "btn-place-ok", title: "配置を終える (Enter)", onclick: placeToggle }, "✓ 終了")),
    c ? el("h3", {}, c.id) : el("div", { class: "hint howto" }, "動かす部品をクリックするか、そのままつかんでドラッグしてください。"),
    c && P.group.length > 1 ? el("div", { class: "tag" }, `合致でつながった ${P.group.length} 個がいっしょに動きます`) : null,
    c && P.fixed ? el("div", { class: "tag err" }, P.fixed === P.comp ? "固定されています" : `固定の部品 ${P.fixed} に合致でつながっています`) : null,
    c && P.fixed === P.comp ? button("place-unfix", "固定を外す", "", () => act("asm.fix", { comp: P.comp, value: false })) : null,
    ...(p && !P.fixed ? [
      el("div", { class: "param" }, el("label", {}, "位置（ピボット。Y が高さ）"), ["X", "Y", "Z"].map((n, k) => el("div", { class: "row" }, el("span", { class: "unit" }, n), number(`place-${n.toLowerCase()}`, placeText(p[k]), (v) => P.moveTo(k, v), "mm")))),
      el("div", { class: "param" }, el("label", {}, "向き"), el("div", { class: "row" }, button("place-ccw", "↺ 90°", "左へ 90° 回す (R)", () => P.turn(90)), button("place-cw", "↻ 90°", "右へ 90° 回す (Shift+R)", () => P.turn(-90)),
        button("place-drop", "下に載せる", "まっすぐ下の床や台に載せる", () => P.drop()))),
      el("div", { class: "param" }, el("label", {}, "ピボット"), el("div", { class: "row" }, [["bottom", "底"], ["center", "中心"], ["origin", "原点"]].map(([k, n]) => button(`pivot-${k}`, n, "", () => P.pivotTo(k), !P.picking && P.kind === k)),
        button("pivot-point", "点…", "部品の角や面の上をクリックして、そこを基準にする", () => { P.picking = !P.picking; renderAsmProps(); }, P.picking || P.kind === "point")))] : []),
    el("h3", {}, "スナップ"),
    el("label", { class: "chk" }, el("input", { type: "checkbox", id: "place-snap", checked: P.snap, onchange: (e) => { P.snap = e.target.checked; } }), "きざみと、まわりの面に合わせる"),
    el("div", { class: "param" }, el("label", {}, "位置のきざみ（0 = 無し）"), number("place-grid", String(P.grid), (v) => { P.grid = Math.max(0, v); }, "mm")),
    el("div", { class: "param" }, el("label", {}, "角度のきざみ"), number("place-step", String(P.step), (v) => { P.step = Math.max(0, v); }, "°")),
    el("div", { class: "hint howto" }, "部品をつかむと、床や台の上をなぞり、壁や隣の部品にぴったり付きます。矢印 = 軸に沿って動かす、輪 = 回す、R = 90° 回す、Alt を押す間 = スナップなし、Esc = やめる。"
      + " 茶色の数字は、まわりまでのすき間（mm）。壁が邪魔なときは、カーソルを合わせて Tab で隠すか、断面表示を使います。"));
}
$("#btn-place").onclick = placeToggle;

// ---------------------------------------------------------------- 部品のパターン・干渉チェック（D56）
function patternStart(kind) {
  if (app.state?.kind !== "assembly" || !app.state.components.length) return;
  if (asm.mateMode) mateExit(true);
  placeEnd(); asm.tool?.end();
  const seed = asm.sel[0]?.comp || app.state.components.find((c) => !c.fixed)?.id || app.state.components[0].id;
  asm.patternMode = { kind, comp: seed, axis: kind === "linear" ? "x" : "z", ref: null, count: kind === "linear" ? 3 : 4,
    spacing: 20, angle: 360, flip: false };
  asm.sel = []; asm._highlight();
  renderAsmProps();
}

function renderPatternPM() {
  const P = asm.patternMode, box = $("#prop"), lin = P.kind === "linear";
  if (asm.sel.length) { P.ref = [asm.sel[asm.sel.length - 1].comp, asm.sel[asm.sel.length - 1].face]; P.axis = null; }
  $("#prop-title").textContent = lin ? "直線パターン（部品）" : "円形パターン（部品）";
  const num = (key, label, unit, int) => el("div", { class: "param" }, el("label", {}, label), el("div", { class: "row" },
    el("input", { type: "text", value: P[key], size: 7, id: `pat-${key}`, onchange: (e) => {
      const v = Number(e.target.value); if (Number.isFinite(v)) P[key] = int ? Math.round(v) : v; } }), unit ? el("span", { class: "unit" }, unit) : null));
  fill(box, 
    el("div", { class: "confirm" },
      el("button", { class: "ok", id: "btn-pattern-ok", onclick: async () => {
        document.activeElement?.blur?.();
        const st = await act("asm.pattern", { comp: P.comp, kind: P.kind, ref: P.ref || undefined, axis: P.ref ? undefined : P.axis,
          count: P.count, spacing: P.spacing, angle: P.angle, flip: P.flip });
        if (st) { asm.patternMode = null; asm.sel = []; asm._highlight(); renderAsmProps(); toast(`${st.created.length} 個並べました（種の部品にロックの合致で追従します）`); }
      } }, "✓ OK"),
      el("button", { class: "cancel", onclick: () => { asm.patternMode = null; asm.sel = []; asm._highlight(); renderAsmProps(); } }, "✗ キャンセル")),
    el("div", { class: "param" }, el("label", {}, "パターンにする部品"), el("select", { id: "pat-comp", onchange: (e) => { P.comp = e.target.value; } },
      app.state.components.map((c) => el("option", { value: c.id, selected: c.id === P.comp }, c.id)))),
    el("div", { class: "param" }, el("label", {}, lin ? "方向" : "軸"),
      el("div", { class: "row" }, ...["x", "y", "z"].map((a) => el("button", { class: !P.ref && P.axis === a ? "on" : "", "data-axis": a,
        onclick: () => { P.axis = a; P.ref = null; asm.sel = []; asm._highlight(); renderAsmProps(); } }, `${a.toUpperCase()} 軸`))),
      el("div", { class: "tag" }, P.ref ? `面: ${P.ref.join(" / ")}` : lin ? "または 3D で面をクリック（平面なら法線、円筒なら軸の向き）"
        : "または 3D で円筒の面をクリック（その軸のまわり）")),
    el("label", { class: "chk" }, el("input", { type: "checkbox", checked: P.flip, onchange: (e) => { P.flip = e.target.checked; } }), "向きを反転"),
    num("count", "個数（種を含む）", "", true),
    lin ? num("spacing", "間隔", "mm") : num("angle", "角度（360 で 1 周を等分）", "°"),
    el("div", { class: "hint howto" }, "並べた部品は種の部品に「ロック」の合致でつながり、種を動かすとついてきます。"),
  );
}
$("#btn-apattern").onclick = () => patternStart("linear");
$("#btn-acpattern").onclick = () => patternStart("circular");

async function interferenceCheck() {
  let r;
  try { r = await rpc("asm.interference"); } catch (e) { toast(e.message, true); return; }
  app.interf = r.interferences; app.interfSel = 0;
  const p = $("#float-panel");
  const list = r.interferences.map((x, k) => el("tr", { class: "link", onclick: () => { app.interfSel = k; viewer.redraw(); } },
    el("td", {}, `${x.a} ↔ ${x.b}`), el("td", {}, `${fmt(x.volume)} mm³`)));
  fill(p, 
    el("h4", {}, "干渉チェック", el("button", { title: "閉じる", onclick: () => { p.hidden = true; app.interf = null; viewer.redraw(); } }, "×")),
    r.interferences.length ? el("table", { id: "interf-table" }, list) : el("div", { id: "interf-none" }, `干渉はありません（部品 ${r.checked} 個）`),
    el("div", { class: "hint" }, "体積は表示用メッシュの格子で数えた近似です。面が接しているだけは干渉に数えません。"),
    el("div", { class: "hint howto" }, "行をクリックで、その場所を赤い枠で示します。"));
  p.hidden = false; viewer.redraw();
}
$("#btn-interference").onclick = () => interferenceCheck();

/** 干渉している場所の枠（赤）。 */
export function drawInterference() {
  const I = app.interf; if (!I || !I.length || app.state?.kind !== "assembly") return;
  const x = I[app.interfSel || 0], [lo, hi] = x.bbox, ctx = $("#overlay").getContext("2d");
  const C = [0, 1, 2, 3, 4, 5, 6, 7].map((k) => [k & 1 ? hi[0] : lo[0], k & 2 ? hi[1] : lo[1], k & 4 ? hi[2] : lo[2]]).map((p) => viewer.project(p));
  if (C.some((p) => !p)) return;
  ctx.strokeStyle = "#d0342c"; ctx.lineWidth = 2;
  for (const [a, b] of [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]]) {
    ctx.beginPath(); ctx.moveTo(...C[a]); ctx.lineTo(...C[b]); ctx.stroke();
  }
}

$("#asm-add").addEventListener("submit", (e) => {
  e.preventDefault();
  const part = e.target.part.value;
  if (!part) { toast("先にパートを作るか、「ファイル…」で選んでください", true); return; }
  act("asm.add", { part });
});
$("#asm-add-file").onclick = async () => {
  const path = await pickPath("open", "", "部品として置くファイルのパス（.usda。STEP・STL なども取り込んで置けます）");
  if (path) await withProgress("開いています…", act("asm.add", { path }));
};


// ---------------------------------------------------------------- 動かしてみる（D70）
/** 合致が残している向きに、部品をドラッグで動かすモード（回転と直線。D111）。合致は解かず画面の中だけで動かすので軽い。やめると元の姿勢に戻る。 */
async function motionToggle() {
  if (asm.motion) asm.stopMotion();
  else {
    placeEnd(); asm.tool?.end();
    try {
      const n = await asm.startMotion();
      if (!n) { asm.motion = null; toast("動かせる部品がありません（同心や一致の合致で、動く向きを決めてください）", true); }
      else toast("動かしてみる: 部品をドラッグで、回すか滑らせます（軸のある部品は Alt を押しながらで別の動き。当たりは無視）。Esc かもう一度押すと元に戻ります");
    } catch (e) { toast(e.message, true); }
  }
  $("#btn-asm-motion").classList.toggle("on", !!asm.motion);
}
$("#btn-asm-motion").onclick = motionToggle;
