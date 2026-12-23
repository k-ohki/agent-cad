"""機関車をアプリの画面で撮る。python Data/Locomotive/take_screenshots.py（playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "Locomotive_asm", dict(yaw=38, pitch=16, target=[-80, 70, 0], dist=1500)),
        ("ui_boiler", "Boiler", dict(yaw=42, pitch=18, target=[50, 10, 0], dist=700)),
        ("ui_drawing", "Locomotive_drawing", {}),
    ],
)
