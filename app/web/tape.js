// プーリーに掛けたテープ（D168）の画面。経路の計算は本体の側（asm.tape_try で下見、asm.tape で決定）で、ここは通る順と設定を集めるだけ。
//
// 本体の画面とは asm.tool（アセンブリの道具の差し込み口）だけでつながる: pick = 面のクリック、render = 右のパネル、key、draw、update、end
import { $, act, asm, app, el, fill, rpc, toast, viewer } from "./core.js";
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
      el("div", { class: "hint" }, "最初と最後がリールです。もう一度クリックすると外れます。テープは、ピンと張った線になります。プーリーの軸が平行でなければひねり、"
        + "軸の向きにずれていれば斜め（らせん）に掛かります。「中央から」は、幅の中央からのずれ（mm）です。プーリーを動かすと、テープも付いてきます。"));
  }
}

/** 道具を始める。row = 変えるテープの部品。 */
async function start(row) {
  if (app.state?.kind !== "assembly") return;
  await asmIdle();
  asm.tool = new TapeTool(row);
  $("#btn-tape").classList.add("on"); renderAsmProps(); viewer.redraw();
}

asm.editTool = start;                                           // 部品の一覧で、テープの名前をクリック
$("#btn-tape").onclick = () => { if (asm.tool) { asm.tool.end(); renderAsmProps(); } else start(); };
