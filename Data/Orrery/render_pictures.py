"""太陽系儀の絵を Blender で描く。python Data/Orrery/render_pictures.py（SHOTS=o1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

METAL = {
    "#d8a848": [1, 0.16],
    "#9c7433": [1, 0.26],
    "#cfd4db": [1, 0.18],
    "#5a3019": [0, 0.3, {"wood": 1, "coat": 1}],
    "#ffb627": [0.2, 0.3, {"emit": 2.2}],
    "#1c2c4e": [0, 0.25, {"coat": 1}],
    "#2f6fb5": [0, 0.15, {"coat": 1}],
    "#3553c4": [0, 0.15, {"coat": 1}],
    "#8fd0d4": [0, 0.15, {"coat": 1}],
    "#b5372a": [0, 0.1, {"coat": 1}],
}
STUDIO = dict(
    materials=METAL,
    default=[0, 0.3, {"coat": 0.8}],
    floor=0,
    floor_color="#4a3f38",
    sky="#4a4440",
    floor_rough=0.5,
    light=1.9,
)

render(
    HERE,
    [
        ("o1_hero", "Orrery_asm", dict(yaw=22, pitch=20, target=[0, 190, 0], dist=1720, size=[1500, 1300], **STUDIO)),
        ("o2_gears", "Orrery_asm", dict(yaw=20, pitch=14, target=[-25, 150, 0], dist=800, fstop=4.0, **STUDIO)),
        ("o3_planets", "Orrery_asm", dict(yaw=60, pitch=16, target=[110, 320, 10], dist=850, fstop=4.0, **STUDIO)),
    ],
)
