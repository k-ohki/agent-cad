"""角部屋（4LDK。横の窓とバルコニーが東にある、東の端の住戸）の図面（A1・1:50）: 南の立面図、床から 1.2 m で水平に切った平面図、玄関から LD までを通る断面図、台所と水回りの詳細図、面積の表。

python Data/Unit/build_corner_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
sys.path.insert(0, HERE)
from sample_kit import *

import build_corner as U

S = 1 / 50
CUT = 1200  # 平面図の切る高さ
#: 切らずに描く部品（家具・住設は上から見た形で描く）
FURNITURE = tuple("Corner" + n for n in ("Kitchen", "Living", "Japanese", "Bedrooms", "Curtains", "Wet"))
#: 専有部分（壁の芯々）の矩形
OWNED = [(940, 0, U.W, 10790), (90, 5010, 940, 9930), (940, 10790, 3740, 14610), (3740, 10790, 5240, 12590)]


def main():
    api = new_api()
    M = lambda x: U.W - x  # 座標は build_corner.py のもので書き、描く住戸（左右が逆）へ移す
    asm = api.call("doc.open", {"path": os.path.join(HERE, "CornerR_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:50", "住戸 4LDK（角部屋）平面詳細図")
    d.sheet(number="A-12", material="RC 造", author="AgentCAD")
    uncut = [n for n in d.call("doc.state")["components"] if n.startswith(FURNITURE)]
    F = d.view("front")
    d.move(F, x=165, y=75)
    P = d.view(parent=F, side="up", section={"line": [[-300, CUT], [U.W + 300, CUT]], "uncut": uncut, "hatch": 1.0})
    d.move(P, y=335)
    line = [[M(4250), -350], [M(4250), U.STORY + 250]]
    B = d.view(parent=F, side="right", section={"line": line, "uncut": uncut, "hatch": 1.0})
    d.move(B, x=480)
    K = d.view(parent=P, detail={"center": [M(2350), 3700], "r": 1750}, x=715, y=250)
    K2 = d.view(parent=P, detail={"center": [M(6150), 9000], "r": 1950}, x=470, y=250)

    corners = [s for s in d.views[P]["snaps"] if s["kind"] == "vertex" and s["src"].startswith("edge:CornerShell")]

    def at(x, p):
        """平面の (x, p) にある躯体の端点（高さは問わない）。"""
        x = M(x)
        best = min(corners, key=lambda s: (s["w"][0] - x) ** 2 + (s["w"][2] + p) ** 2)
        if abs(best["w"][0] - x) + abs(best["w"][2] + p) > 1:
            raise SystemExit(f"端点がありません: ({x}, {p})（最も近いもの {best['w']}）")
        return best

    h = lambda a, b, off: d.dim(P, at(*a), at(*b), "h", off * S)
    v = lambda a, b, off: d.dim(P, at(*a), at(*b), "v", M(off) * S)
    W, D = U.W, U.D
    e = W - 100
    # 外形と、部屋の内法（北側・西側・東側）
    h((0, 10020), (W, 12300), D + 1100)
    h((1030, D - 180), (3650, D - 180), D + 500)
    h((5330, 12680), (W - 400, 12300), D + 500)
    v((U.SIDE, -U.BAL), (U.SIDE, D), -1100)
    for x, a, b in (
        (1030, 180, 2250),
        (1030, 2800, 4350),
        (180, 5100, 7420),
        (180, 7520, 9840),
        (1030, 12380, D - 180),
    ):
        v((x, a), (x, b), -500)
    for a, b in ((180, 2700), (2800, 6350), (6450, 7250), (7350, 8630), (8730, 10700)):
        v((e, a), (e, b), W + 900)
    # 室名と畳数
    for name, rects, _, (x, p), _ in U.ROOMS:
        area = sum((x1 - x0) * (p1 - p0) for x0, p0, x1, p1 in rects)
        big = area > 5.5e6
        d.note(P, name, M(x) * S, p * S, 3.5 if big else 2.5)
        if big:
            d.note(P, f"約 {area / U.TATAMI:.1f} 畳", M(x) * S, (p - 290) * S, 2.5)
    names = (("玄関", 4450, 11500), ("バルコニー", 4300, -1000), ("玄関先", 6250, 12600), ("MB", 4080, 13000))
    for text, x, p in names:
        d.note(P, text, M(x) * S, p * S, 2.5)
    for text, p in (("バルコニー", -1000), ("LD", 2000), ("廊下", 8000), ("玄関", 11500)):
        d.note(B, text, p * S, 1500 * S, 3.0)
    d.span(B, (3000, U.FL), (3000, U.CEIL), "v", 6500 * S)
    d.span(B, (0, 0), (0, U.STORY), "v", (-U.BAL - 500) * S)
    # 通り芯と方位
    for name, x in (("X1", M(W)), ("X2", M(U.SIDE))):
        d.axis(name, d.on(P, x, -2400), d.on(P, x, D + 1900))
    for name, p in (("Y1", 0), ("Y2", D)):
        d.axis(name, d.on(P, W + 1600, p), d.on(P, -1900, p))
    d.north(300, 545)
    for view, text, tip, to in (
        (K, "冷蔵庫", (1700, 4600), (500, 5750)), (K, "食器棚", (3100, 4750), (3900, 5750)), (K, "コンロ", (1740, 3100), (300, 1750)),
        (K, "シンク", (3095, 3130), (4100, 1750)), (K2, "浴槽", (6600, 10300), (7500, 11300)), (K2, "洗面台", (7200, 8000), (8000, 6900)),
        (K2, "洗濯機置き場", (5360, 8700), (4100, 7000)), (K2, "配管スペース", (5250, 9220), (4000, 11000)),
    ):  # fmt: skip
        d.leader(text, d.on(view, M(tip[0]), tip[1]), d.on(view, M(to[0]), to[1]))
    rows, total = [("室名", "面積（m²）", "畳数", "床")], 0
    floors = {"oak": "オーク", "tile": "タイル", "bathtile": "浴室用タイル"}
    for name, rects, color, *_ in U.ROOMS:
        area = sum((x1 - x0) * (p1 - p0) for x0, p0, x1, p1 in rects)
        total += area
        floor = "畳" if name == "和室" else floors[color]
        rows.append((name, f"{area / 1e6:.2f}", f"{area / U.TATAMI:.1f}", floor))
    rows.append(("合計", f"{total / 1e6:.2f}", f"{total / U.TATAMI:.1f}", ""))
    d.table(380, 565, "室内の面積（内法）", (50, 45, 35, 60), rows, header=True, dy=7.0)
    owned = sum((x1 - x0) * (p1 - p0) for x0, p0, x1, p1 in OWNED)
    side = U.SIDE * (4920 - 2200 + D - 10020)
    rows = [("専有面積（壁の芯々）", f"{owned / 1e6:.1f} m²"), ("バルコニー（南・横）", f"{(W - U.SIDE) * U.BAL / 1e6:.1f}・{side / 1e6:.1f} m²"),
            ("階高", f"{U.STORY}"), ("天井の高さ", f"{U.CEIL - U.FL}"), ("廊下の有効幅", "1000"), ("室内の建具の高さ", f"{U.HEAD - U.FL}")]  # fmt: skip
    d.table(620, 565, "概要", (70, 60), rows, dy=7.5)
    for vid, text in (
        (F, "南立面図"),
        (P, "平面図（床から 1.2 m で切断）"),
        (B, "玄関・廊下と LD を通る断面図"),
        (K, "台所"),
        (K2, "浴室・洗面所・トイレ"),
    ):
        d.caption(vid, text, 15 if vid == F else 18, 4.0)
    d.save(HERE, "Corner_drawing")


if __name__ == "__main__":
    main()
