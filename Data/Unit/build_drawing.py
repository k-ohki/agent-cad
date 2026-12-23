"""住戸（3LDK）の図面（A1・1:40）: 南の立面図、床から 1.2 m で水平に切った平面図、LDK と水回りを通る断面図、キッチンと水回りの詳細図、面積の表。

python Data/Unit/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_unit as U

S = 1 / 40
CUT = 1200  # 平面図の切る高さ
#: 切らずに描く部品（家具・住設は上から見た形で描く）
FURNITURE = ("Kitchen", "Living", "Japanese", "Bedrooms", "Curtains", "Wet")


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Unit_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:40", "住戸 3LDK 平面詳細図")
    d.sheet(number="A-11", material="RC 造", author="AgentCAD")
    uncut = [n for n in d.call("doc.state")["components"] if n.startswith(FURNITURE)]
    F = d.view("front")
    d.move(F, x=165, y=75)
    P = d.view(parent=F, side="up", section={"line": [[-300, CUT], [U.W + 300, CUT]], "uncut": uncut, "hatch": 1.0})
    d.move(P, y=352)
    B = d.view(
        parent=F, side="right", section={"line": [[3500, -350], [3500, U.STORY + 250]], "uncut": uncut, "hatch": 1.0}
    )
    d.move(B, x=480)
    K = d.view(parent=P, detail={"center": [5600, 5050], "r": 1750}, x=715, y=250)
    K2 = d.view(parent=P, detail={"center": [1500, 6300], "r": 1500}, x=470, y=250)

    corners = [s for s in d.views[P]["snaps"] if s["kind"] == "vertex" and s["src"].startswith("edge:Shell")]

    def at(x, p):
        """平面の (x, p) にある躯体の端点（高さは問わない）。"""
        best = min(corners, key=lambda s: (s["w"][0] - x) ** 2 + (s["w"][2] + p) ** 2)
        if abs(best["w"][0] - x) + abs(best["w"][2] + p) > 1:
            raise SystemExit(f"端点がありません: ({x}, {p})（最も近いもの {best['w']}）")
        return best

    h = lambda a, b, p, off: d.dim(P, at(a, p), at(b, p), "h", off * S)
    v = lambda a, b, x, off: d.dim(P, at(x, a), at(x, b), "v", off * S)
    W, D = U.W, U.D
    # 外形と、部屋の内法（北側・西側・東側・南側）
    h(0, W, D, D + 1000)
    v(0, D, W, W + 1100)
    for a, b, p in ((100, 2900, D - 180), (3000, 4800, D), (4900, W - 100, D - 180)):
        h(a, b, p, D + 500)
    for a, b in ((180, 4400), (4500, 5200), (5300, 7300), (7400, 8000), (8100, D - 180)):
        v(a, b, 100, -500)
    for a, b in ((180, 6200), (6300, 7200), (7300, 8200), (8300, D - 180)):
        v(a, b, W - 100, W + 550)
    # 室名と畳数
    for name, rects, _, (x, p), _ in U.ROOMS:
        area = sum((x1 - x0) * (p1 - p0) for x0, p0, x1, p1 in rects)
        big = area > 7e6
        d.note(P, name, x * S, p * S, 4.0 if big else 2.5)
        if big:
            d.note(P, f"約 {area / U.TATAMI:.1f} 畳", x * S, (p - 260) * S, 2.5)
    for text, x, p in (("玄関", 3650, 10700), ("バルコニー", 3700, -1000)):
        d.note(P, text, x * S, p * S, 3.0)
    # 断面図の室名
    for text, p in (("バルコニー", -1000), ("LDK", 2600), ("廊下", 8000), ("玄関", 10700)):
        d.note(B, text, p * S, 1500 * S, 3.0)
    d.span(B, (3000, U.FL), (3000, U.CEIL), "v", 3000 * S)
    d.span(B, (0, 0), (0, U.STORY), "v", (-U.BAL - 500) * S)
    # 通り芯と方位
    for name, x in (("X1", 0), ("X2", W)):
        d.axis(name, d.on(P, x, -2300), d.on(P, x, D + 1700))
    for name, p in (("Y1", 0), ("Y2", D)):
        d.axis(name, d.on(P, W + 1500, p), d.on(P, -1300, p))
    d.north(300, 545)
    for view, text, tip, at_ in (
        (K, "冷蔵庫", (4575, 5900), (3850, 6950)), (K, "作業台", (5700, 6000), (7000, 6950)), (K, "シンク", (5450, 4400), (4000, 3150)),
        (K, "コンロ", (6590, 4430), (7300, 3150)), (K2, "浴槽", (450, 6300), (-300, 7650)), (K2, "洗面台", (2150, 7050), (2750, 7850)),
        (K2, "洗濯機置き場", (2150, 5600), (3000, 4750)),
    ):  # fmt: skip
        d.leader(text, d.on(view, *tip), d.on(view, *at_))
    rows, total = [("室名", "面積（m²）", "畳数", "床")], 0
    floors = {"oak": "オーク", "tile": "タイル", "bathtile": "浴室用タイル"}
    for name, rects, color, *_ in U.ROOMS:
        area = sum((x1 - x0) * (p1 - p0) for x0, p0, x1, p1 in rects)
        total += area
        rows.append(
            (name, f"{area / 1e6:.2f}", f"{area / U.TATAMI:.1f}", "縁なし畳" if name == "和室" else floors[color])
        )
    rows.append(("合計", f"{total / 1e6:.2f}", f"{total / U.TATAMI:.1f}", ""))
    d.table(380, 560, "室内の面積（内法）", (50, 45, 35, 60), rows, header=True, dy=7.5)
    rows = [("専有面積（壁の芯々）", f"{W * D / 1e6:.1f} m²"), ("バルコニー", f"{W * U.BAL / 1e6:.1f} m²"),
            ("階高", f"{U.STORY}"), ("天井の高さ", f"{U.CEIL - U.FL}"), ("廊下の有効幅", "1100"), ("室内の建具の高さ", f"{U.HEAD - U.FL}")]  # fmt: skip
    d.table(620, 560, "概要", (70, 60), rows, dy=7.5)
    for vid, text in (
        (F, "南立面図"),
        (P, "平面図（床から 1.2 m で切断）"),
        (B, "廊下と LDK を通る断面図"),
        (K, "キッチン・食品庫"),
        (K2, "浴室・洗面所"),
    ):
        d.caption(vid, text, 15 if vid == F else 18, 4.0)
    d.save(HERE, "Unit_drawing")


if __name__ == "__main__":
    main()
