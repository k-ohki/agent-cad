// 部品の配置（D162）。家具や設備を、合致を付けずに、置く・ずらす・回す。asm.js が、配置モードの間の入力をここへ渡す。
//
// - ピボット: 動かす・回す基準の点。初めは底の中心。矢印 = 軸に沿って動かす、輪 = 軸のまわりに回す
// - 部品をつかむと、底がカーソルの先の面をなぞる。上を向いた面には載り、壁には付き、天井には下がる。まわりに近づくと、ぴったり付く
// - 動かしている間は画面の中だけで動かし、離したときに本体へ 1 回送る（asm.place）

import { mul4, rotAbout } from "./asm.js";

const AXES = [["x", [1, 0, 0], "#d93636"], ["y", [0, 1, 0], "#26a243"], ["z", [0, 0, 1], "#2f62e6"]];
const ARROW = 84, RING = 56;         // 矢印の長さと輪の半径（画面の px）
const GRAB = 8, STICK = 10;          // つかめる距離と、吸い付く距離（px）
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const along = (p, d, t) => [p[0] + d[0] * t, p[1] + d[1] * t, p[2] + d[2] * t];
const sub = (a, b) => along(a, b, -1);
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); };
const shifted = (s) => [1, 0, 0, s[0], 0, 1, 0, s[1], 0, 0, 1, s[2], 0, 0, 0, 1];
const place = (M, p) => [0, 4, 8].map((r) => M[r] * p[0] + M[r + 1] * p[1] + M[r + 2] * p[2] + M[r + 3]);
const back = (M, p) => { const q = [p[0] - M[3], p[1] - M[7], p[2] - M[11]]; return [0, 1, 2].map((c) => M[c] * q[0] + M[4 + c] * q[1] + M[8 + c] * q[2]); };
const turned = (M, d) => [0, 4, 8].map((r) => M[r] * d[0] + M[r + 1] * d[1] + M[r + 2] * d[2]);
const round = (v, step) => (step > 0 ? Math.round(v / step) * step : v);

/** 半直線と三角形の形（部品の座標）の、いちばん近い当たり。closed の形では、表を向いた面だけを見る。 */
function nearest({ positions: P, indices: I, closed }, o, d, limit) {
  let best = limit, at = -1;
  for (let i = 0; i < I.length; i += 3) {
    const a = 3 * I[i], b = 3 * I[i + 1], c = 3 * I[i + 2];
    const e1x = P[b] - P[a], e1y = P[b + 1] - P[a + 1], e1z = P[b + 2] - P[a + 2], e2x = P[c] - P[a], e2y = P[c + 1] - P[a + 1], e2z = P[c + 2] - P[a + 2];
    const px = d[1] * e2z - d[2] * e2y, py = d[2] * e2x - d[0] * e2z, pz = d[0] * e2y - d[1] * e2x, det = e1x * px + e1y * py + e1z * pz;
    if (closed ? det <= 1e-12 : Math.abs(det) <= 1e-12) continue;
    const sx = o[0] - P[a], sy = o[1] - P[a + 1], sz = o[2] - P[a + 2], u = (sx * px + sy * py + sz * pz) / det;
    if (u < -1e-9 || u > 1 + 1e-9) continue;
    const qx = sy * e1z - sz * e1y, qy = sz * e1x - sx * e1z, qz = sx * e1y - sy * e1x, v = (d[0] * qx + d[1] * qy + d[2] * qz) / det;
    if (v < -1e-9 || u + v > 1 + 1e-9) continue;
    const t = (e2x * qx + e2y * qy + e2z * qz) / det;
    if (t > 0 && t < best) { best = t; at = i; }
  }
  if (at < 0) return null;
  const [a, b, c] = [0, 1, 2].map((k) => [0, 1, 2].map((j) => P[3 * I[at + k] + j]));
  const n = unit(cross(sub(b, a), sub(c, a)));
  return { t: best, normal: dot(n, d) > 0 ? n.map((v) => -v) : n };
}

/** 半直線が箱に当たるか（limit まで）。 */
function meets([lo, hi], o, d, limit) {
  let near = 0, far = limit;
  for (let k = 0; k < 3; k++) {
    if (Math.abs(d[k]) < 1e-12) { if (o[k] < lo[k] || o[k] > hi[k]) return false; continue; }
    const a = (lo[k] - o[k]) / d[k], b = (hi[k] - o[k]) / d[k];
    near = Math.max(near, Math.min(a, b)); far = Math.min(far, Math.max(a, b));
  }
  return near <= far;
}

