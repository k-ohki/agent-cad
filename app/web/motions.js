// 手で動かすときの動き（D173・D175）の画面: 扉・引き出し・ボタンを付け、つまみで試す。軸の計算は本体の側（asm.motion_try で下見、asm.motion で決定）。
//
// 本体の画面とは asm.tool（アセンブリの道具の差し込み口。tape.js と同じ）だけでつながる。試している間の姿勢は画面の中だけのもので、終わると元に戻る
import { $, act, app, asm, el, fill, rpc, toast, viewer } from "./core.js";
import { mul4, rotAbout } from "./asm.js";
import { asmIdle, renderAsmProps } from "./asm_ui.js";
import { looseSection, sequenceSection, setDisplay, toggleLoose } from "./motion_steps.js";

const KINDS = {
  hinge: { label: "扉（回る）", name: "扉", max: 90, unit: "°", axis: "回る軸", hint: "軸になる円筒の面を 1 つ、または平らな面を 2 つ（交わる線が軸になる。扉なら、側面と裏の面）" },
  slide: { label: "引き出し（滑る）", name: "引き出し", max: 300, unit: "mm", axis: "動く向き", hint: "面をクリック（平らな面なら、面の向く方へ動く）" },
  button: { label: "ボタン（押す）", name: "ボタン", max: 3, unit: "mm", axis: "押す向き", hint: "押す面をクリック（面の奥へ入る）" },
};
const LAMP = "#ffd27a";
const DRAFT = "";                                               // 作っている途中の動きの ID
const num = (v) => String(+v.toFixed(3));
const own = ({ kind, origin, dir }, v) => (kind === "hinge" ? rotAbout({ origin, dir }, v * Math.PI / 180) : [1, 0, 0, dir[0] * v, 0, 1, 0, dir[1] * v, 0, 0, 1, dir[2] * v, 0, 0, 0, 1]);

class MotionTool {
  constructor() {
    this.clicks = true;                                         // 部品はつかめないが、面のクリックは受け取る
    this.values = {}; this.on = new Set();                      // 動き → 今の値、入っているボタン
    this.draft = null; this.picking = null; this.turn = 0;
    this.remember();
  }

  remember() { this.saved = asm.st.components.map((c) => [c.id, c.matrix]); }

  /** 今の動きの一覧。編集中のものは、書きかけの内容にする。 */
  get motions() {
    const d = this.draft, all = asm.st.motions;
    return !d ? all : d.id === DRAFT ? [...all, d] : all.map((m) => (m.id === d.id ? d : m));
  }

  // ------------------------------------------------------------ 試す（画面の中だけ）
  /** 載っている相手から順に、動き m までを掛けたもの。 */
  chain(m) {
    const base = m.on && this.motions.find((x) => x.id === m.on), mine = m.dir ? own(m, this.values[m.id] ?? 0) : null;
    const under = base ? this.chain(base) : null;
    return under && mine ? mul4(under, mine) : under || mine;
  }

  show() {
    const move = new Map(this.motions.flatMap((m) => m.parts.map((p) => [p, this.chain(m)])));
    for (const [id, matrix] of this.saved) Object.assign(asm.comp(id) || {}, { matrix: move.get(id) ? mul4(move.get(id), matrix) : matrix });
    asm.rebuild();
  }

  set(id, v) { this.values[id] = v; this.show(); }

  isLit(m) { return m.kind === "button" ? this.on.has(m.id) : Math.abs(this.values[m.id] ?? 0) > 1e-9; }

  /** ボタンを押す: 入・切を替え、動かす相手を開け閉めする。 */
  push(m) {
    if (m.latching) this.on.has(m.id) ? this.on.delete(m.id) : this.on.add(m.id);
    for (const id of m.drives ?? []) {
      const target = this.motions.find((x) => x.id === id);
      if (target) this.values[id] = this.values[id] ? 0 : target.max;
    }
    this.show(); this.render();
  }

