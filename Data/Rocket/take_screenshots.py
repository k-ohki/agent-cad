"""ロケットの画面を撮る。python Data/Rocket/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "LaunchSite_asm", dict(yaw=32, pitch=10, target=[0, 33000, 0], dist=150000)),
        ("ui_ship", "Ship_asm", dict(yaw=205, pitch=12, target=[0, 37500, 0], dist=52000)),
        ("ui_drawing", "Rocket_drawing", {}),
        ("ui_pad_drawing", "Pad_drawing", {}),
    ],
)
