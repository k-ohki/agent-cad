// 写真の下絵（D181）の画面: 写真を並べて点を拾うパネルと、合わせた写真を 3D に敷くところ。
// 合わせる計算・重ねた絵・置き方は、どれも本体の側（photo.*）。ここは点と設定を集めて、返ってきた状態を描くだけ。
//
// 本体の画面とは、ツールバーの「写真」と、viewer.under（形の次に描くもの）、ui.refreshPhotos（状態が変わったとき）でつながる。
import { $, act, app, el, fill, pickPath, rpc, sameRef, toast, ui, viewer } from "./core.js";
import { ATTR } from "./scene.js";

const MOST = 4096;                        // 画面で使う写真の大きさ（GPU に置くので、これより大きければ縮める）
const FRONT = { plane: "Front" };
const pictures = new Map();               // CAD データ・写真・ファイル → { bitmap（読めるまで null）, tex }
let win = null;                           // 開いているパネル: { id, way, pins, points, at, view, over, busy }

const photos = () => (app.state?.kind === "part" && app.state.photos) || { list: [], points: [] };
const photo = (id = win?.id) => photos().list.find((p) => p.id === id);
const fixed = (v, n = 2) => String(+v.toFixed(n));

/** 写真の絵。まだなら読み始め、読めたら描き直す。 */
function picture(p) {
  const key = [app.doc, p.id, p.file].join("|"), known = pictures.get(key);
  if (known) return known;
  const made = { bitmap: null, tex: null };
  pictures.set(key, made);
  (async () => {
    const { mime, data } = await rpc("photo.data", { id: p.id });
    const blob = await (await fetch(`data:${mime};base64,${data}`)).blob();
    const most = Math.min(MOST, viewer.gl.getParameter(viewer.gl.MAX_TEXTURE_SIZE)), k = Math.min(1, most / Math.max(...p.size));
    made.bitmap = await createImageBitmap(blob, k < 1 ? { resizeWidth: Math.round(k * p.size[0]), resizeHeight: Math.round(k * p.size[1]), resizeQuality: "high" } : {});
    viewer.redraw(); drawImage();
  })().catch((e) => { made.error = e.message; toast(e.message, true); });
  return made;
}

// ---------------------------------------------------------------- 3D に敷く
const VS = `#version 300 es
in vec3 aPos; in vec3 aCol; uniform mat4 uMVP; out vec2 vP;
void main() { vP = aCol.xy; gl_Position = uMVP * vec4(aPos, 1.0); }`;
// vP は平面の座標。画素ごとに写真の位置を求めるので、斜めの写真もまっすぐに直る
const FS = `#version 300 es
precision highp float; in vec2 vP; uniform mat3 uMap; uniform float uAlpha; uniform sampler2D uPhoto; out vec4 o;
void main() {
  vec3 q = uMap * vec3(vP, 1.0); if (q.z <= 0.0) discard;
  vec2 t = q.xy / q.z; if (t.x < 0.0 || t.y < 0.0 || t.x > 1.0 || t.y > 1.0) discard;
  o = vec4(texture(uPhoto, t).rgb, uAlpha);
}`;

const corners = ({ area: [a, b, c, d], origin, x, y }) => [[a, b], [c, b], [a, d], [c, d]].map((q) => [q, [0, 1, 2].map((k) => origin[k] + q[0] * x[k] + q[1] * y[k])]);
const laid = () => photos().list.filter((p) => p.laid && p.underlay.shown && !p.missing);

function texture(p) {
  const pic = picture(p), gl = viewer.gl;
  if (pic.tex || !pic.bitmap) return pic.tex;
  pic.tex = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, pic.tex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, pic.bitmap); gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return pic.tex;
}