  // ------------------------------------------------------------ 編集
  edit(m) {
    this.values = {}; this.on.clear();
    this.draft = { lamps: [], drives: [], ...structuredClone(m) }; this.picking = m.id === DRAFT ? "parts" : null;
    this.retry();
  }

  create(kind) {
    const { name, max } = KINDS[kind], used = new Set(asm.st.motions.map((m) => m.name));
    const names = [name, ...Array.from({ length: used.size + 1 }, (_, i) => `${name} ${i + 2}`)];
    this.edit({ id: DRAFT, name: names.find((n) => !used.has(n)), kind, parts: [], axis: [], flip: false, min: 0, max, latching: false });
  }

  params() {
    const { id, name, kind, parts, on, axis, flip, min, max, speed, force, latching, lamps, drives } = this.draft;
    return { id: id || undefined, name, kind, parts, on: on || undefined, axis, flip, min, max, speed, force: kind === "hinge" ? force : null, latching, lamps, drives };
  }

  /** 軸を調べ直して描く。 */
  async retry() {
    const turn = ++this.turn, d = this.draft;
    if (d.parts.length || d.axis.length) {
      try { Object.assign(d, await rpc("asm.motion_try", this.params())); } catch (e) { Object.assign(d, { origin: null, dir: null, error: e.message }); }
    } else Object.assign(d, { origin: null, dir: null, error: null });
    if (turn !== this.turn || asm.tool !== this || this.draft !== d) return;
    this.show(); this.render(); viewer.redraw();
  }

  pick({ comp, face }) {
    const d = this.draft;
    if (!d && this.picking === "loose") { toggleLoose(comp); return; }
    if (!d && Number.isInteger(this.picking)) { const i = this.picking; this.picking = null; setDisplay(i, [comp, face]); return; }
    if (!d) {                                                   // 一覧では、その部品の動きを開く
      const m = asm.st.motions.find((x) => x.parts.includes(comp));
      if (m) this.edit(m); else toast("この部品には、まだ動きがありません。右の「足す」から種類を選んでください");
      return;
    }
    if (this.picking === "axis") {
      const at = d.axis.findIndex(([c, f]) => c === comp && f === face);
      if (at >= 0) d.axis.splice(at, 1); else d.axis = [...d.axis.slice(d.kind === "hinge" ? -1 : 1), [comp, face]];
    } else if (this.picking === "lamps") {
      const at = d.lamps.findIndex((l) => l.part === comp);
      if (at >= 0) d.lamps.splice(at, 1); else d.lamps.push({ part: comp, color: LAMP });
    } else if (this.picking === "parts") {
      const at = d.parts.indexOf(comp);
      if (at >= 0) d.parts.splice(at, 1);
      else {
        d.parts.push(comp);
        if (!d.axis.length && d.kind !== "hinge") d.axis = [[comp, face]];  // 引き出しの前板・ボタンの表をクリックすれば、向きも決まる
      }
    } else return;
    this.retry();
  }

  async done() {
    document.activeElement?.blur?.();                           // 打ちかけの値を入れる
    const { id } = this.draft;
    this.busy = true;
    const st = await act("asm.motion", this.params());
    this.busy = false;
    if (st) { this.back(); toast(id ? "動きを変えました" : "動きを付けました。つまみで試せます"); }
  }

  /** 一覧に戻る。 */
  back() { this.draft = this.picking = null; this.values = {}; this.on.clear(); this.remember(); this.show(); this.render(); viewer.redraw(); }

  async remove(m) { await act("asm.delete", { ids: [m.id] }); }

  /** 新しい状態（姿勢はもう新しい）。編集中の部品が消えていれば外す。 */
  update() {
    this.remember();
    const d = this.draft, here = (id) => !!asm.comp(id);
    if (!d) { this.show(); return; }
    if (d.id !== DRAFT && !asm.st.motions.some((m) => m.id === d.id)) { this.draft = null; this.show(); return; }
    d.parts = d.parts.filter(here); d.lamps = d.lamps.filter((l) => here(l.part)); d.axis = d.axis.filter(([c]) => here(c));
    this.retry();
  }

