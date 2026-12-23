// 平面のベクトル [x, y] と、線分・円の小さな計算（スケッチの画面で共用）。

export const add2 = (a, b) => [a[0] + b[0], a[1] + b[1]];
export const sub2 = (a, b) => [a[0] - b[0], a[1] - b[1]];
export const mul2 = (a, k) => [a[0] * k, a[1] * k];
export const dot2 = (a, b) => a[0] * b[0] + a[1] * b[1];
export const cross2 = (a, b) => a[0] * b[1] - a[1] * b[0];
export const perp2 = (a) => [-a[1], a[0]];
export const len2 = (a) => Math.hypot(a[0], a[1]);
export const polar2 = (c, r, angle) => [c[0] + r * Math.cos(angle), c[1] + r * Math.sin(angle)];
/** 単位ベクトル。長さが 0 なら fallback。 */
export const unit2 = (a, fallback = [1, 0]) => { const l = len2(a); return l > 1e-12 ? mul2(a, 1 / l) : fallback; };

/** 半直線 ray = [始点, 向き] と 線 A + t·d の交点の t（平行なら null）。 */
export function rayHit([o, u], A, d) {
  const den = cross2(u, d);
  return Math.abs(den) < 1e-12 ? null : cross2(sub2(A, o), u) / den;
}

/** 3 点を通る円の中心（一直線なら null）。 */
export function circumcenter(a, b, c) {
  const d = 2 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
  if (Math.abs(d) < 1e-12) return null;
  const qa = dot2(a, a), qb = dot2(b, b), qc = dot2(c, c);
  return [(qa * (b[1] - c[1]) + qb * (c[1] - a[1]) + qc * (a[1] - b[1])) / d,
    (qa * (c[0] - b[0]) + qb * (a[0] - c[0]) + qc * (b[0] - a[0])) / d];
}

/** 線分 p–q と a–b が交わるか。 */
export function segCross(p, q, a, b) {
  const side = (u, v, w) => Math.sign(cross2(sub2(v, u), sub2(w, u)));
  return side(p, q, a) !== side(p, q, b) && side(a, b, p) !== side(a, b, q);
}

/** 点 p から線分 a–b までの距離。 */
export function segDist(p, a, b) {
  const d = sub2(b, a), l = dot2(d, d);
  const t = l ? Math.max(0, Math.min(1, dot2(sub2(p, a), d) / l)) : 0;
  return len2(sub2(add2(a, mul2(d, t)), p));
}