export class Placer {
  /** changed: 選んだ部品や設定が変わった（右のパネルを描き直す）。moved: ドラッグで位置だけが変わった。 */
  constructor(asm, { changed, moved }) {
    this.asm = asm; this.v = asm.v; this.changed = changed; this.moved = moved;
    this.grid = 10; this.step = 15; this.snap = true;            // 位置のきざみ（mm）・角度のきざみ（°）・吸い付くか
    this.comp = null; this.group = []; this.fixed = null; this.local = null; this.kind = "bottom";
    this.drag = null; this.hot = null; this.picking = false; this.note = ""; this.ready = Promise.resolve();
  }

  // ------------------------------------------------------------ 選ぶ
  /** 部品を選ぶ。いっしょに動く部品は本体に聞く。 */
  select(comp) {
    if (this.comp === comp) return this.ready;
    this.comp = comp; this.group = comp ? [comp] : []; this.fixed = null; this.local = null; this.kind = "bottom"; this.picking = false; this._gaps = null;
    this.ready = comp ? this._ask(comp) : Promise.resolve();
    if (comp) this.pivotTo("bottom");
    this.changed(); this.v.redraw();
    return this.ready;
  }

  async _ask(comp) {
    const g = await this.asm._send("asm.group", { comp });
    if (!g || this.comp !== comp) return;
    this.group = g.comps; this.fixed = g.fixed;
    if (this.kind === "bottom") this.pivotTo("bottom");
    this.changed(); this.v.redraw();
  }

  /** 新しい状態が来た。消えた部品は選択から外し、つながりを聞き直す。added = 増えた部品（あれば、それを選ぶ）。 */
  update(added) {
    this.drag = null; this._gaps = null;
    const next = added.length === 1 ? added[0] : this.asm.comp(this.comp) ? this.comp : null;
    if (next !== this.comp) { this.select(next); return; }
    if (next) this.ready = this._ask(next);
  }

  /** ピボットを移す: bottom（底の中心）・center（中心）・origin（部品の原点）。 */
  pivotTo(kind) {
    const c = this.asm.comp(this.comp); if (!c || c.hidden) { this.local = null; return; }
    const box = this._bounds(); if (!box) return;
    const [lo, hi] = box, m = [0, 1, 2].map((k) => (lo[k] + hi[k]) / 2);
    this.kind = kind; this.picking = false;
    this.local = back(c.matrix, kind === "origin" ? [3, 7, 11].map((k) => c.matrix[k]) : kind === "center" ? m : [m[0], lo[1], m[2]]);
    this.changed(); this.v.redraw();
  }

  /** ピボットの今の位置（世界座標）。 */
  get pivot() { const c = this.asm.comp(this.comp); return c && this.local && !c.hidden ? place(c.matrix, this.local) : null; }

  /** 描いている部品（隠したものは入らない）: { id, box, mesh, M }。 */
  _items() { return this.v.scene.items.map((x) => ({ id: this.asm.faceRef[x.firstFace][0], box: x.box, mesh: x.part.mesh, M: x.M })); }
  _mine() { return this._items().filter((x) => this.group.includes(x.id)); }

  _bounds() {
    const mine = this._mine(); if (!mine.length) return null;
    return [Math.min, Math.max].map((f, i) => [0, 1, 2].map((k) => f(...mine.map((x) => x.box[i][k]))));
  }

  // ------------------------------------------------------------ まわりを調べる
  /** 半直線の先にある、いちばん近い面 { t, point, normal, id }。skip = 見ない部品。断面で消した側は見ない（whole = 消した側も見る。すき間や載るかどうかは、見え方で変わらない）。 */
  cast(o, d, { skip = [], limit = Infinity, whole = false } = {}) {
    let best = null; const s = whole ? null : this.v.section;
    for (const { id, box, mesh, M } of this._items()) {
      if (skip.includes(id)) continue;
      let from = 0;
      for (let tries = 0; tries < 20; tries++) {
        const most = (best?.t ?? limit) - from, start = along(o, d, from);
        if (!(most > 0) || !meets(box, start, d, most)) break;
        const hit = nearest(mesh, back(M, start), [0, 1, 2].map((c) => M[c] * d[0] + M[4 + c] * d[1] + M[8 + c] * d[2]), most);
        if (!hit) break;
        const t = from + hit.t, point = along(o, d, t);
        if (s && dot(s.normal, point) > s.offset) { from = t + 1e-6; continue; }
        best = { t, point, normal: turned(M, hit.normal), id }; break;
      }
    }
    return best;
  }

