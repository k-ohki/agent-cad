"""戦闘機の画面を撮る。python Data/FighterJet/take_screenshots.py（SHOTS=ui_assembly,… で一部だけ。playwright が要る）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import shoot

shoot(
    HERE,
    [
        ("ui_assembly", "Jet_asm", dict(yaw=42, pitch=22, target=[0, 0, 600], dist=26000)),
        ("ui_body", "Body", dict(yaw=36, pitch=34, target=[0, 0, 600], dist=26000)),
        ("ui_drawing", "Jet_drawing", {}),
    ],
)
