"""テンダー式の蒸気機関車（車軸配置 4-6-2、約 1/20 の飾り模型）を作る。

    python Data/Locomotive/build_locomotive.py

X = 前、Y = 上（レールの上面が 0）、Z = 右。動輪・連結棒・主連棒・クロスヘッドは合致でつなぐので、「動かしてみる」で走る動きになる。
左右のクランクは本物と同じように 90 度ずらしてある。
"""

import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "green": "#1f4a38",
    "black": "#202328",
    "smoke": "#33373d",
    "brass": "#dba93f",
    "copper": "#b8683c",
    "steel": "#cfd4db",
    "red": "#a8281f",
    "cream": "#e9d9a8",
    "wood": "#6b3f22",
    "ballast": "#8a8478",
    "sleeper": "#4d3a2b",
    "coal": "#15171a",
    "glass": "#cfe6ee",
    "lamp": "#ffe9b0",
}
R_DRIVE, R_BOGIE = 44.0, 20.0
AXLES = (100.0, 0.0, -100.0)  # 動輪。真ん中が主動輪
BOGIE, TRAIL = (163.0, 247.0), -178.0
THROW, ROD = 20.0, 130.0
CRANK = -38.0  # 右のクランクの角度（度）
BOILER = 126.0  # ボイラーの中心の高さ
TENDER = (-296.0, -345.0, -394.0, -443.0)


# ---------------------------------------------------------------- 足まわり
def driver(api):
    """動輪。右側用（外側 = +Z）。クランクピンは +X。"""
    p, n = Part(api, "Driver", COLORS), 16
    p.revolve("z", [(38, 32), (48, 32), (47, 34.5), (44.6, 35.5), (44, 36), (43.6, 42), (38, 42)], "タイヤ", "steel")
    p.revolve("z", [(0, 34.5), (39, 34.5), (39, 41), (0, 41)], "輪心", "red")
    cuts = [sector(13, 34.5, 360 / n * k, 360 / n * (k + 1), 1.9, 1.35) for k in range(n) if k not in (6, 7, 8, 9)]
    p.cut("z", 34, 42, "スポークの間", *cuts)
    p.extrude(
        "z",
        33.5,
        42.5,
        "つり合いおもり",
        "red",
        chain(polar(36, 135), via(polar(36, 180), polar(36, 225)), via((-20, 0), polar(36, 135))),
    )
    p.revolve("z", [(0, 33), (12, 33), (12, 43.5), (0, 43.5)], "ボス", "red")
    p.extrude("z", 34, 44.5, "クランクのボス", "red", circle(THROW, 0, 8.5))
    p.revolve("z", [(0, 0), (6, 0), (6, 45), (5, 46), (0, 46)], "車軸", "steel")
    p.extrude("z", 44, 62, "クランクピン", "steel", circle(THROW, 0, 4))
    return p


def small_wheel(api):
    p, n = Part(api, "SmallWheel", COLORS), 10
    p.revolve("z", [(16.5, 32), (23, 32), (22, 34), (20.4, 35), (20, 36), (19.7, 40), (16.5, 40)], "タイヤ", "steel")
    p.revolve("z", [(0, 34), (17, 34), (17, 39), (0, 39)], "輪心", "red")
    p.cut("z", 33, 40, "スポークの間", *(sector(6.5, 14.8, 360 / n * k, 360 / n * (k + 1), 1.3, 1.0) for k in range(n)))
    p.revolve("z", [(0, 0), (3.5, 0), (3.5, 42), (0, 42)], "車軸", "steel")
    p.revolve("z", [(0, 33), (6, 33), (6, 41), (0, 41)], "ボス", "red")
    return p


def bar(a, b, ra, rb, w):
    """両端が太い棒の輪郭（XY 面）。"""
    a, b = np.array(a, float), np.array(b, float)
    L = float(np.linalg.norm(b - a))
    u = (b - a) / L
    n = np.array([-u[1], u[0]])
    q = lambda t, v: tuple((a + u * t + n * v).tolist())
    return poly(q(ra * 0.6, w), q(L - rb * 0.6, w), q(L - rb * 0.6, -w), q(ra * 0.6, -w))


