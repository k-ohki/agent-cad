// 三角形の並べ替え（D161）。GPU は、計算したばかりの十数個の頂点を覚えていて、続けて使えば計算し直さない。
// 続く三角形が頂点を使い回せる順に並べる（Sander ほかの Tipsify。三角形の数に比例する時間で終わる）。

const KEPT = 16;     // GPU が覚えている頂点の数の見積もり

/** 三角形の頂点の番号 I（3 つで 1 枚）を並べ替えたもの。count = 頂点の数。1 枚の中の順（表裏）は変えない。 */
export function ordered(I, count) {
  const left = new Uint32Array(count), first = new Uint32Array(count + 1);        // left = まだ出していない三角形の数
  for (const v of I) left[v]++;
  for (let v = 0; v < count; v++) first[v + 1] = first[v] + left[v];
  const next = first.slice(), around = new Uint32Array(I.length);                  // 頂点のまわりの三角形
  for (let i = 0; i < I.length; i++) around[next[I[i]]++] = Math.floor(i / 3);
  const out = new Uint32Array(I.length), done = new Uint8Array(I.length / 3), used = new Int32Array(count).fill(-KEPT - 1), recent = [];
  let n = 0, now = 0, cursor = 0, at = I.length ? I[0] : -1;
  while (at >= 0) {
    const near = [];
    for (let k = first[at]; k < first[at + 1]; k++) {
      const t = around[k]; if (done[t]) continue;
      done[t] = 1;
      for (let j = 0; j < 3; j++) {
        const v = I[3 * t + j];
        out[n++] = v; near.push(v); recent.push(v); left[v]--;
        if (now - used[v] > KEPT) used[v] = now++;
      }
    }
    // 次の中心: まわりを描き終わるまで覚えていられる頂点のうち、いちばん古いもの
    let best = -1; at = -1;
    for (const v of near) {
      if (!left[v]) continue;
      const age = now - used[v], worth = age + 2 * left[v] <= KEPT ? age : 0;
      if (worth > best) { best = worth; at = v; }
    }
    while (at < 0 && recent.length) { const v = recent.pop(); if (left[v]) at = v; }
    while (at < 0 && cursor < count) { if (left[cursor]) at = cursor; else cursor++; }
  }
  return out;
}
