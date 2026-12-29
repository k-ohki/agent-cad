// CAD データの切り替えと、CAD データごとのウィンドウ・小窓（D50・D163）。ほかのウィンドウでの変更の取り込みと、アセンブリの更新。
import { $, app, asm, CLIENT_ID, desk, el, frame, loadSettings, onSettings, rpc, rpcRaw, saveSettings, showMenu, sketch, toast, ui, viewer } from "./core.js";
import { clearProps } from "./props.js";
import { choose } from "./save.js";
import { sharer } from "./share.js";

// ---------------------------------------------------------------- CAD データの切り替え
export function docTitle(st) {
  document.title = `${st.name} - AgentCAD`;
  const t = $("#doc-title");
  t.textContent = st.name + (st.path ? (st.modified ? " *" : "") : "（未保存）");
  t.title = st.path ? st.path + (st.modified ? "（変更あり）" : "") : "まだ保存していません";
}

export async function refreshDocs() {
  let docs;
  try { docs = await rpcRaw("doc.list"); } catch { return; }
  if (app.closed) return;
  desk?.listed(docs);
  const sel = $("#doc-select");
  sel.replaceChildren(...docs.map((d) => el("option", { value: d.doc, selected: d.doc === app.doc },
    `${d.kind === "assembly" ? "◫ " : "▰ "}${d.name}${d.modified && d.path ? " *" : ""}`)));
}

// ---------------------------------------------------------------- ウィンドウ（部品・アセンブリごと。D50・D163）
/** CAD データを自分の小窓で開く。単独の画面では、デスクトップ版は殻がウィンドウを作り、ブラウザでは新しいタブ / ウィンドウ。 */
export async function openDocWindow(doc) {
  if (desk) { await desk.open(doc); return; }
  if (!app.shellWindows) {
    const w = window.open(`/?doc=${encodeURIComponent(doc)}`, `agentcad-${doc}`);
    if (!w) toast("ポップアップがブロックされました。ブラウザでこのページのポップアップを許可してください", true);
    return;
  }
  try { await rpcRaw("ui.open_window", { doc }); } catch (e) { toast(e.message, true); }
}

/** 作った・開いた CAD データを見せる。小窓では新しい小窓に、デスクトップ版の単独のウィンドウでは新しいウィンドウに出す（今の CAD データはそのまま。一般的な 3D CAD と同じ）。
 *  here = true なら、デスクトップ版でもこのウィンドウで切り替える（AI が作った CAD データ。会話はこのウィンドウにあるので）。この画面に出したら true。 */
export async function presentDoc(st, here = false) {
  if (desk) { await desk.open(st.doc); return false; }
  if (!here && app.shellWindows && app.state && app.state.doc !== st.doc) { refreshDocs(); await openDocWindow(st.doc); return false; }
  if (app.state?.sketch && app.state.doc !== st.doc) { try { await rpc("sketch.end"); } catch { /* 閉じていてもよい */ } }
  app.doc = st.doc; app.selected = null; app.pickedName = null; app.selEdges.clear(); app.firstMesh = true;
  clearProps(); ui.render(st);
  return true;
}

$("#btn-window").onclick = (e) => {
  e.stopPropagation();
  if (desk) { desk.popOut(app.doc).catch((x) => toast(x.message, true)); return; }
  rpcRaw("doc.list").then((docs) => {
    const b = $("#btn-window").getBoundingClientRect();
    showMenu(b.left, b.bottom + 2, docs.map((d) => ({
      label: `${d.kind === "assembly" ? "◫" : "▰"} ${d.name}${d.doc === app.doc ? "（このウィンドウ）" : ""}`,
      disabled: d.doc === app.doc, onclick: () => openDocWindow(d.doc) })));
  });
};

// ---------------------------------------------------------------- 画面を AI と共有（D182）
/** 見えているもの（AI に絵と一緒に渡す）。 */
export const looking = () => ({ doc: app.doc, name: app.state?.name, kind: app.state?.kind, selected: app.selected, face: app.pickedName });
const share = desk ? desk.sharing : sharer(rpcRaw, looking, () => viewer.redraw());
function showSharing(on) {
  $("#btn-share").classList.toggle("on", on);
  share(on);
}
$("#btn-share").onclick = async () => {
  try {
    const { sharing } = await rpcRaw("screen.share", { on: !$("#btn-share").classList.contains("on") });
    showSharing(sharing);
    toast(sharing ? "AI と画面を共有しています。AI が見るたびに、この画面の絵が AI のサービスに送られます" : "画面の共有を止めました");
  } catch (e) { toast(e.message, true); }
};