def side_rod(api):
    """連結棒。原点 = 主動輪のクランクピン。"""
    p = Part(api, "SideRod", COLORS)
    for x in AXLES:
        p.revolve("z", [(4, 46), (8, 46), (8, 52.5), (7, 53.5), (4, 53.5)], f"輪 {x:g}", "steel", center=(x, 0))
        if x:
            p.revolve("z", [(4, 53), (5.6, 53), (5.6, 55), (4, 55)], f"油つぼ {x:g}", "brass", center=(x, 0))
    for a, b in ((0, 100), (-100, 0)):
        p.extrude("z", 47.5, 52, f"棒 {a}", "steel", poly((a + 6, -4.2), (b - 6, -4.2), (b - 6, 4.2), (a + 6, 4.2)))
        p.cut("z", 51, 53, f"棒の溝 {a}", slot((a + 14, 0), (b - 14, 0), 2.2), color="red")
    return p


def main_rod(api):
    """主連棒。原点 = クランクピン、+X = クロスヘッド。"""
    p = Part(api, "MainRod", COLORS)
    p.extrude("z", 55.5, 60, "棒", "steel", poly((6, -5.2), (ROD - 5, -3.4), (ROD - 5, 3.4), (6, 5.2)))
    p.cut("z", 59, 61, "棒の溝", poly((14, -2.8), (ROD - 14, -1.6), (ROD - 14, 1.6), (14, 2.8)), color="red")
    p.revolve("z", [(4, 54.5), (9, 54.5), (9, 60.5), (8, 61.5), (4, 61.5)], "大端", "steel")
    p.revolve("z", [(3, 54.5), (6.5, 54.5), (6.5, 61), (3, 61)], "小端", "steel", center=(ROD, 0))
    return p


def crosshead(api):
    """クロスヘッドとピストン棒。原点 = ピンの位置。"""
    p = Part(api, "Crosshead", COLORS)
    p.extrude("z", 62, 66, "側板", "steel", poly((-9, -9), (9, -9), (13, -4), (13, 4), (9, 9), (-9, 9)))
    p.extrude("z", 50, 53.5, "裏の側板", "steel", poly((-9, -9), (9, -9), (13, -4), (13, 4), (9, 9), (-9, 9)))
    p.extrude("z", 50, 68, "ピン", "brass", circle(0, 0, 3))
    for y0, y1 in ((8.5, 11.5), (-11.5, -8.5)):
        p.extrude("z", 50, 66, f"すべり {y0:g}", "brass", rect(-11, y0, 11, y1))
    p.revolve("x", [(0, 10), (2.6, 10), (2.6, 68), (0, 68)], "ピストン棒", "steel", center=(0, 58))
    return p


