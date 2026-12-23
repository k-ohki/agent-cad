"""人型ロボットの絵を Blender で描く。python Data/Robot/render_pictures.py（SHOTS=r1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

LOOK = {
    "#eceff2": [0, 0.22, {"coat": 1}],
    "#24282e": [0.5, 0.42],
    "#b4bcc6": [1, 0.3],
    "#e6e9ee": [1, 0.07],
    "#f0701c": [0, 0.25, {"coat": 1}],
    "#0b0d10": [0, 0.06, {"coat": 1}],
    "#5de6ff": [0, 0.4, {"emit": 6}],
    "#1b1d20": [0, 0.6],
    "#6d7681": [1, 0.35],
}
STUDIO = dict(light=1.2, materials=LOOK, floor=0, floor_color="#aab2bd", sky="#77818f", bevel=0.8)
TALL = dict(size=[1200, 1600])

if __name__ == "__main__":
    render(
        HERE,
        [
            ("r1_hero", "Robot_asm", dict(yaw=36, pitch=6, target=[0, 830, 20], dist=3950, **TALL, **STUDIO)),
            ("r2_portrait", "Robot_asm", dict(yaw=24, pitch=4, target=[0, 1400, 0], dist=1700, fstop=4.0, **STUDIO)),
            ("r3_back", "Robot_asm", dict(yaw=212, pitch=10, target=[0, 830, 0], dist=3950, **TALL, **STUDIO)),
            ("r4_hand", "Robot_asm", dict(yaw=62, pitch=14, target=[-230, 1090, 330], dist=1150, fstop=4.0, **STUDIO)),
            ("r5_leg", "Robot_asm", dict(yaw=58, pitch=8, target=[60, 330, 40], dist=2300, fstop=5.6, **STUDIO)),
        ],
    )
