"""スポーツカーの四面図（A1・1:10）: 側面図・平面図・正面図・後面図、中心での断面図、等角投影図、部品表、主要諸元。

python Data/SportsCar/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_car as C

SPEC = [
    ("駆動の形式", "ミッドシップ・後輪駆動"),
    ("ホイールベース", f"{C.FRONT - C.REAR:g}"),
    ("輪距（前 / 後）", f"{2 * C.TRACK_F:g} / {2 * C.TRACK_R:g}"),
    ("タイヤの外径（前 / 後）", f"Ø{2 * C.R_FRONT:g} / Ø{2 * C.R_REAR:g}"),
    ("原動機", "90° V 型 8 気筒"),
    ("座席", "2"),
    ("図の前輪", "左へ 14° 切った状態"),
]
# 名前, 材質, 個数, 断面 A-A で指す所, 番号の位置（モデルの mm。横は後ろが +）
PARTS = [
    ("車体", "炭素繊維・塗装", 1, (-1500, 560), (-1750, 1330)), ("窓ガラス", "合わせガラス", 1, (-560, 905), (-900, 1330)),
    ("ヘッドライト", "樹脂・LED", 2, None, None), ("空力部品・後ろのライト", "炭素繊維・樹脂", 1, (-2300, 106), (-2150, -330)),
    ("後写鏡", "樹脂・鏡", 2, None, None), ("計器盤・内装", "革・樹脂", 1, (-560, 700), (-1330, 1330)),
    ("ステアリング", "革・A5052", 1, None, None), ("座席", "炭素繊維・布", 2, None, None),
    ("エンジン", "A2618・AC4C", 1, (1230, 450), (1250, 1330)), ("床と足まわり", "炭素繊維・鋼", 1, (-1330, 300), (-1330, -330)),
    ("車輪を支える部品", "AC4C", 4, None, None), ("車輪", "A6061・ゴム", 4, None, None),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Car_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:10", "スポーツカー 四面図")
    d.sheet(number="SC-08-00", material="部品表による", author="AgentCAD")
    L = d.view("right")
    d.move(L, x=252, y=290)
    T = d.view(parent=L, side="up")
    d.move(T, y=465)
    S = d.view(parent=T, side="down", section={"line": [[-2400, 0], [2230, 0]], "hatch": 2.0})
    d.move(S, y=113)
    F = d.view("front")
    d.move(F, x=614, y=290)
    B = d.view("back")
    d.move(B, x=614, y=464)
    I = d.view("iso", 568, 112, scale=[1, 24])
    # 中心線
    d.line(d.on(T, -2450, 0), d.on(T, 2200, 0), style="center")
    for v in (F, B):
        d.line(d.on(v, 0, -60), d.on(v, 0, 1260), style="center")
    # 寸法（曲面の端は用紙に描く）
    d.span(L, (-C.FRONT, 0), (-C.REAR, 0), "h", -13)
    d.span(L, (-2362, 110), (2168, 110), "h", -22)
    d.span(L, (2100, 0), (300, 1158), "v", 228)
    d.span(T, (1320, -976), (1320, 976), "v", 240)
    d.span(F, (-C.TRACK_F, 0), (C.TRACK_F, 0), "h", -13)
    d.span(B, (-C.TRACK_R, 0), (C.TRACK_R, 0), "h", -13)
    for i, (*_, tip, at) in enumerate(PARTS):
        if tip:
            d.balloon(i + 1, d.on(S, *tip), d.on(S, *at))
    for v, text, gap in (
        (L, "左側面図", 32),
        (T, "平面図", 8),
        (F, "正面図", 24),
        (B, "後面図", 24),
        (I, "等角投影図", 14),
    ):
        d.caption(v, text, gap)
    d.table(706, 565, "主要諸元", (52, 73), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(671, 160, "部品表", (16, 64, 62, 18), rows, header=True)
    d.save(HERE, "Car_drawing")


if __name__ == "__main__":
    main()
