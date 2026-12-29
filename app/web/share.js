// 画面を AI と共有する（D182）。画面を 1 枚の絵にするのと、本体（screen.rs）に頼まれたら渡すしくみ。
// 絵は、この画面の中身（DOM と canvas）を描き写して作る。OS の画面収録を使わないので許可が要らず、ほかのアプリは写らない。
// ウィンドウにつき 1 つ、いちばん外側の画面（小窓を並べる desk.js か、単独で開いた app.js）が受け持つ。

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
/** 次に描き終わるまで待つ。隠れたウィンドウでは描かれないので、少しで諦める。 */
const drawn = (win) => Promise.race([new Promise((done) => win.requestAnimationFrame(done)), pause(200)]);

/** canvas・画像・iframe を同じ場所の空の箱に替えるとき、写しておく見た目。 */
const PLACE = ["position", "left", "top", "right", "bottom", "z-index", "margin", "clip-path", "opacity", "display", "flex", "grid-area",
  "transform", "border", "border-radius", "align-self", "justify-self", "vertical-align", "float"];

const blank = (w, h) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return c; };

/** DOM を canvas に描く。中に画像を含めない（WebKit は、SVG の中の画像を読み終わる前に描く）。 */
async function paint(root, W, H, scale) {
  const NS = "http://www.w3.org/2000/svg", svg = document.createElementNS(NS, "svg"), hole = document.createElementNS(NS, "foreignObject");
  for (const [k, v] of [["width", W * scale], ["height", H * scale], ["viewBox", `0 0 ${W} ${H}`]]) svg.setAttribute(k, v);
  hole.setAttribute("width", W); hole.setAttribute("height", H);
  hole.append(root); svg.append(hole);
  // XML に書けない文字は除く
  const text = new XMLSerializer().serializeToString(svg).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "");
  const img = new Image(), out = blank(Math.round(W * scale), Math.round(H * scale));
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
  await img.decode();
  out.getContext("2d").drawImage(img, 0, 0, out.width, out.height);
  return out;
}

/** 1 つの画面（ウィンドウか iframe の中）を canvas に描き写す。
    canvas・画像・iframe は、同じ場所の箱に替えて、箱が透明・黒・白の 3 枚を描く。白と黒の差が、その箱が見えている割合になる
    （上に重なったツールバーや、切り抜き・送って隠れた所では 0）。その割合で、中身を後から重ねる。 */
