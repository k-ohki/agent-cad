// 画面を描くシェーダ。

const HEAD = "#version 300 es\nprecision highp float; precision highp int; precision highp sampler3D; precision highp usampler3D;\n";

/** 形を描く頂点シェーダ。uPlace = 置き方（x, y, z, 角度）、uHinge = 縦の軸の位置（ドア）。 */
export const VERTEX = `${HEAD}
layout(location=0) in vec3 aPos; layout(location=1) in vec3 aNor; layout(location=2) in float aMat;
uniform mat4 uView; uniform vec4 uPlace; uniform vec2 uHinge;
out vec3 vWorld; out vec3 vLocal; out vec3 vNor; flat out int vMat;
void main() {
  float c = cos(uPlace.w), s = sin(uPlace.w); vec3 p = aPos - vec3(uHinge.x, 0., uHinge.y);
  vWorld = vec3(c*p.x + s*p.z + uHinge.x, p.y, c*p.z - s*p.x + uHinge.y) + uPlace.xyz;
  vNor = vec3(c*aNor.x + s*aNor.z, aNor.y, c*aNor.z - s*aNor.x);
  vLocal = aPos; vMat = int(aMat + .5); gl_Position = uView * vec4(vWorld, 1.);
}`;

export const DEPTH = `${HEAD}
in vec3 vWorld; flat in int vMat; uniform float uCut; uniform sampler2D uLook;
void main() { if (vWorld.y > uCut || texelFetch(uLook, ivec2(vMat, 0), 0).a > 10.5) discard; }`;

export const SCREEN = `${HEAD}
out vec2 vAt; void main() { vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1.; vAt = p; gl_Position = vec4(p, 1., 1.); }`;

/** 隅や物の足もとの暗がり（半分の解像度の奥行きから）。 */
export const SHADE = `${HEAD}
in vec2 vAt; out vec4 o; uniform sampler2D uDepth; uniform vec2 uTan; uniform vec2 uNear;
float far(vec2 u) { float z = texture(uDepth, u).r * 2. - 1.; return 2.*uNear.x*uNear.y / (uNear.y + uNear.x - z*(uNear.y - uNear.x)); }
vec3 at(vec2 u) { float d = far(u); return vec3((u*2.-1.)*uTan*d, -d); }
void main() {
  vec2 u = vAt*.5+.5, px = 1. / vec2(textureSize(uDepth, 0)); vec3 p = at(u); if (-p.z > 40.) { o = vec4(1.); return; }
  vec3 l = p - at(u - vec2(px.x,0.)), r = at(u + vec2(px.x,0.)) - p, d = p - at(u - vec2(0.,px.y)), t = at(u + vec2(0.,px.y)) - p;
  vec3 n = normalize(cross(abs(l.z) < abs(r.z) ? l : r, abs(d.z) < abs(t.z) ? d : t));
  float turn = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056, .00583715)))) * 6.2832, sum = 0.;
  for (int i = 0; i < 14; i++) {
    float f = (float(i) + .5) / 14., a = turn + float(i) * 2.39996; vec2 q = u + vec2(cos(a), sin(a)) * f * .32 / (uTan * -p.z) * .5;
    vec3 v = at(q) - p; float len = length(v);
    sum += max(0., dot(v, n) / (len + 1e-4) - .12) * smoothstep(.55, .1, len);
  }
  o = vec4(clamp(1. - sum / 14. * 2.1, 0., 1.));
}`;
export const BLUR = `${HEAD}
in vec2 vAt; out vec4 o; uniform sampler2D uFrom, uDepth;
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy); float z = texelFetch(uDepth, c, 0).r, sum = 0., all = 0.;
  for (int x = -2; x < 2; x++) for (int y = -2; y < 2; y++) { ivec2 q = c + ivec2(x, y); float w = exp(-abs(texelFetch(uDepth, q, 0).r - z) * 4000.) + 1e-4; sum += texelFetch(uFrom, q, 0).r * w; all += w; }
  o = vec4(sum / all);
}`;

