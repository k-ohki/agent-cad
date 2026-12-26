// 3D に描く形の置き場所（viewer.js が使う）。
// 同じ部品の形は GPU に 1 つだけ置き、姿勢（行列）を並べてまとめて描く。部品を動かしても、形は送り直さない。
// 見えない所の部品は描かず、手前の部品から描く（隠れる面の色を計算しないで済む）。内蔵 GPU のような、メモリと塗る速さの限られた環境のため。

/** 頂点の属性の番号（どのプログラムでも同じ）。ROW0〜2 = 姿勢の行、FIRST = その部品の最初の面の番号。 */
export const ATTR = { aPos: 0, aNor: 1, aFace: 2, aCol: 3, aRow0: 4, aRow1: 5, aRow2: 6, aFirst: 7 };
const IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
const VERTEX = 24;       // 頂点 1 つのバイト数: 位置 12・法線 4・色 4・面の番号 4
const INSTANCE = 13;     // 部品 1 つの数: 姿勢 3 行・最初の面の番号

/** 仕上げ（D174）。色の後ろに "#9aa3ab/metal" の形で付く。番号（1〜）を頂点に持たせ、色のプログラムが見え方を変える。名前は本体の Finish と同じ。 */
const FINISHES = ["matte", "gloss", "metal", "glass"], GLASS = FINISHES.indexOf("glass") + 1;

/** "#rrggbb"・"#rrggbb/metal" → [r, g, b, 仕上げの番号]（0〜255） */
const bytes = (h) => [...[1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)), FINISHES.indexOf(h.slice(8)) + 1];

/** 形の細かさごとの、本当の形からのずれ（部品の大きさに対する比）。standard のほかは、要るときに本体から受け取る。本体の Detail と同じ比にすること。 */
const LEVELS = { far: 8e-3, rough: 2e-3, standard: 1e-3, fine: 2e-4 };

/** 部品 1 種類の、細かさ 1 つの形（GPU の中）。 */
class Shape {
  constructor(gl, m, base) {
    this.gl = gl; this.mesh = m; this.bufs = [];
    const { positions: P, indices: I, faceOfTriangle: F } = m, nv = P.length / 3;
    // 法線は面の中で平均する（面ごとに頂点が分かれているので、境目は折れる）
    const N = new Float32Array(nv * 3), face = new Uint32Array(nv);
    for (let t = 0; t < I.length; t += 3) {
      const a = 3 * I[t], b = 3 * I[t + 1], c = 3 * I[t + 2], f = F[t / 3];
      const ux = P[b] - P[a], uy = P[b + 1] - P[a + 1], uz = P[b + 2] - P[a + 2];
      const vx = P[c] - P[a], vy = P[c + 1] - P[a + 1], vz = P[c + 2] - P[a + 2];
      const x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx;
      for (let k = 0; k < 3; k++) { const v = I[t + k]; N[3 * v] += x; N[3 * v + 1] += y; N[3 * v + 2] += z; face[v] = f; }
    }
    // 面の色（外観。D69）: faceColors（面ごとの色）が無ければ部品の既定の色
    const own = m.partColor ? bytes(m.partColor) : [...base, 0], colors = (m.faceColors || []).map((c) => (c ? bytes(c) : own));
    const data = new ArrayBuffer(nv * VERTEX), f32 = new Float32Array(data), i32 = new Int32Array(data), u8 = new Uint8Array(data);
    for (let v = 0; v < nv; v++) {
      const x = N[3 * v], y = N[3 * v + 1], z = N[3 * v + 2], s = 511 / (Math.hypot(x, y, z) || 1), at = v * VERTEX / 4;
      f32[at] = P[3 * v]; f32[at + 1] = P[3 * v + 1]; f32[at + 2] = P[3 * v + 2];
      i32[at + 3] = (Math.round(x * s) & 1023) | (Math.round(y * s) & 1023) << 10 | (Math.round(z * s) & 1023) << 20;
      u8.set(colors[face[v]] || own, 4 * at + 16); f32[at + 5] = face[v];
    }
    // ガラスの三角形は後ろにまとめる（向こうが透けるので、ほかを全部描いたあとに重ねる）
    const isGlass = (t) => (colors[F[t]] || own)[3] === GLASS, order = [], clear = [];
    for (let t = 0; t < F.length; t++) (isGlass(t) ? clear : order).push(t);
    const all = order.concat(clear), sorted = clear.length ? I.map((_, i) => I[3 * all[(i / 3) | 0] + i % 3]) : I;
    this.solid = 3 * order.length; this.count = I.length;
    this.faces = this._vao(data, () => {
      gl.vertexAttribPointer(ATTR.aPos, 3, gl.FLOAT, false, VERTEX, 0);
      gl.vertexAttribPointer(ATTR.aNor, 4, gl.INT_2_10_10_10_REV, true, VERTEX, 12);
      gl.vertexAttribPointer(ATTR.aCol, 4, gl.UNSIGNED_BYTE, true, VERTEX, 16);
      gl.vertexAttribPointer(ATTR.aFace, 1, gl.FLOAT, false, VERTEX, 20);
      for (const k of [ATTR.aPos, ATTR.aNor, ATTR.aCol, ATTR.aFace]) gl.enableVertexAttribArray(k);
      const ib = gl.createBuffer(); this.bufs.push(ib);
      this.indexType = nv < 65536 ? gl.UNSIGNED_SHORT : gl.UNSIGNED_INT;
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, nv < 65536 ? new Uint16Array(sorted) : sorted, gl.STATIC_DRAW);
    });
    this.points = m.edges ? m.edges.length / 3 : 0;
    this.edges = this.points ? this._vao(m.edges, () => {
      gl.vertexAttribPointer(ATTR.aPos, 3, gl.FLOAT, false, 0, 0); gl.enableVertexAttribArray(ATTR.aPos);
    }) : null;
  }

  _vao(data, attributes) {
    const gl = this.gl, vao = gl.createVertexArray(), b = gl.createBuffer(); this.bufs.push(b);
    gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    attributes();
    for (const k of [ATTR.aRow0, ATTR.aRow1, ATTR.aRow2, ATTR.aFirst]) { gl.enableVertexAttribArray(k); gl.vertexAttribDivisor(k, 1); }
    gl.bindVertexArray(null);
    return vao;
  }

  free() { this.gl.deleteVertexArray(this.faces); this.gl.deleteVertexArray(this.edges); this.bufs.forEach((b) => this.gl.deleteBuffer(b)); }
}

