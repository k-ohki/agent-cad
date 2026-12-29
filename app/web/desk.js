// 1 つのウィンドウの中に、CAD データごとの小窓を並べる（D163）。小窓の中身は、いつもの画面（index.html）の iframe。
//
// どの iframe も、この画面いっぱいに広げて重ね、要る所だけを切り抜いて見せる（clip-path。切り抜いた外はマウスも通り抜ける）:
//   - 自分の小窓の中身（inner.js が、CAD データの画面をそこへ寄せる）
//   - 手前の小窓だけは、上のメニューも。メニューの場所はどの小窓も同じなので、1 つのメニューが手前の CAD データに合わせて替わるように見える
//   - メニューやダイアログが開いている間は、切り抜かない。小窓の端でメニューが切れない
// CAD データの無い iframe（home）が 1 つあり、小窓が無いときのメニューと、プラグインのパネル（AI）を受け持つ。
// 描画（gpu.js）はすべての小窓で分け合う。
import { Gpu } from "./gpu.js";
import { sharer } from "./share.js";

const $ = (s) => document.querySelector(s);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v !== null && v !== false) e.setAttribute(k, v === true ? "" : v);
  }
  e.append(...kids);
  return e;
};
async function rpc(method, params = {}) {
  const res = await fetch("/rpc", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: 1, method, params: { ...params, _client: "desk" } }) });
  const j = await res.json();
  if (j.error) throw new Error(j.error.message);
  return j.result;
}

const STRIP = 31, TITLE = 26, EDGE = 4, DOCK = 380, LEAST = [420, 260];
const COLORS = ["#2f6fde", "#e0663a", "#5d9b4f", "#7a55a6", "#c99a1e", "#3aa6a0"];     // アセンブリごとの印
const KIND = { part: "▰", assembly: "◫", drawing: "▤" };
const svg = (d) => `<svg viewBox="0 0 16 16"><path d="${d}"/></svg>`;
const ICONS = {
  cascade: svg("M2 2h8v7H2zM6 9v5h8V7h-4"), rows: svg("M2 2h12v5H2zM2 9h12v5H2z"), columns: svg("M2 2h5v12H2zM9 2h5v12H9z"),
  min: svg("M3 12h10"), max: svg("M3 3h10v10H3zM3 5h10"), restore: svg("M2 6h8v8H2zM5 6V2h9v8h-4"), close: svg("M4 4l8 8M12 4l-8 8"),
};
const iconButton = (name, title, onclick) => { const b = el("button", { title, "data-do": name, onclick }); b.innerHTML = ICONS[name]; return b; };

// ---------------------------------------------------------------- 状態
/** 小窓 { doc, frame（iframe）, box（枠）, rect（枠の場所 [x, y, w, h]。置き場所の左上から）, min, screen（inner.js の口）, popup }。後ろのものほど手前。 */
let wins = [];
let maximized = true;                    // 最大化しているか。一般的な 3D CAD と同じで、どの小窓にも同時に効く
let docs = [];                           // 開いている CAD データ（doc.list）
const order = [];                        // 開いた順（タブの並び）
const outside = new Map();               // 別のウィンドウに出した CAD データ → そのウィンドウ（デスクトップ版では null）
const home = { doc: null, frame: null, screen: null, popup: false, dock: false };
const gpu = new Gpu(document.createElement("canvas"), { shared: true });

const front = () => wins.findLast((w) => !w.min) || null;
const find = (doc) => wins.find((w) => w.doc === doc);
const byFrame = (frame) => (frame === home.frame ? home : wins.find((w) => w.frame === frame));
const info = (doc) => docs.find((d) => d.doc === doc) || { doc, name: "…", kind: "part", uses: [] };

/** 小窓を置く場所 [x, y, w, h]（画面の座標）。 */
function area() {
  const top = (front()?.screen || home.screen)?.toolbarHeight() || 0;
  return [0, top + STRIP, Math.max(200, innerWidth - (home.dock ? DOCK : 0)), Math.max(100, innerHeight - top - STRIP)];
}

