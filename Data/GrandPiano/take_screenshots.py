"""グランドピアノの画面を撮る。python Data/GrandPiano/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "GrandPiano_asm", dict(yaw=32, pitch=22, target=[0, 850, -900], dist=6200)),
        ("ui_plate", "Plate", dict(yaw=14, pitch=52, target=[0, 880, -1330], dist=5000)),
        ("ui_action", "Action_asm", dict(yaw=58, pitch=16, target=[-130, 840, -450], dist=1100)),
        ("ui_drawing", "GrandPiano_drawing", {}),
    ],
)
