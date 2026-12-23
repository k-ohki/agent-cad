"""マンションの絵を Blender で描く。python Data/Mansion/render_pictures.py（SHOTS=m1_south,… で一部だけ）"""

import importlib.util
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render


def pictures(name):
    """ほかの作例の絵の設定（材質を使う）。"""
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, "..", name, "render_pictures.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LOOK = {
    **pictures("Rocket").LOOK,
    **pictures("FighterJet").LOOK,
    **pictures("SportsCar").LOOK,
    **pictures("Unit").ROOM,
    "#f0eee9": [0, 0.75, {"stucco": 1}],
    "#8a5f4b": [0, 0.7, {"wall_tiles": [240, 65]}],
    "#b98a5e": [0, 0.5, {"wood": {"grain": 0.2, "contrast": 0.5, "upright": 1}}],
    "#bdbab4": [0, 0.85, {"stucco": 1}],
    "#e9e7e2": [0, 0.5],
    "#8d9094": [0, 0.9, {"rough": 1}],
    "#16233f": [0.3, 0.12, {"coat": 1}],
    "#6f8f4a": [0, 0.95, {"grass": 1}],
    "#c2b8a8": [0, 0.8, {"tiles": 400}],
    "#4a4d52": [0, 0.92, {"rough": 1}],
    "#f2f2ee": [0, 0.7],
    "#3f6b34": [0, 0.6, {"leaves": [75, 1.6]}],
    "#4f7f38": [0, 0.55, {"leaves": [130, 1.5]}],
    "#6d9440": [0, 0.55, {"leaves": [110, 1.5]}],
    "#5b4636": [0, 0.9, {"wood": {"grain": 0.1, "upright": 1}}],
    "#1b1d20": [0, 0.7],
    "#eef4f8": [0, 0.1, {"coat": 1}],
    "#30343a": [0.3, 0.4],
    **{c: [0.4, 0.28, {"coat": 1}] for c in ("#27476e", "#b9bec4", "#9c2f2a", "#eceef0")},
}
DAY = dict(materials=LOOK, sun=[-38, 42], bevel=4, ground=[-600, "#a3a69a"], exposure=0.1, size=[1800, 1100])
DUSK = dict(materials=LOOK, sun=[-75, 3], sun_power=0.6, sun_color=[1.0, 0.62, 0.4], sky_power=0.1, bevel=4, ground=[-600, "#a3a69a"], exposure=1.3, size=[1800, 1100])  # fmt: skip
LIT = {**LOOK, "#fbfaf6": [0, 0.8, {"emit": 1.6}], "#fff1d6": [0, 0.5, {"emit": 30}]}  # 室内の明かり
OPEN = {"offset": 6000 + 2050, "normal": [0, 1, 0], "only": ["*"], "color": "#4a4e54"}
ROOMS = dict(
    materials=LOOK,
    hide=["Ceiling", "CornerCeiling"],
    cut={**OPEN, "offset": 3000 + 2050},
    floor=2800,
    floor_color="#c9c6c0",
    bevel=3,
)
SIDE = {"offset": 33570, "normal": [1, 0, 0], "only": ["*"], "color": "#a8553f"}

if __name__ == "__main__":
    render(
        HERE,
        [
            (
                "m1_south",
                "Mansion_asm",
                dict(yaw=-32, pitch=6, target=[14800, 7300, -3500], dist=64000, lens=42, **DAY),
            ),
            (
                "m2_north",
                "Mansion_asm",
                dict(yaw=146, pitch=21, target=[15500, 5000, -12500], dist=66000, lens=42, **{**DAY, "sun": [118, 40]}),
            ),
            (
                "m3_floor",
                "Mansion_asm",
                dict(yaw=-24, pitch=50, target=[14800, 6000, -4600], dist=66000, lens=50, cut=OPEN, **DAY),
            ),
            # 部屋だけ（敷地と上下の階を除いた 1 フロア）
            (
                "m11_plan",
                "Floor_asm",
                dict(yaw=0, pitch=89.9, target=[14800, 3000, -4400], dist=172000, lens=130, size=[1800, 960], **ROOMS),
            ),
            (
                "m12_isometric",
                "Floor_asm",
                dict(yaw=-28, pitch=48, target=[14300, 3000, -5200], dist=91000, size=[1800, 1250], **ROOMS),
            ),
            (
                "m4_dusk",
                "Mansion_asm",
                dict(yaw=-24, pitch=5, target=[14800, 7000, -2500], dist=56000, lens=38, **{**DUSK, "materials": LIT}),
            ),
            (
                "m5_stair",
                "Mansion_asm",
                dict(
                    yaw=98,
                    pitch=9,
                    target=[33300, 8000, -11200],
                    dist=33000,
                    lens=50,
                    cut=SIDE,
                    **{**DAY, "sun": [75, 38], "size": [1500, 1300]},
                ),
            ),
            (
                "m6_entrance",
                "Mansion_asm",
                dict(eye=[29900, 1500, -26500], target=[32600, 3000, -14500], lens=28, **{**DAY, "sun": [150, 40]}),
            ),
            (
                "m7_parking",
                "Mansion_asm",
                dict(eye=[-4500, 2400, -32500], target=[11000, 1900, -20500], lens=34, **{**DAY, "sun": [215, 38]}),
            ),
            (
                "m8_neighbors",
                "Mansion_asm",
                dict(eye=[1200, 1500, -28600], target=[7200, 1150, -20600], lens=30, **{**DAY, "sun": [215, 38]}),
            ),
            (
                "m9_launch_pad",
                "Mansion_asm",
                dict(
                    yaw=-24,
                    pitch=5,
                    target=[34000, 30500, -5000],
                    dist=150000,
                    lens=50,
                    **{**DAY, "size": [1500, 1500]},
                ),
            ),
            (
                "m10_launch_dusk",
                "Mansion_asm",
                dict(
                    eye=[-19000, 1500, 52000],
                    target=[38000, 25500, -5000],
                    lens=32,
                    **{**DUSK, "materials": LIT, "size": [1500, 1500]},
                ),
            ),
        ],
    )
