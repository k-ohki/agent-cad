"""懐中時計の絵を Blender で描く。python Data/PocketWatch/render_pictures.py（SHOTS=w1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

METAL = {
    "#e0b04c": [1, 0.22],
    "#d89a72": [1, 0.2],
    "#d4d9e0": [1, 0.16],
    "#4a5260": [1, 0.3],
    "#8b93a0": [1, 0.42],
    "#dfe3e8": [1, 0.3],
    "#2446b8": [1, 0.18],
    "#d1173f": [0, 0.08, {"glass": 0.55, "ior": 1.76}],
    "#3a5fd0": [1, 0.25],
    "#e8c27a": [1, 0.12],
    "#f4f1e8": [0, 0.3, {"coat": 1}],
    "#22252b": [0, 0.4],
    "#eef6fb": [0, 0.0, {"glass": 1, "ior": 1.15, "bevel": 0}],
}
STUDIO = dict(materials=METAL, floor=-62, floor_color="#2b3242", sky="#5a6474", floor_rough=0.6, bevel=0.3, light=1.2)

render(
    HERE,
    [
        (
            "w1_hero",
            "Watch_asm",
            dict(up="z", yaw=-22, pitch=58, target=[0, 30, 0], dist=1180, size=[1500, 1500], **STUDIO),
        ),
        (
            "w2_movement",
            "Watch_movement",
            dict(up="z", yaw=30, pitch=42, target=[0, 0, 0], dist=930, size=[1600, 1100], **{**STUDIO, "floor": -40}),
        ),
        (
            "w3_balance",
            "Watch_movement",
            dict(up="z", yaw=-40, pitch=34, target=[-20, -65, 10], dist=480, fstop=3.5, **{**STUDIO, "floor": -40}),
        ),
    ],
)