// ---------------------------------------------------------------- 並べる
/** 四角 [x, y, w, h] の中だけを見せる clip-path。 */
const clip = (rects) => `path("${rects.map(([x, y, w, h]) => `M${x} ${y}h${w}v${h}h${-w}Z`).join("")}")`;
const cross = ([x, y, w, h], [X, Y, W, H]) => {
  const l = Math.max(x, X), t = Math.max(y, Y);
  return [l, t, Math.max(0, Math.min(x + w, X + W) - l), Math.max(0, Math.min(y + h, Y + H) - t)];
};

function layout() {
  const A = area(), top = front(), bar = [0, 0, innerWidth, A[1] - STRIP];
  $("#strip").style.top = `${bar[3]}px`;
  Object.assign($("#area").style, { top: `${A[1]}px`, width: `${A[2]}px`, height: `${A[3]}px` });
  $("#empty").hidden = wins.length > 0;
  wins.forEach((w, i) => {
    const on = w === top, shown = !w.min && (!maximized || on);
    const [x, y, W, H] = [w.rect[0] + A[0], w.rect[1] + A[1], w.rect[2], w.rect[3]];
    w.box.hidden = !shown || maximized;
    w.box.classList.toggle("on", on);
    Object.assign(w.box.style, { left: `${x}px`, top: `${y}px`, width: `${W}px`, height: `${H}px`, zIndex: 10 + 2 * i,
      clipPath: `inset(-20px ${Math.max(-20, x + W - A[2])}px ${Math.max(-20, y + H - innerHeight)}px ${Math.max(-20, -x)}px)` });       // 置き場所の外（右のパネル）へ、はみ出さない
    const inside = maximized ? A : [x + EDGE, y + TITLE, W - 2 * EDGE, H - TITLE - EDGE];
    w.frame.style.visibility = shown ? "visible" : "hidden";
    w.frame.style.zIndex = 11 + 2 * i;
    w.frame.style.clipPath = on && w.popup ? "none" : clip([cross(inside, A), ...(on ? [bar] : [])]);
    w.screen?.place(inside, shown);
  });
  const dock = [A[2], A[1], innerWidth - A[2], A[3]];
  home.frame.style.zIndex = home.popup ? 9999 : 5;
  home.frame.style.clipPath = home.popup ? "none" : clip([...(home.dock ? [dock] : []), ...(top ? [] : [bar])]);
  home.screen?.place(dock, true);
  remember();
}

/** 枠を置き場所の中に収める（題名の帯は必ずつかめる所に残す）。 */
function confine(w) {
  const [, , W, H] = area(), r = w.rect;
  r[2] = Math.max(LEAST[0], r[2]); r[3] = Math.max(LEAST[1], r[3]);
  r[0] = Math.min(W - 80, Math.max(80 - r[2], r[0])); r[1] = Math.min(H - TITLE, Math.max(0, r[1]));
}

function setMaximized(on) { maximized = on; layout(); drawStrip(); }

/** 並べ直す: 重ねる / 上下 / 左右（一般的な 3D CAD の「重ねて表示」「並べて表示」）。最小化したものは並べない。 */
function arrange(how) {
  const list = wins.filter((w) => !w.min), [, , W, H] = area(), n = list.length;
  if (!n) return;
  if (how === "cascade") list.forEach((w, i) => { w.rect = [28 * (i % 10), 28 * (i % 10), Math.round(W * 0.7), Math.round(H * 0.75)]; });
  else {
    const lines = n <= 3 ? 1 : Math.ceil(Math.sqrt(n)), across = how === "columns";
    const sorted = tabOrder().filter((w) => list.includes(w));
    for (let line = 0, k = 0; line < lines; line++) {
      const many = Math.ceil((n - k) / (lines - line));
      for (let i = 0; i < many; i++, k++) {
        const cell = [i / many, line / lines, 1 / many, 1 / lines], [u, v, du, dv] = across ? cell : [cell[1], cell[0], cell[3], cell[2]];
        const x = Math.round(u * W), y = Math.round(v * H);
        sorted[k].rect = [x, y, Math.round((u + du) * W) - x, Math.round((v + dv) * H) - y];
      }
    }
  }
  list.forEach(confine);
  setMaximized(false);
}

