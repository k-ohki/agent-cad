// ほかの部品に隠れた部品を見つける（D161）。
// 部品を描いたあとの奥行きに、部品を囲む箱を（色も奥行きも書かずに）重ね、1 画素でも見えるかを GPU に聞く。答えは 1〜3 コマ遅れて届く。
// 箱が見えなければ、中の部品も見えない。いちばん手前の部品の箱は必ず見えるので、互いに隠し合って両方消えることはない。
//
// 視点が動いている間は、隠れていた部品が遅れて現れることがある。止まったら、隠したままの部品を今の視点で必ず確かめ直す（stale）。

import { ATTR } from "./scene.js";

const LEAST = { parts: 4, triangles: 3e4 };       // これより小さい表示では、調べる手間のほうが大きい
const EVERY = 8;                                  // 動いている間、見えている部品を調べる間隔（コマ）

export class Occlusion {
  constructor(gl) {
    this.gl = gl; this.pending = []; this.view = null; this.turn = 0;
    const P = [];
    for (let axis = 0; axis < 3; axis++) for (const side of [0, 1]) for (const [u, v] of [[0, 0], [1, 0], [1, 1], [0, 0], [1, 1], [0, 1]]) {
      const p = [0, 0, 0]; p[axis] = side; p[(axis + 1) % 3] = u; p[(axis + 2) % 3] = v; P.push(...p);
    }
    this.box = gl.createVertexArray(); gl.bindVertexArray(this.box);
    this.corners = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(P), gl.STATIC_DRAW);
    gl.vertexAttribPointer(ATTR.aPos, 3, gl.FLOAT, false, 0, 0); gl.enableVertexAttribArray(ATTR.aPos);
    gl.bindVertexArray(null);
  }

  free() {
    for (const { query } of this.pending) this.gl.deleteQuery(query);
    this.pending = []; this.gl.deleteVertexArray(this.box); this.gl.deleteBuffer(this.corners);
  }

  /** 調べる値打ちのある表示か。seen = 画面の中の部品。 */
  static worth(seen) { return seen.length >= LEAST.parts && seen.reduce((s, x) => s + x.shape.count / 3, 0) >= LEAST.triangles; }

  /** 今描いた絵の奥行きで、部品の箱が見えるかを聞く。線のプログラムを使い始めてから呼ぶ。view = 視点と配置を表す文字列。 */
  test(seen, view, cam, moving) {
    const gl = this.gl;
    this.view = view; this.turn++;
    gl.colorMask(false, false, false, false); gl.depthMask(false); gl.bindVertexArray(this.box);
    seen.forEach((x, i) => {
      const o = x.occ;
      if (o.waiting || o.view === view || (!o.hidden && moving && (this.turn + i) % EVERY)) return;
      // エッジの線の太さと、細かさを替えたときのずれの分だけ、箱を広げる
      const [lo, hi] = x.box, pad = 4 * x.pixel + 2 * x.margin;
      if (x.depth - pad <= cam.near) { o.hidden = false; o.misses = 0; o.view = view; return; }      // 目が箱の中にあるかもしれない
      [ATTR.aRow0, ATTR.aRow1, ATTR.aRow2].forEach((row, k) => {
        const r = [0, 0, 0, lo[k] - pad]; r[k] = hi[k] - lo[k] + 2 * pad; gl.vertexAttrib4fv(row, r);
      });
      const query = gl.createQuery();
      gl.beginQuery(gl.ANY_SAMPLES_PASSED_CONSERVATIVE, query); gl.drawArrays(gl.TRIANGLES, 0, 36); gl.endQuery(gl.ANY_SAMPLES_PASSED_CONSERVATIVE);
      o.waiting = true; this.pending.push({ query, o, view });
    });
    [ATTR.aRow0, ATTR.aRow1, ATTR.aRow2].forEach((row, k) => gl.vertexAttrib4fv(row, [0, 1, 2, 3].map((i) => (i === k ? 1 : 0))));
    gl.bindVertexArray(null); gl.colorMask(true, true, true, true); gl.depthMask(true);
  }

  /** 届いた答えを読む。描き直しが要る（隠していた部品が見える）なら true。 */
  read() {
    const gl = this.gl; let changed = false;
    this.pending = this.pending.filter(({ query, o, view }) => {
      if (!gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) return true;
      const visible = !!gl.getQueryParameter(query, gl.QUERY_RESULT);
      gl.deleteQuery(query); o.waiting = false; o.view = view;
      if (visible) { changed ||= o.hidden; o.hidden = false; o.misses = 0; }
      else if (++o.misses >= 2 || view === this.view) o.hidden = true;      // 前の視点での答えは、2 回続いたら信じる
      return false;
    });
    return changed;
  }

  /** 今の視点で確かめていないのに、隠したままの部品があるか。 */
  static stale(seen, view) { return seen.some((x) => x.occ.hidden && x.occ.view !== view); }
}
