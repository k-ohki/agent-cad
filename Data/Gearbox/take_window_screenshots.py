"""アセンブリ・部品・図面を 1 つのウィンドウに並べ、部品の寸法を変えて、アセンブリと図面に反映するところを、実際にマウスとキーで操作して撮る。

python Data/Gearbox/take_window_screenshots.py（playwright が要る）
CAD データは保存しない。ブラウザを選ぶときは、環境変数 CHROME に実行ファイルの場所を入れる。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import Desk

COVER = 32, 52  # 後ろの覆いの長さ（変数 cover）: 元の値と、変えたあと
LENGTH = 266  # 組立図の、取り付け面から後ろの端まで


def lengths(desk):
    return [d["text"] for d in desk.api.call("doc.state", {"doc": desk.docs["Gearbox_drawing"]})["dims"]]


def main():
    with Desk(HERE, {
        "Gearbox_asm": [0, 0, 0.46, 0.56],
        "RearCover": [0, 0.56, 0.46, 0.44],
        "Gearbox_drawing": [0.46, 0, 0.54, 1],
    }) as desk:  # fmt: skip
        desk.look(
            "Gearbox_asm", yaw=52, pitch=24, target=[0, 0, -48], dist=620, section={"normal": [1, 0, 0], "offset": 0}
        )
        desk.look("RearCover", yaw=140, pitch=24, target=[0, 14, -200], dist=330)
        desk.sheet("Gearbox_drawing", 270, 315, 672, 590)  # 断面 A-A
        desk.front("RearCover")
        assert str(LENGTH) in lengths(desk)
        desk.shot("ui_windows")

        cell = desk.inner("RearCover").locator("#vars input").first
        assert cell.input_value() == str(COVER[0])
        cell.fill(str(COVER[1]))
        cell.press("Enter")
        desk.wait(1.5)
        desk.front("Gearbox_asm")  # 戻ると、更新するか聞かれる
        ask = desk.inner("Gearbox_asm").locator(".modal")
        ask.wait_for()
        desk.shot("ui_windows_ask")
        ask.locator("[data-answer=always]").click()
        desk.wait(1)
        desk.front("Gearbox_drawing")
        desk.wait(2)
        now = lengths(desk)
        assert str(LENGTH + COVER[1] - COVER[0]) in now and str(LENGTH) not in now, now
        desk.shot("ui_windows_updated")


if __name__ == "__main__":
    main()
