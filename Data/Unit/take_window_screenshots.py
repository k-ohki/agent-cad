"""4LDK の家具の配置・ソファ・平面詳細図を、1 つのウィンドウに並べて撮る。python Data/Unit/take_window_screenshots.py（playwright が要る）

先に build_layout.py。CAD データは保存しない。ブラウザを選ぶときは、環境変数 CHROME に実行ファイルの場所を入れる。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import Desk


def main():
    with Desk(HERE, {
        "Layout_asm": [0, 0, 0.5, 0.6],
        "CornerSofa": [0, 0.6, 0.5, 0.4],
        "Corner_drawing": [0.5, 0, 0.5, 1],
    }) as desk:  # fmt: skip
        desk.look(
            "Layout_asm",
            yaw=-12,
            pitch=48,
            target=[4300, 300, -1900],
            dist=9800,
            section={"normal": [0, 0, 1], "offset": -190},
        )
        desk.sheet("Corner_drawing", 30, 130, 290, 570)  # 平面図
        desk.front("Layout_asm")
        desk.shot("ui_windows")


if __name__ == "__main__":
    main()
