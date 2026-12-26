"""Vision Pro で手で動かす作例: クレーンゲーム（押している間だけ動くボタン、力で閉じる爪、物理で転がる景品）。

    python vision/samples/Crane/build_crane.py

CAD データと、アプリで開く Crane.cadscene を作る。動きと手順も CAD データに入っている（D175）。

座標: X = 左右、Y = 高さ（床が 0）、Z = 手前。単位は mm。値 0 は、爪が取り出し口の上で閉じて待っている状態。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..")]
from motions import Machine
from sample_kit import Part, circle, make_parts, new_api, poly, rect, save, text

COLORS = {
    "pink": "#e9407a/gloss",
    "deep": "#a81e52/gloss",
    "white": "#f4f5f7/gloss",
    "cream": "#fff4e6/matte",
    "sky": "#8fd3f0/matte",
    "glass": "#dff1f7/glass",
    "smoke": "#4a5560/glass",
    "steel": "#c3c9d0/metal",
    "dark": "#23262c",
    "rubber": "#1a1c20/matte",
    "yellow": "#ffd23f/gloss",
    "lamp": "#6b5a30/gloss",
    "ink": "#2a1420/matte",
}

FLOOR = 820  # 景品の載る床
WALL = (480, 400)  # ガラスの内側の、中心からの距離（X, Z）
HOLE = (-150, 90)  # 取り出し口の右の縁と奥の縁（X, Z）。左と手前は壁まで
CEILING = 1560  # ガラスの上端
HOME = (-300, 240)  # 爪の待つ所（X, Z）
PIVOT = (76, 1400)  # 爪の付け根（中心からの距離、高さ）
# 爪の折れ線（付け根から）: 横へ張り出し、下りて、内側へ折れる。L = 160 に対する比で決めた形
ARM = ((0, 0), (59, -34), (58, -74), (-5, -128))
TIP = (72, 23)  # 先の板の長さと、下がる角度（度）
OPEN = 38  # 爪の開く角度
# 爪先が床のすぐ上を掃くまで下ろす
REACH = max(math.hypot(x, y) for x, y in (ARM[-1], (ARM[-1][0] - TIP[0] * math.cos(math.radians(TIP[1])),
                                                 ARM[-1][1] - TIP[0] * math.sin(math.radians(TIP[1])))))  # fmt: skip
DROP = PIVOT[1] - REACH - 8 - FLOOR
# 名前 → (X, 動きの名前, 台の文字, 半径)
BUTTONS = {
    "Coin": (-250, "コイン投入", None, 20),
    "Right": (90, "① 右へ", "① 右へ", 31),
    "Back": (250, "② 奥へ", "② 奥へ", 31),
}
DECK = 790  # 操作台の上面
BUTTON_Z = 540


# ---------------------------------------------------------------- 筐体
def pedestal(api):
    p = Part(api, "Pedestal", COLORS)
    p.extrude("y", 40, 800, "台", "pink", rect(-500, -420, 500, 420, 25))
    # 取り出し口: 落ちた景品が 55° の坂を滑り、手前の口の内側で止まる
    chute = poly((801, HOLE[1]), (780, HOLE[1]), (480, 300), (480, 400), (500, 400), (500, 421), (660, 421), (660, 400), (801, 400))  # fmt: skip
    p.cut("x", -WALL[0], HOLE[0], "取り出し口", chute, color="dark")
    p.extrude("y", 0, 40, "脚", "rubber", *[rect(x - 40, z - 40, x + 40, z + 40, 10) for x in (-430, 430) for z in (-350, 350)])  # fmt: skip
    p.extrude("z", 420, 424, "帯", "white", rect(-90, 480, 470, 660, 20))
    p.extrude("z", 424, 426, "題名", "deep", text(190, 575, "CLAW LAB", 52, align="center"))
    p.extrude(
        "z", 424, 426, "説明", "ink", text(190, 515, "① を押している間 右へ  ② を押している間 奥へ", 15, align="center")
    )
    p.extrude("z", 420, 425, "口の枠", "steel", rect(-492, 488, -138, 676, 12), rect(-478, 500, -152, 662, 6))
    return p


def playfield(api):
    p = Part(api, "Playfield", COLORS)
    x, z = WALL
    hole = HOLE
    outline = poly((-x, -z), (x, -z), (x, z), (hole[0], z), (hole[0], hole[1]), (-x, hole[1]))
    p.extrude("y", 800, FLOOR, "床", "cream", outline)
    return p


def guard(api):
    """取り出し口の囲い。置いた景品が転がり落ちないようにする。"""
    p, (x, z) = Part(api, "Guard", COLORS), HOLE
    line = [(x, WALL[1]), (x, z), (-WALL[0], z), (-WALL[0], z - 6), (x + 6, z - 6), (x + 6, WALL[1])]
    p.extrude("y", FLOOR, FLOOR + 110, "囲い", "glass", poly(*line))
    return p


def frame(api):
    p = Part(api, "Frame", COLORS)
    corners = [(sx, sz) for sx in (-1, 1) for sz in (-1, 1)]
    p.extrude(
        "y", 800, CEILING, "柱", "steel", *[rect(sx * 480, sz * 400, sx * 500, sz * 420, 4) for sx, sz in corners]
    )
    p.extrude("y", 800, FLOOR, "下の縁", "steel", rect(-500, 400, 500, 420), rect(-500, -400, -480, 400), rect(480, -400, 500, 400))  # fmt: skip
    p.extrude("z", -412, -400, "背板", "sky", rect(-480, 800, 480, CEILING))
    dots = [circle(x, y, r) for x, y, r in ((-330, 1380, 60), (-250, 1370, 46), (-400, 1365, 42), (240, 1240, 70), (330, 1225, 52), (150, 1228, 48))]  # fmt: skip
    for i, d in enumerate(dots):
        p.extrude("z", -400, -399 + 0.2 * i, f"雲 {i + 1}", "white", d)
    return p


def glass(api):
    p = Part(api, "Glass", COLORS)
    p.extrude("y", FLOOR, CEILING, "ガラス", "glass", rect(-480, 404, 480, 410), rect(-492, -400, -486, 400), rect(486, -400, 492, 400))  # fmt: skip
    return p


def head(api):
    p = Part(api, "Head", COLORS)
    p.extrude("y", CEILING, 1860, "看板の箱", "pink", rect(-510, -430, 510, 450, 25))
    p.cut("y", CEILING, 1840, "箱の中", rect(-480, -400, 480, 400), color="white")
    p.extrude("z", 450, 456, "看板", "white", rect(-460, 1610, 460, 1810, 30))
    p.extrude("z", 456, 462, "題名", "pink", text(0, 1680, "CLAW LAB", 84, align="center"))
    p.extrude("z", 456, 459, "副題", "ink", text(0, 1636, "メンダコ 入荷しました", 22, align="center"))
    lights = [circle(x, y, 9) for x in range(-480, 481, 60) for y in (1592, 1828)]
    p.extrude("z", 450, 458, "電球", "yellow", *lights)
    p.extrude("y", 1590, 1605, "レール", "steel", rect(-480, 378, 480, 392), rect(-480, -392, 480, -378))
    return p


def deck(api):
    p = Part(api, "Deck", COLORS)
    p.extrude("x", -500, 500, "操作台", "white", poly((690, 420), (740, 640), (DECK, 640), (DECK, 420)))
    p.fillet(14, [(0, DECK, 640), (0, 740, 640)], "手前の丸み")
    p.extrude("y", DECK, DECK + 1.5, "台の色", "deep", rect(-20, 450, 360, 625, 24))
    for x, _, label, _ in BUTTONS.values():
        if label:
            p.extrude("y", DECK + 1.5, DECK + 3, f"文字 {label}", "white", text(x, 616, label, 15, align="center"))
    # 硬貨の投入口。溝の横のボタンが、コインを入れる代わり
    p.extrude("y", DECK, DECK + 1.5, "投入口", "steel", rect(-350, 470, -205, 610, 12))
    p.cut("y", DECK - 2, DECK + 1.5, "投入口の溝", rect(-323, 510, -317, 570, 2), color="dark")
    p.extrude("y", DECK + 1.5, DECK + 2.5, "投入口の文字", "ink", text(-277, 598, "1 COIN 1 PLAY", 11, align="center"))
    p.extrude("y", DECK, DECK + 1, "クレジットの文字", "ink", text(-120, 598, "CREDIT", 13, align="center"))
    return p


def flap(api):
    p = Part(api, "Flap", COLORS)
    p.extrude("z", 426, 432, "ふた", "smoke", rect(-476, 502, -154, 660, 6))
    p.extrude("z", 432, 448, "取っ手", "steel", rect(-355, 512, -275, 524, 4))
    return p


def button(api, name):
    x, _, _, r = BUTTONS[name]
    p = Part(api, f"Button{name}", COLORS)
    p.revolve("y", [(0, DECK - 6), (r, DECK - 6), (r, DECK + 14), (r - 3, DECK + 18), (0, DECK + 18)], "ボタン", "yellow", center=(x, BUTTON_Z))  # fmt: skip
    return p


def ring(api, name):
    x, _, _, r = BUTTONS[name]
    p = Part(api, f"Ring{name}", COLORS)
    p.extrude("y", DECK + 1.5, DECK + 7, "輪", "lamp", circle(x, BUTTON_Z, r + 13), circle(x, BUTTON_Z, r + 3))
    return p


def credit(api):
    """クレジット表示の窓。数はアプリが 2 桁の 7 セグメントで映す。"""
    p = Part(api, "Credit", COLORS)
    p.extrude("y", DECK, DECK + 8, "窓", "rubber", rect(-170, 505, -70, 575, 5))
    return p


# ---------------------------------------------------------------- クレーン
def beam(api):
    x = HOME[0]
    p = Part(api, "Beam", COLORS)
    p.extrude("y", 1572, 1588, "けた", "steel", rect(x - 48, -395, x - 32, 395), rect(x + 32, -395, x + 48, 395))
    p.extrude(
        "y", 1572, 1588, "けたの端", "dark", rect(x - 60, 372, x + 60, 396, 4), rect(x - 60, -396, x + 60, -372, 4)
    )
    return p


def carriage(api):
    x, z = HOME
    p = Part(api, "Carriage", COLORS)
    p.extrude("y", 1536, 1571, "台車", "white", rect(x - 70, z - 55, x + 70, z + 55, 14), circle(x, z, 22))
    p.extrude("y", 1490, 1536, "筒の受け", "steel", circle(x, z, 30), circle(x, z, 22))
    return p


def tube(api):
    """昇降の筒の 1 段目。2 段目（ヘッドの棒）は、この中を下りる。"""
    p = Part(api, "Tube", COLORS)
    p.extrude("y", 1446, 1745, "外の筒", "steel", circle(*HOME, 20), circle(*HOME, 16.5))
    return p


def hub(api):
    x, z = HOME
    p = Part(api, "Hub", COLORS)
    dome = [(0, 1388), (62, 1388), (98, 1402), (98, 1409), (66, 1424), (40, 1440), (15, 1444), (0, 1444)]
    p.revolve("y", dome, "円盤", "white", center=HOME)
    p.extrude("y", 1444, 1705, "内の棒", "steel", circle(x, z, 15))
    p.revolve("y", [(98, 1400), (102, 1400), (102, 1411), (98, 1411)], "帯", "pink", center=HOME)
    for k in range(10):
        a = math.radians(36 * k + 18)
        p.revolve(
            "y", None, f"窓 {k + 1}", "yellow", center=(x + 82 * math.cos(a), z + 82 * math.sin(a)), ball=(1416, 6)
        )
    return p


def finger(api, side, index):
    """爪の、まっすぐな 1 区間（ぶつかる形は部品ごとの凸包なので、折れ目で部品を分ける）。index 3 が先の板。"""
    name = "Left" if side < 0 else "Right"
    x0, z0 = HOME
    at = lambda q: (x0 + side * (PIVOT[0] + q[0]), PIVOT[1] + q[1])
    p = Part(api, f"{name}{index + 1}", COLORS)
    if index < 3:
        a, b = ARM[index], ARM[index + 1]
        length = math.dist(a, b)
        n = ((b[1] - a[1]) / length * 5, (a[0] - b[0]) / length * 5)
        strip = [
            (a[0] + n[0], a[1] + n[1]),
            (b[0] + n[0], b[1] + n[1]),
            (b[0] - n[0], b[1] - n[1]),
            (a[0] - n[0], a[1] - n[1]),
        ]
        p.extrude("z", z0 - 16, z0 + 16, "板", "pink", poly(*map(at, strip)))
        p.extrude("z", z0 - 18, z0 + 18, "ピン", "steel", circle(*at(a), 8))
        return p
    a, (length, down) = ARM[3], TIP
    c, s = math.cos(math.radians(down)), math.sin(math.radians(down))
    b = (a[0] - length * c, a[1] - length * s)
    strip = [a, b, (b[0] + 4 * s, b[1] - 4 * c), (a[0] + 4 * s, a[1] - 4 * c)]
    p.extrude("z", z0 - 48, z0 + 48, "先の板", "steel", poly(*map(at, strip)))
    # 先のほうで幅を広げ、丸いものが前後へ転がり出ないようにする
    p.common("y", PIVOT[1] - 260, PIVOT[1], "先の形", poly(*[(at((q[0] + d, 0))[0], z0 + w) for q, d, w in ((a, 2, -24), (b, 22, -48), (b, -1, -40), (b, -1, 40), (b, 22, 48), (a, 2, 24))]))  # fmt: skip
    p.extrude("z", z0 - 18, z0 + 18, "ピン", "steel", circle(*at(a), 6))
    return p


# ---------------------------------------------------------------- 景品（底が y = 0、中心が原点）
SIZE = 0.85  # 下の寸法に掛ける、景品の大きさ


def ball(p, name, color, x, y, z, r):
    p.revolve("y", None, name, color, center=(SIZE * x, SIZE * z), ball=(SIZE * y, SIZE * r))


def turned(p, name, color, x, *pts):
    """(x, 0) を通る縦の軸の回転体。"""
    p.revolve("y", [(SIZE * r, SIZE * y) for r, y in pts], name, color, center=(SIZE * x, 0))


def mendako(api, name, color):
    p = Part(api, f"Mendako{name}", COLORS)
    # すそは宙に浮かせ、下に爪の入るすき間を作る
    turned(p, "体", color, 0, (0, 0), (36, 0), (56, 12), (75, 33), (77, 38), (73, 44), (50, 54), (0, 54))
    ball(p, "頭", color, 0, 58, 0, 53)
    for s in (-1, 1):
        ball(p, f"耳 {s}", color, s * 38, 102, 0, 14)
        ball(p, f"目 {s}", "rubber", s * 20, 68, 48, 6.5)
        ball(p, f"ほほ {s}", "#f7a8b8/matte", s * 34, 57, 41, 6)
    return p


def bear(api, name, color):
    p = Part(api, f"Bear{name}", COLORS)
    ball(p, "体", color, 0, 42, 0, 42)
    ball(p, "頭", color, 0, 98, 4, 36)
    ball(p, "鼻先", "cream", 0, 90, 34, 14)
    ball(p, "鼻", "rubber", 0, 95, 46, 5)
    ball(p, "おなか", "cream", 0, 42, 13, 32)
    for s in (-1, 1):
        ball(p, f"耳 {s}", color, s * 27, 126, 2, 12)
        ball(p, f"目 {s}", "rubber", s * 14, 107, 35, 4.5)
        ball(p, f"手 {s}", color, s * 40, 56, 16, 14)
        ball(p, f"足 {s}", color, s * 26, 15, 34, 15)
    return p


def cat(api, name, color):
    p = Part(api, f"Cat{name}", COLORS)
    ball(p, "頭", color, 0, 54, 0, 54)
    for s in (-1, 1):
        turned(p, f"耳 {s}", color, s * 30, (0, 80), (22, 80), (3, 126), (0, 126))
        ball(p, f"目 {s}", "rubber", s * 20, 62, 48, 6)
        ball(p, f"ほほ {s}", "white", s * 8, 47, 48, 9)
    ball(p, "鼻", "#f08ca0/gloss", 0, 53, 56, 4)
    return p


def snack(api, name, color):
    p = Part(api, f"Snack{name}", COLORS)
    w, h, d = (SIZE * v for v in (62, 88, 32))
    p.extrude("z", -d, d, "箱", color, rect(-w, 0, w, h, 3))
    p.extrude("z", d, d + 0.6, "ラベル", "cream", circle(0, h / 2, 0.4 * h))
    p.extrude("z", d + 0.6, d + 1.2, "文字", "ink", text(0, h / 2 - 7, name, 14, align="center"))
    return p


PRIZES = [
    (mendako, "Red", "#d8442f/matte"),
    (mendako, "Yellow", "#f2c12e/matte"),
    (mendako, "Pink", "#f3a0b4/matte"),
    (mendako, "Blue", "#8fd0ec/matte"),
    (mendako, "Violet", "#a98ad8/matte"),
    (bear, "Brown", "#9a6a43/matte"),
    (bear, "White", "#efe9df/matte"),
    (cat, "Gray", "#8d939c/matte"),
    (cat, "Orange", "#eb9a4a/matte"),
    (snack, "CAD", "#2f6fd0/gloss"),
    (snack, "BREP", "#e0533a/gloss"),
]
PLUSH = 0.06  # 景品の密度（g/cm³）。綿の入った人形くらい


def places():
    """景品を置く所（X, Z）。開いた爪が左右の隣や取り出し口の囲いに当たらないよう、列を互い違いにする。"""
    rows = {225: (15, 230), 75: (120, 295), -75: (-290, -65, 170), -225: (-180, 45, 270)}
    return [(x, z) for z, row in rows.items() for x in row]


def placed():
    """[(部品の名前, 何個目か, 位置, 向き), …]。並べ方は、いつも同じ。"""
    out, count = [], {}
    for k, (x, z) in enumerate(places()):
        build, name, _ = PRIZES[(k * 7) % len(PRIZES)]
        part = {mendako: "Mendako", bear: "Bear", cat: "Cat", snack: "Snack"}[build] + name
        count[part] = count.get(part, 0) + 1
        out.append((part, count[part], (x, FLOOR + 1, z), (k * 37) % 70 - 35))
    return out


MACHINE = [
    "Pedestal",
    "Playfield",
    "Guard",
    "Frame",
    "Glass",
    "Head",
    "Deck",
    "Credit",
    "Flap",
    "Beam",
    "Carriage",
    "Tube",
    "Hub",
]
FINGERS = {side: [f"{side}{i}" for i in range(1, 5)] for side in ("Left", "Right")}


def motions(asm, parts):
    x, z = HOME
    asm.motion("hinge", "取り出し口のふた", ["Flap"], [(parts["Flap"], (-315, 660, 429)), (parts["Flap"], (-315, 580, 426))], (-1, 0, 0), max=100)  # fmt: skip
    slide = lambda name, part, at, way, **p: asm.motion("slide", name, [part], [(parts[part], at)], way, **p)
    right = slide("左右", "Beam", (x + 48, 1580, 0), (1, 0, 0), max=600, speed=150)
    back = slide("前後", "Carriage", (x, 1550, z - 55), (0, 0, -1), max=520, speed=150, on=right)
    down = slide("昇降 1", "Tube", (x + 18, 1446, z), (0, -1, 0), max=DROP / 2, speed=110, on=back)
    hang = slide("昇降 2", "Hub", (x, 1388, z), (0, -1, 0), max=DROP / 2, speed=110, on=down)
    grip = []
    for side, s in (("Left", -1), ("Right", 1)):
        pin = (parts[f"{side}1"], (x + s * PIVOT[0], PIVOT[1] + 8, z))
        name = "左の爪" if s < 0 else "右の爪"
        grip.append(asm.motion("hinge", name, FINGERS[side], [pin], (0, 0, s), max=45, force=GRIP, speed=60, on=hang))
    keys = []
    for name, (at, title, _, _) in BUTTONS.items():
        top = (parts[f"Button{name}"], (at, DECK + 18, BUTTON_Z))
        keys.append(asm.motion("button", title, [f"Button{name}"], [top], (0, -1, 0), max=9, lamps={f"Ring{name}": "#ffb000"}))  # fmt: skip
    to = lambda ids, v: {"do": "move", "to": dict.fromkeys(ids, v)}
    wait = lambda s: {"do": "wait", "seconds": s}
    asm.call(
        "asm.sequence",
        steps=[
            {"do": "coin", "button": keys[0], "display": ["Credit<1>", parts["Credit"].face(-120, DECK + 8, 540)]},
            {"do": "hold", "button": keys[1], "motion": right},
            {"do": "hold", "button": keys[2], "motion": back},
            to(grip, OPEN),
            to([down, hang], DROP / 2),
            to(grip, 0),
            wait(0.3),
            to([down, hang], 0),
            to([right, back], 0),
            wait(0.4),
            to(grip, OPEN),
            wait(0.8),
            to(grip, 0),
        ],
    )


GRIP = 1000  # 爪の押しつける力の上限（N·mm）

if __name__ == "__main__":
    from sample_kit import turn

    with new_api() as api:
        builders = [pedestal, playfield, guard, frame, glass, head, deck, credit, flap, beam, carriage, tube, hub]
        builders += [(f, n) for f in (button, ring) for n in BUTTONS]
        builders += [(finger, s, i) for s in (-1, 1) for i in range(4)] + PRIZES
        parts = make_parts(api, HERE, builders)
        asm = Machine(api, "Crane_asm")
        moving = [f"{kind}{n}" for kind in ("Button", "Ring") for n in BUTTONS] + FINGERS["Left"] + FINGERS["Right"]
        for name in MACHINE + moving:
            asm.place(parts[name])
        loose = [asm.place(parts[name], at, turn("y", deg)) for name, _, at, deg in placed()]
        asm.report()
        motions(asm, parts)
        asm.call("asm.loose", parts=loose, density=PLUSH)
        save(api, HERE, {asm.name: asm})
        asm.export(HERE, "Crane", quality="standard")
        print(f"景品 {len(loose)} 個、下ろす長さ {DROP:.1f} mm")
