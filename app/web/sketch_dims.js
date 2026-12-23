// スケッチの寸法の形と、スマート寸法で付ける種類の決め方。描画と操作は sketch.js。
// どの関数も状態を持たない。E は要素の表（ID → 要素）、座標はスケッチの座標。
import { add2, cross2, dot2, len2, mul2, perp2, sub2, unit2 } from "./vec2.js";

const GAP_PX = 24, OVERSHOOT_PX = 4;
const DIAGONAL = [0.7071, 0.7071];
const PREFIX = { radius: "R", diameter: "⌀", offset: "⇥ " };
const TAU = 2 * Math.PI;

const at = (E, id) => [E[id].x, E[id].y];
const ends = (E, id) => [at(E, E[id].p1), at(E, E[id].p2)];
const anchorPoint = (E, id) => (E[id].type === "point" ? id : E[id].center);

export function dimensionText(type, value, expr) {
  const v = Math.round(Math.abs(value) * 1000) / 1000;
  return (PREFIX[type] ?? "") + v + (type === "angle" ? "°" : "") + (expr ? " ƒ" : "");
}

/** 点 q から直線 a–b に下ろした垂線の足と、その割合 t（0〜1 なら線分の上）。 */
function foot(q, [a, b]) {
  const d = sub2(b, a), t = dot2(sub2(q, a), d) / (dot2(d, d) || 1);
  return [add2(a, mul2(d, t)), t];
}

/** 今の形での寸法の値。 */
const MEASURE = {
  length: (E, [line]) => { const [a, b] = ends(E, line); return len2(sub2(b, a)); },
  hdistance: (E, [p, q]) => Math.abs(at(E, q)[0] - at(E, p)[0]),
  vdistance: (E, [p, q]) => Math.abs(at(E, q)[1] - at(E, p)[1]),
  radius: (E, [round]) => E[round].radius,
  diameter: (E, [round]) => 2 * E[round].radius,
  distance: (E, [p, other]) => {
    if (E[other].type !== "line") return len2(sub2(at(E, other), at(E, p)));
    const [a, b] = ends(E, other), d = sub2(b, a);
    return Math.abs(cross2(d, sub2(at(E, p), a))) / (len2(d) || 1);
  },
  angle: (E, [a, b]) => {
    const [u, w] = [a, b].map((id) => { const [p, q] = ends(E, id); return sub2(q, p); });
    return Math.atan2(cross2(u, w), dot2(u, w)) * 180 / Math.PI;
  },
};
export const measureDimension = (E, type, refs) => MEASURE[type]?.(E, refs) ?? 0;

// ------------------------------------------------------------ 形
// SHAPE の各関数は (E, refs, place, px, type) → { anchor, T, segs, arrows }。
// place(anchor, 既定のずれ) は文字の位置、px は画面の 1 ピクセルの長さ。

function linearShape(E, refs, place, px, type) {
  const segs = [];
  let A, B;
  if (type === "length") [A, B] = ends(E, refs[0]);
  else if (E[refs[1]].type === "line") {
    const line = ends(E, refs[1]);
    A = at(E, refs[0]);
    const [q, t] = foot(A, line);
    B = q;
    if (t < 0 || t > 1) segs.push([line[t < 0 ? 0 : 1], B, true]);             // 線の延長
  } else [A, B] = refs.map((id) => at(E, id));
  const d = { hdistance: [1, 0], vdistance: [0, 1] }[type] || unit2(sub2(B, A)), n = perp2(d);
  const anchor = mul2(add2(A, B), 0.5), T = place(anchor, mul2(n, GAP_PX * px)), h = dot2(T, n);
  const tips = [A, B].map((p) => add2(p, mul2(n, h - dot2(p, n))));             // 寸法線の両端
  [A, B].forEach((p, i) => {                                                    // 引き出し線
    const v = sub2(tips[i], p), l = len2(v);
    if (l > px) segs.push([p, l > 1e-12 ? add2(tips[i], mul2(v, OVERSHOOT_PX * px / l)) : tips[i]]);
  });
  const [ta, tb, tt] = [...tips, T].map((p) => dot2(p, d));
  const on = (t) => add2(mul2(d, t), mul2(n, h));
  segs.push([on(Math.min(ta, tb, tt)), on(Math.max(ta, tb, tt))]);              // 文字が外にあれば、そこまで延ばす
  const out = Math.sign(ta - tb) || 1;
  return { anchor, T, segs, arrows: [[tips[0], mul2(d, out)], [tips[1], mul2(d, -out)]] };
}

function roundShape(E, [id], place, px, type) {
  const C = at(E, E[id].center), r = E[id].radius;
  const T = place(C, mul2(DIAGONAL, r + GAP_PX * px)), u = unit2(sub2(T, C), DIAGONAL);
  const rim = add2(C, mul2(u, r)), far = len2(sub2(T, C)) > r ? T : rim;
  if (type === "radius") return { anchor: C, T, segs: [[C, far]], arrows: [[rim, u]] };
  const opposite = add2(C, mul2(u, -r));
  return { anchor: C, T, segs: [[opposite, far]], arrows: [[rim, u], [opposite, mul2(u, -1)]] };
}