// ---------------------------------------------------------------- 開く・手前に出す・閉じる
function activate(w, { focus = true } = {}) {
  const before = front();
  w.min = false;
  wins = [...wins.filter((x) => x !== w), w];
  if (before !== w) { before?.screen?.leave(); w.screen?.arrive(); }
  if (home.screen) home.screen.follow(w.doc);
  layout(); drawStrip();
  if (focus) w.frame.contentWindow.focus();
}

/** CAD データの小窓を出す。もうあれば手前に出す。 */
async function open(doc, { rect = null, min = false } = {}) {
  outside.delete(doc);
  const known = find(doc);
  if (known) { activate(known); return known.ready; }
  const [, , W, H] = area(), step = 28 * (wins.length % 8);
  const w = { doc, rect: rect || [step, step, Math.round(W * 0.7), Math.round(H * 0.75)], min, screen: null, popup: false };
  w.frame = el("iframe", { src: `index.html?doc=${encodeURIComponent(doc)}`, "data-doc": doc });
  w.frame.style.visibility = "hidden";
  w.box = frameBox(w);
  w.ready = new Promise((done) => { w.done = done; });
  document.body.append(w.box, w.frame);
  wins.unshift(w);                                       // 中身ができるまでは、いちばん後ろ（前の小窓とメニューを見せておく）
  w.min = true; order.push(w);
  confine(w);
  await w.ready;
  if (!wins.includes(w)) return;                         // 待つ間に閉じた
  if (min) { layout(); drawStrip(); } else activate(w);
}

function remove(w) {
  const wasFront = front() === w;
  wins = wins.filter((x) => x !== w); order.splice(order.indexOf(w), 1);
  w.screen?.dispose(); w.frame.remove(); w.box.remove(); w.done();
  if (front() && wasFront) activate(front());
  else { if (!front()) home.screen?.follow(null); layout(); drawStrip(); }
}

/** 残る CAD データ: ほかの小窓と、別のウィンドウに出したもの。 */
const kept = (w) => [...wins.filter((x) => x !== w).map((x) => x.doc), ...outside.keys()];

/** 小窓を閉じる。保存していない変更があれば聞く。部品だけのために開いていた CAD データも閉じる。閉じたら true。 */
async function close(w) {
  for (const [doc, view] of outside) if (view?.closed) outside.delete(doc);
  if (w.screen) {
    activate(w);
    if (!(await w.screen.confirmClose({ doc: w.doc, keep: kept(w) }))) return false;
  }
  if (!wins.includes(w)) return true;
  const { doc } = w, keep = kept(w);
  remove(w);
  await rpc("doc.close", { doc, keep }).catch(() => {});
  await refresh();
  return true;
}

/** 別のウィンドウ（2 つ目のモニタなど）に出す。 */
async function popOut(doc) {
  if (shell) await rpc("ui.open_window", { doc });
  else {
    const view = window.open(`/?doc=${encodeURIComponent(doc)}`, `agentcad-${doc}`);
    if (!view) throw new Error("ポップアップがブロックされました。ブラウザでこのページのポップアップを許可してください");
    outside.set(doc, view);
  }
  if (shell) outside.set(doc, null);
  const w = find(doc);
  if (w) remove(w);
}

/** 次の小窓へ（Ctrl+Tab）。back なら前へ。 */
function cycle(back) {
  const list = tabOrder(), i = list.indexOf(front());
  if (list.length > 1) activate(list[(i + (back ? -1 : 1) + list.length) % list.length]);
}