viewer.under = (mvp) => {
  const gl = viewer.gl;
  for (const p of laid()) {
    const tex = texture(p); if (!tex) continue;
    const prog = viewer.gpu.program(VS, FS), u = (n) => viewer._u(prog, n), [w, h] = p.size, m = p.laid.map;
    const points = corners(p.laid), own = { bufs: [] }, vao = gl.createVertexArray();
    gl.useProgram(prog); gl.uniformMatrix4fv(u("uMVP"), false, mvp); gl.uniform1f(u("uAlpha"), p.underlay.opacity);
    gl.uniformMatrix3fv(u("uMap"), false, [0, 1, 2].flatMap((c) => [m[0][c] / w, m[1][c] / h, m[2][c]]));     // 列優先
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, tex); gl.uniform1i(u("uPhoto"), 0);
    gl.bindVertexArray(vao);
    viewer._attr(ATTR.aPos, new Float32Array(points.flatMap((c) => c[1])), 3, own);
    viewer._attr(ATTR.aCol, new Float32Array(points.flatMap((c) => [...c[0], 0])), 3, own);
    gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.depthMask(true); gl.disable(gl.BLEND); gl.bindVertexArray(null); gl.bindTexture(gl.TEXTURE_2D, null);
    gl.deleteVertexArray(vao); own.bufs.forEach((b) => gl.deleteBuffer(b));
  }
};

/** 形が無いときの全体表示の範囲に入れる点。 */
ui.photoCorners = () => laid().flatMap((p) => corners(p.laid).map((c) => c[1]));

// ---------------------------------------------------------------- パネル
const root = () => $("#photo-panel");

function open() {
  if (win) { close(); return; }
  if (app.state?.kind !== "part") return;
  const box = el("div", { id: "photo-panel" },
    el("div", { class: "ph-head" }, el("b", {}, "写真"), el("div", { id: "ph-tabs" }), el("button", { id: "ph-add", title: "写真（JPEG・PNG）を付ける", onclick: add }, "＋ 追加"),
      el("span", { class: "spacer" }), el("button", { id: "ph-close", title: "閉じる (Esc)", onclick: close }, "×")),
    el("div", { class: "ph-body" }, el("canvas", { id: "ph-view" }), el("div", { id: "ph-side" })));
  $("#viewport").append(box);
  win = { id: null, way: "plane", at: 0, over: null };
  $("#btn-photo").classList.add("on");
  bindImage($("#ph-view"));
  new ResizeObserver(drawImage).observe($("#ph-view"));
  choose(photos().list[0]?.id);
  if (!photos().list.length) add();
}

function close() { root()?.remove(); win = null; $("#btn-photo").classList.remove("on"); }

/** 見せる写真を替える。打ちかけの点は、本体にある前の答えから始める。 */
function choose(id) {
  const p = photo(id);
  Object.assign(win, { id: p?.id ?? null, view: null, over: null });
  if (p?.fit) win.way = p.fit.by;
  const plane = p?.fit?.by === "plane" ? p.fit : null;
  win.pins = plane ? plane.points.map((q) => ({ px: [...q.px], at: [...q.at] })) : [];
  win.plane = p?.underlay?.plane ?? plane?.plane ?? FRONT; win.offset = p?.underlay?.offset ?? plane?.offset ?? 0;
  win.known = known(); win.points ??= photos().points.map((q) => ({ name: q.name, px: { ...q.px }, at: [...q.at] }));
  win.at = win.way === "plane" ? win.pins.length : 0;
  render();
}

async function add() {
  const path = await pickPath("open", "", "写真（JPEG・PNG）のパス", "png");
  if (!path || !win) return;
  const st = await act("photo.add", { path });
  if (st && win) choose(st.created[0]);
}

/** 状態が変わったとき（元に戻す・AI の操作なども）。 */
ui.refreshPhotos = (switching) => {
  if (switching || !app.state || app.state.kind !== "part") {
    if (win) close();
    for (const [key, p] of pictures) if (!key.startsWith(`${app.doc}|`)) { if (p.tex) viewer.gl.deleteTexture(p.tex); p.bitmap?.close(); pictures.delete(key); }
  }
  if (!win) return;
  // 答えが替わったら（合わせた・元に戻した・AI が合わせた）、点もそれに合わせる。替わっていなければ、打ちかけの点を残す
  if (win.known !== known()) win.points = null;
  if (!photo() || !win.points) { const { notes, view, id } = win; choose(photo() ? id : photos().list[0]?.id); if (win.id === id) win.view = view; win.notes = notes; }
  win.over = null; render();
};

const rows = () => (win.way === "plane" ? win.pins : win.points);
const known = () => JSON.stringify([photos().points, photo()?.fit]);
const pxOf = (row) => (win.way === "plane" ? row.px : row.px[win.id]);

