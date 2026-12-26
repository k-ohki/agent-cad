// 当たりの計算: 三角形の集まりに、半直線・床・人の体・家具の底の形がどう当たるかを調べる。

const CELL = 0.5;

/** 凸包（x, z の点。反時計回り）。 */
export function hull(points) {
  const p = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]), turn = (a, b, c) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
  const half = (list) => { const out = []; for (const q of list) { while (out.length > 1 && turn(out.at(-2), out.at(-1), q) <= 1e-9) out.pop(); out.push(q); } out.pop(); return out; };
  return p.length < 3 ? p : [...half(p), ...half(p.reverse())];
}

/** 動かない三角形の集まり。水平の格子で引く。 */
export class Solid {
  constructor({ pos, idx }) {
    this.pos = pos; this.idx = idx; this.cells = new Map(); this.mark = new Uint32Array(idx.length / 3); this.turn = 0;
    for (let t = 0; t < idx.length / 3; t++) {
      const v = [0, 1, 2].map((k) => 3 * idx[3 * t + k]), xs = v.map((i) => pos[i]), zs = v.map((i) => pos[i + 2]);
      for (let i = Math.floor(Math.min(...xs) / CELL); i <= Math.floor(Math.max(...xs) / CELL); i++) for (let j = Math.floor(Math.min(...zs) / CELL); j <= Math.floor(Math.max(...zs) / CELL); j++) {
        const key = i * 65536 + j, list = this.cells.get(key); if (list) list.push(t); else this.cells.set(key, [t]);
      }
    }
  }

  /** 水平の範囲に掛かる三角形を 1 回ずつ。 */
  near(x0, z0, x1, z1, visit) {
    this.turn++;
    for (let i = Math.floor(x0 / CELL); i <= Math.floor(x1 / CELL); i++) for (let j = Math.floor(z0 / CELL); j <= Math.floor(z1 / CELL); j++)
      for (const t of this.cells.get(i * 65536 + j) || []) if (this.mark[t] !== this.turn) { this.mark[t] = this.turn; visit(t); }
  }

  /** 点 (x, z) の真下で、top 以下のいちばん高い、上を向いた面の高さ。無ければ -Infinity。 */
  floor(x, z, top) {
    const { pos: P, idx: I } = this; let best = -Infinity;
    for (const t of this.cells.get(Math.floor(x / CELL) * 65536 + Math.floor(z / CELL)) || []) {
      const a = 3 * I[3 * t], b = 3 * I[3 * t + 1], c = 3 * I[3 * t + 2];
      const ux = P[b] - P[a], uz = P[b + 2] - P[a + 2], vx = P[c] - P[a], vz = P[c + 2] - P[a + 2], det = uz * vx - ux * vz;
      if (det < 1e-12) continue;                                    // 立った面と、下を向いた面
      const u = ((z - P[a + 2]) * vx - (x - P[a]) * vz) / det, v = ((x - P[a]) * uz - (z - P[a + 2]) * ux) / det;
      if (u < -1e-6 || v < -1e-6 || u + v > 1 + 1e-6) continue;
      const y = P[a + 1] + u * (P[b + 1] - P[a + 1]) + v * (P[c + 1] - P[a + 1]);
      if (y <= top && y > best) best = y;
    }
    return best;
  }

  /** 半直線の、いちばん近い当たり { t, up }（up = 面の法線の上向きの成分）。 */
  ray(o, d, limit = Infinity) {
    const { pos: P, idx: I } = this; let best = limit, up = 0, hit = false; this.turn++;
    const flat = Math.hypot(d[0], d[2]); let i = Math.floor(o[0] / CELL), j = Math.floor(o[2] / CELL), at = 0;
    const si = Math.sign(d[0]), sj = Math.sign(d[2]), di = Math.abs(CELL / d[0]), dj = Math.abs(CELL / d[2]);
    let ti = si ? ((si > 0 ? i + 1 : i) * CELL - o[0]) / d[0] : Infinity, tj = sj ? ((sj > 0 ? j + 1 : j) * CELL - o[2]) / d[2] : Infinity;
    for (let n = 0; n < 4000 && at < Math.min(best, flat > 1e-9 ? 300 / flat : Infinity); n++) {
      for (const t of this.cells.get(i * 65536 + j) || []) {
        if (this.mark[t] === this.turn) continue; this.mark[t] = this.turn;
        const a = 3 * I[3 * t], b = 3 * I[3 * t + 1], c = 3 * I[3 * t + 2];
        const ax = P[b] - P[a], ay = P[b + 1] - P[a + 1], az = P[b + 2] - P[a + 2], bx = P[c] - P[a], by = P[c + 1] - P[a + 1], bz = P[c + 2] - P[a + 2];
        const px = d[1] * bz - d[2] * by, py = d[2] * bx - d[0] * bz, pz = d[0] * by - d[1] * bx, det = ax * px + ay * py + az * pz; if (Math.abs(det) < 1e-12) continue;
        const sx = o[0] - P[a], sy = o[1] - P[a + 1], sz = o[2] - P[a + 2], u = (sx * px + sy * py + sz * pz) / det; if (u < 0 || u > 1) continue;
        const qx = sy * az - sz * ay, qy = sz * ax - sx * az, qz = sx * ay - sy * ax, v = (d[0] * qx + d[1] * qy + d[2] * qz) / det; if (v < 0 || u + v > 1) continue;
        const far = (bx * qx + by * qy + bz * qz) / det;
        if (far > 1e-6 && far < best) { best = far; hit = true; const ny = az * bx - ax * bz; up = ny / Math.hypot(ay * bz - az * by, ny, ax * by - ay * bx); if (det < 0) up = -up; }
      }
      if (flat < 1e-9) break;
      if (ti < tj) { at = ti; ti += di; i += si; } else { at = tj; tj += dj; j += sj; }
    }
    return hit ? { t: best, up } : null;
  }

