// 画面を描く（WebGL2）。隅の暗がり → 本番 → ガラス の順。何も変わらなければ描かない。

import { BACK, BLUR, DEPTH, MAIN, SCREEN, SHADE, VERTEX } from "./shaders.js";
import { KIND } from "./room.js";

const STILL = [0, 0, 0, 0];

/** 半精度の数（0 以上）。 */
export const half = (h) => (h ? 2 ** ((h >> 10) - 25) * (1024 + (h & 1023)) : 0);
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const mul = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[4 * c + r] += a[4 * k + r] * b[4 * c + k]; return o; };
/** 右・上・手前の軸と位置から、列ごとの視点の行列。 */
const viewOf = (R, U, B, e) => new Float32Array([R[0], U[0], B[0], 0, R[1], U[1], B[1], 0, R[2], U[2], B[2], 0, -dot(R, e), -dot(U, e), -dot(B, e), 1]);

/** 視点 { eye, yaw, pitch, fov } の軸。yaw 0 は -Z を向き、増えると左へ。 */
export function axesOf({ yaw, pitch }) {
  const cy = Math.cos(yaw), sy = Math.sin(yaw), cp = Math.cos(pitch), sp = Math.sin(pitch);
  return { right: [cy, 0, -sy], up: [sy * sp, cp, cy * sp], back: [sy * cp, -sp, cy * cp] };
}

