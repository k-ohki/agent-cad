"""住戸の画面を撮る。python Data/Unit/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_shell", "Shell", dict(yaw=-32, pitch=45, target=[3600, 600, -5000], dist=21000)),
        ("ui_drawing", "Unit_drawing", {}),
        ("ui_corner_drawing", "Corner_drawing", {}),
    ],
)