/** ほかのウィンドウが CAD データを変えたら、表示を取り直す（1 秒ごとに確かめる）。 */
const dragging = () => sketch.drag || asm.drag || asm.placer?.drag;  // つかんでいる物を、描き直しで落とさない
async function pollOthers() {
  if (!app.state || app.closed || document.body.dataset.ready !== "1" || dragging() || pollOthers.busy) return;
  if (!isFront()) app.away = true;
  pollOthers.busy = true;
  try {
    const r = await rpcRaw("ws.rev", { since: app.rev || 0, me: CLIENT_ID, doc: app.doc });
    if (app.closed) return;
    showSharing(r.sharing);
    if (r.others && !r.own && !r.parts) refreshDocs();     // ほかの CAD データの変更。一覧の名前と印だけ
    else if (r.others && !r.own && app.away && app.state.kind === "assembly") { setStale(true); refreshDocs(); }
    else if (r.others) {
      let doc, st;
      do {                                                 // 待つ間に CAD データを切り替えたら、前の CAD データは描かずに取り直す
        doc = app.doc;
        st = await rpcRaw("doc.state", { doc }).catch(() => null);
      } while (doc !== app.doc);
      if (!st && desk) { desk.gone(frame); return; }
      if (!st) {                                           // ほかのウィンドウで閉じられた
        const docs = await rpcRaw("doc.list");
        if (docs.length) st = await rpcRaw("doc.state", { doc: docs[0].doc });
        if (st && doc === app.doc) { app.doc = st.doc; app.selected = null; clearProps(); }
      }
      if (dragging()) return;                              // 待つ間につかんだ: 次の見張りで取り直す
      app.rev = r.rev;
      if (st && st.doc === app.doc) ui.render(st);
    }
    app.rev = r.rev;
  } catch { /* サーバが止まっている */ }
  finally { pollOthers.busy = false; }
}
setInterval(pollOthers, 1000);

// ---------------------------------------------------------------- アセンブリの更新（D163）
// 部品をほかの小窓で変えても、アセンブリはすぐには変えない。アセンブリに戻ったときに、更新するかを聞く（一般的な 3D CAD と同じ）。
// 目の前にあるアセンブリの部品を AI などが変えたときは、すぐに変える。
const isFront = () => (desk ? desk.isFront(frame) : document.hasFocus());

/** 部品の変更を、まだ反映していない印。 */
export function setStale(on) {
  app.stale = on;
  const b = $("#btn-rebuild");
  b.classList.toggle("warn", on);
  b.title = on ? "部品が変わっています。押すと、このアセンブリに反映します (Ctrl+B)" : "再構築: 部品の変更を反映して計算し直す (Ctrl+B)";
}

ui.rebuild = async () => {
  const st = await rpcRaw("doc.state", { doc: app.doc });
  if (st.doc === app.doc) ui.render(st);
};
$("#btn-rebuild").onclick = () => ui.rebuild().catch((e) => toast(e.message, true));

const HOW = "asm_update";                                  // ask（聞く）/ always / never
function setHow(how) {
  for (const b of document.querySelectorAll("#rebuild-menu [data-how]")) b.classList.toggle("on", b.dataset.how === (how || "ask"));
}
document.querySelectorAll("#rebuild-menu [data-how]").forEach((b) => (b.onclick = () => { saveSettings({ [HOW]: b.dataset.how }); setHow(b.dataset.how); }));
setHow(loadSettings()[HOW]);
onSettings((s) => setHow(s[HOW]));

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
/** この画面が手前に来た。離れている間に部品が変わっていれば、更新するかを聞く。 */
export async function arrive() {
  while (!app.closed && (pollOthers.busy || dragging())) await pause(50);
  if (app.closed) return;
  await pollOthers();
  app.away = false;
  if (!app.stale || !isFront() || document.querySelector(".modal-back")) return;
  let how = loadSettings()[HOW] || "ask";
  if (how === "ask") {
    const { answer, again } = await choose({ message: `「${app.state.name}」の部品が変わっています。更新しますか？`,
      note: "「いいえ」を選ぶと、前の形のまま表示します。上の「再構築」（Ctrl+B）を押すか、このアセンブリを操作すると更新します。",
      check: "次からは聞かず、同じようにする", answers: [["never", "いいえ"], ["always", "はい"]], esc: "never" });
    how = answer;
    if (again) { saveSettings({ [HOW]: how }); setHow(how); }
  }
  if (how === "always" && app.stale) await ui.rebuild().catch((e) => toast(e.message, true));
}
export function leave() { app.away = true; }
if (!desk) { window.addEventListener("focus", arrive); window.addEventListener("blur", leave); }

$("#doc-select").addEventListener("change", async (e) => {
  if (desk) { const doc = e.target.value; e.target.value = app.doc; desk.open(doc); return; }
  try {
    if (app.state?.sketch) await rpc("sketch.end");
    const st = await rpcRaw("doc.state", { doc: e.target.value });
    app.doc = st.doc; app.selected = null; app.pickedName = null; app.selEdges.clear();
    clearProps(); ui.render(st);
  } catch (err) { toast(err.message, true); }
});

$("#btn-newasm").onclick = async () => presentDoc(await rpcRaw("asm.new"));
