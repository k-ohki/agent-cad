"""スポーツカーの画面を撮る。python Data/SportsCar/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "Car_asm", dict(yaw=42, pitch=16, target=[0, 520, 0], dist=7600)),
        ("ui_body", "Body", dict(yaw=222, pitch=26, target=[0, 520, 0], dist=7600)),
        ("ui_wheel", "WheelF", dict(yaw=60, pitch=12, target=[0, 0, 0], dist=1900)),
        ("ui_drawing", "Car_drawing", {}),
    ],
)
