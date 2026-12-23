"""遊星減速機の組立図（A1・1:1）: 出力側の正面図、軸を通る断面図、歯のかみ合いの断面図、軸受の詳細図、部品表、諸元。

python Data/Gearbox/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_gearbox as G

SPEC = [
    ("減速比", f"{G.RATIO[0] * G.RATIO[1]:g}（{G.RATIO[0]:g} × {G.RATIO[1]:g}）"),
    ("モジュール・圧力角", f"{G.M:g}・20°"),
    ("内歯車の歯数", f"{G.RING}（2 段で共通）"),
    *((f"{k + 1} 段目 太陽・遊星", f"{s['sun']}・{s['planet']} × {s['count']}") for k, s in enumerate(G.STAGES)),
    ("モータ", "10 極 12 スロット"),
]
# 名前, 材質, 個数, 断面 A-A で指す所（左が出力側）
PARTS = [
    ("オイルシール", "NBR", 1, (-76, 35)), ("前ハウジング", "A6061", 1, (-68, 54)), ("深溝玉軸受 6012", "SUJ2", 2, (-48, 45)),
    ("内歯車（本体）", "SCM440", 1, (-24, 62)), ("遊星歯車（2 段目）", "SCM415", 4, (-12, 48)), ("遊星キャリア（1 段目）", "S45C", 1, (8, 30)),
    ("遊星歯車（1 段目）", "SCM415", 3, (22, 32)), ("入力太陽歯車", "SCM415", 1, (50, 8)), ("アダプタ", "A6061", 1, (55, 45)),
    ("深溝玉軸受 6003", "SUJ2", 2, (72, 14)), ("巻線", "Cu", 12, (92, 31)), ("ステータ", "電磁鋼板", 1, (118, 30)),
    ("モータケース", "A6061", 1, (165, 42)), ("リアカバー", "ADC12", 1, (212, 30)), ("ロータ", "S45C", 1, (130, -4)),
    ("出力軸", "SCM440", 1, (-110, 6)),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Gearbox_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:1", "遊星減速機 組立図")
    d.sheet(number="GB-020-00", material="部品表による", author="AgentCAD")
    # 軸・歯車・玉軸受のころがり部は切らずに描く（機械製図の決まり）
    shafts = [n for n in d.call("doc.state")["components"] if n.startswith(("Rotor", "InputSun", "OutputShaft"))]
    F = d.view("front")
    d.move(F, x=125, y=450)
    A = d.view(parent=F, side="right", section={"line": [[0, -92], [0, 95]], "uncut": shafts, "hatch": 2.2})
    d.move(A, x=430)
    B = d.view(parent=A, side="right", section={"line": [[22.5, -77], [22.5, 86]], "hatch": 2.2})
    d.move(B, x=738)
    d.view(parent=A, detail={"center": [-54.5, 38.5], "r": 24}, x=272, y=195)
    I = d.view("iso", 470, 185, scale=[1, 1.5])
    # 中心線
    d.line(d.on(A, -138, 0), d.on(A, 222, 0), style="center")
    for v in (F, B):
        d.line(d.on(v, -87, 0), d.on(v, 87, 0), style="center")
        d.line(d.on(v, 0, -87), d.on(v, 0, 87), style="center")
    d.circle(d.on(F, 0, 0), 73, "center")
    # 主な寸法
    d.dim(A, dict(z=130, y=0), dict(z=80, y=0), "h", -100)
    d.dim(A, dict(z=130, y=0), dict(z=52, y=0), "h", -112, tolerance=[0.1, -0.1])
    d.dim(A, dict(z=52, y=0), dict(z=-214), "h", -112)
    d.dia(F, (0, 0), 80, (84, 78))
    d.dia(F, (0, 0), 55, (-78, 84), suffix=" h7")
    d.dia(F, (0, 0), 16, (52, -100), suffix=" k6", tolerance=[0.018, 0.002])
    d.dia(F, (0, 73), 3.4, (30, 104), prefix="8×")
    d.dim(F, dict(x=0, y=73), dict(x=0, y=-73), "v", -92, prefix="PCD ")
    # 部品番号
    top = [p for p in PARTS if p[0] not in ("ロータ", "出力軸")]
    for i, p in enumerate(top):
        d.balloon(PARTS.index(p) + 1, d.on(A, *p[3]), d.on(A, -96 + 24 * i, 112))
    d.balloon(15, d.on(A, 130, -4), d.on(A, 150, -78))
    d.balloon(16, d.on(A, -110, 6), d.on(A, -120, 45))
    d.table(25, 300, "主要諸元", (58, 62), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, _) in enumerate(PARTS))]
    d.table(651, 190, "部品表", (18, 82, 56, 24), rows, header=True)
    d.write(
        "注記\n1. はめあいの指示が無い所の公差は JIS B 0405-m とする。\n2. 組み立てのとき、歯面と軸受にグリースを塗ること。\n3. 組み立てたあと、出力軸が手でなめらかに回ること。",
        25, 200, 3.2,
    )  # fmt: skip
    for v, text, gap in ((F, "正面図（出力側）", 34), (I, "等角投影図", 14)):
        d.caption(v, text, gap)
    d.save(HERE, "Gearbox_drawing")


if __name__ == "__main__":
    main()