/** 部品 1 種類。細かさの違う形を持つ。doc = 細かさを替えた形を本体に頼むときの CAD データ（無ければ普段の形だけ）。 */
export class Part {
  constructor(gl, mesh, doc, base) {
    this.gl = gl; this.mesh = mesh; this.doc = doc; this.base = base;
    this.shapes = { standard: new Shape(gl, mesh, base) };           // null = 作れなかった
    const [lo, hi] = this.bounds(IDENTITY); this.size = Math.hypot(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
  }

  /** 1 画素が pixel（mm）に当たる大きさで映すとき、使いたい細かさ。 */
  level(pixel, { coarse, fine, most }) {
    const off = (name) => LEVELS[name] * this.size / pixel;
    if (!this.doc) return "standard";
    if (off("far") <= coarse) return "far";
    if (off("rough") <= coarse) return "rough";
    return off("standard") > fine && this.shapes.standard.count / 3 <= most ? "fine" : "standard";
  }

  /** 使いたい細かさに代わる、今ある形。 */
  shape(level) { return this.shapes[level] || (level === "far" && this.shapes.rough) || this.shapes.standard; }

  /** 本体から届いた形を加える（作れなければ null）。 */
  put(level, mesh) { this.shapes[level] = mesh && new Shape(this.gl, { ...mesh, closed: this.mesh.closed }, this.base); }

  free() { for (const s of Object.values(this.shapes)) s?.free(); }

  /** 姿勢 M（行優先）で置いたときの範囲 [最小, 最大]。 */
  bounds(M) {
    const P = this.mesh.positions, lo = [0, 0, 0], hi = [0, 0, 0];
    for (let k = 0; k < 3; k++) {
      const a = M[4 * k], b = M[4 * k + 1], c = M[4 * k + 2]; let l = Infinity, h = -Infinity;
      for (let i = 0; i < P.length; i += 3) { const v = a * P[i] + b * P[i + 1] + c * P[i + 2]; if (v < l) l = v; if (v > h) h = v; }
      lo[k] = l + M[4 * k + 3]; hi[k] = h + M[4 * k + 3];
    }
    return [lo, hi];
  }
}

export class Scene {
  /** base: 色の決まっていない部品の色（0〜255）。 */
  constructor(gpu, base) {
    const gl = gpu.gl;
    this.gpu = gpu; this.gl = gl; this.base = base; this.parts = new Map(); this.runs = [];
    this.items = [];             // occ = 隠れているかの覚え（occlusion.js。view = 最後に調べた視点）
    this.version = 0;            // 形か配置が変わるたびに増える
    this.looks = 0;              // どれかの部品の細かさが変わるたびに増える
    this.seen = [];              // 画面の中の部品（隠れたものも）
    this.missing = new Map();    // 使いたいのに、まだ無い細かさ: 部品 → 細かさ
    this.instances = gl.createBuffer();
    // 姿勢を持たずに描くもの（軸・断面の板・ハンドル）は、そのままの位置に出る
    [ATTR.aRow0, ATTR.aRow1, ATTR.aRow2].forEach((k, i) => gl.vertexAttrib4fv(k, IDENTITY.slice(4 * i, 4 * i + 4)));
  }