def cylinders(api, s=1):
    """片側のシリンダー・すべり棒・弁装置。s = +1 が右、-1 が左。"""
    p, y = Part(api, "CylinderSet" if s > 0 else "CylinderSetLeft", COLORS), R_DRIVE
    z_extrude = lambda z0, z1, *rest: p.extrude("z", *sorted((s * z0, s * z1)), *rest)
    p.revolve("x", [(0, 186), (15.5, 186), (15.5, 224), (0, 224)], "シリンダー", "green", center=(y, s * 58))
    for x0, x1 in ((183, 187.5), (222.5, 227)):
        p.revolve("x", [(0, x0), (17, x0), (17, x1), (0, x1)], f"ふた {x0:g}", "steel", center=(y, s * 58))
    p.revolve("x", [(0, 226), (7, 226), (5, 231), (0, 231)], "ふたの飾り", "brass", center=(y, s * 58))
    for x in (195, 215):
        p.revolve(
            "x",
            [(15, x - 0.8), (16.2, x - 0.8), (16.2, x + 0.8), (15, x + 0.8)],
            f"帯 {x}",
            "brass",
            center=(y, s * 58),
        )
    p.revolve("x", [(0, 180), (7, 180), (7, 232), (5, 235), (0, 235)], "弁室", "green", center=(y + 22, s * 56))
    p.extrude("x", 188, 222, "シリンダーの台", "black", rect(y - 6, s * 26, y + 28, s * 54))
    for y0 in (y + 11.5, y - 14.5):
        z_extrude(53, 63, f"すべり棒 {y0:g}", "steel", rect(106, y0, 186, y0 + 3))
    p.extrude("x", 104, 109, "すべり棒の受け", "black", rect(y - 15, s * 28, y + 36, s * 64))
    p.cut("x", 100, 112, "受けの抜き", rect(y - 11, s * 50, y + 11, s * 66))
    # 弁装置（ワルシャート式を簡略にしたもの）
    a = math.radians(CRANK if s > 0 else CRANK + 90)
    pin = (THROW * math.cos(a), y + THROW * math.sin(a))
    ecc = (pin[0] - 14 * math.cos(a + 1.35), pin[1] - 14 * math.sin(a + 1.35))
    link, top, lap = (76, y + 6), (76, y + 34), (163, y + 24)
    bars = [
        (pin, ecc, 5, 3, 2.4, 63, "返りクランク"),
        (ecc, link, 3, 3, 1.7, 65.5, "偏心棒"),
        ((76, y + 25), lap, 3, 3, 1.5, 65.5, "弁棒の腕"),
    ]
    for q0, q1, r0, r1, w, z, n in bars:
        z_extrude(z, z + 2.2, n, "steel", bar(q0, q1, r0, r1, w))
        z_extrude(z - 0.4, z + 3, n + "の端", "steel", circle(*q0, r0), circle(*q1, r1))
    z_extrude(
        63,
        65.5,
        "加減リンク",
        "steel",
        chain((74, y + 3), via((79, y + 20), (74, top[1] + 3)), (78.5, top[1] + 3), via((83.5, y + 20), (78.5, y + 3))),
    )
    z_extrude(40, 66, "リンクの受け", "black", rect(72, y + 36, 86, y + 44))
    p.revolve("x", [(0, 160), (1.8, 160), (1.8, 182), (0, 182)], "弁棒", "steel", center=(y + 24, s * 58))
    z_extrude(56, 67, "弁棒の頭", "brass", circle(*lap, 3.2))
    return p


