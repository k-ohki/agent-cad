// 家具の配置: つかむ・動かす・回す・複製・片付ける、元に戻す、3 つの案。
// 配置は [{ kind: 家具の番号, x, y, z, a }] だけ。画面の外（localStorage）に、部屋ごとに覚えておく。

import { hull, Solid, toLocal, toWorld, turnLocal } from "./body.js";

const STEP = 0.03;                    // この差までの高さは同じ面とみなす（ラグの厚みなど）

export class Layout {
  /** changed: 配置が変わった。 */
  constructor(room, statics, changed) {
    this.room = room; this.statics = statics; this.changed = changed; this.key = `agentcad-walk/${room.id}`;
    this.kinds = room.furniture.map(({ name, shape, height }) => {
      const points = []; for (let i = 0; i < shape.pos.length; i += 3) points.push([shape.pos[i], shape.pos[i + 2]]);
      return { name, height, shape, solid: new Solid(shape), base: hull(points) };
    });
    this.first = room.furniture.map(({ at }, kind) => ({ kind, x: at[0], y: at[1], z: at[2], a: 0 }));
    let saved = null; try { saved = JSON.parse(localStorage.getItem(this.key)); } catch { /* 覚えられなくても動く */ }
    const good = (list) => Array.isArray(list) && list.every((s) => this.kinds[s?.kind] && [s.x, s.y, s.z, s.a].every(Number.isFinite));
    this.plans = [0, 1, 2].map((i) => (good(saved?.plans?.[i]) ? saved.plans[i] : this._copy(this.first)));
    this.plan = [0, 1, 2].includes(saved?.plan) ? saved.plan : 0;
    this.past = [[], [], []]; this.picked = null; this.drag = null;
  }

  get list() { return this.plans[this.plan]; }
  _copy(list) { return list.map((s) => ({ ...s })); }
  name(s) { return this.kinds[s.kind].name; }

  _save() { try { localStorage.setItem(this.key, JSON.stringify({ plan: this.plan, plans: this.plans })); } catch { /* 同上 */ } }
  /** 変える前に呼ぶ。 */
  _remember(before = this._copy(this.list)) { const p = this.past[this.plan]; p.push(before); if (p.length > 200) p.shift(); }
  _done() { this._save(); this.changed(); }

  choose(plan) { this.plan = plan; this.picked = this.drag = null; this._done(); }
  get canUndo() { return this.past[this.plan].length > 0; }
  undo() { const p = this.past[this.plan].pop(); if (!p) return; this.plans[this.plan] = p; this.picked = this.drag = null; this._done(); }
  reset() { this._remember(); this.plans[this.plan] = this._copy(this.first); this.picked = null; this._done(); }

  /** AgentCAD に渡す今の案（walk/src/layout.rs）: アセンブリの部品ごとの姿勢。長さは mm、四元数は (w, x, y, z)。 */
  file() {
    const count = this.kinds.map(() => 0), parts = [];
    for (const s of this.list) {
      const { at, parts: own } = this.room.furniture[s.kind], copy = count[s.kind]++, c = Math.cos(s.a / 2), n = Math.sin(s.a / 2);
      for (const { name, position, rotation: [w, x, y, z] } of own) {
        const p = toWorld(s, position.map((v, k) => v / 1000 - at[k])).map((v) => v * 1000);
        parts.push({ name, copy, position: p, rotation: [c * w - n * y, c * x + n * z, c * y + n * w, c * z - n * x] });
      }
    }
    const removed = this.room.furniture.filter((_, kind) => !count[kind]).flatMap((f) => f.parts.map((p) => p.name));
    return { format: "agentcad.layout/1", title: this.room.title, parts, removed };
  }

  /** 半直線の先の家具 { s, t }。 */
  hit(o, d, limit = Infinity, skip = []) {
    let best = null;
    for (const s of this.list) {
      if (skip.includes(s)) continue;
      const h = this.kinds[s.kind].solid.ray(toLocal(s, o), turnLocal(s, d), best?.t ?? limit);
      if (h) best = { s, ...h };
    }
    return best;
  }

  /** 点の真下の面の高さ（部屋と家具）。 */
  floor(x, z, top, skip = []) {
    let y = this.statics.floor(x, z, top);
    for (const s of this.list) if (!skip.includes(s)) { const p = toLocal(s, [x, top, z]); y = Math.max(y, s.y + this.kinds[s.kind].solid.floor(p[0], p[2], p[1])); }
    return y;
  }

  /** 上から見た底の形。inset だけ内側に縮める。 */
  _base(s, inset = 0) { return this.kinds[s.kind].base.map(([x, z]) => { const k = Math.max(0, 1 - inset / Math.hypot(x, z)), p = toWorld(s, [x * k, 0, z * k]); return [p[0], p[2]]; }); }

