"""機関車の絵を Blender で描く。python Data/Locomotive/render_pictures.py（SHOTS=l1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

METAL = {
    "#1f4a38": [0, 0.22, {"coat": 1}],
    "#202328": [0, 0.35, {"coat": 0.5}],
    "#33373d": [0.3, 0.45],
    "#dba93f": [1, 0.16],
    "#b8683c": [1, 0.18],
    "#cfd4db": [1, 0.22],
    "#a8281f": [0, 0.25, {"coat": 1}],
    "#e9d9a8": [0, 0.4],
    "#6b3f22": [0, 0.35, {"wood": 1, "coat": 0.7}],
    "#8a8478": [0, 0.95, {"gravel": 1}],
    "#4d3a2b": [0, 0.8],
    "#15171a": [0, 0.3],
    "#ffe9b0": [0, 0.2, {"emit": 4}],
}
STUDIO = dict(materials=METAL, floor=-46, floor_color="#a9a59b", sky="#8b8f96", bevel=0.3, floor_rough=0.5, light=1.2)

render(
    HERE,
    [
        (
            "l1_hero",
            "Locomotive_asm",
            dict(yaw=40, pitch=13, target=[-55, 72, 0], dist=1750, size=[1800, 1000], **STUDIO),
        ),
        (
            "l2_running_gear",
            "Locomotive_asm",
            dict(yaw=24, pitch=8, target=[70, 66, 60], dist=640, fstop=4.0, **STUDIO),
        ),
        (
            "l3_front",
            "Locomotive_asm",
            dict(yaw=72, pitch=12, target=[150, 100, 0], dist=900, size=[1300, 1300], **STUDIO),
        ),
        ("l4_cab", "Locomotive_asm", dict(yaw=-38, pitch=20, target=[-250, 100, 0], dist=1000, **STUDIO)),
    ],
)
