// スケッチ編集モード: 2D オーバーレイへの描画、作図ツール、選択・ドラッグ、寸法の表示と編集。
// 形や拘束の計算はすべて本体（サーバ）側。ここは操作を API に送り、返ってきたスケッチを描く。
import { dimensionShape, dimensionText, measureDimension, planDimension } from "./sketch_dims.js";
import { drawDimensionLines, drawLabel, editText, editValue, typeValues } from "./dim_label.js";
import { entityLines, isFree } from "./sketch_curves.js";
import { DRAW_NEED, GLYPH, PICK_TOOLS, TOOL_VALUE, TYPED, previewPath, sizeText } from "./sketch_tools.js";
import { add2, dot2, len2, mul2, rayHit, segCross, segDist, sub2, unit2 } from "./vec2.js";

const COLOR = { under: "#1f5fd6", full: "#15181d", over: "#d32f2f", sel: "#ff8a00", hover: "#18a058",
  preview: "#6b7380", dim: "#0b3d91" };
const SNAP_PX = 9, HIT_PX = 6;

export class SketchEditor {
  constructor(viewer, overlay, { rpc, onState, toast, onSelection, ask }) {
    this.v = viewer; this.cv = overlay; this.ctx = overlay.getContext("2d");
    this.rpc = rpc; this.onState = onState; this.toast = toast; this.onSelection = onSelection; this.ask = ask;
    this.opt = { filletR: 5, chamferD: 5, offsetD: 5, polySides: 6, textH: 10 };
    this.sk = null; this.tool = "select"; this.pending = []; this.cursor = null; this.snap = null;
    this.sel = new Set(); this.hover = null; this.drag = null; this.hits = []; this.showGlyphs = true;
    this.labelDrag = null; this.box = null;
    /** 図面の用紙に描いているか（D115）。寸法・文字・ハッチングは、紙に出る見た目のまま drawing.js が下に描く。 */
    this.flat = false;
    /** モデル（3D）の選択（エンティティ変換用）。app.js が { hover(pos), pick(pos, ctrl), clear() } を入れる */
    this.model = null;
    this.v.afterDraw = () => this.draw();
  }

  // ------------------------------------------------------------ 状態
  get active() { return !!this.sk; }

  set(sk) {
    const entering = !this.sk || this.sk.id !== sk?.id;
    this.sk = sk;
    if (!sk || entering) this.patternMode = null;
    if (!sk) { if (this.v.interceptor === this) this.v.interceptor = null; this.pending = []; this.sel.clear(); this.v.redraw(); return; }
    this.v.interceptor = this;
    this.E = Object.fromEntries(sk.entities.map((e) => [e.id, e]));
    // 原点: スケッチにまだ原点の固定点が無ければ、選択・寸法の相手にできる仮の点（"ORIGIN"）を置く。
    // サーバは "ORIGIN" を受け取ると原点の固定点を作って使う
    this.originId = sk.entities.find((e) => e.type === "point" && e.fixed && Math.abs(e.x) < 1e-12 && Math.abs(e.y) < 1e-12)?.id;
    if (!this.originId) this.E.ORIGIN = { id: "ORIGIN", type: "point", x: 0, y: 0, fixed: true, virtual: true };
    for (const h of sk.hatches || []) this.E[h.id] = { ...h, type: "hatch" };
    // 取り消しなどで点が消えたら、作図の途中の要素は描き始めから。カーソルの吸い付いていた点も、次に動かすまで無し
    const gone = (p) => typeof p === "string" && p !== "ORIGIN" && !this.E[p];
    if (this.pending.some(gone)) this.pending = [];
    if (gone(this.cursor)) this.cursor = null;
    for (const id of [...this.sel]) if (!this.E[id] && !sk.constraints.some((c) => c.id === id)) this.sel.delete(id);
    if (this.sel.has("ORIGIN") && this.originId) { this.sel.delete("ORIGIN"); this.sel.add(this.originId); }
    if (this.patternMode) {
      this.patternMode.ids = this.patternMode.ids.filter((id) => this.E[id]);
      if (!this.patternMode.ids.length) this.patternMode = null;
    }
    if (entering && sk.plane) {
      this.sel.clear(); this.tool = "select"; this.pending = []; this.onToolChange?.("select");
      this.v.lookNormal(sk.plane.origin, sk.plane.normal);
      this._fitSketch();
    }
    this.onSelection?.([...this.sel]);
    this.v.redraw();
  }

  /** ツールを切り替える。フィレット・面取り・オフセット・多角形は、先に値を聞く（一般的な 3D CAD の PropertyManager の代わり）。 */
  async setTool(t) {
    const q = TOOL_VALUE[t];
    if (q && this.ask) {
      const v = await this.ask(q[0], this.opt[q[1]]);
      if (v === null) return;
      const n = Number(v);
      if (!(n > 0) || (t === "polygon" && !Number.isInteger(n))) { this.toast("正の数を入れてください", true); return; }
      this.opt[q[1]] = n;
    }
    // スマート寸法は、先に選んだ要素があればそれを使う（一般的な 3D CAD と同じ。選んでから D）
    this.patternMode = null;
    const pre = t === "dim" && this.canDimension() ? [...this.sel] : [];
    if (t !== "offset") this.sel.clear();
    this.tool = t; this.pending = pre;
    pre.forEach((id) => this.sel.add(id));
    this._selChanged(); this.onToolChange?.(t); this.onToolPicked?.(t);
    if (pre.length) this.toast(pre.length === 1 && this.E[pre[0]].type === "point"
      ? "もう 1 つの要素をクリックしてください" : "寸法を置く所をクリックしてください（2 つ目の要素をクリックすると相手を足せます）");
  }

  // ------------------------------------------------------------ 座標
  w(u, v) { const p = this.sk.plane; return [0, 1, 2].map((i) => p.origin[i] + u * p.x[i] + v * p.y[i]); }
  s(u, v) { return this.v.project(this.w(u, v)); }
  uv(sx, sy) {
    const p = this.sk.plane, r = this.v.ray(sx, sy), n = p.normal;
    const dn = r.d[0] * n[0] + r.d[1] * n[1] + r.d[2] * n[2];
    if (Math.abs(dn) < 1e-12) return null;
    const t = ((p.origin[0] - r.o[0]) * n[0] + (p.origin[1] - r.o[1]) * n[1] + (p.origin[2] - r.o[2]) * n[2]) / dn;
    const q = [0, 1, 2].map((i) => r.o[i] + t * r.d[i] - p.origin[i]);
    return [q[0] * p.x[0] + q[1] * p.x[1] + q[2] * p.x[2], q[0] * p.y[0] + q[1] * p.y[1] + q[2] * p.y[2]];
  }
  P(id) { const e = this.E[id]; return [e.x, e.y]; }