/** 写真の点 px を、選んでいる行に入れる（最後の次なら、行を足す）。 */
function put(px) {
  const list = rows(), i = win.at;
  if (i >= list.length) list.push(win.way === "plane" ? { px, at: [null, null] } : { name: `P${freeNumber()}`, px: { [win.id]: px }, at: [null, null, null] });
  else if (win.way === "plane") list[i].px = px; else list[i].px[win.id] = px;
  // 続けて拾えるように、まだ拾っていない次の行へ
  const next = list.findIndex((r, k) => k > i && !pxOf(r));
  win.at = win.way === "plane" || next < 0 ? list.length : next;
  render();
  if (win.way === "plane") $(`#ph-row-${i} input`)?.focus();
}

function freeNumber() { let n = 1; while (win.points.some((p) => p.name === `P${n}`)) n++; return n; }

/** 空なら null、数でなければ NaN。 */
const number = (text) => (text.trim() === "" ? null : Number(text));

async function solve() {
  document.activeElement?.blur?.();
  if (win.way === "plane") {
    if (win.pins.some((q) => q.at.some((v) => v === null))) { toast("点の座標（横・縦）を入れてください", true); return; }
    await act("photo.align", { id: win.id, points: win.pins, plane: win.plane, offset: win.offset });
    return;
  }
  win.notes = null;
  const st = await act("photo.match", { points: win.points.filter((p) => Object.keys(p.px).length) });
  if (!st || !win) return;
  win.notes = st.warnings; render();
  if (!st.warnings.length) toast("写真を合わせました");
}

/** 下絵の置き方を変える。省いた設定は今のまま。 */
const lay = (change) => act("photo.underlay", { id: win.id, shown: photo().underlay?.shown ?? false, ...change });

function choices() {
  const known = (app.state.planes || []).map((p) => [p.ref, p.name]);
  if (app.pickedName) known.push([{ face: app.pickedName }, "選択した面"]);
  if (!known.some(([ref]) => sameRef(ref, win.plane))) known.push([win.plane, win.plane.face ? "面" : "平面"]);
  return known;
}

