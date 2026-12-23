"""懐中時計をアプリの画面で撮る。python Data/PocketWatch/take_screenshots.py（playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_movement", "Watch_movement", dict(yaw=24, pitch=30, target=[0, 0, 0], dist=780)),
        ("ui_balance", "Balance", dict(yaw=24, pitch=34, target=[0, 0, 5], dist=280)),
        ("ui_drawing", "Watch_drawing", {}),
    ],
)
