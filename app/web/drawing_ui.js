// 図面の画面（D60）: 左の一覧（シート・ビュー・寸法）、右のパネル（シート / ビュー / 寸法の設定）、図面のタブのボタン、PDF・DXF の書き出し。
import { LINE_STYLES, currentTab, setTab } from "./toolbar.js";
import { DrawingEditor } from "./drawing.js";
import { $, act, app, askText, el, fill, pickPath, rpc, rpcRaw, sketch, toast, ui, viewer } from "./core.js";
import { measureEnd } from "./evaluate.js";
import { renderSketchProps, renderSketchTools, sketchStatus } from "./sketch_ui.js";
import { docTitle, presentDoc } from "./windows.js";

export const drawing = new DrawingEditor($("#sheet"), {
  rpc: (method, params) => act(method, params),
  onSelect: () => { renderDrawingTree(); renderDrawingProps(); },
  onTool: (t) => { $("#btn-drw-dim").classList.toggle("on", t === "dim"); $("#btn-drw-proj").classList.toggle("on", t === "project");
    for (const k of ["note", "leader", "section", "detail"]) $(`#btn-drw-${k}`).classList.toggle("on", t === k);
    for (const k of ["note", "leader"]) $(`#btn-draft-${k}`).classList.toggle("on", t === k);
    if (t !== "select" && sketch.flat && sketch.tool !== "select") sketch.setTool("select"); },
  ask: (message) => askText(message, ""),
  status: (t) => { $("#status-pick").textContent = t; },
  toast,
});

export function renderDrawing(st, switching) {
  measureEnd(); $("#float-panel").hidden = true; $("#confirm-corner").hidden = true;
  if (switching || !["draft", "drawing"].includes(currentTab())) setTab(st.model.doc ? "drawing" : "draft");
  app.mesh = null;
  docTitle(st);
  $("#btn-undo").disabled = !st.undo; $("#btn-undo").title = st.undo ? `元に戻す: ${st.undo} (Ctrl+Z)` : "元に戻す";
  $("#btn-redo").disabled = !st.redo; $("#btn-redo").title = st.redo ? `やり直し: ${st.redo} (Ctrl+Y)` : "やり直し";
  $("#kernel").textContent = `カーネル: ${st.kernel}`;
  if (switching) { drawing.sel = null; drawing.setTool("select"); }
  drawing.set(st, { fit: switching });
  setDrafting(currentTab() === "draft");
  $("#status-info").textContent = `${st.sheet.size} ${st.sheet.landscape ? "横" : "縦"} / 縮尺 ${st.sheet.scale_text} ${st.model.doc ? `/ モデル: ${st.model.name ?? "（開かれていません）"}` : ""}`;
  for (const k of ["std", "view", "section", "detail", "dim"]) $(`#btn-drw-${k}`).disabled = !st.model.doc;      // 白紙の図面
  $("#btn-drw-proj").disabled = !drawing.view(drawing.sel);
  renderDrawingTree(); renderDrawingProps();
}

// ---------------------------------------------------------------- 用紙に描く（D115）
const modelPicker = sketch.model;                  // 3D のモデルの選択（図面では使わない）

/** 「作図」のタブの間は、スケッチの編集器を用紙の上で動かす。図面でなくなるときも、ここで元に戻す。 */
export function setDrafting(on) {
  if (!on && !sketch.flat) return;
  const v = on ? drawing.paper : viewer;
  if (sketch.v !== v) { sketch.set(null); sketch.v = v; }
  sketch.flat = on; sketch.model = on ? null : modelPicker;
  drawing.draft = on ? sketch : null;
  document.body.classList.toggle("drafting", on);
  sketch.ext = [];
  if (on) sketch.modelGeoFn = viewSnaps;
  sketch.set(on ? app.state.sketch : null);
  sketch.draw();                                   // 終えたときは、重ねた線を消す
  renderSketchTools();
  if (on) sketchStatus();
}

/** ビューの端点・中点・中心を、作図のスナップ先にする。 */
function viewSnaps() {
  const { views, draft: { origin, k } } = app.state;
  const at = (v, p) => [(v.x + p[0] - origin[0]) / k, (v.y + p[1] - origin[1]) / k, 0];
  return { edges: [], snaps: views.flatMap((v) => v.snaps.map((s) => ({ src: `${v.id}/${s.src}`, kind: s.kind, w: at(v, s.p) }))) };
}