  _fitSketch() {
    const pts = this.sk.entities.filter((e) => e.type === "point").map((e) => [e.x, e.y]);
    for (const e of this.sk.entities) if (e.type === "circle" || isFree(e)) pts.push(...entityLines(this.E, e).flat());
    if (!pts.length) return;
    const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
    const c = this.w((Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2);
    const R = Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys), 1) * 0.75;
    this.v.target = c;
    this.v.dist = Math.max(this.v.dist, R / Math.tan(this.v.fovy / 2));
    this.v.redraw();
  }

  // ------------------------------------------------------------ 描画
  draw() {
    const c = this.cv, ctx = this.ctx, dpr = window.devicePixelRatio || 1;
    const W = c.clientWidth, H = c.clientHeight;
    if (c.width !== Math.round(W * dpr) || c.height !== Math.round(H * dpr)) { c.width = Math.round(W * dpr); c.height = Math.round(H * dpr); }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    this.hits = [];
    if (!this.sk || !this.sk.plane) return;
    const st = this.sk.solve.entity_state;
    const state = (id) => this.flat && st[id] !== "over" ? "full" : st[id] || "under";       // 図面は、決まっていなくても黒
    const color = (id) => this.sel.has(id) ? COLOR.sel : this.hover === id || this.relHi === id ? COLOR.hover : COLOR[state(id)];
    this._origin();
    this._drawExt();
    for (const e of this.sk.entities) {
      if (e.type === "point") continue;
      const lines = entityLines(this.E, e).map((l) => l.map((p) => this.s(...p)));
      if (!lines.length || lines.some((l) => l.some((p) => !p))) continue;
      const hot = this.sel.has(e.id) || this.hover === e.id;
      ctx.beginPath(); lines.forEach((l) => l.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))));
      ctx.setLineDash(e.construction ? (this.flat ? [2, 4] : [7, 4]) : []);
      ctx.lineWidth = hot ? 2.5 : 1.6;
      ctx.strokeStyle = this.flat && e.construction && !hot ? "#8794a6" : color(e.id);
      if (this.flat && !e.construction) this.v.pen(ctx, e.style || "visible", hot);
      if (!this.flat || e.type !== "text" || hot || this.dragging) ctx.stroke();
      this.hits.push({ id: e.id, kind: e.type, lines });
    }
    for (const h of this.sk.hatches || []) {
      const lines = h.segs.map(([a, b, c, d]) => [this.s(a, b), this.s(c, d)]);
      if (this.sel.has(h.id) || this.hover === h.id) {
        ctx.setLineDash([]); ctx.lineWidth = 1.5; ctx.strokeStyle = color(h.id);
        ctx.beginPath(); for (const [p, q] of lines) { ctx.moveTo(...p); ctx.lineTo(...q); } ctx.stroke();
      }
      this.hits.push({ id: h.id, kind: "hatch", lines });
    }
    ctx.setLineDash([]);
    for (const e of this.sk.entities) {
      if (e.type !== "point") continue;
      const p = this.s(e.x, e.y); if (!p) continue;
      const r = this.sel.has(e.id) || this.hover === e.id || this.snap === e.id ? 4 : this.flat ? 1.5 : 2.6;
      ctx.fillStyle = color(e.id);
      ctx.fillRect(p[0] - r, p[1] - r, 2 * r, 2 * r);
      if (e.fixed && !this.flat) { ctx.strokeStyle = color(e.id); ctx.strokeRect(p[0] - 5, p[1] - 5, 10, 10); }
      this.hits.push({ id: e.id, kind: "point", p });
    }
    this._constraints();
    this._preview();
    this._patternPreview();
    if (this.box?.moved) {                       // 範囲選択の枠（右→左は破線・緑 = かかったものも選ぶ）
      const { a, b } = this.box, cross = b[0] < a[0];
      ctx.setLineDash(cross ? [5, 4] : []); ctx.lineWidth = 1;
      ctx.strokeStyle = cross ? "#18a058" : "#1f5fd6"; ctx.fillStyle = cross ? "rgba(24,160,88,.10)" : "rgba(31,95,214,.10)";
      ctx.fillRect(a[0], a[1], b[0] - a[0], b[1] - a[1]); ctx.strokeRect(a[0], a[1], b[0] - a[0], b[1] - a[1]);
      ctx.setLineDash([]);
    }
  }

  _origin() {
    const ctx = this.ctx, o = this.s(0, 0), px = this.v.pixelSize() * 28;
    const ax = this.s(px, 0), ay = this.s(0, px);
    if (!o || !ax || !ay) return;
    ctx.lineWidth = 1.5;
    for (const [p, col] of [[ax, "#d23c3c"], [ay, "#2f9a44"]]) {
      ctx.strokeStyle = col; ctx.beginPath(); ctx.moveTo(...o); ctx.lineTo(...p); ctx.stroke();
    }
    const id = this.originId || "ORIGIN", sel = this.sel.has(id) || this.pending.includes(id);
    const hot = this.snap === "ORIGIN" || this.hover === id;
    ctx.fillStyle = sel ? COLOR.sel : hot ? COLOR.hover : "#d23c3c";
    ctx.beginPath(); ctx.arc(o[0], o[1], sel || hot ? 5 : 3.5, 0, 2 * Math.PI); ctx.fill();
    if (!this.originId) this.hits.push({ id: "ORIGIN", kind: "point", p: o });      // 原点も選べる・寸法の相手にできる
  }

  _label(text, x, y, id, color) {
    const sel = this.sel.has(id), hov = this.hover === id;
    const box = drawLabel(this.ctx, text, x, y, { color, border: sel ? COLOR.sel : hov ? COLOR.hover : color,
      fill: sel ? "#fff1dc" : hov ? "#e8f6ee" : undefined });
    if (id !== "__preview") this.hits.push({ id, kind: "label", box, center: [x, y] });
  }

  _constraints() {
    const glyphCount = {};
    const conflicting = new Set([...this.sk.solve.conflicting, ...this.sk.solve.redundant]);
    for (const c of this.sk.constraints) {
      const color = conflicting.has(c.id) ? COLOR.over : COLOR.dim;
      if (c.look && !this.dragging && !(this.labelDrag?.c === c && this.labelDrag.moved)) {        // 図面: 紙に出る見た目
        const hot = this.sel.has(c.id) ? COLOR.sel : this.hover === c.id ? COLOR.hover : conflicting.has(c.id) ? COLOR.over : null;
        if (hot) this.v.paint(this.ctx, c.look.items, hot);
        const [x0, y0, x1, y1] = c.look.box, a = this.v.S(x0, y1), b = this.v.S(x1, y0);
        this.hits.push({ id: c.id, kind: "label", box: [a[0], a[1], b[0] - a[0], b[1] - a[1]], center: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] });
      } else if (c.value !== null && c.value !== undefined) {
        const g = this._dimShape(c.type, c.refs, c.label); if (!g) continue;
        this._drawDim(g, dimensionText(c.type, c.value, c.expr), c.id, this.sel.has(c.id) ? COLOR.sel : this.hover === c.id ? COLOR.hover : color);
      } else if (this.showGlyphs && GLYPH[c.type] && (!this.flat || c.refs.some((r) => this.sel.has(r)))) {   // 図面では、選んだものだけ
        const anchor = this._glyphAnchor(c); if (!anchor) continue;
        const k = `${Math.round(anchor[0] / 4)},${Math.round(anchor[1] / 4)}`;
        const n = glyphCount[k] = (glyphCount[k] || 0) + 1;
        this._label(GLYPH[c.type], anchor[0] + 14 * n, anchor[1] - 12, c.id, color);
      }
    }
  }

  /** 要素か寸法の文字をドラッグしている間か（紙に出る見た目は、離すまで古いまま）。 */
  get dragging() { return !!this.drag?.moved; }

  _mid(id) {
    const e = this.E[id];
    if (!e) return null;
    if (e.type === "point") return this.s(e.x, e.y);
    if (e.type === "line") { const a = this.P(e.p1), b = this.P(e.p2); return this.s((a[0] + b[0]) / 2, (a[1] + b[1]) / 2); }
    if (isFree(e)) return this.s(...this.P(e.type === "spline" ? e.points[e.points.length >> 1] : e.type === "text" ? e.at : e.center));
    const [cx, cy] = this.P(e.center); return this.s(cx + e.radius * 0.7071, cy + e.radius * 0.7071);
  }

  _glyphAnchor(c) {
    if (c.type === "symmetric") return this._mid(c.refs[1]);       // 写しの点のそば（軸に並べると重なる）
    return this._mid(c.refs[c.refs.length - 1]) || this._mid(c.refs[0]);
  }

  /** 寸法の形（スケッチ座標。label は文字の位置のずれ）。 */
  _dimShape(type, refs, label = null) { return dimensionShape(this.E, type, refs, label, this.v.pixelSize()); }

  _drawDim(g, text, id, color) {
    const S = (p) => this.s(p[0], p[1]);
    drawDimensionLines(this.ctx, g, S, color);
    const T = S(g.T);
    if (T) this._label(text, T[0], T[1], id, color);
  }

  /** 置こうとしている寸法の見た目（文字はカーソルの位置）と、その label。 */
  _dimPreview(ids, T) {
    const plan = planDimension(this.E, ids, T); if (!plan) return null;
    const g0 = this._dimShape(plan.type, plan.refs); if (!g0) return null;
    const label = sub2(T, g0.anchor);
    return { plan, label, g: this._dimShape(plan.type, plan.refs, label) };
  }

  _preview() {
    if (this.tool === "dim" && this.pending.length && this.cursorUV && !(this.hover && this.E[this.hover] && !this.pending.includes(this.hover))) {
      const pv = this._dimPreview(this.pending, this.cursorUV);
      if (pv) this._drawDim(pv.g, dimensionText(pv.plan.type, measureDimension(this.E, pv.plan.type, pv.plan.refs), null), "__preview", COLOR.preview);
    }
    if (!this.cursor || !(this.tool in DRAW_NEED)) return;
    const ctx = this.ctx, q = this._pt(this.cursor);
    ctx.strokeStyle = COLOR.preview; ctx.lineWidth = 1.2; ctx.setLineDash([5, 4]);
    const points = previewPath(this.tool, this.pending.map((p) => this._pt(p)), q, this.opt.polySides);
    ctx.beginPath();
    points.map((p) => this.s(...p)).filter(Boolean).forEach((p, i) => (i ? ctx.lineTo(...p) : ctx.moveTo(...p)));
    ctx.stroke(); ctx.setLineDash([]);
    const size = this.pending.length === 1 && sizeText(this.tool, this._pt(this.pending[0]), q);
    if (size) {
      const p = this.s(...q);
      if (p) drawLabel(ctx, size, p[0] + 44, p[1] - 18, { color: COLOR.preview, border: "#c5ccd6" });
    }
    if (this.hint) {
      const p = this.s(...q); ctx.fillStyle = COLOR.hover; ctx.font = "bold 11px sans-serif"; ctx.fillText(this.hint, p[0] + 12, p[1] + 14);
    }
  }

  /** スケッチの外のスナップ先（D52・D54）を描き、当たり判定に入れる。
   *  - ほかのスケッチ（表示中のもの）: 灰色の破線。点・線の中点・線
   *  - モデル（this.modelGeo、app.js がメッシュから作る）: エッジの端点・中点・円 / 円弧の中心・直線エッジ。
   *    印はカーソルの近くだけ出す（一般的な 3D CAD と同じ）。 */
  _drawExt() {
    const ctx = this.ctx, cur = this.cursorS;
    const near = (q, r = 45) => cur && Math.hypot(q[0] - cur[0], q[1] - cur[1]) < r;
    this.extHits = [];
    const mark = (h, kind) => {                      // スナップ先の印: 端点 = 四角、中点 = 三角、中心 = 円 + 十字
      const on = this.extSnap === h.src, q = h.p;
      if (!on && !near(q)) return;
      ctx.strokeStyle = ctx.fillStyle = on ? COLOR.hover : "#8794a6"; ctx.lineWidth = on ? 2 : 1.2;
      ctx.beginPath();
      if (kind === "center") { ctx.arc(q[0], q[1], 5, 0, 2 * Math.PI); ctx.moveTo(q[0] - 7, q[1]); ctx.lineTo(q[0] + 7, q[1]); ctx.moveTo(q[0], q[1] - 7); ctx.lineTo(q[0], q[1] + 7); }
      else if (kind === "mid") { ctx.moveTo(q[0], q[1] - 5); ctx.lineTo(q[0] + 5, q[1] + 4); ctx.lineTo(q[0] - 5, q[1] + 4); ctx.closePath(); }
      else ctx.rect(q[0] - 4, q[1] - 4, 8, 8);
      ctx.stroke();
    };
    for (const s of this.ext || []) {
      for (const c of s.curves) {
        const P = c.pts.map((p) => this.v.project(p));
        if (P.some((p) => !p)) continue;
        const src = `${s.id}:${c.id}`, on = this.extSnap === src;
        ctx.strokeStyle = on ? COLOR.hover : "#8794a6"; ctx.lineWidth = on ? 2.2 : 1.2;
        ctx.setLineDash(c.construction ? [7, 4] : [3, 3]);
        ctx.beginPath(); P.forEach((p, i) => (i ? ctx.lineTo(...p) : ctx.moveTo(...p))); ctx.stroke();
        this.extHits.push({ src, name: s.name, label: `線上（${s.name}）`, type: c.type, pts: P, w: c.pts });
        if (c.type === "line") {
          const w = [0, 1, 2].map((i) => (c.pts[0][i] + c.pts[1][i]) / 2), q = this.v.project(w);
          if (q) this.extHits.push({ src: `${src}@mid`, name: s.name, label: `中点（${s.name}）`, type: "point", kind: "mid", p: q, w });
        }
      }
      ctx.setLineDash([]);
      for (const p of s.points) {
        const q = this.v.project(p.p); if (!q) continue;
        const src = `${s.id}:${p.id}`, r = this.extSnap === src ? 4 : 2;
        ctx.fillStyle = this.extSnap === src ? COLOR.hover : "#8794a6"; ctx.fillRect(q[0] - r, q[1] - r, 2 * r, 2 * r);
        this.extHits.push({ src, name: s.name, label: `点（${s.name}）`, type: "point", p: q, w: p.p });
      }
    }
    for (const h of this.extHits) if (h.kind === "mid") mark(h, "mid");
    const LBL = { vertex: "端点", mid: "中点", center: "中心" };
    const G = this.modelGeoFn?.();
    for (const m of G?.snaps || []) {
      const q = this.v.project(m.w); if (!q) continue;
      const h = { src: m.src, name: "モデル", label: `${LBL[m.kind]}（モデル）`, type: "point", kind: m.kind, p: q, w: m.w, model: true };
      this.extHits.push(h); mark(h, m.kind);
    }
    for (const e of G?.edges || []) {
      const P = e.pts.map((p) => this.v.project(p));
      if (P.some((p) => !p)) continue;
      const src = `edge:${e.name}`;
      this.extHits.push({ src, name: "モデル", label: "エッジ上（モデル）", type: e.straight ? "line" : "curve", pts: P, w: [e.pts[0], e.pts[e.pts.length - 1]], model: true });
      if (this.extSnap === src) {
        ctx.strokeStyle = COLOR.hover; ctx.lineWidth = 2.5;
        ctx.beginPath(); P.forEach((p, i) => (i ? ctx.lineTo(...p) : ctx.moveTo(...p))); ctx.stroke();
      }
    }
    // 推測線（一般的な 3D CAD の点線）: 揃えた相手の点からカーソルまで
    for (const f of this.infer || []) {
      const a = this.s(...f.from), b = this.s(...f.to); if (!a || !b) continue;
      ctx.strokeStyle = "#2f7fd8"; ctx.lineWidth = 1; ctx.setLineDash([2, 3]);
      ctx.beginPath(); ctx.moveTo(...a); ctx.lineTo(...b); ctx.stroke(); ctx.setLineDash([]);
    }
  }

  /** ワールド座標 → このスケッチの座標。 */
  _uvOf(w) {
    const p = this.sk.plane, q = [0, 1, 2].map((i) => w[i] - p.origin[i]);
    return [q[0] * p.x[0] + q[1] * p.x[1] + q[2] * p.x[2], q[0] * p.y[0] + q[1] * p.y[1] + q[2] * p.y[2]];
  }

  _extHit(sx, sy, points, { curves = false } = {}) {
    let best = null, bd = points ? SNAP_PX : HIT_PX;
    for (const h of this.extHits || []) {
      if (points !== (h.type === "point")) continue;
      if (!points && h.type === "curve" && !curves) continue;      // モデルの曲線エッジは寸法の相手だけ
      if (points) { const d = Math.hypot(h.p[0] - sx, h.p[1] - sy) + (h.kind ? 0.5 : 0); if (d < bd) { bd = d; best = h; } continue; }
      for (let i = 1; i < h.pts.length; i++) { const d = segDist([sx, sy], h.pts[i - 1], h.pts[i]); if (d < bd) { bd = d; best = h; } }
    }
    return best;
  }

  // ------------------------------------------------------------ 当たり判定
  _hit(sx, sy, { pointsOnly = false, noLabels = false, noPoints = false } = {}) {
    let best = null, bd = Infinity;
    for (const h of this.hits) {
      if (h.kind === "point") {
        if (noPoints) continue;
        const d = Math.hypot(h.p[0] - sx, h.p[1] - sy);
        if (d < SNAP_PX && d - 100 < bd) { best = h; bd = d - 100; }        // 点を優先
      } else if (!pointsOnly && !noLabels && h.kind === "label") {
        const [x, y, w, hh] = h.box;
        if (sx >= x && sx <= x + w && sy >= y && sy <= y + hh && -50 < bd) { best = h; bd = -50; }
      } else if (!pointsOnly && h.lines) {
        for (const l of h.lines) for (let i = 1; i < l.length; i++) {
          const d = segDist([sx, sy], l[i - 1], l[i]);
          if (d < HIT_PX && d < bd) { best = h; bd = d; }
        }
      }
    }
    return best;
  }

  /** カーソル位置 → 確定に使う点（既存の点 ID / "ORIGIN" / [u, v]）。水平・垂直へのスナップもここで。 */
  _resolve(sx, sy) {
    this.hint = null; this.extSnap = null; this.infer = []; this.rel = null; this.relHi = null;
    const h = this._hit(sx, sy, { pointsOnly: true });
    if (h) return h.id;
    const o = this.s(0, 0);
    if (o && Math.hypot(o[0] - sx, o[1] - sy) < SNAP_PX) return "ORIGIN";
    const xp = this._extHit(sx, sy, true);                  // ほかのスケッチの点（一致の外部参照）
    if (xp) {
      const [u, v] = this._uvOf(xp.w);
      if (this.flat) { this.hint = xp.label; return [u, v]; }        // 図面のビューの点: 位置だけ合わせる
      this.hint = xp.label; this.extSnap = xp.src;
      return { ext: xp.src, x: u, y: v };
    }
    let q = this.uv(sx, sy);
    if (!q) return null;
    const last = this.pending[this.pending.length - 1];
    let hv = null;
    if (last && (["line", "cline"].includes(this.tool) || (this.tool === "slot" && this.pending.length === 1))) {
      const a = this._pt(last), dx = q[0] - a[0], dy = q[1] - a[1], ang = Math.abs(Math.atan2(dy, dx) * 180 / Math.PI);
      if (Math.min(ang, 180 - ang) < 3) { q = [q[0], a[1]]; this.hint = hv = "H"; }
      else if (Math.abs(ang - 90) < 3) { q = [a[0], q[1]]; this.hint = hv = "V"; }
    }
    let ray = null;                                         // 直角・正接・平行に吸い付いた線の向き（線上へのスナップで保つ）
    if (last && !hv && ["line", "cline"].includes(this.tool)) {
      const r = this._relInfer(last, q);
      if (r) { q = r.q; ray = [this._pt(last), r.u]; this.hint = r.glyph; this.rel = [r.type, r.id]; this.relHi = r.id; }
    }
    // 線の中点・線上・円上へのスナップ（確定すると 中点 / 一致 の拘束が付く。一般的な 3D CAD の自動拘束）
    const g = this._hit(sx, sy), e = g && this.E[g.id];
    if (e && e.type !== "point" && !isFree(e)) {
      if (e.type === "line") {
        const A = this.P(e.p1), B = this.P(e.p2), M = mul2(add2(A, B), 0.5), ms = this.s(...M);
        if (ms && Math.hypot(ms[0] - sx, ms[1] - sy) < SNAP_PX) { this.hint = "中点"; return { mid: e.id, x: M[0], y: M[1] }; }
        const d = sub2(B, A), X = !hv && !ray && this._crossing(e, sx, sy);
        if (X) { this.hint = "交点"; return { on: e.id, x: X[0], y: X[1] }; }
        let t = dot2(sub2(q, A), d) / (dot2(d, d) || 1);
        if (hv === "H" && Math.abs(d[1]) > 1e-9) t = (q[1] - A[1]) / d[1];        // 水平・垂直を保ったまま線に乗せる
        if (hv === "V" && Math.abs(d[0]) > 1e-9) t = (q[0] - A[0]) / d[0];
        if (ray) { const t2 = rayHit(ray, A, d); if (t2 != null) t = t2; }         // 直角・正接・平行も保つ
        const p = add2(A, mul2(d, t));
        this.hint = (hv ? hv + " " : this.rel ? this.hint + " " : "") + "線上";
        return { on: e.id, x: p[0], y: p[1] };
      }
      const C = this.P(e.center), u = unit2(sub2(q, C)), p = add2(C, mul2(u, e.radius));
      this.hint = "円上"; this.rel = null; this.relHi = null;
      return { on: e.id, x: p[0], y: p[1] };
    }
    const xl = this._extHit(sx, sy, false);                 // ほかのスケッチの線の上
    if (xl && xl.type === "line") {
      const A = this._uvOf(xl.w[0]), B = this._uvOf(xl.w[1]), d = sub2(B, A);
      if (dot2(d, d) > 1e-12) {
        let t = dot2(sub2(q, A), d) / dot2(d, d);
        if (hv === "H" && Math.abs(d[1]) > 1e-9) t = (q[1] - A[1]) / d[1];
        if (hv === "V" && Math.abs(d[0]) > 1e-9) t = (q[0] - A[0]) / d[0];
        const p = add2(A, mul2(d, t));
        this.hint = (hv ? hv + " " : "") + xl.label; this.extSnap = xl.src;
        return { ext: xl.src, x: p[0], y: p[1] };
      }
    }
    if (!hv && !this.rel && this.tool in DRAW_NEED) q = this._infer(q, sx, sy);
    return q;
  }

  /** 線 e と、ほかの線の、カーソルの近くにある交点。 */
  _crossing(e, sx, sy) {
    const A = this.P(e.p1), d = sub2(this.P(e.p2), A);
    for (const h of this.hits) {
      if (h.kind !== "line" || h.id === e.id || segDist([sx, sy], ...h.lines[0]) >= SNAP_PX) continue;
      const o = this.E[h.id], B = this.P(o.p1), t = rayHit([A, d], B, sub2(this.P(o.p2), B));
      if (t == null) continue;
      const X = add2(B, mul2(sub2(this.P(o.p2), B), t)), s = this.s(...X);
      if (s && Math.hypot(s[0] - sx, s[1] - sy) < SNAP_PX) return X;
    }
    return null;
  }

  /** 推測線: カーソルが既存の点（自分・ほかのスケッチ・モデル）と縦・横に揃ったら、その座標に合わせる（拘束は付けない）。 */
  _infer(q, sx, sy) {
    const cands = [];
    for (const h of this.hits) if (h.kind === "point" && !this.pending.includes(h.id)) cands.push([h.p, this.P(h.id)]);
    for (const h of this.extHits || []) if (h.type === "point") cands.push([h.p, this._uvOf(h.w)]);
    let bx = 6, by = 6, ax = null, ay = null;
    for (const [s, u] of cands) {
      if (!u) continue;
      const dx = Math.abs(s[0] - sx), dy = Math.abs(s[1] - sy);
      if (dx < bx && dy > 2) { bx = dx; ax = u; }
      if (dy < by && dx > 2) { by = dy; ay = u; }
    }
    // 画面の縦・横がスケッチの u・v とずれている（正対していない）ときは使わない
    const o = this.s(0, 0), ux = this.s(1, 0);
    if (!o || !ux || Math.abs(ux[1] - o[1]) > 1e-3 * Math.abs(ux[0] - o[0])) return q;
    const out = [q[0], q[1]];
    if (ax) { out[0] = ax[0]; this.infer.push({ from: ax, to: null }); }
    if (ay) { out[1] = ay[1]; this.infer.push({ from: ay, to: null }); }
    for (const f of this.infer) f.to = out;
    if (ax || ay) this.hint = this.hint || "推測線";
    return out;
  }

  /** 線の作図中の推測（一般的な 3D CAD の自動拘束）: 始点につながった線に直角・円弧に正接、ほかの斜めの線に平行。
   *  3° 以内なら向きを合わせ、確定するとその拘束が付く。 */
  _relInfer(last, q) {
    const a = this._pt(last), d = sub2(q, a), L = len2(d);
    if (!a || L < 1e-9) return null;
    const cands = [];
    const id = typeof last === "string" && last !== "ORIGIN" ? last : null;
    for (const e of this.sk.entities) {
      if (e.virtual) continue;
      if (e.type === "line" && id && (e.p1 === id || e.p2 === id)) {
        const v = unit2(sub2(this.P(e.p2), this.P(e.p1)));
        cands.push({ type: "perpendicular", id: e.id, u: [-v[1], v[0]], glyph: "⊥" });
      } else if (e.type === "arc" && id && (e.start === id || e.end === id)) {
        const r = unit2(sub2(a, this.P(e.center)));
        cands.push({ type: "tangent", id: e.id, u: [-r[1], r[0]], glyph: "T" });
      } else if (e.type === "line") {
        const v = unit2(sub2(this.P(e.p2), this.P(e.p1)));
        if (Math.abs(v[0]) > 1e-6 && Math.abs(v[1]) > 1e-6) cands.push({ type: "parallel", id: e.id, u: v, glyph: "∥" });  // 水平・垂直の線は H / V に任せる
      }
    }
    let best = null, bang = 3;
    for (const c of cands) {
      const ang = Math.acos(Math.min(1, Math.abs(dot2(d, c.u)) / L)) * 180 / Math.PI;
      if (ang < bang - (c.type === "parallel" ? 0.5 : 0)) { best = c; bang = ang; }      // つながった相手を少し優先
    }
    if (!best) return null;
    return { ...best, q: add2(a, mul2(best.u, dot2(d, best.u))) };
  }

  _pt(p) { return p === "ORIGIN" ? [0, 0] : typeof p === "string" ? this.P(p) : Array.isArray(p) ? p : [p.x, p.y]; }

  // ------------------------------------------------------------ 入力（viewer.interceptor）
  down(e, [sx, sy]) {
    if (!this.sk?.plane) return false;
    if (this.patternMode?.pick) {                      // 円形パターンの中心を選ぶ
      const h = this._hit(sx, sy, { pointsOnly: true }), o = this.s(0, 0);
      const id = h ? h.id : o && Math.hypot(o[0] - sx, o[1] - sy) < SNAP_PX ? "ORIGIN" : null;
      if (!id) { this.toast("中心にする点をクリックしてください", true); return true; }
      this.patternMode.center = id === this.originId ? "ORIGIN" : id; this.patternMode.pick = false;
      this._selChanged(); return true;
    }
    if (this.tool === "select") {
      const h = this._hit(sx, sy);
      if (!h) {                                 // 何もない所: 離したときにクリック（モデルの選択）か範囲選択かを決める
        this.box = { a: [sx, sy], b: [sx, sy], ctrl: e.ctrlKey, moved: false };
        return true;
      }
      if (e.ctrlKey) { this.sel.has(h.id) ? this.sel.delete(h.id) : this.sel.add(h.id); }
      else if (!this.sel.has(h.id)) { this.sel.clear(); this.sel.add(h.id); }
      this._selChanged();
      if (e.ctrlKey) return true;
      const q = this.uv(sx, sy);
      if (h.kind === "label") {
        const c = this.sk.constraints.find((x) => x.id === h.id);
        if (c?.value != null) {                                             // 寸法の文字: ドラッグで移動
          const g = this._dimShape(c.type, c.refs, c.label);
          if (g && q) this.labelDrag = { c, grab: q, start: c.label || sub2(g.T, g.anchor), moved: false, orig: c.label };
        }
      } else if (h.kind === "point") {
        if (!this.E[h.id].fixed) this.drag = { point: h.id, busy: false, next: null, moved: false };
      } else if (q && h.kind !== "hatch") {                                 // 円・円弧は大きさ、ほかは平行移動
        this.drag = { entity: h.id, grab: q, busy: false, next: null, moved: false };
      }
      return true;
    }
    if (this.tool === "dim") { this._dimClick(sx, sy); return true; }
    if (this.tool === "extend") {
      const h = this._hit(sx, sy, { noLabels: true, noPoints: true }), q = this.uv(sx, sy);
      if (h && this.E[h.id]?.type === "line" && q) this._send("sketch.extend", { id: h.id, x: q[0], y: q[1] });
      else this.toast("延長する線の、伸ばしたい端の近くをクリックしてください", true);
      return true;
    }
    if (this.tool === "fillet" || this.tool === "chamfer") { this._cornerClick(sx, sy); return true; }
    if (this.tool === "offset") { this._offsetClick(sx, sy); return true; }
    if (this.tool === "hatch") { const q = this.uv(sx, sy); this._send("sketch.hatch", { x: q[0], y: q[1] }); return true; }
    if (this.tool === "trim") {
      const h = this._hit(sx, sy, { noLabels: true, noPoints: true });
      if (h && h.kind !== "label" && h.kind !== "point") {
        const q = this.uv(sx, sy); this._send("sketch.trim", { id: h.id, x: q[0], y: q[1] });
      }
      return true;
    }
    const p = this._resolve(sx, sy);
    if (p === null) return true;
    if (this.tool === "tarc" && !this.pending.length && (typeof p !== "string" || p === "ORIGIN")) {
      this.toast("正接円弧は、線か円弧の端点から描き始めます", true); return true;
    }
    this.pending.push(p);
    this.pendRel = this.rel;
    this._advance();
    return true;
  }

  /** フィレット・面取り: 角の点をクリック、または線を 2 本クリック。 */
  async _cornerClick(sx, sy) {
    const fil = this.tool === "fillet";
    const method = fil ? "sketch.fillet" : "sketch.chamfer";
    const val = fil ? { radius: this.opt.filletR } : { distance: this.opt.chamferD };
    const hp = this._hit(sx, sy, { pointsOnly: true });
    if (hp) { this.pending = []; await this._send(method, { point: hp.id, ...val }); return; }
    const h = this._hit(sx, sy, { noLabels: true });
    if (!h || this.E[h.id]?.type !== "line") { this.toast("角の点か、角をつくる線をクリックしてください", true); return; }
    if (this.pending.includes(h.id)) return;
    this.pending.push(h.id); this.sel.clear(); this.pending.forEach((id) => this.sel.add(id)); this.v.redraw();
    if (this.pending.length < 2) return;
    const [l1, l2] = this.pending; this.pending = []; this.sel.clear();
    await this._send(method, { l1, l2, ...val });
  }

  /** オフセット: 要素をクリックして選ぶ（先に範囲選択してあってもよい）→ オフセットする側の何もない所をクリック。 */
  async _offsetClick(sx, sy) {
    const h = this._hit(sx, sy, { noLabels: true, noPoints: true });
    if (h && h.kind !== "label" && h.kind !== "point") {
      this.sel.has(h.id) ? this.sel.delete(h.id) : this.sel.add(h.id);
      this._selChanged(); return;
    }
    const ids = [...this.sel].filter((id) => this.E[id] && this.E[id].type !== "point"), q = this.uv(sx, sy);
    if (!ids.length || !q) { this.toast("オフセットする線・円・円弧を先にクリックしてください", true); return; }
    const st = await this._send("sketch.offset", { ids, distance: this.opt.offsetD, x: q[0], y: q[1] });
    if (st?.created) { this.sel.clear(); this._selChanged(); }
  }

  move(e, [sx, sy]) {
    if (!this.sk?.plane) return;
    const q = this.uv(sx, sy);
    this.cursorS = [sx, sy];
    if (this.labelDrag) {
      if (!q) return;
      const L = this.labelDrag;
      L.moved = true;
      L.c.label = add2(L.start, sub2(q, L.grab));
      this.v.redraw();
      return;
    }
    if (this.box) {
      this.box.b = [sx, sy];
      if (Math.hypot(sx - this.box.a[0], sy - this.box.a[1]) > 4) this.box.moved = true;
      this.v.redraw();
      return;
    }
    if (this.drag) {
      if (!q) return;
      this.drag.moved = true;
      this.drag.next = q;
      this._pumpDrag();
      return;
    }
    const r = this._resolve(sx, sy);
    this.snap = typeof r === "string" ? r : null;
    this.cursor = r;
    this.cursorUV = q;
    const pickOnly = !["select", "dim"].includes(this.tool);
    const h = PICK_TOOLS.includes(this.tool)
      ? this._hit(sx, sy, { noLabels: pickOnly, noPoints: ["trim", "extend", "offset"].includes(this.tool) }) : null;
    this.hover = h ? h.id : null;
    if (this.tool === "dim") {                      // スケッチの外の相手も光らせる
      const x = h ? null : this._dimExt(sx, sy);
      this.extSnap = x?.src || null; this.hint = x?.label || null;
    }
    this.model?.hover(this.tool === "select" && !h ? [sx, sy] : null);
    this.v.redraw();
  }

  /** 範囲選択（一般的な 3D CAD と同じ）: 左→右は枠に完全に入ったもの、右→左は枠にかかったものも。 */
  _boxSelect(B) {
    const x0 = Math.min(B.a[0], B.b[0]), x1 = Math.max(B.a[0], B.b[0]), y0 = Math.min(B.a[1], B.b[1]), y1 = Math.max(B.a[1], B.b[1]);
    const inside = (p) => p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1;
    const crossing = B.b[0] < B.a[0];
    const corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    const cuts = (p, q) => corners.some((c, i) => segCross(p, q, c, corners[(i + 1) % 4]));
    if (!B.ctrl) this.sel.clear();
    for (const h of this.hits) {
      let ok;
      if (h.id === "ORIGIN" || h.id === this.originId) continue;          // 原点は範囲選択では選ばない（一般的な 3D CAD と同じ）
      if (h.kind === "point") ok = inside(h.p);
      else if (h.kind === "label") ok = inside(h.center) && this.sk.constraints.find((c) => c.id === h.id)?.value != null;
      else ok = h.lines.every((l) => l.every(inside))
        || (crossing && h.lines.some((l) => l.some(inside) || l.some((p, i) => i && cuts(l[i - 1], p))));
      if (ok) this.sel.add(h.id);
    }
    this._selChanged();
  }

  async up() {
    const B = this.box; this.box = null;
    if (B) {
      if (B.moved) this._boxSelect(B);
      else if (this.model?.pick(B.a, B.ctrl)) { if (!B.ctrl) { this.sel.clear(); this._selChanged(); } }   // モデルのエッジ・面
      else { if (!B.ctrl) { this.sel.clear(); this.model?.clear(); } this._selChanged(); }
      this.v.redraw();
      return;
    }
    const L = this.labelDrag; this.labelDrag = null;
    if (L) {
      if (L.moved) {
        const label = L.c.label; L.c.label = L.orig;
        await this._send("sketch.dim_label", { id: L.c.id, label });
      }
      return;
    }
    const d = this.drag; this.drag = null;
    if (!d || !d.moved) return;
    while (d.busy) await new Promise((r) => setTimeout(r, 5));
    const q = d.next || d.last;
    if (!q) return;
    await this._send("sketch.drag", { ...this._dragTarget(d), x: q[0], y: q[1], final: true });
  }

  dblclick(e, [sx, sy] = []) {
    if (["line", "cline", "tarc"].includes(this.tool)) { this.pending = []; return; }
    if (this.tool === "spline") { this.finishSpline(); return; }
    if (this.tool !== "select") return;
    const h = this._hit(sx, sy);
    if (this.E[h?.id]?.type === "text") { this.editLettering(h.id); return; }
    if (h?.kind === "label" && this.sk.constraints.find((c) => c.id === h.id)?.value != null) this.editDimension(h.id);
  }

  _dragTarget(d) { return d.point ? { point: d.point } : { entity: d.entity, grab: d.grab }; }

  async _pumpDrag() {
    const d = this.drag;
    if (!d || d.busy || !d.next) return;
    d.busy = true;
    const q = d.next; d.next = null; d.last = q;
    try {
      const r = await this.rpc("sketch.drag", { ...this._dragTarget(d), x: q[0], y: q[1] });
      for (const e of r.entities) Object.assign(this.E[e.id] || {}, e);
      this.v.redraw();
    } catch (err) { this.toast(err.message, true); }
    d.busy = false;
    if (d.next && this.drag === d) this._pumpDrag();
  }

  /** 作図中に数字を打つと、値の入力欄を出す。Enter でその大きさに決め、寸法も付ける（向きはカーソルの側）。 */
  typeValue(key) {
    const typed = TYPED[this.tool];
    if (!typed || !/^[0-9.]$/.test(key) || this.pending.length !== 1 || !this.cursor) return false;
    const [label, place] = typed, tool = this.tool, start = this.pending[0], q = this._pt(this.cursor), rel = this.rel;
    const at = this.s(...q);
    if (!at) return false;
    typeValues(this.cv, at, label, key, label.split(",").length, async (values) => {
      if (this.tool !== tool || this.pending[0] !== start) return;
      const a = this._pt(start), d = sub2(q, a);
      const line = tool === "line" || tool === "cline";
      const end = place(a, len2(d) > 1e-9 ? q : add2(a, [1, 0]), values);
      const st = await this._send("sketch.add", { kind: line ? "line" : tool, points: [start, end], dims: values,
        ...(line ? { construction: tool === "cline", ...(rel ? { relations: [rel] } : {}) } : {}) });
      if (!st?.created) return;
      const made = line && st.sketch.entities.find((e) => e.id === st.created[0]);
      this.pending = made ? [made.p2] : [];
      this.v.redraw();
    }, this.toast);
    return true;
  }

  async _advance() {
    const P = this.pending, t = this.tool, need = DRAW_NEED[t];
    this.v.redraw();
    if (t === "spline" && P.length > 1) {
      const near = (a, b, px) => len2(sub2(this.s(...this._pt(a)), this.s(...this._pt(b)))) < px;
      if (near(P[P.length - 1], P[P.length - 2], 3)) P.pop();                    // ダブルクリックの 2 回目
      else if (P.length > 3 && near(P[P.length - 1], P[0], SNAP_PX)) { P.pop(); this.finishSpline(true); }
      return;
    }
    if (P.length < need) return;
    const pts = P.map((p) => p);
    if (t === "text") { this.pending = []; this._newText(pts[0]); return; }
    if (t === "line" || t === "cline") {
      if (pts[0] === pts[1]) { this.pending = [pts[0]]; return; }
      const rel = this.pendRel; this.pendRel = null;
      const st = await this._send("sketch.add", { kind: "line", points: pts, construction: t === "cline", ...(rel ? { relations: [rel] } : {}) });
      const line = st?.created?.[0] && st.sketch.entities.find((e) => e.id === st.created[0]);
      this.pending = line ? [line.p2] : [];                       // 続けて次の線を引く（Esc / ダブルクリックで終了）
      if (typeof pts[1] === "string" && pts[1] !== "ORIGIN" && line) this.pending = [];   // 既存の点で閉じたら終了
      return;
    }
    if (t === "tarc") {
      const st = await this._send("sketch.add", { kind: "tarc", points: pts });
      const arc = st?.created?.[0] && st.sketch.entities.find((e) => e.id === st.created[0]);
      this.pending = arc && typeof pts[1] !== "string" ? [arc.start === pts[0] ? arc.end : arc.start] : [];   // 続けて描ける
      return;
    }
    this.pending = [];
    await this._send("sketch.add", { kind: t, points: pts, ...(t === "polygon" ? { sides: this.opt.polySides } : {}) });
  }

  /** 描きかけのスプラインを、置いた点までで作る。 */
  async finishSpline(closed = false) {
    const points = this.pending;
    this.pending = []; this.v.redraw();
    if (points.length < 2) return;
    await this._send("sketch.add", { kind: "spline", points, closed });
  }

  /** 文字: 置いた位置で中身を打つ。書体・高さ・向きは、あとから右のパネルで変えられる。 */
  _newText(at) {
    const size = { height: this.flat ? (this.opt.noteH || 3.5) / this.v.k : this.opt.textH, ...(this.opt.textFont ? { font: this.opt.textFont } : {}) };
    editText(this.cv, this.s(...this._pt(at)), "", async (text) => {
      const st = await this._send("sketch.add", { kind: "text", points: [at], text, ...size });
      const made = st?.created?.find((id) => this.E[id]?.type === "text");
      if (made) { await this.setTool("select"); this.sel.add(made); this._selChanged(); }
    });
  }

  editLettering(id) {
    const e = this.E[id];
    editText(this.cv, this.s(...this.P(e.at)), e.text, (text) => this._send("sketch.text", { id, text }));
  }

  /** スマート寸法（一般的な 3D CAD と同じ流れ）: 要素をクリック（2 つまで）→ 寸法がカーソルについてくる → 何もない所をクリックして置く
   *  → 値の入力。線・2 点は置く位置で 水平 / 垂直 / 平行 が変わる。円は直径、円弧は半径。 */
  async _dimClick(sx, sy) {
    const h = this._hit(sx, sy);
    let ent = h && h.kind !== "label" ? h.id : null;
    const x = !ent && this.pending.length < 2 ? this._dimExt(sx, sy) : null;
    if (x) {                                   // スケッチの外（ほかのスケッチ・モデル）: 参照の要素を作って相手にする（D54）
      const keep = this.pending, q = this.uv(sx, sy);
      const st = await this._send("sketch.reference", { source: x.src, ...(q ? { x: q[0], y: q[1] } : {}) });
      this.pending = keep;
      ent = st?.created?.[0];
      if (!ent) return;
    }
    if (ent && !this.pending.includes(ent) && this.pending.length < 2) {
      const next = [...this.pending, ent];
      if (this.pending.length === 1 && !planDimension(this.E, next, null)) { this.toast("この組み合わせには寸法を付けられません", true); return; }
      this.pending = next; this.sel.clear(); next.forEach((id) => this.sel.add(id)); this.v.redraw();
      return;
    }
    if (!this.pending.length) return;
    const q = this.uv(sx, sy), pv = q && this._dimPreview(this.pending, q);
    const ids = this.pending; this.pending = []; this.sel.clear();
    if (!pv) { this.toast("この要素だけでは寸法を付けられません（もう 1 つ選んでください）", true); this.v.redraw(); return; }
    const st = await this._send("sketch.dimension", { refs: ids, ...pv.plan.send, label: pv.label });
    if (st?.created?.[0]) this.editDimension(st.created[0]);
  }

  /** スマート寸法の相手になる、スケッチの外のもの（点 → 線 → モデルの曲線エッジの順）。 */
  _dimExt(sx, sy) {
    if (this.flat) return null;
    return this._extHit(sx, sy, true) || this._extHit(sx, sy, false, { curves: true });
  }

  /** 寸法の値を画面上で編集する（数値か、= で始まる式）。 */
  editDimension(cid) {
    const c = this.sk.constraints.find((x) => x.id === cid);
    this.draw();                                   // 当たり判定（ラベルの位置）を最新にする
    const h = this.hits.find((x) => x.id === cid && x.kind === "label");
    if (!c || !h || c.driven) return;                // 参照寸法の値は、ほかの寸法で決まる
    if (this.flat) {
      editValue(this.cv, h.center, { value: c.look?.value ?? c.value }, ({ value }) => value === undefined
        ? this.toast("図面では式を使えません", true) : this._send("sketch.dim_set", { id: cid, value }), this.toast);
      return;
    }
    editValue(this.cv, h.center, c, (params) => this._send("feature.edit", { id: this.sk.id, key: cid, ...params }), this.toast);
  }

  async _send(method, params) {
    if (this.flat && method === "sketch.add") params = this._styled(params);
    try {
      const st = await this.rpc(method, params);
      if (st && st.kind) this.onState(st);
      return st;
    } catch (err) { this.toast(err.message, true); return null; }
  }

  /** 図面: 今の線の種類で描く。「中心線」のツールは中心線、作図線（construction）は紙に出ない線。 */
  _styled({ construction, ...params }) {
    if (construction) return { ...params, style: "center" };
    return this.opt.style === "construction" ? { ...params, construction: true } : { ...params, style: this.opt.style || "visible" };
  }

  // ------------------------------------------------------------ 選択に対する操作
  _selChanged() { this.onSelection?.([...this.sel]); this.v.redraw(); }

  selectionKinds() {
    return [...this.sel].map((id) => (id === "ORIGIN" || id === this.originId ? "origin" : this.E[id]?.type || "constraint"));
  }

  /** 選択に寸法を付けられるか（スマート寸法の相手になるか）。 */
  canDimension() {
    const ids = [...this.sel].filter((id) => this.E[id]);
    if (ids.length !== this.sel.size || !ids.length || ids.length > 2) return false;
    if (ids.length === 1) return ["line", "circle", "arc"].includes(this.E[ids[0]].type);
    return !!planDimension(this.E, ids, null);
  }

  constrain(type) {
    const refs = [...this.sel].filter((id) => this.E[id]);
    if (!refs.length) { this.toast("要素を選んでください", true); return; }
    return this._send("sketch.constrain", { type, refs });
  }

  deleteSelected() {
    const ids = [...this.sel].filter((id) => id !== "ORIGIN"); this.sel.clear();
    if (!ids.length) { this._selChanged(); return; }
    return this._send("sketch.delete", { ids });
  }

  toggleConstruction() {
    const ids = [...this.sel].filter((id) => this.E[id] && this.E[id].type !== "point");
    if (!ids.length) { this.toast("線・円・円弧を選んでください", true); return; }
    return this._send("sketch.construction", { ids });
  }

  // ------------------------------------------------------------ スケッチパターン（D61）
  /** パターンにできる選択（原点などの仮の要素は除く）。 */
  patternIds() { return [...this.sel].filter((id) => this.E[id] && !this.E[id].virtual && id !== this.originId); }

  startPattern(kind) {
    const ids = this.patternIds();
    if (!ids.length) { this.toast("パターンにする要素を先に選んでください", true); return; }
    const prev = this.patternMode || this.lastPattern;
    this.tool = "select"; this.pending = []; this.onToolChange?.("select");
    this.patternMode = { kind, ids, count: kind === prev?.kind ? prev.count : (kind === "linear" ? 3 : 4),
      spacing: prev?.spacing || 20, angle: prev?.angle || 0, total: prev?.total || 360, center: "ORIGIN", pick: false };
    this._selChanged();
  }

  cancelPattern() { this.patternMode = null; this._selChanged(); }

  async commitPattern() {
    const m = this.patternMode; if (!m) return;
    if (!(m.count >= 2) || !Number.isInteger(m.count)) { this.toast("個数は 2 以上の整数にしてください", true); return; }
    const params = m.kind === "linear" ? { spacing: m.spacing, angle: m.angle } : { total: m.total, center: m.center };
    const st = await this._send("sketch.pattern", { ids: m.ids, kind: m.kind, count: m.count, ...params });
    if (!st?.created) return;
    this.lastPattern = m; this.patternMode = null; this.sel.clear(); this._selChanged();
  }

  /** パターンの k 番目の写しへの変換（スケッチの座標 → スケッチの座標）。 */
  _patStep(k) {
    const m = this.patternMode;
    if (m.kind === "linear") {
      const a = m.angle * Math.PI / 180, d = [k * m.spacing * Math.cos(a), k * m.spacing * Math.sin(a)];
      return (p) => add2(p, d);
    }
    const c = this._pt(m.center) || [0, 0];
    const da = (Math.abs(Math.abs(m.total) - 360) < 1e-9 ? m.total / m.count : m.total / (m.count - 1)) * Math.PI / 180 * k;
    const cs = Math.cos(da), sn = Math.sin(da);
    return (p) => { const v = sub2(p, c); return [c[0] + cs * v[0] - sn * v[1], c[1] + sn * v[0] + cs * v[1]]; };
  }

  _patternPreview() {
    const m = this.patternMode, ctx = this.ctx;
    if (!m || !(m.count >= 2) || m.count > 500) return;
    ctx.save(); ctx.strokeStyle = COLOR.preview; ctx.fillStyle = COLOR.preview; ctx.setLineDash([5, 4]); ctx.lineWidth = 1.4;
    for (let k = 1; k < Math.floor(m.count); k++) {
      const f = this._patStep(k);
      for (const id of m.ids) {
        const e = this.E[id]; if (!e) continue;
        const lines = entityLines(this.E, e).map((l) => l.map((p) => this.s(...f(p))));
        if (lines.some((l) => l.some((p) => !p))) continue;
        if (e.type === "point") { ctx.fillRect(lines[0][0][0] - 2.5, lines[0][0][1] - 2.5, 5, 5); continue; }
        ctx.beginPath(); lines.forEach((l) => l.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)))); ctx.stroke();
      }
    }
    if (m.kind === "circular") {                     // 中心の印
      const c = this.s(...(this._pt(m.center) || [0, 0]));
      if (c) { ctx.setLineDash([]); ctx.beginPath(); ctx.arc(c[0], c[1], 6, 0, 2 * Math.PI); ctx.stroke(); }
    }
    ctx.restore();
  }

  /** ミラー: 選択の中の作図線（1 本）を軸に、ほかの要素を鏡映コピーする。 */
  async mirror() {
    const ids = [...this.sel].filter((id) => this.E[id] && !this.E[id].virtual);
    const st = await this._send("sketch.mirror", { ids });
    if (st?.created) { this.sel.clear(); st.created.forEach((id) => this.sel.add(id)); this._selChanged(); }
  }

  cancel() {
    if (this.patternMode) { this.cancelPattern(); return; }
    if (this.tool === "spline" && this.pending.length > 1) { this.finishSpline(); return; }
    if (this.pending.length) { this.pending = []; this.sel.clear(); this._selChanged(); }
    else if (this.tool !== "select") this.setTool("select");
    else { this.sel.clear(); this._selChanged(); }
    this.v.redraw();
  }
}