// ---------------------------------------------------------------- 枠
function frameBox(w) {
  const box = el("div", { class: "win", "data-doc": w.doc, onpointerdown: () => { if (front() !== w) activate(w); } },
    el("div", { class: "title", ondblclick: (e) => { if (!e.target.closest("button")) setMaximized(true); }, onpointerdown: (e) => { if (!e.target.closest("button")) drag(e, w, "move"); },
      oncontextmenu: (e) => { e.preventDefault(); menu(e, w); } },
      el("span", { class: "ico" }), el("span", { class: "name" }),
      iconButton("min", "最小化", () => minimize(w)), iconButton("max", "最大化", () => { activate(w); setMaximized(true); }), iconButton("close", "閉じる", () => close(w))));
  for (const dir of ["n", "s", "w", "e", "nw", "ne", "sw", "se"]) box.append(el("div", { class: "grip", "data-dir": dir, onpointerdown: (e) => drag(e, w, dir) }));
  return box;
}

function minimize(w) {
  const before = front();
  w.min = true;
  if (before === w) { w.screen?.leave(); if (front()) { activate(front()); return; } home.screen?.follow(null); }
  layout(); drawStrip();
}

/** 枠を動かす（move）・大きさを変える（方角）。 */
function drag(e, w, how) {
  if (e.button !== 0) return;
  const at = [e.clientX, e.clientY], from = [...w.rect], target = e.currentTarget;
  e.preventDefault();
  target.setPointerCapture(e.pointerId);
  const move = (m) => {
    const dx = m.clientX - at[0], dy = m.clientY - at[1], r = [...from];
    if (how === "move") { r[0] += dx; r[1] += dy; }
    if (how.includes("e")) r[2] = Math.max(LEAST[0], from[2] + dx);
    if (how.includes("s")) r[3] = Math.max(LEAST[1], from[3] + dy);
    if (how !== "move" && how.includes("w")) { r[2] = Math.max(LEAST[0], from[2] - dx); r[0] = from[0] + from[2] - r[2]; }
    if (how === "n" || how === "nw" || how === "ne") { const y = Math.max(0, from[1] + dy); r[3] = Math.max(LEAST[1], from[1] + from[3] - y); r[1] = from[1] + from[3] - r[3]; }
    w.rect = r; confine(w); layout();
  };
  const end = () => {
    target.removeEventListener("pointermove", move);
    for (const type of ["pointerup", "pointercancel"]) target.removeEventListener(type, end);
    w.frame.contentWindow.focus();
  };
  target.addEventListener("pointermove", move);
  for (const type of ["pointerup", "pointercancel"]) target.addEventListener(type, end);
}

// ---------------------------------------------------------------- タブ
/** 小窓 → それを（中のどこかで）使っている、いちばん外側のアセンブリの小窓。無ければ自分。 */
function owner(w) {
  const uses = (a, doc, seen = new Set()) => !seen.has(a) && (seen.add(a), info(a).uses.some((s) => s === doc || uses(s, doc, seen)));
  const users = order.filter((x) => x !== w && info(x.doc).kind === "assembly" && uses(x.doc, w.doc));
  return users.find((x) => !order.some((y) => y !== x && info(y.doc).kind === "assembly" && uses(y.doc, x.doc))) || w;
}

/** タブの並び: 開いた順。ただし、アセンブリの部品と図面は、そのアセンブリの隣に集める。 */
function tabOrder() {
  const groups = new Map();
  for (const w of order) { const o = owner(w); if (!groups.has(o)) groups.set(o, [o]); if (o !== w) groups.get(o).push(w); }
  for (const w of [...groups.keys()]) {                  // 図面は、モデルの隣
    const model = info(w.doc).kind === "drawing" && find(info(w.doc).uses[0]);
    if (!model) continue;
    const group = groups.get(owner(model));
    if (group && group !== groups.get(w)) { group.push(...groups.get(w)); groups.delete(w); }
  }
  tabOrder.groups = [...groups.values()];
  return tabOrder.groups.flat();
}