document.querySelector("#cm-tabs").addEventListener("click", () => {
  if (app.state?.kind !== "drawing") return;
  drawing.sel = null; drawing.setTool("select");
  setDrafting(currentTab() === "draft");
  drawing.draw(); renderDrawingTree(); renderDrawingProps();
});

const selected = () => [...sketch.sel].filter((id) => sketch.E[id] && !["point", "text", "hatch"].includes(sketch.E[id].type));
$("#draft-style").onchange = (e) => {
  const style = e.target.value, ids = selected();
  e.target.blur();
  if (!ids.length) { sketch.opt.style = style; return; }
  if (style === "construction") act("sketch.construction", { ids, value: true });
  else act("sketch.style", { ids, style });
};

/** 作図の右のパネル。シート・注記の設定を出したら true（要素を選んでいるときは、スケッチと同じパネル）。 */
ui.renderDraftProps = () => {
  const e = sketch.E[selected()[0]];
  $("#draft-style").value = e ? (e.construction ? "construction" : e.style || "visible") : sketch.opt.style || "visible";
  if (sketch.sel.size && !drawing.sel) return false;
  renderDrawingProps();
  return true;
};

/** 選んだ寸法・ハッチングの設定。 */
ui.draftSelection = ([id, more]) => {
  if (more) return [];
  const c = sketch.sk.constraints.find((x) => x.id === id), h = sketch.E[id];
  if (c?.look) return [el("div", { class: c.driven ? "tag" : "tag howto" }, c.driven ? "参照寸法: ほかの寸法・拘束で決まる長さを示します（値は変えられません）" : "数字をダブルクリックで値を変更、ドラッグで移動"), ...markProps(id, c.mark || {})];
  if (h?.type === "hatch") return [
    numberParam("hatch-angle", "向き（°）", h.angle, (angle) => act("sketch.hatch", { id, angle })),
    numberParam("hatch-pitch", "間隔（用紙の mm）", h.pitch, (pitch) => act("sketch.hatch", { id, pitch })),
    h.segs.length ? null : el("div", { class: "err" }, "塗る領域がなくなりました（線のすき間を閉じるか、消して付け直してください）")];
  return [];
};

function textParam(id, label, value, onpick, attrs = {}) {
  const input = el("input", { type: "text", id, value, size: 14, ...attrs });
  input.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) input.blur(); });
  input.addEventListener("change", () => onpick(input.value));
  return el("div", { class: "param" }, el("label", {}, label), el("div", { class: "row" }, input));
}

/** 寸法の値の前後の文字と公差。 */
function markProps(id, mark) {
  const set = (p) => act("drw.dim_text", { id, ...p });
  const signed = (v) => (v > 0 ? `+${v}` : `${v}`);
  const [upper, lower] = mark.tolerance || [];
  const shown = !mark.tolerance ? "" : upper === -lower ? `±${upper}` : `${signed(upper)} ${signed(lower)}`;
  const tolerance = (text) => {
    const s = text.replace(/[−ー]/g, "-").replace(/＋/g, "+").trim();
    if (!s) { set({ tolerance: [] }); return; }
    const both = s.startsWith("±") ? [Number(s.slice(1)), -Number(s.slice(1))] : s.split(/[\s,/]+/).map(Number);
    if (both.length !== 2 || both.some(Number.isNaN)) { toast("公差は ±0.1 か「+0.1 -0.2」のように入れてください", true); return; }
    set({ tolerance: [Math.max(...both), Math.min(...both)] });
  };
  return [
    textParam("dim-prefix", "値の前の文字", mark.prefix || "", (prefix) => set({ prefix }), { list: "dim-prefixes", placeholder: "Ø、4×、M など" }),
    el("datalist", { id: "dim-prefixes" }, ["Ø", "R", "□", "C", "M", "2×", "4×"].map((v) => el("option", { value: v }))),
    textParam("dim-suffix", "値の後の文字", mark.suffix || "", (suffix) => set({ suffix }), { placeholder: " H7 など" }),
    textParam("dim-tolerance", "公差", shown, tolerance, { placeholder: "±0.1 か +0.1 -0.2" }),
  ];
}

function select(id) { drawing.sel = id; if (id) sketch.sel.clear(); drawing.draw(); renderDrawingTree(); renderDrawingProps(); }

