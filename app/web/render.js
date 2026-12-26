// 簡易レンダリング（D165）。viewer.js が、表示スタイル「簡易レンダリング」のときに使う。
//
// 光の向きを少しずつ変えながら影付きの絵を何枚も描き、平均する（空全体からの柔らかい光と、少し広がりのある主光源）。1 枚ごとに画素の中の位置も
// ずらすので、輪郭もなめらかになる。視点が動いている間は主光源だけの 1 枚を見せ、止まったら 1 コマに 1 枚ずつ重ねて仕上げる。
// 輪郭線（D167）: 位置・向き・部品の番号も絵にして、隣の画素と食い違う所に線を引く。1 枚ごとに引いて平均するので、線もなめらかになる。
// 前もっての計算が無いので、編集の途中でも、小さな部品でも建物でも、同じように使える。物どうしの光の跳ね返りは計算しない。

/** 重ねる枚数（影なしなら、輪郭をなめらかにする分だけ）と、影の絵の細かさ。 */
const SAMPLES = 128, PLAIN = 16;
const SHADOW = 2048;
/** 動いている間の絵を、重ね始めの何枚ぶんとみなすか（重ねるにつれて消す）。 */
const FIRST = 8;
const KEY = unit([-0.35, 0.85, 0.6]);

function unit(a) { const l = Math.hypot(...a); return a.map((v) => v / l); }
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
/** まんべんなく散らばる数の列（底 b）。 */
const spread = (i, b) => { let f = 1, r = 0; for (; i > 0; i = Math.floor(i / b)) { f /= b; r += f * (i % b); } return r; };
/** 少ない枚数でも偏らない数の列（step = 無理数）。 */
const even = (i, step) => (i * step) % 1;

const CLIP = `
#ifdef CLIPPED
uniform vec4 uClip;
#define CLIP(p) if (dot(uClip.xyz, p) > uClip.w) discard;
#else
#define CLIP(p)
#endif`;

const VS = `#version 300 es
in vec3 aPos; in vec3 aNor; in float aFace; in vec4 aCol; in vec4 aRow0; in vec4 aRow1; in vec4 aRow2; in float aFirst;
uniform mat4 uMVP; centroid out vec3 vN; out vec3 vW; out vec3 vCol; flat out float vFace; flat out float vPart; flat out float vFin;
void main() {
  vec4 p = vec4(aPos, 1.); vW = vec3(dot(aRow0, p), dot(aRow1, p), dot(aRow2, p));
  vN = vec3(dot(aRow0.xyz, aNor), dot(aRow1.xyz, aNor), dot(aRow2.xyz, aNor)); vCol = aCol.rgb; vFin = floor(aCol.a * 255. + .5); vFace = aFirst + aFace; vPart = aFirst; gl_Position = uMVP * vec4(vW, 1.);
}`;
const DEPTH_FS = `#version 300 es
precision highp float; in vec3 vW;
${CLIP}
void main() { CLIP(vW) }`;

