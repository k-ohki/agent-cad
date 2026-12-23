"""エンジンの絵を Blender で描く。python Data/RadialEngine/render_pictures.py（SHOTS=e1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

METAL = {
    "#5d6b7a": [0.6, 0.42],
    "#c9ced6": [1, 0.25],
    "#565d68": [0.8, 0.4],
    "#aeb6c0": [1, 0.38],
    "#22262c": [0, 0.3, {"coat": 1}],
    "#e6e9ee": [1, 0.08],
    "#d9a441": [1, 0.2],
    "#9a5b3c": [1, 0.32],
    "#b7bec8": [1, 0.3],
    "#d6dbe2": [1, 0.22],
    "#c43a2c": [0, 0.25, {"coat": 1}],
    "#2a2e35": [0, 0.3, {"coat": 1}],
    "#f0b52a": [0, 0.35, {"coat": 0.6}],
    "#6b3f22": [0, 0.35, {"wood": 1, "coat": 0.7}],
    "#c98a3a": [0.4, 0.5],
}
STUDIO = dict(light=1.35, materials=METAL, floor=-500, floor_color="#aab2bd", sky="#77818f")
CASE = {"normal": [0, 0, 1], "offset": 0, "only": ["Crankcase", "Cylinder"], "color": "#c43a2c"}

render(
    HERE,
    [
        ("e1_hero", "Engine_asm", dict(yaw=34, pitch=9, target=[0, -30, 20], dist=2050, size=[1500, 1500], **STUDIO)),
        ("e2_closeup", "Engine_asm", dict(yaw=-32, pitch=14, target=[-60, 130, 40], dist=900, fstop=4.0, **STUDIO)),
        ("e3_rear", "Engine_asm", dict(yaw=146, pitch=16, target=[0, 0, -60], dist=1700, size=[1500, 1200], **STUDIO)),
        (
            "e4_cutaway",
            "Engine_core",
            dict(
                yaw=22, pitch=12, target=[0, 0, 0], dist=1500, size=[1500, 1300], cut=CASE, **{**STUDIO, "floor": -285}
            ),
        ),
    ],
)
