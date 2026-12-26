// プーリーに掛けたテープ（D168）の画面。経路の計算は本体の側（asm.tape_try で下見、asm.tape で決定）で、ここは通る順と設定を集めるだけ。
//
// 本体の画面とは asm.tool（アセンブリの道具の差し込み口）だけでつながる: pick = 面のクリック、render = 右のパネル、key、draw、update、end、still
import { $, act, asm, app, decodeMesh, el, fill, rpc, toast, viewer } from "./core.js";
import { mul4, rotAbout } from "./asm.js";
import { asmIdle, renderAsmProps } from "./asm_ui.js";

const METER = 1000;
const num = (v, digits = 1) => String(+v.toFixed(digits));

class TapeTool {
  /** row = 変えるテープの部品（省くと、新しく作る）。 */
  constructor(row) {
    this.id = row?.id;
    this.width = row?.tape.width ?? 30; this.thickness = row?.tape.thickness ?? 0.1;
    this.stops = (row?.tape.stops ?? []).map((s) => ({ side: null, turns: 0, flip: false, wound: 0, ...s }));
    this.made = null; this.turn = 0;                            // 下見の結果と、その番号（遅れて届いた古い返事を捨てる）
    this.retry();
  }

  isReel(i) { return i === 0 || i === this.stops.length - 1; }

  params() {
    return { width: this.width, thickness: this.thickness, stops: this.stops.map(({ comp, face, side, turns, flip, wound }, i) =>
      ({ comp, face, side, flip: i > 0 && flip, turns: this.isReel(i) ? 0 : turns, wound: this.isReel(i) ? wound : 0 })) };
  }

  async retry() {
    const turn = ++this.turn;
    let made = null;
    if (this.stops.length > 1) {
      try { made = await rpc("asm.tape_try", this.params()); } catch (e) { made = { error: e.message }; }
    }
    if (turn !== this.turn || asm.tool !== this) return;
    this.made = made; renderAsmProps(); viewer.redraw();
  }

  pick({ comp, face }) {
    const at = this.stops.findIndex((s) => s.comp === comp && s.face === face);
    if (at >= 0) this.stops.splice(at, 1);
    else if (asm.comp(comp)?.tape) { toast("テープには掛けられません。プーリーの円筒の面を選んでください", true); return; }
    else this.stops.push({ comp, face, side: null, turns: 0, flip: false, wound: 10 * METER });
    this.retry();
  }

  /** 部品が動いた・消えた。 */
  update() { this.stops = this.stops.filter((s) => asm.comp(s.comp)); this.retry(); }

  end() { asm.tool = null; $("#btn-tape").classList.remove("on"); viewer.redraw(); }

  async done() {
    document.activeElement?.blur?.();                           // 打ちかけの値を入れる
    if (this.stops.length < 2) { toast("円筒の面を 2 つ以上選んでください（最初と最後がリール）", true); return; }
    this.busy = true;
    const st = await act("asm.tape", { ...this.params(), id: this.id });
    this.busy = false;
    if (!st) return;
    this.end(); renderAsmProps();
  }

  key(e) {
    if (e.key === "Escape") { this.end(); renderAsmProps(); return true; }
    if (e.key === "Enter") { this.done(); return true; }
    return false;
  }

  /** 下見の線と、通る順の番号。 */
  draw() {
    const ctx = $("#overlay").getContext("2d");
    ctx.save(); ctx.strokeStyle = "#e0701a"; ctx.lineWidth = 2; ctx.lineJoin = "round";
    for (const rail of this.made?.rails ?? []) {
      ctx.beginPath(); let pen = false;
      for (const p of rail) { const q = viewer.project(p); if (!q) { pen = false; continue; } pen ? ctx.lineTo(...q) : ctx.moveTo(...q); pen = true; }
      ctx.stroke();
    }
    ctx.font = "bold 12px sans-serif"; ctx.textAlign = "center"; ctx.textBaseline = "middle";
    this.stops.forEach((s, i) => {
      const item = viewer.scene.items.find((x) => asm.faceRef[x.firstFace]?.[0] === s.comp);
      const q = item && viewer.project([0, 1, 2].map((k) => (item.box[0][k] + item.box[1][k]) / 2)); if (!q) return;
      ctx.fillStyle = "#e0701a"; ctx.beginPath(); ctx.arc(q[0], q[1], 10, 0, 7); ctx.fill();
      ctx.fillStyle = "#fff"; ctx.fillText(String(i + 1), q[0], q[1] + 0.5);
    });
    ctx.restore();
  }