  /** 部品の向きに合わせた、水平な 2 つの軸と上。 */
  _frame() {
    const M = this.asm.comp(this.comp).matrix, cols = [0, 1, 2].map((c) => [M[c], M[4 + c], M[8 + c]]);
    const flat = cols.reduce((a, b) => (Math.abs(b[1]) < Math.abs(a[1]) - 1e-9 ? b : a)), u = unit([flat[0], 0, flat[2]]);
    return [u, [0, 1, 0], cross(u, [0, 1, 0])];
  }

  /** 選んだ部品たちの、軸に沿った範囲 [最小, 最大]。 */
  _extent(axis) {
    let lo = Infinity, hi = -Infinity;
    for (const { mesh: { positions: P }, M } of this._mine()) {
      const a = dot(axis, [M[0], M[4], M[8]]), b = dot(axis, [M[1], M[5], M[9]]), c = dot(axis, [M[2], M[6], M[10]]), d = dot(axis, [M[3], M[7], M[11]]);
      for (let i = 0; i < P.length; i += 3) { const v = a * P[i] + b * P[i + 1] + c * P[i + 2] + d; if (v < lo) lo = v; if (v > hi) hi = v; }
    }
    return [lo, hi];
  }

  /** 軸 k の両側にある、いちばん近い物までのすき間 [{ sign, gap, from, to, flat }]。ranges は軸ごとの範囲。flat = 面がまっすぐ向き合っている。 */
  _around(frame, ranges, k) {
    const [i, j] = [0, 1, 2].filter((x) => x !== k), mid = ranges.map(([a, b]) => (a + b) / 2), out = [];
    // 高さは低めも見る（ベッドのような低い物のため）。縦の軸では、底と上の 9 点
    const spots = (x) => { const [a, b] = ranges[x], at = x === 1 ? [0.15, 0.6] : [0.1, 0.5, 0.9]; return at.map((r) => a + (b - a) * r); };
    for (const sign of [1, -1]) {
      const d = frame[k].map((v) => sign * v), half = (ranges[k][1] - ranges[k][0]) / 2; let best = null;
      for (const a of spots(i)) for (const b of spots(j)) {
        const at = [0, 0, 0]; at[k] = mid[k]; at[i] = a; at[j] = b;
        const o = [0, 1, 2].map((c) => frame[0][c] * at[0] + frame[1][c] * at[1] + frame[2][c] * at[2]);
        const hit = this.cast(o, d, { skip: this.group, whole: true, limit: best ? best.gap + half : Infinity });
        if (hit) best = { sign, gap: hit.t - half, from: along(o, d, half), to: hit.point, flat: dot(hit.normal, d) < -0.999 };
      }
      if (best) out.push(best);
    }
    return out;
  }

  /** 注視点の近くで 1 mm が何 px か。 */
  _scale(p) {
    const r = (this.v.cam || this.v._camera()).right, e = this.v.radius * 1e-3, a = this.v.project(p), b = this.v.project(along(p, r, e));
    return a && b ? Math.hypot(b[0] - a[0], b[1] - a[1]) / e : 1;
  }

  /** きざみと吸い付き。shift だけ動かしたときの、軸 axes（番号）に沿った直しを加えた shift を返す。locked = もう決まった軸。 */
  _snapped(d, shift, axes, locked = []) {
    this.note = "";
    if (!this.snap || d.free) return shift;
    const reach = STICK / this._scale(along(d.pivot, shift, 1)), ranges = d.ranges.map(([a, b], k) => [a, b].map((v) => v + dot(d.frame[k], shift)));
    let out = shift;
    for (const k of axes) {
      if (locked.includes(k)) continue;
      const touch = this._around(d.frame, ranges, k).filter((x) => x.flat && Math.abs(x.gap) < reach).sort((a, b) => Math.abs(a.gap) - Math.abs(b.gap))[0];
      const at = dot(d.frame[k], along(d.pivot, shift, 1));
      out = along(out, d.frame[k], touch ? touch.sign * touch.gap : round(at, this.grid) - at);
      if (touch) this.note = "接する";
    }
    return out;
  }

