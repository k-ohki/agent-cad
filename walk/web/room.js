// 部屋のデータ（room.bin。並びは walk/src/scene.rs）を読み、質感・家具・ドアに分ける。
// 面が何かは、フィーチャーの名前と色で決める（決まりは walk/README.md の表）。長さはメートル、+Y が上。

export const KIND = { plain: 0, planks: 1, wood: 2, tatami: 3, tile: 4, fabric: 5, leaf: 6, mirror: 7, metal: 8, gloss: 9, lamp: 10, glass: 11 };

const linear = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);

/** 質感。stuff = 光を通す・光る（walk/src/scene.rs が決める）。名前で決まらなければ色で決める。 */
export function kindOf(name, color, stuff) {
  if (stuff) return KIND[stuff];
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16) / 255), high = Math.max(r, g, b), low = Math.min(r, g, b);
  const saturation = high ? (high - low) / high : 0, green = g > r * 1.1 && g > b * 1.1;
  if (/鏡|mirror/i.test(name)) return KIND.mirror;
  if (/畳|tatami/i.test(name) && !/縁/.test(name)) return KIND.tatami;
  if (/フローリング|板の床|wood floor/i.test(name)) return KIND.planks;
  if (/床$|土間|タイル|tile|floor/i.test(name)) return KIND.tile;
  if (/ソファ|クッション|カーテン|ラグ|カーペット|布団|枕|マットレス|長椅子|シーツ|の座|sofa|curtain|rug|carpet|cushion|mattress|pillow/i.test(name) && !/脚|足|棚|レール|leg|rail/i.test(name)) return KIND.fabric;
  if (green && /葉|花|植物|木|草|leaf|plant|tree/i.test(name)) return KIND.leaf;
  if (saturation < 0.12 && /取っ手|水栓|蛇口|シンク|レール|パイプ|handle|faucet|sink|steel|metal/i.test(name)) return KIND.metal;
  const hue = high === r && high > low ? 60 * (g - b) / (high - low) : -1;
  if (hue > 18 && hue < 43 && saturation > 0.18 && saturation < 0.68) return KIND.wood;
  if (high < 0.16 || (low > 0.94 && !/壁|天井|wall|ceiling/i.test(name))) return KIND.gloss;
  return KIND.plain;
}

/** 三角形の集まり。pos・nor は頂点ごとに 3 つ、mat は頂点ごとの質感の番号。 */
class Shape {
  constructor() { this.p = []; this.n = []; this.m = []; this.t = []; }
  /** src の三角形 [first, first+count) を、行ごとの 3×4 の行列 M で置いて足す。 */
  add(src, first, count, M, mat) {
    const seen = new Map();
    for (let i = first; i < first + count; i++) {
      const v = src.idx[i]; let at = seen.get(v);
      if (at === undefined) {
        seen.set(v, at = this.m.length); this.m.push(mat);
        const x = src.pos[4 * v], y = src.pos[4 * v + 1], z = src.pos[4 * v + 2], a = src.nor[16 * v + 12], b = src.nor[16 * v + 13], c = src.nor[16 * v + 14];
        for (let r = 0; r < 12; r += 4) { this.p.push(M[r] * x + M[r + 1] * y + M[r + 2] * z + M[r + 3]); this.n.push(M[r] * a + M[r + 1] * b + M[r + 2] * c); }
      }
      this.t.push(at);
    }
  }
  done() { return { pos: new Float32Array(this.p), nor: new Int8Array(this.n), mat: new Uint8Array(this.m), idx: new Uint32Array(this.t) }; }
}

export function boundsOf(pos) {
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < pos.length; i += 3) for (let k = 0; k < 3; k++) { const v = pos[i + k]; if (v < lo[k]) lo[k] = v; if (v > hi[k]) hi[k] = v; }
  return [lo, hi];
}

/** 三角形を、つながった塊に分ける（同じ位置の頂点はつながっているとみなす）: 塊ごとの三角形の番号。 */
function islands({ pos, idx }) {
  const where = new Map(), up = [];
  const root = (i) => { while (up[i] !== i) i = up[i] = up[up[i]]; return i; };
  const at = Array.from({ length: pos.length / 3 }, (_, i) => {
    const key = [0, 1, 2].map((k) => Math.round(pos[3 * i + k] * 1e4)).join();
    if (!where.has(key)) { where.set(key, up.length); up.push(up.length); }
    return where.get(key);
  });
  for (let t = 0; t < idx.length; t += 3) for (const k of [1, 2]) up[root(at[idx[t + k]])] = root(at[idx[t]]);
  const out = new Map();
  for (let t = 0; t < idx.length; t += 3) { const r = root(at[idx[t]]); if (!out.has(r)) out.set(r, []); out.get(r).push(t / 3); }
  return [...out.values()];
}

/** 三角形 list だけを取り出す。 */
function subset(s, list) {
  const map = new Map(), pos = [], nor = [], mat = [], idx = [];
  for (const t of list) for (let k = 0; k < 3; k++) {
    const v = s.idx[3 * t + k]; let at = map.get(v);
    if (at === undefined) { map.set(v, at = mat.length); mat.push(s.mat[v]); for (let c = 0; c < 3; c++) { pos.push(s.pos[3 * v + c]); nor.push(s.nor[3 * v + c]); } }
    idx.push(at);
  }
  return { pos: new Float32Array(pos), nor: new Int8Array(nor), mat: new Uint8Array(mat), idx: new Uint32Array(idx) };
}

