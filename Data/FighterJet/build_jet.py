"""双発の戦闘機（オリジナルのデザイン。全長 約 19 m）を作る。

    python Data/FighterJet/build_jet.py

X = 左右（機体の左が +X）、Y = 高さ（稜線の高さが 0）、Z = 機首の向き。
胴体は、機首から翼の付け根まで流れる稜線（チャイン）で上下に分かれる断面をロフトする。線はどれも Z の関数（flow）で決める。
翼・尾翼は翼型の断面のロフト。文字や翼の縁の色は、表面を 1.5 mm だけ外へ出した形と、輪郭の押し出しとの共通部分で作る。
脚を下ろした Jet_asm と、飛んでいる Jet_flight の 2 つに組む。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "skin": "#626e79", "dark": "#3d454d", "edge": "#46505a", "black": "#0d0e11", "canopy": "#5a3d14", "frame": "#3a4148", "metal": "#a4abb4", "hot": "#6b5f58",
    "flame": "#ff8a3c", "core": "#bcd4ff", "tire": "#15161a", "white": "#e3e6ea", "seat": "#2b2f2a", "green": "#4c5a3c", "red": "#d3202a", "lime": "#36d66b",
    "mark": "#2f373f", "amber": "#ffb13d", "chrome": "#dfe4ea", "radome": "#434c55",
}  # fmt: skip

NOSE, TAIL = 9700.0, -7300.0
ENGINE_X, ENGINE_Y = 980.0, -90.0
CANT = math.radians(27)  # 垂直尾翼の傾き
GROUND = -2150.0

# ------------------------------------------------------------ 胴体の線
CHINE = flow(
    {
        9700: 12,
        9300: 170,
        8500: 440,
        7500: 690,
        6300: 900,
        5200: 1050,
        4200: 1260,
        3300: 1580,
        2400: 2100,
        1500: 2560,
        300: 2760,
        -3000: 2560,
        -5500: 2080,
        -7300: 1700,
    },
    700,
)
TOP = flow(
    {
        9700: 12,
        9300: 120,
        8500: 300,
        7500: 480,
        6300: 640,
        5200: 800,
        4200: 960,
        3200: 1040,
        2000: 1000,
        0: 820,
        -3000: 590,
        -5500: 420,
        -7300: 260,
    },
    900,
)
BOTTOM = flow(
    {
        9700: 12,
        9300: 130,
        8500: 300,
        7500: 430,
        6300: 520,
        5200: 570,
        4000: 620,
        2000: 640,
        -1000: 620,
        -4000: 520,
        -7300: 260,
    },
    900,
)
HUMP = flow({9700: 0, 2500: 0, 500: 120, -2000: 300, -5000: 400, -7300: 380}, 900)  # エンジンの上のふくらみ
FULL = flow(
    {9700: 1, 7500: 0.95, 5200: 0.62, 3000: 0.3, 0: 0.12, -7300: 0.08}, 900
)  # 1 = 丸い断面、0 = 翼に溶け込む断面
BODY_Z = [
    9700,
    9620,
    9450,
    9150,
    8700,
    8100,
    7300,
    6400,
    5500,
    4600,
    3700,
    2800,
    1800,
    600,
    -800,
    -2300,
    -3800,
    -5200,
    -6400,
    TAIL,
]


def body_shape(z, d=0.0):
    """胴体の断面。左の稜線 → 上 → 右の稜線 → 下。d だけ外へ太らせる。"""
    w, t, b, e, q = CHINE(z) + d, TOP(z) + d, BOTTOM(z) + d, HUMP(z), FULL(z)
    upper, lower = [], []
    for u in (0.86, 0.68, 0.48, 0.26):
        dome, blend = math.sqrt(1 - u * u), (1 - u * u) ** 2.6
        bump = math.exp(-(((u * w - ENGINE_X) / 520) ** 2)) * e
        upper.append((u * w, t * (q * dome + (1 - q) * blend) + bump))
        lower.append((u * w, -b * (dome * 0.75 + 0.25 * (1 - u**6))))
    mid = t + math.exp(-((ENGINE_X / 520) ** 2)) * e
    return chain(
        (w, 0), smooth(*upper, (0, mid), *[(-x, y) for x, y in upper[::-1]], (-w, 0)), smooth(*[(-x, y) for x, y in lower], (0, -b), *lower[::-1], (w, 0))
    )  # fmt: skip


def body_loft(p, name, color, d=0.0, op="add", zs=BODY_Z):
    return p.loft([("z", z, body_shape(z, d)) for z in zs], name, color, op)


# ------------------------------------------------------------ 吸気口とエンジンの覆い
N_IN, N_OUT = (
    flow({4600: 860, 3000: 890, 0: 390, -2500: 330, -7300: 380}, 700),
    flow({4600: 1700, 3000: 1760, 0: 1660, -2500: 1630, -7300: 1580}, 700),
)
N_LOW, N_TOP = (
    flow({4600: 850, 3000: 905, 0: 860, -3000: 790, -7300: 690}, 700),
    flow({4600: -60, 1000: 60, -2500: 480, -7300: 510}, 700),
)
SQUARE = flow({4600: 7, 2500: 5, 0: 3.2, -4000: 2.1, -7300: 2}, 700)
NACELLE_Z = [4600, 4100, 3400, 2500, 1400, 100, -1300, -2800, -4300, -5800, TAIL]


def nacelle_shape(z, s, d=0.0):
    """角の丸い四角（前）から円（後ろ）へ変わる断面。d だけ外へ。"""
    x0, x1, y0, y1, n = N_IN(z) - d, N_OUT(z) + d, -N_LOW(z) - d, N_TOP(z) + d, SQUARE(z)
    pts = []
    for k in range(16):
        a = 2 * math.pi * (k + 0.5) / 16
        c, q = math.cos(a), math.sin(a)
        r = (abs(c) ** n + abs(q) ** n) ** (-1 / n)
        pts.append((s * ((x0 + x1) / 2 + (x1 - x0) / 2 * r * c), (y0 + y1) / 2 + (y1 - y0) / 2 * r * q))
    return spline(*pts)


# ------------------------------------------------------------ 翼
def airfoil(le, te, thick, at=0.0, flip=False, d=0.0):
    """翼型の輪郭 [(翼弦の向き Z, 厚さの向き)]。前縁 le・後縁 te。尖った前後の縁を持つ薄い翼。"""
    c, t = le - te, thick / 2
    form = [(0.03, 0.42), (0.12, 0.76), (0.32, 1.0), (0.55, 0.9), (0.8, 0.47)]
    edge = 1.2 if d == 0 else 1.2 + d
    up = [(le - u * c, at + v * t + d) for u, v in form]
    low = [(le - u * c, at - v * t - d) for u, v in form[::-1]]
    k = d * 2
    return (le + k, at - edge), (le + k, at + edge), up, (te - k, at + edge), (te - k, at - edge), low


def foil(pts, order):
    a, b, up, c, e, low = pts
    f = order
    return chain(f(a), f(b), smooth(*map(f, up), f(c)), f(e), smooth(*map(f, low), f(a)))


WING = [(1300, 3150, -4350, 330), (6550, -2050, -3300, 62)]  # X, 前縁 Z, 後縁 Z, 厚さ
TAILPLANE = [(1500, -5150, -8000, 150), (4150, -7500, -8650, 46)]
FIN = [(40, -3700, -6900, 210), (2650, -6000, -7500, 56)]  # 付け根からの高さ, 前縁, 後縁, 厚さ
FIN_X = 1560.0


def wing_loft(p, s, name, color, table=WING, d=0.0, op="add", y=0.0):
    order = lambda q: (q[1], q[0])  # X に垂直な断面は (y, z)
    return p.loft(
        [("x", s * x, foil(airfoil(le, te, t, y, d=d), order)) for x, le, te, t in table],
        name,
        color,
        op,
        straight=True,
    )


def fin_loft(p, s, name, color, d=0.0, op="add"):
    secs = []
    for h, le, te, t in FIN:
        at = FIN_X + h * math.tan(CANT)
        secs.append(("y", h, foil(airfoil(le, te, t / math.cos(CANT), at, d=d), lambda q: (s * q[1], q[0]))))
    return p.loft(secs, name, color, op, straight=True)


# ------------------------------------------------------------ 操縦席の覆い
CAN_W = flow({7600: 60, 7300: 215, 6700: 390, 5900: 480, 5000: 470, 4200: 370, 3500: 200, 3100: 60}, 300)
CAN_T = flow({7600: 470, 7300: 640, 6700: 960, 5900: 1240, 5000: 1310, 4200: 1210, 3500: 1080, 3100: 1000}, 300)
CANOPY_Z = [7560, 7400, 7100, 6700, 6200, 5600, 5000, 4400, 3900, 3500, 3200]


def canopy_shape(z, d=0.0, floor=260):
    w, t = CAN_W(z) - d, CAN_T(z) - d
    base = min(TOP(z) * 0.72, t - 60)
    half = [
        (w * 0.5, base + (t - base) * 0.885),
        (w * 0.82, base + (t - base) * 0.62),
        (w * 0.985, base + (t - base) * 0.2),
    ]
    foot = min(floor, base - 40)
    return chain((w * 0.97, foot), smooth(*half[::-1], (0, t), *[(-x, y) for x, y in half], (-w * 0.97, foot)))


def canopy_loft(p, d, floor, name, color, op="add", zs=CANOPY_Z):
    return p.loft([("z", z, canopy_shape(z, d, floor)) for z in zs], name, color, op)


GLASS_SIDE = chain(
    (420, 7700),
    smooth((600, 7300), (655, 6600), (720, 5800), (830, 4900), (905, 4260)),
    smooth((1050, 4180), (1400, 4130)),
    (1500, 4130),
    (1500, 7700),
)  # 横から見たガラスの範囲


def band(width, *pts):
    """pts を通る折れ線の、細い帯（板の継ぎ目）。"""
    q = np.array(pts, float)
    t = np.diff(q, axis=0)
    t /= np.linalg.norm(t, axis=1)[:, None]
    n = np.stack([-t[:, 1], t[:, 0]], 1)
    before, after = np.vstack([n[:1], n]), np.vstack([n, n[-1:]])
    side = (before + after) / (1 + (before * after).sum(1))[:, None] * width / 2  # 角は留め継ぎ
    return poly(*map(tuple, (q + side).tolist()), *map(tuple, (q - side)[::-1].tolist()))


def zigzag(x0, x1, z, n=6, h=70):
    """のこぎりの歯の形の継ぎ目（上から見た (X, Z)）。"""
    return [(x0 + (x1 - x0) * k / n, z + (h if k % 2 else 0)) for k in range(n + 1)]


SIDES = ((1, "左"), (-1, "右"))
NOSE_WELL = rect(-250, 5250, 250, 6900)  # 前脚の格納部（上から見た X, Z）
main_well = lambda s: poly((s * 1180, -300), (s * 1800, -300), (s * 1880, -1300), (s * 1780, -2050), (s * 1180, -2050))


def body(api):
    p = Part(api, "Body", COLORS)
    for s, n in SIDES:
        p.loft([("z", z, nacelle_shape(z, s)) for z in NACELLE_Z], f"エンジンの覆い（{n}）", "skin")
    p.cut(
        "x",
        -3000,
        3000,
        "吸気口の傾き",
        poly((-60, 4640), (-60, 4600), (-900, 3820), (-1100, 3820), (-1100, 4640)),
        color="skin",
    )
    body_loft(p, "胴体", "skin")
    for s, n in SIDES:
        p.loft(
            [("z", z, nacelle_shape(z, s, -34)) for z in (4600, 4100, 3400, 2500, 1700)],
            f"吸気口（{n}）",
            "black",
            "cut",
        )
    for s, n in SIDES:
        wing_loft(p, s, f"主翼（{n}）", "skin")
    canopy_loft(p, 0, 260, "背びれ", "skin")
    p.cut("x", -9000, 9000, "ガラスの範囲", GLASS_SIDE, color="frame")
    canopy_loft(p, 26, -120, "操縦席", "black", "cut", [z for z in CANOPY_Z if 4400 <= z <= 7100])
    for s, n in SIDES:
        p.revolve(
            "z",
            [(0, TAIL - 10), (520, TAIL - 10), (520, TAIL + 900), (0, TAIL + 900)],
            f"エンジンの後ろの穴（{n}）",
            "black",
            center=(s * ENGINE_X, ENGINE_Y),
            op="cut",
        )
    # 脚の格納部
    p.cut("y", -1200, -150, "前脚の格納部", NOSE_WELL, color="white")
    for s, n in SIDES:
        p.cut("y", -1300, -260, f"主脚の格納部（{n}）", main_well(s), color="white")
    seams(p)
    return p


def seams(p):
    """板の継ぎ目・動翼のすき間。"""
    both = lambda f: [band(9, *[(s * x, z) for x, z in f]) for s in (1, -1)]
    p.cut(
        "y",
        0,
        1500,
        "背中の継ぎ目",
        *both(zigzag(500, 1500, 1500)),
        *both(zigzag(420, 1500, -3300)),
        *both([(520, 1420), (420, -3240)]),
        color="black",
    )
    le = lambda x: 3150 + (x - 1300) * (-2050 - 3150) / 5250
    te = lambda x: -4350 + (x - 1300) * (-3300 + 4350) / 5250
    both18 = lambda *f: [band(16, *[(s * x, z) for x, z in f]) for s in (1, -1)]
    flaps = [
        *both18((2300, te(2300) - 60), (2300, te(2300) + 1050), (4350, te(4350) + 760), (4350, te(4350) - 60)),
        *both18((4400, te(4400) - 60), (4400, te(4400) + 750), (6150, te(6150) + 420), (6150, te(6150) - 60)),
        *both18((2350, le(2350) - 420), (6400, le(6400) - 210)),
    ]
    for k, f in enumerate(flaps):
        p.cut("y", -400, 400, f"動翼のすき間 {k + 1}", f, color="black")


def fins(api):
    """傾いた垂直尾翼（左右）。"""
    out = []
    for s, _ in SIDES:
        p = Part(api, "FinL" if s > 0 else "FinR", COLORS)
        fin_loft(p, s, "垂直尾翼", "skin")
        p.cut(
            "x",
            *sorted((s * 1400, s * 3400)),
            "方向舵のすき間",
            band(16, (420, -7300), (420, -6060), (2250, -6970), (2250, -7700)),
            color="black",
        )
        out.append(p)
    return out


def tailplanes(api):
    out = []
    for s, _ in SIDES:
        p = Part(api, "TailplaneL" if s > 0 else "TailplaneR", COLORS)
        wing_loft(p, s, "水平尾翼", "skin", TAILPLANE)
        p.extrude("x", *sorted((s * 1300, s * 1560)), "回転軸", "metal", circle(0, -6900, 70))
        out.append(p)
    return out


def markings(api):
    """塗り分けと文字: 表面から 1.5 mm 出した皮。"""
    parts = []

    def skin(name, make, color, *cuts):
        p = Part(api, name, COLORS)
        make(p, color)
        for axis, a0, a1, shapes in cuts:
            p.common(axis, a0, a1, "輪郭", *shapes)
        parts.append(p)

    le = lambda x: 3150 + (x - 1300) * (-2050 - 3150) / 5250
    te = lambda x: -4350 + (x - 1300) * (-3300 + 4350) / 5250
    for s, _ in SIDES:
        side = "L" if s > 0 else "R"
        lead = poly(
            (s * 2150, le(2150) - 130),
            (s * 6700, le(6700) - 110),
            (s * 6700, le(6700) + 300),
            (s * 2150, le(2150) + 300),
        )
        trail = poly(
            (s * 2150, te(2150) + 90), (s * 6700, te(6700) + 80), (s * 6700, te(6700) - 300), (s * 2150, te(2150) - 300)
        )
        skin(
            f"WingEdge{side}",
            lambda p, c, s=s: wing_loft(p, s, "翼の縁", c, d=1.5),
            "edge",
            ("y", -400, 400, [lead, trail]),
        )
        ring = [circle(s * 4700, -1750, 430), circle(s * 4700, -1750, 330)]
        star = poly(
            *[
                (s * 4700 + r * math.sin(a), -1750 + r * math.cos(a))
                for k in range(10)
                for r, a in [(290 if k % 2 == 0 else 120, math.pi * k / 5)]
            ]
        )
        skin(
            f"WingMark{side}",
            lambda p, c, s=s: wing_loft(p, s, "翼の印", c, d=1.2),
            "mark",
            ("y", 0, 400, [*ring, star]),
        )
        skin(
            f"FinTip{side}",
            lambda p, c, s=s: fin_loft(p, s, "尾翼の帯", c, d=1.5),
            "red",
            ("x", *sorted((s * 1400, s * 3500)), [poly((2120, -3500), (2300, -3500), (2300, -9000), (2120, -9000))]),
        )
    r0 = Part(api, "Radome", COLORS)
    body_loft(r0, "機首の覆い", "radome", 1.5, zs=[z for z in BODY_Z if z >= 7300])
    r0.common(
        "y",
        -900,
        900,
        "輪郭",
        poly(
            *[
                (x, z)
                for x, z in ((-900, 8500), (-450, 8350), (0, 8500), (450, 8350), (900, 8500), (900, 9800), (-900, 9800))
            ]
        ),
    )
    parts.append(r0)
    glare = Part(api, "AntiGlare", COLORS)
    body_loft(glare, "機首の上のつや消し", "black", 1.5, zs=[z for z in BODY_Z if 6400 <= z <= 8700])
    glare.common(
        "y",
        0,
        900,
        "輪郭",
        poly((-300, 6420), (300, 6420), (230, 7500), (90, 8260), (0, 8340), (-90, 8260), (-230, 7500)),
    )
    parts.append(glare)
    return parts


def fin_text(api):
    """垂直尾翼の番号（外側から読める向き）。"""
    out = []
    for s, _ in SIDES:
        p = Part(api, "FinTextL" if s > 0 else "FinTextR", COLORS)
        fin_loft(p, s, "番号", "mark", d=1.4)
        # X に垂直な面の (高さ, Z)。左の面は後ろから前へ、右の面は前から後ろへ読む
        p.common(
            "x",
            *sorted((s * 1400, s * 3500)),
            "文字",
            *[poly(*[(1250 + v, -5950 - s * u) for u, v in q]) for q in DIGITS],
        )
        lean = lambda y, s=s: s * (FIN_X + y * math.tan(CANT))  # 外側の面だけに残す
        p.common("z", -9000, -3000, "外側", poly((lean(0), 0), (s * 4000, 0), (s * 4000, 2650), (lean(2650), 2650)))
        out.append(p)
    return out


# 番号「07」の輪郭（横, 高さ）。0 は切れ目を入れて 1 本の線にする
DIGITS = [
    [(-320, 0), (-186, 0), (-186, 62), (-258, 62), (-258, 458), (-102, 458), (-102, 62), (-174, 62), (-174, 0), (-40, 0), (-40, 520), (-320, 520)],
    [(100, 0), (166, 0), (320, 458), (320, 520), (40, 520), (40, 458), (254, 458)],
]  # fmt: skip


def canopy(api):
    p = Part(api, "Canopy", COLORS)
    canopy_loft(p, 2, 200, "風防", "canopy")
    canopy_loft(p, 24, 150, "風防の内側", "canopy", "cut", CANOPY_Z)
    p.common("x", -900, 900, "ガラスの範囲", GLASS_SIDE)
    f = Part(api, "CanopyFrame", COLORS)
    canopy_loft(f, 0, 200, "枠", "frame")
    canopy_loft(f, 30, 150, "枠の内側", "frame", "cut", CANOPY_Z)
    f.common("x", -900, 900, "枠の範囲", band(46, (1500, 6640), (1000, 6560), (620, 6640)))
    return p, f


def cockpit(api):
    p = Part(api, "Cockpit", COLORS)
    p.extrude(
        "z",
        6250,
        6300,
        "計器盤",
        "black",
        chain((-330, 250), (330, 250), (330, 600), smooth((220, 760), (0, 800), (-220, 760)), (-330, 600)),
    )
    p.extrude(
        "z",
        6240,
        6252,
        "表示器",
        "lime",
        rect(-290, 520, -110, 680, 10),
        rect(-80, 480, 80, 700, 10),
        rect(110, 520, 290, 680, 10),
    )
    p.extrude("x", -70, 70, "照準器の台", "black", poly((780, 6500), (860, 6440), (860, 6330), (760, 6260)))
    p.extrude("x", -95, 95, "照準器のガラス", "chrome", poly((850, 6420), (1040, 6330), (1040, 6324), (850, 6414)))
    for s, n in SIDES:
        p.extrude(
            "x",
            *sorted((s * 270, s * 400)),
            f"横の操作盤（{n}）",
            "black",
            poly((250, 5150), (560, 5150), (590, 6250), (250, 6250)),
        )
    # 射出座席と操縦士
    p.extrude(
        "x",
        -230,
        230,
        "座席",
        "seat",
        poly((80, 5080), (80, 5760), (330, 5760), (300, 5330), (1020, 5080), (1040, 4960), (300, 4900)),
    )
    p.extrude("x", -190, 190, "頭当て", "black", poly((900, 5130), (1090, 5070), (1130, 4950), (900, 4930)))
    p.extrude("x", -30, 30, "座席の取っ手", "amber", poly((330, 5740), (420, 5760), (420, 5730), (330, 5700)))
    p.loft(
        [
            ("y", y, ellipse(0, z, a, b))
            for y, z, a, b in (
                (330, 5420, 190, 150),
                (520, 5370, 200, 140),
                (700, 5320, 225, 135),
                (800, 5290, 160, 105),
                (850, 5290, 80, 80),
            )
        ],
        "操縦士の体",
        "green",
    )
    for s, n in SIDES:
        p.sweep(
            ("x", s * 235, path((740, 5310), (610, 5310), via((525, 5345), (490, 5430)), (440, 5690))),
            ("y", 740, circle(s * 235, 5310, 58)),
            f"腕（{n}）",
            "green",
        )
    p.revolve("y", None, "ヘルメット", "white", center=(0, 5325), ball=(965, 135))
    p.revolve("y", [(118, 905), (143, 905), (143, 1010), (118, 1010)], "バイザー", "black", center=(0, 5325))
    p.extrude("z", 5420, 5490, "酸素マスク", "black", rect(-55, 850, 55, 925, 20))
    return p


# ------------------------------------------------------------ エンジン
def nozzle(api, lit):
    """推力の出口。軸 = Z、原点 = 機体の後端。"""
    p = Part(api, "NozzleLit" if lit else "Nozzle", COLORS)
    n = 16
    p.revolve("z", [(470, 880), (512, 880), smooth((516, 300), (500, 0)), (460, 0)], "外の筒", "dark")
    p.revolve(
        "z",
        [(455, 60), (505, 60), smooth((500, -300), (440, -760)), (418, -760), smooth((440, -300), (425, 60))],
        "絞り",
        "hot",
    )
    gap = p.cut("z", -800, -40, "羽根のすき間", poly((470, -7), (560, -9), (560, 9), (470, 7)), color="black")
    p.circular(gap, "z", n, "羽根のすき間の配列")
    p.revolve("z", [(380, -20), (430, -20), (415, 20), (380, 20)], "のどの輪", "metal")
    p.revolve("z", [(0, 780), (470, 780), (470, 800), (0, 800)], "後ろの円板", "core" if lit else "black")
    p.revolve("z", [(0, 560), smooth((90, 600), (150, 780)), (0, 780)], "タービンの芯", "flame" if lit else "metal")
    for k, r in enumerate((230, 320, 405)):
        p.revolve(
            "z",
            [(r - 14, 660), (r + 14, 660), (r + 4, 720), (r - 4, 720)],
            f"炎を保つ輪 {k + 1}",
            "flame" if lit else "metal",
        )
    return p


def fan(api):
    """吸気口の奥に見えるファン。原点 = 円板の中心。"""
    p = Part(api, "Fan", COLORS)
    p.extrude("z", -30, 0, "奥の板", "black", circle(0, 0, 430))
    blade = p.extrude("z", -10, 40, "羽根", "metal", poly((-14, 90), (18, 90), (70, 405), (20, 412)))
    p.circular(blade, "z", 24, "羽根の配列")
    p.revolve("z", [(0, 0), (120, 0), smooth((90, 110), (0, 210))], "中心", "chrome")
    return p


# ------------------------------------------------------------ 脚
def tyre(p, axis_y, z, x, r, w, name):
    h = w / 2
    a = lambda pts: [
        (q[0], *[(m[0], x + m[1]) for m in q[1:]]) if q[0] in ("smooth", "via") else (q[0], x + q[1]) for q in pts
    ]
    p.revolve(
        "x",
        a(
            [
                (r * 0.56, -h * 0.8),
                smooth((r * 0.75, -h), (r * 0.95, -h * 0.85), (r, -h * 0.4)),
                (r, h * 0.4),
                smooth((r * 0.95, h * 0.85), (r * 0.75, h), (r * 0.56, h * 0.8)),
            ]
        ),
        f"{name}タイヤ",
        "tire",
        center=(axis_y, z),
    )
    p.revolve(
        "x",
        a(
            [
                (0, -h * 0.5),
                (r * 0.3, -h * 0.55),
                (r * 0.5, -h * 0.8),
                (r * 0.58, -h * 0.8),
                (r * 0.58, h * 0.8),
                (r * 0.5, h * 0.8),
                (r * 0.3, h * 0.55),
                (0, h * 0.5),
            ]
        ),
        f"{name}ホイール",
        "white",
        center=(axis_y, z),
    )


def nose_gear(api):
    p, z = Part(api, "NoseGear", COLORS), 5700
    r = 290
    y = GROUND + r
    p.extrude("y", -1450, -170, "前脚の柱", "white", circle(0, z, 78))
    p.extrude("y", y - 40, -1440, "伸び縮みする軸", "chrome", circle(0, z, 48))
    p.extrude("x", -190, 190, "車軸", "metal", circle(y, z, 42))
    for s, n in SIDES:
        tyre(p, y, z, s * 170, r, 150, f"{n}の")
    p.extrude("x", -30, 30, "斜めの支え", "white", poly((-1250, z), (-1180, z), (-300, z + 850), (-370, z + 890)))
    p.extrude(
        "x",
        -22,
        22,
        "リンク",
        "metal",
        poly((-1400, z - 60), (-1560, z - 210), (-1750, z - 50), (-1720, z - 30), (-1560, z - 160), (-1420, z - 30)),
    )
    p.revolve("z", [(0, z + 60), (75, z + 60), (90, z + 130), (0, z + 130)], "着陸灯の箱", "white", center=(0, -1120))
    p.revolve("z", [(0, z + 128), (80, z + 128), (80, z + 136), (0, z + 136)], "着陸灯", "core", center=(0, -1120))
    for s, n in SIDES:
        p.extrude(
            "x",
            *sorted((s * 250, s * 274)),
            f"扉（{n}）",
            "skin",
            poly((-470, 6880), (-1080, 6700), (-1080, 5400), (-470, 5270)),
        )
    return p


def main_gear(api):
    out = []
    for s, _ in SIDES:
        p, z, x = Part(api, "MainGearL" if s > 0 else "MainGearR", COLORS), -1250, s * 1480
        r = 440
        y = GROUND + r
        p.extrude("y", -1450, -280, "主脚の柱", "white", circle(x, z, 105))
        p.extrude("y", y - 60, -1440, "伸び縮みする軸", "chrome", circle(x, z, 66))
        p.extrude("x", *sorted((x - s * 60, x + s * 330)), "車軸", "metal", circle(y, z, 60))
        tyre(p, y, z, x + s * 270, r, 290, "")
        p.extrude(
            "x",
            *sorted((x - s * 32, x + s * 32)),
            "斜めの支え",
            "white",
            poly((-1240, z), (-1150, z + 30), (-330, z + 780), (-400, z + 840)),
        )
        p.extrude(
            "x",
            *sorted((x - s * 24, x + s * 24)),
            "リンク",
            "metal",
            poly(
                (-1420, z - 80), (-1540, z - 260), (-1690, z - 60), (-1650, z - 40), (-1540, z - 190), (-1440, z - 40)
            ),
        )
        p.extrude(
            "z",
            -2000,
            -400,
            "扉",
            "skin",
            poly((s * 1880, -330), (s * 1905, -330), (s * 2140, -1010), (s * 2115, -1015)),
        )
        out.append(p)
    return out


def doors(api):
    """閉じた脚の扉（飛んでいるとき）。胴体・エンジンの覆いと同じ面。"""
    p = Part(api, "GearDoors", COLORS)
    body_loft(p, "扉の面", "skin")
    for s, n in SIDES:
        p.loft([("z", z, nacelle_shape(z, s)) for z in NACELLE_Z], f"覆いの面（{n}）", "skin")
    for s, n in SIDES:
        wing_loft(p, s, f"翼の面（{n}）", "skin")
    inner = lambda q, d: poly(*inset(q, d))
    well = lambda s: [(s * 1180, -300), (s * 1800, -300), (s * 1880, -1300), (s * 1780, -2050), (s * 1180, -2050)]
    p.common(
        "y",
        -1300,
        -262,
        "扉の輪郭",
        rect(-243, 5257, -5, 6893),
        rect(5, 5257, 243, 6893),
        inner(well(1), 7),
        inner(well(-1), 7),
    )
    return p


def details(api):
    """灯火と、空気を測る管。"""
    p = Part(api, "Details", COLORS)
    p.revolve("z", [(0, 9600), (14, 9600), (11, 10150), smooth((8, 10290), (0, 10350))], "空気を測る管", "metal")
    for s, n in SIDES:
        x, le, te, t = WING[1]
        p.loft(
            [
                ("z", z, ellipse(s * (x + 2), 0, a, b))
                for z, a, b in ((-1980, 6, 6), (-2140, 32, 26), (-2700, 40, 30), (-3350, 24, 20), (-3520, 5, 5))
            ],
            f"翼端の覆い（{n}）",
            "edge",
        )
        p.revolve("z", None, f"翼端の灯（{n}）", "red" if s > 0 else "lime", center=(s * (x + 24), 0), ball=(-2230, 28))
    return p


def nozzles(api):
    return nozzle(api, False), nozzle(api, True)


BUILDERS = [
    body,
    fins,
    tailplanes,
    markings,
    fin_text,
    canopy,
    cockpit,
    nozzles,
    fan,
    nose_gear,
    main_gear,
    doors,
    details,
]


# ------------------------------------------------------------ 組み立て
def assemble(api, P):
    for name, flying in (("Jet_asm", False), ("Jet_flight", True)):
        a = Asm(api, name)
        a.place(P["Body"])
        fixed = [
            "FinL",
            "FinR",
            "Canopy",
            "CanopyFrame",
            "Cockpit",
            "Details",
            "Radome",
            "AntiGlare",
            "FinTextL",
            "FinTextR",
        ]
        fixed += [n + side for n in ("WingEdge", "WingMark", "FinTip") for side in "LR"]
        fixed += ["GearDoors"] if flying else ["NoseGear", "MainGearL", "MainGearR"]
        for n in fixed:
            a.place(P[n])
        for s in (1, -1):
            a.place(P["NozzleLit" if flying else "Nozzle"], (s * ENGINE_X, ENGINE_Y, TAIL))
            a.place(P["Fan"], (s * 1330, -440, 1760))
            a.place(P["TailplaneL" if s > 0 else "TailplaneR"], (0, 0, 0))
        a.report()
        save(api, HERE, {name: a})


if __name__ == "__main__":
    api = new_api()
    P = make_parts(api, HERE, BUILDERS)
    assemble(api, P)
