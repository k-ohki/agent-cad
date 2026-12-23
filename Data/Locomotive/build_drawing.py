"""蒸気機関車の形式図（A1・1:2。側面図・正面図・平面図・等角投影図、寸法、部品表、主要諸元）。

python Data/Locomotive/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_locomotive as L

SPEC = [
    ("車軸配置", "4-6-2 テンダー式"),
    ("動輪の直径", f"Ø{2 * L.R_DRIVE:g}"),
    ("先輪・従輪・炭水車の車輪", f"Ø{2 * L.R_BOGIE:g}"),
    ("固定軸距", f"{L.AXLES[0] - L.AXLES[-1]:g}"),
    ("シリンダー行程", f"{2 * L.THROW:g}"),
    ("主連棒の長さ", f"{L.ROD:g}"),
    ("左右のクランクの位相", "90°"),
]
# 名前, 材質, 個数, 側面図で指す所, 番号の位置（モデルの mm）
PARTS = [
    ("炭水車", "真鍮・鋼", 1, (-440, 135), (-440, 232)), ("石炭", "樹脂", 1, (-365, 151), (-350, 232)),
    ("運転室", "真鍮", 1, (-200, 184), (-240, 232)), ("ボイラー", "真鍮", 1, (-60, 160), (-60, 232)),
    ("台枠", "鋼", 1, (130, 93), (130, 232)), ("シリンダーと弁装置", "鋼・真鍮", 2, (205, 50), (290, 150)),
    ("線路と飾り台", "鋼・木", 1, (-400, -30), (-520, -72)), ("従輪・先輪・炭水車の車輪", "鋼", 14, (-165, 12), (-205, -72)),
    ("動輪", "鋼", 6, (-100, 8), (-125, -72)), ("連結棒", "鋼", 2, (-45, 31), (-30, -72)), ("主連棒", "鋼", 2, (75, 34), (50, -72)),
    ("クロスヘッド", "鋼", 2, (146, 42), (130, -72)),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Locomotive_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:2", "蒸気機関車 形式図")
    d.sheet(number="LC-462-00", material="部品表による", author="AgentCAD")
    F = d.view("front")
    d.move(F, x=270, y=345)
    T = d.view(parent=F, side="up")
    d.move(T, y=513)
    R = d.view(parent=F, side="right")
    d.move(R, x=665)
    I = d.view("iso", 205, 128, scale=[1, 3.6])
    # 中心線
    d.line(d.on(T, -575, 0), d.on(T, 375, 0), style="center")
    d.line(d.on(R, 0, -56), d.on(R, 0, 222), style="center")
    # 側面図: 軸の位置（車輪の中心）
    axle = lambda x, r: d.snap(F, ("center",), x=x, y=r, tol=1.0)
    marks = [axle(x, L.R_BOGIE) for x in reversed(L.TENDER)] + [axle(L.TRAIL, L.R_BOGIE)]
    marks += [axle(x, L.R_DRIVE) for x in reversed(L.AXLES)] + [axle(x, L.R_BOGIE) for x in L.BOGIE]
    low = -52
    for a, b in zip(marks[:-1], marks[1:]):
        d.dim(F, a, b, "h", low)
    d.dim(F, marks[0], marks[-1], "h", low - 10)
    d.span(F, (-487, 60), (291, 60), "h", low - 20)
    d.span(F, (354, 0), (210, 206), "v", 184)
    for i, (_, _, _, tip, at) in enumerate(PARTS):
        d.balloon(i + 1, d.on(F, *tip), d.on(F, *at))
    for v, text in ((F, "右側面図"), (T, "平面図"), (R, "正面図（前から）"), (I, "等角投影図（全体）")):
        d.caption(v, text, 58 if v == F else 14 if v == I else 8)
    d.table(425, 200, "主要諸元", (72, 60), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(600, 200, "部品表", (18, 100, 73, 40), rows, header=True)
    d.save(HERE, "Locomotive_drawing")


if __name__ == "__main__":
    main()
