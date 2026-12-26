"""作例（Data/ の中のフォルダ）を作るための道具。形を書く部分（Part・Asm・Drawing など）は AI アシスタントと同じもので、
plugins/ai/agent/modeling.py にある。ここには、作例だけで使うものを置く。

- make_parts・save: 部品を並行に作って保存する
- shoot: ヘッドレスのブラウザで画面を撮る（playwright）
- render: Blender で写真のように描く（render_blender.py）
"""

import math
import os
import subprocess
import sys
import time

import numpy as np

DATA = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(DATA, "..", "scripts"), os.path.join(DATA, "..", "plugins", "ai")]
from agent.modeling import *
from agentcad import AgentCAD


def new_api():
    """本体を起動する。このスクリプトが終わると本体も終わる。"""
    return AgentCAD()


def _make(here, func, args):
    """1 つのプロセスで、部品を作って保存する。"""
    began, api = time.time(), new_api()
    made = func(api, *args)
    made = made if isinstance(made, (list, tuple)) else [made]
    save(api, here, {p.name: p for p in made})
    return [p.name for p in made], time.time() - began


def make_parts(api, here, builders):
    """部品をプロセスに分けて並行に作り、api で開き直す。builders = [関数 か (関数, 引数…), …]。関数は (api, 引数…) → Part か Part の一覧。
    環境変数 PARTS=名前,名前 なら、その関数だけ作り直す（ほかは保存してあるものを使う）。戻り値 {名前: Part}。"""
    from concurrent.futures import ProcessPoolExecutor

    jobs = [b if isinstance(b, tuple) else (b,) for b in builders]
    only = os.environ.get("PARTS")
    if only:
        jobs = [j for j in jobs if j[0].__name__ in only.split(",")]
    with ProcessPoolExecutor(max_workers=max(1, min(8, (os.cpu_count() or 2) // 2))) as pool:
        for f in [pool.submit(_make, here, j[0], j[1:]) for j in jobs]:
            names, took = f.result()
            print(f"  {', '.join(names)}  {took:.1f} 秒", flush=True)
    return Parts(api, here)


class Parts(dict):
    """{名前: Part}。使うときに保存先から開く。"""

    def __init__(self, api, here):
        super().__init__()
        self.api, self.here = api, here

    def __missing__(self, name):
        self[name] = Part.opened(self.api, os.path.join(self.here, name + ".usda"))
        return self[name]


def save(api, here, docs):
    """{名前: Part / Asm / CAD データの ID} を here に保存する。パートを先に渡す。"""
    for name, d in docs.items():
        api.call("doc.save", {"doc": getattr(d, "doc", d), "path": os.path.join(here, name + ".usda")})


# ---------------------------------------------------------------- レンダリング（Blender）
def find_blender():
    """Blender の実行ファイル: 環境変数 BLENDER → PATH → 標準の場所（Windows では、いちばん新しい版）。"""
    import glob
    import re
    import shutil

    if found := os.environ.get("BLENDER") or shutil.which("blender"):
        return found
    if os.name != "nt":
        return "/Applications/Blender.app/Contents/MacOS/Blender"
    folder = os.path.join(os.environ.get("ProgramFiles", r"C:\Program Files"), "Blender Foundation")
    found = glob.glob(os.path.join(folder, "Blender *", "blender.exe"))
    if not found:
        raise FileNotFoundError("Blender が見つかりません。環境変数 BLENDER に blender.exe の場所を設定してください")
    return max(found, key=lambda p: [int(n) for n in re.findall(r"\d+", os.path.basename(os.path.dirname(p)))])


def render(here, shots, out=None):
    """GLB に書き出し、Blender（Cycles）で写真のように描く。shots = [(画像の名前, CAD データのファイル名, 設定), …]（設定は render_blender.py）。
    Blender の場所は環境変数 BLENDER（省くと標準の場所）。環境変数 SHOTS=名前,名前 で一部だけ、SAMPLES で画質。"""
    import json
    import tempfile

    blender = find_blender()
    only = os.environ.get("SHOTS")
    shots = [s for s in shots if not only or s[0] in only.split(",")]
    out = out or os.path.join(here, "screenshots")
    os.makedirs(out, exist_ok=True)
    api, jobs = new_api(), []
    with tempfile.TemporaryDirectory() as tmp:
        for n in {s[1]: 0 for s in shots}:
            d = api.call("doc.open", {"path": os.path.join(here, n + ".usda")})["doc"]
            api.call("doc.export", {"doc": d, "path": os.path.join(tmp, n + ".glb"), "quality": "fine"})
        for name, doc, o in shots:
            jobs.append({"glb": os.path.join(tmp, doc + ".glb"), "out": os.path.join(out, name + ".jpg"), **o})
        spec = os.path.join(tmp, "jobs.json")
        with open(spec, "w", encoding="utf-8") as f:
            json.dump(jobs, f)
        script = os.path.join(DATA, "render_blender.py")
        r = subprocess.run(
            [blender, "-b", "--factory-startup", "-P", script, "--", spec],
            capture_output=True,
            encoding="utf-8",  # Blender の出力は UTF-8（Windows の既定は cp932）
            errors="replace",
        )
        print(
            "\n".join(
                x
                for x in (r.stdout + r.stderr).splitlines()
                if x.startswith(("描いた", "Traceback", "  File")) or "Error" in x
            )
        )


# ---------------------------------------------------------------- 撮影
HIDE = """header, #left, #right, #status, #ai { display: none !important; }
main { grid-template-columns: 1fr !important; }
#viewport > :not(#view) { display: none !important; }"""
SKIES = {
    "studio": "radial-gradient(ellipse at 50% 40%, #f7f8fa 0%, #dfe3e9 55%, #b9c0ca 100%)",
    "night": "radial-gradient(ellipse at 50% 35%, #3a4a63 0%, #1b2333 55%, #0b0f17 100%)",
    "day": "linear-gradient(180deg, #8fb8e0 0%, #d3e4f3 55%, #f4efe6 100%)",
    "dusk": "linear-gradient(180deg, #14213d 0%, #3b4f7a 50%, #e39b6f 88%, #f2c48d 100%)",
    "paper": "linear-gradient(180deg, #fbfaf7 0%, #ece8e0 100%)",
}


def shoot(here, shots, out=None, size=(1600, 900)):
    """shots = [(画像の名前, CAD データのファイル名, 設定), …]。設定: yaw, pitch, target, dist, sky（省くと画面ごと）、ortho、style、section、size。
    CAD データが図面なら設定は使わず、図面の PDF も画像にする（ui_drawing なら drawing.png）。環境変数 SHOTS=名前,名前 で一部だけ。"""
    from playwright.sync_api import sync_playwright

    out = out or os.path.join(here, "screenshots")
    os.makedirs(out, exist_ok=True)
    only = os.environ.get("SHOTS")
    shots = [s for s in shots if not only or s[0] in only.split(",")]
    api = new_api()
    docs = {n: api.call("doc.open", {"path": os.path.join(here, n + ".usda")})["doc"] for n in {s[1]: 0 for s in shots}}
    with sync_playwright() as p:
        gpu = "metal" if sys.platform == "darwin" else "swiftshader"  # GPU が使えるほうがずっと速い
        b = p.chromium.launch(args=["--use-gl=angle", f"--use-angle={gpu}", "--enable-unsafe-swiftshader"])
        for name, doc, o in shots:
            w, h = o.get("size", size)
            pg = b.new_context(viewport={"width": w, "height": h}, device_scale_factor=2).new_page()
            pg.on("pageerror", lambda e: print("pageerror", e))
            pg.goto(f"{api.url}?doc={docs[doc]}")
            pg.wait_for_selector("body[data-ready='1']", timeout=120000)
            time.sleep(1.5)
            if "yaw" in o:
                pg.evaluate(
                    """(o) => { const v = window.__agentcad.viewer;
                    v.setOrtho(!!o.ortho); v.setStyle(o.style || "shaded_edges"); v.sectionGizmo = false;
                    v.setSection(o.section || null); if (o.sky) v.axes = null;
                    v.animateTo({ yaw: o.yaw, pitch: o.pitch, target: o.target, dist: o.dist }, 0); v.redraw(); }""",
                    o,
                )
            if o.get("sky"):
                pg.add_style_tag(content=HIDE + f"#viewport {{ background: {SKIES[o['sky']]} !important; }}")
            time.sleep(1.0)
            pg.evaluate("() => window.__agentcad.viewer && window.__agentcad.viewer.redraw()")
            time.sleep(1.0)
            pg.screenshot(path=os.path.join(out, name + ".png"))
            pg.context.close()
            if doc.endswith("_drawing"):
                pdf_to_png(os.path.join(here, doc + ".pdf"), os.path.join(out, name.removeprefix("ui_") + ".png"), 3200)
            print("撮影:", name, flush=True)
        b.close()


class Desk:
    """CAD データを 1 つのウィンドウの中の小窓に並べ、マウスとキーで操作して撮る（D163）。
    windows = {CAD データのファイル名: 場所 [x, y, 幅, 高さ]（置き場所に対する割合）}。後のものほど手前。画像は here の screenshots に置く。"""

    BAR = 170  # 上のメニューとタブの高さ

    def __init__(self, here, windows, size=(1600, 900), scale=2):
        """windows に名前の一覧を渡すと、並べずに最大化して、最後のものを手前に出す。"""
        self.maximized = not isinstance(windows, dict)
        self.windows = {n: [0, 0, 1, 1] for n in windows} if self.maximized else windows
        self.here, self.size, self.scale, self.docs = here, size, scale, {}

    def __enter__(self):
        import json

        from playwright.sync_api import sync_playwright

        self.api = new_api()
        # アセンブリや図面を先に開くと、使っている部品も開く
        for n in sorted(self.windows, key=lambda n: not n.endswith(("_asm", "_drawing"))):
            self.docs[n] = self.load(n)
        w, h = self.size[0], self.size[1] - self.BAR
        rects = [[round(a * b) for a, b in zip(r, (w, h, w, h))] for r in self.windows.values()]
        layout = {"maximized": self.maximized, "front": self.docs[list(self.windows)[-1]]}
        layout["list"] = [{"doc": self.docs[n], "rect": r, "min": False} for n, r in zip(self.windows, rects)]
        self.play = sync_playwright().start()
        gpu = "metal" if sys.platform == "darwin" else "swiftshader"
        self.browser = self.play.chromium.launch(
            executable_path=os.environ.get("CHROME"),
            args=["--use-gl=angle", f"--use-angle={gpu}", "--enable-unsafe-swiftshader"],
        )
        context = self.browser.new_context(
            viewport={"width": w, "height": self.size[1]}, device_scale_factor=self.scale
        )
        # 画面が覚えている小窓の並び（読み直したときに戻すもの）として渡す
        context.add_init_script(f"sessionStorage.setItem('agentcad.desk', {json.dumps(json.dumps(layout))})")
        self.page = context.new_page()
        self.page.on("pageerror", lambda e: print("pageerror", e))
        self.page.goto(self.api.url + "desk.html")
        for n in self.windows:
            self.inner(n).locator("body[data-ready='1']").wait_for(timeout=120000)
        self.wait(2)
        return self

    def load(self, name):
        return self.api.call("doc.open", {"path": os.path.join(self.here, name + ".usda")})["doc"]

    def __exit__(self, *_):
        self.browser.close()
        self.play.stop()

    def inner(self, name):
        """小窓の中身。"""
        return self.page.frame_locator(f"iframe[data-doc='{self.docs[name]}']")

    def wait(self, seconds):
        self.page.wait_for_timeout(seconds * 1000)

    def front(self, name):
        """小窓の題名（最大化しているときはタブ）を押して、手前に出す。"""
        where = ".tab[data-doc='{}'] .name" if self.maximized else ".win[data-doc='{}'] .title .name"
        self.page.click(where.format(self.docs[name]))
        self.wait(0.5)

    def look(self, name, **view):
        """視点と断面（section）。"""
        self.inner(name).locator("body").evaluate(
            """(_, o) => { const v = window.__agentcad.viewer; v.sectionGizmo = false; v.setSection(o.section || null);
            v.animateTo({ yaw: o.yaw, pitch: o.pitch, target: o.target, dist: o.dist }, 0); v.redraw(); }""",
            view,
        )

    def sheet(self, name, x0, y0, x1, y1):
        """図面の、用紙のこの範囲（mm）を画面いっぱいに見せる。"""
        self.inner(name).locator("body").evaluate(
            """(_, [x0, y0, x1, y1]) => { const d = window.__agentcad.drawing, k = Math.min(d.w / (x1 - x0), d.hgt / (y1 - y0));
            d.scale = k; d.ox = d.w / 2 - k * (x0 + x1) / 2; d.oy = d.hgt / 2 + k * (y0 + y1) / 2; d.draw(); }""",
            [x0, y0, x1, y1],
        )

    def shot(self, name):
        self.wait(1)
        self.page.screenshot(path=os.path.join(self.here, "screenshots", name + ".png"))
        print("撮影:", name, flush=True)


def pdf_to_png(pdf, png, width=2400):
    """PDF を PNG に（macOS の Quick Look。無い環境では飛ばす）。"""
    out = os.path.dirname(png)
    try:
        subprocess.run(["qlmanage", "-t", "-s", str(width), "-o", out, pdf], check=True, capture_output=True)
    except FileNotFoundError:
        print("PDF を画像にする道具が無いので飛ばします:", png)
        return
    os.replace(os.path.join(out, os.path.basename(pdf) + ".png"), png)