const SKY = `
uniform vec3 uZenith, uHorizon, uGround;
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f*f*(3.-2.*f); return mix(mix(hash(i), hash(i+vec2(1,0)), f.x), mix(hash(i+vec2(0,1)), hash(i+1.), f.x), f.y); }
vec3 sky(vec3 d) {
  vec3 c = mix(uHorizon, uZenith, sqrt(max(d.y, 0.)));
  if (d.y > .02) { vec2 q = d.xz / (d.y + .12) * 1.6; float m = noise(q)*.55 + noise(q*2.3+7.)*.3 + noise(q*5.1)*.15; c = mix(c, vec3(1.9), smoothstep(.52, .85, m) * smoothstep(.02, .25, d.y) * .7); }
  float a = atan(d.x, d.z) * 34., far = .018 + .045*hash(vec2(floor(a), 3.)) * step(.35, hash(vec2(floor(a), 9.))) + .012*hash(vec2(floor(a*3.1), 5.));   // 遠くの街並み
  if (d.y < far) c = mix(uHorizon, vec3(.42,.5,.62), .62);
  if (d.y < 0.) c = mix(mix(uHorizon, vec3(.42,.5,.62), .7), uGround, smoothstep(0., -.16, d.y));
  return c;
}
vec3 film(vec3 x) { x = (x*(2.51*x+.03)) / (x*(2.43*x+.59)+.14); return pow(clamp(x, 0., 1.), vec3(1./2.2)); }`;

export const BACK = `${HEAD}${SKY}
in vec2 vAt; out vec4 o; uniform vec2 uTan; uniform mat3 uTurn; uniform float uExposure, uInside;
void main() { if (uInside < .5) { o = vec4(mix(vec3(.10,.11,.13), vec3(.19,.21,.25), vAt.y*.5+.5), 1.); return; } o = vec4(film(sky(normalize(uTurn * vec3(vAt * uTan, -1.))) * min(uExposure, 1.1)), 1.); }`;