  /** 元の姿勢に戻す。 */
  end() {
    asm.tool = null; $("#btn-motions").classList.remove("on");
    for (const [id, matrix] of this.saved) Object.assign(asm.comp(id) || {}, { matrix });
    asm.rebuild(); viewer.redraw();
  }

  quit() { this.end(); renderAsmProps(); }

  key(e) {
    if (e.key === "Escape") { if (this.draft) this.back(); else this.quit(); return true; }
    if (e.key === "Enter" && this.draft) { this.done(); return true; }
    return false;
  }

  /** 編集中の動きの軸（回る軸は線、滑る・押すは矢印）。 */
  draw() {
    const d = this.draft; if (!d?.dir) return;
    const base = d.on && this.motions.find((x) => x.id === d.on), under = base && this.chain(base);
    const at = (p) => (under ? [0, 4, 8].map((k) => under[k] * p[0] + under[k + 1] * p[1] + under[k + 2] * p[2] + under[k + 3]) : p);
    const item = viewer.scene.items.find((x) => asm.faceRef[x.firstFace]?.[0] === d.parts[0]);
    const half = item ? Math.hypot(...[0, 1, 2].map((k) => item.box[1][k] - item.box[0][k])) / 2 : 50, L = Math.max(half, 10);
        // 回る軸は、部品の高さに合わせて描く（軸の上の点は、どこでもよい）
    const mid = item && d.kind === "hinge" ? [0, 1, 2].reduce((s, k) => s + ((item.box[0][k] + item.box[1][k]) / 2 - d.origin[k]) * d.dir[k], 0) : 0;
    const point = (t) => viewer.project(at(d.origin.map((v, k) => v + (mid + t) * d.dir[k])));
    const a = point(d.kind === "hinge" ? -L : 0), b = point(L); if (!a || !b) return;
    const ctx = $("#overlay").getContext("2d"), w = Math.atan2(b[1] - a[1], b[0] - a[0]);
    ctx.save(); ctx.strokeStyle = ctx.fillStyle = "#e0701a"; ctx.lineWidth = 2;
    if (d.kind === "hinge") ctx.setLineDash([12, 4, 3, 4]);
    ctx.beginPath(); ctx.moveTo(...a); ctx.lineTo(...b); ctx.stroke();
    if (d.kind !== "hinge") {
      ctx.beginPath(); ctx.moveTo(...b);
      for (const s of [-0.4, 0.4]) ctx.lineTo(b[0] - 12 * Math.cos(w + s), b[1] - 12 * Math.sin(w + s));
      ctx.fill();
    }
    ctx.restore();
  }

  // ------------------------------------------------------------ 右のパネル
  render() { if (this.draft) this.renderDraft(); else this.renderList(); }

  /** つまみ（扉・引き出し）か、押すボタン。 */
  trial(m) {
    if (!m.dir) return null;
    if (m.kind === "button") return el("button", { class: "motion-push", title: "押してみる", onclick: () => this.push(m) }, m.latching ? (this.on.has(m.id) ? "押す（入）" : "押す（切）") : "押す");
    const shown = el("span", { class: "unit" }), label = () => { shown.textContent = `${num(this.values[m.id] ?? 0)} ${KINDS[m.kind].unit}`; };
    label();
    return el("div", { class: "row" }, el("input", { type: "range", class: "motion-try", min: m.min, max: m.max, step: "any", value: this.values[m.id] ?? 0, title: "動かしてみる",
      oninput: (e) => { this.set(m.id, +e.target.value); label(); } }), shown);
  }