  /** 三角形を高さ y0〜y1 で切った形の、上から見た凸な多角形 [[x, z], …]。掛からなければ null。 */
  slice(t, y0, y1) {
    const { pos: P, idx: I } = this; let poly = [0, 1, 2].map((k) => { const i = 3 * I[3 * t + k]; return [P[i], P[i + 1], P[i + 2]]; });
    if (poly.every((p) => p[1] < y0) || poly.every((p) => p[1] > y1)) return null;
    for (const [y, s] of [[y0, 1], [y1, -1]]) {
      const out = [];
      poly.forEach((a, i) => {
        const b = poly[(i + 1) % poly.length], da = s * (a[1] - y), db = s * (b[1] - y);
        if (da >= 0) out.push(a);
        if (da >= 0 !== db >= 0) { const r = da / (da - db); out.push(a.map((v, k) => v + (b[k] - v) * r)); }
      });
      poly = out;
    }
    return poly.length > 1 ? poly.map((p) => [p[0], p[2]]) : null;
  }

  /** 半径 r の円柱（人の体）を、当たっている所から押し出す。返り値は新しい (x, z)。 */
  pushPerson(x, z, r, y0, y1) {
    this.near(x - r, z - r, x + r, z + r, (t) => {
      const poly = this.slice(t, y0, y1); if (!poly) return;
      let near = r, to = null;
      for (let i = 0; i < poly.length; i++) {
        const [ax, az] = poly[i], [bx, bz] = poly[(i + 1) % poly.length], dx = bx - ax, dz = bz - az, l = dx * dx + dz * dz;
        const s = l ? Math.max(0, Math.min(1, ((x - ax) * dx + (z - az) * dz) / l)) : 0, ex = x - ax - s * dx, ez = z - az - s * dz, d = Math.hypot(ex, ez);
        if (d < near && d > 1e-6) { near = d; to = [ex / d, ez / d]; }
      }
      if (to) { x += to[0] * (r - near); z += to[1] * (r - near); }
    });
    return [x, z];
  }

  /** 凸な底の形 base（世界の [x, z]）を、当たっている所から押し出す。返り値は [dx, dz, いちばん深かった食い込み]。 */
  pushBase(base, y0, y1) {
    let dx = 0, dz = 0, worst = 0; const xs = base.map((p) => p[0]), zs = base.map((p) => p[1]), pad = 0.3;
    const cx = base.reduce((s, p) => s + p[0], 0) / base.length, cz = base.reduce((s, p) => s + p[1], 0) / base.length;
    this.near(Math.min(...xs) - pad, Math.min(...zs) - pad, Math.max(...xs) + pad, Math.max(...zs) + pad, (t) => {
      const poly = this.slice(t, y0, y1); if (!poly) return;
      let least = Infinity, way = null;
      for (const ring of [base, poly]) for (let i = 0; i < ring.length; i++) {
        const [ax, az] = ring[i], [bx, bz] = ring[(i + 1) % ring.length], l = Math.hypot(bx - ax, bz - az); if (l < 1e-5) continue;
        const nx = (bz - az) / l, nz = (ax - bx) / l;
        let a0 = Infinity, a1 = -Infinity, b0 = Infinity, b1 = -Infinity;
        for (const p of base) { const v = (p[0] + dx) * nx + (p[1] + dz) * nz; if (v < a0) a0 = v; if (v > a1) a1 = v; }
        for (const p of poly) { const v = p[0] * nx + p[1] * nz; if (v < b0) b0 = v; if (v > b1) b1 = v; }
        const plus = b1 - a0, minus = a1 - b0; if (plus <= 1e-6 || minus <= 1e-6) return;     // 離れている
        const mid = (cx + dx) * nx + (cz + dz) * nz, side = mid >= (b0 + b1) / 2 ? 1 : -1, deep = side > 0 ? plus : minus;
        if (deep < least) { least = deep; way = [nx * side, nz * side]; }
      }
      if (way) { worst = Math.max(worst, least); dx += way[0] * least; dz += way[1] * least; }
    });
    return [dx, dz, worst];
  }
}

/** 床に立てた物の置き方 { x, y, z, a }（a = 縦の軸のまわりの角度）。 */
export const toWorld = (s, [x, y, z]) => { const c = Math.cos(s.a), n = Math.sin(s.a); return [s.x + c * x + n * z, s.y + y, s.z - n * x + c * z]; };
export const toLocal = (s, [x, y, z]) => { const c = Math.cos(s.a), n = Math.sin(s.a), dx = x - s.x, dz = z - s.z; return [c * dx - n * dz, y - s.y, n * dx + c * dz]; };
export const turnLocal = (s, [x, y, z]) => { const c = Math.cos(s.a), n = Math.sin(s.a); return [c * x - n * z, y, n * x + c * z]; };
