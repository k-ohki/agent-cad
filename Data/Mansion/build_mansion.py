"""マンション（5 階建て・1 フロア 4 戸・全 20 戸）と敷地を作る。住戸は Data/Unit の部品をそのまま 20 戸分積む。

    python Data/Unit/build_unit.py && python Data/Mansion/build_mansion.py

X = 間口（東が +）、Y = 高さ（各階のスラブの上が 3000 の倍数）、Z = 奥行き（+Z が南）。単位 mm。平面の座標は住戸と同じ (x, p)、Z = -p。
南から順に、バルコニー（p < 0）・住戸（0〜12000）・外廊下（12000〜13600）・前庭と駐車場・道路。
各階の外廊下の東の端に玄関ホールとつながるエレベーターと階段、西の端に 2 つ目の避難階段。どちらの階段も外廊下に直接出る。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UNIT = os.path.join(HERE, "..", "Unit")
sys.path[:0] = [os.path.join(HERE, ".."), UNIT]
from sample_kit import *

import build_unit as U
from build_unit import BAL, STORY, C, L, R, Room, W

UNITS, FLOORS = 4, 5
LEN, TOP = W * UNITS, STORY * FLOORS
P0, P1 = U.D, U.D + 1600  # 外廊下（柱・手すりの内側で 1480）
# 階段（1 層分）: 蹴上 3000 / 18 = 166.7、踏面 270、幅 1200、踊り場 1300。原点 = 外廊下の縁の西の角、+Z が南
RISERS, TREAD, WIDE, GAP, REST = 9, 270, 1200, 100, 1300
RUN = TREAD * (RISERS - 1)
STAIR_W, STAIR_D = 2 * WIDE + GAP, RUN + REST
EAST, WEST = LEN + 50, -2800  # 階段の原点の x
EV0, EV1 = 31500, 33600  # エレベーターの昇降路の内側
CORE = 33800  # 東の端
WEND = WEST - 100  # 外廊下の西の端
GROUND = -150  # 地面

COLORS = {
    **U.COLORS,
    "facade": "#f0eee9", "brick": "#8a5f4b", "soffit": "#b98a5e", "concrete": "#bdbab4", "panel": "#e9e7e2", "roof": "#8d9094",
    "solar": "#16233f", "lawn": "#6f8f4a", "paving": "#c2b8a8", "asphalt": "#4a4d52", "line": "#f2f2ee", "hedge": "#3f6b34",
    "foliage": "#4f7f38", "foliage2": "#6d9440", "bark": "#5b4636", "tire": "#1b1d20", "headlight": "#eef4f8", "sign": "#30343a",
}  # fmt: skip


def part(api, name):
    U.FLIP = False
    return Room(api, name, COLORS)


# ------------------------------------------------------------ 階段・外廊下・昇降路
def stair(api):
    """階段の 1 層分: 下の外廊下 → 南へ上る → 踊り場 → 北へ上る → 上の外廊下。"""
    p = part(api, "Stair")
    h = STORY / 2 / RISERS
    mid = STORY / 2
    up = [q for k in range(1, RISERS) for q in ((k * h, (k - 1) * TREAD), (k * h, k * TREAD))]
    p.slab_x("上り 1 本目", "concrete", 0, WIDE,
             poly((0, 0), *up, (mid, RUN), (mid, STAIR_D), (mid - 180, STAIR_D), (mid - 180, RUN + 90), (-200, 61), (-200, 0)))  # fmt: skip
    down = [q for k in range(1, RISERS) for q in ((mid + k * h, RUN - (k - 1) * TREAD), (mid + k * h, RUN - k * TREAD))]
    p.slab_x("上り 2 本目", "concrete", WIDE + GAP, STAIR_W,
             poly((mid, STAIR_D), (mid, RUN), *down, (STORY, 0), (STORY - 200, 0), (STORY - 200, 61), (mid - 180, RUN + 90), (mid - 180, STAIR_D)))  # fmt: skip
    p.slab_x("踊り場のつなぎ", "concrete", WIDE - 60, WIDE + GAP + 60, rect(mid - 180, RUN + 95, mid, STAIR_D))
    # 段鼻のすべり止め
    z1 = [(k * h, (k - 1) * TREAD) for k in range(1, RISERS + 1)]
    p.slab_x("すべり止め 1", "sign", 80, WIDE - 80, *[rect(y - 3, z + 15, y + 3, z + 55) for y, z in z1])
    p.slab_x(
        "すべり止め 2",
        "sign",
        WIDE + GAP + 80,
        STAIR_W - 80,
        *[rect(mid + y - 3, RUN - z - 55, mid + y + 3, RUN - z - 15) for y, z in z1],
    )
    # 手すり: 中央（縦の格子つき）と壁側
    slope = mid / RUN
    band = lambda y0, z0, z1, s, t: poly((y0, z0), (y0 + s * (z1 - z0), z1), (y0 + s * (z1 - z0) + t, z1), (y0 + t, z0))
    for name, x0, x1 in (("中央の手すり 1", WIDE + 5, WIDE + 40), ("壁の手すり 1", 40, 75)):
        p.slab_x(name, "frame", x0, x1, band(900, 0, RUN, slope, 45))
    for name, x0, x1 in (("中央の手すり 2", WIDE + 60, WIDE + 95), ("壁の手すり 2", STAIR_W - 75, STAIR_W - 40)):
        p.slab_x(name, "frame", x0, x1, band(mid + 900 + mid, 0, RUN, -slope, 45))
    p.slab_x("手すりの折り返し", "frame", WIDE + 5, WIDE + 95, rect(mid + 900, RUN - 5, mid + 945, RUN + 40))
    p.slab_x(
        "手すり子 1",
        "frame",
        WIDE + 15,
        WIDE + 30,
        *[
            rect(
                (k + 0.5) * slope * TREAD - 40,
                (k + 0.5) * TREAD - 7,
                (k + 0.5) * slope * TREAD + 910,
                (k + 0.5) * TREAD + 7,
            )
            for k in range(RISERS - 1)
        ],
    )
    p.slab_x(
        "手すり子 2",
        "frame",
        WIDE + 70,
        WIDE + 85,
        *[
            rect(
                mid + (k + 0.5) * slope * TREAD - 40,
                RUN - (k + 0.5) * TREAD - 7,
                mid + (k + 0.5) * slope * TREAD + 910,
                RUN - (k + 0.5) * TREAD + 7,
            )
            for k in range(RISERS - 1)
        ],
    )
    return p


def top_guard(api):
    """最上階で、上りの無い側（階段の西半分）をふさぐ手すり。"""
    p = part(api, "TopGuard")
    p.box("支柱", "frame", 0, 1150, *[rect(x - 15, 20, x + 15, 50) for x in (20, 400, 790, 1185)])
    p.slab_x("笠木", "frame", 0, WIDE + 60, rect(1140, 10, 1180, 60))
    p.slab_x("格子", "frame", 0, WIDE + 60, *[rect(y, 28, y + 12, 42) for y in range(120, 1130, 110)])
    return p


def corridor(api, ground):
    """外廊下の 1 層分。1 階は手すりの西の端を開けて、避難階段から外へ出られるようにする。"""
    p = part(api, "Corridor1F" if ground else "Corridor")
    p.box("外廊下の床", "concrete", -200, 0, R(WEND, P0, CORE, P1))
    p.box("防滑のシート", "deck", -5, 4, R(WEND + 60, P0 + 60, CORE - 60, P1 - 260))
    # 手すり: 腰壁のパネルと笠木。東の端は玄関ホール（1 階は出入口）
    n = 9
    pitch = (LEN - WEND) / n
    p.box(
        "手すりのパネル",
        "panel",
        60,
        1050,
        *[R(WEND + pitch * i + 20, P1 - 90, WEND + pitch * (i + 1) - 20, P1 - 20) for i in range(n)],
    )
    p.box(
        "手すりの支柱",
        "frame",
        0,
        1130,
        *[R(WEND + pitch * i - 20, P1 - 130, WEND + pitch * i + 20, P1 - 80) for i in range(1, n + 1)],
    )
    p.slab_x("手すりの笠木", "frame", WEND, LEN + 20, rect(1120, -P1 + 30, 1165, -P1 + 130))
    if not ground:
        p.box("ホールのガラスの手すり", "glass", 60, 1125, R(LEN + 40, P1 - 65, CORE - 210, P1 - 53))
        p.slab_x("ホールの笠木", "frame", LEN + 20, CORE - 200, rect(1120, -P1 + 30, 1165, -P1 + 130))
        p.box("西の端のパネル", "panel", 60, 1050, R(WEND + 20, P0 + 20, WEND + 90, P1 - 110))
        p.box("西の端の笠木", "frame", 1120, 1165, R(WEND, P0, WEND + 100, P1 - 20))
    # 天井灯（上の階のスラブの下）と住戸番号の板
    xs = [W * k + (W - 3550 if k % 2 else 3550) for k in range(UNITS)]
    p.box("天井灯", "lamp", STORY - 235, STORY - 200, *[C(x, P0 + 800, 110) for x in (*xs, WEST + 1250, 30100, 32500)])
    p.box(
        "住戸番号",
        "sign",
        1450,
        1570,
        *[
            R(W * k + (W - 2960 if k % 2 else 2840), P0 - 5, W * k + (W - 2840 if k % 2 else 2960), P0 + 14)
            for k in range(UNITS)
        ],
    )
    return p


def core(api):
    """東の端の 1 層分: 階段室とエレベーターの昇降路の壁。北（外廊下）側が開いている。"""
    p = part(api, "Core")
    south = P0 - STAIR_D
    walls = [(LEN, south - 200, CORE, south), (EAST + STAIR_W, south - 200, EV0, P0), (EV1, south - 200, CORE, P1),
             (EV0, 9600, EV1, 9750), (EAST + STAIR_W, P0 - 150, CORE, P0)]  # fmt: skip
    p.box("壁", "facade", -200, STORY - 200, *[L(*q) for q in U.outline(walls)])
    p.cut("z", -P0 - 5, -P0 + 155, "エレベーターの出入口", rect(EV0 + 600, 0, EV0 + 1500, 2100))
    p.cut("z", -south - 5, -south + 205, "階段室の窓", rect(EAST + 400, 1700, EAST + STAIR_W - 400, 2700))
    p.extrude(
        "z", -south + 80, -south + 95, "階段室の窓のガラス", "glass", rect(EAST + 395, 1695, EAST + STAIR_W - 395, 2705)
    )
    p.extrude("z", -P0 - 30, -P0 + 140, "エレベーターの枠", "steel",
              poly((EV0 + 560, 0), (EV0 + 560, 2140), (EV0 + 1540, 2140), (EV0 + 1540, 0), (EV0 + 1490, 0), (EV0 + 1490, 2090), (EV0 + 610, 2090), (EV0 + 610, 0)))  # fmt: skip
    p.extrude(
        "z",
        -P0 + 60,
        -P0 + 80,
        "エレベーターの扉",
        "steel",
        rect(EV0 + 600, 5, EV0 + 1047, 2095),
        rect(EV0 + 1053, 5, EV0 + 1500, 2095),
    )
    p.extrude("z", -P0 - 12, -P0 + 5, "呼びボタン", "sign", rect(EV0 + 1650, 950, EV0 + 1740, 1200))
    p.extrude("z", -P0 - 16, -P0 - 8, "ボタンの灯", "lamp", circle(EV0 + 1695, 1110, 16), circle(EV0 + 1695, 1040, 16))
    return p


def west_tower(api):
    """西の避難階段を囲む縦のルーバーと柱。南と西を囲い、北（外廊下）へ開く。"""
    p = part(api, "WestTower")
    x0, south = WEST - 100, P0 - STAIR_D
    top = TOP - STORY + 2600
    p.box(
        "柱",
        "frame",
        GROUND - 100,
        top + 300,
        *[R(x, q, x + 150, q + 150) for x in (x0 - 60, -350) for q in (south - 200, P0 - 250)],
    )
    p.box("梁", "frame", top + 100, top + 300, R(x0 - 60, south - 200, -200, P0 + 100))
    for f in range(FLOORS - 1):
        y = STORY * f + STORY / 2
        p.box(f"踊り場の受け {f + 1}", "frame", y - 330, y - 185, R(x0 - 40, south - 120, -210, south - 30))
    p.box(
        "ルーバー（西）",
        "soffit",
        200,
        top + 110,
        *[R(x0 - 40, south + 60 + 150 * k, x0 + 10, south + 105 + 150 * k) for k in range(1, 21)],
    )
    p.box(
        "ルーバー（南）",
        "soffit",
        200,
        top + 110,
        *[R(x0 + 170 + 150 * k, south - 190, x0 + 215 + 150 * k, south - 140) for k in range(16)],
    )
    return p


# ------------------------------------------------------------ 外観
def facade(api):
    """外壁の仕上げ: 妻壁のタイル、南面を囲む白い枠、バルコニーの鼻先・軒裏・隔て板。"""
    p = part(api, "Facade")
    p.box("西の妻壁", "brick", GROUND - 100, TOP, R(-200, -BAL - 100, 0, P0 - 5))
    p.box("東の妻壁", "brick", GROUND - 100, TOP, R(LEN, -BAL - 100, LEN + 200, P0 - STAIR_D - 200))
    e = p.box("バルコニーの鼻先", "facade", -230, 45, R(0, -BAL - 60, LEN, -BAL))
    p.linear(e, "y", STORY, FLOORS, "鼻先の配列")
    s = p.box("バルコニーの軒裏", "soffit", STORY - 215, STORY - 200, R(0, -BAL, LEN, -10))
    p.linear(s, "y", STORY, FLOORS, "軒裏の配列")
    d = p.box("隔て板", "panel", 60, 1950, *[R(W * k - 15, -BAL + 100, W * k + 15, -10) for k in range(1, UNITS)])
    p.linear(d, "y", STORY, FLOORS, "隔て板の配列")
    p.box("基礎の立ち上がり", "concrete", GROUND - 100, -200, R(0, -BAL, LEN, -BAL + 200), R(0, P1 - 200, LEN, P1 - 5))
    return p


def roof(api):
    p = part(api, "Roof")
    p.box(
        "屋根のスラブ",
        "facade",
        TOP,
        TOP + 220,
        L(
            (-200, -BAL - 100),
            (LEN + 200, -BAL - 100),
            (LEN + 200, 5000),
            (CORE, 5000),
            (CORE, P1),
            (WEND, P1),
            (WEND, P0 - 5),
            (-200, P0 - 5),
        ),
    )
    p.box(
        "パラペット",
        "facade",
        TOP + 210,
        TOP + 750,
        R(-200, -BAL - 100, LEN + 200, P0),
        R(0, -BAL + 100, LEN, P0 - 200),
    )
    p.box(
        "笠木",
        "frame",
        TOP + 740,
        TOP + 780,
        R(-230, -BAL - 130, LEN + 230, P0 + 30),
        R(20, -BAL + 120, LEN - 20, P0 - 220),
    )
    p.box("屋上の防水", "roof", TOP + 200, TOP + 240, R(0, -BAL + 100, LEN, P0 - 200))
    p.box("塔屋", "facade", TOP + 210, TOP + 3000, R(EAST + STAIR_W, 8340, CORE, P0))
    p.box("塔屋の笠木", "frame", TOP + 2990, TOP + 3070, R(EAST + STAIR_W - 60, 8280, CORE + 60, P0 + 60))
    rows = [(2000, 1700), (2000, 4100), (2000, 6500)]
    for i, (x, q) in enumerate(rows):
        s = p.slab_x(
            f"太陽光パネル {i + 1}",
            "solar",
            x,
            x + 1640,
            poly((TOP + 420, -q), (TOP + 460, -q), (TOP + 900, -q - 950), (TOP + 860, -q - 950)),
        )
        f = p.slab_x(
            f"架台 {i + 1}",
            "steel",
            x + 300,
            x + 340,
            poly((TOP + 230, -q - 60), (TOP + 440, -q - 60), (TOP + 850, -q - 900), (TOP + 230, -q - 900)),
        )
        p.linear([s, f], "x", 1720, 14, f"太陽光パネルの列 {i + 1}")
    p.box("換気の筒", "steel", TOP + 230, TOP + 700, *[C(W * k + 3550, 9600, 110) for k in range(UNITS)])
    return p


def entrance(api):
    """1 階の玄関まわり: 風除室・庇・郵便受け・スロープ。"""
    p = part(api, "Entrance")
    x0, x1, q0, q1 = LEN + 150, CORE - 150, P1, P1 + 2300
    p.box("風除室の床", "stone", -200, 2, R(x0 - 250, q0, x1 + 250, q1 + 900))
    p.box("庇", "facade", 2720, 2990, R(x0 - 500, q0, x1 + 500, q1 + 1300))
    p.box("庇の軒裏", "soffit", 2700, 2725, R(x0 - 460, q0 + 20, x1 + 460, q1 + 1260))
    p.box("庇の柱", "frame", 0, 2705, C(x0 - 200, q1 + 1000, 60), C(x1 + 200, q1 + 1000, 60))
    # ガラスの壁: 正面は中央 1800 が自動ドア（片側を開けた状態）
    door0, door1 = (x0 + x1) / 2 - 900, (x0 + x1) / 2 + 900
    post = lambda x, q: R(x - 25, q - 25, x + 25, q + 25)
    p.box(
        "サッシの柱",
        "frame",
        0,
        2710,
        *[post(x, q1) for x in (x0, door0, door1, x1)],
        *[post(x, q) for x in (x0, x1) for q in (q0 + 40, (q0 + q1) / 2)],
    )
    p.box("サッシの横枠", "frame", 2250, 2310, R(x0, q1 - 22, x1, q1 + 22))
    p.box("ガラスの壁", "glass", 20, 2700, R(x0 + 30, q1 - 6, door0 - 30, q1 + 6), R(door1 + 30, q1 - 6, x1 - 30, q1 + 6),
          R(x0 - 6, q0 + 70, x0 + 6, q1 - 30), R(x1 - 6, q0 + 70, x1 + 6, q1 - 30))  # fmt: skip
    p.box(
        "自動ドア",
        "glass",
        10,
        2245,
        R(door0 - 800, q1 - 50, door0 + 60, q1 - 38),
        R(door1 - 60, q1 - 50, door1 + 800, q1 - 38),
    )
    p.box(
        "天井灯",
        "lamp",
        2690,
        2703,
        *[C(x, q, 70) for x in (x0 + 900, x1 - 900) for q in (q0 + 700, q0 + 1700, q1 + 800)],
    )
    # 郵便受け（住戸 20 戸分）とオートロックの盤
    p.box("郵便受けの箱", "sign", 650, 1980, R(x1 - 370, q0 + 250, x1 - 40, q0 + 1700))
    p.slab_x(
        "郵便受けの扉",
        "steel",
        x1 - 382,
        x1 - 365,
        *[
            rect(690 + 250 * j, -(q0 + 270 + 353 * i + 340), 925 + 250 * j, -(q0 + 270 + 353 * i))
            for i in range(4)
            for j in range(5)
        ],
    )
    p.box("操作盤の台", "steel", 0, 1200, R(x0 + 350, q1 - 420, x0 + 600, q1 - 250))
    p.box("操作盤", "sign", 1190, 1230, R(x0 + 340, q1 - 430, x0 + 610, q1 - 240))
    # スロープ（1/12）と植え込み
    p.slab_x(
        "スロープ",
        "paving",
        x0 + 700,
        x1 - 700,
        poly(
            (-200, -(q1 + 890)),
            (0, -(q1 + 890)),
            (GROUND, -(q1 + 890 + 1800)),
            (GROUND - 100, -(q1 + 890 + 1800)),
            (GROUND - 100, -(q1 + 890)),
        ),
    )
    p.box(
        "植え込みの縁",
        "concrete",
        GROUND - 100,
        250,
        R(x0 - 250, q1 + 1300, x0 + 500, q1 + 2700),
        R(x1 - 500, q1 + 1300, x1 + 250, q1 + 2700),
    )
    p.box(
        "植え込み",
        "hedge",
        200,
        700,
        R(x0 - 170, q1 + 1380, x0 + 420, q1 + 2620, 80),
        R(x1 - 420, q1 + 1380, x1 + 170, q1 + 2620, 80),
    )
    return p


# ------------------------------------------------------------ 敷地・木・車
ROAD = (26000, 32000)  # 前面道路の p
LAUNCH = (59500, 5000)  # 東隣の発射台の中心の x, p（27 m 角）


def site(api):
    p = part(api, "Site")
    x0, x1 = -12000, LAUNCH[0] + 15500  # 東の端は発射台の先まで
    g = GROUND
    p.box("地面", "lawn", g - 400, g, R(x0, -16000, x1, ROAD[1] + 3000))
    p.box("前面道路", "asphalt", g - 50, g + 6, R(x0, ROAD[0], x1, ROAD[1]))
    p.box("歩道", "paving", g - 50, g + 20, R(x0, ROAD[0] - 2200, x1, ROAD[0]), R(x0, ROAD[1], x1, ROAD[1] + 2000))
    p.box("アプローチ", "paving", g - 50, g + 20, R(LEN + 100, P1 + 5000 - 20, CORE - 100, ROAD[0] - 2190))
    p.box("避難路", "paving", g - 50, g + 20, R(WEND - 1700, 8000, WEND - 100, ROAD[0] - 2190))
    p.box("避難階段の床", "paving", g - 50, -5, R(WEND - 110, 8300, -210, P0 - 5))
    p.box(
        "発射台への通路",
        "asphalt",
        g - 50,
        g + 14,
        R(LAUNCH[0] - 3000, LAUNCH[1] + 13400, LAUNCH[0] + 3000, ROAD[0] - 2190),
    )
    px, n = 400, 10  # 駐車場: 2600 × 5000 が 10 台。前の 1 列は道路から直接入る
    p.box("駐車場", "asphalt", g - 50, g + 14, R(px - 200, 18000, px + 2600 * n + 200, ROAD[0] - 2190))
    p.box(
        "区画の線",
        "line",
        g + 5,
        g + 18,
        *[R(px + 2600 * k - 50, 18300, px + 2600 * k + 50, 23300) for k in range(n + 1)],
    )
    p.box(
        "車止め",
        "concrete",
        g + 5,
        g + 130,
        *[R(px + 2600 * k + a, 18750, px + 2600 * k + a + 550, 18900, 20) for k in range(n) for a in (500, 1550)],
    )
    p.box("中央線", "line", g, g + 11, *[R(x, 28930, x + 3000, 29070) for x in range(x0 + 1000, x1 - 3000, 6000)])
    p.box(
        "横断歩道",
        "line",
        g,
        g + 12,
        *[R(LEN + 400 + 900 * k, ROAD[0] + 300, LEN + 850 + 900 * k, ROAD[1] - 300) for k in range(5)],
    )
    # 生け垣: 専用庭の境と、駐車場と住棟の間
    p.box(
        "専用庭の生け垣",
        "hedge",
        g - 20,
        g + 1300,
        R(-600, -7600, LEN + 600, -6900, 100),
        *[R(W * k - 250, -6950, W * k + 250, -BAL - 500, 60) for k in range(UNITS + 1)],
    )
    p.box("前庭の生け垣", "hedge", g - 20, g + 900, R(200, 16800, 26600, 17600, 100))
    p.box(
        "庭の敷石",
        "paving",
        g - 20,
        g + 25,
        *[
            R(W * k + a, -BAL - 900 - 750 * j, W * k + a + 900, -BAL - 300 - 750 * j, 60)
            for k in range(UNITS)
            for a in (3200,)
            for j in range(4)
        ],
    )
    # 自転車置き場（外廊下の前）と、ごみ置き場
    p.box("自転車置き場の床", "paving", g - 20, g + 20, R(1000, 14300, 9000, 16300))
    p.box("自転車置き場の柱", "frame", g, 2000, *[R(x, 14500, x + 80, 14580) for x in (1200, 4960, 8720)])
    p.slab_x(
        "自転車置き場の屋根", "frame", 900, 9100, poly((1980, -14350), (2040, -14350), (2240, -16250), (2180, -16250))
    )
    p.box("ラック", "steel", g, g + 420, *[R(1500 + 450 * k, 15000, 1530 + 450 * k, 15900) for k in range(16)])
    p.box("ごみ置き場", "brick", g - 20, 1300, R(23600, 14300, 26600, 16000), R(23750, 14450, 26450, 15850))
    p.box("ごみ置き場の扉", "frame", g + 60, 1200, R(24400, 15980, 25800, 16030))
    return p


def tree(api, name, scale, blobs, color):
    """木。葉の球は、描画のときに葉の茂みに置き換わる。"""
    p = part(api, name)
    s = lambda v: v * scale
    p.lathe("幹", "bark", 0, 0, [(0, -100), (s(170), -100), (s(120), s(1500)), (s(85), s(3600)), (0, s(3600))])
    for i, (x, y, q, _r) in enumerate(blobs):
        a = (0.0, s(1900 + 250 * (i % 3)), 0.0)
        if math.hypot(x, q) > 1:
            plane = "x" if abs(x) < 1e-6 else "z"
            if plane == "z" and abs(q) < 1e-6:
                p.extrude(
                    "z",
                    -s(35),
                    s(35),
                    f"枝 {i + 1}",
                    "bark",
                    poly((0, a[1]), (s(x), s(y) - s(100)), (s(x), s(y) + s(60)), (0, a[1] + s(220))),
                )
            elif plane == "x":
                p.slab_x(
                    f"枝 {i + 1}",
                    "bark",
                    -s(35),
                    s(35),
                    poly((a[1], 0), (s(y) - s(100), -s(q)), (s(y) + s(60), -s(q)), (a[1] + s(220), 0)),
                )
    for i, (x, y, q, r) in enumerate(blobs):
        p.revolve("y", None, f"葉 {i + 1}", color, center=(s(x), -s(q)), ball=(s(y), s(r)))
    return p


def car(api, name, color):
    """車。原点 = 地面の中央、前が +Z（南 = 住棟の側に頭を入れる）。"""
    p = part(api, name)
    p.colors = {**COLORS, "paint": color}
    body = poly(
        (280, 2060),
        (560, 2150),
        (700, 2080),
        (860, 1350),
        (930, 850),
        (965, -1700),
        (900, -2060),
        (740, -2130),
        (300, -2110),
    )
    p.slab_x("屋根", "paint", -690, 690, poly((900, 950), (1390, 180), (1455, -450), (1400, -1250), (900, -1950)))
    p.fillet(
        70,
        lambda P: bool(np.allclose(np.abs(P[:, 0]), 690) and P[:, 1].min() > 880 and P[:, 1].max() > 960),
        "屋根の丸み",
        "paint",
    )
    p.slab_x("車体", "paint", -860, 860, body)
    p.fillet(110, lambda P: bool(np.allclose(np.abs(P[:, 0]), 860) and P[:, 1].min() > 260), "車体の丸み", "paint")
    side = chain((965, 700), (1330, 150), via((1375, -500), (1330, -1150)), (965, -1560))
    p.slab_x("横の窓", "black", -697, 697, side)
    for s, n in ((1, "左"), (-1, "右")):
        for z, m in ((1330, "前"), (-1330, "後")):
            x0, x1 = sorted((s * 640, s * 872))
            p.slab_x(f"車輪 {m}{n}", "tire", x0, x1, circle(330, z, 330))
            x0, x1 = sorted((s * 860, s * 884))
            p.slab_x(f"ホイール {m}{n}", "steel", x0, x1, circle(330, z, 215))
            a0, a1 = sorted((s * 870, s * 890))
            p.cut(
                "x",
                a0,
                a1,
                f"ホイールの抜き {m}{n}",
                *[sector_yz(330, z, 70, 190, 72 * k + 12, 72 * k + 60) for k in range(5)],
                color="black",
            )
    p.extrude("z", 1950, 2150, "前の灯", "headlight", rect(-790, 640, -470, 740, 30), rect(470, 640, 790, 740, 30))
    p.extrude("z", 2050, 2200, "前の口", "black", rect(-420, 380, 420, 560, 30))
    p.extrude("z", -2150, -1990, "後ろの灯", "blanket2", rect(-800, 720, -520, 820, 25), rect(520, 720, 800, 820, 25))
    return p


def sector_yz(cy, cz, r0, r1, a0, a1):
    """(y, z) の面の扇形の窓。"""
    at = lambda r, a: polar(r, a, (cy, cz))
    return chain(
        at(r0, a0),
        at(r1, a0),
        via(at(r1, (a0 + a1) / 2), at(r1, a1)),
        at(r0, a1),
        via(at(r0, (a0 + a1) / 2), at(r0, a0)),
    )


OAK = [
    (0, 4300, 0, 1300),
    (1150, 3600, 0, 950),
    (-1100, 3700, 0, 1000),
    (0, 3500, 1100, 950),
    (0, 3650, -1150, 900),
    (250, 5250, 150, 950),
]
SLIM = [
    (0, 3000, 0, 850),
    (0, 4000, 0, 950),
    (0, 5000, 0, 800),
    (0, 5850, 0, 520),
    (420, 3500, 0, 620),
    (-420, 4500, 0, 620),
]
CARS = {"CarBlue": "#27476e", "CarSilver": "#b9bec4", "CarRed": "#9c2f2a", "CarWhite": "#eceef0"}


# ------------------------------------------------------------ 組み立て
def stack(a, P, floors):
    """住戸・外廊下・階段・昇降路を積む。floors = 階の番号（0 から）の並び。"""
    for f in floors:
        y = STORY * f
        for k in range(UNITS):
            for n in U.NAMES:
                a.place(P[n + ("R" if k % 2 else "")], (W * k, y, 0))
        a.place(P["Corridor" if f else "Corridor1F"], (0, y, 0))
        a.place(P["Core"], (0, y, 0))
        for x in (EAST, WEST):
            a.place(P["Stair" if f < FLOORS - 1 else "TopGuard"], (x, y, -P0))


def main():
    api = new_api()
    P = make_parts(api, HERE, [
        stair, top_guard, (corridor, False), (corridor, True), core, west_tower, facade, roof, entrance, site,
        (tree, "Oak", 1.25, OAK, "foliage"), (tree, "Slim", 1.0, SLIM, "foliage2"), *[(car, n, c) for n, c in CARS.items()],
    ])  # fmt: skip
    units, sport, jet, rocket = (
        Parts(api, UNIT),
        Parts(api, os.path.join(HERE, "..", "SportsCar")),
        Parts(api, os.path.join(HERE, "..", "FighterJet")),
        Parts(api, os.path.join(HERE, "..", "Rocket")),
    )
    P.update({n + s: units[n + s] for n in U.NAMES for s in ("", "R")})
    # 基準階（平面図と、間取りを見せる絵のため）・建物だけ・敷地を含む全体
    plan = Asm(api, "Floor_asm")
    stack(plan, P, [1])
    out = {"Floor_asm": plan}
    for name in ("Building_asm", "Mansion_asm"):
        a = Asm(api, name)
        stack(a, P, range(FLOORS))
        for n in ("Facade", "Roof", "Entrance", "WestTower"):
            a.place(P[n])
        if name == "Mansion_asm":
            a.place(P["Site"])
            for i, (n, x, q) in enumerate((
                ("Oak", -7500, -4500), ("Oak", 35500, -3000), ("Oak", -7000, 17500), ("Oak", 37500, 19500), ("Oak", 14500, -11500),
                ("Oak", 1500, -12000), ("Oak", 27500, -12200), ("Slim", 8500, -10500), ("Slim", 21000, -10800),
                ("Slim", 35000, 15000), ("Slim", 35600, 12000), ("Slim", 36000, 23000), ("Slim", 12500, 15400),
                ("Slim", 14800, 15400), ("Slim", 22300, 15400),
                *(("Oak" if i % 3 else "Slim", -10000 + 5900 * i, ROAD[1] + 2500 + 300 * (i % 2)) for i in range(9)),
                *(("Slim" if i % 2 else "Oak", -10500, -13500 + 5200 * i) for i in range(3)),
                *(("Oak" if i % 2 else "Slim", 41500, -13500 + 6500 * i) for i in range(5)),
            )):  # fmt: skip
                a.place(P[n], (x, GROUND, -q), turn("y", 67 * i))
            # 駐車場には、スポーツカーと、区画 8 台分を占めた戦闘機（遊び心）。住民の車は道路へ
            a.place(sport["Car_asm"], (4300, GROUND + 14, -21050), turn("y", 180))
            a.place(jet["Jet_asm"], (16800, GROUND + 14 + 2150, -20900), turn("y", -90))
            for n, x, q, deg in (
                ("CarRed", 24000, 30500, 90),
                ("CarBlue", -9000, 27600, -90),
                ("CarSilver", 36000, 27600, -90),
                ("CarWhite", 33500, 30500, 90),
            ):
                a.place(P[n], (x, GROUND + 6, -q), turn("y", deg))
            # 東隣に、再利用ロケットの発射台（遊び心）。炎は南北へ抜けるので、建物には当たらない
            a.place(rocket["LaunchSite_asm"], (LAUNCH[0], GROUND, -LAUNCH[1]))
        out[name] = a
    for a in out.values():
        a.report()
    save(api, HERE, out)


if __name__ == "__main__":
    main()