  /** 描くものを決める。items: [{ mesh, doc, matrix（行優先 4×4。無ければそのまま）, firstFace }]。同じ mesh の形は使い回す。 */
  set(items) {
    const before = this.items;
    this.items = items.filter((x) => x.mesh.indices.length).map(({ mesh, doc, matrix, firstFace = 0 }, i) => {
      if (!this.parts.has(mesh)) this.parts.set(mesh, this.gpu.acquire(mesh, doc, this.base));
      const part = this.parts.get(mesh), M = Array.from(matrix || IDENTITY).slice(0, 12), old = before[i];
      const kept = old?.part === part, same = kept && M.every((v, k) => v === old.M[k]);       // 動いていない部品の範囲は計算し直さない
      const mirrored = M[0] * (M[5] * M[10] - M[6] * M[9]) - M[1] * (M[4] * M[10] - M[6] * M[8]) + M[2] * (M[4] * M[9] - M[5] * M[8]) < 0;
      const state = kept ? { shape: old.shape, occ: old.occ } : { shape: part.shapes.standard, occ: { hidden: false, misses: 0, view: null, waiting: false } };
      return { part, ...state, margin: LEVELS.standard * part.size, M, firstFace, closed: mesh.closed && !mirrored, box: same ? old.box : part.bounds(M) };
    });
    const used = new Set(this.items.map((x) => x.part));
    for (const [mesh, part] of this.parts) if (!used.has(part)) { this.gpu.release(part); this.parts.delete(mesh); }
    this.version++;
  }

  /** 使っていた GPU のメモリを返す（小窓を閉じるとき）。 */
  free() { this.set([]); this.gl.deleteBuffer(this.instances); }

  /** 全体の範囲 [最小, 最大]。 */
  bounds() {
    return [Math.min, Math.max].map((f, i) => [0, 1, 2].map((k) => f(...this.items.map((x) => x.box[i][k]))));
  }

  /** 視点から見える部品を選び、手前から並べて姿勢を送る。section: 断面（dot(normal, p) > offset の側は見えない）。
   *  look: { coarse, fine, most（render_mode.js）, occlusion: 隠れていると分かっている部品を省くか, want: 無い細かさを missing に控えるか, all: 画面の外の部品も描くか（影を落とす） }。 */
  prepare({ mvp: m, eye, fwd, near, pixel, dist }, section, look) {
    // 画面の範囲の 6 つの平面（a·p + d ≥ 0 が中）
    const planes = [0, 1, 2].flatMap((r) => [1, -1].map((s) => [0, 1, 2, 3].map((c) => m[4 * c + 3] + s * m[4 * c + r])));
    if (section) planes.push([...section.normal.map((v) => -v), section.offset]);
    const groups = new Map();
    this.seen = []; if (look.want) this.missing.clear();
    for (const x of this.items) {
      const [lo, hi] = x.box;
      if (!look.all && planes.some((p) => p[3] + x.margin * Math.hypot(p[0], p[1], p[2]) + p[0] * (p[0] > 0 ? hi : lo)[0] + p[1] * (p[1] > 0 ? hi : lo)[1] + p[2] * (p[2] > 0 ? hi : lo)[2] < 0)) { x.occ.hidden = false; x.occ.misses = 0; continue; }
      let depth = 0; for (let k = 0; k < 3; k++) depth += fwd[k] * ((fwd[k] > 0 ? lo : hi)[k] - eye[k]);
      x.depth = depth; x.pixel = dist ? pixel * Math.max(depth, near) / dist : pixel;      // 透視投影では、遠いほど 1 画素が大きい
      this.seen.push(x);
      if (look.occlusion && x.occ.hidden) continue;
      const level = x.part.level(x.pixel, look), shape = x.part.shape(level);
      if (look.want && x.part.shapes[level] === undefined) this.missing.set(x.part, level);
      if (shape !== x.shape) { x.shape = shape; this.looks++; }
      const g = groups.get(x.shape) || { depth: Infinity, list: [] };
      g.list.push([depth, x]); g.depth = Math.min(g.depth, depth); groups.set(x.shape, g);
    }
    const order = [...groups].sort((a, b) => a[1].depth - b[1].depth);
    const data = new Float32Array(INSTANCE * order.reduce((s, [, g]) => s + g.list.length, 0));
    let n = 0;
    this.runs = order.map(([shape, g]) => {
      const run = { shape, first: n, count: g.list.length, closed: !section && g.list.every(([, x]) => x.closed) };
      for (const [, x] of g.list.sort((a, b) => a[0] - b[0])) { data.set(x.M, INSTANCE * n); data[INSTANCE * n + 12] = x.firstFace; n++; }
      return run;
    });
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.instances); gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
  }

