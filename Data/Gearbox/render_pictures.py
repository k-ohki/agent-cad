"""遊星減速機の絵を Blender で描く。python Data/Gearbox/render_pictures.py（SHOTS=g1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

METAL = {
    "#3c4654": [0.7, 0.38],
    "#aeb6c0": [1, 0.36],
    "#c9ced6": [1, 0.22],
    "#b9a37a": [1, 0.3],
    "#d6dbe2": [1, 0.2],
    "#8f99a6": [1, 0.34],
    "#b9793f": [1, 0.28],
    "#e6e9ee": [1, 0.08],
    "#eef1f5": [1, 0.04],
    "#c8963c": [1, 0.25],
    "#22262c": [0.2, 0.38, {"coat": 0.6}],
    "#c56a34": [1, 0.26],
    "#8a9099": [0.9, 0.45],
    "#5b616b": [0.8, 0.3],
    "#2b2320": [0, 0.55],
    "#31353c": [0.8, 0.32],
    "#c43a2c": [0, 0.3, {"coat": 1}],
    "#2f6b46": [0, 0.3, {"coat": 1}],
    "#d8dce2": [1, 0.25],
}
HOUSING = ["RingGear", "FrontHousing", "Adapter", "MotorCase", "RearCover"]
GEARS = ["Planet1", "Carrier1"]
QUARTER = {
    "normal": [1, 0, 0],
    "normal2": [0, 1, 0],
    "only": HOUSING,
    "own": ["Stator", "Windings", "OilSeal"],
    "color": "#a8392a",
}
STUDIO = dict(light=1.35, materials=METAL, floor=-80, floor_color="#aab2bd", sky="#77818f", bevel=0.35)
OPEN = {
    "normal": [0, 0, 1],
    "offset": -14,
    "only": ["RingGear", "FrontHousing", "InputSun"],
    "own": [*GEARS, "OutputShaft", "Planet2", "OilSeal", "BallBearing60"],
    "color": "#a8392a",
}

if __name__ == "__main__":
    render(
        HERE,
        [
            ("g1_hero", "Gearbox_asm", dict(yaw=38, pitch=20, target=[0, -5, -40], dist=1000, **STUDIO)),
            ("g2_cutaway", "Gearbox_asm", dict(yaw=52, pitch=27, target=[5, 0, -45], dist=900, cut=QUARTER, **STUDIO)),
            (
                "g3_gears",
                "Gearbox_asm",
                dict(yaw=52, pitch=24, target=[22, 14, 10], dist=360, fstop=5.6, cut=QUARTER, **STUDIO),
            ),
            (
                "g4_motor",
                "Gearbox_asm",
                dict(yaw=60, pitch=30, target=[14, 10, -135], dist=460, fstop=5.6, cut=QUARTER, **STUDIO),
            ),
            (
                "g5_stage1",
                "Gearbox_asm",
                dict(yaw=12, pitch=14, target=[0, 0, -20], dist=520, size=[1400, 1200], cut=OPEN, **STUDIO),
            ),
            (
                "g6_exploded",
                "Gearbox_exploded",
                dict(yaw=58, pitch=17, target=[0, -5, -95], dist=1650, size=[2400, 900], **STUDIO),
            ),
        ],
    )