const DOOR = /(ドア|扉|戸|ふすま|襖|障子|door)\s*\d*$/i, SLIDES = /引き?戸|ふすま|襖|障子|スライド|slid/i;

/** ドアの板（人が通れる大きさの、薄く立った板）: その向き。違えば null。 */
function panel([lo, hi]) {
  const size = [0, 1, 2].map((k) => hi[k] - lo[k]), thin = size[0] < size[2] ? 0 : 2, wide = 2 - thin;
  return size[1] > 1.6 && size[1] < 3 && size[thin] < 0.09 && size[wide] > 0.45 && size[wide] < 1.5 ? { thin, wide } : null;
}

/** 部屋の形からドアを抜き出す。groups = [{ name, first, count }]（statics.idx の範囲）。 */
function takeDoors(statics, groups) {
  const whole = groups.map((g) => {
    const s = subset(statics, Array.from({ length: g.count / 3 }, (_, i) => g.first / 3 + i));
    return islands(s).map((list) => { const shape = subset(s, list); return { name: g.name, triangles: list.map((t) => g.first / 3 + t), box: boundsOf(shape.pos), shape }; });
  }).flat();
  const doors = [], taken = new Set();
  for (const leaf of whole) {
    const at = DOOR.test(leaf.name) && panel(leaf.box); if (!at) continue;
    // 板の中と表に付いた物（ガラス・取っ手・溝）は、いっしょに動く
    const [lo, hi] = leaf.box, slack = (k) => (k === at.thin ? 0.09 : 0.004);
    const parts = whole.filter((x) => x === leaf || (!(DOOR.test(x.name) && panel(x.box)) && [0, 1, 2].every((k) => x.box[0][k] > lo[k] - slack(k) && x.box[1][k] < hi[k] + slack(k))));
    const list = parts.flatMap((x) => x.triangles).filter((t) => !taken.has(t)); list.forEach((t) => taken.add(t));
    const handle = parts.find((x) => /取っ手|引き手|ノブ|handle|knob/i.test(x.name)), mid = (b, k) => (b[0][k] + b[1][k]) / 2;
    doors.push({ name: leaf.name, slides: SLIDES.test(leaf.name), ...at, box: leaf.box, shape: subset(statics, list), hinge: handle && mid(handle.box, at.wide) < mid(leaf.box, at.wide) ? 1 : 0, open: false, t: 0, turn: 1.5 });
  }
  if (!taken.size) return { doors, rest: statics };
  return { doors, rest: subset(statics, Array.from({ length: statics.idx.length / 3 }, (_, t) => t).filter((t) => !taken.has(t))) };
}

export function read(buffer) {
  const size = new DataView(buffer).getUint32(0, true), head = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, size)));
  if (head.format !== 3) throw new Error("知らない形式のデータです");
  const from = 4 + size, src = { pos: new Float32Array(buffer, from, 4 * head.vertices), nor: new Int8Array(buffer, from, 16 * head.vertices), idx: new Uint32Array(buffer, from + 16 * head.vertices, head.parts.reduce((s, p) => s + p.groups.reduce((n, g) => n + g.count, 0), 0)) };
  const { size: m, ...light } = head.light, count = m[0] * m[1] * m[2], behind = from + 16 * head.vertices + src.idx.byteLength;
  Object.assign(light, { size: m, near: new Uint32Array(buffer, behind, count), data: new Uint16Array(buffer, behind + 4 * count, 24 * count) });
  // 質感の表（255 種まで。あふれたら最後のものを使う）
  const materials = [], number = new Map();
  const material = ({ name, color, stuff }) => {
    const kind = kindOf(name, color, stuff), key = color + kind;
    if (!number.has(key)) { if (materials.length === 255) return 254; number.set(key, materials.length); materials.push({ kind, color: [1, 3, 5].map((i) => linear(parseInt(color.slice(i, i + 2), 16) / 255)) }); }
    return number.get(key);
  };
  const fixed = new Shape(), groups = [], sets = new Map();
  for (const item of head.items) {
    const set = item.group === null ? null : sets.get(item.group) || { group: item.group, name: item.name.replace(/<\d+>$/, ""), shape: new Shape() };
    if (set) sets.set(item.group, set);
    for (const g of head.parts[item.part].groups) {
      const to = set ? set.shape : fixed;
      if (!set) groups.push({ name: g.name, first: to.t.length, count: g.count });
      to.add(src, g.first, g.count, item.matrix, material(g));
    }
  }
  const { doors, rest } = takeDoors(fixed.done(), groups);
  // 家具: 底の中心を原点にする
  const furniture = [...sets.values()].map(({ group, name, shape }) => {
    const s = shape.done(), [lo, hi] = boundsOf(s.pos), base = [(lo[0] + hi[0]) / 2, lo[1], (lo[2] + hi[2]) / 2];
    for (let i = 0; i < s.pos.length; i++) s.pos[i] -= base[i % 3];
    return { name, shape: s, at: base, height: hi[1] - lo[1], parts: head.movable.filter((m) => m.group === group) };
  });
  return { id: head.id, title: head.title, materials, light, statics: rest, doors, furniture };
}