def chassis(api):
    p = Part(api, "Chassis", COLORS)
    for s in (-1, 1):
        n = "右" if s > 0 else "左"
        z = sorted((s * 24, s * 29))
        side = poly(
            (-238, 40),
            (-205, 40),
            (-190, 58),
            (-150, 58),
            (-140, 34),
            (138, 34),
            (146, 50),
            (262, 50),
            (262, 72),
            (-238, 72),
        )
        p.extrude("z", *z, f"台枠（{n}）", "red", side)
        p.cut("z", *z, f"台枠の抜き（{n}）", *(slot((x - 12, 58), (x + 12, 58), 5) for x in (-50, 50)))
        # 歩み板。前は一段下がる
        z = sorted((s * 27, s * 66))
        top = chain(
            (-160, 92),
            (150, 92),
            via((166, 88), (172, 80)),
            via((177, 74), (190, 72)),
            (264, 72),
            (264, 75),
            (191, 75),
            via((180, 77), (175, 83)),
            via((168, 92), (151, 95)),
            (-160, 95),
        )
        p.extrude("z", *z, f"歩み板（{n}）", "black", top)
        z = sorted((s * 65, s * 66.6))
        p.extrude("z", *z, f"歩み板の縁（{n}）", "brass", poly((-160, 90.5), (150, 90.5), (150, 95.5), (-160, 95.5)))
        p.revolve(
            "x",
            [(0, 28), (3, 28), via((7, 30), (8, 35)), (8, 85), via((7, 90), (3, 92)), (0, 92)],
            f"空気だめ（{n}）",
            "green",
            center=(82, s * 57),
        )
        for x in (40, 60, 80):
            p.revolve(
                "x",
                [(7, x - 0.7), (8.7, x - 0.7), (8.7, x + 0.7), (7, x + 0.7)],
                f"空気だめの帯 {x}（{n}）",
                "brass",
                center=(82, s * 57),
            )
        z = sorted((s * 48, s * 62))
        p.extrude(
            "z",
            *z,
            f"前の踏み段（{n}）",
            "black",
            poly((232, 34), (252, 34), (252, 36), (234, 36), (234, 72), (232, 72)),
            poly((234, 52), (250, 52), (250, 54), (234, 54)),
        )
        p.extrude("z", *sorted((s * 26, s * 31)), f"軸箱（{n}）", "black", *(rect(x - 9, 34, x + 9, 54) for x in AXLES))
        p.revolve(
            "x",
            [(0, 268), (8, 268), (8, 271), (4.5, 273), (4.5, 286), (11, 288), (11, 290), via((6, 292), (0, 292.6))],
            f"緩衝器（{n}）",
            "steel",
            center=(58, s * 44),
        )
    p.extrude("x", 262, 268, "端ばり", "red", rect(42, -64, 74, 64, 3))
    p.extrude("x", 266, 270, "連結器の座", "black", rect(50, -9, 66, 9, 2))
    p.extrude(
        "z",
        -2,
        2,
        "鉤",
        "steel",
        chain((268, 55), (280, 55), via((288, 56), (287, 64)), (283, 64), via((283, 60), (278, 61)), (268, 61)),
    )
    p.extrude("z", -24, 24, "横ばり", "black", *(rect(x, 52, x + 8, 72) for x in (-232, -120, -54, 46, 130, 196)))
    p.extrude("y", 72, 92, "煙室の台", "black", rect(178, -26, 232, 26, 4))
    p.revolve("x", [(0, 268), (2.2, 268), (2.2, 272), (0, 272)], "端ばりのびょう", "steel", center=(68, 30))
    return p