  // ------------------------------------------------------------ 入力
  down(e, pos) {
    if (this.picking) { this._pickPivot(pos); return true; }
    const part = this._handle(pos);
    if (part) { this._begin({ part }, pos, e); return true; }
    const f = this.v.pick(...pos);
    if (f < 0) return false;                                      // 何もない所 → 視点の回転
    const comp = this.asm.faceRef[f][0];
    if (comp !== this.comp && !this.group.includes(comp)) this.select(comp);
    this._begin({ part: "body" }, pos, e);
    return true;
  }

  _begin(d, pos) {
    this.drag = Object.assign(d, { x0: pos, pos, moved: false, ok: false });
    this.ready.then(() => {
      if (this.drag !== d || !this.comp || !this.pivot) return;
      if (this.fixed) { d.refused = true; return; }
      const frame = d.part === "body" ? this._frame() : AXES.map((a) => a[1]);
      Object.assign(d, { ok: true, frame, ranges: frame.map((a) => this._extent(a)), pivot: this.pivot, start: this.group.map((id) => [id, this.asm.comp(id).matrix.slice()]) });
      d.base = [d.pivot[0], d.ranges[1][0], d.pivot[2]]; d.y = d.base[1]; d.shift = [0, 0, 0];
      const p = this.v.project(d.base); d.off = p ? [pos[0] - p[0], pos[1] - p[1]] : [0, 0];
      // 初めから底を隠している手前の物は、なぞる相手にしない（つかんだ途端に跳ぶ）
      const r = this.v.ray(...(p || pos)), depth = dot(sub(d.base, r.o), r.d), front = [];
      for (let h; front.length < 8 && (h = this.cast(r.o, r.d, { skip: [...this.group, ...front], limit: depth * (1 - 1e-6) - 1 }));) front.push(h.id);
      const under = this.cast(along(d.base, [0, 1, 0], 1), [0, -1, 0], { skip: this.group, limit: 2 })?.id;
      d.front = front.filter((id) => id !== under);
      if (d.part[0] === "r") d.a0 = this.asm._axisAngle({ origin: d.pivot, dir: this._axis(d) }, pos);
      else if (d.part !== "body") d.a0 = this.asm._along({ dir: this._axis(d) }, d.pivot, pos);
    });
  }

  _axis(d) { return AXES.find((a) => a[0] === d.part[1])[1]; }

  move(e, pos) {
    const d = this.drag;
    if (!d) {
      const hot = this.picking ? null : this._handle(pos);
      if (hot !== this.hot) { this.hot = hot; this.v.canvas.style.cursor = hot ? "grab" : ""; this.v.redraw(); }
      const f = hot ? -1 : this.v.pick(...pos);
      this.v.setHover(f); this.asm.onHover?.(f >= 0 ? this.asm.faceRef[f] : null);
      return;
    }
    if (Math.hypot(pos[0] - d.x0[0], pos[1] - d.x0[1]) > 3) d.moved = true;
    d.pos = pos; d.free = e.altKey;
    if (!this._raf) this._raf = requestAnimationFrame(() => { this._raf = 0; if (this.drag === d) this._follow(d); });
  }

  /** つかんだものをカーソルに追従させる（画面の中だけ）。 */
  _follow(d) {
    if (!d.ok || !d.moved) return;
    let T;
    if (d.part[0] === "r") {
      const turn = (this.asm._axisAngle({ origin: d.pivot, dir: this._axis(d) }, d.pos) - d.a0) * 180 / Math.PI;
      d.angle = this.snap && !d.free ? round(turn, this.step) : turn;
      d.angle = ((d.angle + 180) % 360 + 360) % 360 - 180;
      T = rotAbout({ origin: d.pivot, dir: this._axis(d) }, d.angle * Math.PI / 180);
      this.note = `${+d.angle.toFixed(1)}°`;
    } else {
      const shift = d.part === "body" ? this._trace(d) : this._slide(d);
      if (!shift) return;
      d.shift = shift; T = shifted(shift);
    }
    for (const [id, m] of d.start) this.asm.comp(id).matrix = mul4(T, m);
    this._gaps = null; this.asm.rebuild(); this.moved();
  }