const LIGHT = `
precision highp float; precision highp sampler2DShadow;
uniform sampler2DShadow uKeyMap, uSkyMap; uniform mat4 uKeyView, uSkyView; uniform vec3 uKey, uSky; uniform float uTexel, uQuick;
float seen(sampler2DShadow map, mat4 view, vec3 p, vec3 n, vec3 l) {
  vec3 q = (view * vec4(p + n * uTexel * (1. + 2. * (1. - abs(dot(n, l)))), 1.)).xyz * .5 + .5;
  return any(lessThan(q.xy, vec2(0.))) || any(greaterThan(q.xy, vec2(1.))) ? 1. : texture(map, vec3(q.xy, min(q.z, .9999) - .0004));
}`;
const surface = (ink) => `#version 300 es
${ink ? "#define INK" : ""}
${LIGHT}
centroid in vec3 vN; in vec3 vW; in vec3 vCol; flat in float vFace; flat in float vPart; flat in float vFin; layout(location = 0) out vec4 o;
#ifdef INK
layout(location = 1) out vec4 oPlace; layout(location = 2) out vec4 oNormal;
#endif
uniform vec3 uEye, uAhead; uniform float uSel, uSel2, uOrtho;
${CLIP}
/** まわりの明るさ（写り込みに使う）: 上ほど明るく、天井に広い照明がある。 */
vec3 around(vec3 d) { float u = d.y; return vec3(mix(.42, .95, smoothstep(-.25, .35, u)) + 1.1 * smoothstep(.62, .82, u)); }
void main() {
  CLIP(vW)
  vec3 v = uOrtho > .5 ? -uAhead : normalize(uEye - vW), n = normalize(vN); if (dot(n, v) < 0.) n = gl_FrontFacing ? normalize(n - v * dot(n, v) * 1.01) : -n;
  vec3 c = pow(vCol, vec3(2.2)); if (vFace == uSel || vFace == uSel2) c = mix(c, vec3(.07, .27, .95), .7);
  float key = max(dot(n, uKey), 0.), sky; if (key > 0.) key *= seen(uKeyMap, uKeyView, vW, n, uKey);
  float up = n.y * .5 + .5, open;
  if (uQuick > .5) { sky = .72 * up; open = .8; }                                 // 動いている間: 空の光は、影を調べずに見積もる
  else { float d = dot(n, uSky); open = d > 0. ? seen(uSkyMap, uSkyView, vW, n, uSky) : 0.; sky = 2. * max(d, 0.) * open; open = d > 0. ? open : .5; }
  vec3 lit = c * (1.05 * key + .62 * sky + .1 + .12 * (1. - up));
  // 仕上げ: 1 = つや消し、2 = つやあり、3 = 金属（自分の色で写り込む）、4 = ガラス
  bool metal = vFin == 3.; float edge = pow(1. - max(dot(n, v), 0.), 5.), f = vFin == 1. ? .01 : vFin >= 2. ? .06 + .75 * edge : .04 + .5 * edge;
  vec3 h = normalize(uKey + v), glow = around(reflect(-v, n)) * open; float shine = pow(max(dot(n, h), 0.), 70.) * step(.001, key);
  if (metal) lit = .3 * lit + mix(c, vec3(1.), edge) * (.85 * glow + 1.2 * shine);
  else lit += f * glow + (vFin == 1. ? 0. : vFin >= 2. ? .4 : .16) * shine;
  o = vec4(lit, vFin == 4. ? clamp(.12 + .8 * edge + shine, 0., 1.) : 1.);
#ifdef INK
  oPlace = vec4(vW, vPart); oNormal = vec4(n, 0.);
#endif
}`;

// 床: 影だけを受ける（影の無い所は背景と同じ色）
const FLOOR_VS = `#version 300 es
uniform mat4 uMVP; uniform vec4 uFloor; out vec3 vW;
void main() { vec2 q = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.; vW = vec3(uFloor.x + q.x * uFloor.w, uFloor.y, uFloor.z + q.y * uFloor.w); gl_Position = uMVP * vec4(vW, 1.); }`;
const FLOOR_FS = `#version 300 es
${LIGHT}
in vec3 vW; out vec4 o; uniform vec4 uFloor; uniform vec3 uBack;
void main() {
  vec3 n = vec3(0., 1., 0.); float key = seen(uKeyMap, uKeyView, vW, n, uKey), sky = uQuick > .5 ? 1. : seen(uSkyMap, uSkyView, vW, n, uSky);
  o = vec4(uBack * mix(1., .12 + .5 * key + .38 * sky, 1. - smoothstep(.6, 1., distance(vW, uFloor.xyz) / uFloor.w)), 1.);
}`;