# ---------------------------------------------------------------- 上まわり
def boiler(api):
    """ボイラー。原点 = 中心線（高さ BOILER に置く）。"""
    p = Part(api, "Boiler", COLORS)
    p.revolve("x", [(0, -62), (43, -62), (39, 60), (38, 164), (0, 164)], "ボイラー", "green")
    p.revolve("x", [(0, 163), (40, 163), (40, 236), (38, 239), (0, 239)], "煙室", "smoke")
    p.revolve("x", [(0, 238), (34, 238), (34, 241), via((22, 247), (0, 250))], "煙室の戸", "smoke")
    arch = lambda r, low: chain((low, -r), (0, -r), via((r, 0), (0, r)), (low, r))
    p.extrude("x", -160, -58, "火室", "green", arch(44, -48))
    for x, r in ((-58, 44.2), (0, 41.6), (58, 39.8), (112, 39.3)):
        p.revolve("x", [(30, x - 1.4), (r, x - 1.4), (r, x + 1.4), (30, x + 1.4)], f"帯 {x}", "brass")
    p.revolve("x", [(30, 161), (41, 161), (41, 165), (30, 165)], "煙室の帯", "brass")
    for x in (170, 230):
        rivet = p.revolve(
            "y", [(0, 39), (1.3, 39), (1.3, 40.3), via((0.9, 41), (0, 41.2))], f"リベット {x}", "smoke", center=(x, 0)
        )
        p.circular(rivet, "x", 36, f"リベットの配列 {x}")
    # 煙突・蒸気だめ・砂箱
    p.revolve(
        "y",
        [(8, 34), (16, 34), (14, 41), via((10.6, 46), (10, 54)), (11.5, 72), (14, 74), (14, 77), (12, 79), (8, 79)],
        "煙突",
        "smoke",
        center=(204, 0),
    )
    p.revolve("y", [(9, 72), (14.6, 72), (14.6, 77.5), via((13, 80), (9, 80))], "煙突の冠", "copper", center=(204, 0))
    p.revolve(
        "y",
        [(0, 30), (21, 30), (18, 40), via((16, 43), (15.6, 48)), (15.6, 55), via((13, 65), (0, 68))],
        "蒸気だめ",
        "brass",
        center=(96, 0),
    )
    p.revolve(
        "y", [(0, 30), (19, 30), (16, 41), (15, 46), (15, 52), via((12, 60), (0, 62))], "砂箱", "green", center=(28, 0)
    )
    p.revolve("y", [(0, 60), (4, 60), (4, 64), (0, 65)], "砂箱のつまみ", "brass", center=(28, 0))
    for z in (-7, 7):
        p.revolve(
            "y", [(0, 38), (4.5, 38), (4.5, 50), (3, 52), (3, 57), (0, 58)], f"安全弁 {z}", "brass", center=(-96, z)
        )
    p.revolve("y", [(0, 38), (1.5, 38), (1.5, 51), (3.4, 52), (3.4, 60), (0, 62)], "汽笛", "brass", center=(-124, 12))
    # 前照灯
    p.extrude("x", 224, 236, "灯の台", "black", rect(36, -5, 46, 5))
    p.revolve(
        "x",
        [(0, 222), (10, 222), (11, 226), (11, 240), (9.4, 240), (9.4, 237), (0, 237)],
        "前照灯",
        "brass",
        center=(54, 0),
    )
    p.revolve("x", [(0, 236.5), (9.5, 236.5), via((6, 239.4), (0, 240.2))], "灯のレンズ", "lamp", center=(54, 0))
    # 煙室の戸の金具
    p.extrude("x", 240, 250.4, "戸の帯金", "steel", rect(12, -32, 15.5, -5), rect(-15.5, -32, -12, -5))
    p.revolve("y", [(0, -19), (2, -19), (2, 19), (0, 19)], "ちょうつがい", "steel", center=(243, -33))
    p.revolve("x", [(0, 248), (3, 248), (3, 255), (0, 256)], "戸のハンドルの軸", "brass")
    p.revolve("x", [(7, 252), via((8, 253), (9, 252)), via((8, 251), (7, 252))], "戸のハンドル", "brass")
    p.extrude("x", 251.2, 252.8, "ハンドルの腕", "brass", rect(-0.8, -8, 0.8, 8))
    p.revolve("x", [(0, 246), (8, 246), (8, 248.5), (0, 248.5)], "番号板", "brass", center=(-24, 0))
    # 手すりと配管
    for s in (-1, 1):
        n = "右" if s > 0 else "左"
        p.revolve("x", [(0, -138), (1.2, -138), (1.2, 232), (0, 232)], f"手すり（{n}）", "steel", center=(20, s * 47))
        p.extrude(
            "z",
            *sorted((s * 34, s * 48)),
            f"手すりの支え（{n}）",
            "brass",
            *(circle(x, 20, 1.7) for x in (-136, -70, -10, 50, 110, 170, 228)),
        )
        p.sweep(
            ("z", s * 44, path((178, -34), (178, 4), via((178 - 10 * (1 - math.sqrt(0.5)), 4 + 10 * math.sqrt(0.5)), (168, 14)), (110, 14))),
            ("y", -34, circle(178, s * 44, 3.2)), f"蒸気管（{n}）", "copper",
        )  # fmt: skip
        p.revolve(
            "x",
            [(0, 96), (3, 96), (5, 99), (5, 111), (3, 114), (0, 114)],
            f"給水の逆止め弁（{n}）",
            "brass",
            center=(14, s * 44),
        )
    return p