  render() {
    const made = this.made, good = made && !made.error, n = this.stops.length;
    $("#prop-title").textContent = this.id ? `テープ: ${this.id}` : "テープ";
    const number = (id, value, unit, set, title = "") => el("div", { class: "row" }, el("input", { type: "text", size: 6, id, value: num(value, 4), title, onchange: (e) => {
      const v = Number(e.target.value);
      if (e.target.value.trim() === "" || !Number.isFinite(v) || v < 0) { renderAsmProps(); return; }
      set(v); this.retry();
    } }), el("span", { class: "unit" }, unit));
    const about = (i) => {
      const p = good && made.passed[i]; if (!p) return "";
      const off = Math.abs(p.offset[0]) > Math.abs(p.offset[1]) ? p.offset[0] : p.offset[1];
      return [this.isReel(i) ? `巻き径 ${num(2 * p.radius)}` : `巻き付き ${num(p.wrap)}°`, Math.abs(p.twist) > 0.05 && `手前でひねり ${num(p.twist)}°`,
        Math.abs(p.lean) > 0.05 && `傾き ${num(p.lean)}°`, Math.abs(off) > 0.05 && `中央から ${num(off)}`].filter(Boolean).join("・");
    };
    const row = (s, i) => {
      const button = (label, title, run, off = false, on = false) => el("button", { title, disabled: off, class: on ? "on" : "", onclick: () => { run(); this.retry(); } }, label);
      const swap = (j) => { [this.stops[i], this.stops[j]] = [this.stops[j], this.stops[i]]; };
      return el("li", { class: "tape-stop" },
        el("div", { class: "row" }, el("b", {}, `${i + 1}`), el("span", { class: "name", title: s.face }, `${i === 0 || (i === n - 1 && n > 1) ? "リール " : ""}${s.comp}`),
          button("⟲", "回る向きを逆にする（反対側を通す）", () => { s.side = -(good ? made.stops[i].side : s.side ?? 1); }),
          button("↑", "1 つ前へ", () => swap(i - 1), i === 0), button("×", "外す", () => this.stops.splice(i, 1))),
        this.isReel(i) ? el("div", { class: "row" }, el("label", {}, "巻いた長さ"), number(`tape-wound-${i}`, s.wound / METER, "m", (v) => { s.wound = v * METER; }))
          : el("div", { class: "row" }, el("label", {}, "余分に巻く"), number(`tape-turns-${i}`, s.turns, "周", (v) => { s.turns = Math.round(v); }, "らせんに巻く回数。0 なら、触れて曲がるだけ")),
        i > 0 ? el("label", { class: "chk" }, el("input", { type: "checkbox", checked: s.flip, onchange: (e) => { s.flip = e.target.checked; this.retry(); } }), "手前で裏返す（ひねりの向きを逆に）") : null,
        el("div", { class: "tag" }, about(i)));
    };
    fill($("#prop"),
      el("div", { class: "confirm" }, el("button", { class: "ok", id: "btn-tape-ok", title: "決定 (Enter)", disabled: !good, onclick: () => this.done() }, "✓ OK"),
        el("button", { class: "cancel", title: "やめる (Esc)", onclick: () => { this.end(); renderAsmProps(); } }, "✗ キャンセル")),
      made?.error ? el("div", { class: "tag err", id: "tape-error" }, made.error) : null,
      ...(made?.notes ?? []).map((t) => el("div", { class: "tag err" }, t)),
      good ? el("div", { id: "tape-length" }, `リールの間の長さ ${num(made.length)} mm`) : null,
      el("div", { class: "param" }, el("label", {}, "幅"), number("tape-width", this.width, "mm", (v) => { this.width = v; })),
      el("div", { class: "param" }, el("label", {}, "厚さ"), number("tape-thickness", this.thickness, "mm", (v) => { this.thickness = v; })),
      el("h3", {}, "通る順"),
      el("ul", { class: "facelist" }, n ? this.stops.map(row) : el("li", { class: "tag" }, "3D で、テープが触れる円筒の面を順にクリック")),
      el("div", { class: "hint howto" }, "最初と最後がリールです。もう一度クリックすると外れます。テープは、ピンと張った線になります。プーリーの軸が平行でなければひねり、"
        + "軸の向きにずれていれば斜め（らせん）に掛かります。「中央から」は、幅の中央からのずれ（mm）です。プーリーを動かすと、テープも付いてきます。"));
  }
}

