"""住戸の絵を Blender で描く。python Data/Unit/render_pictures.py（SHOTS=u1_isometric,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

ROOM = {  # 住戸とマンションで共通の質感
    "#f4f1ea": [0, 0.7],
    "#b9b4aa": [0, 0.8],
    "#fbfaf6": [0, 0.8],
    "#c8a376": [0, 0.38, {"planks": [900, 90], "coat": 0.15}],
    "#b7b679": [0, 0.75, {"weave": 1}],
    "#a9aa6c": [0, 0.75, {"weave": 1}],
    "#cfcac2": [0, 0.35, {"tiles": 300}],
    "#8f8a84": [0, 0.4, {"tiles": 300}],
    "#dfe4e4": [0, 0.3, {"tiles": 300}],
    "#9d9a94": [0, 0.7, {"tiles": 300}],
    "#6e4a33": [0, 0.4, {"wood": {"grain": 0.3, "contrast": 0.8, "upright": 1}}],
    "#d9c3a0": [0, 0.42, {"wood": {"grain": 0.25, "contrast": 0.25, "upright": 1}}],
    "#4b3a2e": [0, 0.45, {"wood": {"grain": 0.3, "contrast": 0.6, "upright": 1}}],
    "#f8f8f6": [0, 0.25, {"coat": 0.4}],
    "#3a3d41": [0.7, 0.4],
    "#a9c9d6": [0, 0.02, {"pane": 1}],
    "#c3c8cd": [1, 0.22],
    "#17191c": [0, 0.2, {"coat": 0.5}],
    "#e9e6df": [0, 0.25, {"coat": 0.3}],
    "#59645f": [0, 0.5],
    "#fff1d6": [0, 0.5, {"emit": 14}],
    "#8d9aa0": [0, 0.9, {"cloth": 1}],
    "#c9822f": [0, 0.9, {"cloth": 1}],
    "#ddd3c2": [0, 0.95, {"cloth": 1}],
    "#f3efe6": [0, 0.9, {"cloth": 1}],
    "#5f7688": [0, 0.9, {"cloth": 1}],
    "#c5745a": [0, 0.85, {"cloth": 1}],
    "#ece7dc": [0, 0.9, {"cloth": 1, "through": 0.4}],
    "#4d8a3f": [0, 0.5, {"leaves": [55, 1.0]}],
    "#e8edf0": [1, 0.03],
    "#7fb3c4": [0, 0.03, {"glass": 0.9, "ior": 1.33}],
}
NAMES = ["Shell", "Finish", "Windows", "Doors", "Kitchen", "Wet", "Living", "Japanese", "Bedrooms", "Curtains"]
PARTS = [corner + n + r for corner in ("", "Corner") for n in NAMES for r in ("", "R")]
CUT = {"normal": [0, 1, 0], "offset": 2050, "only": PARTS, "color": "#4a4e54"}
DOLL = dict(
    materials=ROOM,
    hide=["Ceiling", "CornerCeiling", "CornerCeilingR"],
    cut=CUT,
    floor=-200,
    floor_color="#c9c6c0",
    bevel=3,
)
ROOM_LIGHT = dict(materials=ROOM, sun=[28, 34], lens=20, bevel=3, exposure=2.6, ground=[-6500, "#7c8a62"])

if __name__ == "__main__":
    render(
        HERE,
        [
            (
                "u1_isometric",
                "Unit_asm",
                dict(yaw=-33, pitch=47, target=[3700, 0, -4900], dist=35500, size=[1700, 1500], **DOLL),
            ),
            ("u2_living", "Unit_asm", dict(yaw=30, pitch=38, target=[4300, 300, -2900], dist=13500, **DOLL)),
            ("u3_north", "Unit_asm", dict(yaw=214, pitch=48, target=[3700, 300, -8300], dist=20000, **DOLL)),
            (
                "u7_plan",
                "Unit_asm",
                dict(yaw=0, pitch=89.9, target=[3600, 0, -5000], dist=60000, lens=130, size=[1000, 1700], **DOLL),
            ),
            ("u4_living_room", "Unit_asm", dict(eye=[3350, 1500, -5350], target=[4900, 1050, -1000], **ROOM_LIGHT)),
            ("u5_kitchen", "Unit_asm", dict(eye=[3150, 1450, -420], target=[5700, 1050, -4300], **ROOM_LIGHT)),
            (
                "u6_bedroom",
                "Unit_asm",
                dict(eye=[2700, 1500, -8350], target=[900, 850, -11200], **{**ROOM_LIGHT, "exposure": 1.2}),
            ),
            # 角部屋（4LDK。東の端の住戸 = 横の窓とバルコニーが東）
            (
                "c1_isometric",
                "CornerR_asm",
                dict(yaw=33, pitch=50, target=[3900, 0, -6300], dist=41000, size=[1700, 1600], **DOLL),
            ),
            ("c2_living", "CornerR_asm", dict(yaw=28, pitch=42, target=[3400, 300, -2600], dist=15500, **DOLL)),
            ("c3_bedrooms", "CornerR_asm", dict(yaw=118, pitch=48, target=[4900, 300, -9300], dist=22000, **DOLL)),
            (
                "c4_plan",
                "CornerR_asm",
                dict(yaw=0, pitch=89.9, target=[3800, 0, -6350], dist=68000, lens=130, size=[1000, 1900], **DOLL),
            ),
            ("c5_living_room", "CornerR_asm", dict(eye=[600, 1500, -2450], target=[5000, 1000, -900], **ROOM_LIGHT)),
            ("c6_kitchen", "CornerR_asm", dict(eye=[3100, 1500, -500], target=[5100, 1050, -3700], **ROOM_LIGHT)),
        ],
    )