def cab(api):
    p, y0 = Part(api, "Cab", COLORS), 80
    wall = lambda z, y: chain((y0, -z), (y, -z), via((y + 17, 0), (y, z)), (y0, z))
    p.extrude("x", -236, -156, "運転室", "green", wall(62, 172))
    p.cut("x", -240, -160, "室内", chain((84, -59), (170, -59), via((186, 0), (170, 59)), (84, 59)))
    p.cut("x", -162, -150, "ボイラーの通る穴", circle(BOILER, 0, 40))
    p.cut("z", -70, 70, "横の窓", rect(-222, 132, -200, 160, 3), rect(-192, 132, -170, 160, 3))
    p.cut("x", -162, -150, "前の窓", *(rect(140, z0, 164, z0 + 11, 3) for z0 in (-57, 46)))
    for s in (-1, 1):
        n = "右" if s > 0 else "左"
        z = sorted((s * 61.5, s * 62.7))
        frame = [
            q
            for x0, x1 in ((-222, -200), (-192, -170))
            for q in (rect(x0 - 2, 130, x1 + 2, 162, 4), rect(x0, 132, x1, 160, 3))
        ]
        p.extrude("z", *z, f"窓の枠（{n}）", "brass", *frame)
        p.extrude(
            "z", *z, f"飾りの線（{n}）", "cream", rect(-230, 88, -162, 124, 5), rect(-228.6, 89.4, -163.4, 122.6, 4)
        )
        p.extrude("z", *sorted((s * 61.5, s * 63.5)), f"番号の板（{n}）", "brass", rect(-212, 99, -180, 113, 3))
        for x in (-234, -160):
            p.revolve(
                "y", [(0, 96), (1.1, 96), (1.1, 152), (0, 152)], f"縦の手すり {x}（{n}）", "brass", center=(x, s * 65)
            )
        p.extrude(
            "x",
            -230,
            -208,
            f"踏み段（{n}）",
            "black",
            *(rect(y, min(s * 48, s * 64), y + 2.2, max(s * 48, s * 64)) for y in (36, 56)),
        )
        for x in (-230, -209.5):
            p.extrude(
                "x",
                x,
                x + 1.5,
                f"踏み段の側板 {x}（{n}）",
                "black",
                rect(36, min(s * 50, s * 60), 84, max(s * 50, s * 60)),
            )
    roof = chain((168, -67), via((191, 0), (168, 67)), (171, 67), via((194.5, 0), (171, -67)))
    p.extrude("x", -250, -148, "屋根", "black", roof)
    p.extrude("x", -216, -178, "屋根の換気窓", "black", rect(188, -14, 199, 14, 2))
    p.extrude("y", 80, 84, "床", "wood", rect(-250, -58, -158, 58))
    return p


