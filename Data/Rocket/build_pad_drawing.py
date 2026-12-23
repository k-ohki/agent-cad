"""発射台の図面（A1・1:150）: 正面図、ロケットの中心で切った断面図、平面図、発射架台の詳細図（1:75）、部品表、主要諸元。
立てたロケットの輪郭は、想像線で描く。

python Data/Rocket/build_pad_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_rocket as R

ROOF = R.SLAB + R.BAY * R.BAYS  # 塔の屋上の床の下
TIP = ROOF + 13200  # 避雷針の先
HATCH = R.LIFT + R.HATCH
EDGE = 13500
SPEC = [
    ("敷地", f"{2 * EDGE / 1000:g} m × {2 * EDGE / 1000:g} m"),
    ("整備塔", f"{R.BAYS} 層・階高 {R.BAY / 1000:g} m"),
    ("避雷針の先まで", f"{TIP / 1000:g} m"),
    ("発射架台の高さ", f"{R.TABLE / 1000:g} m"),
    ("機体の固定", "押さえの爪 4"),
    ("炎の逃がし", "偏向板で 2 方向"),
]
# 名前, 材質, 個数, 正面図で指す所, 番号の位置（モデルの mm）
PARTS = [
    ("コンクリートの床", "鉄筋コンクリート", 1, (-12600, 150), (-14500, -3000)),
    ("発射架台・偏向板", "SM490・コンクリート", 1, (4000, 5800), (7000, 13500)),
    ("整備塔（1 階分）", "SM490", 14, (-10650, 30000), (-14500, 31500)),
    ("昇降機・クレーン・避雷針", "SM490", 1, (-3500, ROOF + 4600), (1500, ROOF + 8500)),
    ("乗り込みの通路", "A5083", 1, (-4800, 45200), (5500, 48500)),
    ("供給の腕", "SM490", 2, (-4500, 35900), (5500, 34000)),
    ("液体酸素のタンク", "SUS304", 1, (6800, 7000), (5400, 18500)),
    ("液体メタンのタンク", "SUS304", 1, (11300, 7000), (14500, 16500)),
    ("水のタンク", "SS400", 1, (10400, 9900), (11000, 19500)),
    ("管", "SUS304", 1, None, None),
    ("照明の柱", "STK400", 4, (12900, 9700), (14750, 11200)),
]


def rocket(d, v, flaps):
    """立てたロケットの輪郭（想像線）。flaps = フラップが横に見える向き。"""
    lift = R.LIFT
    ys = [R.NOSE0 + R.NOSE_L * k / 14 for k in range(15)]
    side = [(R.R, 1000), (R.R, 25500), (R.R, R.NOSE0), *[(R.nose(y), y) for y in ys]]
    outline = [*side, *[(-x, y) for x, y in side[::-1]]]
    d.line(*[d.on(v, x, y + lift) for x, y in outline], style="phantom", closed=True)
    d.line(d.on(v, -R.R, R.STAGE + lift), d.on(v, R.R, R.STAGE + lift), style="phantom")
    for s in (1, -1) if flaps else ():
        for shape in (R.AFT, R.FORE):
            d.line(*[d.on(v, s * (x + (120 if i in (0, len(shape) - 1) else 0)), y + lift) for i, (x, y) in enumerate(shape)], style="phantom")  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Pad_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:150", "発射台 全体図")
    d.sheet(number="RK-02-00", material="部品表による", author="AgentCAD")
    F = d.view("front")
    d.move(F, x=170, y=302)
    S = d.view(parent=F, side="right", section={"line": [[0, -1500], [0, TIP + 1500]], "hatch": 1.6})
    d.move(S, x=390)
    P = d.view("top", x=578, y=466)
    K = d.view(parent=S, detail={"center": [0, 4300], "r": 6400}, scale=[1, 75])
    d.move(K, x=578, y=226)
    rocket(d, F, False)
    rocket(d, S, True)
    d.circle(d.on(P, 0, 0), R.R / 150, style="phantom")
    d.line(d.on(P, -EDGE - 900, 0), d.on(P, EDGE + 900, 0), style="center")
    d.line(d.on(P, 0, -EDGE - 900), d.on(P, 0, EDGE + 900), style="center")
    # 寸法（用紙の mm はビューの原点から）
    d.span(F, (-EDGE, 0), (-EDGE, TIP), "v", -126)
    d.span(F, (-EDGE, 0), (-EDGE, ROOF), "v", -118)
    d.span(F, (EDGE, 0), (EDGE, HATCH), "v", 108)
    d.span(F, (EDGE, 0), (EDGE, R.TABLE), "v", 100)
    d.span(F, (-EDGE, 0), (EDGE, 0), "h", -24)
    d.span(F, (R.TOWER_X, 0), (0, 0), "h", -9)
    d.span(P, (-EDGE, -EDGE), (-EDGE, EDGE), "v", -97)
    for i, (*_, tip, at) in enumerate(PARTS):
        if tip:
            d.balloon(i + 1, d.on(F, *tip), d.on(F, *at))
    d.balloon(10, d.on(P, 5600, 6650), d.on(P, 4600, 15200))
    d.leader("炎の偏向板", d.on(K, 700, 2300), (650, 140), 3.0)
    d.leader("機体を押さえる爪", d.on(K, 2600, 7100), (642, 318), 3.0)
    d.leader("ロケット（想像線）", d.on(S, 2100, 21000 + R.LIFT), d.on(S, 8500, 21500 + R.LIFT), 3.0)
    for v, text, gap in (
        (F, "正面図", 32),
        (S, "ロケットの中心で切った断面図", 32),
        (P, "平面図", 14),
        (K, "発射架台の詳細図", 18),
    ):
        d.caption(v, text, gap)
    d.table(696, 540, "主要諸元", (45, 85), SPEC)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(690, 455, "部品表", (13, 57, 50, 14), rows, header=True)
    d.save(HERE, "Pad_drawing")


if __name__ == "__main__":
    main()
