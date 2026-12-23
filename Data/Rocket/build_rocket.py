"""宇宙から帰ってきて、また飛べる 2 段式のロケット「TSUBAME」（オリジナルのデザイン。全高 約 48.5 m、直径 4.2 m）と発射台を作る。

    python Data/Rocket/build_rocket.py

ロケットの座標: Y = 機軸（0 = 1 段目のノズルの出口）、-Z = 宇宙船の背中（窓・乗り込み口）、+Z = 腹（耐熱タイル）、±X = フラップ。
発射台の座標: Y = 0 が地面、原点の真上にロケット、-X に整備塔。炎は ±Z へ抜ける。敷地は 27 m 角。
1 段目も宇宙船も、脚を開いて垂直に着陸する。くり返す部品（エンジン・脚・格子フィン・塔の 1 階分）は 1 つ作って並べる。

- Rocket_asm: 打ち上げの姿（脚とフィンは畳んである）
- Booster_asm・Ship_asm: 着陸した姿 / Booster_landing: 着陸の噴射中 / Ship_flight: 飛んでいる宇宙船
- Pad_asm: 発射台だけ / LaunchSite_asm: 発射台にロケットを立てたもの / Landing_asm: 着陸場に戻った 2 機
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "white": "#eef0f2", "graphite": "#25292f", "tile": "#17191d", "tile2": "#2b2f35", "accent": "#e8501e", "metal": "#a9afb7", "bell": "#8a6f5c", "inner": "#3a302b",
    "titan": "#7f8287", "black": "#0c0d10", "glass": "#10202e", "steel": "#3b434d", "deck": "#6a727b", "concrete": "#a9a8a3", "scorch": "#5d5b58",
    "paint": "#f2f3f3", "yellow": "#f0b323", "lamp": "#fff3d9", "panel": "#c9ced4", "pipe": "#d5dadf", "blue": "#2f6da8", "flame": "#ff9a4a", "core": "#dbe7ff",
}  # fmt: skip

R = 2100.0
STAGE = 29500.0  # 1 段目と宇宙船の境
NOSE0, NOSE_L = 40600.0, 7900.0
TOP = NOSE0 + NOSE_L
HATCH = 38400.0  # 乗り込み口の床
LEG_AZ = (45, 135, 225, 315)
# 発射台
SLAB = 300.0
TABLE = 6500.0  # 発射架台の上面
LIFT = 5900.0  # 発射台の上でのロケットの原点の高さ
TOWER_X, HALF, BAY, BAYS = -8500.0, 2250.0, 4000.0, 14
FACE = TOWER_X + HALF + 160  # 塔のロケット側の面


def nose(y, d=0.0):
    """宇宙船の先の半径。d だけ外へ。"""
    t = max(0.0, (y - NOSE0) / NOSE_L)
    return R * (1 - min(t, 1.0) ** 1.9) ** 0.72 + d


NOSE_Y = [NOSE0 + NOSE_L * t for t in (0.05, 0.14, 0.26, 0.4, 0.54, 0.67, 0.78, 0.87)]
CAP = NOSE_Y[-1]  # ここから先は、耐熱材の先端


def shell(p, y0, y1, d0, d1, name, color):
    """機体の表面から d0..d1 だけ外の、薄い皮（印・窓・タイルの元）。"""
    ys = [y for y in NOSE_Y if y0 < y < y1]
    if y1 <= NOSE0:
        pts = [(R + d0, y0), (R + d1, y0), (R + d1, y1), (R + d0, y1)]
    else:
        lo = [y0] if y0 >= NOSE0 else [y0, NOSE0]
        side = lambda d: [(nose(y, d), y) for y in [lo[-1], *ys, y1]]
        out, back = side(d1), side(d0)[::-1]
        pts = [(R + d0, y0), (R + d1, y0)] if len(lo) == 2 else [back[-1]]
        pts += [out[0], smooth(*out[1:]), back[0], smooth(*back[1:])]
    return p.revolve("y", pts, name, color)


def tube(p, y0, y1, r, name, color, r0=0.0, center=(0, 0)):
    return p.revolve("y", [(r0, y0), (r, y0), (r, y1), (r0, y1)], name, color, center=center)


# ------------------------------------------------------------ 1 段目
def booster(api):
    p = Part(api, "Booster", COLORS)
    tube(p, 3400, 25500, R, "タンク", "white")
    tube(p, 1000, 3400, R + 25, "エンジンの覆い", "graphite")
    tube(p, 25500, STAGE, R + 12, "段の間の筒", "graphite")
    for i, (y, h) in enumerate(((3400, 160), (24600, 420), (24350, 90))):
        tube(p, y, y + h, R + 27 if i == 0 else R + 7, f"色の帯 {i + 1}", "accent")
    p.extrude("y", 3700, 24250, "配管の覆い", "white", rect(-270, -R - 150, 270, -R + 200, 60))
    p.extrude("y", 10500, 24250, "細い配管の覆い", "white", rect(-90, R - 100, 90, R + 90, 30))
    rings = [6400, 9400, 12400, 13200, 16200, 19200, 22200]
    for i, y in enumerate(rings):
        p.revolve(
            "y", [(R - 9, y), (R + 5, y), (R + 5, y + 22), (R - 9, y + 22)], f"溶接の線 {i + 1}", "panel", op="cut"
        )
    p.revolve("y", [(0, 990), (R - 60, 990), (R - 60, 1450), (0, 1450)], "底のくぼみ", "scorch", op="cut")
    p.revolve("y", [(0, 25900), (R - 110, 25900), (R - 110, STAGE + 10), (0, STAGE + 10)], "筒の中", "black", op="cut")
    for k in range(4):  # 姿勢を変える小さなガスの噴射口
        u, v = polar(R - 40, 90 * k)
        p.extrude("y", 25000 + 60, 25440, f"姿勢制御の噴射口 {k + 1}", "graphite", circle(u, v, 170))
    return p


def engine(api):
    """1 段目のエンジン。原点 = ノズルの出口。上端 1450。"""
    p = Part(api, "Engine", COLORS)
    bell(p, 480, 135, 1000)
    tube(p, 1000, 1450, 215, "燃焼室", "metal")
    tube(p, 1180, 1430, 120, "ポンプ", "metal", center=(290, 60))
    tube(p, 1240, 1400, 85, "弁", "graphite", center=(-240, 130))
    return p


def bell(p, r, throat, h):
    """鐘の形のノズル（中は空）。"""
    f = flow({0: r, h * 0.3: r * 0.87, h * 0.6: r * 0.66, h * 0.85: r * 0.4, h: throat})
    ys = [h * t for t in (0.2, 0.4, 0.6, 0.8, 1.0)]
    p.revolve("y", [(0, 0), (r, 0), smooth(*[(f(y), y) for y in ys]), (0, h)], "ノズル", "bell")
    p.revolve(
        "y",
        [(0, -5), (r - 22, -5), smooth(*[(f(y) - 24, y) for y in ys[:-1]]), (0, ys[-2])],
        "ノズルの中",
        "inner",
        op="cut",
    )
    for i, t in enumerate((0.012, 0.28, 0.55)):
        y = h * t
        q = f(y + 40)
        p.revolve("y", [(q - 12, y), (q + 24, y), (q + 24, y + 38), (q - 12, y + 38)], f"補強の輪 {i + 1}", "metal")


def ship_engine(api):
    """真空用の大きなノズルのエンジン。原点 = ノズルの出口。上端 2200。"""
    p = Part(api, "ShipEngine", COLORS)
    bell(p, 800, 150, 1700)
    tube(p, 1700, 2260, 230, "燃焼室", "metal")
    tube(p, 1850, 2180, 130, "ポンプ", "metal", center=(320, 0))
    return p


# ------------------------------------------------------------ 着陸脚
def leg_builder(api, name, length, w0, w1, color):
    """畳んだ姿の脚。原点 = 付け根の軸（機体の表面）、+Y へ伸び、+Z が外。機体の丸みに沿った覆いを兼ねる。"""
    p = Part(api, name, COLORS)
    gap, rr = 45.0, R + 45
    k = length / 8000

    def crescent(w, t):
        a = math.asin(w / 2 / rr)
        at = lambda r, b: (r * math.sin(b), r * math.cos(b) - R)
        e = a * 0.82
        return chain(
            at(rr, -a), via(at(rr, 0), at(rr, a)), at(rr + t * 0.55, a * 0.97), at(rr + t, e), via(at(rr + t, 0), at(rr + t, -e)), at(rr + t * 0.55, -a * 0.97)
        )  # fmt: skip

    secs = [
        (0, w0, 150 * k),
        (length * 0.12, w0, 330 * k),
        (length * 0.55, (w0 + w1) / 2, 290 * k),
        (length, w1, 170 * k),
    ]
    p.loft([("y", y, crescent(w, t)) for y, w, t in secs], "脚の覆い", color, straight=True)
    p.extrude("x", -w0 * 0.42, w0 * 0.42, "付け根の軸", "metal", circle(60, gap + 90 * k, 75 * k))
    # 開くと上に見える側の、軽くするくぼみ
    for i, (a, b) in enumerate(((0.16, 0.36), (0.4, 0.6), (0.74, 0.92))):
        half = lambda t: (w0 + (w1 - w0) * t) / 2 * 0.62
        p.cut(
            "z",
            -400,
            gap + 95 * k,
            f"くぼみ {i + 1}",
            poly((-half(a), length * a), (half(a), length * a), (half(b), length * b), (-half(b), length * b)),
            color="graphite",
        )
    return p


def leg(api):
    return leg_builder(api, "Leg", 8000, 1800, 640, "white")


def ship_leg(api):
    return [
        leg_builder(api, "ShipLeg", 4300, 1150, 480, "white"),
        leg_builder(api, "ShipLegTile", 4300, 1150, 480, "tile"),
    ]


def foot(api):
    """脚の先の、地面に付く皿。原点 = 首の中心。"""
    p = Part(api, "Foot", COLORS)
    p.revolve("y", [(0, -260), (420, -260), (470, -200), (400, -130), (150, -60), (150, 40), (0, 40)], "皿", "graphite")
    p.revolve("y", None, "首", "metal", ball=(0, 170))
    return p


def strut(api, name, length, r):
    """伸び縮みする支え。原点から -Y へ length。"""
    p = Part(api, name, COLORS)
    for i, (a, b, q, c) in enumerate(
        ((0, 0.42, 1.0, "white"), (0.42, 0.74, 0.78, "metal"), (0.74, 1.0, 0.58, "metal"))
    ):
        tube(p, -length * b, -length * a, r * q, f"筒 {i + 1}", c)
    p.revolve("y", None, "上の継手", "graphite", ball=(0, r * 1.25))
    p.revolve("y", None, "下の継手", "graphite", ball=(-length, r * 0.95))
    return p


# 開いた脚の形: 付け根の高さ、長さ、開く角度、支えの上端の高さ、支えの付く所（脚に沿った割合）、支えの太さ
BOOSTER_LEG = dict(y=1700.0, length=8000.0, open=115.0, top=6900.0, at=0.67, r=150.0)
SHIP_LEG = dict(y=STAGE + 350, length=4300.0, open=139.0, top=STAGE + 3700, at=0.7, r=90.0)


def leg_points(g):
    """開いた脚の、先・支えの下端・上端の (外向き, 高さ)。"""
    a = math.radians(g["open"])
    along = lambda s: (R + s * math.sin(a) + 60 * math.cos(a) * 0, g["y"] + s * math.cos(a))
    return along(g["length"] - 60), along(g["length"] * g["at"]), (R - 20, g["top"])


def strut_length(g):
    _, low, top = leg_points(g)
    return math.dist(low, top)


def struts(api):
    return [strut(api, n, strut_length(g), g["r"]) for n, g in (("Strut", BOOSTER_LEG), ("ShipStrut", SHIP_LEG))]


# ------------------------------------------------------------ 格子フィン
def grid_fin(api):
    """開いた姿の格子フィン。原点 = 付け根、+Z へ伸び、気流は Y の向きに抜ける。"""
    p = Part(api, "GridFin", COLORS)
    w, z0, z1, t = 820, 260, 2160, 230
    outline = poly(
        (-w + 180, z0),
        (w - 180, z0),
        (w, z0 + 220),
        (w, z1 - 260),
        (w - 260, z1),
        (-w + 260, z1),
        (-w, z1 - 260),
        (-w, z0 + 220),
    )
    p.extrude("y", -t / 2, t / 2, "枠", "titan", outline)
    pitch, wall = 330.0, 34.0
    h = (pitch - wall) / 2
    cells = []
    for i in range(-6, 7):
        for j in range(0, 16):
            if (i + j) % 2:
                continue
            u, v = i * pitch / 2, z0 + 50 + j * pitch / 2
            edge = lambda x, z: (
                abs(x) <= w - 60
                and z0 + 60 <= z <= z1 - 60
                and abs(x) + z <= w + z1 - 330
                and abs(x) - z <= w - z0 - 290
            )
            if all(edge(u + a * h, v + b * h) for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                cells.append(poly((u - h, v), (u, v - h), (u + h, v), (u, v + h)))
    p.cut("y", -t, t, "格子の目", *cells, color="titan")
    p.extrude("z", 0, z0 + 60, "腕", "metal", circle(0, 0, 105))
    p.extrude("x", -330, 330, "付け根の台", "graphite", rect(-170, -60, 170, 90, 40))
    return p


# ------------------------------------------------------------ 宇宙船
AFT = [(R - 120, 30300), (R + 1950, 30300), (R + 2050, 30500), (R + 1750, 32900), (R - 120, 36000)]
FORE = [(nose(42300) - 120, 42300), (nose(42300) + 1080, 42500), (nose(42300) + 900, 43700), (nose(45600) - 120, 45600)]


def ship(api):
    p = Part(api, "Ship", COLORS)
    ys = NOSE_Y
    p.revolve(
        "y",
        [(0, STAGE), (R, STAGE), (R, NOSE0), smooth(*[(nose(y), y) for y in ys]), (0, CAP)],
        "胴体",
        "white",
    )
    tip = [CAP + (TOP + 35 - CAP) * t for t in (0.3, 0.55, 0.75, 0.9)]
    p.revolve(
        "y",
        [(0, CAP), (nose(CAP, 35), CAP), smooth(*[(nose(y - 35 * (y - CAP) / (TOP - CAP), 35 * (1 - (y - CAP) / (TOP - CAP)) + 8), y) for y in tip], (0, TOP + 35)), ],
        "先端の耐熱材",
        "tile",
    )  # fmt: skip
    for s, n in ((1, "左"), (-1, "右")):
        for q, m, t in ((AFT, "後ろ", 120), (FORE, "前", 85)):
            shape = [(s * x, y) for x, y in q]
            p.extrude("z", -t, 0, f"{m}のフラップの背（{n}）", "white", poly(*shape))
            p.extrude("z", 0, t, f"{m}のフラップの腹（{n}）", "tile", poly(*shape))
        tube(p, 30100, 36200, 230, f"後ろのフラップの軸（{n}）", "graphite", center=(s * (R - 20), 0))
    tube(p, STAGE, STAGE + 180, R + 8, "裾の輪", "graphite")
    p.revolve(
        "y", [(0, STAGE - 5), (R - 90, STAGE - 5), (R - 90, STAGE + 60), (0, STAGE + 60)], "底", "scorch", op="cut"
    )
    tube(p, 36700, 36950, R + 7, "色の帯", "accent")
    p.revolve("y", [(R - 9, 33200), (R + 5, 33200), (R + 5, 33222), (R - 9, 33222)], "溶接の線", "panel", op="cut")
    # 乗り込み口（背中）
    p.cut("z", -R - 100, -R + 130, "乗り込み口の枠", rect(-560, HATCH, 560, HATCH + 1900, 220), color="graphite")
    p.extrude("z", -R + 60, -R + 200, "乗り込み口の扉", "panel", rect(-500, HATCH + 60, 500, HATCH + 1840, 190))
    p.extrude("z", -R + 40, -R + 100, "扉の窓", "glass", circle(0, HATCH + 1350, 170))
    return p


def heat_shield(api):
    """腹側の耐熱材（下地と、その上のタイル）。"""
    base, tiles = shield_layer(api, "HeatShield", 0, 16, "tile"), shield_layer(api, "Tiles", 16, 32, "tile2")
    size, gap = 560, 24
    ys = [STAGE + 190 + size * k for k in range(1, 40) if STAGE + 190 + size * k < CAP - 200]
    tiles.cut("z", -20, 2300, "横の目地", *[rect(-2400, y, 2400, y + gap) for y in ys], color="tile")
    tiles.cut(
        "z",
        -20,
        2300,
        "縦の目地",
        *[rect(x - gap / 2, STAGE, x + gap / 2, TOP) for x in range(-3 * size, 4 * size, size)],
        color="tile",
    )
    return [base, tiles]


def shield_layer(api, name, d0, d1, color):
    p = Part(api, name, COLORS)
    shell(p, STAGE + 190, CAP - 5, d0, d1, "耐熱材", color)
    p.common("z", 0, 3000, "腹の側", rect(-3000, STAGE, 3000, TOP))
    notch = []
    for s in (1, -1):
        notch += [poly(*[(s * x, y) for x, y in ((1600, 30000), (2600, 30000), (2600, 36300), (1600, 36300))])]
        notch += [poly(*[(s * x, y) for x, y in ((1000, 42200), (2600, 42200), (2600, 45700), (1000, 45700))])]
    p.cut("z", -10, 95, "フラップの逃げ", notch[1], notch[3], color=color)
    p.cut("z", -10, 240, "フラップの軸の逃げ", notch[0], notch[2], color=color)
    return p


def windows(api):
    """操縦席の窓（背中の側）。"""
    p = Part(api, "Windows", COLORS)
    shell(p, 41500, 45200, 1, 16, "窓の面", "glass")
    panes = []
    for s in (1, -1):
        panes += [
            poly((s * 60, 42500), (s * 640, 42560), (s * 520, 43900), (s * 60, 44150)),
            poly((s * 760, 42580), (s * 1330, 42700), (s * 1080, 43500), (s * 640, 43830)),
        ]
    p.common("z", -3000, -300, "窓の形", *panes)
    return p


def name_text(api):
    """機体の名前（+Z から読む。下から上へ）。"""
    p = Part(api, "Name", COLORS)
    shell(p, 6000, 24000, 1, 9, "文字の面", "graphite")
    p.common("z", 0, 3000, "文字", text(640, 16600, "TSUBAME", 1280, "center", 90))
    return p


def swallow():
    """上へ飛ぶツバメの輪郭（中心が原点、高さ 約 2.3 m）。"""
    half = (
        [(330, 420), (900, 330), (1320, -330)],
        [(820, -60), (420, -60), (230, -130)],
        (150, -560),
        (470, -1250),
        (0, -780),
    )
    lead, trail, waist, tail, notch = half
    m = lambda q: (-q[0], q[1])
    return chain(
        (0, 1050), smooth((130, 880), (170, 600), lead[0]), smooth(*lead[1:]), smooth(*trail), waist, tail, notch,
        m(tail), m(waist), m(trail[-1]), smooth(*map(m, trail[-2::-1]), m(lead[-1])), smooth(m(lead[1]), m(lead[0])), smooth((-170, 600), (-130, 880), (0, 1050)),
    )  # fmt: skip


def emblem(api):
    """ツバメの印（+Z の側。中心の高さが 0）。"""
    p = Part(api, "Emblem", COLORS)
    tube(p, -1500, 1500, R + 9, "印の面", "accent", r0=R + 1)
    p.common("z", 0, 3000, "ツバメ", swallow())
    return p


def plume(api):
    """噴射の炎。原点 = ノズルの出口、-Y へ。"""
    p = Part(api, "Plume", COLORS)
    p.revolve("y", [(0, -5), (430, -5), smooth((540, -500), (600, -1500)), (0, -1500)], "炎の根元", "core")
    p.revolve(
        "y", [(0, -1500), (600, -1500), smooth((610, -3000), (480, -6000), (230, -8600), (0, -9600))], "炎", "flame"
    )
    p.revolve("y", [(0, 300), (300, 300), (440, -4), (0, -4)], "炎の芯", "core")
    return p


# ------------------------------------------------------------ 発射台
def slab(api):
    p = Part(api, "Slab", COLORS)
    s = 13500
    p.extrude("y", 0, SLAB, "コンクリートの床", "concrete", rect(-s, -s, s, s, 900))
    p.cut("y", SLAB - 40, SLAB, "炎の通り道の焦げ", rect(-3000, -s + 700, 3000, s - 700), color="scorch")
    line = lambda x0, z0, x1, z1: rect(x0, z0, x1, z1)
    e, w = s - 700, 160
    edge = [
        line(3300, e - w, e, e), line(-e, e - w, -3300, e), line(3300, -e, e, -e + w), line(-e, -e, -3300, -e + w),
        line(e - w, -e + w + 1, e, e - w - 1), line(-e, -e + w + 1, -e + w, e - w - 1),
    ]  # fmt: skip
    p.extrude("y", SLAB - 5, SLAB + 6, "縁の線", "yellow", *edge)
    bars = [
        poly((x, z), (x + 350, z), (x + 750, z + 800), (x + 400, z + 800))
        for z in (10700, -11500)
        for x in (*range(3600, 11500, 900), *range(-12200, -4400, 900))
    ]
    p.extrude("y", SLAB - 5, SLAB + 6, "しま模様", "yellow", *bars)
    return p


def table(api):
    """発射架台と、炎を左右へ逃がす偏向板。"""
    p = Part(api, "LaunchTable", COLORS)
    a, c = 4500, 1100
    octagon = lambda a, c: poly(
        (-a + c, -a), (a - c, -a), (a, -a + c), (a, a - c), (a - c, a), (-a + c, a), (-a, a - c), (-a, -a + c)
    )
    p.extrude("y", 5300, TABLE, "架台", "steel", octagon(a, c), circle(0, 0, 2620))
    p.extrude("y", TABLE - 160, TABLE, "上の板", "deck", octagon(a + 350, c + 100), circle(0, 0, 2560))
    p.extrude("y", 4950, 5300, "下の縁", "accent", octagon(a + 60, c), circle(0, 0, 2750))
    for i, (x, z) in enumerate(((1, 1), (1, -1), (-1, 1), (-1, -1))):
        p.extrude(
            "y",
            SLAB,
            4950,
            f"柱 {i + 1}",
            "concrete",
            rect(x * 3850 - 480, z * 3750 - 480, x * 3850 + 480, z * 3750 + 480, 120),
        )
    # 偏向板: 炎を ±Z へ曲げる
    p.extrude(
        "x",
        -2850,
        2850,
        "炎の偏向板",
        "scorch",
        chain(
            (SLAB, -5600),
            (SLAB, 5600),
            (SLAB + 150, 5600),
            smooth((900, 2900), (2100, 1150), (3900, 0)),
            smooth((2100, -1150), (900, -2900), (SLAB + 150, -5600)),
        ),
    )
    for x in (-1, 1):
        p.extrude(
            "x",
            *sorted((x * 2850, x * 3150)),
            f"偏向板の壁 {x}",
            "concrete",
            poly((SLAB, -5900), (SLAB, 5900), (1700, 5900), (4300, 2600), (4300, -2600), (1700, -5900)),
        )
    # 機体を押さえる爪
    ids = [
        p.extrude(
            "x",
            -330,
            330,
            "押さえの台",
            "accent",
            poly(
                (TABLE, 1960),
                (LIFT + 1000, 1960),
                (LIFT + 1000, 2160),
                (TABLE + 1150, 2220),
                (TABLE + 1150, 2500),
                (TABLE + 500, 3250),
                (TABLE, 3250),
            ),
        ),
        p.extrude("x", -430, 430, "押さえの足", "steel", rect(TABLE - 60, 2400, TABLE + 220, 3450)),
    ]
    p.circular(ids, "y", 4, "押さえの配列")
    # 手すりと、水をまく管
    posts = [(x * 4750, z) for x in (1, -1) for z in (-3400, -1700, 0, 1700, 3400)] + [
        (x, z * 4750) for z in (1, -1) for x in (-3400, -1700, 1700, 3400)
    ]
    p.extrude("y", TABLE - 20, TABLE + 1100, "手すりの柱", "yellow", *[circle(x, z, 32) for x, z in posts])
    rail = 4750
    for i, y in enumerate((TABLE + 560, TABLE + 1070)):
        p.extrude("y", y, y + 55, f"手すり {i + 1}", "yellow", octagon(rail + 28, c + 210), octagon(rail - 28, c + 190))
    p.revolve("y", [(3050, 4650), (3230, 4650), (3230, 4830), (3050, 4830)], "水をまく輪の管", "blue")
    return p


def bay(api):
    """整備塔の 1 階分（高さ 4 m）。原点 = 床の中心。階段は手前（+Z）、昇降機は奥。"""
    p, h, b = Part(api, "TowerBay", COLORS), HALF, BAY
    p.extrude(
        "y",
        0,
        b,
        "柱",
        "steel",
        *[rect(x * h - 160, z * h - 160, x * h + 160, z * h + 160) for x in (1, -1) for z in (1, -1)],
    )
    p.extrude(
        "y",
        b - 260,
        b,
        "はり",
        "steel",
        rect(-h - 110, -h - 110, h + 110, h + 110),
        rect(-h + 110, -h + 110, h - 110, h - 110),
    )
    brace = lambda q0, q1: poly((q0[0] - 85, q0[1]), (q0[0] + 85, q0[1]), (q1[0] + 85, q1[1]), (q1[0] - 85, q1[1]))
    cross = [((-h + 200, 0), (h - 200, b - 260)), ((h - 200, 0), (-h + 200, b - 260))]
    for z in (1, -1):
        for i, (q0, q1) in enumerate(cross):
            o = z * h + (i * 2 - 1) * 36
            p.extrude("z", o - 35, o + 35, f"筋交い {'手前' if z > 0 else '奥'} {i + 1}", "steel", brace(q0, q1))
    for i, (q0, q1) in enumerate(cross):  # ロケットと反対の側
        o = -h + (i * 2 - 1) * 36
        p.extrude(
            "x",
            o - 35,
            o + 35,
            f"筋交い 裏 {i + 1}",
            "steel",
            poly(
                *[
                    (y, x)
                    for x, y in ((q0[0] - 85, q0[1]), (q0[0] + 85, q0[1]), (q1[0] + 85, q1[1]), (q1[0] - 85, q1[1]))
                ]
            ),
        )
    p.extrude(
        "y",
        b - 60,
        b,
        "床",
        "deck",
        rect(-h + 100, -h + 100, h - 100, h - 100),
        rect(-1500, 250, 1350, 1950),
        rect(-1700, -1900, 300, -100),
    )
    # 折り返しの階段（のこぎりの歯の断面を、幅の向きに押し出す）
    n, rise, run = 10, b / 20, 230.0

    def flight(x0, y0, s):
        up = [(x0, y0)]
        for k in range(n):
            up += [(x0 + s * k * run, y0 + (k + 1) * rise), (x0 + s * (k + 1) * run, y0 + (k + 1) * rise)]
        end = up[-1]
        return poly(*up, (end[0], end[1] - 180), (x0 + s * 160, y0))

    p.extrude("z", 1130, 1930, "階段 下", "deck", flight(-1350, 0, 1))
    p.extrude("z", 270, 1070, "階段 上", "deck", flight(950, b / 2, -1))
    p.extrude("y", b / 2 - 90, b / 2, "踊り場", "deck", rect(950, 270, 2080, 1930))
    for i, y in enumerate((560, 1080)):
        p.extrude(
            "y",
            y,
            y + 45,
            f"手すり {i + 1}",
            "yellow",
            rect(-h - 20, -h - 20, h + 20, h + 20),
            rect(-h + 25, -h + 25, h - 25, h - 25),
        )
    return p


def tower_core(api):
    """昇降機の筒と、塔の頂部（機械室・クレーン・避雷針）。"""
    p, top = Part(api, "TowerCore", COLORS), BAY * BAYS
    p.extrude("y", 0, top + 2900, "昇降機の筒", "panel", rect(-1690, -1890, 290, -110))
    p.cut("y", 150, top + 2600, "筒の縦の線", rect(300, -1040, 262, -960), color="graphite")
    doors = [rect(BAY * k + 60, -1500, BAY * k + 2150, -500) for k in range(BAYS + 1)]
    p.cut("x", 255, 400, "昇降機の扉", *doors, color="accent")
    p.extrude("y", top, top + 120, "屋上の床", "deck", rect(-2600, -2600, 2600, 2600))
    p.extrude("y", top + 2900, top + 3050, "機械室の屋根", "graphite", rect(-1850, -2050, 450, 50))
    # クレーン: 柱と、ロケットの上まで伸びる腕
    y = top + 4300
    p.extrude("y", top + 120, y + 200, "クレーンの柱", "accent", rect(700, 500, 1500, 1300))
    p.extrude(
        "z",
        480,
        1320,
        "クレーンの腕",
        "accent",
        poly((-3600, y), (9000, y), (9000, y + 350), (1500, y + 1250), (700, y + 1250), (-3600, y + 700)),
    )
    holes = [
        poly(
            (a + 120, y + 170),
            (a + 900, y + 170),
            (a + 900, y + 1060 - (a + 900 - 1500) * 0.12),
            (a + 120, y + 1060 - (a + 120 - 1500) * 0.12),
        )
        for a in range(1700, 6900, 1050)
    ]
    p.cut("z", 400, 1400, "腕の抜き", *holes, color="accent")
    p.extrude("z", 350, 1450, "つり合いのおもり", "graphite", rect(-3900, y - 350, -2500, y + 760))
    tube(p, y - 1500, y + 60, 28, "ワイヤ", "black", center=(7900, 900))
    p.extrude("z", 780, 1020, "フック", "yellow", rect(7700, y - 1900, 8100, y - 1500, 80))
    # 避雷針
    tube(p, top + 3050, top + 7200, 170, "避雷針の台", "panel", center=(-700, -1000))
    p.revolve(
        "y",
        [(0, top + 7200), (90, top + 7200), (25, top + 13200), (0, top + 13200)],
        "避雷針",
        "panel",
        center=(-700, -1000),
    )
    p.revolve("y", None, "航空障害灯", "accent", center=(1900, -1900), ball=(top + 600, 190))
    tube(p, top + 100, top + 500, 60, "灯の柱", "steel", center=(1900, -1900))
    return p


def crew_arm(api):
    """乗り込みの通路。座標は塔の床の高さが 0、X は発射台と同じ。"""
    p, x0, x1 = Part(api, "CrewArm", COLORS), FACE, -R - 60
    w, h = 800, 2450
    p.extrude("x", x0, x1 - 1200, "通路", "white", rect(-160, -w, h, w, 120))
    p.extrude("x", x1 - 1500, x1, "乗り込みの部屋", "white", rect(-260, -1080, h + 150, 1080, 200))
    p.cut("x", x1 - 1350, x1, "部屋の口", rect(0, -900, h - 100, 900, 150), color="graphite")
    p.cut("x", x0, x1 - 1300, "通路の中", rect(0, -w + 80, h - 100, w - 80, 80), color="panel")
    p.cut(
        "z",
        -900,
        900,
        "窓",
        *[rect(x, 1050, x + 480, 1800, 60) for x in (x0 + 250, x0 + 900, x0 + 1550)],
        color="graphite",
    )
    p.extrude("z", -w - 14, w + 14, "色の線", "accent", rect(x0, 560, x1 - 1500, 720))
    p.extrude(
        "z",
        -w - 5,
        -w + 75,
        "窓ガラス 奥",
        "glass",
        *[rect(x, 1050, x + 480, 1800, 60) for x in (x0 + 250, x0 + 900, x0 + 1550)],
    )
    p.extrude(
        "z",
        w - 75,
        w + 5,
        "窓ガラス 手前",
        "glass",
        *[rect(x, 1050, x + 480, 1800, 60) for x in (x0 + 250, x0 + 900, x0 + 1550)],
    )
    for z in (1, -1):
        p.extrude(
            "z",
            *sorted((z * 560, z * 700)),
            f"下の支え {z}",
            "steel",
            poly((x0, -160), (x1 - 900, -160), (x1 - 900, -330), (x0 + 200, -1750), (x0, -1750)),
            poly((x0 + 230, -400), (x1 - 1700, -400), (x0 + 230, -1420)),
        )
    return p


def service_arms(api):
    """宇宙船用と、配管の覆いの分だけ短い 1 段目用。"""
    return [service_arm(api, "ShipServiceArm", -R - 60), service_arm(api, "BoosterServiceArm", -R - 170)]


def service_arm(api, name, x1):
    """推進剤・電気をつなぐ腕。先の板は X = x1。"""
    p, x0 = Part(api, name, COLORS), FACE
    L = x1 - x0
    p.extrude("z", -420, 420, "腕", "steel", poly((x0, 0), (x1 - 250, 0), (x1 - 250, -420), (x0, -1000)))
    holes = [
        poly(
            (x0 + a + 100, -130),
            (x0 + a + 700, -130),
            (x0 + a + 700, -(1000 - (a + 700) / L * 600) + 160),
            (x0 + a + 100, -(1000 - (a + 100) / L * 600) + 160),
        )
        for a in (0, 800, 1600, 2400)
    ]
    p.cut("z", -500, 500, "腕の抜き", *holes, color="steel")
    p.extrude("x", x1 - 260, x1, "つなぐ板", "accent", rect(-560, -480, 560, 480, 100))
    for i, (z, r, c) in enumerate(((-260, 115, "pipe"), (0, 80, "blue"), (240, 115, "pipe"))):
        a, b = (x0, 380), (x1 - 250, 200)
        p.sweep(
            ("z", z, path(a, (a[0] + 900, a[1]), (a[0] + 1500, b[1]), b)),
            ("x", x0, circle(a[1], z, r)),
            f"管 {i + 1}",
            c,
        )
    return p


def tank(api, name, r, h, band):
    """立てた推進剤のタンク。原点 = 地面の中心。"""
    p = Part(api, name, COLORS)
    a = [polar(r * 0.8, 45 + 90 * k) for k in range(4)]
    p.extrude("y", 0, 260, "基礎", "concrete", circle(0, 0, r + 350))
    p.extrude("y", 200, 1600, "脚", "steel", *[circle(x, z, 110) for x, z in a])
    d = r * 0.42
    p.revolve(
        "y",
        [
            (0, 900),
            smooth((r * 0.7, 900 + d * 0.3), (r, 900 + d)),
            (r, 900 + h),
            smooth((r * 0.7, 900 + h + d * 0.7), (0, 900 + h + d)),
        ],
        "タンク",
        "white",
    )
    tube(p, 900 + h * 0.78, 900 + h * 0.86, r + 8, "色の帯", band)
    p.extrude("y", 900 + h + d - 60, 900 + h + d + 500, "弁", "metal", circle(0, 0, 130))
    p.extrude("y", 300, 900 + h, "はしご", "steel", rect(-260, r + 90, -200, r + 150), rect(200, r + 90, 260, r + 150))
    p.linear(
        p.extrude("y", 500, 540, "はしごの段", "steel", rect(-205, r + 100, 205, r + 140)),
        "y",
        300,
        int((h + 200) // 300),
        "はしごの段の配列",
    )
    p.extrude(
        "z",
        r - 40,
        r + 100,
        "はしごの留め",
        "steel",
        *[rect(-250, y, 250, y + 60) for y in (1400 + d, 900 + h * 0.5, 900 + h - 200)],
    )
    return p


def tanks(api):
    return [tank(api, "TankOxygen", 1500, 8200, "blue"), tank(api, "TankMethane", 1300, 6800, "accent")]


def water_tower(api):
    """音と熱を抑える水のタンク（球）。"""
    p, r, y = Part(api, "WaterTower", COLORS), 1750, 9200
    for k in range(4):
        x, z = polar(1350, 45 + 90 * k)
        p.extrude("y", 0, y - 700, f"柱 {k + 1}", "steel", circle(x, z, 120))
    for i, h in enumerate((2600, 5200)):
        o = 1350 / math.sqrt(2)
        p.extrude(
            "y",
            h,
            h + 140,
            f"はり {i + 1}",
            "steel",
            rect(-o - 70, -o - 70, o + 70, o + 70),
            rect(-o + 70, -o + 70, o - 70, o - 70),
        )
    p.revolve("y", None, "水のタンク", "white", ball=(y, r))
    p.revolve("y", [(r - 60, y - 110), (r + 45, y - 110), (r + 45, y + 110), (r - 60, y + 110)], "色の帯", "blue")
    p.extrude("y", 0, y - r + 60, "縦の管", "blue", circle(0, 0, 230))
    return p


# タンクなどの置き場所 (X, Z)
OXYGEN, METHANE, WATER = (6800.0, -8700.0), (10800.0, -8700.0), (10400.0, -3600.0)


def pipes(api):
    """タンクから架台・塔への管。"""
    p, y = Part(api, "Pipes", COLORS), SLAB + 420
    p.extrude("x", 4330, WATER[0] - 200, "水の管", "blue", circle(y + 100, WATER[1], 200))
    for i, (z, r, c) in enumerate(((-7050, 130, "pipe"), (-6650, 110, "pipe"))):
        p.extrude("x", FACE + 200, METHANE[0] if i else OXYGEN[0], f"推進剤の管 {i + 1}", c, circle(SLAB + 420, z, r))
    for i, (t, z, r) in enumerate(((OXYGEN, -7050, 130), (METHANE, -6650, 110))):
        p.extrude("z", t[1] + 600, z + r, f"タンクからの管 {i + 1}", "pipe", circle(t[0], SLAB + 420, r))
    p.extrude(
        "y",
        SLAB,
        SLAB + 330,
        "管の台",
        "steel",
        *[rect(a, -7300, a + 160, -6400) for a in (-5400, -3600, 3500, 5200, 9000)],
    )
    return p


def flood_light(api):
    """照明の柱。+Z へ照らす。"""
    p = Part(api, "FloodLight", COLORS)
    p.extrude("y", 0, 9500, "柱", "steel", circle(0, 0, 110))
    p.extrude("y", 0, 400, "基礎", "concrete", rect(-400, -400, 400, 400, 60))
    p.extrude("z", 60, 260, "灯の枠", "graphite", rect(-1100, 9000, 1100, 10300, 80))
    p.extrude(
        "z",
        240,
        275,
        "灯",
        "lamp",
        *[rect(x, y, x + 580, y + 500, 40) for x in (-1000, -290, 420) for y in (9100, 9700)],
    )
    return p


def landing_pad(api):
    """着陸場。"""
    p = Part(api, "LandingPad", COLORS)
    r = 13000
    ring = lambda a, b: (circle(0, 0, a), circle(0, 0, b))
    p.extrude("y", 0, SLAB, "床", "scorch", circle(0, 0, r))
    p.extrude("y", SLAB - 5, SLAB + 6, "外の輪", "paint", *ring(r - 500, r - 1000))
    p.extrude("y", SLAB - 5, SLAB + 6, "中の輪", "accent", *ring(6200, 5700))
    p.extrude(
        "y",
        SLAB - 5,
        SLAB + 6,
        "目印",
        "paint",
        *[
            rect(a, b, c, d)
            for a, b, c, d in (
                (-11500, -200, -6800, 200),
                (6800, -200, 11500, 200),
                (-200, -11500, 200, -6800),
                (-200, 6800, 200, 11500),
            )
        ],
    )
    p.extrude("y", SLAB - 40, SLAB + 130, "灯", "lamp", *[circle(*polar(r - 250, 15 * k), 110) for k in range(24)])
    return p


BUILDERS = [
    booster, engine, ship_engine, leg, ship_leg, foot, struts, grid_fin, ship, heat_shield, windows, name_text, emblem, plume,
    slab, table, bay, tower_core, crew_arm, service_arms, tanks, water_tower, pipes, flood_light, landing_pad,
]  # fmt: skip


# ------------------------------------------------------------ 組み立て
def around(r, y, az):
    """方位 az（0 = +Z、90 = +X）の、半径 r・高さ y の点。"""
    a = math.radians(az)
    return (r * math.sin(a), y, r * math.cos(a))


def put_legs(a, P, g, names, strut_part, opened):
    for az, n in zip(LEG_AZ, names):
        face = turn("y", az)
        a.place(P[n], around(R, g["y"], az), quat_mul(face, rot_x(g["open"])) if opened else face)
        if opened:
            tip, low, top = leg_points(g)
            lean = math.degrees(math.atan2(low[0] - top[0], top[1] - low[1]))
            a.place(P[strut_part], around(*top, az), quat_mul(face, rot_x(-lean)))
            a.place(P["Foot"], around(*tip, az), face)


def put_booster(a, P, landed):
    a.place(P["Booster"])
    a.place(P["Engine"])
    for k in range(8):
        a.place(P["Engine"], around(1480, 0, 45 * k + 22.5), turn("y", 45 * k + 22.5))
    put_legs(a, P, BOOSTER_LEG, ["Leg"] * 4, "Strut", landed)
    for az in LEG_AZ:
        face = turn("y", az)
        a.place(
            P["GridFin"],
            around(R + 72 if landed else R + 175, 28700, az),
            face if landed else quat_mul(face, rot_x(90)),
        )
    for az in (90, 270):
        a.place(P["Name"], (0, 0, 0), turn("y", az))
    a.place(P["Emblem"], (0, 8000, 0))


def put_ship(a, P, landed):
    for n in ("Ship", "HeatShield", "Tiles", "Windows"):
        a.place(P[n])
    a.place(P["Emblem"], (0, 35000, 0), turn("y", 180))
    for k in range(3):
        a.place(P["ShipEngine"], around(960, STAGE - 2200, 120 * k), turn("y", 120 * k))
    put_legs(a, P, SHIP_LEG, ["ShipLegTile", "ShipLeg", "ShipLeg", "ShipLegTile"], "ShipStrut", landed)


def ground_of(g):
    """着陸した機体の座標での、地面の高さ。"""
    return leg_points(g)[0][1] - 260


def assemble(api, P):
    def made(name, build):
        a = Asm(api, name)
        build(a)
        a.report()
        save(api, HERE, {name: a})
        return a

    def rocket(a):
        put_booster(a, P, False)
        put_ship(a, P, False)

    def landing(a):
        put_booster(a, P, True)
        for az in (None, 67.5, 247.5):
            a.place(P["Plume"], around(0 if az is None else 1480, 0, az or 0))

    def pad(a):
        a.place(P["Slab"])
        a.place(P["LaunchTable"])
        for k in range(BAYS):
            a.place(P["TowerBay"], (TOWER_X, SLAB + BAY * k, 0))
        a.place(P["TowerCore"], (TOWER_X, SLAB, 0))
        a.place(P["CrewArm"], (0, LIFT + HATCH, 0))
        a.place(P["ShipServiceArm"], (0, SLAB + 9 * BAY, 0))
        a.place(P["BoosterServiceArm"], (0, SLAB + 6 * BAY, 0))
        for n, (x, z) in (("TankOxygen", OXYGEN), ("TankMethane", METHANE), ("WaterTower", WATER)):
            a.place(P[n], (x, SLAB, z))
        a.place(P["Pipes"])
        for x, z in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
            a.place(P["FloodLight"], (x * 12300, SLAB, z * 12300), turn("y", math.degrees(math.atan2(-x, -z))))

    full = made("Rocket_asm", rocket)
    stage1 = made("Booster_asm", lambda a: put_booster(a, P, True))
    stage2 = made("Ship_asm", lambda a: put_ship(a, P, True))
    made("Booster_landing", landing)
    made("Ship_flight", lambda a: put_ship(a, P, False))
    launch = made("Pad_asm", pad)

    def site(a):
        a.place(launch)
        a.place(full, (0, LIFT, 0), turn("y", 90))  # 宇宙船の背中（乗り込み口）を塔へ向ける

    def returned(a):
        a.place(P["LandingPad"])
        a.place(P["LandingPad"], (30000, 0, -14000))
        a.place(stage1, (0, SLAB - ground_of(BOOSTER_LEG), 0), turn("y", -30))
        a.place(stage2, (30000, SLAB - ground_of(SHIP_LEG), -14000), turn("y", 150))

    made("LaunchSite_asm", site)
    made("Landing_asm", returned)


if __name__ == "__main__":
    api = new_api()
    P = make_parts(api, HERE, BUILDERS)
    assemble(api, P)
