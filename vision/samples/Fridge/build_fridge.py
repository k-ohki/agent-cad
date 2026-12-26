"""Vision Pro で手で動かす作例: 冷蔵庫（扉・引き出し・扉に付いた操作パネル）。

    python vision/samples/Fridge/build_fridge.py

CAD データと、アプリで開く Fridge.cadscene を作る。動き（軸・範囲・ボタンのはたらき）も CAD データに入っていて、
アセンブリの画面の「動きの設定」で変えられる。

座標: X = 左右、Y = 高さ（床が 0）、Z = 手前。単位は mm。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", "..", "..", "Data")]
from sample_kit import Asm, Part, circle, new_api, rect, save, text

COLORS = {
    "white": "#e9ecef",
    "liner": "#f7f9fa",
    "steel": "#9aa3ab",
    "black": "#15181c",
    "shelf": "#bcd6e2",
    "key": "#3a4048",
    "lamp": "#4a4f55",
    "ink": "#dfe5ea",
}
SPLIT = 700  # 扉と引き出しの境目の高さ
FACE = 270  # 扉と引き出しの裏面
FRONT = 325  # 扉と引き出しの表
KEYS = {"Cool": (-75, "急冷"), "Ice": (0, "製氷"), "Open": (75, "開")}  # ボタンの左右の位置と文字
KEY_Y = 1400
HINGE = (338, 282)  # 扉の蝶番のピンの中心（X, Z）


def cabinet(api):
    p = Part(api, "Cabinet", COLORS)
    p.extrude("z", -325, 265, "箱", "white", rect(-350, 0, 350, 1800, 12))
    p.cut("z", -285, 265, "冷蔵室", rect(-310, SPLIT + 20, 310, 1760, 15), color="liner")
    p.cut("z", -285, 265, "冷凍室", rect(-310, 60, 310, SPLIT - 20, 15), color="liner")
    return p


def shelves(api):
    p = Part(api, "Shelves", COLORS)
    for i, y in enumerate((960, 1220, 1480)):
        p.extrude("z", -285, 120, f"棚 {i + 1}", "shelf", rect(-310, y, 310, y + 8))
    return p


def door(api):
    p = Part(api, "Door", COLORS)
    p.extrude("z", FACE, FRONT, "扉", "white", rect(-348, SPLIT + 3, 348, 1797, 10))
    for i, y in enumerate((800, 1120, 1440)):
        p.extrude("z", 160, FACE, f"ポケット {i + 1}", "liner", rect(-280, y, 240, y + 90))
        p.cut("y", y + 8, y + 90, f"ポケット {i + 1} の中", rect(-272, 168, 232, FACE), color="liner")
    p.extrude("y", 1797, 1803, "蝶番のピン", "steel", circle(*HINGE, 6))
    return p


def drawer(api):
    p = Part(api, "Drawer", COLORS)
    p.extrude("z", FACE, FRONT, "前板", "white", rect(-348, 3, 348, SPLIT - 3, 10))
    p.extrude("z", -240, FACE, "箱", "liner", rect(-290, 90, 290, 560))
    p.cut("y", 98, 560, "箱の中", rect(-282, -232, 282, FACE), color="liner")
    return p


def bar(api, name, axis, a, b, other):
    """取っ手: 両端の脚と、軸に沿った角棒。"""
    p = Part(api, name, COLORS)
    box = (
        (lambda lo, hi: rect(other - 9, lo, other + 9, hi))
        if axis == "y"
        else (lambda lo, hi: rect(lo, other - 9, hi, other + 9))
    )
    p.extrude("z", FRONT, FRONT + 45, "脚", "steel", box(a, a + 18), box(b - 18, b))
    p.extrude("z", FRONT + 33, FRONT + 51, "棒", "steel", box(a, b))
    return p


def panel(api):
    p = Part(api, "Panel", COLORS)
    p.extrude("z", FRONT, FRONT + 4, "板", "black", rect(-125, 1345, 125, 1500, 10))
    for x, label in KEYS.values():
        p.extrude("z", FRONT + 4, FRONT + 4.4, f"文字 {label}", "ink", text(x, KEY_Y + 58, label, 15, align="center"))
    return p


def key(api, name):
    x, _ = KEYS[name]
    p = Part(api, f"Key{name}", COLORS)
    p.extrude("z", FRONT + 4, FRONT + 10, "ボタン", "key", rect(x - 26, KEY_Y - 26, x + 26, KEY_Y + 26, 8))
    return p


def lamp(api, name):
    x, _ = KEYS[name]
    p = Part(api, f"Lamp{name}", COLORS)
    p.extrude("z", FRONT + 4, FRONT + 5.5, "ランプ", "lamp", circle(x, KEY_Y + 42, 4))
    return p


def room_lamp(api):
    p = Part(api, "RoomLamp", COLORS)
    p.extrude("y", 1748, 1760, "庫内灯", "lamp", rect(-150, 60, 150, 130))
    return p


def move(asm, kind, name, parts, axis, **p):
    """動きを付けて、その ID を返す。axis = (部品, 面の上の点)。"""
    part, at = axis
    face = [f"{part.name}<1>", part.face(*at)]
    parts = [f"{x}<1>" for x in parts]
    return asm.call("asm.motion", kind=kind, name=name, parts=parts, axis=[face], **p)["created"][0]


def light(name, color):
    return {"lamps": [{"part": f"{name}<1>", "color": color}]}


if __name__ == "__main__":
    with new_api() as api:
        parts = [
            cabinet(api),
            shelves(api),
            door(api),
            drawer(api),
            bar(api, "DoorHandle", "y", 850, 1300, -315),
            bar(api, "DrawerHandle", "x", -200, 200, 630),
            panel(api),
            *[key(api, n) for n in KEYS],
            lamp(api, "Cool"),
            lamp(api, "Ice"),
            room_lamp(api),
        ]
        asm = Asm(api, "Fridge_asm")
        for p in parts:
            asm.place(p)
        asm.report()
        print("干渉:", asm.interference())
        by = {p.name: p for p in parts}
        on_door = ["Door", "DoorHandle", "Panel", "LampCool", "LampIce"]
        pin = (by["Door"], (HINGE[0] + 6, 1800, HINGE[1]))
        opens = move(asm, "hinge", "冷蔵室の扉", on_door, pin, max=110, **light("RoomLamp", "#fff1cc"))
        move(asm, "slide", "冷凍室の引き出し", ["Drawer", "DrawerHandle"], (by["Drawer"], (0, 350, FRONT)), max=420)
        front = lambda n: (by[f"Key{n}"], (KEYS[n][0], KEY_Y, FRONT + 10))
        press = dict(on=opens, max=4)
        move(asm, "button", "急冷", ["KeyCool"], front("Cool"), latching=True, **light("LampCool", "#4db8ff"), **press)
        move(asm, "button", "製氷", ["KeyIce"], front("Ice"), latching=True, **light("LampIce", "#5dff9b"), **press)
        move(asm, "button", "扉を開く", ["KeyOpen"], front("Open"), drives=[opens], **press)
        save(api, HERE, {**by, asm.name: asm})
        asm.call("doc.export", path=os.path.join(HERE, "Fridge.cadscene"), quality="fine")