  _slide(d) {
    const k = AXES.findIndex((a) => a[0] === d.part[1]), axis = AXES[k][1];
    return this._snapped(d, axis.map((v) => v * (this.asm._along({ dir: axis }, d.pivot, d.pos) - d.a0)), [k]);
  }

  /** 底の点が、カーソルの先の面をなぞるように動かす。 */
  _trace(d) {
    const r = this.v.ray(d.pos[0] - d.off[0], d.pos[1] - d.off[1]), hit = this.cast(r.o, r.d, { skip: [...this.group, ...d.front] });
    const up = hit ? hit.normal[1] : 0, high = d.ranges[1][1] - d.ranges[1][0];
    let at = null, locked = [];
    if (up > 0.3 && this._carries(d, hit.point)) { at = hit.point; d.y = at[1]; }
    else if (up < -0.3) { at = [hit.point[0], hit.point[1] - high, hit.point[2]]; d.y = at[1]; }
    else if (hit && Math.abs(up) <= 0.3) {                        // 壁: 高さはそのまま、いちばん出た所を壁に付ける
      const n = unit([hit.normal[0], 0, hit.normal[2]]), flat = [hit.point[0], d.y, hit.point[2]];
      const least = this._extentAt(d, n) + dot(n, sub(flat, d.base));
      at = along(flat, n, dot(n, hit.point) - least);
      locked = [0, 2].filter((k) => Math.abs(dot(d.frame[k], n)) > 0.999);
    } else {                                                       // 載れない所・何もない所: 今の高さで水平に動かす
      if (Math.abs(r.d[1]) < 0.02) return null;
      const t = (d.y - r.o[1]) / r.d[1]; if (t <= 0) return null;
      at = along(r.o, r.d, t);
    }
    return this._snapped(d, sub(at, d.base), [0, 2], locked);
  }

  /** つかんだときの姿勢での、向き n のいちばん低い所。 */
  _extentAt(d, n) {
    const key = n.map((v) => v.toFixed(6)).join();
    d.lows ||= {};
    return d.lows[key] ??= this._extent(n)[0] - dot(n, d.shift);
  }

  /** 点 p に底を置いたとき、四隅の 2 つ以上が同じ高さの面に載るか（壁の上のような狭い所へ跳び上がらないように）。 */
  _carries(d, p) {
    const s = sub(p, d.base), at = (k, r) => d.ranges[k][0] + (d.ranges[k][1] - d.ranges[k][0]) * r + dot(d.frame[k], s); let n = 0;
    for (const a of [0.1, 0.9]) for (const b of [0.1, 0.9]) {
      const [x, z] = [at(0, a), at(2, b)], o = [d.frame[0][0] * x + d.frame[2][0] * z, p[1] + 1, d.frame[0][2] * x + d.frame[2][2] * z];
      if (this.cast(o, [0, -1, 0], { skip: this.group, whole: true, limit: 2 })) n++;
    }
    return n >= 2;
  }

  async up() {
    const d = this.drag; if (!d) return;
    if (d.moved) { await this.ready; if (d.ok) this._follow(d); }
    if (this.drag !== d) return;
    this.drag = null; this.note = "";
    if (d.moved && d.refused) { this.refuse(); return; }
    if (!d.ok || !d.moved) return;
    if (d.part[0] === "r") { if (d.angle) await this.send({ axis: this._axis(d), angle: d.angle, about: d.pivot }, d); }
    else if (Math.hypot(...d.shift) > 1e-9) await this.send({ shift: d.shift }, d);
  }

  /** 途中でやめる（元の場所に戻す）。やめるものがあれば true。 */
  cancel() {
    if (this.picking) { this.picking = false; this.changed(); return true; }
    if (!this.drag) return false;
    this._restore(this.drag); this.drag = null; this.note = ""; return true;
  }

  _restore(d) { for (const [id, m] of d.start || []) Object.assign(this.asm.comp(id) || {}, { matrix: m }); this._gaps = null; this.asm.rebuild(); this.moved(); }

  refuse() {
    this.asm.toast(this.fixed === this.comp ? "固定された部品は動かせません（部品の一覧で固定を外せます）"
      : `合致で固定の部品 ${this.fixed} につながっているので、配置では動かせません`, true);
  }

