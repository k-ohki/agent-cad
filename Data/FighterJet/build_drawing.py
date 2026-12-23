"""戦闘機の図面（A1・1:50）: 平面図・側面図・正面図・後面図、中心での断面図、等角投影図、部品表、主要諸元。

python Data/FighterJet/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_jet as J

SPEC = [
    ("形式", "双発・単座"),
    ("垂直尾翼の傾き", f"{math.degrees(J.CANT):g}°"),
    ("エンジンの間隔", f"{2 * J.ENGINE_X:g}"),
    (
        "主翼の前縁の後退角",
        f"{math.degrees(math.atan2(J.WING[0][1] - J.WING[1][1], J.WING[1][0] - J.WING[0][0])):.0f}°",
    ),
    ("脚", "前輪 2・主輪 1 ずつ"),
]
# 名前, 材質, 個数, 左側面図で指す所, 番号の位置（モデルの mm。横は後ろが +）
PARTS = [
    ("機首の覆い", "樹脂の複合材", 1, (-9000, 60), (-9300, 2300)), ("風防・枠", "樹脂・A7075", 1, (-6200, 900), (-7400, 2900)),
    ("操縦席・操縦士", "—", 1, (-5350, 930), (-5000, 2900)), ("機体・主翼", "A7075・複合材", 1, (-1800, 700), (-1800, 2900)),
    ("垂直尾翼", "複合材", 2, (5700, 1300), (3300, 2900)), ("水平尾翼", "複合材", 2, None, None),
    ("推力の出口", "耐熱合金", 2, (7750, -150), (9000, 1500)), ("ファン", "Ti-6Al-4V", 2, None, None),
    ("前脚", "高張力鋼", 1, (-5700, -1300), (-7400, -1500)), ("主脚", "高張力鋼", 2, (1250, -1600), (3100, -1700)),
    ("空気を測る管・灯火", "SUS304", 1, (-10000, 0), (-10300, -900)), ("塗り分け・番号", "塗装", 1, None, None),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Jet_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:50", "戦闘機 四面図")
    d.sheet(number="FJ-07-00", material="部品表による", author="AgentCAD")
    L = d.view("right")
    d.move(L, x=226, y=232)
    T = d.view(parent=L, side="up")
    d.move(T, y=434)
    S = d.view(parent=T, side="down", section={"line": [[-10600, 0], [9000, 0]], "hatch": 2.0})
    d.move(S, y=88)
    F = d.view("front")
    d.move(F, x=610, y=232)
    B = d.view("back")
    d.move(B, x=610, y=365)
    I = d.view("iso", 610, 512, scale=[1, 80])
    d.line(d.on(T, -10500, 0), d.on(T, 8900, 0), style="center")
    for v in (F, B):
        d.line(d.on(v, 0, -2400), d.on(v, 0, 2900), style="center")
    d.span(L, (-10350, 0), (8650, 0), "h", -58)
    d.span(L, (-5700, J.GROUND), (1250, J.GROUND), "h", -50)
    d.span(L, (7000, J.GROUND), (7000, 2650), "v", 186)
    d.span(F, (-6590, 0), (6590, 0), "h", -58)
    d.span(F, (-1750, J.GROUND), (1750, J.GROUND), "h", -50)
    for i, (*_, tip, at) in enumerate(PARTS):
        if tip:
            d.balloon(i + 1, d.on(L, *tip), d.on(L, *at))
    for v, text, gap in (
        (L, "左側面図", 24),
        (T, "平面図", 8),
        (F, "正面図", 24),
        (B, "後面図", 8),
        (I, "等角投影図", 14),
    ):
        d.caption(v, text, gap)
    d.table(480, 140, "主要諸元", (72, 88), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(671, 160, "部品表", (16, 64, 62, 18), rows, header=True)
    d.save(HERE, "Jet_drawing")


if __name__ == "__main__":
    main()