/** テープを送ってみる（「動かしてみる」。D169）。形と回転は本体に聞き（asm.tape_run）、画面の中だけで動かす。やめると元に戻る。 */
class TapeRun {
  constructor(row) {
    this.id = row.id; this.source = row.source; this.still = true;
    this.saved = asm.st.components.map((c) => [c.id, c.matrix]); this.shape = asm.parts[row.source];
    this.by = 0; this.way = 0; this.speed = 6;                  // 送った長さ（mm）、進む向き（1 / -1、0 = 止まっている）、速さ（m/分）
    this.now = null; this.error = null; this.want = 0; this.busy = false;
  }

  /** 頼まれた長さ（want）まで描く。動いている間は、描き終わるたびに、かかった時間の分だけ進める。 */
  async pump() {
    if (this.busy) return;
    this.busy = true;
    let last = performance.now();
    while (asm.tool === this && this.want !== null) {
      const by = this.want; this.want = null;
      try { this.show(by, await rpc("asm.tape_run", { id: this.id, by })); } catch (e) { this.error = e.message; this.way = 0; if (asm.tool === this) this.label(); }
      if (!this.way) continue;
      await new Promise(requestAnimationFrame);
      const t = performance.now(), dt = Math.min(0.1, (t - last) / 1000); last = t;
      if (!this.way || this.want !== null) continue;
      const [least, most] = this.now.range, next = Math.min(most, Math.max(least, this.by + this.way * this.speed * METER / 60 * dt));
      if (next === this.by) { this.way = 0; this.label(); } else this.want = next;
    }
    this.busy = false;
  }

  show(by, now) {
    if (asm.tool !== this) return;
    this.by = by; this.now = now; this.error = null;
    const turned = new Set();                                   // 同じ部品の面を 2 回通っても、回すのは 1 回
    for (const t of now.turns) {
      const c = asm.comp(t.comp); if (!c || turned.has(t.comp)) continue;
      turned.add(t.comp);
      c.matrix = mul4(rotAbout(t, t.angle), this.saved.find(([id]) => id === t.comp)[1]);
    }
    asm.parts[this.source] = Object.assign(decodeMesh(now.mesh), { passing: true, partColor: this.shape.partColor, faceColors: this.shape.faceColors });
    asm.rebuild(); this.label();
  }

  go(way) { this.way = this.way === way ? 0 : way; this.want ??= this.by; this.label(); this.pump(); }
  to(by) { this.way = 0; this.want = by; this.pump(); }

  /** 元の姿勢と形に戻す。 */
  end() {
    asm.tool = null; asm.parts[this.source] = this.shape;
    for (const [id, m] of this.saved) Object.assign(asm.comp(id) || {}, { matrix: m });
    asm.rebuild(); $("#btn-tape").classList.remove("on");
  }

  /** 新しい状態が来たら終わり。姿勢はもう新しい。形は、状態に入っていなければ前のものに戻す。 */
  update() {
    asm.tool = null;
    if (asm.parts[this.source]?.passing) { asm.parts[this.source] = this.shape; asm.rebuild(); }
  }
  pick() {}

  quit() { this.end(); renderAsmProps(); }

  key(e) {
    if (e.key === "Escape") this.quit();
    return e.key === "Escape";
  }

  /** 回っていることが分かるように、軸から外側までの針を描く（円筒だけの部品では、回転が見えない）。 */
  draw() {
    const ctx = $("#overlay").getContext("2d");
    ctx.save(); ctx.strokeStyle = ctx.fillStyle = "#e0701a"; ctx.lineWidth = 2;
    for (const { origin: o, dir, radius, angle } of this.now?.turns ?? []) {
      const u = Math.abs(dir[0]) < 0.9 ? [0, dir[2], -dir[1]] : [-dir[2], 0, dir[0]], L = Math.hypot(...u), R = rotAbout({ origin: o, dir }, angle);
      const p = u.map((v, k) => o[k] + v / L * radius), q = [0, 4, 8].map((k) => R[k] * p[0] + R[k + 1] * p[1] + R[k + 2] * p[2] + R[k + 3]);
      const a = viewer.project(o), b = viewer.project(q); if (!a || !b) continue;
      ctx.beginPath(); ctx.moveTo(...a); ctx.lineTo(...b); ctx.stroke();
      ctx.beginPath(); ctx.arc(...a, 3, 0, 7); ctx.fill();
    }
    ctx.restore();
  }