  // ------------------------------------------------------------ 本体へ
  /** 動かす量を本体へ送る。失敗したら元の場所に戻す。 */
  async send(by, d = null) {
    const st = await this.asm._send("asm.place", { comp: this.comp, ...by });
    if (st) this.asm.onState(st); else if (d) this._restore(d);
    return !!st;
  }

  /** 縦の軸のまわりに回す（度）。 */
  async turn(angle) {
    await this.ready;
    if (!this.pivot || this.drag) return;
    if (this.fixed) { this.refuse(); return; }
    await this.send({ angle, about: this.pivot });
  }

  /** ピボットを、世界座標の軸 k の値 v へ動かす。 */
  async moveTo(k, v) {
    await this.ready;
    const p = this.pivot; if (!p) return;
    if (this.fixed) { this.refuse(); this.changed(); return; }
    const shift = [0, 0, 0]; shift[k] = v - p[k];
    await this.send({ shift });
  }

  /** まっすぐ下の面に載せる。 */
  async drop() {
    await this.ready;
    if (!this.pivot) return;
    if (this.fixed) { this.refuse(); return; }
    const frame = this._frame(), below = this._around(frame, frame.map((a) => this._extent(a)), 1).find((x) => x.sign < 0);
    if (!below) { this.asm.toast("下に、載せられる面がありません", true); return; }
    if (Math.abs(below.gap) > 1e-6) await this.send({ shift: [0, -below.gap, 0] });
  }

  /** クリックした所をピボットにする。近くに角やエッジの端があれば、そこに合わせる。 */
  _pickPivot(pos) {
    const r = this.v.ray(...pos), hit = this.cast(r.o, r.d);
    if (!hit || !this.group.includes(hit.id)) { this.asm.toast("選んだ部品の上をクリックしてください（Esc でやめる）", true); return; }
    const { mesh: { edges: E }, M } = this._items().find((x) => x.id === hit.id);
    let at = hit.point, best = GRAB + 2;
    for (let i = 0; E && i < E.length; i += 3) {
      const w = place(M, [E[i], E[i + 1], E[i + 2]]), q = this.v.project(w); if (!q) continue;
      const far = Math.hypot(q[0] - pos[0], q[1] - pos[1]);
      if (far < best) { best = far; at = w; }
    }
    this.local = back(this.asm.comp(this.comp).matrix, at); this.kind = "point"; this.picking = false;
    this.changed(); this.v.redraw();
  }

  // ------------------------------------------------------------ 描く
  /** ハンドルの画面での形: [名前, 折れ線（px）, 色]。名前は a + 軸（矢印）か r + 軸（輪）。 */
  _handles() {
    const p = this.pivot; if (!p || this.fixed) return [];
    const k = 1 / this._scale(p), out = [];
    for (const [name, dir, color] of AXES) {
      const u = Math.abs(dir[0]) < 0.9 ? cross(dir, [1, 0, 0]) : cross(dir, [0, 1, 0]), w = cross(dir, u);
      const ring = Array.from({ length: 49 }, (_, i) => { const t = i * Math.PI / 24; return along(along(p, u, RING * k * Math.cos(t)), w, RING * k * Math.sin(t)); });
      out.push([`r${name}`, ring.map((q) => this.v.project(q)), color], [`a${name}`, [p, along(p, dir, ARROW * k)].map((q) => this.v.project(q)), color]);
    }
    return out.filter(([, line]) => line.every(Boolean)).filter(([name, [a, b]]) => name[0] === "r" || Math.hypot(b[0] - a[0], b[1] - a[1]) > 14);
  }

  /** 画面の点の近くのハンドル。ピボットの丸（body = 面に沿って動かす）、矢印の順に選ぶ。 */
  _handle(pos) {
    const q = !this.fixed && this.pivot && this.v.project(this.pivot);
    if (q && Math.hypot(q[0] - pos[0], q[1] - pos[1]) < GRAB + 2) return "body";
    let best = null, near = GRAB;
    for (const [name, line] of this._handles()) for (let i = 1; i < line.length; i++) {
      const [a, b] = [line[i - 1], line[i]], dx = b[0] - a[0], dy = b[1] - a[1], l = dx * dx + dy * dy;
      const t = l ? Math.max(0, Math.min(1, ((pos[0] - a[0]) * dx + (pos[1] - a[1]) * dy) / l)) : 0;
      if (name[0] === "a" && t < 0.25) continue;                  // 根もとは 3 本が重なる
      const far = Math.hypot(a[0] + t * dx - pos[0], a[1] + t * dy - pos[1]) - (name[0] === "a" ? 2 : 0);
      if (far < near) { near = far; best = name; }
    }
    return best;
  }

