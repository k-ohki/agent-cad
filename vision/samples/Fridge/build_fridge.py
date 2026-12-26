"""Vision Pro で手で動かす作例: 6 ドアの冷蔵庫（観音開きの扉、4 つの引き出し、手で取り出せる食べ物）。

    python vision/samples/Fridge/build_fridge.py

CAD データと、アプリで開く Fridge.cadscene を作る。動き（軸・範囲・ボタンのはたらき）と自由な部品も CAD データに入っていて、
アセンブリの画面の「動きの設定」で変えられる。

座標: X = 左右、Y = 高さ（床が 0）、Z = 手前。単位は mm。左の扉の部品の名前は L、右は R で終わる。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..")]
from motions import Machine
from sample_kit import Part, chain, circle, make_parts, new_api, poly, rect, save, text, turn, via

COLORS = {
    "steel": "#b4babf/metal",
    "graphite": "#3d4146/gloss",
    "liner": "#f4f6f7/gloss",
    "seal": "#8b9197/matte",
    "black": "#101216/gloss",
    "vent": "#5c6268/matte",
    "clear": "#d6eaf2/glass",
    "key": "#2a2e34/gloss",
    "ink": "#dfe9f2",
    "lamp": "#565b61/gloss",
    "led": "#e6e4dc/matte",
    "leaf": "#4f8f3a/matte",
    "white": "#f6f4ee/matte",
}

# 外形は、市販の 6 ドア冷蔵庫（500 L 級。幅 685・奥行 699・高さ 1833 mm。取っ手は含まない）に合わせた。
# 段の並び（観音開きの冷蔵室・製氷室と上段冷凍室・野菜室・冷凍室）も同じ。庫内の寸法は公表されていないので、外形から割り付けた
HALF, TOP, BACK, FRAME = 342.5, 1813, -369, 265  # 箱の半分の幅・上端（蝶番のふたは、この 20 mm 上まで）・背面・前の縁
ROOM = (315, -290)  # 庫内の半分の幅と、奥の壁
FACE, FRONT = 270, 330  # 扉と引き出しの前板の、裏と表
GAP = 2  # 前板どうしのすき間の半分
# 段の境目（前板の下端と上端）: 冷凍室・野菜室・製氷室と上段冷凍室・冷蔵室
LEVELS = {"Freezer": (45, 425), "Vegetable": (425, 745), "Ice": (745, 965), "Fridge": (965, TOP)}
PIN = (331, 282)  # 扉の蝶番のピン（中心からの距離、Z）
POCKETS = {1010: 120, 1350: 90, 1580: 80}  # 扉のポケットの底の高さと、深さ。下の段は、瓶を持ち上げて抜ける高さを空ける
POCKET = (36, 300, 140)  # ポケットの、中心側の端・外側の端・奥の端（Z）
SHELVES = (1150, 1345, 1560)  # ガラスの棚の上面
SHELF_Z = 115  # 棚の前の端
KEYS = {"Cool": ("急冷", 1470), "Ice": ("製氷", 1430), "Eco": ("節電", 1390), "Open": ("両開き", 1350)}
PANEL_X = -175  # 操作パネルの中心
SIDES = {"L": -1, "R": 1}


def span(s, a, b):
    """中心から a..b の範囲を、側 s（−1 = 左）の X の範囲にする。"""
    return (a, b) if s > 0 else (-b, -a)


def block(s, a, b, q0, q1, r=0.0):
    x0, x1 = span(s, a, b)
    return rect(x0, q0, x1, q1, r)


# ---------------------------------------------------------------- 箱
def cabinet(api):
    p = Part(api, "Cabinet", COLORS)
    p.extrude("z", BACK, FRAME, "箱", "graphite", rect(-HALF, 30, HALF, TOP, 6))
    w = ROOM[0]
    rooms = {"冷蔵室": rect(-w, 980, w, 1780, 14), "製氷室": rect(-w, 760, -12, 950, 8), "上段冷凍室": rect(12, 760, w, 950, 8),
             "野菜室": rect(-w, 440, w, 730, 8), "冷凍室": rect(-w, 70, w, 410, 8)}  # fmt: skip
    for name, outline in rooms.items():
        p.cut("z", ROOM[1], FRAME, name, outline, color="liner")
    p.extrude("z", FRAME - 25, FRAME + 15, "足元の格子", "black", rect(-HALF + 5, 4, HALF - 5, 38))
    p.cut(
        "z",
        FRAME + 8,
        FRAME + 15,
        "格子の溝",
        *[rect(x, 12, x + 34, 30, 3) for x in range(-320, 300, 42)],
        color="vent",
    )
    p.extrude("y", 0, 30, "脚", "black", *[circle(x, z, 18) for x in (-300, 300) for z in (-280, 200)])
    # 蝶番のふた。前の端が、扉のピンの上にかぶさる
    p.extrude(
        "y", TOP, TOP + 20, "蝶番の台", "graphite", *[block(s, 285, HALF, 170, FRAME - 3, 4) for s in SIDES.values()]
    )
    p.extrude(
        "y", TOP + 8, TOP + 20, "蝶番のふた", "graphite", *[block(s, 285, HALF, 200, 310, 4) for s in SIDES.values()]
    )
    return p


def cooler(api):
    """冷蔵室の奥の、冷気の吹き出し口のある金属の板。"""
    p = Part(api, "Cooler", COLORS)
    p.extrude("z", ROOM[1], ROOM[1] + 6, "板", "steel", rect(-190, 1165, 190, 1765, 10))
    slots = [rect(x, y, x + 70, y + 7, 3) for y in (1300, 1318, 1515, 1533, 1735, 1753) for x in (-160, -35, 90)]
    p.cut("z", ROOM[1] + 2, ROOM[1] + 6, "吹き出し口", *slots, color="vent")
    return p


def shelves(api):
    p = Part(api, "Shelves", COLORS)
    for i, y in enumerate(SHELVES):
        p.extrude("y", y - 6, y, f"棚 {i + 1}", "clear", rect(-ROOM[0] + 1, ROOM[1] + 8, ROOM[0] - 1, SHELF_Z))
    return p


def rails(api):
    p = Part(api, "Rails", COLORS)
    for i, y in enumerate(SHELVES):
        p.extrude("z", SHELF_Z, SHELF_Z + 8, f"棚の縁 {i + 1}", "steel", rect(-ROOM[0] + 1, y - 9, ROOM[0] - 1, y + 5))
    return p


def led(api, side):
    """扉の側ごとの庫内灯: 横の壁の縦の帯と、天井の板。"""
    s = SIDES[side]
    p = Part(api, f"Led{side}", COLORS)
    p.extrude("y", 1000, 1765, "縦の帯", "led", block(s, ROOM[0] - 4, ROOM[0], 126, 137))
    p.extrude("y", 1773, 1780, "天井の灯", "led", block(s, 8, 220, -60, 40, 6))
    return p


# ---------------------------------------------------------------- 扉と引き出し
def front(p, x0, x1, y0, y1):
    """前板。表の縁を丸める。裏にはパッキンが付く。"""
    x0, x1, y0, y1 = x0 + GAP, x1 - GAP, y0 + GAP, y1 - GAP
    p.extrude("z", FACE, FRONT, "前板", "steel", rect(x0, y0, x1, y1))
    x, y = (x0 + x1) / 2, (y0 + y1) / 2
    p.fillet(5, [(x, y0, FRONT), (x, y1, FRONT), (x0, y, FRONT), (x1, y, FRONT)], "縁の丸み")
    p.extrude(
        "z",
        FACE - 5,
        FACE,
        "パッキン",
        "seal",
        rect(x0 + 9, y0 + 9, x1 - 9, y1 - 9),
        rect(x0 + 20, y0 + 20, x1 - 20, y1 - 20),
    )


def bar(p, vertical, a, b, other):
    """取っ手: 両端の脚と、丸みのある棒。"""
    box = lambda lo, hi, w: rect(other - w, lo, other + w, hi, 4) if vertical else rect(lo, other - w, hi, other + w, 4)
    p.extrude("z", FRONT, FRONT + 34, "取っ手の脚", "steel", box(a + 12, a + 30, 7), box(b - 30, b - 12, 7))
    p.extrude("z", FRONT + 30, FRONT + 46, "取っ手", "steel", box(a, b, 9))


def door(api, side):
    s, (y0, y1) = SIDES[side], LEVELS["Fridge"]
    p = Part(api, f"Door{side}", COLORS)
    front(p, *span(s, 0, HALF), y0, y1)
    p.extrude("z", FACE - 30, FACE, "内張り", "liner", block(s, 24, 305, 992, 1772, 12))
    p.cut("z", FACE - 30, FACE - 8, "内張りのくぼみ", block(s, 34, 295, 1002, 1762, 8), color="liner")
    p.extrude("y", y1 - GAP, y1 + 6, "蝶番のピン", "steel", circle(s * PIN[0], PIN[1], 6))
    bar(p, True, 1040, 1300, s * 40)
    return p


def pockets(api, side):
    """扉のポケット（透明）。前の壁は、庫内の側にある。"""
    s, (a, b, z) = SIDES[side], POCKET
    p = Part(api, f"Pockets{side}", COLORS)
    for i, (y, h) in enumerate(POCKETS.items()):
        p.extrude("y", y, y + h, f"ポケット {i + 1}", "clear", block(s, a, b, z, FACE - 8, 6))
        p.cut("y", y + 6, y + h, f"ポケット {i + 1} の中", block(s, a + 6, b - 6, z + 6, FACE - 14, 3), color="clear")
    return p


def drawer(api, name):
    """引き出し: 前板・取っ手と、上の開いた箱。"""
    room = {"Ice": "Ice", "Top": "Ice"}.get(name, name)
    (y0, y1), w = LEVELS[room], ROOM[0] - 12
    x0, x1 = {"Ice": (-HALF, 0), "Top": (0, HALF)}.get(name, (-HALF, HALF))
    a, b = {"Ice": (-w, -24), "Top": (24, w)}.get(name, (-w, w))
    p = Part(api, f"Drawer{name}", COLORS)
    front(p, x0, x1, y0, y1)
    p.extrude("y", y0 + 36, y1 - 50, "箱", "liner", rect(a, ROOM[1] + 25, b, FACE, 10))
    p.cut("y", y0 + 42, y1 - 50, "箱の中", rect(a + 6, ROOM[1] + 31, b - 6, FACE - 6, 6), color="liner")
    middle = (x0 + x1) / 2
    reach = 90 if room == "Ice" else 190
    bar(p, False, middle - reach, middle + reach, y1 - 40)
    return p


def chilled(api):
    """棚の下の、透明なチルドケース。"""
    p = Part(api, "Chilled", COLORS)
    w, z0 = ROOM[0] - 10, ROOM[1] + 20
    p.extrude("y", 984, 1128, "ケース", "clear", rect(-w, z0, w, SHELF_Z, 8))
    p.cut("y", 990, 1128, "ケースの中", rect(-w + 6, z0 + 6, w - 6, SHELF_Z - 6, 4), color="clear")
    return p


def chilled_grip(api):
    p = Part(api, "ChilledGrip", COLORS)
    p.extrude("z", SHELF_Z, SHELF_Z + 12, "手掛け", "steel", rect(-ROOM[0] + 10, 1106, ROOM[0] - 10, 1130, 3))
    p.extrude("z", SHELF_Z + 12, SHELF_Z + 12.5, "文字", "black", text(0, 1113, "チルド", 10, align="center"))
    return p


# ---------------------------------------------------------------- 操作パネル（左の扉）
def panel(api):
    p = Part(api, "Panel", COLORS)
    p.extrude("z", FRONT, FRONT + 2, "ガラスの板", "black", rect(PANEL_X - 62, 1325, PANEL_X + 62, 1600, 10))
    for x, name, value in ((-28, "冷蔵", "3°"), (28, "冷凍", "-18°")):
        p.extrude(
            "z", FRONT + 2, FRONT + 2.3, f"{name}の温度", "ink", text(PANEL_X + x, 1535, value, 18, align="center")
        )
        p.extrude("z", FRONT + 2, FRONT + 2.3, f"{name}の文字", "ink", text(PANEL_X + x, 1565, name, 9, align="center"))
    p.extrude("z", FRONT + 2, FRONT + 2.3, "区切り", "vent", rect(PANEL_X - 48, 1510, PANEL_X + 48, 1511))
    return p


def key(api, name):
    label, y = KEYS[name]
    p = Part(api, f"Key{name}", COLORS)
    p.extrude("z", FRONT + 2, FRONT + 6, "ボタン", "key", rect(PANEL_X - 50, y - 15, PANEL_X + 50, y + 15, 8))
    p.extrude("z", FRONT + 6, FRONT + 6.3, "文字", "ink", text(PANEL_X + 8, y - 5, label, 11, align="center"))
    return p


def lamp(api, name):
    """ボタンの左の端の表示灯。ボタンといっしょに押し込まれるよう、ボタンの上に載る。"""
    p = Part(api, f"Lamp{name}", COLORS)
    p.extrude("z", FRONT + 6, FRONT + 7, "表示灯", "lamp", circle(PANEL_X - 36, KEYS[name][1], 4))
    return p


# ---------------------------------------------------------------- 食べ物（底が y = 0、中心が原点）
def ball(p, name, color, x, y, z, r):
    p.revolve("y", None, name, color, center=(x, z), ball=(y, r))


def turned(p, name, color, *pts, x=0, z=0):
    p.revolve("y", list(pts), name, color, center=(x, z))


def milk(api):
    p = Part(api, "Milk", COLORS)
    p.extrude(
        "x",
        -35,
        35,
        "紙の箱",
        "white",
        poly((0, -35), (0, 35), (145, 35), (178, 3), (190, 3), (190, -3), (178, -3), (145, -35)),
    )
    p.extrude("z", 35, 35.5, "帯", "#2f77c9/matte", rect(-35, 12, 35, 70))
    p.extrude("z", 35.5, 36, "文字", "#ffffff/matte", text(0, 32, "牛乳", 17, align="center"))
    p.extrude("z", 35, 35.5, "銘柄", "#2f77c9/matte", text(0, 100, "AgentMILK", 8, align="center"))
    return p


def bottle(api, name, liquid, cap, label):
    p = Part(api, name, COLORS)
    turned(p, "びん", liquid, (0, 0), (30, 0), (33, 4), (33, 128), (26, 150), (13, 172), (13, 188), (0, 188))
    turned(p, "ふた", cap, (0, 188), (15, 188), (15, 202), (0, 202))
    turned(p, "ラベル", label, (32, 45), (33.6, 45), (33.6, 105), (32, 105))
    return p


def can(api):
    p = Part(api, "Can", COLORS)
    turned(
        p,
        "缶",
        "steel",
        (0, 4),
        (24, 0),
        (27, 0),
        (33, 8),
        (33, 108),
        (27, 118),
        (26, 122),
        (25, 122),
        (25, 119),
        (0, 119),
    )
    turned(p, "胴の色", "#c8262e/gloss", (32, 12), (33.4, 12), (33.4, 104), (32, 104))
    p.extrude("y", 119, 120.5, "つまみ", "steel", rect(-6, -4, 6, 16, 5))
    return p


def eggs(api):
    p = Part(api, "Eggs", COLORS)
    p.extrude("y", 0, 24, "紙の台", "#b9b2a4/matte", rect(-78, -52, 78, 52, 10))
    for i in range(6):
        ball(p, f"卵 {i + 1}", "#ecd2b4/matte", -50 + 50 * (i % 3), 34, -25 + 50 * (i // 3), 21)
    return p


def cake(api):
    p = Part(api, "Cake", COLORS)
    turned(p, "皿", "liner", (0, 0), (60, 0), (105, 7), (105, 10), (0, 10))
    turned(p, "クリーム", "#fff8ec/matte", (0, 10), (82, 10), (82, 68), (78, 72), (0, 72))
    for y, name in ((30, "下"), (50, "上")):
        turned(p, f"{name}の層", "#f0a53c/matte", (80, y), (82.6, y), (82.6, y + 8), (80, y + 8))
    for k in range(8):
        a = math.radians(45 * k)
        turned(
            p,
            f"いちご {k + 1}",
            "#d8232f/gloss",
            (0, 72),
            (11, 72),
            (12, 78),
            (7, 91),
            (0, 97),
            x=58 * math.cos(a),
            z=58 * math.sin(a),
        )
    return p


def pudding(api):
    p = Part(api, "Pudding", COLORS)
    turned(p, "容器", "#f6d77a/gloss", (0, 0), (27, 0), (35, 56), (0, 56))
    turned(p, "カラメル", "#7a3b12/gloss", (0, 0), (27, 0), (28.6, 11), (0, 11))
    turned(p, "ふた", "#ffffff/gloss", (0, 56), (38, 56), (38, 59), (0, 59))
    p.extrude("y", 59, 59.4, "文字", "#c0392b/matte", text(0, 5, "プリン", 11, align="center"))
    return p


def cheese(api):
    p = Part(api, "Cheese", COLORS)
    p.extrude("y", 0, 42, "チーズ", "#f5c542/matte", poly((-55, -32), (-55, 32), (55, 0)))
    for i, (x, y, z, r) in enumerate(
        ((-20, 42, 4, 9), (8, 42, -4, 6), (-42, 42, -14, 6), (-55, 18, 8, 8), (-55, 26, -14, 6))
    ):
        p.revolve("y", None, f"穴 {i + 1}", "#dba520/matte", center=(x, z), ball=(y, r), op="cut")
    return p


def onigiri(api):
    p = Part(api, "Onigiri", COLORS)
    p.extrude("z", -17, 17, "ごはん", "white", chain((-26, 0), (26, 0), via((37, 6), (36, 18)), (12, 60), via((0, 68), (-12, 60)), (-36, 18), via((-37, 6), (-26, 0))))  # fmt: skip
    p.extrude("z", -17.8, 17.8, "のり", "#1d2a22/matte", rect(-14, 0, 14, 30))
    return p


def round_food(api, name, color, r, squash, leaf):
    """丸い野菜・果物: 上下を少しつぶした玉と、へた。"""
    p = Part(api, name, COLORS)
    h = r * squash
    ring = [(r * math.sin(math.pi * k / 16), h - h * math.cos(math.pi * k / 16)) for k in range(1, 16)]
    turned(p, "実", color, (0, 2), *ring, (0, 2 * h - 4))
    turned(p, "へた", leaf, (0, 2 * h - 6), (3, 2 * h - 6), (2, 2 * h + 8), (0, 2 * h + 8))
    return p


def lettuce(api):
    p = Part(api, "Lettuce", COLORS)
    ball(p, "玉", "#a9d06a/matte", 0, 62, 0, 62)
    for k in range(7):
        a = math.radians(360 / 7 * k)
        color = ("#8fc152/matte", "#7db445/matte")[k % 2]
        ball(p, f"葉 {k + 1}", color, 26 * math.cos(a), 50, 26 * math.sin(a), 46)
    return p


def carrot(api):
    p = Part(api, "Carrot", COLORS)
    p.revolve("x", [(0, -80), (4, -78), (16, 40), (19, 58), (14, 68), (0, 70)], "根", "#ee7a24/matte", center=(19, 0))
    for s in (-1, 0, 1):
        p.revolve("x", [(0, 66), (4, 66), (6, 88), (0, 104 - 6 * abs(s))], f"葉 {s}", "leaf", center=(19, 7 * s))
    return p


def ice_cube(api):
    p = Part(api, "IceCube", COLORS)
    p.extrude("y", 0, 27, "氷", "#e4f4fb/glass", rect(-14, -14, 14, 14, 4))
    return p


def ice_cream(api, name, color):
    p = Part(api, f"IceCream{name}", COLORS)
    turned(p, "カップ", "white", (0, 0), (31, 0), (39, 54), (0, 54))
    turned(p, "帯", color, (32, 12), (33.6, 12), (38.2, 42), (32, 42))
    turned(p, "ふた", color, (0, 54), (42, 54), (42, 62), (0, 62))
    p.extrude("y", 62, 62.4, "文字", "white", text(0, 6, "ICE", 14, align="center"))
    return p


def pizza(api):
    p = Part(api, "Pizza", COLORS)
    p.extrude("y", 0, 32, "箱", "#c7402d/gloss", rect(-110, -110, 110, 110, 3))
    p.extrude("y", 32, 32.4, "絵の生地", "#e8b65a/matte", circle(0, -14, 74))
    p.extrude("y", 32.4, 32.8, "絵のチーズ", "#f7dc7c/matte", circle(0, -14, 64))
    spots = [(-30, -40), (24, -44), (0, -6), (-36, 12), (36, 6), (6, 30)]
    p.extrude("y", 32.8, 33.2, "絵のサラミ", "#b8322a/matte", *[circle(x, z, 11) for x, z in spots])
    p.extrude("y", 32, 32.6, "文字", "white", text(0, 98, "PIZZA", 20, align="center"))
    return p


FOODS = [
    milk,
    (bottle, "Tea", "#5f8f2f/gloss", "#e9f0dc/gloss", "#f4f7e8/matte"),
    (bottle, "Juice", "#f08a1c/gloss", "#2f7d32/gloss", "#fff3d6/matte"),
    (bottle, "Water", "#bfe3f5/glass", "#2f77c9/gloss", "#2f77c9/matte"),
    can, eggs, cake, pudding, cheese, onigiri,
    (round_food, "Apple", "#c9252b/gloss", 38, 0.92, "#5b3a1e/matte"),
    (round_food, "Tomato", "#e0402c/gloss", 32, 0.82, "leaf"),
    (round_food, "Orange", "#f0902a/matte", 36, 0.95, "leaf"),
    lettuce, carrot, ice_cube,
    (ice_cream, "Vanilla", "#e7c46a/gloss"), (ice_cream, "Berry", "#d0567f/gloss"), (ice_cream, "Mint", "#59b8a4/gloss"),
    pizza,
]  # fmt: skip


def placed():
    """[(部品の名前, 底の中心, 向き, 密度 g/cm³), …]。底は、載る面の 1 mm 上。"""
    low, middle, top = (y + 1 for y in SHELVES)
    deep, shallow, _ = (y + 7 for y in POCKETS)
    ice, veg, cold, case = LEVELS["Ice"][0] + 43, LEVELS["Vegetable"][0] + 43, LEVELS["Freezer"][0] + 43, 991
    out = [
        ("Cake", (-150, top, -90), 0, 0.4), ("Can", (60, top, 40), 20, 1), ("Can", (135, top, 40), -15, 1), ("Can", (210, top, 40), 5, 1),
        ("Can", (98, top, -50), 0, 1), ("Can", (173, top, -50), 0, 1),
        ("Eggs", (-190, middle, -20), 0, 0.6), ("Pudding", (0, middle, 40), 0, 1), ("Pudding", (85, middle, 30), 25, 1),
        ("Pudding", (42, middle, -50), 0, 1), ("Apple", (190, middle, 30), 0, 0.8), ("Apple", (255, middle, -40), 40, 0.8),
        ("Onigiri", (-200, low, 50), 0, 0.8), ("Onigiri", (-200, low, 0), 0, 0.8), ("Can", (-60, low, 20), 0, 1), ("Can", (20, low, -20), 0, 1),
        ("Cheese", (-140, case, -40), 20, 1), ("Tomato", (90, case, 30), 0, 1),
        ("Milk", (-90, deep, 202), 180, 1), ("Tea", (-180, deep, 202), 0, 1), ("Water", (-255, deep, 202), 0, 1),
        ("Water", (90, deep, 202), 0, 1), ("Juice", (180, deep, 202), 0, 1), ("Can", (120, shallow, 202), 0, 1), ("Can", (210, shallow, 202), 0, 1),
        ("Lettuce", (-180, veg, 60), 0, 0.3), ("Tomato", (-40, veg, 160), 0, 1), ("Tomato", (30, veg, 150), 0, 1), ("Tomato", (-10, veg, 80), 0, 1),
        ("Orange", (130, veg, 160), 0, 0.9), ("Orange", (210, veg, 140), 0, 0.9), ("Carrot", (170, veg, 40), 10, 0.9), ("Carrot", (170, veg, -20), -8, 0.9),
        ("IceCreamVanilla", (100, ice, 180), 0, 0.6), ("IceCreamBerry", (200, ice, 180), 0, 0.6), ("IceCreamMint", (150, ice, 80), 0, 0.6),
        ("Pizza", (-140, cold, 110), 0, 0.3), ("IceCreamVanilla", (100, cold, 180), 0, 0.6), ("IceCreamBerry", (200, cold, 150), 0, 0.6),
    ]  # fmt: skip
    cubes = [(x, z) for z in (190, 145, 100) for x in (-230, -185, -140, -95)]
    return out + [("IceCube", (x, ice, z), (x * z) % 60 - 30, 0.92) for x, z in cubes]


FIXED = ["Cabinet", "Cooler", "Shelves", "Rails", "LedL", "LedR"]
LEFT = ["DoorL", "PocketsL", "Panel"]
RIGHT = ["DoorR", "PocketsR"]
DRAWERS = {"Ice": "製氷室", "Top": "上段冷凍室", "Vegetable": "野菜室", "Freezer": "冷凍室"}
LAMPS = {"Cool": "#4db8ff", "Ice": "#d9f2ff", "Eco": "#5dff9b"}


def motions(asm, parts):
    doors = []
    for side, name, members in (("L", "左の扉", LEFT), ("R", "右の扉", RIGHT)):
        s = SIDES[side]
        pin = (parts[f"Door{side}"], (s * (PIN[0] + 6), TOP + 3, PIN[1]))
        doors.append(asm.motion("hinge", name, members, [pin], (0, s, 0), {f"Led{side}": "#fff3d6"}, max=115, speed=75))
    slide = lambda name, members, part, at, far: asm.motion(
        "slide", name, members, [(parts[part], at)], (0, 0, 1), max=far
    )
    slide("チルドケース", ["Chilled", "ChilledGrip"], "ChilledGrip", (200, 1118, SHELF_Z + 12), 230)
    for name, label in DRAWERS.items():
        y = sum(LEVELS["Ice" if name == "Top" else name]) / 2
        slide(label, [f"Drawer{name}"], f"Drawer{name}", ({"Ice": -170, "Top": 170}.get(name, 0), y, FRONT), 430)
    for name, (label, y) in KEYS.items():
        top = (parts[f"Key{name}"], (PANEL_X + 46, y, FRONT + 6))
        extra = dict(drives=doors) if name == "Open" else dict(latching=True, lamps={f"Lamp{name}": LAMPS[name]})
        members = [f"Key{name}"] + ([f"Lamp{name}"] if name in LAMPS else [])
        asm.motion("button", label, members, [top], (0, 0, -1), max=2.5, on=doors[0], **extra)


if __name__ == "__main__":
    with new_api() as api:
        builders = [cabinet, cooler, shelves, rails, chilled, chilled_grip, panel]
        builders += [(f, side) for f in (led, door, pockets) for side in SIDES]
        builders += [(drawer, n) for n in DRAWERS] + [(key, n) for n in KEYS] + [(lamp, n) for n in LAMPS] + FOODS
        parts = make_parts(api, HERE, builders)
        asm = Machine(api, "Fridge_asm")
        moving = [
            "Chilled",
            "ChilledGrip",
            *[f"Drawer{n}" for n in DRAWERS],
            *[f"Key{n}" for n in KEYS],
            *[f"Lamp{n}" for n in LAMPS],
        ]
        for name in FIXED + LEFT + RIGHT + moving:
            asm.place(parts[name])
        loose = {}
        for name, at, deg, density in placed():
            loose.setdefault(density, []).append(asm.place(parts[name], at, turn("y", deg)))
        asm.report()
        print("干渉:", asm.interference())
        motions(asm, parts)
        for density, names in loose.items():
            asm.call("asm.loose", parts=names, density=density)
        save(api, HERE, {asm.name: asm})
        asm.export(HERE, "Fridge", quality="standard")
        print("食べ物", sum(map(len, loose.values())), "個")
