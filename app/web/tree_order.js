// ツリーの並び: スケッチをどのフィーチャーの下に入れるか、ドラッグでどこへ動かせるか。
import { app, toast } from "./core.js";

/** スケッチ → それを最初に使うフィーチャー（owner）と、その逆（children）。
 *  間にロールバックバーがあるとき（スケッチだけが生きている）は、入れ子にしない。 */
export function treeGroups(st) {
  const owner = {}, children = {}, rb = st.rollback ?? st.tree.length;
  const sketches = new Map(st.tree.filter((t) => ["sketch", "wire"].includes(t.type)).map((t) => [t.id, t]));
  for (const t of st.tree) {
    if (["sketch", "wire", "plane"].includes(t.type)) continue;
    for (const id of t.uses) {
      const s = sketches.get(id);
      if (!s || owner[id] || (s.index < rb) !== (t.index < rb)) continue;
      owner[id] = t.id; (children[t.id] ||= []).push(s);
    }
  }
  return { owner, children };
}

/** 行 t（と、すぐ上に続く自分のスケッチ）の始まりの番号。ロールバックバー・ドラッグはこの前に入る。 */
export function groupStart(tree, t, kids = []) {
  let i = t.index;
  while (i > 0 && kids.some((k) => k.index === i - 1)) i--;
  return i;
}

/** ids（ツリーの順）を before の前へ動かしてよいか。だめなら、その理由。 */
export function blocked(tree, ids, before) {
  const moving = new Set(ids), rest = tree.filter((t) => !moving.has(t.id));
  const at = before ? rest.findIndex((t) => t.id === before) : rest.length;
  const above = new Set(rest.slice(0, at).map((t) => t.id));
  const name = (id) => tree.find((t) => t.id === id)?.name || id;
  for (const t of tree.filter((x) => moving.has(x.id)))
    for (const d of t.uses) if (!moving.has(d) && !above.has(d) && tree.some((x) => x.id === d)) return `${t.name} は ${name(d)} を使うので、その上へは動かせません`;
  for (const t of rest.slice(0, at))
    for (const d of t.uses) if (moving.has(d)) return `${t.name} が ${name(d)} を使うので、その下へは動かせません`;
  return null;
}

/** 行のドラッグ。離した所で drop(動かす ID の並び, この前に入れる ID | null) を呼ぶ。スケッチはフィーチャーと一緒に動く。 */
export function startRowDrag(down, id, drop) {
  if (down.button !== 0 || down.target.closest(".fold, input")) return;
  const list = document.querySelector("#tree"), row = down.currentTarget;
  let active = false, target;                                     // target: { before, reason }
  const { children } = treeGroups(app.state), tree = app.state.tree;
  const ids = tree.filter((t) => t.id === id || (children[id] || []).some((c) => c.id === t.id)).map((t) => t.id);
  const clear = () => list.querySelectorAll(".drop-before, .drop-after").forEach((x) => x.classList.remove("drop-before", "drop-after"));
  const move = (e) => {
    if (!active && Math.abs(e.clientY - down.clientY) < 5) return;
    active = true; row.classList.add("moving"); clear();
    const rows = [...list.querySelectorAll("li.item[data-id]:not([data-child])")];
    const next = rows.find((r) => { const b = r.getBoundingClientRect(); return e.clientY < b.top + b.height / 2; });
    const before = next?.dataset.id === id ? undefined : next ? tree[Number(next.dataset.index)].id : null;
    if (before === undefined) { target = null; list.classList.remove("no-drop"); return; }
    target = { before, reason: blocked(tree, ids, before) };
    list.classList.toggle("no-drop", !!target.reason);
    if (!target.reason) next ? next.classList.add("drop-before") : rows.at(-1).classList.add("drop-after");
  };
  const finish = (e) => {
    document.removeEventListener("pointermove", move); document.removeEventListener("pointerup", finish); document.removeEventListener("keydown", key, true);
    clear(); row.classList.remove("moving"); list.classList.remove("no-drop");
    if (!active) return;
    window.addEventListener("click", (c) => c.stopPropagation(), { capture: true, once: true });        // ドラッグの終わりを、選択のクリックにしない
    setTimeout(() => window.dispatchEvent(new Event("click")), 0);
    if (!e || !target) return;
    if (target.reason) { toast(target.reason, true); return; }
    const rest = tree.filter((t) => !ids.includes(t.id)), order = tree.map((t) => t.id).join();
    const at = target.before ? rest.findIndex((t) => t.id === target.before) : rest.length;
    const after = [...rest.slice(0, at).map((t) => t.id), ...ids, ...rest.slice(at).map((t) => t.id)].join();
    if (after !== order) drop(ids, target.before);
  };
  const key = (e) => { if (e.key === "Escape") { e.stopPropagation(); finish(null); } };
  document.addEventListener("pointermove", move); document.addEventListener("pointerup", finish); document.addEventListener("keydown", key, true);
}