function drawStrip() {
  const top = front(), list = tabOrder(), color = new Map(), first = new Set();
  let n = 0;
  for (const g of tabOrder.groups) {
    first.add(g[0]);
    if (g.length > 1 || info(g[0].doc).kind === "assembly") { const c = COLORS[n++ % COLORS.length]; g.forEach((w) => color.set(w, c)); }
  }
  const label = (d) => `${d.name}${d.modified ? " *" : ""}`;
  const now = JSON.stringify([maximized, list.map((w) => [w.doc, w === top, w.min, first.has(w), color.get(w), info(w.doc)])]);
  if (now === drawStrip.shown) return;                   // 変わっていなければ作り直さない（押しかけたボタンが消えないように）
  drawStrip.shown = now;
  $("#tabs").replaceChildren(...list.map((w) => {
    const d = info(w.doc);
    const tab = el("div", { class: `tab${w === top ? " on" : ""}${w.min ? " min" : ""}${first.has(w) ? " first" : ""}`, "data-doc": w.doc, title: d.path || `${d.name}（未保存）`,
      onpointerdown: (e) => { if (e.button === 0 && !e.target.closest("button")) { e.preventDefault(); activate(w); } },
      onauxclick: (e) => { if (e.button === 1) close(w); }, oncontextmenu: (e) => { e.preventDefault(); menu(e, w); } },
      el("span", { class: "ico" }, KIND[d.kind] || ""), el("span", { class: "name" }, label(d)), el("button", { title: "閉じる", onclick: () => close(w) }, "×"));
    if (color.has(w)) tab.style.setProperty("--group", color.get(w));
    return tab;
  }));
  for (const w of wins) {
    const d = info(w.doc);
    w.box.querySelector(".ico").textContent = KIND[d.kind] || ""; w.box.querySelector(".name").textContent = label(d);
    w.box.querySelector(".title").style.setProperty("--group", color.get(w) || "transparent");
  }
  $("#arrange").replaceChildren(iconButton("cascade", "重ねて表示", () => arrange("cascade")), iconButton("rows", "上下に並べて表示", () => arrange("rows")),
    iconButton("columns", "左右に並べて表示", () => arrange("columns")),
    ...(top && maximized ? [el("span", { class: "sep" }), iconButton("min", "最小化", () => minimize(top)), iconButton("restore", "元の大きさに戻す", () => setMaximized(false)),
      iconButton("close", "閉じる", () => close(top))] : []));
  document.title = top ? `${info(top.doc).name} - AgentCAD` : "AgentCAD";
}

/** タブと枠の右クリックのメニュー（手前の画面のものを借りる）。 */
function menu(e, w) {
  activate(w);
  w.screen?.menu(e.clientX, e.clientY, [
    { label: "別のウィンドウに出す", onclick: () => popOut(w.doc).catch((x) => w.screen.toast(x.message, true)) }, "-",
    { label: "閉じる", onclick: () => close(w) },
    { label: "ほかをすべて閉じる", disabled: wins.length < 2, onclick: async () => { for (const x of [...order]) if (x !== w && !(await close(x))) break; if (wins.includes(w)) activate(w); } },
  ]);
}