  _place(first) {
    const gl = this.gl, step = 4 * INSTANCE, at = first * step;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.instances);
    [ATTR.aRow0, ATTR.aRow1, ATTR.aRow2].forEach((k, i) => gl.vertexAttribPointer(k, 4, gl.FLOAT, false, step, at + 16 * i));
    gl.vertexAttribPointer(ATTR.aFirst, 1, gl.FLOAT, false, step, at + 48);
  }

  /** prepare() で選んだ部品の面を描く。閉じた立体の裏を向いた面は、手前の面に必ず隠れるので描かない（断面で切ったときは見える）。
   *  which: "all" = 全部、"solid" = 透けない面、"glass" = ガラスの面。 */
  drawFaces(which = "all") {
    const gl = this.gl;
    for (const { shape, first, count, closed } of this.runs) {
      const from = which === "glass" ? shape.solid : 0, to = which === "solid" ? shape.solid : shape.count;
      if (from === to) continue;
      if (closed) gl.enable(gl.CULL_FACE); else gl.disable(gl.CULL_FACE);
      gl.bindVertexArray(shape.faces); this._place(first);
      gl.drawElementsInstanced(gl.TRIANGLES, to - from, shape.indexType, from * (shape.indexType === gl.UNSIGNED_SHORT ? 2 : 4), count);
    }
    gl.disable(gl.CULL_FACE);
  }

  /** ガラスの面を、描いた絵に重ねる。奥行きは書かない（ガラスの向こうのものを、あとから描いても消さない）。 */
  drawGlass() {
    const gl = this.gl;
    if (this.runs.every(({ shape }) => shape.solid === shape.count)) return;
    gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    this.drawFaces("glass");
    gl.depthMask(true); gl.disable(gl.BLEND);
  }

  /** prepare() で選んだ部品のエッジを描く。 */
  drawEdges(color) {
    this.gl.vertexAttrib3fv(ATTR.aCol, color);
    for (const { shape, first, count } of this.runs) {
      if (!shape.edges) continue;
      this.gl.bindVertexArray(shape.edges); this._place(first);
      this.gl.drawArraysInstanced(this.gl.LINES, 0, shape.points, count);
    }
  }

  /** 平面 dot(n, p) = offset と三角形の交線（2 点ずつ。平面をまたぐ三角形ごとに 1 本）。 */
  cut(n, offset) {
    const out = [];
    for (const { shape, M, margin, box: [lo, hi] } of this.items) {
      let near = -offset, far = -offset;
      for (let k = 0; k < 3; k++) { near += n[k] * (n[k] > 0 ? lo : hi)[k]; far += n[k] * (n[k] > 0 ? hi : lo)[k]; }
      if (near > margin || far < -margin) continue;
      const { positions: P, indices: I } = shape.mesh;
      const [a, b, c, d] = [0, 1, 2, 3].map((k) => n[0] * M[k] + n[1] * M[4 + k] + n[2] * M[8 + k]);      // 部品の座標での平面
      const dist = (v) => a * P[3 * v] + b * P[3 * v + 1] + c * P[3 * v + 2] + d - offset;
      for (let t = 0; t < I.length; t += 3) {
        const v = [I[t], I[t + 1], I[t + 2]], e = v.map(dist);
        for (let i = 0; i < 3; i++) {
          const j = (i + 1) % 3;
          if ((e[i] > 0) === (e[j] > 0)) continue;                                    // 0 は「消さない側」に数える
          const s = e[i] / (e[i] - e[j]), q = [0, 1, 2].map((k) => P[3 * v[i] + k] + s * (P[3 * v[j] + k] - P[3 * v[i] + k]));
          for (let k = 0; k < 12; k += 4) out.push(M[k] * q[0] + M[k + 1] * q[1] + M[k + 2] * q[2] + M[k + 3]);
        }
      }
    }
    return new Float32Array(out);
  }
}
