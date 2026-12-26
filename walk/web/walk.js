// ウォークスルーの画面: 歩く・見回す・見取り図、家具の配置、間取りの小さな図。

import { hull, Solid, toLocal, toWorld } from "./body.js";
import { axesOf, Screen } from "./draw.js";
import { Layout } from "./layout.js";
import { boundsOf, read } from "./room.js";

const EYE = 1.5, GIRTH = 0.17, STEP_UP = 0.28, HEAD = 1.65, CUT = 2.06;      // 目の高さ・体の半径・上がれる段差・当たる高さ・見取り図で切る高さ
const $ = (s) => document.querySelector(s), canvas = $("#view");
const stop = (text) => { $("#cover").hidden = false; $("#cover").textContent = text; };

async function main() {
  const answer = await fetch("room.bin"); if (!answer.ok) throw new Error("部屋のデータがありません");
  const data = await answer.arrayBuffer(); if (data.byteLength < 8) throw new Error("部屋のデータが壊れています。もう一度書き出してください");
  const room = read(data), statics = new Solid(room.statics), doors = room.doors, screen = new Screen(canvas, room);
  for (const d of doors) { d.solid = new Solid(d.shape); d.hinged = [0, 0]; d.place = [0, 0, 0, 0]; }

  // ------------------------------------------------------------ 描き直し
  let dirty = true;
  const again = () => { dirty = true; };
  const layout = new Layout(room, statics, () => { again(); panel(); });

  // ------------------------------------------------------------ 歩く
  const me = { x: 0, y: 0, z: 0, yaw: 0, pitch: -0.08 }, box = boundsOf(Float32Array.from([room.statics, ...doors.map((d) => d.shape)].flatMap((s) => boundsOf(s.pos).flat()))), orbit = { yaw: 0.45, pitch: 1.0, far: 0, at: [0, 0, 0] };
  let over = false;
  const shut = () => doors.filter((d) => d.t < 0.8);
  function push(x, z, y) {
    const y0 = y + STEP_UP, y1 = y + HEAD;
    for (let i = 0; i < 4; i++) {
      const from = [x, z];
      [x, z] = statics.pushPerson(x, z, GIRTH, y0, y1);
      for (const d of shut()) [x, z] = d.solid.pushPerson(x, z, GIRTH, y0, y1);
      for (const s of layout.list) {
        const p = toLocal(s, [x, 0, z]), [a, b] = layout.kinds[s.kind].solid.pushPerson(p[0], p[2], GIRTH, y0 - s.y, y1 - s.y);
        if (a !== p[0] || b !== p[2]) { const q = toWorld(s, [a, 0, b]); x = q[0]; z = q[2]; }
      }
      if (Math.hypot(x - from[0], z - from[1]) < 1e-4) return { x, z, free: true };
    }
    return { x, z, free: false };
  }
  /** (x, z) に立てるか。立てれば、その床の高さ。top = 探す高さの上限。 */
  function stand(x, z, top) { const y = layout.floor(x, z, top); return Number.isFinite(y) && !(y < top - 1.2) ? y : null; }
  function go(x, z, dx, dz) {
    const n = Math.ceil(Math.hypot(dx, dz) / 0.05) || 1, stuck = !push(x, z, me.y).free;
    for (let i = 0; i < n; i++) {
      const p = push(me.x + dx / n, me.z + dz / n, me.y), y = stand(p.x, p.z, me.y + STEP_UP);
      if (y === null || (!p.free && !stuck)) break;
      me.x = p.x; me.z = p.z; me.y = y;
    }
  }
  let height = 0;                                                   // なめらかに変わる足もとの高さ

  /** はじめの場所: 屋根の下で、まわりがいちばん開けた所。いちばん遠くまで見える方を向く。 */
  function findStart() {
    // 光を計算してある範囲から探す
    const { low, size, step: cell } = room.light, lo = box[0].map((v, k) => Math.max(v, low[k])), hi = box[1].map((v, k) => Math.min(v, low[k] + size[k] * cell)); let best = null; const gap = Math.max(0.4, Math.sqrt((hi[0] - lo[0]) * (hi[2] - lo[2]) / 900));
    for (let x = lo[0] + gap / 2; x < hi[0]; x += gap) for (let z = lo[2] + gap / 2; z < hi[2]; z += gap) {
      // 下の階から順に、頭のつかえない床を探す
      for (let top = lo[1] + 0.6, tries = 0; tries < 6 && top < hi[1] + 0.1; tries++, top += 1.2) {
        const y = statics.floor(x, z, top); if (!Number.isFinite(y) || y < top - 1.2 || layout.floor(x, z, y + 0.5) > y + 0.05) continue;
        const up = statics.ray([x, y + 0.02, z], [0, 1, 0]); if ((up && up.t < 1.9) || !push(x, z, y).free || Math.hypot(push(x, z, y).x - x, push(x, z, y).z - z) > 1e-3) continue;
        const sight = Array.from({ length: 16 }, (_, i) => { const a = i * Math.PI / 8, d = [-Math.sin(a), 0, -Math.cos(a)], o = [x, y + 1.2, z]; return Math.min(statics.ray(o, d, 12)?.t ?? 12, layout.hit(o, d, 12)?.t ?? 12, ...doors.map((q) => q.solid.ray(o, d, 12)?.t ?? 12)); });
        // まわり 40 cm も同じ高さの、広い床か（台や棚の上でない）
        const flat = sight.filter((_, i) => Math.abs(statics.floor(x - 0.4 * Math.sin(i * Math.PI / 8), z - 0.4 * Math.cos(i * Math.PI / 8), y + 0.1) - y) < 0.06).length; if (flat < 13) continue;
        const score = (up ? 100 : 0) + sight.filter((v) => v < 12).length * 3 + Math.min(1.2, ...sight) * 10 + sight.reduce((a, b) => a + Math.min(b, 6), 0) / 16;
        if (!best || score > best.score) best = { score, x, y, z, yaw: sight.indexOf(Math.max(...sight)) * Math.PI / 8 };
        break;
      }
    }
    return best;
  }
  const start = findStart();
  function toStart() { if (!start) return false; Object.assign(me, { x: start.x, y: start.y, z: start.z, yaw: start.yaw, pitch: -0.08 }); height = me.y; setOver(false); return true; }

  /** ドア: 向かって歩くと開き、離れると閉まる。 */
  function updateDoors(dt, mx, mz) {
    for (const d of doors) {
      const [lo, hi] = d.box, p = [me.x, 0, me.z], mid = (lo[d.thin] + hi[d.thin]) / 2, side = p[d.thin] - mid, along = p[d.wide], out = Math.max(lo[d.wide] - along, along - hi[d.wide], 0);
      const toward = (d.thin === 0 ? mx : mz) * -Math.sign(side), level = me.y > lo[1] - 0.5 && me.y < hi[1];
      if (over || !level) d.open = false;
      else if (!d.open && toward > 0.7 && Math.abs(side) < 0.6 && out < 0.05) { d.open = true; if (!d.t) aim(d, side); }
      else if (d.open && Math.hypot(side, out) > 0.95) d.open = false;
      const t = Math.max(0, Math.min(1, d.t + (d.open ? dt : -dt) * 2.5));
      if (t !== d.t) {
        d.t = t; const e = t * t * (3 - 2 * t); again();
        if (d.slides) { d.place = [0, 0, 0, 0]; d.place[d.wide] = d.slide * e; } else { d.place = [0, 0, 0, d.turn * e]; }
      }
    }
  }
  /** 開く向きを決める。開き戸は歩く人から離れる向き、引き戸は邪魔な物の少ない方。 */
  function aim(d, side) {
    const [lo, hi] = d.box, w = hi[d.wide] - lo[d.wide], mid = (lo[d.thin] + hi[d.thin]) / 2;
    if (!d.slides) {
      const at = d.hinge ? hi[d.wide] : lo[d.wide]; d.hinged = d.thin === 0 ? [mid, at] : [at, mid];
      const s = -Math.sign(side) * (d.hinge ? -1 : 1); d.turn = 1.5 * (d.thin === 0 ? s : -s); return;
    }
    const room = (s) => { const o = [0, (lo[1] + hi[1]) / 2, 0], v = [0, 0, 0]; o[d.thin] = mid; o[d.wide] = s > 0 ? hi[d.wide] + 0.01 : lo[d.wide] - 0.01; v[d.wide] = s; return statics.ray(o, v, w)?.t ?? w; };
    d.slide = room(1) >= room(-1) ? w * 0.94 : -w * 0.94;
  }

  // ------------------------------------------------------------ 視点
  function setOver(v) { over = v; if (v) orbit.at = [(box[0][0] + box[1][0]) / 2, me.y, (box[0][2] + box[1][2]) / 2]; if (v && !orbit.far) orbit.far = 1.15 * Math.hypot(box[1][0] - box[0][0], box[1][2] - box[0][2]); $("#over").textContent = v ? "歩く" : "見取り図"; $("#over").classList.toggle("on", v); help(); again(); }
  function camera() {
    if (!over) return { eye: [me.x, height + EYE, me.z], yaw: me.yaw, pitch: me.pitch, fov: 1.08, near: 0.04, far: 400, inside: true, cut: 1e6 };
    const c = { yaw: orbit.yaw, pitch: -orbit.pitch, fov: 0.7, near: orbit.far * 0.05, far: orbit.far * 4, inside: false, cut: me.y + CUT }, { back } = axesOf(c), far = orbit.far * Math.max(1, 0.9 * canvas.clientHeight / canvas.clientWidth);
    return { ...c, eye: orbit.at.map((v, k) => v + back[k] * far) };
  }
  /** 画面の点の先の半直線。見取り図では、切った高さから始める。 */
  function ray(x, y) {
    const c = camera(), { right, up, back } = axesOf(c), t = Math.tan(c.fov / 2), a = (2 * x / canvas.clientWidth - 1) * t * canvas.clientWidth / canvas.clientHeight, b = (1 - 2 * y / canvas.clientHeight) * t;
    const v = right.map((r, k) => r * a + up[k] * b - back[k]), l = Math.hypot(...v), d = v.map((n) => n / l), s = over && d[1] < 0 ? Math.max(0, (c.cut - 0.001 - c.eye[1]) / d[1]) : 0;
    return { o: c.eye.map((e, k) => e + d[k] * s), d };
  }
  /** 底の中心が画面のどこか（つかんだ点とのずれに使う）。 */
  function project(p) {
    const c = camera(), { right, up, back } = axesOf(c), v = p.map((n, k) => n - c.eye[k]), z = -v.reduce((s, n, k) => s + n * back[k], 0), t = Math.tan(c.fov / 2) * z; if (z <= 0.05) return null;
    const w = canvas.clientWidth, h = canvas.clientHeight; return [w / 2 + v.reduce((s, n, k) => s + n * right[k], 0) / t * h / 2, h / 2 - v.reduce((s, n, k) => s + n * up[k], 0) / t * h / 2];
  }

  // ------------------------------------------------------------ 入力
  const keys = new Set(); let held = null;
  function pickAt(x, y) { const { o, d } = ray(x, y), wall = statics.ray(o, d, 80), door = Math.min(...shut().map((q) => q.solid.ray(o, d, 80)?.t ?? 80), 80); return layout.hit(o, d, Math.min(wall?.t ?? 80, door))?.s || null; }
  canvas.onpointerdown = (e) => {
    canvas.setPointerCapture(e.pointerId); canvas.focus(); if (held) return;
    const s = e.button === 0 ? pickAt(e.clientX, e.clientY) : null;
    held = { x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, s, far: false, pan: e.button !== 0 };
    // 選んである家具は、そのままつかんで動かせる。選んでいない家具は、クリックで選ぶ（見回すドラッグと紛れないように）
    if (s && s === layout.picked) { layout.grab(s); const p = project([s.x, s.y, s.z]); held.off = p ? [e.clientX - p[0], e.clientY - p[1]] : [0, 0]; }
  };
  canvas.onpointermove = (e) => {
    if (!held) { canvas.style.cursor = pickAt(e.clientX, e.clientY) ? "pointer" : ""; return; }
    const dx = e.clientX - held.x, dy = e.clientY - held.y; held.x = e.clientX; held.y = e.clientY;
    if (Math.hypot(e.clientX - held.x0, e.clientY - held.y0) > 4) held.far = true;
    if (!held.far) return;
    if (layout.drag) { const { o, d } = ray(e.clientX - held.off[0], e.clientY - held.off[1]); layout.dragTo(o, d); return; }
    if (!over) { me.yaw += dx * -0.0042; me.pitch = Math.max(-1.35, Math.min(1.35, me.pitch - dy * 0.0042)); }
    else if (held.pan) { const k = orbit.far * 0.0011, c = Math.cos(orbit.yaw), s = Math.sin(orbit.yaw); orbit.at[0] -= (c * dx + s * dy) * k; orbit.at[2] -= (-s * dx + c * dy) * k; }
    else { orbit.yaw -= dx * 0.006; orbit.pitch = Math.max(0.35, Math.min(1.57, orbit.pitch + dy * 0.005)); }
    again();
  };
  canvas.onpointerup = canvas.onpointercancel = () => {
    if (!held) return; const h = held; held = null;
    if (layout.drag) { layout.drop(); panel(); return; }
    if (!h.far && !h.pan) { layout.picked = h.s; panel(); again(); }
  };
  canvas.oncontextmenu = (e) => e.preventDefault();
  canvas.onwheel = (e) => { e.preventDefault(); if (over) { orbit.far = Math.max(3, Math.min(200, orbit.far * Math.exp(e.deltaY * 0.001))); again(); } };
  const act = {
    left: () => turn(-15), right: () => turn(15), turn: () => turn(90), remove: () => layout.remove(),
    copy: () => { if (!layout.copy()) say("隣に、複製を置く場所がありません"); },
  };
  const turn = (a) => { if (layout.turn(a) === false) say("壁や造り付けの家具に当たるので、回せません"); };
  document.querySelectorAll("[data-do]").forEach((b) => (b.onclick = () => { act[b.dataset.do](); canvas.focus(); }));
  $("#undo").onclick = () => layout.undo(); $("#initial").onclick = () => layout.reset(); $("#over").onclick = () => setOver(!over);
  $("#save").onclick = async () => {
    $("#save").disabled = true;
    try {
      const r = await (await fetch("save", { method: "POST", body: JSON.stringify({ name: `${room.title} 案${layout.plan + 1}`, layout: layout.file() }) })).json();
      if (r.error) say(r.error); else if (r.path) say(`保存しました: ${r.path}`);
    } catch { say("配置を保存できません"); }
    $("#save").disabled = false; canvas.focus();
  };
  $("#start").onclick = () => { if (!toStart()) say("立てる床が見つかりません"); };
  document.querySelectorAll("#plans button").forEach((b, i) => (b.onclick = () => layout.choose(i)));
  document.querySelectorAll("button").forEach((b) => (b.onkeydown = (e) => { if (e.code !== "Enter" && e.code !== "Tab") e.preventDefault(); }));
  addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey) { if (e.code === "KeyZ") { e.preventDefault(); layout.undo(); } if (e.code === "KeyS") { e.preventDefault(); if (!e.repeat) $("#save").click(); } return; }
    if (e.altKey) return;
    keys.add(e.code);
    const once = { Tab: () => setOver(!over), Home: () => $("#start").onclick(), Escape: () => { if (layout.drag) { layout.cancel(); held = null; } layout.picked = null; panel(); again(); } };
    if (layout.picked) Object.assign(once, { KeyR: () => turn(e.shiftKey ? -15 : 15), KeyT: act.turn, KeyC: act.copy, Delete: act.remove, Backspace: act.remove });
    if (once[e.code] && !e.repeat) once[e.code]();
    if (once[e.code] || e.code.startsWith("Arrow") || e.code === "Space") e.preventDefault();
  });
  addEventListener("keyup", (e) => keys.delete(e.code)); addEventListener("blur", () => keys.clear()); addEventListener("resize", () => again());

  // ------------------------------------------------------------ 案内と家具のパネル
  let note = 0;
  function help() {
    if (note) return;
    $("#help").textContent = layout.picked ? "ドラッグ: 動かす　R / Shift+R: 15° 回す　T: 90°　C: 複製　Delete: 片付ける　Esc: やめる"
      : (over ? "ドラッグ: 回す　右ドラッグ: ずらす　ホイール: 拡大" : "W A S D・矢印: 歩く（Shift: 速く）　ドラッグ: 見回す") + (layout.kinds.length ? "　家具をクリック: 動かす" : "") + "　右上の図をクリック: そこへ行く";
  }
  function say(text) { clearTimeout(note); $("#help").textContent = text; note = setTimeout(() => { note = 0; help(); }, 3500); }
  function panel() {
    const s = layout.picked; $("#picked").hidden = !s; if (s) $("#picked b").textContent = layout.name(s);
    $("#undo").disabled = !layout.canUndo; document.querySelectorAll("#plans button").forEach((b, i) => b.classList.toggle("on", i === layout.plan)); help(); again();
  }
  for (const b of ["#plans", "#undo", "#initial", "#save"]) $(b).hidden = !layout.kinds.length;

  // ------------------------------------------------------------ 間取りの図
  const map = $("#map canvas"), ink = map.getContext("2d"), wide = box[1][0] - box[0][0] + 0.4, deep = box[1][2] - box[0][2] + 0.4, ratio = Math.min(devicePixelRatio || 1, 2);
  const zoom = Math.min(210 / wide, 270 / deep), paper = document.createElement("canvas"); let drawnAt = null;
  map.style.width = `${wide * zoom}px`; map.style.height = `${deep * zoom}px`; map.width = paper.width = Math.round(wide * zoom * ratio); map.height = paper.height = Math.round(deep * zoom * ratio);
  const onMap = ([x, z]) => [(x - box[0][0] + 0.2) * zoom * ratio, (z - box[0][2] + 0.2) * zoom * ratio];
  const trace = (c, pts) => { c.beginPath(); pts.forEach((p, i) => (i ? c.lineTo(...onMap(p)) : c.moveTo(...onMap(p)))); };
  function drawMap() {
    if (drawnAt === null || Math.abs(drawnAt - me.y) > 0.5) {         // 階が変わったら描き直す
      drawnAt = me.y; const c = paper.getContext("2d"); c.clearRect(0, 0, paper.width, paper.height);
      for (const [h, color, w] of [[0.5, "#8791a3", 0.6], [1.9, "#fff", 1]]) {
        c.strokeStyle = color; c.lineWidth = w * ratio;
        for (const s of [statics, ...doors.map((d) => d.solid)]) for (let t = 0; t < s.idx.length / 3; t++) { const poly = s.slice(t, me.y + h, me.y + h + 1e-4); if (poly) { trace(c, poly); c.stroke(); } }
      }
    }
    ink.clearRect(0, 0, map.width, map.height); ink.drawImage(paper, 0, 0);
    for (const s of layout.list) { if (Math.abs(s.y - me.y) > 2) continue; trace(ink, layout._base(s)); ink.closePath(); ink.fillStyle = s === layout.picked ? "#5b9bff" : "#c9a06a99"; ink.fill(); }
    ink.save(); ink.translate(...onMap([me.x, me.z])); ink.rotate(-me.yaw); ink.fillStyle = "#ffb020"; ink.strokeStyle = "#000"; ink.beginPath(); ink.moveTo(0, -8 * ratio); ink.lineTo(5.5 * ratio, 6 * ratio); ink.lineTo(-5.5 * ratio, 6 * ratio); ink.closePath(); ink.fill(); ink.stroke(); ink.restore();
  }
  $("#map").onclick = (e) => {
    const r = map.getBoundingClientRect(), x = (e.clientX - r.left) / zoom + box[0][0] - 0.2, z = (e.clientY - r.top) / zoom + box[0][2] - 0.2, y = stand(x, z, me.y + STEP_UP + 0.1);
    const p = y === null ? null : push(x, z, y); if (!p?.free || Math.hypot(p.x - x, p.z - z) > 0.5) { say("そこには立てません"); return; }
    Object.assign(me, { x: p.x, y: layout.floor(p.x, p.z, y + STEP_UP), z: p.z }); height = me.y; setOver(false);
  };

  // ------------------------------------------------------------ くり返し
  let last = performance.now(), slow = 0, bright = null;
  function step(dt) {
    const k = (...c) => (c.some((x) => keys.has(x)) ? 1 : 0); let f = k("KeyW", "ArrowUp") - k("KeyS", "ArrowDown"), s = k("KeyD") - k("KeyA"); const spin = k("ArrowLeft", "KeyQ") - k("ArrowRight", "KeyE");
    if (over) f = s = 0; else if (spin) { me.yaw += spin * dt * 1.9; again(); }
    const l = Math.hypot(f, s), sy = Math.sin(me.yaw), cy = Math.cos(me.yaw), mx = l ? (-sy * f + cy * s) / l : 0, mz = l ? (-cy * f - sy * s) / l : 0;
    updateDoors(dt, mx, mz);
    if (l) { const v = (keys.has("ShiftLeft") || keys.has("ShiftRight") ? 2.8 : 1.5) * dt; go(me.x, me.z, mx * v, mz * v); again(); }
    if (Math.abs(height - me.y) > 1e-3) { height += (me.y - height) * Math.min(1, dt * 10); again(); }
    // 目の慣れ: 暗い所では明るく、明るい所では暗く見せる
    const want = 1.0 / Math.max(0.25, screen.brightness([me.x, height + EYE, me.z])) ** 0.62;
    if ((bright === null || Math.abs(want - screen.exposure) > 0.004 * want)) { screen.exposure = bright === null ? want : screen.exposure + (want - screen.exposure) * Math.min(1, dt * 3); bright = want; again(); }
  }
  function frame(now) {
    const real = now - last, dt = Math.max(0, Math.min(0.05, real / 1000)); last = now;   // 最初のコマの時刻は、起動時の時計より少し前のことがある
    step(dt);
    if (dirty) {
      const things = [{ shape: room.statics }, ...doors.map((d) => ({ shape: d.shape, place: d.place, hinge: d.hinged })), ...layout.list.map((s) => ({ shape: layout.kinds[s.kind].shape, place: [s.x, s.y, s.z, s.a], picked: s === layout.picked }))];
      screen.draw(camera(), things); drawMap(); dirty = false;
      // 続けて遅ければ、描く画素を減らす
      slow = real > 34 && real < 400 ? slow + 1 : Math.max(0, slow - 2); if (slow > 20 && screen.scale > 0.5) { screen.scale *= 0.85; slow = 0; }
    }
    requestAnimationFrame(frame);
  }
  canvas.tabIndex = 0; canvas.focus(); canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); stop("描画が止まりました。開き直してください"); });
  if (start) toStart(); else { me.y = height = box[0][1]; setOver(true); say("立てる床が見つからないので、見取り図だけを出しています"); }
  panel(); $("#cover").hidden = true; window.walk = { me, doors, layout, orbit, screen, room, start, step, setOver, project, again, camera }; requestAnimationFrame(frame);
}

main().catch((e) => { console.error(e); stop(e.message || String(e)); });
