// スケッチの要素の形を折れ線にする（描画・当たり判定・パターンの下描き用。スケッチの座標）。
// E は要素の表（ID → 要素）。スプライン・楕円・文字の形は、サーバが paths（線 = 2 点、曲線 = 3 次ベジェの制御点の列）で渡す。
import { add2, cross2, len2, mul2, sub2 } from "./vec2.js";

const TAU = 2 * Math.PI;

/** 点から形の決まらない要素（形は paths にある）。 */
export const isFree = (e) => ["spline", "ellipse", "text"].includes(e.type);

function bezierPoints(P, steps) {
  const out = [P[0]];
  for (let k = 0; k + 3 < P.length; k += 3) for (let i = 1; i <= steps; i++) {
    const t = i / steps, s = 1 - t, w = [s * s * s, 3 * s * s * t, 3 * s * t * t, t * t * t];
    out.push([0, 1].map((a) => w[0] * P[k][a] + w[1] * P[k + 1][a] + w[2] * P[k + 2][a] + w[3] * P[k + 3][a]));
  }
  return out;
}

/** 要素の折れ線の一覧（文字は線の数だけ、ほかは 1 本）。 */
export function entityLines(E, e) {
  const P = (id) => [E[id].x, E[id].y];
  if (e.type === "point") return [[[e.x, e.y]]];
  if (e.type === "line") return [[P(e.p1), P(e.p2)]];
  if (isFree(e)) return (e.paths || []).map((p) => (p.length < 4 ? p : bezierPoints(p, e.type === "spline" ? 16 : 6)));
  const [cx, cy] = P(e.center);
  let a0 = 0, sweep = TAU, r = e.radius;
  if (e.type === "arc") {
    const [sx, sy] = P(e.start), [ex, ey] = P(e.end);
    r = Math.hypot(sx - cx, sy - cy);
    a0 = Math.atan2(sy - cy, sx - cx);
    sweep = ((Math.atan2(ey - cy, ex - cx) - a0) % TAU + TAU) % TAU || TAU;
  }
  const n = Math.max(8, Math.ceil(64 * sweep / TAU));
  return [Array.from({ length: n + 1 }, (_, i) => [cx + r * Math.cos(a0 + sweep * i / n), cy + r * Math.sin(a0 + sweep * i / n)])];
}

/** 作図中の楕円: 中心 c、長軸の端 a、短軸の長さを決める点 q。 */
export function ellipsePoints(c, a, q) {
  const u = sub2(a, c), l = len2(u);
  if (l < 1e-9) return [];
  const b = Math.abs(cross2(u, sub2(q, c))) / l, v = [-u[1] / l * b, u[0] / l * b];
  return Array.from({ length: 65 }, (_, i) => add2(c, add2(mul2(u, Math.cos(TAU * i / 64)), mul2(v, Math.sin(TAU * i / 64)))));
}

/** 作図中のスプライン: 点を通るなめらかな曲線。サーバの bezier.rs の through と同じ式。 */
export function splinePoints(knots, closed) {
  const K = knots.filter((p, i) => !i || len2(sub2(p, knots[i - 1])) > 1e-9), n = K.length, spans = closed ? n : n - 1;
  if (n < 3) return K;
  const next = (i) => K[(i + 1) % n];
  const h = Array.from({ length: spans }, (_, i) => Math.max(len2(sub2(next(i), K[i])), 1e-9));
  const D = K.map(() => [0, 0]);                       // 各点での微分
  for (let pass = 0; pass < 40; pass++) for (let i = 0; i < n; i++) {
    let sum = [0, 0], weight = 0;
    const sides = [[closed || i > 0, (i + spans - 1) % spans, (i + n - 1) % n], [closed || i + 1 < n, i, (i + 1) % n]];
    for (const [there, k, other] of sides) if (there) {
      weight += 2 / h[k];
      sum = add2(sum, sub2(mul2(sub2(next(k), K[k]), 3 / (h[k] * h[k])), mul2(D[other], 1 / h[k])));
    }
    D[i] = mul2(sum, 1 / weight);
  }
  const P = [K[0]];
  for (let i = 0; i < spans; i++) {
    P.push(add2(K[i], mul2(D[i], h[i] / 3)), sub2(next(i), mul2(D[(i + 1) % n], h[i] / 3)), next(i));
  }
  return bezierPoints(P, 16);
}
