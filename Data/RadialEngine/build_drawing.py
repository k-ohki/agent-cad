"""星型エンジンの組立図（A1・1:2）: 正面図、クランク軸を通る断面図、等角投影図、部品表、主要諸元。

python Data/RadialEngine/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_engine as E

SPEC = [
    ("気筒の配置", f"星型 {E.N} 気筒（{E.STEP:g}° おき）"),
    ("内径 × 行程", f"68 × {2 * E.THROW:g}"),
    ("総排気量", f"{math.pi * 3.4**2 * 2 * E.THROW / 10 * E.N / 1000:.2f} L"),
    ("親コンロッドの長さ", f"{E.ROD:g}"),
    ("プロペラ", "3 枚 Ø840"),
]
# 名前, 材質, 個数, 断面 A-A で指す所, 番号の位置（モデルの mm。左が前）
PARTS = [
    ("羽根", "積層材", 3, (-160, 330), (-250, 330)), ("ハブ・スピナー", "A2024", 1, (-190, 25), (-290, 110)),
    ("クランク軸", "SNCM439", 1, (-105, 0), (-290, -60)), ("クランクケース", "AC4C", 1, (-45, 100), (-290, 200)),
    ("シリンダー", "SCM435・AC8A", 9, (45, 165), (190, 200)), ("ピストン", "AC8A", 9, (-16, 188), (190, 150)),
    ("親コンロッド", "SNCM439", 1, (0, 80), (190, 100)), ("子コンロッド", "SNCM439", 8, (0, -75), (-290, -130)),
    ("吸排気管・点火の線", "SUS304", 9, (100, 235), (190, 270)), ("排気の集合管", "SUS304", 1, (105, -140), (260, -140)),
    ("飾り台", "SS400", 1, (178, -300), (260, -300)),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Engine_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:2", "星型エンジン 組立図")
    d.sheet(number="RE-09-00", material="部品表による", author="AgentCAD")
    # 軸・棒・羽根は切らずに描く（機械製図の決まり）
    whole = ("Crankshaft", "MasterRod", "LinkRod", "Blade", "Hub", "Stand", "Pipes")
    uncut = [n for n in d.call("doc.state")["components"] if n.startswith(whole)]
    F = d.view("front")
    d.move(F, x=212, y=320)
    S = d.view(parent=F, side="right", section={"line": [[0, -505], [0, 420]], "uncut": uncut, "hatch": 2.0})
    d.move(S, x=510)
    I = d.view("iso", 742, 462, scale=[1, 5])
    # 中心線
    d.line(d.on(F, -425, 0), d.on(F, 300, 0), style="center")
    d.line(d.on(S, -262, 0), d.on(S, 215, 0), style="center")
    d.dia(F, (0, 0), 55, [-170, 150], "Crankcase")
    base = lambda x: d.snap(F, ("vertex",), x=x, y=-474, z=70)
    d.dim(F, base(-190), base(190), "h", -262)
    d.span(F, (-190, -500), (0, 0), "v", -208)
    d.span(S, (-246, 0), (126, 60), "h", 212)
    for i, (_, _, _, tip, at) in enumerate(PARTS):
        d.balloon(i + 1, d.on(S, *tip), d.on(S, *at))
    for v, text, gap in ((F, "正面図", 24), (I, "等角投影図", 14)):
        d.caption(v, text, gap)
    d.table(661, 330, "主要諸元", (68, 72), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(661, 160, "部品表", (18, 72, 58, 22), rows, header=True)
    d.save(HERE, "Engine_drawing")


if __name__ == "__main__":
    main()
