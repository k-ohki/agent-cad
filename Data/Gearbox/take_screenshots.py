"""遊星減速機の画面を撮る。python Data/Gearbox/take_screenshots.py（SHOTS=ui_section,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        (
            "ui_section",
            "Gearbox_asm",
            dict(yaw=52, pitch=24, target=[0, 0, -40], dist=720, section={"normal": [1, 0, 0], "offset": 0}),
        ),
        ("ui_carrier", "Carrier1", dict(yaw=35, pitch=22, target=[0, 0, -8], dist=260)),
        ("ui_drawing", "Gearbox_drawing", {}),
    ],
)
