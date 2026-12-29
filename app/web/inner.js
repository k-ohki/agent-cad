// この画面が、外側の画面（desk.js）の小窓の 1 つとして開かれているときのつなぎ（D163）。単独で開いたときは何もしない。
// 画面は外側いっぱいに広がっていて、見える所だけ切り抜かれる。CAD データの画面（main）は、小窓の場所へ寄せる。
import { $, app, desk, frame, showMenu, toast, viewer } from "./core.js";
import { confirmClose, offerRecovery, requestClose } from "./save.js";
import { arrive, leave, looking } from "./windows.js";

/** CAD データを持たず、メニューとプラグインのパネルだけを受け持つ画面か。 */
export const isHome = !!desk && new URLSearchParams(location.search).has("home");

/** 小窓からはみ出してよいもの。どれかが出ている間は、画面を切り抜かない。 */
const POPUPS = ".menu:not([hidden]), .modal-back, #shortcut-bar:not([hidden])";

/** 3D ビューの狭いほうの辺が、縦の何倍か（1 まで）。 */
const shape = () => { const c = viewer.canvas; return Math.min(1, c.clientWidth / (c.clientHeight || 1)); };

/** 外側の画面に、この画面の口を渡す。uiAction: AI などが頼む画面の操作（app.js）。 */
export function connect(uiAction) {
  document.body.classList.add("inner"); document.body.classList.toggle("home", isHome);
  const main = $("main"), bar = $("#toolbar");
  desk.attach(frame, {
    uiAction, confirmClose, requestClose, offerRecovery, toast, menu: showMenu,
    unsaved: () => !!app.state?.unsaved,
    toolbarHeight: () => bar.offsetHeight,
    place([x, y, w, h], shown) {
      const wasPaused = viewer.paused, before = shape();
      Object.assign(main.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
      document.body.style.setProperty("--middle", `${x + w / 2}px`); document.body.style.setProperty("--below", `${window.innerHeight - y - h}px`);
      main.classList.toggle("narrow", w < 860);
      viewer.paused = !shown;
      if (before && shape()) viewer.widen(before / shape());          // 縦長になっても、見えていたものが左右で切れないように
      if (wasPaused && shown) viewer.redraw();
    },
    arrive, leave, looking,
    /** 手前の CAD データに合わせる（home だけ。AI への依頼は、手前の CAD データに効く）。 */
    follow: (doc) => { app.doc = doc; },
    dockChanged: (on) => { for (const b of document.querySelectorAll("[data-plugin]")) b.classList.toggle("on", on); },
    dispose: () => { app.closed = true; viewer.dispose(); },
  });
  document.addEventListener("pointerdown", () => desk.touched(frame), true);
  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey && (e.key === "Tab" || e.key === "F6")) { e.preventDefault(); e.stopPropagation(); desk.cycle(e.shiftKey); }
  }, true);
  new ResizeObserver(() => desk.resized(frame)).observe(bar);
  const look = () => desk.popup(frame, !!document.querySelector(POPUPS));
  new MutationObserver(look).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["hidden"] });
}

/** プラグインのボタンを、home からこの画面のメニューに写す。押すと home のボタンが押される。 */
export async function mirrorPlugins() {
  const page = await desk.home();
  for (const css of page.document.querySelectorAll("head link[rel=stylesheet]"))
    if (![...document.styleSheets].some((s) => s.href === css.href)) document.head.append(document.importNode(css));
  for (const menu of ["#plugin-buttons", "#new-menu"]) for (const b of page.document.querySelectorAll(`${menu} > button[data-plugin]`)) {
    const copy = document.importNode(b, true);
    copy.onclick = () => b.click();
    $(menu).append(copy);
  }
}

/** プラグインのパネルが開いているかを、外側に知らせ続ける（home だけ）。 */
export function watchPanels() {
  const look = () => desk.docked(!!document.querySelector("main > aside[data-plugin]:not([hidden])"));
  new MutationObserver(look).observe($("main"), { subtree: true, childList: true, attributes: true, attributeFilter: ["hidden"] });
  look();
}