def tender(api):
    p = Part(api, "Tender", COLORS)
    p.extrude("x", -470, -268, "台枠", "black", rect(46, -30, 72, 30))
    p.extrude("y", 72, 76, "床板", "black", rect(-474, -64, -262, 64, 3))
    p.extrude("y", 76, 146, "水槽", "green", rect(-470, -60, -268, 60, 9))
    p.cut("y", 108, 150, "炭庫", rect(-404, -50, -260, 50, 6))
    p.extrude("y", 146, 149, "上の縁", "brass", rect(-471.5, -61.5, -300, 61.5, 9), rect(-466, -56, -305, 56, 6))
    p.revolve(
        "y", [(0, 140), (12, 140), (12, 152), (13, 152), (13, 154), (0, 156)], "水の口", "brass", center=(-438, 0)
    )
    for s in (-1, 1):
        n = "右" if s > 0 else "左"
        z = sorted((s * 59.6, s * 60.7))
        p.extrude("z", *z, f"飾りの線（{n}）", "cream", rect(-460, 84, -278, 138, 8), rect(-458, 86, -280, 136, 7))
        p.extrude("z", *z, f"内の線（{n}）", "brass", rect(-454, 90, -284, 132, 6), rect(-453, 91, -285, 131, 5))
        side = sorted((s * 41, s * 46))
        for a, b in ((TENDER[0], TENDER[1]), (TENDER[2], TENDER[3])):
            q = chain(
                (a + 20, 40),
                (a + 20, 26),
                (a + 9, 14),
                (a - 9, 14),
                (a - 16, 26),
                (b + 16, 26),
                (b + 9, 14),
                (b - 9, 14),
                (b - 20, 26),
                (b - 20, 40),
            )
            p.extrude("z", *side, f"台車 {a:g}（{n}）", "black", q)
            for x in (a, b):
                p.extrude("z", *sorted((s * 45, s * 51)), f"軸箱 {x:g}（{n}）", "smoke", rect(x - 7, 13, x + 7, 29, 2))
                p.extrude("z", *sorted((s * 50, s * 52)), f"軸箱のふた {x:g}（{n}）", "brass", circle(x, 21, 4))
        p.extrude(
            "z",
            *sorted((s * 28, s * 42)),
            f"台車の支え（{n}）",
            "black",
            *(
                rect((a + b) / 2 - 8, 30, (a + b) / 2 + 8, 60)
                for a, b in ((TENDER[0], TENDER[1]), (TENDER[2], TENDER[3]))
            ),
        )
        p.revolve(
            "x",
            [
                (0, -487),
                via((7, -486.5), (10, -485)),
                (10, -483),
                (4, -481),
                (4, -474),
                (7, -472),
                (7, -469),
                (0, -469),
            ],
            f"緩衝器（{n}）",
            "steel",
            center=(60, s * 44),
        )
    p.extrude("x", -476, -469, "後ろの端ばり", "red", rect(44, -62, 72, 62, 3))
    p.extrude("y", 54, 58, "連結の棒", "steel", slot((-275, 0), (-232, 0), 5))
    return p


def coal(api):
    """石炭の山。大きさと向きのばらばらな塊を重ねる。"""
    p, rnd = Part(api, "Coal", COLORS), random.Random(7)
    p.extrude("y", 106, 128, "山の芯", "coal", rect(-402, -48, -306, 48, 5))
    for k in range(70):
        x, z = rnd.uniform(-396, -308), rnd.uniform(-42, 42)
        h = 126 + 26 * max(0.0, 1 - ((x + 356) / 58) ** 2) * (1 - (z / 52) ** 2)
        r, a = rnd.uniform(5, 9.5), rnd.uniform(0, 360)
        pts = [polar(r * rnd.uniform(0.7, 1.1), a + 360 / 6 * i + rnd.uniform(-14, 14), (x, z)) for i in range(6)]
        p.extrude("y", h - 24 if h > 131 else 108, h + rnd.uniform(-3, 5), f"石炭 {k + 1}", "coal", poly(*pts))
    return p


def track(api):
    """線路と飾り台。"""
    p, x0, x1 = Part(api, "Track", COLORS), -540, 340
    p.extrude("y", -46, -20, "台", "wood", rect(x0 - 22, -124, x1 + 22, 124, 12))
    p.chamfer(4, flat("y", -20), "台の面取り", "wood")
    p.extrude("x", x0, x1, "道床", "ballast", poly((-20, -96), (-20, 96), (-9, 72), (-9, -72)))
    tie = p.extrude("y", -13, -6.5, "まくら木", "sleeper", rect(x0 + 8, -64, x0 + 22, 64))
    p.linear(tie, "x", 28.4, 31, "まくら木の配列")
    for s in (-1, 1):
        c = s * 37
        rail = poly(
            (-6.6, c - 7),
            (-6.6, c + 7),
            (-5.4, c + 7),
            (-4.4, c + 1.6),
            (-2.6, c + 1.6),
            (-2.2, c + 3.6),
            (0, c + 3.6),
            (0, c - 3.6),
            (-2.2, c - 3.6),
            (-2.6, c - 1.6),
            (-4.4, c - 1.6),
            (-5.4, c - 7),
        )
        p.extrude("x", x0 + 2, x1 - 2, f"レール {s}", "steel", rail)
    p.extrude("z", 124, 125.5, "銘板", "brass", rect(-160, -41, -40, -25, 2))
    return p


