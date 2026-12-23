"""グランドピアノの組立図（A1・1:10）: 正面図、弦の上で切った平面図、縦の断面図、アクションの詳細図、等角投影図、部品表、諸元。

python Data/GrandPiano/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_piano as B

SPEC = [
    ("全長 × 間口", f"約 2740 × {2 * B.W:.0f}"),
    ("鍵盤", "88 鍵（白 52・黒 36）"),
    ("弦の数", f"{sum(B.unison(n) for n in B.NOTES)}（低音は巻線）"),
    ("鳴る長さ", f"{B.speaking(1):.0f}（A0）〜 {B.speaking(88):.0f}（C8）"),
    ("低音の弦の傾き", f"{B.SLANT['bass']:.0f}°（中音と交差）"),
    ("大屋根の角度", "34°（変数 open）"),
]
# 名前, 材質, 個数, 断面 B-B で指す所, 番号の位置（モデルの mm。左が鍵盤の側）
PARTS = [
    ("側板", "積層材（黒塗り）", 1, (2430, 720), (2250, 440)), ("大屋根", "積層材（黒塗り）", 1, (1300, 1505), (1500, 1690)),
    ("フレーム", "鋳鉄", 1, (1700, 873), (1650, 1230)), ("弦", "鋼線・巻線", 230, (1950, 927), (2050, 1230)),
    ("響板", "スプルース", 1, (1250, 849), (1250, 1230)), ("支柱", "スプルース", 5, (1000, 700), (1000, 440)),
    ("鍵盤", "スプルース", 88, (110, 735), (-120, 960)), ("アクション", "カエデ・フェルト", 88, (420, 765), (700, 480)),
    ("譜面台", "積層材", 1, (335, 1115), (130, 1330)), ("ペダルとリラ", "積層材・真鍮", 1, (335, 420), (640, 250)),
    ("脚", "ブナ・真鍮", 3, (2545, 350), (2300, 180)), ("椅子", "ブナ・革", 1, (-330, 520), (-330, 720)),
    ("突上棒", "カエデ", 1, None, None),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "GrandPiano_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:10", "グランドピアノ 組立図")
    d.sheet(number="GP-274-00", material="部品表による", author="AgentCAD")
    F = d.view("front")
    d.move(F, x=130, y=133)
    # 平面図は、弦と桟のすぐ上（譜面台の下）で切って、フレームと弦の張り方を見せる
    T = d.view(parent=F, side="up", section={"line": [[-900, 957], [900, 957]], "hatch": 1.6})
    d.move(T, y=416)
    x = B.at_z(44, B.STRIKE)[0]
    A = d.view(parent=F, side="right", section={"line": [[x, -10], [x, 1910]], "hatch": 1.6})
    d.move(A, x=400)
    K = d.view(parent=A, detail={"center": [350, 800], "r": 190}, scale=[1, 2])
    d.move(K, x=385, y=415)
    I = d.view("iso", 680, 440, scale=[1, 12])
    d.dim(T, dict(x=-B.W, z=-5), dict(x=B.W, z=-5), "h", -8)
    d.dim(F, dict(x=-B.W, y=B.RIM_LOW), dict(x=-B.W, y=B.RIM_TOP), "v", -86)
    d.span(F, (-B.W, 0), (-B.W, B.RIM_TOP), "v", -97)
    d.span(A, (0, 770), (2730, 1230), "h", 186)
    # 床の線
    y = d.on(F, 0, 0)[1]
    d.line((40, y), (575, y))
    d.write("床", 577, y - 1.5, 3.5)
    for i, (_, _, _, tip, at) in enumerate(PARTS):
        if tip:
            d.balloon(i + 1, d.on(A, *tip), d.on(A, *at))
    d.balloon(13, d.on(F, 290, 1290), d.on(F, 560, 1500))
    for text, tip, at in (
        ("ハンマー", (505, 835), (590, 660)), ("ウイペン", (392, 765), (475, 580)), ("鍵", (250, 715), (190, 620)),
        ("チューニングピン", (330, 905), (200, 1010)),
    ):  # fmt: skip
        d.leader(text, d.on(K, *tip), d.on(K, *at))
    d.table(600, 250, "主要諸元", (52, 78), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(600, 175, "部品表", (18, 82, 86, 45), rows, header=True)
    for v, text in ((F, "正面図"), (I, "等角投影図")):
        d.caption(v, text, 18)
    d.save(HERE, "GrandPiano_drawing")


if __name__ == "__main__":
    main()