  /** s の上に載っている家具（その上の物も）。 */
  riders(s) {
    const out = [s];
    for (let i = 0; i < out.length; i++) for (const o of this.list) {
      if (out.includes(o) || o.y < out[i].y + 0.02) continue;
      const p = toLocal(out[i], [o.x, o.y + STEP, o.z]), y = out[i].y + this.kinds[out[i].kind].solid.floor(p[0], p[2], p[1]);
      if (Math.abs(y - o.y) < STEP) out.push(o);
    }
    return out;
  }

  /** s を壁や造り付けの家具から押し出す。離しきれなければ false。 */
  _clear(s) {
    const { height } = this.kinds[s.kind], y0 = s.y + 0.06, y1 = s.y + Math.min(height, 2.2) - 0.03;
    if (y1 <= y0) return true;                                      // ラグのような薄い物
    for (let i = 0; i < 8; i++) {
      const [dx, dz, deep] = this.statics.pushBase(this._base(s, 0.001), y0, y1);
      if (deep < 0.002) return true;
      s.x += dx; s.z += dz;
    }
    return this.statics.pushBase(this._base(s, 0.001), y0, y1)[2] < 0.02;
  }

  /** 底の点のうち、高さ y の面に載っている割合と、その高さ。 */
  _support(s, y, skip) {
    const spots = [...this._base(s, 0.05), [s.x, s.z]]; let on = 0, high = -Infinity;
    for (const [x, z] of spots) { const f = this.floor(x, z, y + STEP, skip); if (Math.abs(f - y) <= STEP) { on++; high = Math.max(high, f); } }
    return { share: on / spots.length, high };
  }

  // ------------------------------------------------------------ つかんで動かす
  grab(s) { this.drag = { s, moved: false, before: this._copy(this.list), group: this.riders(s) }; }

  /** つかんだ家具の底の中心を、半直線の先へ動かす。 */
  dragTo(o, d) {
    const { s, group } = this.drag, still = this.statics.ray(o, d), other = this.hit(o, d, still?.t ?? 60, group), hit = other || still;
    const next = { ...s }; let level = s.y;
    if (hit) { next.x = o[0] + d[0] * hit.t; next.z = o[2] + d[2] * hit.t; if (hit.up > 0.7) level = o[1] + d[1] * hit.t; else { next.x -= d[0] * 0.05; next.z -= d[2] * 0.05; } }
    else { const t = (s.y - o[1]) / d[1]; if (!(t > 0 && t < 60)) return; next.x = o[0] + d[0] * t; next.z = o[2] + d[2] * t; }
    // 載れる面ならその上に、はみ出すなら真下の床に置く
    if (this._support({ ...next, y: level }, level, group).share < 0.7) level = this.floor(next.x, next.z, Math.min(level, s.y) + STEP, group);
    if (!Number.isFinite(level)) return;
    next.y = level;
    if (!this._clear(next)) return;
    const { high } = this._support(next, level, group); if (Number.isFinite(high)) next.y = high;
    this._shift(group, s, next); this.drag.moved = true; this.changed();
  }

  /** 家具 s を next の場所へ。載っている物も連れて行く。 */
  _shift(group, s, next) {
    const old = { ...s };
    for (const o of group) { const p = toWorld(next, toLocal(old, [o.x, o.y, o.z])); [o.x, o.y, o.z] = p; o.a += next.a - old.a; }
  }

  drop() { const d = this.drag; this.drag = null; if (d?.moved) { this._remember(d.before); this._done(); } }
  cancel() { const d = this.drag; this.drag = null; if (d?.moved) { this.plans[this.plan] = d.before; this.picked = null; this.changed(); } }

  turn(degrees) {
    const s = this.picked; if (!s || this.drag) return;
    const next = { ...s, a: s.a - degrees * Math.PI / 180 }, before = this._copy(this.list), group = this.riders(s);
    if (!this._clear(next)) return false;
    this._remember(before); this._shift(group, s, next); this._done(); return true;
  }

  /** 隣の空いた所に、同じ物を置く。 */
  copy() {
    const s = this.picked; if (!s) return false;
    const xs = this._base(s).map((p) => p[0]), zs = this._base(s).map((p) => p[1]), w = Math.max(...xs) - Math.min(...xs) + 0.05, l = Math.max(...zs) - Math.min(...zs) + 0.05;
    for (const [dx, dz] of [[w, 0], [-w, 0], [0, l], [0, -l]]) {
      const next = { ...s, x: s.x + dx, z: s.z + dz }, at = { ...next };
      if (!this._clear(next) || Math.hypot(next.x - at.x, next.z - at.z) > 0.03 || this._support(next, s.y, []).share < 0.9) continue;
      this._remember(); this.list.push(next); this.picked = next; this._done(); return true;
    }
    return false;
  }

  remove() {
    const s = this.picked; if (!s) return;
    const on = this.riders(s).slice(1); this._remember(); this.list.splice(this.list.indexOf(s), 1);
    for (const o of on) { const y = this.floor(o.x, o.z, o.y + STEP, on); if (Number.isFinite(y)) o.y = y; }   // 載っていた物は下に落ちる
    this.picked = null; this._done(); }
}