// 断面の切り口: viewer.js の決めた色（画面の色）を、足し合わせられる明るさに直す
const cap = (ink) => `#version 300 es
precision highp float; in vec3 vCol; in vec3 vW; uniform vec3 uCut; layout(location = 0) out vec4 o;
${ink ? "layout(location = 1) out vec4 oPlace; layout(location = 2) out vec4 oNormal;" : ""}
void main() { o = vec4(pow(vCol, vec3(2.2)), 1.); ${ink ? "oPlace = vec4(vW, -2.); oNormal = vec4(uCut, 0.);" : ""} }`;

const SCREEN = `#version 300 es
void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0., 1.); }`;
const ADD = `#version 300 es
precision highp float; uniform sampler2D uFrom; out vec4 o; void main() { o = texelFetch(uFrom, ivec2(gl_FragCoord.xy), 0); }`;
// 輪郭線: 線の太さの半分だけ離れた画素を、内と外の 2 つの輪の上で調べる。外形・手前と奥の境目・35° より鋭い折れ目・部品の境目なら線にする。
// 奥行きは、互いの面の延長からどれだけ外れるかで比べる（斜めに見た平らな面や、丸い面を線にしない）
const INK = `#version 300 es
precision highp float; uniform sampler2D uFrom, uPlace, uNormal; uniform vec3 uEye, uAhead, uInk; uniform float uHalf, uTurn, uPixel, uDist; out vec4 o;
bool differs(ivec2 p, vec4 a, vec3 n) {
  vec4 b = texelFetch(uPlace, clamp(p, ivec2(0), textureSize(uPlace, 0) - 1), 0); if (a.w != b.w) return true; if (a.w == -1.) return false;
  vec3 m = texelFetch(uNormal, clamp(p, ivec2(0), textureSize(uNormal, 0) - 1), 0).xyz, d = b.xyz - a.xyz; if (dot(n, m) < .82) return true;
  float px = uPixel * (uDist > 0. ? max(min(dot(a.xyz - uEye, uAhead), dot(b.xyz - uEye, uAhead)), 0.) / uDist : 1.);
  return min(abs(dot(d, n)), abs(dot(d, m))) > 3. * (uHalf + .5) * px;
}
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy); vec4 a = texelFetch(uPlace, p, 0); vec3 n = texelFetch(uNormal, p, 0).xyz; bool line = false;
  for (int i = 0; i < 12 && !line; i++) {
    float t = uTurn + 6.2831853 * float(i) / 8. + (i < 8 ? 0. : .4), l = i < 8 ? uHalf : .5 * uHalf; if (i >= 8) t *= 2.;
    line = differs(ivec2(floor(gl_FragCoord.xy + l * vec2(cos(t), sin(t)))), a, n);
  }
  o = line ? vec4(uInk, 1.) : texelFetch(uFrom, p, 0);
}`;
const SHOW = `#version 300 es
precision highp float; uniform sampler2D uSum, uQuickly; uniform vec2 uWeight; out vec4 o;
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy); vec3 c = (texelFetch(uSum, p, 0).rgb + uWeight.x * texelFetch(uQuickly, p, 0).rgb) / uWeight.y;
  c = mix(c, 1. - .3 * exp((.7 - c) / .3), step(.7, c));                          // 明るい所だけを、白く飛ばないようになだらかに抑える
  o = vec4(pow(c, vec3(1. / 2.2)), 1.);
}`;
const BACK = [0.8, 0.815, 0.84];

export class Render {
  constructor(viewer, shadows = true, lines = 0) {
    this.lines = lines;         // 輪郭線の太さ（画面の画素。0 = 引かない）
    this.shadows = shadows;     // 影を付けるか。付けなければ、空の光は面の向きだけで決め、床も描かない
    this.v = viewer; this.gl = viewer.gl; this.count = 0; this.key = null;
    this.ok = !!this.gl.getExtension("EXT_color_buffer_float");                    // 無い GPU では使えない（普通のシェイディングで描く）
  }

  get samples() { return this.shadows ? SAMPLES : this.lines ? 2 * PLAIN : PLAIN; }

