"""マンションの画面を撮る。python Data/Mansion/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "Mansion_asm", dict(yaw=-32, pitch=14, target=[15200, 6500, -6000], dist=62000)),
        ("ui_drawing", "Mansion_drawing", {}),
    ],
)