function renderDrawingTree() {
  const st = app.state; if (st?.kind !== "drawing") return;
  $("#btn-drw-proj").disabled = !drawing.view(drawing.sel);
  const row = (id, ico, name, title) => el("li", { class: `item${drawing.sel === id ? " selected" : ""}`, "data-id": id ?? "sheet", title,
    onclick: () => select(id) }, el("span", { class: "ico" }, ico), el("span", { class: "name" }, name));
  fill($("#drw-tree"),
    row(null, "▭", `シート（${st.sheet.size}、${st.sheet.scale_text}）`, "用紙・縮尺・名称"),
    st.views.map((v) => row(v.id, "◫", `${v.label}${v.scale_text ? `（${v.scale_text}）` : ""}`, v.detail ? "詳細図" : v.section ? "断面図" : v.parent ? `${v.parent} の投影図` : "モデルビュー")),
    st.dims.map((d) => d.kind === "note" ? row(d.id, "A", `注記 ${d.text}`, "注記")
      : row(d.id, "↔", `寸法 ${d.text}${d.dangling ? "（参照切れ）" : ""}`, "寸法")));
}

function numberParam(id, label, value, onpick) {
  const input = el("input", { type: "number", id, value: Math.round(value * 1000) / 1000, step: "any" });
  input.addEventListener("change", () => { if (input.value !== "") onpick(Number(input.value)); });
  return el("div", { class: "param" }, el("label", {}, label), el("div", { class: "row" }, input));
}

/** 断面図の設定: 切る位置・ハッチングの間隔・切らない部品（アセンブリの図面だけ）。 */
function sectionProps(st, v) {
  const set = (p) => act("drw.view_set", { id: v.id, ...p });
  const uncut = new Set(v.section.uncut);
  return [
    numberParam("drw-cut-plane", "切る位置（mm。見る側が +）", v.section.plane, (plane) => set({ plane })),
    numberParam("drw-cut-hatch", "ハッチングの間隔（用紙の mm、0 = なし）", v.section.hatch, (hatch) => set({ hatch })),
    st.components.length ? el("details", { id: "drw-uncut", open: uncut.size > 0 },
      el("summary", {}, `切らない部品（${uncut.size}）`),
      st.components.map((c) => el("label", { class: "chk" }, el("input", { type: "checkbox", checked: uncut.has(c),
        onchange: (e) => { if (e.target.checked) uncut.add(c); else uncut.delete(c); set({ uncut: [...uncut] }); } }), c))) : null,
  ];
}