# ---------------------------------------------------------------- 組み立て
def quat(*qs):
    out = (1.0, 0.0, 0.0, 0.0)
    for q in qs:
        out = quat_mul(out, q)
    return tuple(float(v) for v in out)


def flip_x():
    """X のまわりに 180 度（前後の向きはそのままで、右側の部品を左側に使う）。"""
    return turn("x", 180)


def assemble(api, P):
    a = Asm(api, "Locomotive_asm")
    frame = a.place(P["Chassis"])
    for s in (1, -1):
        angle = CRANK if s > 0 else CRANK + 90
        flip = (1.0, 0.0, 0.0, 0.0) if s > 0 else flip_x()
        pin = polar(THROW, angle, (0, R_DRIVE))
        reach = math.sqrt(ROD**2 - (pin[1] - R_DRIVE) ** 2)
        lean = math.degrees(math.atan2(R_DRIVE - pin[1], reach))
        wheels = [a.place(P["Driver"], (x, R_DRIVE, 0), quat(turn("z", angle), flip), fixed=False) for x in AXLES]
        rod = a.place(P["SideRod"], (*pin, 0), flip, fixed=False)
        conn = a.place(P["MainRod"], (*pin, 0), quat(turn("z", lean), flip), fixed=False)
        head = a.place(P["Crosshead"], (pin[0] + reach, R_DRIVE, 0), flip, fixed=False)
        sets = a.place(P["CylinderSet" if s > 0 else "CylinderSetLeft"])
        cyl = lambda n, c, r, at=(0, 0, 0): (c, P[n].cylinder(r, at))
        face = lambda c, s=s: a.mate("coincident", (frame, "Front"), (c, "Front"), aligned=s > 0)
        for x, w in zip(AXLES, wheels):
            a.mate("distance", (frame, "Right"), (w, "Origin"), value=abs(x)) if x else a.mate(
                "coincident", (frame, "Right"), (w, "Origin")
            )
            a.mate("distance", (frame, "Top"), (w, "Origin"), value=R_DRIVE)
            face(w)
            a.mate("concentric", cyl("Driver", w, 4, (THROW, 0, 0)), cyl("SideRod", rod, 4, (x, 0, 0)))
        a.mate("concentric", cyl("Driver", wheels[1], 4, (THROW, 0, 0)), cyl("MainRod", conn, 4))
        face(conn)
        a.mate("concentric", cyl("MainRod", conn, 3, (ROD, 0, 0)), cyl("Crosshead", head, 3))
        side_name = "CylinderSet" if s > 0 else "CylinderSetLeft"
        a.mate("concentric", cyl(side_name, sets, 15.5, (0, R_DRIVE, s * 58)), cyl("Crosshead", head, 2.6, (0, 0, 58)))
    for x in (*BOGIE, TRAIL, *TENDER):
        for s in (1, -1):
            a.place(
                P["SmallWheel"],
                (x, R_BOGIE, 0),
                quat(turn("z", 13 * x % 36), (1.0, 0.0, 0.0, 0.0) if s > 0 else flip_x()),
            )
    a.place(P["Boiler"], (0, BOILER, 0))
    for n in ("Cab", "Tender", "Coal", "Track"):
        a.place(P[n])
    a.report()
    return a


def main():
    api = new_api()
    P = make_parts(api, HERE, [
        driver, small_wheel, side_rod, main_rod, crosshead, cylinders, (cylinders, -1), chassis, boiler, cab, tender, coal, track,
    ])  # fmt: skip
    save(api, HERE, {"Locomotive_asm": assemble(api, P)})


if __name__ == "__main__":
    main()
