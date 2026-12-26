// 保存と、閉じる前の確認（D86）。どの CAD データを聞くかはサーバが決める（doc.unsaved。作っただけの CAD データは聞かない）。
import { app, desk, el, pickPath, rpcRaw, toast, ui, withProgress } from "./core.js";

/** CAD データ { doc, name, path, kind } を保存する。パスが無ければ聞く。戻り値は doc.save の結果、取り消しは null（失敗は例外）。 */
export async function saveDoc(d, saveAs = false) {
  let path = d.path;
  if (saveAs || !path || !path.toLowerCase().endsWith(".usda")) {
    const hint = path ? path.replace(/\.(ucpart|ucasm)$/i, ".usda") : d.name;
    path = await pickPath("save", hint, `「${d.name}」の保存先のパス（USD 形式。拡張子 .usda は自動で付きます）`
      + (d.kind === "assembly" ? "\n未保存・変更ありの部品のパートも一緒に保存します" : "")
      + (d.kind === "drawing" ? "\n未保存・変更ありのモデル（パート）も一緒に保存します" : ""), "usda", d.doc);
    if (!path) return null;
  }
  return rpcRaw("doc.save", { doc: d.doc, path });
}

/** 選択肢のあるダイアログ。check（チェック欄の文字）を付けると、戻り値は { answer, again }。answers = [[答え, ボタンの文字], …]（最後が Enter で押される主なボタン）。Esc は esc の答え。 */
export function choose({ message, list = [], note, answers, esc, check = null }) {
  return new Promise((resolve) => {
    const box = check ? el("input", { type: "checkbox", id: "choose-again" }) : null;
    const done = (v) => { document.removeEventListener("keydown", key, true); back.remove(); resolve(check ? { answer: v, again: box.checked } : v); };
    const key = (e) => {
      if (e.key !== "Escape") return;
      e.preventDefault(); e.stopPropagation(); done(esc);
    };
    const buttons = answers.map(([answer, label], i) => el("button", { type: "button", class: i === answers.length - 1 ? "primary" : null,
      "data-answer": answer, onclick: () => done(answer) }, label));
    const back = el("div", { class: "modal-back" }, el("div", { class: "modal", role: "dialog", "aria-modal": "true" },
      el("div", { class: "modal-msg" }, message),
      list.length ? el("ul", { class: "modal-list" }, ...list.map((text) => el("li", {}, text))) : null,
      el("div", { class: "modal-note" }, note),
      check ? el("label", { class: "modal-check" }, box, check) : null,
      el("div", { class: "btns" }, ...buttons)));
    document.addEventListener("keydown", key, true);
    document.body.append(back);
    buttons.at(-1).focus();
  });
}

/** 「保存しますか？」。戻り値 "save" / "discard" / "cancel"。Enter = 保存、Esc = キャンセル。 */
export const askSave = (docs) => choose({
  message: docs.length === 1 ? `「${docs[0].name}」の変更を保存しますか？` : "次のファイルの変更を保存しますか？",
  list: docs.length > 1 ? docs.map((d) => d.name) : [], note: "保存しないと、変更は失われます。",
  answers: [["cancel", "キャンセル"], ["discard", "保存しない"], ["save", "保存する"]], esc: "cancel" });

/** 前に保存されずに終わった CAD データがあれば、戻すか聞く（D114）。戻したら、見せる CAD データの ID を返す。 */
export async function offerRecovery() {
  const found = await rpcRaw("recovery.list");
  if (!found.length) return null;
  const answer = await choose({ message: "前回、保存されずに終わったパート・アセンブリ・図面があります。戻しますか？",
    list: found.map((d) => `${d.name}（${d.path ? "変更あり" : "未保存"}、${d.time} の時点）`),
    note: "戻しても、保存するまで元のファイルは変わりません。「あとで」を選ぶと、次に起動したときにもう一度聞きます。",
    answers: [["later", "あとで"], ["discard", "破棄する"], ["restore", "戻す"]], esc: "later" });
  if (answer === "discard") await rpcRaw("recovery.discard");
  if (answer !== "restore") return null;
  const { docs, notes } = await withProgress("データを戻しています", rpcRaw("recovery.restore"));
  if (notes.length) toast(`戻せなかったものがあります: ${notes.join(" / ")}`, true);
  return docs.at(-1) ?? null;                             // 部品 → アセンブリの順なので、最後がいちばん外側
}

/** 閉じてよいか。未保存の変更があれば聞く。scope: {}（開いている CAD データ全部。最後のウィンドウ・アプリの終了）/ { doc } / { doc, keep }（doc.close と同じ。小窓）。
 *  except: 聞かない CAD データ。 */
export async function confirmClose({ except = [], ...scope }) {
  const pending = async () => (await rpcRaw("doc.unsaved", scope)).filter((d) => !except.includes(d.doc));
  let docs = await pending();
  if (!docs.length) return true;
  const answer = await askSave(docs);
  if (answer === "cancel") return false;
  if (answer === "discard") { await rpcRaw("doc.dont_ask", { docs: docs.map((d) => d.doc) }); return true; }
  while (docs.length) {                                   // アセンブリを保存すると部品も保存されるので、1 つごとに見直す
    try { if (!(await saveDoc(docs[0]))) return false; }
    catch (e) { toast(e.message, true); return false; }
    docs = await pending();
  }
  return true;
}

// ---------------------------------------------------------------- 閉じるとき
/** デスクトップ版: 殻が閉じる前に呼ぶ（app/src-tauri/src/close.rs）。答えは reply = "wait"（聞いている）/ "close" / "cancel"。 */
let asking = false;
window.agentcadRequestClose = (last, reply) => requestClose(last ? {} : { doc: app.doc }, reply);
export async function requestClose(scope, reply) {
  reply("wait");
  if (asking) return;                                     // もう聞いている
  asking = true;
  try {
    const ok = await confirmClose(scope);
    if (!ok && app.state) ui.render(await rpcRaw("doc.state", { doc: app.doc }));
    reply(ok ? "close" : "cancel");
  } catch { reply("close"); }                             // サーバが止まっている: 保存のしようがない
  finally { asking = false; }
}

/** ブラウザ: タブを閉じる・読み直すときは、ブラウザの標準の確認しか出せない（小窓の分は、外側の desk.js がまとめて 1 回出す）。 */
window.addEventListener("beforeunload", (e) => {
  if (!desk && !app.shellWindows && app.state?.unsaved) { e.preventDefault(); e.returnValue = ""; }
});