function render() {
  if (!win) return;
  const p = photo(), plane = win.way === "plane", st = photos();
  fill($("#ph-tabs"), ...st.list.map((q) => el("button", { class: q.id === win.id ? "on" : "", title: q.id, onclick: () => choose(q.id) }, q.name)));
  if (!p) { fill($("#ph-side"), el("div", { class: "hint" }, "「＋ 追加」で写真（JPEG・PNG）を付けます。")); drawImage(); return; }
  const aligned = p.fit?.by === win.way, single = p.fit?.by === "plane";
  const field = (value, set, title, id) => el("input", { type: "text", size: 5, id, title, value: value === null ? "" : fixed(value, 4), onchange: (e) => {
    const v = number(e.target.value);
    if (Number.isNaN(v)) { toast("数を入れてください", true); render(); return; }
    set(v);
  } });
  const line = (row, i) => {
    const found = plane ? null : st.points.find((q) => q.name === row.name)?.found, miss = found?.errors[win.id];
    const sure = found && Math.max(...found.deviation.map((d) => d ?? Infinity));
    return el("li", { id: `ph-row-${i}`, class: [i === win.at && "on", found?.doubtful && "bad"].filter(Boolean).join(" "), onclick: (e) => { if (e.target.tagName !== "BUTTON" && win.at !== i) { win.at = i; if (e.target.tagName === "INPUT") mark(); else render(); } } },
      el("b", { title: pxOf(row) ? `写真の (${pxOf(row).map((v) => fixed(v, 0)).join(", ")})` : "この写真では、まだ拾っていません" }, `${i + 1}${pxOf(row) ? "" : "?"}`),
      plane ? null : el("input", { type: "text", size: 5, value: row.name, title: "点の名前", onchange: (e) => { row.name = e.target.value.trim() || row.name; render(); } }),
      ...row.at.map((v, k) => field(v, (to) => { row.at[k] = to; }, plane ? ["横", "縦"][k] : `${"XYZ"[k]}（分からなければ空）`)),
      el("button", { title: "この点を消す", onclick: () => { rows().splice(i, 1); win.at = rows().length; render(); } }, "×"),
      found ? el("div", { class: "tag" }, `(${found.at.map((v) => fixed(v, 1)).join(", ")}) ± ${Number.isFinite(sure) ? fixed(sure, 1) : "？"}${miss === undefined ? "" : `・差 ${fixed(miss, 1)} px`}`) : null);
  };
  const few = plane ? win.pins.length !== 2 && win.pins.length < 4 : win.points.length < 4;
  fill($("#ph-side"),
    el("div", { class: "ph-way" }, ...[["plane", "平面に合わせる"], ["camera", "写真どうしで"]].map(([v, t]) =>
      el("button", { "data-way": v, class: win.way === v ? "on" : "", onclick: () => { win.way = v; win.at = v === "plane" ? win.pins.length : 0; win.notes = null; render(); } }, t))),
    el("div", { class: "hint howto" }, plane ? "平面の上の点をクリックして、座標を入れます。正面から撮った写真は 2 点、斜めの写真は 4 点（長方形の角など）。寸法が分からなければ、比だけでも形は合います。"
      : "どの写真にも写っている同じ点を、写真ごとにクリックします（8 点以上。奥行きの違う点も）。座標は、分かっているものだけ入れます。原点にする点 0・0・0、距離の分かっている点、同じ平面の上の点があれば十分です。"),
    el("div", { class: "param" }, el("label", {}, "平面"), el("div", { class: "row" }, el("select", { id: "ph-plane", onchange: (e) => { win.plane = JSON.parse(e.target.value); if (p.fit && !plane) lay({ plane: win.plane }); } },
      ...choices().map(([ref, name]) => el("option", { value: JSON.stringify(ref), selected: sameRef(ref, win.plane) }, name))),
      el("span", { class: "unit" }, "から"), field(win.offset, (v) => { win.offset = v ?? 0; if (p.fit && !plane) lay({ offset: win.offset }); }, "平面から離す距離（法線の向き）", "ph-offset"), el("span", { class: "unit" }, "mm"))),
    el("ul", { class: "facelist ph-points" }, ...rows().map(line)),
    plane ? null : el("button", { onclick: () => { win.at = rows().length; render(); toast("写真の上で、新しい点をクリックしてください"); } }, "＋ 新しい点"),
    el("div", { class: "btns" }, el("button", { id: "ph-solve", class: "primary", disabled: few, onclick: solve }, "合わせる"),
      el("button", { title: "この写真をパートから外す（元に戻せます）", onclick: () => act("photo.delete", { id: p.id }) }, "写真を外す")),
    !plane && aligned && st.error !== null ? el("div", { id: "ph-error" }, `ずれ（平均）: ${fixed(st.error, 1)} px`) : null,
    ...(win.notes ?? []).map((t) => el("div", { class: "tag err" }, t)),
    p.missing ? el("div", { class: "tag err" }, `写真のファイルが見つかりません: ${p.file}`) : null,
    p.error ? el("div", { class: "tag err" }, p.error) : null,
    p.fit ? el("div", { class: "ph-lay" },
      el("label", { class: "chk" }, el("input", { type: "checkbox", id: "ph-shown", checked: !!p.underlay?.shown, onchange: (e) => lay({ shown: e.target.checked, ...(single ? {} : { plane: win.plane, offset: win.offset }) }) }), "3D に下絵を出す"),
      el("label", {}, "濃さ ", el("input", { type: "range", id: "ph-opacity", min: 0.1, max: 1, step: 0.05, value: p.underlay?.opacity ?? 0.6, onchange: (e) => lay({ opacity: Number(e.target.value) }) })),
      el("label", { class: "chk" }, el("input", { type: "checkbox", id: "ph-over", checked: !!win.over, onchange: (e) => overlay(e.target.checked) }), "形を写真に重ねて見る"),
      el("div", { class: "hint howto" }, "下絵が正しいのは、選んだ平面の上だけです。手前や奥にあるものは、ずれて見えます。")) : null);
  drawImage();
}

/** 選んでいる行の印だけを替える（入力の途中で作り直すと、打っている欄が消える）。 */
function mark() { rows().forEach((_, i) => $(`#ph-row-${i}`)?.classList.toggle("on", i === win.at)); drawImage(); }

