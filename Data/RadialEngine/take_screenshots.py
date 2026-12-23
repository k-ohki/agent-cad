"""エンジンをアプリの画面で撮る。python Data/RadialEngine/take_screenshots.py（playwright が要る）"""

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
            "Engine_core",
            dict(yaw=20, pitch=14, target=[0, 0, 0], dist=1150, section={"normal": [0, 0, 1], "offset": 0}),
        ),
        ("ui_cylinder", "Cylinder", dict(yaw=35, pitch=18, target=[0, 190, 10], dist=480)),
        ("ui_drawing", "Engine_drawing", {}),
    ],
)