  /** 2D の重ね描き: 選んだ部品の枠、まわりとのすき間、ハンドル。 */
  draw(ctx) {
    const p = this.pivot; if (!p) return;
    const box = this._bounds(); if (!box) return;
    ctx.save(); ctx.lineJoin = ctx.lineCap = "round";
    const line = (pts, color, width) => { ctx.strokeStyle = color; ctx.lineWidth = width; ctx.beginPath(); pts.forEach((q, i) => (i ? ctx.lineTo(...q) : ctx.moveTo(...q))); ctx.stroke(); };
    const label = (text, [x, y], color) => {
      ctx.font = "12px sans-serif"; const w = ctx.measureText(text).width;
      ctx.fillStyle = "rgba(255,255,255,.92)"; ctx.fillRect(x - w / 2 - 4, y - 9, w + 8, 18);
      ctx.fillStyle = color; ctx.textAlign = "center"; ctx.textBaseline = "middle"; ctx.fillText(text, x, y);
    };
    const [lo, hi] = box, C = Array.from({ length: 8 }, (_, i) => this.v.project([i & 1 ? hi[0] : lo[0], i & 2 ? hi[1] : lo[1], i & 4 ? hi[2] : lo[2]]));
    if (C.every(Boolean)) for (const [a, b] of [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]]) line([C[a], C[b]], this.fixed ? "#98a2b3" : "#1e6fff", 1);
    const widths = [];
    if (!this.fixed) {
      if (!this._gaps) { const frame = this._frame(), ranges = frame.map((a) => this._extent(a)); this._gaps = [0, 2].flatMap((k) => this._around(frame, ranges, k)); }
      for (const g of this._gaps) {                               // 通路の幅など
        const a = this.v.project(g.from), b = this.v.project(g.to);
        if (g.gap < 0.5 || !a || !b || Math.hypot(b[0] - a[0], b[1] - a[1]) < 24) continue;
        line([a, b], "#b45309", 1.4); for (const q of [a, b]) { ctx.fillStyle = "#b45309"; ctx.fillRect(q[0] - 2, q[1] - 2, 4, 4); }
        const l = Math.hypot(b[0] - a[0], b[1] - a[1]), t = l > 3 * RING ? 0.6 : 1 + 16 / l;      // 短いときは、ハンドルと重ならないように先へ出す
        widths.push([String(Math.round(g.gap)), [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]]);
      }
    }
    for (const [name, pts, color] of this._handles()) {
      const hot = (this.drag?.part || this.hot) === name, tint = hot ? "#f5a300" : color, w = hot ? 4 : 2.6;
      line(pts, "#fff", w + 2.5); line(pts, tint, w);
      if (name[0] !== "a") continue;
      const [a, b] = pts, l = Math.hypot(b[0] - a[0], b[1] - a[1]), dx = (b[0] - a[0]) / l, dy = (b[1] - a[1]) / l;
      ctx.fillStyle = tint; ctx.beginPath(); ctx.moveTo(b[0] + dx * 9, b[1] + dy * 9); ctx.lineTo(b[0] - dy * 6, b[1] + dx * 6); ctx.lineTo(b[0] + dy * 6, b[1] - dx * 6); ctx.fill();
    }
    for (const [text, at] of widths) label(text, at, "#92400e");
    const q = this.v.project(p);
    if (q) {
      ctx.fillStyle = (this.drag?.part || this.hot) === "body" ? "#f5a300" : "#fff"; ctx.strokeStyle = "#1d2533"; ctx.lineWidth = 2; ctx.beginPath(); ctx.arc(q[0], q[1], 6, 0, 7); ctx.fill(); ctx.stroke();
      if (this.drag?.moved && this.note) label(this.note, [q[0], q[1] + 24], "#1d2533");
    }
    ctx.restore();
  }
}