export class Screen {
  constructor(canvas, room) {
    const gl = canvas.getContext("webgl2", { antialias: true, powerPreference: "high-performance" });
    if (!gl) throw new Error("この PC では 3D の画面（WebGL2）を使えません");
    this.gl = gl; this.canvas = canvas; this.scale = 1; this.exposure = 1;
    this.main = this._program(VERTEX, MAIN); this.depth = this._program(VERTEX, DEPTH); this.back = this._program(SCREEN, BACK); this.shade = this._program(SCREEN, SHADE); this.blur = this._program(SCREEN, BLUR);
    this.empty = gl.createVertexArray();
    this.look = this._texture(gl.NEAREST); const table = new Float32Array(256 * 4); room.materials.forEach((m, i) => table.set([...m.color, m.kind], 4 * i));
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, 256, 1, 0, gl.RGBA, gl.FLOAT, table);
    this.shapes = new Map(); this.kindOf = (i) => room.materials[i].kind;
    this.lit = this._texture(gl.LINEAR, gl.TEXTURE_3D); this.near = this._texture(gl.NEAREST, gl.TEXTURE_3D); this._setLight(room.light);
  }

  _program(vs, fs) {
    const gl = this.gl, p = gl.createProgram();
    for (const [type, text] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); gl.attachShader(p, s); }
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const at = {}; for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const { name } = gl.getActiveUniform(p, i); at[name] = gl.getUniformLocation(p, name); }
    return { p, at };
  }
  _texture(filter, target = this.gl.TEXTURE_2D) {
    const gl = this.gl, t = gl.createTexture(); gl.bindTexture(target, t);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, filter], [gl.TEXTURE_MAG_FILTER, filter], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_R, gl.CLAMP_TO_EDGE]]) gl.texParameteri(target, k, v);
    return t;
  }
  _target(color, depth) {
    const gl = this.gl, f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f);
    if (color) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, color, 0); else gl.drawBuffers([gl.NONE]);
    if (depth) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); return f;
  }

  /** 形を GPU に置く。ガラスの三角形は後ろにまとめる。 */
  _shape(s) {
    if (this.shapes.has(s)) return this.shapes.get(s);
    const gl = this.gl, vao = gl.createVertexArray(); gl.bindVertexArray(vao);
    const buffer = (target, data) => { gl.bindBuffer(target, gl.createBuffer()); gl.bufferData(target, data, gl.STATIC_DRAW); };
    const clear = [], solid = []; for (let t = 0; t < s.idx.length; t += 3) (this.kindOf(s.mat[s.idx[t]]) === KIND.glass ? clear : solid).push(s.idx[t], s.idx[t + 1], s.idx[t + 2]);
    buffer(gl.ARRAY_BUFFER, s.pos); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    buffer(gl.ARRAY_BUFFER, s.nor); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.BYTE, true, 0, 0);
    buffer(gl.ARRAY_BUFFER, s.mat); gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 1, gl.UNSIGNED_BYTE, false, 0, 0);
    buffer(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(solid.concat(clear))); gl.bindVertexArray(null);
    const made = { vao, solid: solid.length, glass: clear.length }; this.shapes.set(s, made); return made;
  }

  /** things = [{ shape, place: [x, y, z, 角度], hinge: [x, z], picked }]。 */
  _each(prog, things, glass) {
    const gl = this.gl;
    for (const t of things) {
      const s = this._shape(t.shape), n = glass ? s.glass : s.solid; if (!n) continue;
      gl.uniform4fv(prog.at.uPlace, t.place || STILL); gl.uniform2fv(prog.at.uHinge, t.hinge || [0, 0]);
      if (prog === this.main) gl.uniform3fv(prog.at.uPicked, t.picked ? [0.05, 0.16, 0.34] : [0, 0, 0]);
      gl.bindVertexArray(s.vao); gl.drawElements(gl.TRIANGLES, n, gl.UNSIGNED_INT, glass ? 4 * s.solid : 0);
    }
  }

  _setLight(light) {
    const gl = this.gl, [x, y, z] = light.size; this.light = light; gl.bindTexture(gl.TEXTURE_3D, this.lit);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA16F, x, y, 6 * z, 0, gl.RGBA, gl.HALF_FLOAT, light.data);
    gl.bindTexture(gl.TEXTURE_3D, this.near); gl.texImage3D(gl.TEXTURE_3D, 0, gl.R32UI, x, y, z, 0, gl.RED_INTEGER, gl.UNSIGNED_INT, light.near);
  }

  /** 点のまわりの明るさ（目の慣れに使う）。 */
  brightness(p) {
    const { data, size: m, low, step } = this.light, c = p.map((v, k) => Math.floor((v - low[k]) / step)), count = m[0] * m[1] * m[2]; let sum = 0, all = 0;
    for (let i = -2; i <= 2; i++) for (let j = -1; j <= 1; j++) for (let k = -2; k <= 2; k++) {
      const [x, y, z] = [c[0] + i, c[1] + j, c[2] + k]; if (x < 0 || y < 0 || z < 0 || x >= m[0] || y >= m[1] || z >= m[2]) continue;
      for (let f = 0; f < 6; f++) { const at = 4 * (x + m[0] * (y + m[1] * z) + f * count); if (data[at + 3]) { sum += half(data[at + 1]); all++; } }
    }
    return all ? sum / all : 6;
  }

  resize() {
    const gl = this.gl, r = Math.min(devicePixelRatio || 1, 2) * this.scale, w = Math.max(2, Math.round(this.canvas.clientWidth * r)), h = Math.max(2, Math.round(this.canvas.clientHeight * r));
    if (this.w === w && this.h === h) return;
    this.canvas.width = this.w = w; this.canvas.height = this.h = h;
    for (const k of ["zTex", "aTex", "bTex"]) if (this[k]) gl.deleteTexture(this[k]);
    for (const k of ["zTo", "aTo", "bTo"]) if (this[k]) gl.deleteFramebuffer(this[k]);
    const hw = this.hw = Math.max(1, w >> 1), hh = this.hh = Math.max(1, h >> 1);
    this.zTex = this._texture(gl.NEAREST); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, hw, hh);
    this.aTex = this._texture(gl.LINEAR); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R8, hw, hh);
    this.bTex = this._texture(gl.LINEAR); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R8, hw, hh);
    this.zTo = this._target(null, this.zTex); this.aTo = this._target(this.aTex); this.bTo = this._target(this.bTex);
  }

  _bind(prog, names) {
    const gl = this.gl; gl.useProgram(prog.p);
    names.forEach(([name, tex, target], i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(target || gl.TEXTURE_2D, tex); gl.uniform1i(prog.at[name], i); });
    gl.activeTexture(gl.TEXTURE0);
  }

  /** 1 コマ描く。camera = { eye, yaw, pitch, fov, near, far, inside, cut }。 */
  draw(camera, things) {
    const gl = this.gl; this.resize();
    const { eye, fov, near, far, inside, cut } = camera, { right, up, back } = axesOf(camera), ty = Math.tan(fov / 2), tx = ty * this.w / this.h;
    const view = mul(new Float32Array([1 / tx, 0, 0, 0, 0, 1 / ty, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, 2 * far * near / (near - far), 0]), viewOf(right, up, back, eye));
    gl.enable(gl.DEPTH_TEST); gl.depthMask(true); gl.disable(gl.BLEND);
    // 隅の暗がり
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.zTo); gl.viewport(0, 0, this.hw, this.hh); gl.clear(gl.DEPTH_BUFFER_BIT);
    this._bind(this.depth, [["uLook", this.look]]); gl.uniformMatrix4fv(this.depth.at.uView, false, view); gl.uniform1f(this.depth.at.uCut, cut); this._each(this.depth, things);
    gl.disable(gl.DEPTH_TEST); gl.bindVertexArray(this.empty);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.aTo); this._bind(this.shade, [["uDepth", this.zTex]]); gl.uniform2f(this.shade.at.uTan, tx, ty); gl.uniform2f(this.shade.at.uNear, near, far); gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.bTo); this._bind(this.blur, [["uFrom", this.aTex], ["uDepth", this.zTex]]); gl.drawArrays(gl.TRIANGLES, 0, 3);
    // 本番
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, this.w, this.h); gl.clear(gl.DEPTH_BUFFER_BIT | gl.COLOR_BUFFER_BIT);
    const air = (p) => { const { zenith, horizon, ground } = this.light.sky; gl.uniform3fv(p.at.uZenith, zenith); gl.uniform3fv(p.at.uHorizon, horizon); gl.uniform3fv(p.at.uGround, ground); gl.uniform1f(p.at.uExposure, this.exposure); };
    gl.useProgram(this.back.p); air(this.back); gl.uniform2f(this.back.at.uTan, tx, ty); gl.uniformMatrix3fv(this.back.at.uTurn, false, [...right, ...up, ...back]); gl.uniform1f(this.back.at.uInside, inside ? 1 : 0); gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.enable(gl.DEPTH_TEST);
    const m = this.main; this._bind(m, [["uLook", this.look], ["uShade", this.bTex], ["uLight", this.lit, gl.TEXTURE_3D], ["uNear", this.near, gl.TEXTURE_3D]]); air(m);
    gl.uniformMatrix4fv(m.at.uView, false, view); gl.uniform3fv(m.at.uEye, eye);
    gl.uniform3fv(m.at.uLow, this.light.low); gl.uniform1f(m.at.uStep, this.light.step); gl.uniform1f(m.at.uCut, cut); gl.uniform2f(m.at.uPixel, 1 / this.w, 1 / this.h);
    this._each(m, things);
    gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); this._each(m, things, true); gl.depthMask(true); gl.disable(gl.BLEND);
  }
}
