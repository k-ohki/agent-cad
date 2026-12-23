// 寸法を画面に描く・値を画面の上で直す。スケッチの編集（sketch.js）と、フィーチャーの寸法（feature_dims.js。D88）で共用。
import { add2, mul2, sub2, unit2 } from "./vec2.js";

const ARROW_PX = 9;
const FONT = "12px Segoe UI, Yu Gothic UI, Meiryo, sans-serif";

export function labelWidth(ctx, text) {
  ctx.font = FONT;
  return ctx.measureText(text).width + 8;
}

/** 枠付きの文字。戻り値は当たり判定の [x, y, 幅, 高さ]。 */
export function drawLabel(ctx, text, x, y, { color, border = color, fill = "rgba(255,255,255,0.88)" }) {
  const w = labelWidth(ctx, text), h = 17, box = [x - w / 2, y - h / 2, w, h];
  ctx.fillStyle = fill; ctx.strokeStyle = border; ctx.lineWidth = 1; ctx.setLineDash([]);
  ctx.fillRect(...box); ctx.strokeRect(...box);
  ctx.fillStyle = color; ctx.textAlign = "center"; ctx.textBaseline = "middle";
  ctx.fillText(text, x, y + 0.5);
  return box;
}

/** 寸法線と矢印。shape は dimensionShape の戻り値、project はその座標 → 画面の位置（見えなければ null）。 */
export function drawDimensionLines(ctx, { segs, arrows }, project, color) {
  ctx.strokeStyle = color; ctx.fillStyle = color; ctx.lineWidth = 1;
  for (const [a, b, dashed] of segs) {
    const p = project(a), q = project(b); if (!p || !q) continue;
    ctx.setLineDash(dashed ? [4, 3] : []); ctx.beginPath(); ctx.moveTo(...p); ctx.lineTo(...q); ctx.stroke();
  }
  ctx.setLineDash([]);
  for (const [tip, dir] of arrows) {
    const p = project(tip), q = project(sub2(tip, dir)); if (!p || !q) continue;
    const u = unit2(sub2(p, q)), w = [-u[1], u[0]], base = sub2(p, mul2(u, ARROW_PX));
    ctx.beginPath(); ctx.moveTo(...p);
    ctx.lineTo(...add2(base, mul2(w, ARROW_PX / 3))); ctx.lineTo(...sub2(base, mul2(w, ARROW_PX / 3)));
    ctx.closePath(); ctx.fill();
  }
}

/** 値の入力欄を canvas の center（canvas 内の位置）に出す。数値か = で始まる式を commit({value} / {expr}) に渡す。 */
export function editValue(canvas, center, { value, expr }, commit, toast) {
  document.querySelector(".dim-editor")?.remove();
  const inp = document.createElement("input");
  inp.className = "dim-editor";
  inp.value = expr ? "=" + expr : String(Math.round(value * 1e6) / 1e6);
  inp.title = "数値か、= で始まる式（例: =width/2）。Enter で確定、Esc で取り消し";
  const r = canvas.getBoundingClientRect();
  Object.assign(inp.style, { left: `${r.left + center[0] - 45}px`, top: `${r.top + center[1] - 12}px` });
  document.body.append(inp);
  inp.focus(); inp.select();
  const close = () => inp.remove();
  inp.addEventListener("keydown", async (ev) => {
    ev.stopPropagation();
    if (ev.key === "Escape") close();
    if (ev.key !== "Enter") return;
    const s = inp.value.trim(), params = s.startsWith("=") ? { expr: s.slice(1) } : { value: Number(s) };
    if (!s || (!s.startsWith("=") && !Number.isFinite(params.value))) { toast("数値か = で始まる式を入れてください", true); return; }
    close();
    await commit(params);
  });
  inp.addEventListener("blur", () => setTimeout(close, 100));
}

/** 作図中に打ち始めた値の入力欄（label = 「横, 縦」など）。count 個の正の数がそろったら commit([値…])。 */
export function typeValues(canvas, center, label, first, count, commit, toast) {
  document.querySelector(".dim-editor")?.remove();
  const inp = document.createElement("input");
  inp.className = "dim-editor"; inp.value = first; inp.placeholder = label;
  inp.title = `${label}（mm）。Enter で確定、Esc で取り消し`;
  const r = canvas.getBoundingClientRect();
  Object.assign(inp.style, { left: `${r.left + center[0] + 10}px`, top: `${r.top + center[1] - 30}px` });
  document.body.append(inp);
  inp.focus(); inp.setSelectionRange(first.length, first.length);
  inp.addEventListener("keydown", async (e) => {
    e.stopPropagation();
    if (e.key === "Escape") inp.remove();
    if (e.key !== "Enter") return;
    const values = inp.value.trim().split(/[\s,、x×*]+/).filter(Boolean).map(Number);
    if (values.length !== count || !values.every((v) => v > 0)) { toast(`${label} を${count > 1 ? "「40, 25」のように" : ""}正の数で入れてください`, true); return; }
    inp.remove();
    await commit(values);
  });
  inp.addEventListener("blur", () => setTimeout(() => inp.remove(), 100));
}

/** スケッチの文字を打つ欄。Shift+Enter で改行、Enter で commit(文字)。 */
export function editText(canvas, center, text, commit) {
  document.querySelector(".dim-editor")?.remove();
  const box = document.createElement("textarea");
  box.className = "dim-editor text"; box.value = text; box.rows = 2; box.placeholder = "文字（Enter で確定）";
  box.title = "Enter で確定、Shift+Enter で改行、Esc で取り消し";
  const r = canvas.getBoundingClientRect();
  Object.assign(box.style, { left: `${r.left + center[0]}px`, top: `${r.top + center[1] + 10}px` });
  document.body.append(box);
  setTimeout(() => {                                              // クリックの処理が終わってからフォーカスを取る
    box.focus(); box.select();
    box.addEventListener("blur", () => setTimeout(() => box.remove(), 100));
  });
  box.addEventListener("keydown", async (e) => {
    e.stopPropagation();
    if (e.key === "Escape") box.remove();
    if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;   // 変換中の Enter は確定にしない
    e.preventDefault();
    const value = box.value;
    box.remove();
    if (value.trim() && value !== text) await commit(value);
  });
}