// ---------------------------------------------------------------- 小窓からの口（inner.js・windows.js・app.js が使う）
let shell = false;
async function refresh() { docs = await rpc("doc.list"); drawStrip(); }
window.agentcadDesk = {
  gpu, open, popOut, cycle,
  /** 画面を置けるようになった（CAD データを描く前に呼ぶ。初めの視点が、小窓の大きさに合うように）。screen: inner.js の口。 */
  attach(frame, screen) { const w = byFrame(frame); if (w) { w.screen = screen; layout(); } },
  /** CAD データを描き終えた（読み込めなかったときも呼ぶ）。 */
  ready(frame) { byFrame(frame)?.done(); },
  isFront: (frame) => byFrame(frame) === front(),
  /** 小窓の中が押された。 */
  touched(frame) { const w = byFrame(frame); if (w && w !== home && w !== front()) activate(w); },
  /** メニューやダイアログが開いた・閉じた。 */
  popup(frame, on) { const w = byFrame(frame); if (w && w.popup !== on) { w.popup = on; layout(); } },
  /** メニューの高さが変わった。 */
  resized(frame) { const w = byFrame(frame); if (w && w === (front() || home)) layout(); },
  /** 画面を AI と共有しているか（D182）。絵は、小窓を並べたこの画面ごと渡す。 */
  sharing: sharer(rpc, () => front()?.screen?.looking() ?? {}),
  /** 開いている CAD データの一覧を取り直した。 */
  listed(list) { docs = list; drawStrip(); },
  /** CAD データがほかで閉じられた。 */
  gone(frame) { const w = byFrame(frame); if (w && w !== home) remove(w); },
  /** プラグインのパネルが開いた・閉じた。 */
  docked(on) {
    if (home.dock === on) return;
    home.dock = on; layout();
    for (const w of wins) w.screen?.dockChanged(on);
  },
  /** プラグインのボタンを集めた画面（home）。 */
  home: () => home.ready.then(() => home.frame.contentWindow),
  /** 手前の画面で操作する（AI が断面や視点を変えるとき）。 */
  uiAction: (action, args) => (action === "show_document" ? open(args.doc) : front()?.screen.uiAction(action, args)),
};

/** デスクトップ版: 殻が閉じる前に呼ぶ（save.js と同じ口）。別のウィンドウが残るなら、そこにある CAD データは聞かない。 */
window.agentcadRequestClose = (last, reply) => (front() || home).screen?.requestClose(last ? {} : { except: [...outside.keys()] }, reply) ?? reply("close");

window.addEventListener("beforeunload", (e) => {
  if (!shell && wins.some((w) => w.screen?.unsaved())) { e.preventDefault(); e.returnValue = ""; }
});

// ---------------------------------------------------------------- 起動
const LAYOUT = "agentcad.desk";
let restoring = true;
function remember() {
  if (restoring) return;
  const list = order.map((w) => ({ doc: w.doc, rect: w.rect, min: w.min }));
  try { sessionStorage.setItem(LAYOUT, JSON.stringify({ maximized, front: front()?.doc, list })); } catch { /* 覚えられなくても動く */ }
}
const remembered = () => { try { return JSON.parse(sessionStorage.getItem(LAYOUT)); } catch { return null; } };

// タブや枠を押したあとも、キー操作は手前の CAD データに届ける
$("#strip").addEventListener("click", () => front()?.frame.contentWindow.focus());
$("#area").addEventListener("pointerdown", (e) => e.preventDefault());
window.addEventListener("resize", () => { wins.forEach(confine); layout(); });
(async () => {
  home.ready = new Promise((done) => { home.done = done; });
  home.frame = el("iframe", { src: "index.html?home", id: "home" });
  document.body.append(home.frame);
  layout();
  await home.ready;
  layout();
  shell = (await rpc("kernel.info")).shell_windows;
  const back = await home.screen.offerRecovery();
  await refresh();
  const saved = remembered(), list = (saved?.list || []).filter((x) => docs.some((d) => d.doc === x.doc));
  if (back) await open(back);
  else if (list.length) {                                // 読み直した: 前の並びに戻す
    maximized = saved.maximized;
    for (const x of list) await open(x.doc, x);
    if (find(saved.front)) activate(find(saved.front));
  } else {                                               // ほかの CAD データの部品でないもの（アセンブリなど）を先に
    const top = docs.find((d) => !docs.some((x) => x.uses.includes(d.doc))) || docs[0];
    await open((top || await rpc("doc.demo")).doc);
  }
  restoring = false;
  layout();
  document.body.dataset.ready = "1";
})();
