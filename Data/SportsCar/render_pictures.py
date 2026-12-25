"""スポーツカーの絵を Blender で描く。python Data/SportsCar/render_pictures.py（SHOTS=c1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

LOOK = {
    "#b80f1a": [0.25, 0.28, {"coat": 1}],
    "#0c0d10": [0, 0.35],
    "#17191d": [0.3, 0.35, {"coat": 0.6}],
    "#1c242c": [0, 0.02, {"pane": 1}],
    "#e9f2f8": [0, 0.0, {"pane": 1}],
    "#e4e8ee": [1, 0.08],
    "#a9b0ba": [1, 0.3],
    "#7d838d": [1, 0.22],
    "#15161a": [0, 0.7],
    "#8d949e": [1, 0.3],
    "#f2b705": [0, 0.25, {"coat": 1}],
    "#ff1a1a": [0, 0.25, {"emit": 1.8}],
    "#f4faff": [0, 0.3, {"emit": 2.2}],
    "#8a4b2a": [0, 0.5],
    "#1f2024": [0, 0.6],
    "#6f7680": [1, 0.4],
    # 4 色の塗り分け（build_multicolor.py）
    "#15171b": [0, 0.3, {"coat": 1}],
    "#f1f2ee": [0, 0.3, {"coat": 1}],
    "#a3ad3f": [0.15, 0.3, {"coat": 1}],
    "#71869b": [0.25, 0.3, {"coat": 1}],
}
DARK = dict(
    light=0.95, materials=LOOK, floor=0, floor_color="#2b2f36", floor_rough=0.16, sky="#1d2229", ambient=0.5, bevel=1
)
SKINS = ["Body", "Glass", "Trim", "Lamp", "Mirror", "MirrorL", "MirrorR", "LampHousing", "LampCover", "LampLine"]

if __name__ == "__main__":
    render(
        HERE,
        [
            (
                "c1_hero",
                "Car_asm",
                dict(yaw=40, pitch=7, target=[0, 430, 60], dist=9200, lens=75, size=[1800, 1000], **DARK),
            ),
            (
                "c2_rear",
                "Car_asm",
                dict(yaw=219, pitch=10, target=[0, 440, -60], dist=10200, lens=75, size=[1800, 1000], **DARK),
            ),
            (
                "c3_side",
                "Car_asm",
                dict(
                    yaw=90,
                    pitch=2,
                    target=[0, 470, 90],
                    dist=13800,
                    lens=90,
                    size=[1800, 800],
                    **{**DARK, "light": 1.5},
                ),
            ),
            ("c4_front", "Car_asm", dict(yaw=17, pitch=8, target=[190, 470, 1700], dist=4600, **DARK)),
            ("c5_above", "Car_asm", dict(yaw=205, pitch=48, target=[0, 500, -250], dist=9800, **DARK)),
            ("c6_wheel", "Car_asm", dict(yaw=66, pitch=5, target=[850, 370, 1310], dist=2900, fstop=5.6, **DARK)),
            (
                "c7_cockpit",
                "Car_asm",
                dict(
                    yaw=62,
                    pitch=42,
                    target=[0, 520, -50],
                    dist=4200,
                    hide=["Body", "Glass", "MirrorL", "MirrorR"],
                    **DARK,
                ),
            ),
            (
                "c8_inside",
                "Car_asm",
                dict(yaw=218, pitch=24, target=[0, 380, -100], dist=8800, hide=SKINS, **{**DARK, "light": 1.5}),
            ),
            (
                "s1_multicolor",
                "Car_multicolor",
                dict(yaw=52, pitch=16, target=[0, 430, 0], dist=9600, lens=75, size=[1800, 1000], **DARK),
            ),
            (
                "s2_multicolor_rear",
                "Car_multicolor",
                dict(yaw=140, pitch=30, target=[0, 440, -60], dist=10400, lens=75, size=[1800, 1000], **DARK),
            ),
        ],
    )