export const MAIN = `${HEAD}${SKY}
in vec3 vWorld, vLocal, vNor; flat in int vMat; out vec4 o;
uniform sampler2D uLook, uShade; uniform sampler3D uLight; uniform usampler3D uNear;
uniform vec3 uEye, uLow, uPicked; uniform float uStep, uCut, uExposure; uniform vec2 uPixel;
/** 点 p で、向き n の面が受ける、跳ね返りと空・照明の光。 */
vec4 gather(vec3 p, vec3 n) {
  vec3 size = vec3(textureSize(uLight, 0)); size.z /= 6.; vec3 q = clamp((p - uLow) / uStep, vec3(.5), size - .5), w = n*n; vec4 c = vec4(0.);
  for (int k = 0; k < 3; k++) { float f = float(2*k) + (n[k] < 0. ? 1. : 0.); c += w[k] * texture(uLight, vec3(q.xy, q.z + f*size.z) / vec3(size.xy, size.z*6.)); }
  return c;
}
/** 計算した範囲の外は、空だけに照らされた明るさにする。1 = 外。 */
float outside(vec3 p) { vec3 size = vec3(textureSize(uLight, 0)); size.z /= 6.; vec3 d = min(p - uLow, uLow + size*uStep - p); return 1. - smoothstep(.0, 1., min(d.x, min(d.y, d.z)) + .9); }
vec3 open(vec3 n) { return 3.14159 * mix(uGround, mix(uHorizon, uZenith, .6), n.y*.5 + .5); }
/** 面の上の点 p の明るさ: まわりの 8 点のうち、間に壁の無いものだけを混ぜる。 */
vec3 surface(vec3 p, vec3 n) {
  ivec3 size = textureSize(uLight, 0); size.z /= 6; p += n*.02; vec3 g = (p + n*uStep*.35 - uLow) / uStep - .5, at = floor(g), f = g - at, w = n*n, sum = vec3(0.); float all = 0.;
  for (int i = 0; i < 8; i++) {
    ivec3 o = ivec3(i & 1, i >> 1 & 1, i >> 2), q = ivec3(at) + o; if (any(lessThan(q, ivec3(0))) || any(greaterThanEqual(q, size))) continue;
    uint near = texelFetch(uNear, q, 0).r; if (near == 0u) continue;
    vec3 d = p - (uLow + (vec3(q) + .5) * uStep); float t = .02 * smoothstep(-.02, .06, -dot(d, n));   // 面の裏の点は使わない
    for (int k = 0; k < 3; k++) { float open = float(near >> uint(10*k + (d[k] < 0. ? 5 : 0)) & 31u) / 31. * 2.*uStep; if (w[k] < .5) t *= 1. - smoothstep(.045, .065, abs(d[k]) - open); }
    vec3 e = mix(1. - f, f, vec3(o)); t *= 50. * (e.x*e.y*e.z + .002); if (t < 1e-5) continue;
    for (int k = 0; k < 3; k++) if (w[k] > .001) sum += t * w[k] * texelFetch(uLight, ivec3(q.xy, q.z + (2*k + (n[k] < 0. ? 1 : 0)) * size.z), 0).rgb;
    all += t;
  }
  return all > .0005 ? sum / all : vec3(-1.);
}
vec3 ambient(vec3 p, vec3 n) {
  vec4 a = gather(p + n*.13, n); if (a.a < .12) a += gather(p + n*.3, n)*.5; if (a.a < .02) a += gather(p + n*.5, n)*.1;
  return a.a > .001 ? a.rgb / a.a : vec3(.3);
}
void main() {
  if (vWorld.y > uCut) discard;
  vec4 look = texelFetch(uLook, ivec2(vMat, 0), 0); vec3 c = look.rgb; int k = int(look.a + .5);
  if (uCut < 1e5 && !gl_FrontFacing) { o = vec4(.2,.215,.245, 1.); return; }                 // 見取り図の切り口
  vec3 n = normalize(vNor), v = normalize(uEye - vWorld); if (dot(n, v) < 0. && !gl_FrontFacing) n = -n;
  vec3 r = reflect(-v, n), a = abs(n); vec2 q = a.y > .7 ? vLocal.xz : a.x > a.z ? vLocal.zy : vLocal.xy;
  float wide = max(fwidth(q.x), fwidth(q.y)), fine = 1. - smoothstep(.002, .012, wide), mid = 1. - smoothstep(.01, .06, wide), shine = .04, rough = .6;
  if (k == 11) { float f = pow(1. - abs(dot(v, n)), 4.); o = vec4(film(sky(r) * uExposure * .5), .06 + .5*f); return; }
  if (k == 10) { o = vec4(1., .96, .86, 1.); return; }
  if (k == 1) {                                                                             // 板の床
    float row = floor(q.y/.09), x = q.x + hash(vec2(row, 3.))*.9, id = floor(x/.9); vec2 g = vec2(fract(x/.9)*.9, fract(q.y/.09)*.09);
    c *= .84 + .3*hash(vec2(id, row)); c *= 1. + fine*(noise(vec2(x*4. + id*7., q.y*150.))-.5)*.28 + mid*(noise(vec2(x*2., q.y*30.+row*5.))-.5)*.2;
    c *= 1. - fine*.4*max(1. - smoothstep(.0008, .002, min(g.y, .09-g.y)), 1. - smoothstep(.0008, .002, min(g.x, .9-g.x))); rough = .3; shine = .05;
  } else if (k == 2) { vec2 g = a.y > .7 ? q : q.yx; float w = noise(vec2(g.x*1.3, g.y*9.))*1.6; c *= 1. + mid*(noise(vec2(g.x*2.2 + w, g.y*42. + w*3.))-.5)*.5 + fine*(noise(vec2(g.x*8., g.y*210.))-.5)*.22; rough = .35; }
  else if (k == 3) c *= 1. + fine*.18*sin(q.x*1200.) * (.6 + .4*sin(q.y*280.)) + mid*(noise(q*vec2(40., 9.))-.5)*.14;   // 畳
  else if (k == 4) { vec2 t = abs(fract(q/.3)-.5)*.3; c *= .95 + .09*hash(floor(q/.3)); c *= 1. - .3*mid*smoothstep(.1475, .1487, max(t.x, t.y)); rough = .25; }
  else if (k == 5) { c *= 1. + fine*(noise(q*420.)-.5)*.4 + mid*(noise(q*22.)-.5)*.1; c *= 1. + .25*pow(1.-abs(dot(v,n)), 3.); shine = 0.; }
  else if (k == 6) { float l = noise((vLocal.xz + vLocal.y*.7)*42.) * noise((vLocal.zx - vLocal.y)*27.+4.); c *= .5 + 2.1*l; }
  else if (k == 9) { rough = .12; shine = .05; }
  else if (k == 8) { rough = .22; shine = .75; }
  else if (k == 7) { rough = .03; shine = .9; c = vec3(.02); }
  float dim = mix(1., texture(uShade, gl_FragCoord.xy * uPixel).r, uPixel.x > 0. ? 1. : 0.);
  vec3 e = surface(vWorld, n); if (e.r < 0.) e = ambient(vWorld, n); e = mix(e, open(n), outside(vWorld)) * dim; if (uCut < 1e5) e = max(e, vec3(.5 / uExposure)); vec3 lit = c / 3.14159 * e;
  if (k == 8) lit *= .35;
  float f = shine + (1.-shine) * pow(1. - max(dot(v, n), 0.), 5.) * (1.-rough) * .8;
  if (f > .004) {
    vec3 seen = min(ambient(vWorld + r*mix(.5, .05, rough), r), e * mix(4., 1.2, rough)) / 3.14159;     // まわりの明るさの写り込み（壁の向こうの明るさは拾わない）
    lit += f * seen;
  }
  o = vec4(film(lit * uExposure) + uPicked * (.35 + .65*pow(1. - abs(dot(v,n)), 2.)), 1.);
}`;