function renderDrawingProps() {
  const st = app.state; if (st?.kind !== "drawing") return;
  if (sketch.flat && sketch.sel.size && !drawing.sel) { renderSketchProps(); return; }
  const box = $("#prop"), v = drawing.view(drawing.sel), d = drawing.dim(drawing.sel);
  const scaleSelect = (id, value, onpick) => {
    const std = st.scales.includes(value);
    const s = el("select", { id, onchange: async (e) => {
      let val = e.target.value;
      if (val === "custom") { val = await askText("縮尺（例 1:3、3:2）", value || "1:1"); if (!val) { renderDrawingProps(); return; } }
      onpick(val);
    } }, st.scales.map((x) => el("option", { value: x, selected: x === value }, x)),
    !std && value ? el("option", { value, selected: true }, value) : null, el("option", { value: "custom" }, "カスタム…"));
    return s;
  };
  if (v) {
    $("#prop-title").textContent = `ビュー: ${v.label}`;
    fill(box,
      el("div", { class: "param" }, el("label", {}, "縮尺"),
        el("label", { class: "chk" }, el("input", { type: "checkbox", id: "drw-view-sheet-scale", checked: !v.scale,
          onchange: (e) => act("drw.view_set", { id: v.id, scale: e.target.checked ? null : st.sheet.scale }) }), "シートの縮尺を使用"),
        v.scale ? scaleSelect("drw-view-scale", v.scale_text, (val) => act("drw.view_set", { id: v.id, scale: val })) : null),
      el("label", { class: "chk" }, el("input", { type: "checkbox", id: "drw-view-hidden", checked: v.hidden,
        onchange: (e) => act("drw.view_set", { id: v.id, hidden: e.target.checked }) }), "隠線を表示"),
      el("label", { class: "chk" }, el("input", { type: "checkbox", id: "drw-view-centers", checked: v.centers,
        onchange: (e) => act("drw.view_set", { id: v.id, centers: e.target.checked }) }), "中心線・中心マーク"),
      v.section && !v.detail ? sectionProps(st, v) : null,
      v.detail ? numberParam("drw-detail-r", "円の半径（モデルの mm）", v.detail.r, (radius) => act("drw.view_set", { id: v.id, radius })) : null,
      el("div", { class: v.parent && v.side ? "tag" : "tag howto" }, v.parent && v.side ? "投影図: 親のビューとそろう方向にだけ動きます" : "ドラッグで移動できます"),
      el("div", { class: "btns" },
        el("button", { onclick: () => { drawing.setTool("project"); } }, "このビューから投影図"),
        el("button", { onclick: () => act("drw.delete", { ids: [v.id] }) }, "ビューを削除")));
    return;
  }
  if (d?.kind === "note") {
    $("#prop-title").textContent = `注記: ${d.text}`;
    const text = el("textarea", { id: "drw-note-text", rows: 2, cols: 18 });
    text.value = d.text;
    text.title = "Enter で確定、Shift+Enter で改行";
    text.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); text.blur(); } });
    text.addEventListener("change", () => { if (text.value.trim()) act("drw.note_set", { id: d.id, text: text.value }); });
    const size = el("input", { type: "number", id: "drw-note-h", value: d.h ?? 3.5, min: 0.5, max: 50, step: 0.5 });
    size.addEventListener("change", () => act("drw.note_set", { id: d.id, h: Number(size.value) }));
    fill(box,
      el("div", { class: "param" }, el("label", {}, "文字"), el("div", { class: "row" }, text)),
      el("div", { class: "param" }, el("label", {}, "文字の高さ（mm）"), el("div", { class: "row" }, size)),
      el("div", { class: "tag howto" }, `ドラッグで移動。${d.leader ? "引出線の先（四角）もドラッグで動かせます。" : ""}${d.view ? "ビューを動かすと一緒に動きます" : ""}`),
      el("div", { class: "btns" }, el("button", { onclick: () => act("drw.delete", { ids: [d.id] }) }, "注記を削除")));
    return;
  }
  if (d) {
    $("#prop-title").textContent = `寸法: ${d.text}`;
    fill(box,
      el("div", { class: d.dangling ? "tag" : "tag howto" }, d.dangling ? "相手のエッジが見つかりません（モデルが変わりました）。消して付け直してください"
        : "値はモデルから決まります（モデルを変えると追従します）。文字をドラッグで移動"),
      ...markProps(d.id, d.mark),
      el("div", { class: "btns" }, el("button", { onclick: () => act("drw.delete", { ids: [d.id] }) }, "寸法を削除")));
    return;
  }
  $("#prop-title").textContent = "シート";
  const title = el("input", { type: "text", id: "drw-title", value: st.sheet.title, placeholder: st.name, size: 18 });
  title.addEventListener("change", () => act("drw.sheet", { title: title.value }));
  const block = (key, label) => textParam(`drw-${key}`, label, st.sheet.block[key], (v) => act("drw.sheet", { [key]: v }));
  fill(box,
    el("div", { class: "param" }, el("label", {}, "縮尺"), scaleSelect("drw-scale", st.sheet.scale_text, (val) => act("drw.sheet", { scale: val }))),
    el("div", { class: "param" }, el("label", {}, "用紙"), el("div", { class: "row" },
      el("select", { id: "drw-size", onchange: (e) => act("drw.sheet", { size: e.target.value }) },
        st.sizes.map((x) => el("option", { value: x, selected: x === st.sheet.size }, x))),
      el("select", { id: "drw-landscape", onchange: (e) => act("drw.sheet", { landscape: e.target.value === "1" }) },
        el("option", { value: "1", selected: st.sheet.landscape }, "横"), el("option", { value: "0", selected: !st.sheet.landscape }, "縦")))),
    el("div", { class: "param" }, el("label", {}, "名称（表題欄）"), el("div", { class: "row" }, title)),
    block("number", "図番"), block("material", "材質"), block("author", "作成者"),
    el("label", { class: "chk" }, el("input", { type: "checkbox", id: "drw-draft-centers", checked: st.draft.centers,
      onchange: (e) => act("drw.sheet", { centers: e.target.checked }) }), "描いた円に中心マークを付ける"),
    st.model.doc ? el("div", { class: "tag" }, `モデル: ${st.model.name ?? "開かれていません"} / 投影法: 第三角法`) : null,
    st.error ? el("div", { class: "err" }, st.error) : null,
    sketch.flat ? el("div", { class: "hint howto" }, "実寸の mm で描きます（用紙には縮尺を掛けて出ます）。線を描いている途中に数字を打つと、その長さになります。"
      + " 寸法は D: 要素をクリック → 置く位置をクリック → 値。値を直すと形が変わり、付けた水平・垂直などの関係は保たれます。"
      + " 要素を選ぶと、線の種類・拘束の設定が出ます。") : el("div", { class: "hint howto" }, "ビューはドラッグで移動、ホイールで拡大・縮小、右ドラッグ（か何もない所のドラッグ）で画面を移動。"
      + " ビューや寸法をクリックすると、ここに設定が出ます。モデル（パート・アセンブリ）を変えると図面も追従します。"));
}