/** 作った形を写真に重ねた絵を、本体に作ってもらう。 */
async function overlay(on) {
  win.over = null;
  if (on) {
    const id = win.id;
    try {
      const r = await rpc("photo.look", { id, model: app.doc, grid: false, marks: false, size: 1500 });
      const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${r.png}`)).blob());
      if (win?.id === id) win.over = bitmap;
    } catch (e) { toast(e.message, true); }
  }
  if (win) render();
}

// ---------------------------------------------------------------- 写真の絵
/** 写真の画素 → パネルの画素。 */
function fit(c, p) {
  if (!win.view) { const k = Math.min(c.clientWidth / p.size[0], c.clientHeight / p.size[1]); win.view = { k, x: (c.clientWidth - k * p.size[0]) / 2, y: (c.clientHeight - k * p.size[1]) / 2 }; }
  return win.view;
}

function drawImage() {
  const c = win && $("#ph-view"), p = c && photo(); if (!c) return;
  const r = window.devicePixelRatio || 1, ctx = c.getContext("2d");
  c.width = Math.round(c.clientWidth * r); c.height = Math.round(c.clientHeight * r);
  if (!p || !c.width || !c.height) return;
  const { k, x, y } = fit(c, p), pic = win.over ?? (p.missing ? null : picture(p).bitmap);
  ctx.setTransform(r, 0, 0, r, 0, 0);
  ctx.imageSmoothingEnabled = k < 3;
  if (pic) ctx.drawImage(pic, x, y, k * p.size[0], k * p.size[1]);
  ctx.font = "bold 12px sans-serif"; ctx.textBaseline = "top";
  rows().forEach((row, i) => {
    const px = pxOf(row); if (!px) return;
    const [a, b] = [x + k * px[0], y + k * px[1]];
    for (const [w, color] of [[3.5, "#fff"], [1.5, i === win.at ? "#e0701a" : "#d6249f"]]) {
      ctx.lineWidth = w; ctx.strokeStyle = color; ctx.beginPath();
      for (const [u, v] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { ctx.moveTo(a + 3 * u, b + 3 * v); ctx.lineTo(a + 10 * u, b + 10 * v); }
      ctx.stroke();
    }
    ctx.lineWidth = 3; ctx.strokeStyle = "#fff"; ctx.strokeText(i + 1, a + 7, b + 5); ctx.fillStyle = i === win.at ? "#e0701a" : "#d6249f"; ctx.fillText(i + 1, a + 7, b + 5);
  });
}

function bindImage(c) {
  let drag = null;
  c.addEventListener("wheel", (e) => {
    e.preventDefault(); if (!win.view) return;
    const v = win.view, k = Math.min(40, Math.max(0.02, v.k * Math.exp(-e.deltaY * 0.0015))), s = k / v.k;
    win.view = { k, x: e.offsetX - s * (e.offsetX - v.x), y: e.offsetY - s * (e.offsetY - v.y) }; drawImage();
  }, { passive: false });
  c.addEventListener("pointerdown", (e) => { if (win.view) { drag = { x: e.offsetX, y: e.offsetY, from: { ...win.view }, moved: false, button: e.button }; c.setPointerCapture(e.pointerId); } });
  c.addEventListener("pointermove", (e) => {
    if (!drag) return;
    const dx = e.offsetX - drag.x, dy = e.offsetY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true; win.view = { ...drag.from, x: drag.from.x + dx, y: drag.from.y + dy }; drawImage();
  });
  c.addEventListener("pointerup", (e) => {
    const d = drag; drag = null;
    const p = photo(); if (!d || d.moved || d.button !== 0 || !p) return;
    const v = win.view, px = [(e.offsetX - v.x) / v.k, (e.offsetY - v.y) / v.k];
    if (px[0] >= 0 && px[1] >= 0 && px[0] <= p.size[0] && px[1] <= p.size[1]) put(px.map((t) => +t.toFixed(1)));
  });
  c.addEventListener("contextmenu", (e) => e.preventDefault());
}

$("#btn-photo").onclick = open;
// 入力欄の中でも閉じないように、欄にいるときの Esc は欄から出るだけ
window.addEventListener("keydown", (e) => {
  if (!win || e.key !== "Escape" || $(".modal-back")) return;
  e.stopImmediatePropagation(); e.preventDefault();
  if (root().contains(document.activeElement) && document.activeElement.tagName === "INPUT") document.activeElement.blur(); else close();
}, true);