  /** 送るたびに変わる所だけを書き直す。 */
  label() {
    if (!$("#tape-by")) return;
    for (const [id, way, mark] of [["#tape-back", -1, "◀"], ["#tape-go", 1, "▶"]]) {
      const b = $(id), on = this.way === way;
      b.classList.toggle("on", on); if (b.textContent !== (on ? "⏸" : mark)) b.textContent = on ? "⏸" : mark;
    }
    fill($("#tape-state"), this.error ? el("div", { class: "tag err" }, this.error) : null);
    if (!this.now) return;
    const { range, wound, turns } = this.now, by = $("#tape-by"), n = turns.length - 1;
    [by.min, by.max] = range; by.value = this.by;
    $("#tape-sent").textContent = `${num(this.by / METER, 2)} m`;
    fill($("#tape-turns"), turns.map((t, i) => el("li", { class: "tape-stop" }, el("div", {}, el("b", {}, `${i + 1} `), `${i === 0 || i === n ? "リール " : ""}${t.comp}`),
      el("div", { class: "tag" }, [`${num(Math.abs(t.pace) * this.speed * METER / (2 * Math.PI), 1)} 回転/分`, `${num(t.angle / (2 * Math.PI), 2)} 回転`,
        i === 0 && `巻き径 ${num(2 * t.radius, 2)}・残り ${num(wound[0] / METER, 2)} m`, i === n && `巻き径 ${num(2 * t.radius, 2)}・${num(wound[1] / METER, 2)} m`].filter(Boolean).join("・")))));
  }

  render() {
    $("#prop-title").textContent = `動かしてみる: ${this.id}`;
    fill($("#prop"),
      el("div", { class: "row tape-run" }, el("button", { id: "tape-back", title: "逆に送る（もう一度で止まる）", onclick: () => this.go(-1) }, "◀"),
        el("button", { id: "tape-go", title: "送る（もう一度で止まる）", onclick: () => this.go(1) }, "▶"), el("span", { id: "tape-sent" }, "0 m"),
        el("button", { id: "tape-end", title: "終わる（Esc）。元の姿勢に戻る", onclick: () => this.quit() }, "終わる")),
      el("input", { type: "range", id: "tape-by", min: 0, max: 0, step: "any", value: 0, title: "送った長さ", oninput: (e) => this.to(+e.target.value), onkeydown: (e) => this.key(e) }),
      el("div", { class: "param" }, el("label", {}, "速さ"), el("div", { class: "row" }, el("input", { type: "text", size: 6, id: "tape-speed", value: num(this.speed, 3), onchange: (e) => {
        const v = Number(e.target.value); if (Number.isFinite(v) && v > 0) this.speed = v;
        e.target.value = num(this.speed, 3); this.label();
      } }), el("span", { class: "unit" }, "m/分"))),
      el("div", { id: "tape-state" }), el("ul", { class: "facelist", id: "tape-turns" }),
      el("div", { class: "hint howto" }, "テープを送ると、リールとプーリーが滑らずに回り、巻き径が変わります。テープの線は 50 mm ごとの目印、橙の針は軸の回転です。回るのは、テープを掛けた部品だけです。CAD データは変わりません。"));
    this.label();
  }
}

/** 道具を始める。row = 変えるテープの部品。 */
async function start(row) {
  if (app.state?.kind !== "assembly") return;
  await asmIdle();
  asm.tool = new TapeTool(row);
  $("#btn-tape").classList.add("on"); renderAsmProps(); viewer.redraw();
}

asm.playTool = async (row) => {
  await asmIdle();
  asm.tool = new TapeRun(asm.comp(row.id));
  renderAsmProps(); asm.tool.pump();
};
asm.editTool = start;                                           // 部品の一覧で、テープの名前をクリック
$("#btn-tape").onclick = () => { if (asm.tool) { asm.tool.end(); renderAsmProps(); } else start(); };