/** 同心の 2 つの円・円弧の間隔。 */
function offsetShape(E, [id, base], place, px) {
  const C = at(E, E[id].center), r1 = E[id].radius, r0 = E[base].radius, outer = Math.max(r0, r1);
  const down = [DIAGONAL[0], -DIAGONAL[1]];
  const T = place(C, mul2(down, outer + GAP_PX * px)), u = unit2(sub2(T, C), down);
  const on = (r) => add2(C, mul2(u, r));
  const far = len2(sub2(T, C)) > outer ? T : on(outer), out = Math.sign(r1 - r0) || 1;
  return { anchor: C, T, segs: [[on(Math.min(r0, r1)), far]], arrows: [[on(r0), mul2(u, -out)], [on(r1), mul2(u, out)]] };
}

function angleShape(E, [a, b], place, px) {
  const [a1, a2] = ends(E, a), [b1, b2] = ends(E, b);
  const da = sub2(a2, a1), db = sub2(b2, b1), cr = cross2(da, db);
  const V = Math.abs(cr) < 1e-12 * len2(da) * len2(db)
    ? mul2(add2(add2(a1, a2), add2(b1, b2)), 0.25)                              // 平行: 交点が無いので 4 点の中心
    : add2(a1, mul2(da, cross2(sub2(b1, a1), db) / cr));
  const away = (p, q) => { const u = sub2(p, V), w = sub2(q, V); return unit2(len2(u) > len2(w) ? u : w); };
  const u1 = away(a1, a2), u2 = away(b1, b2);
  const T = place(V, mul2(unit2(add2(u1, u2), perp2(u1)), 2 * GAP_PX * px)), R = Math.max(len2(sub2(T, V)), px);
  const start = Math.atan2(u1[1], u1[0]);
  const sweep = ((Math.atan2(u2[1], u2[0]) - start + Math.PI) % TAU + TAU) % TAU - Math.PI;
  const N = 24, pt = (k) => { const t = start + sweep * k / N; return add2(V, mul2([Math.cos(t), Math.sin(t)], R)); };
  const segs = Array.from({ length: N }, (_, k) => [pt(k), pt(k + 1)]);
  const sign = Math.sign(sweep) || 1, tangent = (t) => mul2([-Math.sin(t), Math.cos(t)], sign);
  return { anchor: V, T, segs, arrows: [[pt(0), mul2(tangent(start), -1)], [pt(N), tangent(start + sweep)]] };
}

const SHAPE = { length: linearShape, distance: linearShape, hdistance: linearShape, vdistance: linearShape,
  radius: roundShape, diameter: roundShape, offset: offsetShape, angle: angleShape };

/** 寸法の形。label は文字の位置の、既定の位置（anchor）からのずれ（null なら自動）。px は画面の 1 ピクセルの長さ。
 *  戻り値 { anchor, T（文字の位置）, segs: [[a, b, 破線?]], arrows: [[先端, 向き]] }。描けなければ null */
export function dimensionShape(E, type, refs, label, px) {
  if (!(type in SHAPE) || refs.some((r) => !E[r])) return null;
  return SHAPE[type](E, refs, (anchor, offset) => add2(anchor, label || offset), px, type);
}

// ------------------------------------------------------------ スマート寸法

/** 2 点の寸法の向き: 置いた位置 T が 2 点の間の上下なら水平、左右なら垂直、それ以外は 2 点に平行（null）。 */
function orientation(A, B, T) {
  if (!T) return null;
  const [dx, dy] = sub2(B, A).map(Math.abs), L = len2([dx, dy]);
  if (L < 1e-12 || dx < 1e-6 * L || dy < 1e-6 * L) return null;
  const between = (i) => T[i] > Math.min(A[i], B[i]) && T[i] < Math.max(A[i], B[i]);
  const inX = between(0), inY = between(1);
  return inX === inY ? null : inX ? "hdistance" : "vdistance";
}

function isParallel(E, a, b) {
  const [u, w] = [a, b].map((id) => { const [p, q] = ends(E, id); return sub2(q, p); });
  return Math.abs(cross2(u, w)) < 1e-9 * len2(u) * len2(w);
}

/** 選んだ要素（1〜2 個）と置く位置 T から、寸法の種類・参照・API に渡す type を決める（一般的な 3D CAD と同じく、
 *  線・2 点は置いた位置で 水平 / 垂直 / 平行 が変わる）。付けられない組み合わせは null。 */
export function planDimension(E, ids, T) {
  if (ids.some((id) => !E[id] || ["spline", "ellipse", "text", "hatch"].includes(E[id].type))) return null;   // 点を選んで付ける
  const between = (p, q, otherwise) => {
    const type = orientation(at(E, p), at(E, q), T);
    return type ? { type, refs: [p, q], send: { type } } : { ...otherwise, send: {} };
  };
  const [a, b] = ids, isLine = (id) => E[id].type === "line";
  if (ids.length === 1) {
    if (isLine(a)) return between(E[a].p1, E[a].p2, { type: "length", refs: ids });
    const type = { circle: "diameter", arc: "radius" }[E[a].type];
    return type ? { type, refs: ids, send: {} } : null;
  }
  if (a === b) return null;
  if (isLine(a) && isLine(b)) {
    return isParallel(E, a, b) ? { type: "distance", refs: [E[a].p1, b], send: { type: "distance" } }
      : { type: "angle", refs: ids, send: {} };
  }
  if (isLine(a) || isLine(b)) {
    const [line, other] = isLine(a) ? [a, b] : [b, a];
    return { type: "distance", refs: [anchorPoint(E, other), line], send: {} };
  }
  const p = anchorPoint(E, a), q = anchorPoint(E, b);
  return p === q ? null : between(p, q, { type: "distance", refs: [p, q] });
}