async function draw(win, scale) {
  const doc = win.document, W = win.innerWidth, H = win.innerHeight;
  const from = [...doc.documentElement.querySelectorAll("*")], copy = doc.documentElement.cloneNode(true), to = [...copy.querySelectorAll("*")];
  const holes = [];                                          // { e, pic（中身）, rect, clip, z }
  from.forEach((e, i) => {
    const node = to[i], tag = e.localName;
    if (["script", "link", "style", "title", "meta"].includes(tag)) { node.remove(); return; }
    if (["canvas", "img", "iframe"].includes(tag)) {
      const seen = win.getComputedStyle(e), box = doc.createElement("div"), rect = e.getBoundingClientRect();
      if (e.id) box.id = e.id;
      box.className = `${e.className} share-hole`;
      for (const k of PLACE) box.style.setProperty(k, seen.getPropertyValue(k));
      if (seen.display === "inline") box.style.display = "inline-block";
      Object.assign(box.style, { boxSizing: "border-box", width: `${e.offsetWidth}px`, height: `${e.offsetHeight}px`, maxWidth: "none", maxHeight: "none" });
      const shown = rect.width && rect.height && seen.visibility !== "hidden" && !(tag === "canvas" && !(e.width && e.height));
      if (!shown) box.style.visibility = "hidden";
      node.replaceWith(box);
      if (!shown) return;
      let pic = null;
      if (tag !== "iframe") {                                // WebGL の canvas は、待たずに今読む
        pic = blank(Math.max(1, Math.round(rect.width * scale)), Math.max(1, Math.round(rect.height * scale)));
        try { pic.getContext("2d").drawImage(e, 0, 0, pic.width, pic.height); } catch { /* 読めない画像は空 */ }
      }
      holes.push({ e, pic, rect, clip: /^path\("(.*)"\)$/.exec(seen.clipPath)?.[1], z: Number(seen.zIndex) || 0 });
      return;
    }
    // 画面で変わった値は属性に出ないので、写す。パスワードの欄（AI の API キー）は写さない
    if (tag === "input") {
      if (e.type === "password") node.setAttribute("value", "");
      else if (["checkbox", "radio"].includes(e.type)) node.toggleAttribute("checked", e.checked);
      else node.setAttribute("value", e.value);
    } else if (tag === "textarea") node.textContent = e.value;
    else if (tag === "option") node.toggleAttribute("selected", e.selected);
    if (e.scrollTop || e.scrollLeft) {                       // 送った分だけ、中身をずらす
      for (const child of node.children) child.style.translate = `${-e.scrollLeft}px ${-e.scrollTop}px`;
    }
  });
  const css = [...doc.styleSheets].map((s) => { try { return [...s.cssRules].map((r) => r.cssText).join("\n"); } catch { return ""; } }).join("\n");
  const page = (color) => {
    const root = copy.cloneNode(true), style = doc.createElement("style");
    style.textContent = `${css}\n.share-hole { background: ${color} !important; }`;
    (root.querySelector("head") || root).prepend(style);
    return paint(root, W, H, scale);
  };
  for (const h of holes) if (!h.pic) h.pic = await draw(h.e.contentWindow, scale);
  const under = await page("transparent");
  if (!holes.length) return under;
  const black = await page("#000"), white = await page("#fff"), g = under.getContext("2d"), m = white.getContext("2d");
  for (const { pic, rect, clip } of holes.sort((a, b) => a.z - b.z)) {
    g.save();
    g.scale(scale, scale); g.translate(rect.x, rect.y);
    if (clip != null) g.clip(new Path2D(clip));              // 小窓どうしの重なりは、切り抜きと重なりの順で決まる
    g.drawImage(pic, 0, 0, rect.width, rect.height);
    g.restore();
  }
  m.globalCompositeOperation = "difference"; m.drawImage(black, 0, 0);     // 見えている割合
  m.globalCompositeOperation = "multiply"; m.drawImage(under, 0, 0);       // × 中身
  m.globalCompositeOperation = "lighter"; m.drawImage(black, 0, 0);        // + 手前にあるもの
  return white;
}

/** 本体に頼まれるのを待ち、画面の絵を渡す。戻り値の関数に、共有しているかを渡す。
    about: 絵に添える、見えているもの（CAD データと、選んでいるもの）。redraw: 3D を描き直す（WebGL の canvas は、描いた直後しか読めない。
    小窓の canvas は写しなので、いつでも読める）。 */
export function sharer(rpc, about, redraw = () => {}) {
  const page = Math.random().toString(36).slice(2);
  let used = Date.now(), on = false, running = false;
  for (const type of ["focus", "pointerdown"]) window.addEventListener(type, () => { used = Date.now(); }, true);
  async function answer(ask) {
    try {
      redraw();
      await drawn(window);
      const pic = await draw(window, Math.min(1, 1600 / Math.max(innerWidth, innerHeight)));
      await rpc("screen.give", { ask, png: pic.toDataURL("image/png").split(",")[1], about: { ...about(), width: pic.width, height: pic.height } });
    } catch (e) { await rpc("screen.give", { ask, error: `画面の絵を作れません: ${e.message}` }); }
  }
  async function run() {
    running = true;
    while (on) {
      try {
        const got = await rpc("screen.wait", { page, used });
        if (!got.sharing) on = false;
        else if (got.ask) await answer(got.ask);
      } catch { await pause(2000); }                         // 本体が止まっている
    }
    running = false;
  }
  return (sharing) => { on = sharing; if (on && !running) run(); };
}
