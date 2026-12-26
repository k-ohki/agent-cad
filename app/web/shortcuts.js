// キーで出すもの: カーソルの近くのコマンドのバー（S）、表示方向（スペース）、直前のコマンドの繰り返し（Enter）。
// コマンドの本体はツールバーのボタンで、ここは「そのボタンを押す」だけ。
import { setTab } from "./toolbar.js";
import { $, app, el, showMenu, sketch, viewer } from "./core.js";

/** バーに出すボタン（ツールバーのボタンの ID か、スケッチのツールの名前）。"|" は区切り。 */
const BAR = {
  part: ["btn-sketch", "btn-extrude", "btn-cut", "btn-revolve", "btn-hole", "|", "btn-fillet", "btn-chamfer", "btn-shell",
    "btn-lpattern", "btn-mirror-f", "btn-plane", "|", "btn-normal", "btn-section", "btn-measure"],
  sketch: ["select", "line", "rect", "crect", "circle", "arc3", "slot", "spline", "|", "dim", "trim", "offset", "fillet", "btn-convert", "|",
    "btn-normal", "btn-sketch"],
  draft: ["select", "line", "cline", "rect", "circle", "arc3", "slot", "|", "dim", "trim", "offset", "fillet", "hatch", "|", "btn-draft-note", "btn-draft-leader"],
  assembly: ["btn-insert", "btn-place", "btn-mate", "btn-apattern", "btn-acpattern", "|", "btn-interference", "btn-asm-motion", "|", "btn-section"],
  drawing: ["btn-drw-view", "btn-drw-proj", "btn-drw-section", "btn-drw-detail", "|", "btn-drw-dim", "btn-drw-note", "|", "btn-drw-fit"],
};

let cursor = [window.innerWidth / 2, window.innerHeight / 2];
document.addEventListener("pointermove", (e) => { cursor = [e.clientX, e.clientY]; }, true);

const buttonOf = (name) => document.getElementById(name) || document.querySelector(`#cmd [data-tool="${name}"]`);

/** ツールバーのボタンを押す。隠れているタブのボタン（メニューが出るもの）は、先にタブを開く。 */
function press(button) {
  const panel = button.closest(".cm-panel");
  if (panel?.hidden) setTab(panel.dataset.panel);
  button.click();
}

// ------------------------------------------------------------ 直前のコマンド
let last = null;
document.addEventListener("click", (e) => {
  const b = e.target.closest?.("#cmd button.big, #cmd button.sm");
  if (b && b.id !== "btn-sketch") last = b;
}, true);
/** スケッチのツールは CAD データの編集中、フィーチャーのボタンはその外でだけ繰り返せる。 */
export function repeatCommand() {
  const usable = last && !last.disabled && (!!last.dataset.tool === sketch.active);
  if (usable) press(last);
  return !!usable;
}
sketch.onToolPicked = (tool) => { if (tool !== "select") last = buttonOf(tool) || last; };

// ------------------------------------------------------------ ショートカットバー
const bar = el("div", { id: "shortcut-bar", hidden: true });
document.body.append(bar);
export const barShown = () => !bar.hidden;
export function hideBar() { bar.hidden = true; }

export function toggleBar() {
  if (barShown()) { hideBar(); return; }
  const names = BAR[sketch.flat ? "draft" : sketch.active ? "sketch" : app.state?.kind] || [];
  bar.replaceChildren(...names.map((name) => {
    if (name === "|") return el("span", { class: "bar-sep" });
    const source = buttonOf(name);
    const label = (source.querySelector(".lbl")?.textContent || source.title).trim();
    const button = el("button", { "data-cmd": name, title: name === "btn-sketch" && sketch.active ? "スケッチ終了" : source.title || label,
      disabled: source.disabled, onclick: (e) => { e.stopPropagation(); hideBar(); press(source); } });
    button.innerHTML = source.querySelector(".ic")?.innerHTML || label;
    button.classList.toggle("on", source.classList.contains("on"));
    return button;
  }));
  bar.hidden = false;
  const r = bar.getBoundingClientRect();
  bar.style.left = `${Math.max(4, Math.min(cursor[0] - r.width / 2, window.innerWidth - r.width - 4))}px`;
  bar.style.top = `${Math.max(4, Math.min(cursor[1] + 14, window.innerHeight - r.height - 4))}px`;
}
document.addEventListener("pointerdown", (e) => { if (!e.target.closest("#shortcut-bar")) hideBar(); }, true);

// ------------------------------------------------------------ 表示方向（スペース）
export function viewMenu() {
  const items = [...document.querySelectorAll("#views-menu button")].map((b) => ({
    label: b.firstChild.textContent, key: b.querySelector("kbd")?.textContent, onclick: () => b.click() }));
  showMenu(...cursor, items);
  viewer.setHover(-1);
}

/** 右のパネルの ✓ を押す。 */
export const confirmPanel = () => $("#prop .confirm .ok")?.click();
