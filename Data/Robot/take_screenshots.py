"""ロボットの画面を撮る。python Data/Robot/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "Robot_asm", dict(yaw=-32, pitch=12, target=[0, 800, 0], dist=3600)),
        ("ui_torso", "Torso", dict(yaw=-32, pitch=16, target=[0, 200, 0], dist=1100)),
        ("ui_drawing", "Robot_drawing", {}),
    ],
)
