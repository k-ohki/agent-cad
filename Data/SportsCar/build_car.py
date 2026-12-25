"""ミッドシップのスポーツカー（オリジナルのデザイン。全長 約 4.5 m）を作る。

    python Data/SportsCar/build_car.py

X = 左右（車の左が +X）、Y = 高さ（地面が 0）、Z = 前。
車体は、横と上から見た線（ボンネット・フェンダーの峰・肩・くびれ・裾）を Z の関数（flow）で決め、断面をその値から作ってロフトする。
屋根・窓ガラス・ヘッドライトのカバーも同じ断面から作るので、面がぴったりそろう。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "paint": "#b80f1a", "black": "#0c0d10", "carbon": "#17191d", "glass": "#1c242c", "clear": "#e9f2f8", "chrome": "#e4e8ee", "metal": "#a9b0ba",
    "rim": "#7d838d", "tire": "#15161a", "disc": "#8d949e", "caliper": "#f2b705", "tail": "#ff1a1a", "led": "#f4faff", "leather": "#8a4b2a",
    "seat": "#1f2024", "engine": "#6f7680", "amber": "#ff9a1f",
}  # fmt: skip

FRONT, REAR = 1330.0, -1320.0  # 車軸の位置
R_FRONT, R_REAR = 338.0, 352.0  # タイヤの半径
TRACK_F, TRACK_R = 806.0, 800.0  # 車輪の中心（左右）
TAIL = -2140.0

# ------------------------------------------------------------ 車体の線（Z → 高さ・幅）
HOOD = flow(
    {
        -2200: 812,
        -2080: 806,
        -1850: 800,
        -1320: 822,
        -600: 790,
        200: 760,
        800: 724,
        1330: 636,
        1800: 536,
        2100: 462,
        2260: 398,
        2310: 350,
        2330: 316,
    },
    260,
)
CROWN_Y = flow(
    {
        -2200: 806,
        -2080: 812,
        -1800: 846,
        -1320: 886,
        -800: 822,
        -200: 752,
        350: 738,
        900: 766,
        1330: 760,
        1750: 648,
        2100: 492,
        2260: 404,
        2310: 350,
        2330: 314,
    },
    260,
)
CROWN_X = flow(
    {
        -2200: 640,
        -1800: 716,
        -1320: 772,
        -700: 770,
        0: 800,
        700: 772,
        1330: 758,
        1800: 690,
        2100: 560,
        2260: 400,
        2330: 250,
    },
    260,
)
WIDE_X = flow(
    {
        -2200: 800,
        -2000: 912,
        -1700: 958,
        -1320: 976,
        -800: 948,
        -100: 922,
        500: 928,
        950: 950,
        1330: 960,
        1700: 928,
        2000: 812,
        2200: 610,
        2290: 440,
        2330: 300,
    },
    260,
)
WIDE_Y = flow({-2200: 662, -1320: 640, -400: 610, 300: 592, 1330: 566, 1900: 440, 2330: 286}, 260)
WAIST_X = flow(
    {
        -2200: 784,
        -1800: 922,
        -1320: 966,
        -800: 905,
        -100: 852,
        500: 868,
        950: 930,
        1330: 954,
        1700: 925,
        2000: 818,
        2200: 620,
        2290: 450,
        2330: 306,
    },
    260,
)
WAIST_Y = flow({-2200: 520, -1320: 440, 0: 390, 1330: 380, 2000: 320, 2330: 250}, 260)
SILL_X = flow(
    {
        -2200: 735,
        -1800: 896,
        -1320: 950,
        -700: 920,
        0: 892,
        600: 900,
        1330: 940,
        1700: 922,
        2000: 830,
        2200: 640,
        2290: 460,
        2330: 310,
    },
    260,
)
LOW = flow({-2200: 390, -1900: 230, -1600: 140, -1200: 118, 1200: 112, 1800: 120, 2100: 126, 2260: 142, 2330: 164})
STATIONS = [
    TAIL,
    -2050,
    -1900,
    -1650,
    -1320,
    -1000,
    -700,
    -350,
    0,
    350,
    700,
    1020,
    1330,
    1600,
    1850,
    2050,
    2180,
    2260,
    2305,
    2330,
]


def body_points(z):
    """車体の断面。左の裾から、上を通って右の裾まで。"""
    h, cx, cy = HOOD(z), CROWN_X(z), CROWN_Y(z)
    wx, wy, kx, ky, sx, low = WIDE_X(z), WIDE_Y(z), WAIST_X(z), WAIST_Y(z), SILL_X(z), LOW(z)
    half = [
        (cx * 0.42, h + (cy - h) * 0.12), (cx * 0.76, h + (cy - h) * 0.68), (cx, cy), (cx + (wx - cx) * 0.7, cy - (cy - wy) * 0.3), (wx, wy),
        (kx, ky), (kx + (sx - kx) * 0.6, (ky + low) / 2),
    ]  # fmt: skip
    return [(sx, low), *half[::-1], (0, h), *[(-x, y) for x, y in half], (-sx, low)]


def body_loft(p, d, name, color, op="add", stations=STATIONS):
    """車体の形（d だけ内側）。"""
    shape = lambda z: (lambda q: chain(q[0], smooth(*q[1:])))(inset(body_points(z), d) if d else body_points(z))
    return p.loft([("z", z, shape(z)) for z in stations], name, color, op)


# ------------------------------------------------------------ 屋根の線
ROOF = flow(
    {
        960: 690,
        860: 754,
        600: 902,
        300: 1046,
        0: 1128,
        -300: 1158,
        -600: 1146,
        -1000: 1070,
        -1400: 958,
        -1750: 862,
        -2000: 806,
    },
    160,
)
ROOF_X = flow({960: 470, 600: 520, 200: 545, -300: 540, -800: 475, -1300: 372, -2000: 250}, 160)
BELT_X = flow({960: 640, 600: 716, 100: 752, -400: 742, -900: 650, -1400: 500, -2000: 330}, 160)
CABIN = [960, 860, 700, 500, 250, 0, -300, -600, -900, -1200, -1500, -1750, -2000]


def cabin_points(z, floor):
    h, r, b = ROOF(z), ROOF_X(z), BELT_X(z)
    belt = 760.0
    up = max(h - belt, 20.0)
    half = [
        (r * 0.5, h - up * 0.02),
        (r * 0.86, h - up * 0.1),
        (r + (b - r) * 0.28, h - up * 0.3),
        (r + (b - r) * 0.72, h - up * 0.68),
        (b, min(belt, h - 20)),
    ]
    foot = min(floor, h - 60)
    return [(b + 6, foot), *half[::-1], (0, h), *[(-x, y) for x, y in half], (-b - 6, foot)]


def cabin_loft(p, d, floor, name, color, op="add", stations=CABIN):
    shape = lambda z: (lambda q: chain(q[0], smooth(*q[1:])))(
        inset(cabin_points(z, floor), d) if d else cabin_points(z, floor)
    )
    return p.loft([("z", z, shape(z)) for z in stations], name, color, op)


def band(width, *pts):
    """pts を通る、細い帯（パネルの継ぎ目）。"""
    q = np.array(pts, float)
    t = np.gradient(q, axis=0)
    n = np.stack([-t[:, 1], t[:, 0]], 1) / np.linalg.norm(t, axis=1)[:, None] * width / 2
    a, b = (q + n).tolist(), (q - n).tolist()[::-1]
    return chain(tuple(a[0]), smooth(*map(tuple, a[1:])), tuple(b[0]), smooth(*map(tuple, b[1:])))


def both(f):
    for s, side in ((1, "左"), (-1, "右")):
        f(s, side)


# 横から見た窓・ドアの線（高さ, Z）
SIDE_GLASS = chain(
    (806, 610),
    smooth((905, 432), (1008, 180), (1074, -120), (1082, -400), (1034, -700), (946, -1010)),
    smooth((868, -800), (828, -400), (812, 100), (806, 610)),
)
LAMP = [
    (560, 2010),
    (640, 1905),
    (716, 1740),
    (742, 1590),
    (700, 1600),
    (636, 1720),
    (580, 1860),
]  # 上から見たヘッドライト（X, Z）
# 前輪が向きを変えるための、ホイールハウスの内側の逃げ（高さ, Z）
STEER_ROOM = ellipse(R_FRONT - 4, FRONT, 418, 366)


def diffuser():
    """後ろの床下のディフューザーの側面（高さ, Z）。車体の逃げと同じ形。"""
    low = [(LOW(z) - 14, z) for z in (-1500, -1700, -1900, -2050, TAIL - 30)]
    return low, chain(
        low[0], smooth(*low[1:]), (low[-1][0] + 70, TAIL - 30), (low[-1][0] + 70, TAIL + 66), (LOW(-1500) + 14, -1500)
    )


lamp = lambda s, d=0.0: spline(*[(s * x, z) for x, z in (inset(LAMP, d) if d else LAMP)])


def body(api):
    p = Part(api, "Body", COLORS)
    cabin_loft(p, 0, 560, "屋根", "paint")
    p.cut("x", -1000, 1000, "横の窓", SIDE_GLASS, color="black")
    p.cut(
        "z",
        40,
        1100,
        "前の窓",
        chain(
            (-606, 770),
            smooth((0, 748), (606, 770)),
            smooth((560, 900), (468, 1062)),
            smooth((0, 1100), (-468, 1062)),
            smooth((-560, 900), (-606, 770)),
        ),
        color="black",
    )
    p.cut(
        "y",
        780,
        1300,
        "後ろの窓",
        chain(
            (-400, -640),
            smooth((0, -590), (400, -640)),
            smooth((330, -1100), (240, -1500)),
            smooth((0, -1540), (-240, -1500)),
            smooth((-330, -1100), (-400, -640)),
        ),
        color="black",
    )
    body_loft(p, 0, "車体", "paint")
    cabin_loft(p, 5, 250, "室内", "black", "cut", [z for z in CABIN if -1750 <= z <= 860])
    for z, r in ((FRONT, R_FRONT + 26), (REAR, R_REAR + 26)):
        both(
            lambda s, side, z=z, r=r: p.cut(
                "x",
                *sorted((s * 560, s * 1100)),
                f"ホイールハウス {z:g}（{side}）",
                circle(r - 30, z, r),
                color="black",
            )
        )
    both(lambda s, side: p.cut("x", *sorted((s * 560, s * 885)), f"前輪の逃げ（{side}）", STEER_ROOM, color="black"))
    p.cut("y", 100, 512, "前の足まわりのくぼみ", rect(-562, FRONT - 162, 562, FRONT + 162), color="black")
    p.cut("y", 195, 530, "後ろの足まわりのくぼみ", rect(-562, REAR - 162, 562, REAR + 162), color="black")
    p.cut("x", -640, 640, "ディフューザーの逃げ", diffuser()[1], color="black")
    both(lambda s, side: p.cut("y", 380, 900, f"ヘッドライトの穴（{side}）", lamp(s), color="black"))
    # 前の口と、左右の吸気口
    p.cut(
        "z",
        1960,
        2500,
        "前の口",
        chain(
            (-300, 188),
            (300, 188),
            smooth((352, 232), (330, 288)),
            smooth((0, 306), (-330, 288)),
            smooth((-352, 232), (-300, 188)),
        ),
        color="black",
    )
    both(
        lambda s, side: p.cut(
            "z",
            1790,
            2500,
            f"前の吸気口（{side}）",
            chain(*[(s * x, y) for x, y in ((452, 182), (742, 182), (772, 306), (470, 262))]),
            color="black",
        )
    )
    # 横の吸気口: 前から後ろへ深くなる
    scoop = lambda s, x0, y0, y1: rect(min(s * x0, s * 1100), y0, max(s * x0, s * 1100), y1, 18)
    both(
        lambda s, side: p.loft(
            [
                ("z", z, scoop(s, x0, y0, y1))
                for z, x0, y0, y1 in (
                    (-180, 938, 520, 580),
                    (-420, 868, 470, 640),
                    (-700, 800, 430, 690),
                    (-850, 770, 420, 706),
                )
            ],
            f"横の吸気口（{side}）",
            "black",
            "cut",
        )
    )
    # パネルの継ぎ目
    door = (
        [(690, 640), (560, 668), (400, 660), (250, 600), (205, 480)],
        [(205, -330), (300, -372), (428, -440)],
        [(694, -640), (760, -606), (850, -540)],
    )
    both(
        lambda s, side: p.cut(
            "x", *sorted((s * 700, s * 1100)), f"ドアの前の線（{side}）", band(5, *door[0]), color="black"
        )
    )
    both(
        lambda s, side: p.cut(
            "x", *sorted((s * 700, s * 1100)), f"ドアの下の線（{side}）", rect(202, -330, 207, 482), color="black"
        )
    )
    both(
        lambda s, side: p.cut(
            "x",
            *sorted((s * 700, s * 1100)),
            f"ドアの後ろの線（{side}）",
            band(5, *door[1]),
            band(5, *door[2]),
            color="black",
        )
    )
    p.cut(
        "y",
        380,
        900,
        "ボンネットの線",
        band(
            5,
            (-640, 930),
            (-585, 1240),
            (-470, 1650),
            (-250, 1960),
            (0, 2030),
            (250, 1960),
            (470, 1650),
            (585, 1240),
            (640, 930),
        ),
        color="black",
    )
    both(
        lambda s, side: p.cut(
            "y",
            560,
            900,
            f"ボンネットの放熱口（{side}）",
            *[
                chain(
                    (s * (250 + 6 * k), 1240 + 62 * k),
                    smooth((s * (345 + 3 * k), 1262 + 62 * k), (s * 440, 1310 + 62 * k)),
                    (s * 440, 1338 + 62 * k),
                    smooth((s * (345 + 3 * k), 1290 + 62 * k), (s * (250 + 6 * k), 1262 + 62 * k)),
                )
                for k in range(3)
            ],
            color="black",
        )
    )
    p.cut(
        "y",
        760,
        1000,
        "後ろの放熱口",
        *[slot((-300 + 14 * k, -1735 - 58 * k), (300 - 14 * k, -1735 - 58 * k), 13) for k in range(5)],
        color="black",
    )
    # 後ろの面
    tail = inset(body_points(TAIL), 34)
    p.cut("z", TAIL - 10, TAIL + 70, "後ろのくぼみ", chain(tail[0], smooth(*tail[1:])), color="black")
    return p


def glass(api):
    """窓ガラス。屋根の外板のすぐ内側の、厚さ 4 mm の殻。"""
    p, z = Part(api, "Glass", COLORS), [z for z in CABIN if -1750 <= z <= 860]
    cabin_loft(p, 6, 700, "ガラス", "glass", stations=z)
    cabin_loft(p, 10, 680, "内側", "glass", "cut", z)
    return p


def lamps(api):
    """ヘッドライト: 黒い箱、LED、車体と同じ面の透明なカバー。"""
    house = Part(api, "LampHousing", COLORS)
    # はなの先の細い断面は、62 mm も内側へずらすと裏返るので、ライトのまわりだけを使う
    body_loft(house, 62, "ライトの箱", "black", stations=[z for z in STATIONS if 1000 < z < 2200])
    house.common("y", 380, 900, "箱の輪郭", lamp(1, 0.5), lamp(-1, 0.5))
    both(
        lambda s, side: house.cut("x", *sorted((s * 540, s * 885)), f"前輪の逃げ（{side}）", STEER_ROOM, color="black")
    )
    for s, side in ((1, "左"), (-1, "右")):
        for k, (x, y, z, r) in enumerate(
            ((s * 668, 634, 1690, 34), (s * 640, 600, 1782, 30), (s * 606, 560, 1868, 26))
        ):
            house.revolve(
                "z",
                [(0, z - 60), (r + 7, z - 60), (r + 7, z + 6), (r, z + 6), (r, z - 6), (0, z - 6)],
                f"ライトの筒 {k + 1}（{side}）",
                "chrome",
                center=(x, y),
            )
            house.revolve("z", None, f"ライトの玉 {k + 1}（{side}）", "led", center=(x, y), ball=(z - 14, r - 1.5))
    cover = Part(api, "LampCover", COLORS)
    body_loft(cover, 0, "カバー", "clear")
    body_loft(cover, 4, "カバーの内側", "clear", "cut")
    cover.common("y", 380, 900, "カバーの輪郭", lamp(1, 1.5), lamp(-1, 1.5))
    drl = Part(api, "LampLine", COLORS)
    body_loft(drl, 9, "光の線", "led")
    body_loft(drl, 26, "光の線の内側", "led", "cut")
    edge = lambda s: band(9, *[(s * x, z) for x, z in inset(LAMP, 13)[1:4]])
    drl.common("y", 380, 900, "線の輪郭", edge(1), edge(-1))
    return house, cover, drl


def trim(api):
    """黒い空力部品・格子・排気・後ろのライト。"""
    p = Part(api, "Trim", COLORS)
    zs = [1705, 1800, 1950, 2090, 2200, 2280, 2325]
    side = [(SILL_X(z) + 16, z + (10 if z > 2200 else 0)) for z in zs]
    p.extrude(
        "y",
        98,
        114,
        "前のリップ",
        "carbon",
        chain(side[0], smooth(*side[1:], (0, 2362), *[(-x, z) for x, z in side[::-1]])),
    )
    p.fillet(5, flat("y", 98), "リップの丸み", "carbon")
    for s, n in ((1, "左"), (-1, "右")):
        q = [(SILL_X(z) + 22, z) for z in (930, 600, 200, -200, -600, -930)]
        p.extrude(
            "y",
            92,
            116,
            f"横のスカート（{n}）",
            "carbon",
            chain(
                (s * 780, 930),
                *[(s * x, z) for x, z in q[:1]],
                smooth(*[(s * x, z) for x, z in q[1:]]),
                (s * 780, -930),
            ),
        )
        p.extrude(
            "z",
            1810,
            1822,
            f"吸気口の奥（{n}）",
            "black",
            chain(*[(s * x, y) for x, y in ((440, 160), (800, 160), (800, 330), (440, 290))]),
        )
        for k in range(2):
            p.extrude(
                "z",
                1830,
                2050 - 60 * k,
                f"吸気口の羽根 {k + 1}（{n}）",
                "carbon",
                chain(*[(s * x, y + 38 * k) for x, y in ((455, 200), (762, 206), (762, 213), (455, 207))]),
            )
    p.extrude("z", 1975, 1985, "格子の奥", "black", rect(-360, 170, 360, 320))
    p.extrude("z", 1985, 2110, "横の格子", "black", *[rect(-356, y, 356, y + 5) for y in range(192, 300, 20)])
    # 後ろ: くぼみの中の板、ライト、排気、ディフューザー
    ring = lambda s, d: slot((s * 380, 668), (s * 690, 668), 40 - d)
    for s, n in ((1, "左"), (-1, "右")):
        p.extrude("z", TAIL + 14, TAIL + 72, f"後ろのライト（{n}）", "tail", ring(s, 0), ring(s, 11))
        p.extrude("z", TAIL + 30, TAIL + 72, f"ライトの中（{n}）", "chrome", slot((s * 380, 668), (s * 690, 668), 20))
        p.revolve(
            "z",
            [(52, TAIL - 24), (60, TAIL - 28), (62, TAIL - 20), (62, TAIL + 220), (52, TAIL + 220)],
            f"排気管（{n}）",
            "chrome",
            center=(s * 90, 480),
        )
        p.revolve(
            "z",
            [(0, TAIL + 60), (52, TAIL + 60), (52, TAIL + 66), (0, TAIL + 66)],
            f"排気管の奥（{n}）",
            "black",
            center=(s * 90, 480),
        )
    p.extrude("z", TAIL + 22, TAIL + 72, "中央の光の線", "tail", rect(-334, 664, 334, 672))
    p.extrude(
        "z", TAIL + 40, TAIL + 74, "後ろの格子", "carbon", *[rect(-560, y, 560, y + 6) for y in range(556, 616, 18)]
    )
    low, side_view = diffuser()
    p.extrude("x", -640, 640, "ディフューザー", "carbon", side_view)
    fin = chain(
        (112, -1640),
        (low[-1][0] - 96, TAIL - 14),
        (low[-1][0] + 4, TAIL - 26),
        (LOW(-1900) + 4, -1900),
        (LOW(-1640) + 2, -1640),
    )
    for x in (-560, -340, -120, 120, 340, 560):
        p.extrude("x", x - 4, x + 4, f"縦の羽根 {x}", "carbon", fin)
    return p


def mirror_part(api, s):
    p = Part(api, "MirrorL" if s > 0 else "MirrorR", COLORS)
    pod = [(352, 92, 56), (366, 100, 62), (420, 98, 60), (470, 78, 48), (505, 44, 28), (518, 12, 8)]
    p.loft([("z", z, ellipse(s * (898 - 0.05 * (z - 352)), 912, a, b)) for z, a, b in pod], "ミラーの外装", "paint")
    p.extrude("z", 346, 356, "鏡", "chrome", ellipse(s * 898, 912, 84, 49))
    p.loft(
        [("x", s * x, ellipse(y, 430, 30, h)) for x, y, h in ((715, 806, 11), (780, 838, 9), (850, 878, 9))],
        "ミラーの足",
        "black",
    )
    return p


# ------------------------------------------------------------ 車輪
def wheel(api, name, r, rim, w):
    """車輪。軸 = X、外側が +X。"""
    p, h = Part(api, name, COLORS), w / 2
    face = h - 16
    dish = [
        (0, face - 78),
        (rim, face - 40),
        (rim, face),
        smooth((rim * 0.8, face - 6), (rim * 0.45, face - 26), (58, face - 34)),
        (0, face - 34),
    ]
    spokes = []
    for k in range(5):
        for t in (-1, 1):
            a = 72 * k + 90
            foot, tip = a + t * 12, a + t * 13
            across = lambda rad, deg, half: [
                polar(math.hypot(rad, half), deg + math.degrees(math.atan2(e, rad))) for e in (-half, half)
            ]
            (a0, a1), (b0, b1) = across(56, foot, 11.5), across(rim + 1, tip, 16)
            m0, m1 = across(rim * 0.55, (foot + tip) / 2, 11.5)
            spokes.append(chain(a0, smooth(m0, b0), b1, smooth(m1, a1)))
    p.extrude("x", face - 90, face + 5, "ハブ", "rim", circle(0, 0, 66))
    for k, q in enumerate(spokes):
        p.extrude("x", face - 90, face + 5, f"スポーク {k + 1}", "rim", q)
    p.revolve("x", dish, "スポークの面", "rim", op="common")
    p.revolve(
        "x",
        [
            (rim - 13, -h + 12),
            (rim + 3, -h + 12),
            (rim + 3, h - 10),
            (rim - 6, h - 10),
            (rim - 9, h - 26),
            (rim - 11, h - 60),
        ],
        "リム",
        "rim",
    )
    p.revolve(
        "x",
        [(0, face - 60), (27, face - 60), (27, face - 22), (22, face - 14), (0, face - 14)],
        "センターロック",
        "caliper",
    )
    # タイヤ
    p.revolve(
        "x",
        [
            (rim + 1, -h + 14),
            smooth((rim + 34, -h - 2), (r - 14, -h + 10), (r, -h + 34)),
            (r, h - 34),
            smooth((r - 14, h - 10), (rim + 34, h + 2), (rim + 1, h - 14)),
        ],
        "タイヤ",
        "tire",
    )
    p.revolve("x", [(r - 7, -5), (r + 5, -5), (r + 5, 5), (r - 7, 5)], "溝", "tire", op="cut")
    for x in (-0.26 * w, 0.26 * w):
        p.revolve("x", [(r - 7, x - 5), (r + 5, x - 5), (r + 5, x + 5), (r - 7, x + 5)], f"溝 {x:g}", "tire", op="cut")
    # ブレーキの円盤
    d = rim - 78
    p.revolve("x", [(70, -8), (d, -8), (d, 4), (d - 6, 4), (d - 6, 12), (d, 12), (d, 24), (70, 24)], "ディスク", "disc")
    holes = [circle(*q, 4.5) for k, rad in enumerate((d - 16, d - 38, d - 60)) for q in ring_xy(rad, 20, 6 * k)]
    p.cut("x", -9, 25, "ディスクの穴", *holes, color="black")
    p.revolve("x", [(36, -30), (96, -30), (96, -4), (80, 40), (80, face - 70), (36, face - 70)], "ハブの筒", "metal")
    return p


def wheel_front(api):
    return wheel(api, "WheelF", R_FRONT, 262.0, 245.0)


def wheel_rear(api):
    return wheel(api, "WheelR", R_REAR, 268.0, 305.0)


def knuckle(api, name, r, rim):
    """車輪を支える部品。原点 = 車輪の中心、+X が外。前は縦の穴（内側へ 150）のまわりに向きを変える。"""
    p, d = Part(api, name, COLORS), rim - 78
    p.extrude("x", -165, 20, "車軸", "metal", circle(0, 0, 36))
    p.extrude("y", -110, 110, "支柱", "metal", circle(-150, 0, 38))
    p.cut("y", -111, 111, "支柱の穴", circle(-150, 0, 20))
    out = chain(
        polar(d - 74, 148),
        polar(d + 20, 146),
        via(polar(d + 20, 180), polar(d + 20, 214)),
        polar(d - 74, 212),
        via(polar(d - 74, 180), polar(d - 74, 148)),
    )
    p.extrude("x", -34, 50, "キャリパー", "caliper", out)
    p.cut(
        "x",
        -12,
        28,
        "ディスクの逃げ",
        chain(
            polar(d - 90, 140),
            polar(d + 6, 140),
            via(polar(d + 6, 180), polar(d + 6, 220)),
            polar(d - 90, 220),
            via(polar(d - 90, 180), polar(d - 90, 140)),
        ),
        color="black",
    )
    p.extrude(
        "x", -60, -34, "キャリパーの腕", "metal", chain((-30, -36), (30, -36), polar(d - 40, 168), polar(d - 40, 192))
    )
    return p


def knuckle_front(api):
    return knuckle(api, "KnuckleF", R_FRONT, 262.0)


def knuckle_rear(api):
    return knuckle(api, "KnuckleR", R_REAR, 268.0)


# ------------------------------------------------------------ 床・エンジン・内装
def chassis(api):
    p = Part(api, "Chassis", COLORS)
    p.extrude("y", 100, 112, "床", "carbon", rect(-560, -1640, 560, 1640))
    for z, r, track, name in ((FRONT, R_FRONT, TRACK_F, "前"), (REAR, R_REAR, TRACK_R, "後ろ")):
        for s, side in ((1, "左"), (-1, "右")):
            c = (s * (track - 150), z)
            p.extrude("y", r - 150, r + 150, f"{name}の軸（{side}）", "chrome", circle(*c, 20))
            for y0 in (r - 150, r + 122):
                p.extrude(
                    "y",
                    y0,
                    y0 + 28,
                    f"{name}の腕 {y0:g}（{side}）",
                    "metal",
                    chain(
                        (c[0] + s * 26, z - 26),
                        (c[0] + s * 26, z + 26),
                        (s * 480, z + 150),
                        (s * 480, z + 100),
                        (s * 585, z),
                        (s * 480, z - 100),
                        (s * 480, z - 150),
                    ),
                )
    p.extrude("y", 112, R_FRONT + 160, "前の枠", "black", rect(-490, FRONT - 160, 490, FRONT + 160))
    return p


def engine(api):
    """V 型 8 気筒。後ろの窓から見える。"""
    p = Part(api, "Engine", COLORS)
    p.extrude(
        "z",
        -1560,
        -900,
        "ブロック",
        "engine",
        poly((-210, 255), (210, 255), (250, 420), (330, 560), (150, 640), (-150, 640), (-330, 560), (-250, 420)),
    )
    for s, side in ((1, "左"), (-1, "右")):
        p.extrude(
            "z",
            -1540,
            -920,
            f"ヘッドカバー（{side}）",
            "paint",
            poly(*[(s * x, y) for x, y in ((180, 628), (322, 556), (356, 622), (214, 696))]),
        )
        p.fillet(12, along("z", x=(s * 285 - 80, s * 285 + 80), y=(600, 700)), f"カバーの丸み（{side}）", "paint")
        p.extrude(
            "z",
            -1530,
            -930,
            f"カバーの筋（{side}）",
            "metal",
            *[
                poly(*[(s * (x + 26 * k), y - 13 * k) for x, y in ((232, 684), (240, 680), (240, 688), (232, 692))])
                for k in range(4)
            ],
        )
        for k in range(4):
            z = -1000 - 152 * k
            p.sweep(
                ("z", z, path((s * 70, 720), (s * 116, 720), via((s * 168, 698), (s * 190, 646)))),
                ("x", s * 70, circle(720, z, 27)),
                f"吸気管 {k + 1}（{side}）",
                "metal",
            )
    p.extrude("z", -1540, -920, "吸気箱", "carbon", rect(-92, 660, 92, 752, 30))
    p.extrude("z", -1400, -1060, "吸気箱の銘板", "chrome", rect(-34, 750, 34, 755))
    p.extrude(
        "z",
        -884,
        -860,
        "隔壁",
        "black",
        chain((-540, 255), (540, 255), (540, 740), smooth((405, 960), (0, 1080), (-405, 960)), (-540, 740)),
    )
    return p


def seat(api):
    """座席。原点 = 座面の前後の中央の床。"""
    p = Part(api, "Seat", COLORS)
    pad = lambda z, y, a, b, t: (
        "z",
        z,
        chain(
            (-a, y),
            (a, y),
            smooth((a + 26, y + b * 0.7), (a - 8, y + b)),
            smooth((a * 0.5, y + t), (0, y + t - 6), (-a * 0.5, y + t), (-a + 8, y + b)),
            smooth((-a - 26, y + b * 0.7), (-a, y)),
        ),
    )
    p.loft(
        [
            pad(-240, 30, 190, 150, 70),
            pad(-60, 40, 200, 150, 88),
            pad(140, 60, 200, 140, 104),
            pad(255, 84, 184, 96, 90),
        ],
        "座面",
        "seat",
    )
    back = lambda y, z, a, t: (
        "y",
        y,
        chain(
            (-a, z - 60),
            (a, z - 60),
            smooth((a + 30, z + 30), (a + 10, z + t)),
            smooth((a * 0.55, z + 26), (0, z + 18), (-a * 0.55, z + 26), (-a - 10, z + t)),
            smooth((-a - 30, z + 30), (-a, z - 60)),
        ),
    )
    p.loft(
        [
            back(60, -230, 190, 120),
            back(240, -270, 205, 120),
            back(440, -318, 196, 104),
            back(560, -350, 150, 66),
            back(700, -388, 112, 40),
            back(748, -400, 86, 26),
        ],
        "背もたれ",
        "seat",
    )
    p.cut("z", -600, 0, "肩ひもの穴", slot((-78, 592), (-40, 592), 15), slot((40, 592), (78, 592), 15), color="black")
    return p


def cockpit(api):
    p = Part(api, "Cockpit", COLORS)
    p.extrude(
        "x",
        -630,
        630,
        "計器盤",
        "seat",
        chain(
            (255, 790),
            (650, 800),
            smooth((728, 740), (762, 640), (752, 520)),
            smooth((700, 486), (640, 500)),
            (590, 560),
            (255, 600),
        ),
    )
    p.extrude(
        "x",
        -630,
        630,
        "計器盤の革",
        "leather",
        chain((640, 499), smooth((676, 482), (704, 484)), (706, 520), (640, 530)),
    )
    p.extrude(
        "x",
        250,
        490,
        "計器のひさし",
        "black",
        chain((740, 620), smooth((810, 590), (822, 500), (806, 470)), (730, 500)),
    )
    p.extrude("z", 484, 500, "計器", "led", circle(370, 768, 34), circle(302, 762, 24), circle(438, 762, 24))
    p.extrude(
        "x",
        -96,
        96,
        "中央の台",
        "seat",
        chain((255, 620), (600, 560), smooth((500, 380), (440, 200), (430, -100)), (470, -640), (255, -640)),
    )
    p.extrude(
        "x",
        -70,
        70,
        "中央の台の革",
        "leather",
        chain((420, 120), (440, 120), (438, -120), (476, -560), (440, -560), (420, -100)),
    )
    p.revolve(
        "y",
        [(0, 430), (30, 430), (12, 450), (10, 520), (24, 540), smooth((26, 556), (14, 572), (0, 576))],
        "変速レバー",
        "chrome",
        center=(0, 60),
    )
    for s, side in ((1, "左"), (-1, "右")):
        p.extrude(
            "x",
            *sorted((s * 636, s * 676)),
            f"ドアの内張り（{side}）",
            "leather",
            chain((380, 560), (690, 560), smooth((710, 200), (716, -300)), (640, -600), (380, -600)),
        )
    return p


def steering_wheel(api):
    p = Part(api, "SteeringWheel", COLORS)
    p.revolve("z", [(150, 0), via((165, 15), (180, 0)), via((165, -15), (150, 0))], "輪", "seat")
    p.cut("y", -200, -128, "下の平ら", rect(-120, -20, 120, 20), color="seat")
    p.extrude("y", -140, -126, "下の握り", "seat", rect(-112, -13, 112, 13, 5))
    p.revolve("z", [(0, -20), (52, -20), (50, 4), (40, 12), (0, 14)], "中央", "black")
    p.extrude(
        "z",
        -6,
        5,
        "腕",
        "metal",
        poly((-158, 14), (-40, 22), (40, 22), (158, 14), (158, -12), (40, -24), (-40, -24), (-158, -12)),
    )
    p.extrude("z", -8, 4, "下の腕", "metal", rect(-14, -130, 14, -40))
    p.extrude("z", -300, -18, "軸", "metal", circle(0, 0, 18))
    p.revolve("z", [(0, 13), (16, 13), (16, 16), (0, 16)], "印", "caliper")
    return p


def mirrors(api):
    return mirror_part(api, 1), mirror_part(api, -1)


BUILDERS = [
    body,
    glass,
    lamps,
    trim,
    mirrors,
    wheel_front,
    wheel_rear,
    knuckle_front,
    knuckle_rear,
    chassis,
    engine,
    seat,
    cockpit,
    steering_wheel,
]


# ------------------------------------------------------------ 組み立て
def assemble(api, P, name="Car_asm"):
    a = Asm(api, name, steer=14)
    base = a.place(P["Chassis"])
    for skin in (
        "Body",
        "Glass",
        "LampHousing",
        "LampCover",
        "LampLine",
        "Trim",
        "MirrorL",
        "MirrorR",
        "Engine",
        "Cockpit",
    ):
        a.place(P[skin])
    for s in (1, -1):
        a.place(P["Seat"], (s * 340, 252, -300), turn("x", -6))
    a.place(P["SteeringWheel"], (370, 690, 330), turn("x", -24, turn("y", 180)))
    # 車輪: 前は支柱のまわりに向きが変わり（変数 steer）、4 輪とも車軸のまわりに回る
    for z, r, track, kn, wh, steer in (
        (FRONT, R_FRONT, TRACK_F, "KnuckleF", "WheelF", 14.0),
        (REAR, R_REAR, TRACK_R, "KnuckleR", "WheelR", 0.0),
    ):
        for s in (1, -1):
            q = turn("y", steer, turn("y", 0 if s > 0 else 180))
            t = math.radians(steer)
            at = (s * (track - 150) + s * 150 * math.cos(t), r, z - s * 150 * math.sin(t))
            k = a.place(P[kn], at, q, fixed=steer == 0)
            if steer:
                a.mate(
                    "concentric", (base, P["Chassis"].cylinder(20, (s * (track - 150), 0, z))), (k, P[kn].cylinder(20))
                )
                a.mate("distance", (base, "Top"), (k, "Origin"), value=r)
                a.mate("angle", (base, "Front"), (k, "Front"), value="steer" if s > 0 else "180 - steer")
            w = a.place(P[wh], at, quat_mul(q, turn("x", 11 * s)), fixed=False)
            a.mate("concentric", (k, P[kn].cylinder(36)), (w, P[wh].cylinder(36)))
            a.mate("coincident", (k, "Right"), (w, "Origin"))
    a.report()
    save(api, HERE, {name: a})


if __name__ == "__main__":
    api = new_api()
    P = make_parts(api, HERE, BUILDERS)
    assemble(api, P)