  _setup() {
    if (this.main) return;
    const v = this.v, gl = this.gl, one = (vs, fs) => v.gpu.program(vs, fs);
    this.main = [false, true].map((ink) => v._programs(VS, surface(ink))); this.depth = v._programs(VS, DEPTH_FS); this.cap = [false, true].map((ink) => v._programs(v.lineVS, cap(ink)));
    this.floor = one(FLOOR_VS, FLOOR_FS); this.add = one(SCREEN, ADD); this.show = one(SCREEN, SHOW); this.ink = one(SCREEN, INK);
    this.empty = gl.createVertexArray();
    this.maps = [0, 1].map(() => {
      const t = this._texture(gl.DEPTH_COMPONENT24, SHADOW, SHADOW, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
      return { t, f: this._target(null, [gl.DEPTH_ATTACHMENT, t]) };
    });
  }

  _texture(format, w, h, filter = this.gl.NEAREST) {
    const gl = this.gl, t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texStorage2D(gl.TEXTURE_2D, 1, format, w, h);
    for (const [k, x] of [[gl.TEXTURE_MIN_FILTER, filter], [gl.TEXTURE_MAG_FILTER, filter], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, x);
    return t;
  }

  _target(color, depth) {
    const gl = this.gl, f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f);
    const colors = [color].flat().filter(Boolean), slots = colors.map((t, i) => { gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, t, 0); return gl.COLOR_ATTACHMENT0 + i; });
    gl.drawBuffers(slots.length ? slots : [gl.NONE]);
    if (depth) gl.framebufferTexture2D(gl.FRAMEBUFFER, depth[0], gl.TEXTURE_2D, depth[1], 0);
    return f;
  }

  _size(w, h) {
    const ink = this.lines > 0;
    if (this.w === w && this.h === h && this.inked === ink) return;
    this._drop(); this.w = w; this.h = h; this.inked = ink; this.key = null;
    const gl = this.gl, z = this._texture(gl.DEPTH24_STENCIL8, w, h);
    const [one, quick, sum] = [0, 1, 2].map(() => this._texture(gl.RGBA16F, w, h));
    const place = ink && this._texture(gl.RGBA32F, w, h), normal = ink && this._texture(gl.RGBA16F, w, h);
    this.pics = { z, one, quick, sum, ...(ink ? { place, normal } : {}) }; const deep = [gl.DEPTH_STENCIL_ATTACHMENT, z];
    this.to = { one: this._target(ink ? [one, place, normal] : one, deep), quick: this._target(quick, deep), sum: this._target(sum, null) };
  }

  _drop() {
    const gl = this.gl;
    for (const t of Object.values(this.pics || {})) gl.deleteTexture(t);
    for (const f of Object.values(this.to || {})) gl.deleteFramebuffer(f);
    this.pics = this.to = null; this.w = this.h = 0;
  }

  /** ほかの表示スタイルに替えたときと、閉じるとき: 使っていた GPU のメモリを返す。 */
  free() {
    const gl = this.gl; this._drop(); this.key = null;
    if (!this.main) return;
    for (const m of this.maps) { gl.deleteTexture(m.t); gl.deleteFramebuffer(m.f); }
    gl.deleteVertexArray(this.empty); this.main = null;
  }

  /** 向き d から照らす光の、モデル全体が入る平行投影（列優先）。 */
  _lamp(d) {
    const { center: c, radius } = this.v, R = radius * 1.02, x = unit(cross(Math.abs(d[1]) > 0.99 ? [1, 0, 0] : [0, 1, 0], d)), y = cross(d, x);
    return new Float32Array([x[0] / R, y[0] / R, -d[0] / R, 0, x[1] / R, y[1] / R, -d[1] / R, 0, x[2] / R, y[2] / R, -d[2] / R, 0, -dot(x, c) / R, -dot(y, c) / R, dot(d, c) / R, 1]);
  }

