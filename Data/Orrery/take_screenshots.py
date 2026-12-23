"""太陽系儀をアプリの画面で撮る。python Data/Orrery/take_screenshots.py（playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "Orrery_asm", dict(yaw=22, pitch=24, target=[0, 190, 0], dist=1300)),
        ("ui_saturn", "Saturn", dict(yaw=20, pitch=24, target=[110, 220, 0], dist=620)),
        ("ui_drawing", "Orrery_drawing", {}),
    ],
)
