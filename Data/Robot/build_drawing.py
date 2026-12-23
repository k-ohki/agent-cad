"""人型ロボットの外形図（A1・1:4）: 正面図、右から見た図、背面図、手の詳細図、部品表、関節の一覧。

python Data/Robot/build_drawing.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

import build_robot as B

JOINTS = [
    ("関節", "動き", "軸の数"), ("首・腰", "ひねり", "各 1"), ("肩", "前後・開き", "2 × 2"), ("ひじ", "曲げ", "1 × 2"),
    ("手首", "ひねり", "1 × 2"), ("股・ひざ・足首", "曲げ", "3 × 2"), ("合計（合致で動く軸）", "", "16"),
]  # fmt: skip
# 名前, 材質, 個数, 右から見た図で指す所, 番号の位置（モデルの mm。左が前）
PARTS = [
    ("頭", "ABS・PC", 1, (60, 1450), (230, 1530)), ("胴", "A6061・ABS", 1, (90, 1300), (230, 1400)),
    ("肩", "A6061", 2, (-75, 1290), (-240, 1390)), ("上腕", "CFRP", 2, (40, 1130), (240, 1220)),
    ("前腕", "CFRP", 2, (90, 960), (250, 1040)), ("手", "A7075", 2, (45, 750), (250, 830)),
    ("骨盤", "A6061", 1, (-50, 850), (-250, 850)), ("太もも", "CFRP", 2, (90, 600), (260, 640)),
    ("すね", "CFRP", 2, (180, 350), (330, 470)), ("足", "A6061・ゴム", 2, (395, 110), (460, 260)),
]  # fmt: skip


def main():
    api = new_api()
    asm = api.call("doc.open", {"path": os.path.join(HERE, "Robot_asm.usda")})["doc"]
    d = Drawing(api, asm, "A1", "1:4", "人型ロボット 外形図")
    d.sheet(number="HR-160-00", material="部品表による", author="AgentCAD")
    F = d.view("front")
    d.move(F, x=135, y=370)
    R = d.view(parent=F, side="right")
    d.move(R, x=390)
    N = d.view("back")
    d.move(N, x=670, y=370)
    hip, _ = B.toe_off()
    # 高さ: 床（前足の裏）から股の軸・腰の回転面・首の付け根・頭の上まで
    left = d.views[R]["bbox"][0]
    for k, y in enumerate((hip, hip + B.WAIST, hip + B.WAIST + B.NECK)):
        d.dim(R, dict(y=0), dict(y=y, z=0), "v", left - 12 - 10 * k)
    top = round(d.views[R]["bbox"][3] * 4)
    d.span(R, (0, 0), (0, top), "v", left - 42)
    b = d.views[F]["bbox"]
    d.span(F, (round(b[0] * 4), 1070), (round(b[2] * 4), 760), "h", 406)
    # 床と中心線
    y = d.on(F, 0, 0)[1]
    d.line((30, y), (790, y))
    d.write("床", 792, y - 1.5, 3.5)
    for v in (F, N):
        d.line(d.on(v, 0, -14), d.on(v, 0, top + 30), style="center")
    hand = next(c for c in api.call("doc.state", doc=asm, mesh=False)["components"] if c["id"].startswith("HandR"))
    x, y, _ = hand["position"]
    d.view(parent=F, detail={"center": [x, y], "r": 110}, x=215, y=88)
    for i, (_, _, _, tip, at) in enumerate(PARTS):
        d.balloon(i + 1, d.on(R, *tip), d.on(R, *at))
    d.table(345, 125, "関節（回転の自由度）", (62, 50, 36), JOINTS, header=True)
    rows = [("番号", "名称", "材質", "個数"), *((i + 1, n, m, c) for i, (n, m, c, *_) in enumerate(PARTS))]
    d.table(611, 138, "部品表", (18, 80, 82, 40), rows, header=True)
    for v, text in ((F, "正面図"), (R, "右から見た図"), (N, "背面図")):
        d.caption(v, text, 10)
    d.save(HERE, "Robot_drawing")


if __name__ == "__main__":
    main()
