// 動きの設定（motions.js）のうち、手順と自由な部品（D175）の欄。状態は持たず、変えるたびに全体を本体へ送る（asm.sequence・asm.loose）
import { act, asm, el, toast } from "./core.js";

const DO = {
  coin: "コインを待つ",
  press: "ボタンを待つ",
  hold: "押している間だけ動かす",
  move: "動かす",
  wait: "時間を置く",
};
const PLUSH = 0.06, WATER = 1;                                  // 密度の目安（g/cm³）: 綿の人形、飲み物

const buttons = () => asm.st.motions.filter((m) => m.kind === "button");
const movers = () => asm.st.motions.filter((m) => m.kind !== "button");
const send = (steps) => act("asm.sequence", { steps });

/** 値の欄。数でない値は送らず、元に戻す。 */
function number(value, unit, change, attrs = {}) {
  return [el("input", { type: "text", size: 5, value: String(+value.toFixed(3)), ...attrs, onchange: (e) => {
    const v = Number(e.target.value);
    if (e.target.value.trim() !== "" && Number.isFinite(v)) change(v); else e.target.value = String(value);
  } }), el("span", { class: "unit" }, unit)];
}

const select = (options, value, change, attrs = {}) => el("select", { ...attrs, onchange: (e) => change(e.target.value) },
  options.map((m) => el("option", { value: m.id, selected: m.id === value }, m.name)));

/** 新しい手順の初めの内容。相手が足りなければ、理由を返す。 */
function fresh(kind) {
  const [b] = buttons(), free = movers().filter((m) => m.force == null);
  if (kind === "wait") return { do: kind, seconds: 1 };
  if (kind !== "move" && !b) return "先に、ボタンの動きを付けてください";
  if (kind === "press" || kind === "coin") return { do: kind, button: b.id };
  if (kind === "hold") return free.length ? { do: kind, button: b.id, motion: free[0].id } : "先に、扉か引き出しの動き（力の上限の無いもの）を付けてください";
  const [m] = movers();
  return m ? { do: kind, to: { [m.id]: m.max } } : "先に、扉か引き出しの動きを付けてください";
}