// ---------------------------------------------------------------- 図面のタブ
$("#btn-drw-std").onclick = () => act("drw.view_add", { standard: true });
$("#btn-drw-view").onclick = (e) => { e.stopPropagation(); const m = $("#drw-view-menu"); m.hidden = !m.hidden; };
document.addEventListener("click", () => { $("#drw-view-menu").hidden = true; });
document.querySelectorAll("#drw-view-menu [data-orient]").forEach((b) => (b.onclick = () =>
  drawing.setTool("place", { orient: b.dataset.orient, label: b.textContent })));
$("#btn-drw-proj").onclick = () => {
  if (!drawing.view(drawing.sel)) { toast("投影図の元にするビューを選んでください", true); return; }
  drawing.setTool(drawing.tool === "project" ? "select" : "project");
};
$("#btn-drw-dim").onclick = () => drawing.setTool(drawing.tool === "dim" ? "select" : "dim");
for (const k of ["section", "detail"]) $(`#btn-drw-${k}`).onclick = () => drawing.setTool(drawing.tool === k ? "select" : k);
for (const k of ["note", "leader"]) for (const tab of ["drw", "draft"]) {
  $(`#btn-${tab}-${k}`).onclick = () => drawing.setTool(drawing.tool === k ? "select" : k);
}
$("#btn-drw-fit").onclick = () => drawing.fit();

async function exportDrawing(format, scale) {
  const st = app.state; if (st?.kind !== "drawing") return;
  const hint = (st.path ? st.path.replace(/\.usda$/i, "") : st.name) + "." + format;
  const path = await pickPath("save", hint, `書き出し先のパス（拡張子 .${format} は自動で付きます）`, format);
  if (!path) return;
  try {
    const r = await rpc("drw.export", { format, path, scale });
    toast(`書き出しました: ${r.path}`);
  } catch (e) { toast(e.message, true); }
}
$("#btn-drw-pdf").onclick = () => exportDrawing("pdf", "sheet");
$("#btn-drw-dxf").onclick = () => exportDrawing("dxf", "sheet");
$("#btn-drw-dxf-real").onclick = () => exportDrawing("dxf", "model");

/** 新規 → 図面: 今のパートかアセンブリ（図面を開いているときは、開いているパートが 1 つならそれ）の図面を作る。 */
$("#btn-newdrw").onclick = async () => {
  let model = ["part", "assembly"].includes(app.state?.kind) ? app.doc : null;
  if (!model) {
    const parts = (await rpcRaw("doc.list")).filter((d) => d.kind === "part");
    if (parts.length === 1) model = parts[0].doc;
    else if (!parts.length) { $("#btn-newblank").onclick(); return; }
    else { toast("図面にするパートかアセンブリを開いて（または切り替えて）から、新規 → 図面 を選んでください", true); return; }
  }
  if (app.state?.sketch) { try { await rpc("sketch.end"); } catch { /* 閉じていてもよい */ } }
  try { await presentDoc(await rpcRaw("drw.new", { model })); } catch (e) { toast(e.message, true); }
};

/** 新規 → 図面（白紙）: モデルの無い、用紙に直接描く図面。 */
$("#btn-newblank").onclick = async () => {
  if (app.state?.sketch) { try { await rpc("sketch.end"); } catch { /* 閉じていてもよい */ } }
  try { await presentDoc(await rpcRaw("drw.new")); } catch (e) { toast(e.message, true); }
};

/** 図面のときのキー。処理したら true。 */
export function drawingKey(e) {
  const key = e.key.toLowerCase();
  if (key === "f" && !e.ctrlKey && !e.metaKey) { drawing.fit(); return true; }
  if (e.key === "Escape" && (!sketch.flat || drawing.tool !== "select" || drawing.sel)) { drawing.cancel(); return true; }
  if ((e.key === "Delete" || e.key === "Backspace") && drawing.sel) { act("drw.delete", { ids: [drawing.sel] }); return true; }
  if (sketch.flat && ui.sketchKey(e)) return true;
  if (key === "d" && !e.ctrlKey && !e.metaKey) { drawing.setTool("dim"); return true; }
  return false;
}