  renderList() {
    $("#prop-title").textContent = "動きの設定";
    const row = (m) => el("li", { class: "motion", "data-motion": m.id },
      el("div", { class: "row" }, el("span", { class: "name link", title: "クリックで編集", onclick: () => this.edit(m) }, m.name), el("span", { class: "tag" }, KINDS[m.kind].label),
        ...(m.lamps ?? []).map((l) => el("span", { class: "motion-lamp", title: `${l.part} が光る`, style: `background:${this.isLit(m) ? l.color : "transparent"};border-color:${l.color}` })),
        el("button", { title: "消す", onclick: () => this.remove(m) }, "×")),
      m.error ? el("div", { class: "tag err" }, m.error) : null, this.trial(m));
    fill($("#prop"),
      el("div", { class: "confirm" }, el("button", { class: "ok", id: "btn-motions-ok", title: "終わる（Esc）。試した姿勢は元に戻る", onclick: () => this.quit() }, "✓ 終了")),
      el("ul", { class: "facelist" }, asm.st.motions.length ? asm.st.motions.map(row) : el("li", { class: "tag" }, "まだ動きがありません")),
      el("h3", {}, "足す"),
      el("div", { class: "btns" }, Object.entries(KINDS).map(([kind, k]) => el("button", { "data-add-motion": kind, onclick: () => this.create(kind) }, k.label))),
      looseSection(this.picking === "loose", () => { this.picking = this.picking ? null : "loose"; this.render(); }),
      asm.st.motions.length ? sequenceSection(this.picking, (i) => { this.picking = this.picking === i ? null : i; this.render(); }) : null,
      el("div", { class: "hint howto" }, "扉・引き出し・ボタンの動きを付けると、Vision Pro の部屋に置いて手で動かせます。何も付けなければ、合致が残している動き（回る・滑る）で動きます。保存の右の ▾ から「Vision Pro（cadscene）で書き出し…」を選びます。"
        + " つまみで試しても、部品の位置は変わりません。部品をクリックすると、その動きを編集します。"));
  }

