"""サーボモータ付きの 2 段遊星減速機（減速比 20）を作る。

    python Data/Gearbox/build_gearbox.py

軸 = Z（出力 = +Z）。モジュール 1.5 のインボリュート歯車（圧力角 20°）で、内歯車（72 枚）は 2 段で共通。
1 段目: 太陽 18・遊星 27 × 3（比 1 + 72/18 = 5）、2 段目: 太陽 24・遊星 24 × 4（比 1 + 72/24 = 4）。
軸受は玉と保持器、モータは固定子の巻線・回転子の磁石・回転検出器まで中身がある。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

M = 1.5  # モジュール
RING = 72
STAGES = [
    dict(sun=18, planet=27, count=3, angle=0.0, z=(-32, -13)),
    dict(sun=24, planet=24, count=4, angle=2.5, z=(3, 28)),
]
ARM = [M * (s["sun"] + s["planet"]) / 2 for s in STAGES]  # 遊星の軸の半径（33.75・36）
RATIO = [1 + RING / s["sun"] for s in STAGES]
PIN = 5.0
BIG = (30.0, 47.5, 13.0, 13, 5.0)  # 出力軸の軸受: 内径の半径・外径の半径・幅・玉の数・玉の半径
SMALL = (8.0, 17.5, 10.0, 8, 3.2)  # モータの軸受

COLORS = {
    "case": "#3c4654", "flange": "#aeb6c0", "steel": "#c9ced6", "gear": "#b9a37a", "sun": "#d6dbe2", "carrier": "#8f99a6",
    "bronze": "#b9793f", "chrome": "#e6e9ee", "ball": "#eef1f5", "cage": "#c8963c", "motor": "#22262c", "copper": "#c56a34",
    "core": "#8a9099", "magnet": "#5b616b", "seal": "#2b2320", "bolt": "#31353c", "label": "#c43a2c", "board": "#2f6b46",
    "plug": "#d8dce2",
}  # fmt: skip


def inv(a):
    return math.tan(a) - a


def involute(z, m, phase=0.0, center=(0.0, 0.0), add=1.0, ded=1.25, slack=0.02, steps=4):
    """インボリュート歯車の輪郭（圧力角 20°）。phase = 最初の歯の角度（度）。slack = 歯を薄くする量（m 倍）。
    内歯車は、add と ded を入れ替えたこの輪郭をくり抜く（歯みぞの形 = 相手の歯の形）。"""
    a0 = math.radians(20)
    r, base = m * z / 2, m * z / 2 * math.cos(a0)
    tip, root = r + add * m, r - ded * m
    half = lambda q: math.pi / (2 * z) - slack * m / r + inv(a0) - (inv(math.acos(base / q)) if q > base else 0.0)
    radii = [root] + [
        max(base, root + 0.2 * m) + (tip - max(base, root + 0.2 * m)) * i / steps for i in range(steps + 1)
    ]
    pts = []
    for k in range(z):
        c = math.radians(phase) + 2 * math.pi * k / z
        side = [(q, half(q) * (1.12 if q == root else 1.0)) for q in radii]
        for q, h in [(q, -h) for q, h in side] + [(q, h) for q, h in reversed(side)]:
            pts.append((center[0] + q * math.cos(c + h), center[1] + q * math.sin(c + h)))
    return poly(*pts)


def bolts(p, pts, z0, name, r=5.0, h=6.0, hexagon=2.5, up=1):
    """六角穴付きボルトの頭（座面 z0、向き up）。"""
    a, b = sorted((z0, z0 + up * h))
    p.extrude("z", a, b, name, "bolt", *[circle(x, y, r) for x, y in pts])
    c, d = sorted((z0 + up * h * 0.4, z0 + up * h))
    if up > 0:
        p.cut("z", c, d + 0.01, name + "の六角穴", *[poly(*ring_xy(hexagon, 6, 0, q)) for q in pts], color="bolt")
    else:
        p.cut("z", c - 0.01, d, name + "の六角穴", *[poly(*ring_xy(hexagon, 6, 0, q)) for q in pts], color="bolt")


# ------------------------------------------------------------ 歯車
def ring_gear(api):
    """内歯車を兼ねた胴。外側は放熱フィン。"""
    p = Part(api, "RingGear", COLORS)
    prof, z = [(50, -44), (72, -44), (72, -38), (66, -38)], -34.0
    while z < 32:
        prof += [(66, z), (71, z + 0.7), (71, z + 1.9), (66, z + 2.6)]
        z += 6.0
    prof += [(66, 34), (72, 34), (72, 40), (50, 40)]
    p.revolve("z", prof, "胴と放熱フィン", "case")
    p.cut("z", -44, 40, "内歯", involute(RING, M, add=1.25, ded=1.0), color="gear")
    for z0, z1, n in ((-44, -36, "後ろ"), (32, 40, "前")):
        p.cut("z", z0, z1, f"歯の逃げ（{n}）", circle(0, 0, 57), color="gear")
    for z0, z1, n in ((-45, -34, "後ろ"), (30, 41, "前")):
        p.cut("z", z0, z1, f"締結ねじの穴（{n}）", *[circle(x, y, 2.6) for x, y in ring_xy(62, 8, 22.5)], color="gear")
    return p


def sun(api):
    """入力軸（モータ軸をつかむ締め付けハブと、1 段目の太陽歯車）。"""
    p, (z0, z1) = Part(api, "InputSun", COLORS), STAGES[0]["z"]
    p.revolve(
        "z",
        [(0, -62), (21, -62), (22, -61), (22, -45), (21, -44), (12, -44), (12, -36), (11, -34), (0, -34)],
        "締め付けハブ",
        "steel",
    )
    p.extrude("z", -35, z1 + 1, "太陽歯車", "sun", involute(STAGES[0]["sun"], M))
    p.cut("z", -65, -40, "モータ軸の穴", circle(0, 0, 8), color="steel")
    p.cut("z", -65, -47, "すり割り", rect(0, -1, 30, 1), color="steel")
    p.cut("y", -30, 30, "締め付けボルトの穴", circle(15, -55, 2.6), color="steel")
    p.extrude("y", 13, 18, "締め付けボルト", "bolt", circle(15, -55, 4.2))
    p.chamfer(0.8, ring_edge("z", -62, 8), "穴の面取り", "steel")
    return p


def planet(api, k):
    """遊星歯車（軸受の筒入り）。原点 = 自分の軸、歯の角度 0 が +X。"""
    s = STAGES[k]
    p, (z0, z1) = Part(api, f"Planet{k + 1}", COLORS), s["z"]
    r = M * s["planet"] / 2
    p.extrude("z", z0 + 0.5, z1 - 0.5, "歯", "gear", involute(s["planet"], M))
    p.extrude("z", z0, z1, "ボス", "gear", circle(0, 0, 10.5))
    if k == 0:  # 大きいほうは肉抜き
        for a, b, n in ((z0, z0 + 5, "後ろ"), (z1 - 5, z1, "前")):
            p.cut("z", a, b, f"肉抜き（{n}）", circle(0, 0, r - 4), circle(0, 0, 10.5), color="gear")
        p.cut("z", z0 - 1, z1 + 1, "軽め穴", *[circle(x, y, 1.9) for x, y in ring_xy(13.4, 6)], color="gear")
    p.cut("z", z0 - 1, z1 + 1, "軸受の穴", circle(0, 0, 8), color="gear")
    p.extrude("z", z0, z1, "針状ころの軸受", "bronze", circle(0, 0, 8), circle(0, 0, PIN))
    return p


def carrier1(api):
    """1 段目の遊星枠。前に 2 段目の太陽歯車が付く。"""
    p, s = Part(api, "Carrier1", COLORS), STAGES[0]
    z0, z1 = s["z"]
    p.extrude("z", z1 + 1, z1 + 9, "前の板", "carrier", circle(0, 0, 48))
    p.extrude("z", z0 - 5, z0 - 1, "後ろの板", "carrier", circle(0, 0, 48), circle(0, 0, 18))
    p.extrude("z", z0 - 2, z1 + 2, "柱", "carrier", *[sector(28, 47, a - 13, a + 13) for a in (60, 180, 300)])
    p.extrude("z", z0 - 6.5, z1 + 10, "遊星の軸", "chrome", *[circle(*polar(ARM[0], 120 * i), PIN) for i in range(3)])
    p.extrude(
        "z", z1 + 8, STAGES[1]["z"][1] + 1, "2 段目の太陽歯車", "sun", involute(STAGES[1]["sun"], M, STAGES[1]["angle"])
    )
    p.cut("z", z1, STAGES[1]["z"][1] + 2, "中央の穴", circle(0, 0, 9), color="carrier")
    p.fillet(1.2, any_of(ring_edge("z", z1 + 9, 48), ring_edge("z", z0 - 5, 48)), "板の角の丸み", "carrier")
    return p


def output(api):
    """2 段目の遊星枠と出力軸。"""
    p, s = Part(api, "OutputShaft", COLORS), STAGES[1]
    (z0, z1), a = s["z"], s["angle"]
    p.extrude("z", z0 - 4.5, z0 - 0.5, "後ろの板", "carrier", circle(0, 0, 51), circle(0, 0, 21))
    p.extrude(
        "z", z0 - 1, z1 + 2, "柱", "carrier", *[sector(31, 50, a + t - 11, a + t + 11) for t in (45, 135, 225, 315)]
    )
    p.extrude("z", z0 - 5.5, z1 + 4, "遊星の軸", "chrome", *[circle(*polar(ARM[1], a + 90 * i), PIN) for i in range(4)])
    p.revolve("z", [(0, z1 + 1), (51, z1 + 1), (51, 38), (33, 38), (33, 41), (30, 41), (30, 78), (17, 78), (16, 80), (16, 129), (15, 130), (0, 130)],
              "前の板と出力軸", "steel")  # fmt: skip
    p.cut("y", 12.5, 17, "キー溝", slot((0, 90), (0, 122), 5), color="steel")
    p.extrude("y", 12.5, 19, "キー", "chrome", slot((0, 90), (0, 122), 4.97))
    p.revolve("z", [(0, 112), (4.2, 112), (4.2, 128), (6.5, 130.5), (0, 130.5)], "軸端のねじ穴", "steel", op="cut")
    p.fillet(1.5, ring_edge("z", 38, 51), "板の角の丸み", "steel")
    return p


# ------------------------------------------------------------ 軸受・箱
def bearing(api, name, size):
    """深溝玉軸受。原点 = 幅の中央。"""
    p, (r0, r1, w, n, b) = Part(api, name, COLORS), size
    mid, t = (r0 + r1) / 2, (r1 - r0) * 0.29
    p.revolve(
        "z",
        [
            (r0, 0.6 - w / 2),
            (r0 + 0.6, -w / 2),
            (r0 + t, -w / 2),
            (r0 + t, w / 2),
            (r0 + 0.6, w / 2),
            (r0, w / 2 - 0.6),
        ],
        "内輪",
        "steel",
    )
    p.revolve(
        "z",
        [
            (r1, 0.6 - w / 2),
            (r1 - 0.6, -w / 2),
            (r1 - t, -w / 2),
            (r1 - t, w / 2),
            (r1 - 0.6, w / 2),
            (r1, w / 2 - 0.6),
        ],
        "外輪",
        "steel",
    )
    g = b * 1.03
    p.revolve(
        "z", [(mid - g, 0), via((mid, g), (mid + g, 0)), via((mid, -g), (mid - g, 0))], "玉の溝", "steel", op="cut"
    )
    p.revolve(
        "z",
        [(mid - 1.1, -b * 0.75), (mid + 1.1, -b * 0.75), (mid + 1.1, b * 0.75), (mid - 1.1, b * 0.75)],
        "保持器",
        "cage",
    )
    for k in range(n):  # 玉は 1 個ずつ（離れた球）
        x, y = polar(mid, 360 * k / n)
        p.revolve("z", None, f"玉 {k + 1}", "ball", center=(x, y), ball=(0, b))
    return p


def front_housing(api):
    """出力側の箱（取り付けフランジ・軸受の座・油の封）。"""
    p = Part(api, "FrontHousing", COLORS)
    p.revolve("z", [(47.5, 40), (80, 40), (80, 52), (62, 52), (60, 54), (60, 74), (58, 76), (55, 76), (55, 79), (36, 79), (36, 78), (42, 72), (42, 70), (47.5, 70)],
              "箱", "flange")  # fmt: skip
    p.cut("z", 71, 80, "油の封の座", circle(0, 0, 41), color="flange")
    p.cut("z", 39, 53, "取り付け穴", *[circle(x, y, 3.4) for x, y in ring_xy(73, 8)], color="flange")
    p.cut("z", 39, 53, "締結ねじの穴", *[circle(x, y, 2.8) for x, y in ring_xy(62, 8, 22.5)], color="flange")
    p.cut("z", 46, 53, "ざぐり", *[circle(x, y, 5.4) for x, y in ring_xy(65, 8, 22.5)], color="flange")
    p.chamfer(1.2, any_of(ring_edge("z", 52, 80), ring_edge("z", 40, 80)), "フランジの面取り", "flange")
    bolts(p, ring_xy(65, 8, 22.5), 46, "締結ねじ", r=4.3, h=5, hexagon=2.3)
    return p


def seal(api):
    """油の封（ばね入りのゴムの唇）。"""
    p = Part(api, "OilSeal", COLORS)
    p.revolve(
        "z", [(41, 72), (41, 79), (31, 79), (30, 78), (30, 77), (33, 75.5), (37, 75.5), (37, 72)], "ゴムの本体", "seal")  # fmt: skip
    p.revolve(
        "z", [(32.6, 74.4), via((33.7, 75.5), (34.8, 74.4)), via((33.7, 73.3), (32.6, 74.4))], "締めばね", "chrome"
    )
    return p


def adapter(api):
    """モータを付ける後ろの箱。四角いフランジから丸い胴へ。"""
    p = Part(api, "Adapter", COLORS)
    p.extrude("z", -66, -54, "四角いフランジ", "flange", rect(-52, -52, 52, 52, 12))
    p.revolve("z", [(0, -56), (52, -56), via((60, -53), (66, -46)), (72, -46), (72, -44), (0, -44)], "丸い胴", "flange")
    p.revolve("z", [(0, -67), (30, -67), (30, -47), (46, -47), (46, -43), (0, -43)], "ハブの通る穴", "flange", op="cut")
    p.cut("z", -66, -63, "モータの印ろう", circle(0, 0, 35), color="flange")
    p.cut("y", 20, 80, "締め付け用の穴", circle(15, -55, 5), color="flange")
    p.extrude("y", 49, 53.5, "穴の栓", "label", circle(15, -55, 6.5))
    return p


# ------------------------------------------------------------ モータ
def motor_case(api):
    p = Part(api, "MotorCase", COLORS)
    p.extrude("z", -76, -66, "前のフランジ", "motor", rect(-50, -50, 50, 50, 11))
    p.extrude("z", -178, -75, "胴", "motor", rect(-44, -44, 44, 44, 9))
    fin = [rect(s * 44 - 3, t - 2.2, s * 44 + 3, t + 2.2) for s in (-1, 1) for t in range(-27, 28, 9)]
    p.cut("z", -172, -82, "側面の溝", *fin, color="motor")
    p.cut("z", -172, -82, "底の溝", *[rect(t - 2.2, -47, t + 2.2, -41) for t in range(-27, 28, 9)], color="motor")
    p.extrude("z", -67, -63.2, "印ろう", "motor", circle(0, 0, 34.8))
    p.cut("z", -178, -76, "中の空間", circle(0, 0, 39), color="core")
    p.cut("z", -77, -62, "軸の通る穴", circle(0, 0, 12), color="core")
    p.cut("z", -79, -67, "軸受の座", circle(0, 0, SMALL[1]), color="core")
    p.extrude("z", -182, -178, "後ろの板", "flange", rect(-44, -44, 44, 44, 9), circle(0, 0, SMALL[1]))
    bolts(p, [(x, y) for x in (-41, 41) for y in (-41, 41)], -76, "取り付けボルト", r=4.6, h=5, up=-1)
    p.extrude("y", 43.5, 45, "銘板", "plug", rect(-26, -160, 26, -122, 3))
    return p


def rear_cover(api):
    """回転検出器の覆いとコネクタ。変数 cover = 覆いの長さ（変えると、モータ側の端はそのままで、後ろへ伸びる）。"""
    p = Part(api, "RearCover", COLORS, cover=32)
    p.extrude("z", -214, -182, "覆い", "motor", rect(-42, -42, 42, 42, 9), exprs={"distance": "cover"})
    p.call("feature.edit", id=p.planes["z", -214], key="offset", expr="182 + cover")
    p.fillet(5, flat("z", -214), "覆いの丸み", "motor")
    p.cut("z", -209, -181, "覆いの中", rect(-38, -38, 38, 38, 6), color="core", exprs={"distance": "cover - 4"})
    for x, r, n in ((-20, 13, "動力"), (19, 10.5, "信号")):
        p.revolve("y", [(0, 40), (r, 40), (r, 47), (r - 1.5, 49), (r - 1.5, 62), (r, 62), (r, 70), (r - 3, 72), (r - 3, 64), (0, 64)],
                  f"{n}のコネクタ", "plug", center=(x, -198))  # fmt: skip
        p.extrude(
            "y", 60, 70, f"{n}のピン", "cage", *[circle(q[0], q[1], 1.0) for q in ring_xy(r * 0.42, 6, 0, (x, -198))]
        )
    return p


def stator(api):
    """固定子の鉄心。"""
    p = Part(api, "Stator", COLORS)
    p.extrude("z", -160, -92, "鉄心", "core", circle(0, 0, 38.9), circle(0, 0, 33.5))
    tooth = lambda a: [
        polar(24, a - 12.5),
        polar(24, a + 12.5),
        polar(25.8, a + 12.0),
        polar(26.6, a + 5),
        polar(34.2, a + 4),
        polar(34.2, a - 4),
        polar(26.6, a - 5),
        polar(25.8, a - 12.0),
    ]
    p.extrude("z", -160, -92, "歯", "core", *[poly(*tooth(30 * k)) for k in range(12)])
    return p


def windings(api):
    """12 個の巻線。真ん中を鉄心の歯が通る。"""
    p, coil, hole = Part(api, "Windings", COLORS), [], []
    for k in range(12):
        c, a = polar(30.2, 30 * k), math.radians(30 * k)
        at = lambda u, v, c=c, a=a: (c[0] + u * math.cos(a) - v * math.sin(a), c[1] + u * math.sin(a) + v * math.cos(a))
        coil.append(poly(at(-2.8, -5.2), at(2.6, -5.9), at(2.6, 5.9), at(-2.8, 5.2)))
        hole.append(poly(at(-5, -2.4), at(5, -2.4), at(5, 2.4), at(-5, 2.4)))
    p.extrude("z", -167, -85, "巻線", "copper", *coil)
    p.fillet(1.6, any_of(flat("z", -167), flat("z", -85)), "巻線の丸み", "copper")
    p.cut("z", -160, -92, "歯の通る穴", *hole, color="copper")
    return p


def rotor(api):
    """回転子: 軸・10 極の磁石・回転検出器の円板。"""
    p = Part(api, "Rotor", COLORS)
    p.revolve("z", [(0, -206), (5, -206), (5, -192), (8, -192), (8, -42), (7, -41), (0, -41)], "軸", "chrome")
    p.extrude("z", -158, -94, "回転子の鉄心", "core", circle(0, 0, 18.6))
    for s, color, n in ((0, "magnet", "N"), (1, "plug", "S")):
        p.extrude(
            "z",
            -158,
            -94,
            f"磁石（{n}）",
            color,
            *[sector(18.2, 23, 36 * k - 16.5, 36 * k + 16.5) for k in range(s, 10, 2)],
        )
    p.extrude("z", -201, -199.5, "目盛りの円板", "board", circle(0, 0, 27))
    p.extrude("z", -199.6, -194, "円板の受け", "cage", circle(0, 0, 10))
    return p


# ------------------------------------------------------------ 組み立て
def mesh_phase(k, i):
    """段 k の i 番目の遊星（位置の角度, 自分の角度）。太陽と内歯車の両方にかみ合う。"""
    s = STAGES[k]
    at = s["angle"] + 360 / s["count"] * i
    return at, mesh_angle((0, 0), polar(1, at), s["sun"], s["planet"], s["angle"])


def assemble(api, P, name, gap=0.0):
    """gap = 0 なら合致でつないだ組立品（歯車・軸は回せる）、gap > 0 なら軸の方向に広げた分解図。"""
    a = Asm(api, name)
    fixed = lambda n, z=0.0, step=0, deg=0.0: a.place(P[n], (0, 0, z + step * gap), turn("z", deg))
    ring = fixed("RingGear")
    fixed("FrontHousing", 0, 4.2)
    fixed("OilSeal", 0, 5.0)
    fixed("Adapter", 0, -2.6)
    fixed("MotorCase", 0, -4.6)
    fixed("Stator", 0, -7.0)
    fixed("Windings", 0, -7.0)
    fixed("RearCover", 0, -11.0)
    for i, z in enumerate((47.5, 61.5)):
        fixed("BallBearing60", z, 2.9 + 0.4 * i, 90)  # 玉を真上に（断面図で玉の中心を切る）
    fixed("BallBearing16", -72.5, -3.5)
    fixed("BallBearing16", -177, -10.1)
    moving = lambda n, x=0.0, y=0.0, step=0, deg=0.0: a.place(P[n], (x, y, step * gap), turn("z", deg), fixed=gap > 0)
    rot, inp = moving("Rotor", step=-8.6), moving("InputSun", step=-1.7)
    c1, out = moving("Carrier1", step=-0.9), moving("OutputShaft", step=1.5)
    planets = []
    for k, s in enumerate(STAGES):
        for i in range(s["count"]):
            at, phase = mesh_phase(k, i)
            planets.append((k, at, moving(f"Planet{k + 1}", *polar(ARM[k], at), step=(-1.3, 0.75)[k], deg=phase)))
    if gap == 0:
        axis = (ring, P["RingGear"].cylinder(66))
        for n, c, r in (("Rotor", rot, 8), ("InputSun", inp, 22), ("Carrier1", c1, 48), ("OutputShaft", out, 16)):
            a.mate("concentric", axis, (c, P[n].cylinder(r)))
            a.mate("coincident", (ring, "Front"), (c, "Front"), aligned=True)
        for k, at, c in planets:
            holder, n = ((c1, "Carrier1"), (out, "OutputShaft"))[k]
            pin = P[n].cylinder(PIN, (*polar(ARM[k], at), 0))
            a.mate("concentric", (holder, pin), (c, P[f"Planet{k + 1}"].cylinder(PIN)))
            a.mate("coincident", (ring, "Front"), (c, "Front"), aligned=True)
    a.report()
    return a


def big_bearing(api):
    return bearing(api, "BallBearing60", BIG)


def small_bearing(api):
    return bearing(api, "BallBearing16", SMALL)


def main():
    api = new_api()
    P = make_parts(api, HERE, [
        ring_gear, sun, (planet, 0), (planet, 1), carrier1, output, big_bearing, small_bearing, front_housing, seal, adapter,
        motor_case, rear_cover, stator, windings, rotor,
    ])  # fmt: skip
    save(
        api,
        HERE,
        {"Gearbox_asm": assemble(api, P, "Gearbox_asm"), "Gearbox_exploded": assemble(api, P, "Gearbox_exploded", 34)},
    )


if __name__ == "__main__":
    main()
