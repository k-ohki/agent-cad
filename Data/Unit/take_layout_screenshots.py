"""「配置」で家具を置いていくところを、実際にマウスで操作して撮る。python Data/Unit/take_layout_screenshots.py（playwright が要る）

先に build_layout.py。CAD データは保存しない。ブラウザを選ぶときは、環境変数 CHROME に実行ファイルの場所を入れる。
"""

import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import new_api
from playwright.sync_api import sync_playwright

VIEW = dict(yaw=-12, pitch=48, target=[4600, 300, -1650], dist=8600)
MOVES = [  # 部品、クリックする所、底の中心を持っていく所、R を押す回数、つかんだまま撮る画像
    ("テレビ台<1>", (1310, 520, -600), (7500, 900, -1200), 0, "ui_layout_wall"),  # 壁へ
    ("テレビ<1>", (1677, 1000, -1000), (7300, 520, -1200), 0, None),  # 台の上へ
    ("ローテーブル<1>", (4200, 500, -900), (5900, 114, -1220), 0, None),
    ("観葉植物<1>", (4200, 1450, -1760), (1300, 100, -560), 0, None),
    ("ソファ<1>", (3350, 520, -1000), (4690, 100, -1200), 0, None),
    ("食卓<1>", (2000, 832, -900), (2775, 100, -1922), 0, "ui_layout_gap"),
    ("椅子<1>", (4100, 550, -3150), (2170, 100, -1550), 0, None),
    ("椅子<2>", (4590, 550, -3150), (2170, 100, -2250), 0, None),
    ("椅子<3>", (4100, 550, -3700), (3380, 100, -1550), 2, None),
    ("椅子<4>", (4590, 550, -3700), (3380, 100, -2250), 2, None),
    ("花瓶<1>", (4250, 290, -2550), (2775, 832, -1900), 0, None),
]


def record(pg, out):
    box = pg.locator("#view").bounding_box()
    placer = lambda what: pg.evaluate(f"() => window.__agentcad.asm.placer.{what}")
    shot = lambda name: pg.screenshot(path=os.path.join(out, name + ".png"))

    def screen(p):
        x, y = pg.evaluate("(p) => window.__agentcad.viewer.project(p)", list(p))
        return box["x"] + x, box["y"] + y

    # 南の壁は、断面表示で切って中を見る（README の手順と同じ操作）
    pg.click("#btn-section")
    pg.click("#section-panel [data-sec=Front]")
    pg.fill("#sec-offset", "-190")
    pg.click("#sec-ok")
    pg.evaluate(
        """(o) => { const v = window.__agentcad.viewer; v.setStyle("shaded_edges");
        v.animateTo(o, 0); v.redraw(); }""",
        VIEW,
    )
    time.sleep(1)
    shot("ui_layout_before")
    pg.click("#btn-place")
    for name, face, to, turns, picture in MOVES:
        pg.mouse.click(*screen(face))
        time.sleep(0.4)
        assert placer("comp") == name, (placer("comp"), name)
        for _ in range(turns):
            pg.keyboard.press("r")
            time.sleep(0.4)
        (x0, y0), (x1, y1) = screen(placer("pivot")), screen(to)
        pg.mouse.move(x0, y0)
        pg.mouse.down()
        time.sleep(0.2)
        for k in range(1, 9):
            pg.mouse.move(x0 + (x1 - x0) * k / 8, y0 + (y1 - y0) * k / 8)
            time.sleep(0.05)
        time.sleep(0.3)
        if picture:
            shot(picture)
        pg.mouse.up()
        time.sleep(0.5)
        print(name, [round(v) for v in placer("pivot")], flush=True)
    pg.keyboard.press("Escape")
    time.sleep(0.5)
    shot("ui_layout_done")


def main():
    api = new_api()
    doc = api.call("doc.open", {"path": os.path.join(HERE, "Layout_asm.usda")})["doc"]
    with sync_playwright() as p:
        gpu = "metal" if sys.platform == "darwin" else "swiftshader"
        b = p.chromium.launch(
            executable_path=os.environ.get("CHROME"),
            args=["--use-gl=angle", f"--use-angle={gpu}", "--enable-unsafe-swiftshader"],
        )
        try:
            pg = b.new_context(viewport={"width": 1600, "height": 900}, device_scale_factor=2).new_page()
            pg.goto(f"{api.url}?doc={doc}")
            pg.wait_for_selector("body[data-ready='1']", timeout=60000)
            time.sleep(1.5)
            record(pg, os.path.join(HERE, "screenshots"))
        finally:
            b.close()


if __name__ == "__main__":
    main()