/** 手順の一覧と編集。`picking` は、数を映す面を 3D で選んでいる手順の番号（選んでいなければ null）。 */
export function sequenceSection(picking, toggle) {
  const steps = asm.st.sequence ?? [];
  const edit = (i, step) => send(steps.map((s, k) => (k === i ? step : s)));
  const swap = (i, j) => { const next = [...steps]; [next[i], next[j]] = [next[j], next[i]]; return send(next); };
  const unit = (id) => (movers().find((m) => m.id === id)?.kind === "hinge" ? "°" : "mm");

  const body = (s, i) => {
    if (s.do === "wait") return el("div", { class: "row" }, number(s.seconds, "秒", (v) => edit(i, { ...s, seconds: v }), { "data-seconds": "" }));
    if (s.do === "press") return el("div", { class: "row" }, select(buttons(), s.button, (button) => edit(i, { ...s, button })));
    if (s.do === "coin") return [
      el("div", { class: "row" }, select(buttons(), s.button, (button) => edit(i, { ...s, button }), { title: "コインを入れるボタン。いつ押しても、残りの数が 1 つ増える" })),
      el("div", { class: `row motion-pick${picking === i ? " on" : ""}`, "data-pick": "display" },
        el("button", { class: picking === i ? "on" : "", title: "押してから、3D で平らな面をクリック。コインの残りの数を映す", onclick: () => toggle(i) }, "残りを映す面"),
        el("span", { class: "name", title: s.display?.join(" / ") }, s.display ? s.display[0] : "なし"),
        s.display ? el("button", { title: "外す", onclick: () => edit(i, { do: s.do, button: s.button }) }, "×") : null)];
    if (s.do === "hold") return el("div", { class: "row" }, select(buttons(), s.button, (button) => edit(i, { ...s, button }), { title: "押すボタン" }), "→",
      select(movers().filter((m) => m.force == null), s.motion, (motion) => edit(i, { ...s, motion }), { title: "動くもの" }));
    const left = movers().filter((m) => !(m.id in s.to)), to = Object.entries(s.to);
    const swapTarget = (old, id) => edit(i, { ...s, to: Object.fromEntries(to.map(([k, v]) => (k === old ? [id, 0] : [k, v]))) });
    return [...to.map(([id, v]) => el("div", { class: "row" },
      select(movers().filter((m) => m.id === id || !(m.id in s.to)), id, (next) => swapTarget(id, next)), "→", number(v, unit(id), (x) => edit(i, { ...s, to: { ...s.to, [id]: x } })),
      to.length > 1 ? el("button", { title: "外す", onclick: () => edit(i, { ...s, to: Object.fromEntries(to.filter(([k]) => k !== id)) }) }, "×") : null)),
    left.length ? el("button", { class: "link", title: "同時に動かすものを足す", onclick: () => edit(i, { ...s, to: { ...s.to, [left[0].id]: 0 } }) }, "＋ 同時に") : null];
  };

  const row = (s, i) => el("li", { class: "motion", "data-step": i }, el("div", { class: "row" }, el("span", { class: "name" }, `${i + 1}. ${DO[s.do]}`),
    el("button", { title: "上へ", disabled: i === 0, onclick: () => swap(i, i - 1) }, "↑"), el("button", { title: "下へ", disabled: i === steps.length - 1, onclick: () => swap(i, i + 1) }, "↓"),
    el("button", { title: "消す", onclick: () => send(steps.filter((_, k) => k !== i)) }, "×")), body(s, i));

  const add = (kind) => { const step = fresh(kind); return typeof step === "string" ? toast(step) : send([...steps, step]); };
  // 初めの 1 つはボタンを待つもの（待つ所の無い手順は、本体が断る）
  const kinds = Object.entries(DO).filter(([kind]) => steps.length || ["coin", "press", "hold"].includes(kind));
  return [el("h3", {}, "手順"),
    steps.length ? el("ul", { class: "facelist" }, steps.map(row)) : el("div", { class: "hint howto" }, "ボタンの順番待ちと自動の動きをつなぐとき（クレーンゲームなど）に足します。上から順に進み、最後まで行くと初めに戻ります。"),
    el("div", { class: "btns" }, kinds.map(([kind, label]) => el("button", { "data-add-step": kind, onclick: () => add(kind) }, `＋ ${label}`)))];
}

/** 手順 i の、数を映す面を決める。 */
export const setDisplay = (i, ref) => send(asm.st.sequence.map((s, k) => (k === i ? { ...s, display: ref } : s)));

/** 自由な部品の一覧。`picking` なら、3D のクリックで足す・外す。 */
export function looseSection(picking, toggle) {
  const loose = Object.entries(asm.st.loose ?? {});
  return [el("h3", {}, "自由な部品"),
    el("div", { class: `motion-pick${picking ? " on" : ""}`, "data-pick": "loose" },
      el("button", { class: picking ? "on" : "", title: "押してから、3D で選ぶ（もう一度クリックで外れる）", onclick: toggle }, "手で持てて、落ちたり転がったりする部品"),
      el("ul", { class: "facelist" }, loose.length ? loose.map(([part, density]) => el("li", { "data-loose": part }, el("span", { class: "name", title: part }, part),
        number(density, "g/cm³", (v) => act("asm.loose", { parts: [part], density: v }), { title: `密度。綿の人形で ${PLUSH}、飲み物で ${WATER} くらい` }),
        el("button", { title: "外す", onclick: () => act("asm.loose", { parts: [part], density: null }) }, "×"))) : el("li", { class: "tag" }, "なし")))];
}

/** 3D でクリックした部品を、自由にする・元に戻す。 */
export const toggleLoose = (part) => act("asm.loose", { parts: [part], density: part in (asm.st.loose ?? {}) ? null : WATER });
