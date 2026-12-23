"""グランドピアノの絵を Blender で描く。python Data/GrandPiano/render_pictures.py（SHOTS=p1_hero,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

MATERIALS = {
    "#0c0c0f": [0, 0.12, {"coat": 1}],  # 黒の鏡面塗装
    "#c79a3e": [1, 0.36],  # 鋳物のフレーム（金色の塗装）
    "#d9b04c": [1, 0.16],  # 真鍮
    "#dcb277": [0, 0.35, {"wood": 1, "coat": 0.5, "contrast": 0.45}],  # 響板（スプルース）
    "#c89b62": [0, 0.45, {"wood": 1}],  # メープル
    "#7a4a2a": [0, 0.4, {"wood": 1}],
    "#f3efe2": [0, 0.14, {"coat": 0.6}],  # 白鍵
    "#17171a": [0, 0.3],  # 黒鍵
    "#d5d9de": [1, 0.18],  # 鋼の弦
    "#b8683a": [1, 0.26],  # 銅の巻線
    "#eee6d3": [0, 0.95, {"cloth": 1}],
    "#8f1d22": [0, 0.95, {"cloth": 1}],
    "#1d1a1b": [0, 0.42, {"coat": 0.15}],  # 革
    "#2a2a2d": [0, 0.6],
}
HALL = dict(materials=MATERIALS, floor=0, floor_color="#4b4642", floor_rough=0.2, sky="#8791a3", bevel=1.0, light=1.1)
OPEN = ["Lid_asm", "Prop", "MusicRack_asm"]
PIANO = "GrandPiano_asm"

render(
    HERE,
    [
        ("p1_hero", PIANO, dict(yaw=38, pitch=14, target=[0, 700, -850], dist=6900, size=[1800, 1300], **HALL)),
        ("p2_plate", PIANO, dict(yaw=20, pitch=58, target=[0, 800, -1180], dist=6300, size=[1500, 1700], hide=OPEN, **HALL)),
        ("p3_keys", PIANO, dict(yaw=-34, pitch=26, target=[-60, 780, -90], dist=1500, fstop=5.6, **{**HALL, "bevel": 0.4})),
        ("p4_strings", PIANO, dict(yaw=42, pitch=30, target=[-150, 910, -760], dist=1900, fstop=5.6, hide=OPEN, **{**HALL, "bevel": 0.4})),
        ("p5_action", "Action_asm", dict(yaw=58, pitch=16, target=[-130, 840, -450], dist=900, fstop=5.6, size=[1600, 1100], **{**HALL, "floor": 600, "bevel": 0.3})),
        ("p6_pedals", PIANO, dict(yaw=28, pitch=12, target=[0, 270, -300], dist=2100, fstop=5.6, hide=["Bench_asm"], **{**HALL, "light": 2.4})),
        ("p7_desk", PIANO, dict(yaw=-18, pitch=16, target=[0, 980, -330], dist=2900, **HALL)),
    ],
)  # fmt: skip
