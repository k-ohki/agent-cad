"""太陽系儀の組立図（A1・1:2.5）: 正面図、平面図（軌道）、柱を通る断面図、歯車の塔の詳細図、惑星と歯車の表、部品表。

python Data/Orrery/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_orrery as O

NAMES = dict(zip(O.ORDER, ("水星", "金星", "地球", "火星", "木星", "土星", "天王星", "海王星")))
# 名前, 材質, 個数, 断面 A-A で指す所, 番号の位置（モデルの mm）
PARTS = [
    ("台とハンドル", "クルミ・真鍮", 1, (120, 40), (210, 10)), ("柱と太陽", "真鍮", 1, (0, 335), (0, 400)),
    ("黄道の輪と支え", "真鍮", 1, (318, 330), (300, 400)), ("横の軸", "鋼", 1, None, None),
    ("惑星と歯車・腕", "真鍮・樹脂", 8, (-60, 140), (-275, 100)), ("相手の歯車", "真鍮", 8, None, None),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Orrery_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:2.5", "太陽系儀 組立図")
    d.sheet(number="OR-08-00", material="部品表による", author="AgentCAD")
    uncut = [n for n in d.call("doc.state")["components"] if n.startswith(("Countershaft", *O.ORDER, "Column"))]
    F = d.view("front")
    d.move(F, x=175, y=125)
    P = d.view(parent=F, side="up")
    d.move(P, y=400)
    S = d.view(parent=F, side="right", section={"line": [[0, -15], [0, 385]], "uncut": uncut, "hatch": 1.8})
    d.move(S, x=475)
    K = d.view(parent=S, detail={"center": [-20, 142], "r": 95}, scale=[1, 1])
    d.move(K, x=455, y=400)
    # 軌道と惑星の名前
    for a, b in (((-345, 0), (345, 0)), ((0, -345), (0, 345))):
        d.line(d.on(P, *a), d.on(P, *b), style="center")
    for n, (R, _, _, deg) in O.PLANETS.items():
        d.circle(d.on(P, 0, 0), R * d.views[P]["k"], "center")
        d.leader(NAMES[n], d.on(P, *polar(R, -deg)), d.on(P, *polar(368, -deg)))
    d.line(d.on(F, 0, -12), d.on(F, 0, 375), style="center")
    d.span(F, (-329, 330), (329, 330), "h", 170, prefix="Ø")
    d.span(F, (-329, 0), (-329, 330), "v", -142)
    for i, (_, _, _, tip, at) in enumerate(PARTS):
        if tip:
            d.balloon(i + 1, d.on(S, *tip), d.on(S, *at))
    d.balloon(4, d.on(K, -39, 90), d.on(K, -110, 60))
    d.balloon(6, d.on(K, -75, 136), d.on(K, -128, 170))
    rows = [("惑星", "軌道の半径", "球の直径", "歯数", "相手の歯数", "比")]
    for n, (R, r, z, _) in O.PLANETS.items():
        rows.append((NAMES[n], f"{R}", f"Ø{2 * r}", z, O.TEETH - z, f"{(O.TEETH - z) / z:.2f}"))
    d.table(601, 560, "惑星と歯車（モジュール 1.5）", (32, 42, 40, 32, 44, 40), rows, header=True)
    I = d.view("iso", 715, 330, scale=[1, 3.5])
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(661, 110, "部品表", (18, 72, 58, 22), rows, header=True)
    d.write("注記\n大きさ・距離・公転の速さの比は、見やすさのためのもので、\n実際の太陽系とは異なる。", 661, 150, 3.2)
    for v, text, gap in ((F, "正面図", 22), (P, "平面図（軌道）", 16), (I, "等角投影図", 14)):
        d.caption(v, text, gap)
    d.save(HERE, "Orrery_drawing")


if __name__ == "__main__":
    main()
