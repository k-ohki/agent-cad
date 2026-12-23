"""再利用ロケットの図面（A1・1:100）: 正面図（腹）・側面図・背面図、底面図と平面図（1:50）、等角投影図、部品表、主要諸元。

python Data/Rocket/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_rocket as R

TIP = R.TOP + 35  # 先端の耐熱材の上端
SPEC = [
    ("形式", "2 段式・両段とも再利用"),
    ("全高・直径", f"{TIP / 1000:.1f} m・{2 * R.R / 1000:g} m"),
    ("1 段目のエンジン", "9 基（外周 8・中央 1）"),
    ("宇宙船のエンジン", "3 基（真空用ノズル）"),
    ("1 段目の帰還", "格子フィン 4・着陸脚 4"),
    ("宇宙船の帰還", "耐熱タイル・フラップ 4・着陸脚 4"),
]
# 名前, 材質, 個数, 正面図（腹）で指す所, 番号の位置（モデルの mm）
PARTS = [
    ("1 段目の機体", "Al-Li 合金", 1, (-1300, 17000), (-4300, 18500)),
    ("1 段目のエンジン", "Ni 合金", 9, (-560, 350), (-4300, -900)),
    ("1 段目の着陸脚", "複合材", 4, (-1650, 6000), (-4300, 8000)),
    ("格子フィン", "Ti-6Al-4V", 4, (-1700, 27400), (-4300, 26000)),
    ("宇宙船の機体", "SUS304L", 1, (3100, 31500), (5600, 30000)),
    ("宇宙船のエンジン", "Ni 合金", 3, None, None),
    ("宇宙船の着陸脚", "複合材", 4, (1600, 32300), (5600, 34500)),
    ("耐熱材・タイル", "セラミック", 1, (700, 39000), (5600, 40500)),
    ("操縦席の窓", "石英ガラス", 1, None, None),
    ("名前・ツバメの印", "塗装", 1, (500, 7700), (4600, 9500)),
]


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Rocket_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:100", "再利用ロケット TSUBAME 全体図")
    d.sheet(number="RK-01-00", material="部品表による", author="AgentCAD")
    F = d.view("front")
    d.move(F, x=112, y=312)
    S = d.view(parent=F, side="right")
    d.move(S, x=245)
    B = d.view("back")
    d.move(B, x=365, y=312)
    U = d.view("bottom", x=500, y=470, scale=[1, 50])
    T = d.view("top", x=690, y=470, scale=[1, 50])
    I = d.view("iso", x=482, y=243, scale=[1, 150])
    for v in (F, S, B):
        d.line(d.on(v, 0, -900), d.on(v, 0, TIP + 900), style="center")
    d.span(F, (-2100, 0), (-2100, TIP), "v", -72)
    d.span(F, (-2100, 0), (-2100, R.STAGE), "v", -62)
    d.span(F, (-2100, R.STAGE), (-2100, TIP), "v", -62)
    wing = R.R + 2050
    d.span(F, (-wing, 30500), (wing, 30500), "h", -18)
    d.span(B, (-R.R, 1200), (R.R, 1200), "h", -18)
    for i, (*_, tip, at) in enumerate(PARTS):
        if tip:
            d.balloon(i + 1, d.on(F, *tip), d.on(F, *at))
    d.balloon(9, d.on(B, 350, 43300), d.on(B, 4300, 45500))
    d.leader("乗り込み口", d.on(B, -300, 39200), d.on(B, -4600, 41000))
    for v, text, gap in (
        (F, "正面図（腹）", 24), (S, "右側面図", 24), (B, "背面図", 24),
        (U, "底面図", 18), (T, "平面図", 18), (I, "等角投影図", 18),
    ):  # fmt: skip
        d.caption(v, text, gap)
    d.table(600, 350, "主要諸元", (52, 90), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(600, 265, "部品表", (16, 60, 48, 18), rows, header=True)
    d.save(HERE, "Rocket_drawing")


if __name__ == "__main__":
    main()
