"""ロケットと発射台の絵を Blender で描く。python Data/Rocket/render_pictures.py（SHOTS=r1_pad,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

LOOK = {
    "#eef0f2": [0, 0.28, {"coat": 0.6}],
    "#25292f": [0.3, 0.42],
    "#17191d": [0, 0.6],
    "#2b2f35": [0, 0.42],
    "#e8501e": [0, 0.35, {"coat": 0.4}],
    "#a9afb7": [1, 0.3],
    "#8a6f5c": [1, 0.32],
    "#3a302b": [0.7, 0.5],
    "#7f8287": [1, 0.38],
    "#0c0d10": [0, 0.7],
    "#10202e": [0.2, 0.06, {"coat": 1}],
    "#3b434d": [0.4, 0.45],
    "#6a727b": [0.5, 0.5],
    "#a9a8a3": [0, 0.9, {"rough": 1}],
    "#5d5b58": [0, 0.9, {"rough": 1}],
    "#f2f3f3": [0, 0.6],
    "#f0b323": [0, 0.45],
    "#fff3d9": [0, 0.4, {"emit": 1.5}],
    "#c9ced4": [0.2, 0.4],
    "#d5dadf": [0.8, 0.3],
    "#2f6da8": [0, 0.4],
    "#ff9a4a": [0, 0.5, {"emit": 3}],
    "#dbe7ff": [0, 0.5, {"emit": 5}],
}
NIGHT = {**LOOK, "#fff3d9": [0, 0.4, {"emit": 110}]}
DAY = dict(materials=LOOK, sun=[62, 36], bevel=8, ground=[0, "#8f9484"], exposure=0.1)
DUSK = dict(materials=NIGHT, sun=[100, 4], sun_power=1.6, sun_color=[1.0, 0.6, 0.38], sky_power=0.09, bevel=8, ground=[0, "#7c8076"], exposure=1.4)  # fmt: skip
SKY = dict(materials=LOOK, sun=[70, 38], clouds=0.55, sun_power=4.2, sky_power=0.11, bevel=5)
STUDIO = dict(light=0.95, materials=LOOK, sky="#5b6675", ambient=0.9, bevel=5)
TALL, WIDE = [1200, 1700], [1800, 1100]

if __name__ == "__main__":
    render(
        HERE,
        [
            ("r1_pad", "LaunchSite_asm", dict(yaw=27, pitch=4, target=[-1000, 32500, 0], dist=148000, lens=62, size=TALL, **DAY)),
            ("r2_dusk", "LaunchSite_asm", dict(yaw=-24, pitch=2, target=[-1000, 32500, 0], dist=148000, lens=62, size=TALL, **DUSK)),
            ("r3_landing_pads", "Landing_asm", dict(yaw=14, pitch=6, target=[14500, 15500, -7000], dist=108000, lens=50, size=WIDE, **DAY)),
            ("r4_touchdown", "Booster_landing", dict(yaw=58, pitch=-6, target=[0, 10000, 0], dist=98000, lens=62, size=TALL, **SKY)),
            ("r5_entry", "Ship_flight", dict(yaw=62, pitch=8, roll=66, target=[0, 38500, 0], dist=62000, lens=70, size=WIDE, **SKY)),
            ("r6_table", "LaunchSite_asm", dict(yaw=6, pitch=9, target=[0, 6800, 0], dist=42000, lens=50, size=WIDE, **DAY)),
            ("r7_arm", "LaunchSite_asm", dict(yaw=-28, pitch=8, target=[-3200, 46000, 0], dist=42000, lens=50, size=WIDE, **DAY)),
            ("r8_engines", "Booster_asm", dict(yaw=24, pitch=-20, target=[0, 2600, 0], dist=34000, lens=50, size=WIDE, **STUDIO)),
        ],
    )  # fmt: skip
