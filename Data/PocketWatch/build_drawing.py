"""懐中時計の組立図（A1・1:1.25。モデルは 10 倍の大きさ）: 右側面図、ガラスを外した正面図、中心を通る断面図、調速・脱進機の詳細図、部品表、輪列の表。

python Data/PocketWatch/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_watch as W

C = W.C
off = lambda name, r, deg: center(C[name], r, deg)


def center(c, r, deg):
    return (c[0] + r * math.cos(math.radians(deg)), c[1] + r * math.sin(math.radians(deg)))


# 名前, 材質, 個数, 正面図で指す所, 番号の向き（12 時から左回りの度）
PARTS = [
    ("ケース", "真鍮（金めっき）", 1, center((0, 0), 190, 105), 105), ("竜頭", "真鍮（金めっき）", 1, (15, 232), 62),
    ("つり環", "真鍮（金めっき）", 1, (-29, 250), 118), ("文字盤の輪", "白エナメル", 1, center((0, 0), 152, 38), 38),
    ("香箱", "真鍮・ばね鋼", 1, off("Barrel", 50, 150), 142), ("2 番車", "真鍮・鋼", 1, off("CenterWheel", 60, 168), 172),
    ("3 番車", "真鍮・鋼", 1, off("ThirdWheel", 48, 30), 22), ("4 番車と秒針", "真鍮・鋼", 1, off("FourthWheel", 40, -20), -20),
    ("ガンギ車", "鋼", 1, off("EscapeWheel", 25, 232), -77), ("アンクル", "鋼・ルビー", 1, off("Pallet", 18, 203), 247),
    ("テンプ", "真鍮・鋼", 1, off("Balance", 45, 200), 212), ("輪列の受け", "洋白", 1, W.rim(-66), -66),
    ("香箱の受け", "洋白", 1, W.rim(84), 84), ("テンプの受け", "洋白", 1, W.rim(math.degrees(math.atan2(C["Balance"][1], C["Balance"][0])), 160), 192),
    ("時針・分針", "鋼（青焼き）", 2, polar(110, 36 + 0), 52), ("地板", "洋白", 1, center((0, 0), 120, -44), -44),
]  # fmt: skip
ROLES = {"Barrel": "香箱", "CenterWheel": "2 番車", "ThirdWheel": "3 番車", "FourthWheel": "4 番車"}


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Watch_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:1.25", "懐中時計 組立図（10 倍モデル）")
    d.sheet(number="PW-10-00", material="部品表による", author="AgentCAD")
    whole = ("CenterWheel", "Cannon", "HourHand", "MinuteHand")
    inside = d.call("doc.state")["components"]
    uncut = [n for n in inside if n.startswith(whole)]
    R = d.view("right")
    d.move(R, x=425, y=340)
    # ガラスは透けないので、ガラスのすぐ内側（針の上）で切って、中の機械を見せる
    F = d.view(
        parent=R,
        side="left",
        section={
            "line": [[-57, -212], [-57, 285]],
            "uncut": [n for n in inside if not n.startswith("Case")],
            "hatch": 2.0,
        },
    )
    d.move(F, x=195)
    S = d.view(parent=F, side="right", section={"line": [[0, -220], [0, 285]], "uncut": uncut, "hatch": 2.0})
    d.move(S, x=555)
    mid = tuple((np.add(C["EscapeWheel"], C["Balance"]) / 2).tolist())
    K = d.view(parent=F, detail={"center": list(mid), "r": 55}, scale=[7, 4])
    d.move(K, x=722, y=455)
    d.line(d.on(F, -232, 0), d.on(F, 205, 0), style="center")
    d.line(d.on(S, -80, 0), d.on(S, 72, 0), style="center")
    d.span(F, (-196, 0), (196, 0), "h", -196, prefix="Ø")
    d.span(S, (0, -196), (0, 271), "v", -75)
    for i, (_, _, _, tip, deg) in enumerate(PARTS):
        far = 272 if deg in (62, 118) else 209
        d.balloon(i + 1, d.on(F, *tip), d.on(F, *center((0, 0), far, deg)))
    for text, tip, at in (
        ("ガンギ車", off("EscapeWheel", 25, 232), (mid[0] + 40, mid[1] - 58)), ("アンクル", off("Pallet", 18, 203), (mid[0] - 10, mid[1] + 64)),
        ("テンプ", (mid[0] - 40, mid[1] + 31), (mid[0] - 48, mid[1] + 58)),
    ):  # fmt: skip
        d.leader(text, d.on(K, *tip), d.on(K, *at))
    rows = [("車", "歯数", "かなの歯数", "モジュール")]
    rows += [(ROLES[n], z, zp or "—", f"{m:g}") for n, (z, m, zp, *_) in W.TRAIN.items()]
    d.table(35, 100, "輪列", (50, 40, 50, 80), [*rows, ("ガンギ車", 15, 8, "1.18")])
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(642, 192, "部品表", (17, 68, 74, 30), rows, header=True)
    d.write("注記\n1. モデルは実物の 10 倍の大きさ。\n2. 歯車は隣と歯がかみ合う角度に置いてある。", 290, 97, 3.2)
    d.write("正面図（ガラスを外したところ）", 40, 126, 4.0)
    d.caption(R, "右側面図", 12)
    d.save(HERE, "Watch_drawing")


if __name__ == "__main__":
    main()
