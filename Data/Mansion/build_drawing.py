"""マンションの一般図（A1・1:100）: 南の立面図、3 階を床から 1.2 m で切った平面図（通り芯つき）、階段を通る断面図、北の立面図と概要。

python Data/Mansion/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_mansion as M

S = 1 / 100
CUT = 2 * M.STORY + 1200  # 3 階の床から 1.2 m
FURNITURE = ("Kitchen", "Living", "Japanese", "Bedrooms", "Curtains", "Wet")


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Building_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:100", "マンション 一般図")
    d.sheet(number="A-01", material="RC 造", author="AgentCAD")
    uncut = [n for n in d.call("doc.state")["components"] if n.startswith(FURNITURE)]
    F = d.view("front")
    d.move(F, x=228, y=125)
    P = d.view(
        parent=F, side="up", section={"line": [[M.WEST - 900, CUT], [M.CORE + 800, CUT]], "uncut": uncut, "hatch": 0.8}
    )
    d.move(P, y=368)
    x = M.EAST + M.STAIR_W - M.WIDE / 2  # 上り 2 本目の段の中ほど
    B = d.view(parent=F, side="right", section={"line": [[x, -900], [x, M.TOP + 4200]], "uncut": uncut, "hatch": 0.8})
    d.move(B, x=542)
    N = d.view("back", x=644, y=485, scale=[1, 125])

    ends = [s for s in d.views[P]["snaps"] if s["kind"] == "vertex"]

    def at(x, p):
        best = min(ends, key=lambda s: (s["w"][0] - x) ** 2 + (s["w"][2] + p) ** 2)
        if abs(best["w"][0] - x) + abs(best["w"][2] + p) > 5:
            raise SystemExit(f"端点がありません: ({x}, {p})（最も近いもの {best['w']}）")
        return best

    for k in range(M.UNITS):
        d.dim(P, at(k * M.W, M.U.D), at((k + 1) * M.W, M.U.D), "h", (M.P1 + 900) * S)
    d.dim(P, at(0, M.U.D), at(M.LEN, M.U.D), "h", (M.P1 + 1800) * S)
    d.dim(P, at(0, 0), at(0, M.U.D), "v", (M.WEND - 900) * S)
    # 通り芯（柱・壁の基準の線）
    for k in range(M.UNITS + 1):
        d.axis(f"X{k + 1}", d.on(P, k * M.W, -2600), d.on(P, k * M.W, 19200))
    for k, p in enumerate((0, M.U.D)):
        d.axis(f"Y{k + 1}", d.on(P, M.CORE + 800, p), d.on(P, M.WEND - 1700, p))
    for k in range(M.UNITS):
        d.note(P, f"{301 + k} 号室", (k * M.W + (3500 if k % 2 == 0 else 3700)) * S, 8750 * S, 3.0)
    for text, x, p in (
        ("外廊下", 14400, 12800), ("避難階段", M.WEST / 2, 12800), ("階段", M.EAST + 1250, 12800), ("EV", (M.EV0 + M.EV1) / 2, 10000),
    ):  # fmt: skip
        d.note(P, text, x * S, p * S, 2.5)
    # 立面図・断面図の高さ
    levels = [("GL", M.GROUND), *((f"{k + 1}FL", k * M.STORY) for k in range(M.FLOORS)), ("RFL", M.TOP)]
    for v, u in ((F, M.WEND - 200), (B, -2400)):
        for name, y in levels:
            d.line(d.on(v, u - 500, y), d.on(v, u, y))
            low = 1.8 if name == "GL" else -0.9
            d.write(name, *np.subtract(d.on(v, u - 650, y), (0, low)).tolist(), 2.5, "right")
    for k in range(M.FLOORS):
        d.span(B, (12000, k * M.STORY), (12000, (k + 1) * M.STORY), "v", 190)
    d.span(B, (12000, 0), (12000, M.TOP), "v", 199)
    for text, tip, to in (
        ("外廊下", (12900, 9200), (16200, 10600)), ("踊り場", (9000, 7380), (5200, 8300)), ("避難用でもある屋内階段", (10700, 5100), (4100, 6000)),
        ("エントランス", (15100, 1500), (17000, 4800)),
    ):  # fmt: skip
        d.leader(text, d.on(B, *tip), d.on(B, *to), 3.0)
    d.north(475, 400)
    rows = [
        ("構造・階数", "鉄筋コンクリート造 5 階建て"), ("戸数", f"{M.UNITS * M.FLOORS} 戸（3LDK）"), ("階高", f"{M.STORY}"),
        ("階段の蹴上・踏面", f"{M.STORY / (2 * M.RISERS):.1f}・{M.TREAD}"), ("階段の幅・踊り場", f"{M.WIDE}・{M.REST}"),
        ("避難", "各階から 2 方向（東の階段・西の避難階段）"),
    ]  # fmt: skip
    d.table(520, 350, "概要", (55, 120), rows)
    for vid, text in ((F, "南立面図"), (N, "北立面図")):
        d.caption(vid, text, 16, 4.5)
    for vid, text in ((P, "3 階平面図（床から 1.2 m で切断）"), (B, "階段を通る断面図")):
        d.caption(vid, text, 18, 4.0)
    d.save(HERE, "Mansion_drawing")


if __name__ == "__main__":
    main()