  _shadow(map, view) {
    const gl = this.gl; gl.bindFramebuffer(gl.FRAMEBUFFER, map.f); gl.viewport(0, 0, SHADOW, SHADOW); gl.clear(gl.DEPTH_BUFFER_BIT);
    if (!this.shadows) return;                                                    // 空の絵 = どこにも影が無い
    this.v._use(this.depth, view); gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(1.5, 2); this.v.scene.drawFaces("solid"); gl.disable(gl.POLYGON_OFFSET_FILL);
  }

  /** 1 枚描く。i = 何枚目か（0 = 動いている間の絵）。 */
  _one(cam, to, i) {
    const gl = this.gl, v = this.v, first = i === 0, quick = first || !this.shadows, r = [2, 3, 5, 7, 11, 13].map((b) => spread(i, b));
    // 主光源は約 4° の広がり、空は半球の全体から
    const side = unit(cross([0, 1, 0], KEY)), lift = cross(KEY, side), wide = quick ? 0 : 0.07 * Math.sqrt(r[0]), turn = 2 * Math.PI * r[1];
    const key = unit(KEY.map((k, a) => k + wide * (Math.cos(turn) * side[a] + Math.sin(turn) * lift[a])));
    const y = Math.max(0.03, r[2]), flat = Math.sqrt(1 - y * y), a = 2 * Math.PI * r[3], sky = [flat * Math.cos(a), y, flat * Math.sin(a)];
    const views = [this._lamp(key), this._lamp(sky)];
    this._shadow(this.maps[0], views[0]); if (!quick) this._shadow(this.maps[1], views[1]);
    const mvp = cam.mvp.slice(), dx = first ? 0 : (2 * r[4] - 1) / this.w, dy = first ? 0 : (2 * r[5] - 1) / this.h;
    for (let c = 0; c < 4; c++) { mvp[4 * c] += dx * mvp[4 * c + 3]; mvp[4 * c + 1] += dy * mvp[4 * c + 3]; }
    gl.bindFramebuffer(gl.FRAMEBUFFER, to); gl.viewport(0, 0, this.w, this.h); gl.clearColor(...BACK, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (this.inked) gl.clearBufferfv(gl.COLOR, 1, [0, 0, 0, -1]);                   // -1 = 何も無い所（床も）
    const light = (p) => {
      this.maps.forEach((m, k) => { gl.activeTexture(gl.TEXTURE0 + k); gl.bindTexture(gl.TEXTURE_2D, m.t); }); gl.activeTexture(gl.TEXTURE0);
      const u = (n) => v._u(p, n); gl.uniform1i(u("uKeyMap"), 0); gl.uniform1i(u("uSkyMap"), 1);
      gl.uniformMatrix4fv(u("uKeyView"), false, views[0]); gl.uniformMatrix4fv(u("uSkyView"), false, views[1]);
      gl.uniform3fv(u("uKey"), key); gl.uniform3fv(u("uSky"), sky); gl.uniform1f(u("uTexel"), 2 * v.radius / SHADOW); gl.uniform1f(u("uQuick"), quick ? 1 : 0);
      return u;
    };
    const u = light(v._use(this.main[+this.inked], mvp));
    gl.uniform3fv(u("uEye"), cam.eye); gl.uniform3fv(u("uAhead"), cam.fwd); gl.uniform1f(u("uOrtho"), cam.dist ? 0 : 1); gl.uniform1f(u("uSel"), v.sel); gl.uniform1f(u("uSel2"), v.sel2 ?? -1);
    v.scene.drawFaces("solid");
    if (v.section) {
      const cap = this.cap[+this.inked];
      if (this.inked) { gl.useProgram(cap[0]); gl.uniform3fv(v._u(cap[0], "uCut"), v.section.normal); }
      v._drawCaps({ ...cam, mvp }, cap);
    }
    if (this.shadows && cam.fwd[1] < -0.02) {                                                      // 床は、上から見ているときだけ（下からは、モデルを隠してしまう）
      if (this.inked) gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.NONE, gl.NONE]);
      gl.useProgram(this.floor); const f = light(this.floor), [lo] = v.bbox, wide = 6 * v.radius;
      gl.uniformMatrix4fv(f("uMVP"), false, mvp); gl.uniform4f(f("uFloor"), v.center[0], lo[1] - 1e-3 * v.radius, v.center[2], wide); gl.uniform3fv(f("uBack"), BACK);
      gl.bindVertexArray(this.empty); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      if (this.inked) gl.drawBuffers([0, 1, 2].map((k) => gl.COLOR_ATTACHMENT0 + k));
    }
    if (this.inked) gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.NONE, gl.NONE]);                       // ガラスは、輪郭線の元になる位置と向きを残さない
    v._use(this.main[+this.inked], mvp); v.scene.drawGlass();
    if (this.inked) gl.drawBuffers([0, 1, 2].map((k) => gl.COLOR_ATTACHMENT0 + k));
  }

  /** i 枚目を描いて to に出す（add: 前の分に足す）。 */
  _layer(cam, to, i, add) {
    const gl = this.gl, blend = () => { gl.bindFramebuffer(gl.FRAMEBUFFER, to); if (add) { gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE); } };
    if (!this.inked && !add) { this._one(cam, to, i); return; }
    this._one(cam, this.to.one, i); blend();
    if (this.inked) {
      const p = this.ink, u = (n) => this.v._u(p, n); gl.useProgram(p);
      gl.uniform3fv(u("uEye"), cam.eye); gl.uniform3fv(u("uAhead"), cam.fwd); gl.uniform3fv(u("uInk"), [0.006, 0.007, 0.01]);
      gl.uniform1f(u("uHalf"), 0.5 * this.lines / 0.974 * this.w / cam.cw + (i ? even(i, 0.6180340) - 0.5 : 0.01));      // 調べる距離は画素の単位に丸まるので、1 枚ごとに散らし、平均で太さに合わせる（0.974 = 8 方向では、線にちょうど直角には調べられない分）
      gl.uniform1f(u("uTurn"), 0.785398 * even(i, 0.7548777)); gl.uniform1f(u("uPixel"), 2 * cam.hh / this.h); gl.uniform1f(u("uDist"), cam.dist);
      this._screen(p, { uFrom: this.pics.one, uPlace: this.pics.place, uNormal: this.pics.normal });
    } else this._screen(this.add, { uFrom: this.pics.one });
    gl.disable(gl.BLEND);
  }

  /** 画面いっぱいに、絵を読んで描く。 */
  _screen(p, pics) {
    const gl = this.gl; gl.useProgram(p); gl.disable(gl.DEPTH_TEST);
    Object.entries(pics).forEach(([n, t], i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(this.v._u(p, n), i); }); gl.activeTexture(gl.TEXTURE0);
    gl.bindVertexArray(this.empty); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.enable(gl.DEPTH_TEST);
  }

  /** 1 枚重ねる（key が前と違えば初めから）。cam.w × cam.h の大きさ。戻り値: まだ重ねられるか。 */
  step(cam, key) {
    const gl = this.gl; this._setup(); gl.disable(gl.SCISSOR_TEST); gl.enable(gl.DEPTH_TEST);
    if (this.w !== cam.w || this.h !== cam.h) this.key = null;
    this._size(cam.w, cam.h);
    if (this.key !== key) {
      this.key = key; this.count = 0; this._layer(cam, this.to.quick, 0, false);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.to.sum); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
    } else if (this.count < this.samples) {
      this._layer(cam, this.to.sum, ++this.count, true);
    }
    gl.bindVertexArray(null); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return this.count < this.samples;
  }

  /** ここまでの平均を、今の描く先に出す。 */
  present() {
    const gl = this.gl, first = this.count ? Math.max(0, FIRST * (1 - this.count / (0.375 * this.samples))) : 1;
    gl.viewport(0, 0, this.w, this.h); gl.useProgram(this.show); gl.uniform2f(this.v._u(this.show, "uWeight"), first, first + this.count);
    this._screen(this.show, { uSum: this.pics.sum, uQuickly: this.pics.quick }); gl.bindVertexArray(null);
  }
}