  renderDraft() {
    const d = this.draft, K = KINDS[d.kind], isButton = d.kind === "button";
    $("#prop-title").textContent = d.id === DRAFT ? `動きを足す: ${K.label}` : `動きを編集: ${d.name}`;
    const number = (key, label) => el("div", { class: "param" }, el("label", {}, label), el("div", { class: "row" }, el("input", { type: "text", size: 7, id: `motion-${key}`, value: num(d[key]), onchange: (e) => {
      const v = Number(e.target.value); if (e.target.value.trim() !== "" && Number.isFinite(v)) d[key] = v;
      this.values[d.id] = Math.min(d.max, Math.max(d.min, this.values[d.id] ?? 0)); this.show(); this.render();
    } }), el("span", { class: "unit" }, K.unit)));
    /** 空欄にできる値（空 = 決めない）。 */
    const optional = (key, label, unit, title) => el("div", { class: "param" }, el("label", { title }, label), el("div", { class: "row" }, el("input", { type: "text", size: 7, id: `motion-${key}`, title, placeholder: "自動",
      value: d[key] == null ? "" : num(d[key]), onchange: (e) => { const t = e.target.value.trim(), v = Number(t); if (t === "") d[key] = null; else if (Number.isFinite(v)) d[key] = v; this.render(); } }), el("span", { class: "unit" }, unit)));
    const check = (key, label, title = "") => el("label", { class: "chk", title }, el("input", { type: "checkbox", id: `motion-${key}`, checked: d[key], onchange: (e) => { d[key] = e.target.checked; this.retry(); } }), label);
    /** 3D のクリックで選ぶ欄。押した欄が、クリックを受け取る。 */
    const picker = (key, label, empty, items) => el("div", { class: `motion-pick${this.picking === key ? " on" : ""}`, "data-pick": key },
      el("button", { class: this.picking === key ? "on" : "", title: "押してから、3D で選ぶ（もう一度クリックで外れる）", onclick: () => { this.picking = this.picking === key ? null : key; this.render(); } }, label),
      el("ul", { class: "facelist" }, items.length ? items : el("li", { class: "tag" }, empty)));
    const item = (text, off, ...more) => el("li", {}, el("span", { class: "name", title: text }, text), ...more, el("button", { title: "外す", onclick: () => { off(); this.retry(); } }, "×"));
    const others = asm.st.motions.filter((m) => m.id !== d.id), targets = others.filter((m) => m.kind !== "button");
    fill($("#prop"),
      el("div", { class: "confirm" }, el("button", { class: "ok", id: "btn-motion-ok", title: "決定 (Enter)", disabled: !d.dir || !d.parts.length, onclick: () => this.done() }, "✓ OK"),
        el("button", { class: "cancel", id: "btn-motion-cancel", title: "やめる (Esc)", onclick: () => this.back() }, "✗ キャンセル")),
      el("div", { class: "param" }, el("label", {}, "名前"), el("input", { type: "text", id: "motion-name", value: d.name, onchange: (e) => { d.name = e.target.value; } })),
      picker("parts", "動く部品", "3D で部品をクリック（取っ手など、いっしょに動くものも）", d.parts.map((p, i) => item(p, () => d.parts.splice(i, 1)))),
      picker("axis", K.axis, d.dir ? "合致が残している動きを使います" : K.hint, d.axis.map(([c, f], i) => item(`${c} / ${f}`, () => d.axis.splice(i, 1)))),
      d.error && d.parts.length ? el("div", { class: "tag err", id: "motion-error" }, d.error) : null,
      check("flip", "向きを反転"),
      isButton ? null : number("min", "最小（今の位置が 0）"), number("max", isButton ? "押し込む量" : "最大"),
      isButton ? null : optional("speed", "ひとりでに動く速さ", `${K.unit}/秒`, "ボタンや手順で動くときの速さ。空なら、端から端まで 0.8 秒"),
      d.kind === "hinge" ? optional("force", "押しつける力の上限", "N·mm", "入れると、力で動き、物に当たると止まる（つかむ爪など）。空なら、決めた位置まで必ず動く") : null,
      d.dir && !isButton ? el("div", { class: "param" }, el("label", {}, "試す"), this.trial(d)) : null,
      others.length ? el("div", { class: "param" }, el("label", {}, "載っている相手"), el("select", { id: "motion-on", title: "扉に付いたボタンなら、その扉。相手といっしょに動く", onchange: (e) => { d.on = e.target.value || null; this.show(); viewer.redraw(); } },
        el("option", { value: "" }, "なし（動かない所に付いている）"), others.map((m) => el("option", { value: m.id, selected: m.id === d.on }, m.name)))) : null,
      isButton ? check("latching", "押すたびに入・切が替わる", "切なら、押している間だけ入") : null,
      isButton && targets.length ? el("div", { class: "param" }, el("label", {}, "押すと開け閉めする"), targets.map((m) => el("label", { class: "chk" }, el("input", { type: "checkbox", "data-drives": m.id, checked: d.drives.includes(m.id),
        onchange: (e) => { d.drives = e.target.checked ? [...d.drives, m.id] : d.drives.filter((x) => x !== m.id); } }), m.name))) : null,
      picker("lamps", isButton ? "入のとき光る部品" : "開いている間光る部品", "なし", d.lamps.map((l, i) => item(l.part, () => d.lamps.splice(i, 1),
        el("input", { type: "color", value: l.color, title: "光る色", onchange: (e) => { l.color = e.target.value; } })))));
  }
}

$("#btn-motions").onclick = async () => {
  if (asm.tool) { asm.tool.end(); renderAsmProps(); return; }
  if (app.state?.kind !== "assembly") return;
  await asmIdle();
  asm.tool = new MotionTool();
  $("#btn-motions").classList.add("on"); renderAsmProps();
};
