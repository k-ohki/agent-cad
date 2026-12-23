"""戦闘機の絵を Blender で描く。python Data/FighterJet/render_pictures.py（SHOTS=j1_flight,… で一部だけ）"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import render

LOOK = {
    "#626e79": [0.35, 0.4],
    "#3d454d": [0.6, 0.4],
    "#46505a": [0.3, 0.45],
    "#434c55": [0.2, 0.5],
    "#2f373f": [0.2, 0.5],
    "#0d0e11": [0, 0.45],
    "#5a3d14": [0, 0.02, {"pane": 1}],
    "#3a4148": [0.5, 0.4],
    "#a4abb4": [1, 0.3],
    "#6b5f58": [1, 0.38],
    "#ff8a3c": [0, 0.4, {"emit": 12}],
    "#bcd4ff": [0, 0.4, {"emit": 7}],
    "#e3e6ea": [0, 0.35],
    "#2b2f2a": [0, 0.6],
    "#4c5a3c": [0, 0.7],
    "#d3202a": [0, 0.35],
    "#36d66b": [0, 0.3, {"emit": 1.5}],
    "#dfe4ea": [1, 0.1],
    "#15161a": [0, 0.65],
    "#ffb13d": [0, 0.4],
}
SKY = dict(materials=LOOK, sun=[70, 38], clouds=0.55, sun_power=4.2, sky_power=0.11, bevel=2, size=[1800, 1000])
HANGAR = dict(
    light=0.95,
    materials=LOOK,
    floor=-2150,
    floor_color="#5a626c",
    floor_rough=0.22,
    sky="#39424d",
    ambient=0.5,
    bevel=2,
    size=[1800, 1000],
)

if __name__ == "__main__":
    render(
        HERE,
        [
            ("j1_flight", "Jet_flight", dict(yaw=52, pitch=24, roll=-20, target=[0, 0, 900], dist=47000, **SKY)),
            ("j2_hangar", "Jet_asm", dict(yaw=36, pitch=8, target=[0, -250, 1100], dist=35000, **HANGAR)),
            (
                "j3_above",
                "Jet_flight",
                dict(yaw=180, pitch=80, roll=28, target=[0, 0, -500], dist=66000, **{**SKY, "clouds": 0.4}),
            ),
            ("j4_burner", "Jet_flight", dict(yaw=212, pitch=13, roll=12, target=[0, 0, -1800], dist=27000, **SKY)),
            ("j5_cockpit", "Jet_asm", dict(yaw=58, pitch=17, target=[0, 620, 5950], dist=8800, **HANGAR)),
            ("j6_front", "Jet_asm", dict(yaw=4, pitch=3, target=[0, -150, 0], dist=34000, **HANGAR)),
            ("j7_nozzle", "Jet_asm", dict(yaw=200, pitch=7, target=[0, 100, -7000], dist=12000, **HANGAR)),
            ("j8_gear", "Jet_asm", dict(yaw=48, pitch=-3, target=[500, -1100, 2700], dist=15000, **HANGAR)),
        ],
    )
