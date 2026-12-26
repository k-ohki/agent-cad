// GPU に置くものをまとめて持つ（D163）: WebGL の口、シェーダ、部品の形。viewer.js と scene.js が使う。
// 小窓が並ぶ画面（desk.js）では、1 つの Gpu をどの小窓も使う。同じ部品の形は、いくつの小窓に出しても GPU にもメモリにも 1 つだけになる。
// そのときは、見えない 1 枚の絵（canvas）に小窓を 1 つずつ描き、終わるたびに小窓の canvas へ写す。
import { ATTR, Part } from "./scene.js";

function bytes(s, Type) {
  const bin = atob(s), u8 = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
  return new Type(u8.buffer);
}

export class Gpu {
  /** canvas: 描く先。shared: 小窓で分け合う（描いたあとに copy で写す）。 */
  constructor(canvas, { shared = false } = {}) {
    this.canvas = canvas; this.shared = shared;
    this.gl = canvas.getContext("webgl2", { antialias: true, alpha: true, stencil: true });
    if (!this.gl) throw new Error("WebGL2 が使えません");
    this.programs = new Map();   // ソース → プログラム
    this.parts = new Map();      // 形 → { part, users }
    this.meshes = new Map();     // 形の番号と色 → 形（使われなくなったら消える）
  }

  /** 本体から届いた形を、描ける形にする。同じ番号・同じ色なら、前に作ったものを返す。 */
  decode(m) {
    if (!m) return null;
    const key = [m.id, m.part_color, ...m.face_colors].join(), known = this.meshes.get(key)?.deref();
    if (known) return known;
    for (const [k, ref] of this.meshes) if (!ref.deref()) this.meshes.delete(k);
    // 配列は写し直す。小窓の配列をそのまま持つと、小窓を閉じてもその画面のメモリが残る
    const mesh = { positions: bytes(m.positions, Float32Array), indices: bytes(m.indices, Uint32Array),
      faceOfTriangle: bytes(m.face_of_triangle, Uint32Array), edges: bytes(m.edges, Float32Array),
      faceNames: [...m.face_names], bbox: Array.from(m.bbox, (p) => [...p]), closed: m.closed, edgeOfSegment: bytes(m.edge_of_segment, Uint32Array),
      edgeNames: [...m.edge_names], edgeFaces: Array.from(m.edge_faces, (f) => [...f]), faceColors: [...m.face_colors], partColor: m.part_color };
    this.meshes.set(key, new WeakRef(mesh));
    return mesh;
  }

  /** 形を使い始める。doc = 細かさを替えた形を頼む CAD データ、base = 色の決まっていない部品の色（0〜255）。 */
  acquire(mesh, doc, base) {
    let kept = this.parts.get(mesh);
    if (!kept) this.parts.set(mesh, kept = { part: new Part(this.gl, mesh, doc, [...base]), users: 0 });
    kept.users++;
    return kept.part;
  }

  /** 使い終える。どの画面も使わなくなったら GPU から消す。 */
  release(part) {
    const kept = this.parts.get(part.mesh);
    if (--kept.users === 0) { part.free(); this.parts.delete(part.mesh); }
  }

  program(vs, fs) {
    const key = vs + fs, gl = this.gl;
    if (this.programs.has(key)) return this.programs.get(key);
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    // 属性の番号を固定する（面とピックのプログラムが同じ VAO を使うので、使わない属性が最適化で消えても番号がずれないように）
    for (const [n, i] of Object.entries(ATTR)) gl.bindAttribLocation(p, i, n);
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    p._u = {};
    this.programs.set(key, p);
    return p;
  }

  /** w×h を描き始める。view = 画面に出す canvas。 */
  begin(view, w, h) {
    const c = this.canvas, gl = this.gl;
    if (view.width !== w || view.height !== h) { view.width = w; view.height = h; }
    if (!this.shared) return;
    if (c.width < w || c.height < h) { c.width = Math.max(c.width, w); c.height = Math.max(c.height, h); }   // いちばん大きい小窓に合わせる
    gl.enable(gl.SCISSOR_TEST); gl.scissor(0, 0, w, h);
  }

  /** 描き終えた。分け合っているときは、小窓の canvas へ写す。 */
  end(view, w, h) {
    if (!this.shared) return;
    this.gl.disable(this.gl.SCISSOR_TEST);
    const out = view.getContext("2d");
    out.globalCompositeOperation = "copy";
    out.drawImage(this.canvas, 0, this.canvas.height - h, w, h, 0, 0, w, h);
  }
}
