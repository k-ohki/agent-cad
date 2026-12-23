"""コンサートグランドピアノ（長さ 2.74 m・88 鍵）を作る。

python Data/GrandPiano/build_piano.py（PARTS=rim,plate などで一部のパートだけ作り直す）

座標: X = 左右（左が低音）、Y = 上、Z = 手前（弾く人の側）。Z = 0 が本体の手前の端、床が Y = 0。
- 側板の曲線は 1 本の 3 次スプラインで決め、響板・フレーム・大屋根はそれを内外へずらして作る
- 弦は低音・中音・高音の 3 群。低音は巻線で、中音の弦の上を斜めに交差する
- 鍵盤・アクション・大屋根・脚・ペダル・譜面台・椅子はサブアセンブリ。大屋根の角度はアセンブリの変数 open で決まり、突上棒が追従する
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

BLACK, GOLD, BRASS, SPRUCE, MAPLE = "#0c0c0f", "#c79a3e", "#d9b04c", "#dcb277", "#c89b62"
IVORY, EBONY, STEEL, COPPER, FELT = "#f3efe2", "#17171a", "#d5d9de", "#b8683a", "#eee6d3"
RED, WALNUT, LEATHER, RUBBER = "#8f1d22", "#7a4a2a", "#1d1a1b", "#2a2a2d"

# ---------------------------------------------------------------- 外形
W, FRONT_STRAIGHT, TAIL_STRAIGHT = 750.0, -760.0, -2200.0
WALL = 45.0
CURVE = [(-W, TAIL_STRAIGHT), (-735, -2370), (-590, -2620), (-330, -2722), (-60, -2570), (105, -2265), (235, -1900),
         (375, -1560), (545, -1270), (700, -1010), (W, FRONT_STRAIGHT)]  # fmt: skip
RIM_LOW, RIM_TOP, KEYBED = 640.0, 1000.0, 620.0


def clamped(points, start, end):
    """端の向きを決めた 3 次スプライン。戻り値は 0..1 → (点, 向き)。"""
    P = np.array(points, float)
    t = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))])
    h, n = np.diff(t), len(P)
    A, B = np.zeros((n, n)), np.zeros((n, 2))
    A[0, 0] = A[-1, -1] = 1
    B[0], B[-1] = start, end
    for i in range(1, n - 1):
        A[i, i - 1 : i + 2] = h[i], 2 * (h[i - 1] + h[i]), h[i - 1]
        B[i] = 3 * (h[i] * (P[i] - P[i - 1]) / h[i - 1] + h[i - 1] * (P[i + 1] - P[i]) / h[i])
    M = np.linalg.solve(A, B)

    def at(s):
        x = s * t[-1]
        i = min(int(np.searchsorted(t, x, "right")) - 1, n - 2)
        u = (x - t[i]) / h[i]
        a, b, c, d = P[i], P[i + 1], M[i] * h[i], M[i + 1] * h[i]
        p = (2 * u**3 - 3 * u**2 + 1) * a + (u**3 - 2 * u**2 + u) * c + (3 * u**2 - 2 * u**3) * b + (u**3 - u**2) * d
        v = (6 * u**2 - 6 * u) * a + (3 * u**2 - 4 * u + 1) * c + (6 * u - 6 * u**2) * b + (3 * u**2 - 2 * u) * d
        return p, v / np.linalg.norm(v)

    return at


SIDE = clamped(CURVE, (0, -1), (0, 1))


def side(inset, n=20):
    """側板の曲線を内側へ inset ずらした点（低音側 → 高音側）。"""
    out = []
    for s in np.linspace(0, 1, n):
        p, v = SIDE(float(s))
        out.append((float(p[0] - v[1] * inset), float(p[1] + v[0] * inset)))
    return out


def plan(inset, front):
    """本体の平面形（手前を z = front で切る）。"""
    pts = side(inset)
    return chain((-W + inset, front), pts[0], smooth(*pts[1:]), (W - inset, front))


# ---------------------------------------------------------------- 88 の音
NOTES = range(1, 89)  # 1 = A0（最低音）… 88 = C8
BREAKS = (26, 51, 70)  # この音の後ろにフレームの桟が通る
PITCH, GAP = 13.6, 24.0
AGRAFFE, STRIKE, DAMP = -440.0, -505.0, -575.0
SLANT = {"bass": 12.0, "tenor": -6.0, "treble": 0.0}  # 弦の向き（奥へ向かって右が正。度）
WIRE_Y, BASS_Y = 900.0, 926.0
WHITE, KEYS_FRONT, KEYS_BACK, KEY_TOP = 23.5, -27.0, -178.0, 725.0


def group(n):
    return "bass" if n <= BREAKS[0] else "tenor" if n <= BREAKS[1] else "treble"


def note_x(n):
    """音 n の弦が、Z = AGRAFFE を通る X。"""
    return -628 + PITCH * (n - 1) + GAP * sum(n > b for b in BREAKS)


def speaking(n):
    """鳴る長さ（アグラフから駒まで）。"""
    return 1960 - 17 * (n - 1) if n <= BREAKS[0] else 54 * 2 ** ((88 - n) / 12 * 0.91)


def agraffe(n):
    """手前の支えの Z。打つ点が鳴る長さの約 1/8 になるように、高音ほど打つ線（STRIKE）へ寄る。"""
    return min(AGRAFFE, STRIKE + max(14.0, speaking(n) / 8))


def at_z(n, z):
    """音 n の弦の、Z = z の点。"""
    return note_x(n) + (AGRAFFE - z) * math.tan(math.radians(SLANT[group(n)])), z


def along_string(n, dist):
    """音 n の弦の、手前の支えから奥へ dist の点。"""
    return at_z(n, agraffe(n) - dist * math.cos(math.radians(SLANT[group(n)])))


def wire_radius(n):
    return 2.6 - 1.4 * (n - 1) / 25 if n <= BREAKS[0] else 0.75 - 0.3 * (n - 27) / 61


def unison(n):
    return 1 if n <= 8 else 2 if n <= BREAKS[0] else 3


def is_black(n):
    return (n - 1) % 12 in (1, 4, 6, 9, 11)


def key_x(n):
    """鍵 n の中心の X。"""
    whites = sum(not is_black(k) for k in range(1, n))
    if not is_black(n):
        return -26 * WHITE + WHITE * (whites + 0.5)
    shift = {1: 0, 4: -2.2, 6: 2.2, 9: -3.0, 11: 0.0}[(n - 1) % 12]  # A# C# D# F# G#
    return -26 * WHITE + WHITE * whites + (3.0 if (n - 1) % 12 == 1 else shift)


# ---------------------------------------------------------------- 本体
def rim(api):
    p = Part(api, "Rim")
    outer, inner = side(0), side(WALL)
    p.extrude("y", RIM_LOW, RIM_TOP, "側板", BLACK, chain(
        (-W, 0), outer[0], smooth(*outer[1:]), (W, 0), (W - WALL, 0), inner[-1], smooth(*inner[-2::-1]), (-W + WALL, 0)))  # fmt: skip
    p.cut("x", -W - 5, W + 5, "腕の曲線", chain(
        (RIM_TOP + 5, -345), (RIM_TOP, -345), smooth((985, -290), (900, -215), (815, -150), (778, -80), (770, 5)), (RIM_TOP + 5, 5)))  # fmt: skip
    p.fillet(5, [(-W, 700, 0), (W, 700, 0), (W - WALL, 700, 0), (-W + WALL, 700, 0)], "手前の角")
    p.extrude("y", RIM_LOW, 844, "響板の受け", MAPLE, chain(
        (-W + 40, -470), side(40)[0], smooth(*side(40)[1:]), (W - 40, -470), (W - 85, -470), side(85)[-1],
        smooth(*side(85)[-2::-1]), (-W + 85, -470)))  # fmt: skip
    for z in (-700, -1300, -1900):
        p.extrude("z", z - 40, z, f"蝶番 {z}", BRASS, circle(-W - 5, RIM_TOP + 1, 6))
    p.extrude("z", -905, -885, "突上棒の軸", BRASS, circle(W - WALL - 26, 962, 5))
    p.extrude("x", W - WALL - 40, W - WALL + 3, "突上棒の受け", BRASS, rect(944, -912, 980, -906, 0))
    return p


def frame(api):
    """鍵盤の下の棚板と、響板の下で側板を支える木の梁。"""
    p = Part(api, "Frame")
    p.extrude("y", KEYBED, 662, "棚板", BLACK, rect(-W + WALL, -470, W - WALL, -8))
    p.extrude("y", 662, 726, "奥の梁", MAPLE, rect(-W + WALL, -470, W - WALL, -432))
    hub = (-120, -470)
    for i, to in enumerate(((-560, -2480), (-200, -2600), (100, -1920), (400, -1300))):
        v = np.subtract(to, hub) / math.dist(to, hub)
        w = np.array([-v[1], v[0]]) * 32
        ends = [np.add(hub, w), np.add(to, w), np.subtract(to, w), np.subtract(hub, w)]
        p.extrude("y", 664, 740, f"梁 {i + 1}", MAPLE, poly(*[tuple(map(float, q)) for q in ends]))
    for s, name in ((-1, "左"), (1, "右")):
        a, b = sorted((s * 612.5, s * (W - WALL)))
        p.extrude("y", 662, 742, f"拍子木 {name}", BLACK, rect(a, -178, b, -6, 3))
        p.fillet(4, [((a + b) / 2, 742, -6)], f"拍子木の丸み {name}")
    p.extrude("y", 662, 714, "鍵盤押さえ", BLACK, rect(-612.5, -23, 612.5, -6))
    p.fillet(2.5, [(0, 714, -6)], "鍵盤押さえの丸み")
    return p


def bridge_points():
    """長駒の通る点（高音 → 中音）。"""
    return [along_string(n, speaking(n)) for n in (88, 80, 72, 64, 56, 51, 45, 39, 33, 27)]


def band(points, width, extra=25):
    """点を通る曲線に沿った、幅 width の帯。両端を extra だけ延ばす。"""
    P = np.array(points, float)
    unit = lambda v: v / np.linalg.norm(v)
    P = np.vstack([P[0] - unit(P[1] - P[0]) * extra, P, P[-1] + unit(P[-1] - P[-2]) * extra])
    T = np.gradient(P, axis=0)
    N = np.stack([-T[:, 1], T[:, 0]], 1) / np.linalg.norm(T, axis=1)[:, None] * width / 2
    a, b = [tuple(map(float, q)) for q in P + N], [tuple(map(float, q)) for q in P - N]
    if len(points) == 2:
        return poly(*a, *b[::-1])
    return chain(a[0], smooth(*a[1:]), b[-1], smooth(*b[-2::-1]))


def soundboard(api):
    p = Part(api, "Soundboard")
    # 手前の縁は、ハンマーとダンパーの棒が通るすき間をあけ、高音側で駒に沿って前へ出る
    pts = side(WALL + 1)
    front = [
        (W - WALL - 1, -526),
        (note_x(88), -526),
        (note_x(76), -574),
        (note_x(69), -600),
        (note_x(51), -604),
        (note_x(24), -640),
    ]
    p.extrude(
        "y",
        844,
        853,
        "響板",
        SPRUCE,
        chain((-W + WALL + 1, -640), pts[0], smooth(*pts[1:]), front[0], front[1], smooth(*front[2:])),
    )
    p.extrude("y", 852, WIRE_Y - 1, "長駒", MAPLE, band(bridge_points(), 30))
    p.extrude("y", 852, BASS_Y - 2, "短駒", MAPLE, band([along_string(n, speaking(n)) for n in (1, 26)], 34))
    return p


# ---------------------------------------------------------------- 鋳物のフレーム
HITCH = 75.0  # 駒から、弦を掛けるピンまで


def plate(api):
    p = Part(api, "Plate")
    p.extrude("y", 866, 881, "フレーム", GOLD, plan(WALL + 5, -262))
    # 弦の下の大きな窓（中音・高音）。奥の縁は、弦を掛けるピンの少し手前
    edge = [along_string(n, speaking(n) + HITCH - 28) for n in (88, 80, 72, 64, 56, 51, 45, 39, 33, 27)]
    p.cut("y", 860, 890, "窓", chain(
        (-676, -478), (note_x(52), -478), smooth((note_x(60), -484), (note_x(70), -495), (650, -498)), edge[0], smooth(*edge[1:]), smooth((-500, -1850), (-610, -1800), (-676, -1690))))  # fmt: skip
    a, b = (
        [(x + o, z) for n, o in ((1, -30), (26, 34)) for x, z in [along_string(n, speaking(n) + d)]]
        for d in (-150, HITCH - 28)
    )
    p.cut("y", 860, 890, "低音の窓", poly(a[0], a[1], b[1], b[0]))
    for name, *pts in (
        ("奥の窓", (-640, -2050), (-655, -2230), (-600, -2410), (-480, -2530), (-360, -2540), (-318, -2420), (-352, -2240), (-420, -2030), (-530, -1960)),
        ("右の窓", (20, -1700), (75, -1560), (175, -1270), (165, -1090), (70, -1050), (-20, -1230), (-15, -1500)),
        ("中の窓", (-215, -1560), (-150, -1650), (-105, -1600), (-135, -1420), (-195, -1300), (-225, -1400)),
    ):  # fmt: skip
        p.cut("y", 860, 890, name, spline(*pts))
    p.extrude("y", 880, 906, "縁の盛り上がり", GOLD, chain(
        (-W + 52, -262), side(52)[0], smooth(*side(52)[1:]), (W - 52, -262), (W - 74, -262), side(74)[-1],
        smooth(*side(74)[-2::-1]), (-W + 74, -262)))  # fmt: skip
    # 桟: 張力を受けて、手前と奥をつなぐ
    for n, w in ((26, 20), (51, 16), (70, 16)):
        bass = n == 26
        lo, hi = (BASS_Y + 4, 956) if bass else (870, 938)
        head, tail = -300.0, along_string(n, speaking(n) + HITCH + 45)[1]
        at = lambda z, o, n=n: (float(at_z(n, z)[0] + PITCH / 2 + GAP / 2 + o), z)
        bar = lambda z0, z1, at=at, w=w: poly(at(z0, -w / 2), at(z1, -w / 2), at(z1, w / 2), at(z0, w / 2))
        p.extrude("y", lo, hi, f"桟 {n}", GOLD, bar(head, tail))
        if bass:  # 中音の弦をまたぐので、両端だけを下ろす
            p.extrude("y", 870, lo + 1, "桟の脚（手前）", GOLD, bar(head, head - 90))
            p.extrude("y", 870, lo + 1, "桟の脚（奥）", GOLD, bar(tail + 60, tail))
        top = [(at(z, 0)[0], hi, z) for z in (head, tail)]
        p.fillet(5, [(at((head + tail) / 2, s * w / 2)[0], hi, (head + tail) / 2) for s in (-1, 1)], f"桟の丸み {n}")
    # 飾りの丸窓: 側板の曲線に沿って、だんだん小さく
    for i, (s, r) in enumerate(((0.60, 40), (0.665, 36), (0.725, 32), (0.78, 27))):
        q, v = SIDE(s)
        c = (float(q[0] - v[1] * (WALL + 78)), float(q[1] + v[0] * (WALL + 78)))
        p.extrude("y", 880, 888, f"丸窓の縁 {i + 1}", GOLD, circle(*c, r + 9))
        p.cut("y", 860, 895, f"丸窓 {i + 1}", circle(*c, r))
    # 手前のピン板の上の、支えの棒と赤いフェルト
    for a, b in ((1, 26), (27, 51), (52, 70), (71, 88)):
        y = BASS_Y - wire_radius(1) - 0.2 if a == 1 else WIRE_Y - 1
        some = (a, b) if a == 1 else [round(n) for n in np.linspace(a, b, 6)]
        p.extrude("y", 880, y, f"弦の支え {a}", BRASS, band([along_string(n, 0) for n in some], 10, 8))
        p.extrude("y", 880, y - 1, f"フェルト {a}", RED, band([along_string(n, -15) for n in some], 11, 8))
    # 弦を掛けるピン
    p.extrude("y", 880, 906, "掛けピン（中音・高音）", STEEL, *[
        circle(*along_string(n, speaking(n) + HITCH), 2.2) for n in range(27, 89)])  # fmt: skip
    p.extrude("y", 880, 932, "掛けピン（低音）", STEEL, *[
        circle(*along_string(n, speaking(n) + HITCH), 2.6) for n in range(1, 27)])  # fmt: skip
    # 鋳出しの文字
    p.extrude("y", 880, 884, "銘", BLACK, text(405, -985, "AgentCAD", 40, align="center", deg=38))
    p.extrude("y", 880, 884, "型番", BLACK, text(345, -1060, "CONCERT GRAND 274", 15, align="center", deg=38))
    return p


def pin_z(n, k):
    return -300.0 - 34 * k - (17 if n % 2 else 0)


def spread(n, k):
    """同じ音の k 本目の弦の、中心からのずれ。"""
    return (k - (unison(n) - 1) / 2) * (4.2 if unison(n) == 3 else 5.0)


def strings(api, which):
    """1 つの群の弦。弦の向きを Z にして描き、組むときに SLANT だけ回す。"""
    p = Part(api, "Strings" + which.capitalize())
    f = math.radians(-SLANT[which])
    y = BASS_Y if which == "bass" else WIRE_Y
    for n in (n for n in NOTES if group(n) == which):
        r = wire_radius(n)
        for k in range(unison(n)):
            x, z = at_z(n, pin_z(n, k))
            x += spread(n, k)
            u, w = x * math.cos(f) - z * math.sin(f), x * math.sin(f) + z * math.cos(f)
            end = (pin_z(n, k) - agraffe(n)) / math.cos(f) + speaking(n) + HITCH - 3
            if which == "bass":
                p.extrude("z", w - end, w, f"芯線 {n}-{k + 1}", STEEL, circle(u, y, 0.8))
                start = (pin_z(n, k) - agraffe(n)) / math.cos(f) + 25
                p.extrude("z", w - start - speaking(n) + 45, w - start, f"巻線 {n}-{k + 1}", COPPER, circle(u, y, r))
            else:
                p.extrude("z", w - end, w, f"弦 {n}-{k + 1}", STEEL, circle(u, y, r))
    return p


def strings_bass(api):
    return strings(api, "bass")


def strings_tenor(api):
    return strings(api, "tenor")


def strings_treble(api):
    return strings(api, "treble")


def tuning_pins(api):
    p = Part(api, "TuningPins")
    for which, top in (("bass", 952), ("tenor", 926), ("treble", 926)):
        at = [
            (at_z(n, pin_z(n, k))[0] + spread(n, k) + 3.6, pin_z(n, k))
            for n in NOTES if group(n) == which for k in range(unison(n))
        ]  # fmt: skip
        p.extrude("y", 879, top, f"チューニングピン {which}", STEEL, *[circle(float(x), z, 3.2) for x, z in at])
    return p


# ---------------------------------------------------------------- 鍵盤とアクション
def key(api, name, left, right):
    """白鍵。left・right = 黒鍵のための切り欠きの幅。"""
    p = Part(api, name)
    a, b, top = WHITE / 2 - 0.45, WHITE / 2 - 0.45, KEY_TOP
    head = -80.0
    shape = [(-a, KEYS_FRONT), (b, KEYS_FRONT), (b, head), (b - right, head), (b - right, KEYS_BACK), (-a + left, KEYS_BACK),
             (-a + left, head), (-a, head)]  # fmt: skip
    keep = [q for i, q in enumerate(shape) if q != shape[i - 1]]
    p.extrude("y", top - 3, top, "鍵の表", IVORY, poly(*keep))
    p.extrude(
        "y", top - 22, top - 3, "鍵の木口", IVORY, poly(*[(x, z - (1.5 if z == KEYS_FRONT else 0)) for x, z in keep])
    )
    p.fillet(1.0, [(0, top, KEYS_FRONT), (-a, top, -50), (b, top, -50)], "角の丸み")
    p.extrude("y", top - 23, top - 5, "鍵の棒", MAPLE, rect(-5.5, -425, 5.5, KEYS_BACK + 1))
    return p


NOTCH = {"C": (0, 8.4), "D": (4.0, 4.0), "E": (8.4, 0), "F": (0, 9.2), "G": (3.2, 6.2), "A": (6.2, 3.2), "B": (9.2, 0)}


def white_keys(api):
    made = [key(api, f"Key{c}", *cut) for c, cut in NOTCH.items()]
    return [*made, key(api, "KeyFirst", 0, 3.2), key(api, "KeyLast", 0, 0)]


def black_key(api):
    p = Part(api, "KeySharp")
    p.extrude("y", KEY_TOP - 14, KEY_TOP + 11.5, "黒鍵", EBONY, rect(-5.3, KEYS_BACK, 5.3, -83), draft=3.2)
    p.fillet(1.4, flat("y", KEY_TOP + 11.5), "角の丸み")
    p.extrude("y", KEY_TOP - 23, KEY_TOP - 5, "鍵の棒", MAPLE, rect(-5, -425, 5, -100))
    return p


def hammer(api):
    """ハンマー。原点は軸（フレンジのピン）。柄が奥（−Z）へ延び、頭が上を向く。"""
    p = Part(api, "Hammer")
    p.extrude(
        "x", -4.5, 4.5, "ハンマーの木", WALNUT, chain((-9, -86), (-9, -96), (24, -95), smooth((38, -91)), (24, -87))
    )
    felt = [(16, -98.5), (30, -101), (41, -98.5), (46, -91), (41, -83.5), (30, -81), (16, -83.5)]
    p.extrude("x", -5, 5, "フェルト", FELT, chain(felt[0], smooth(*felt[1:]), (24, -87), smooth((38, -91), (24, -95))))
    p.extrude("z", -90, 6, "柄", MAPLE, circle(0, 0, 3))
    p.extrude("x", -5, 5, "軸の座", MAPLE, slot((0, 0), (0, 14), 5))
    p.extrude("x", -5.5, 5.5, "ローラー", RED, circle(-6, -18, 5))
    return p


def wippen(api):
    """ウィッペンと、てこ。原点は奥の軸。鍵の後ろの端（キャプスタン）に押されて上がる。"""
    p = Part(api, "Wippen")
    p.extrude(
        "x",
        -4,
        4,
        "胴",
        MAPLE,
        chain((-4, 6), (-4, 62), smooth((0, 74), (8, 70), (8, 52), (5, 30)), (5, 6), via((0, -6), (-4, 6))),
    )
    p.extrude("x", -3.5, 3.5, "柱", MAPLE, rect(4, 28, 34, 38))
    p.extrude(
        "x",
        -3.5,
        3.5,
        "レペティションレバー",
        MAPLE,
        chain((28, 6), (34, 6), smooth((36, 34), (32, 66)), (28, 66), smooth((29, 36), (28, 6))),
    )
    p.extrude("x", -3, 3, "ジャック", WALNUT, chain((4, 56), (4, 64), (40, 60), (40, 55)))
    p.extrude("y", -16, -3, "キャプスタン", BRASS, circle(0, 50, 4))
    return p


def damper(api):
    """ダンパー。原点は弦の高さ。フェルトが弦を押さえ、鍵を押すと棒で持ち上がる。"""
    p = Part(api, "Damper")
    p.extrude("y", 1, 8, "フェルト", FELT, rect(-5, -26, 5, 26))
    p.extrude("y", 7, 24, "ダンパーヘッド", BLACK, rect(-4.6, -23, 4.6, 23))
    p.fillet(3, [(-4.6, 24, 0), (4.6, 24, 0)], "ヘッドの丸み")
    p.extrude("y", -150, 8, "棒", STEEL, circle(5.6, 0, 0.9))
    p.extrude("y", 8, 12, "棒の付け根", BLACK, rect(4, -3, 7, 3))
    return p


def action_rails(api):
    p = Part(api, "ActionRails")
    x0, x1 = -650, 650
    p.extrude("x", x0, x1, "ハンマーの軸のレール", MAPLE, rect(832, -424, 852, -388, 3))
    p.extrude("x", x0, x1, "ウィッペンのレール", MAPLE, rect(730, -452, 756, -431, 3))
    p.extrude("x", x0, x1, "ハンマーの受け", MAPLE, rect(782, -462, 792, -440, 2))
    p.extrude("x", x0, x1, "受けのフェルト", RED, rect(791, -460, 796, -442, 1))
    p.extrude("x", x0, x1, "中桟（バランスレール）", MAPLE, rect(662, -262, 702, -232))
    p.extrude("x", x0, x1, "奥のレール", MAPLE, rect(662, -424, 700, -396))
    p.extrude("x", -611, 611, "手前のレール", MAPLE, rect(662, -70, 690, -40))
    # ブラケットは、音の群のすき間に立てる
    gaps = [(at_z(n, STRIKE)[0] + at_z(n + 1, STRIKE)[0]) / 2 for n in BREAKS]
    for i, (x, t) in enumerate(zip((-652, *gaps, 644), (5, 2.5, 5, 5, 5))):
        p.extrude("x", x - t, x + t, f"ブラケット {i + 1}", GOLD, chain(
            *(((662, -420), (662, -300), (690, -310)) if t == 5 and abs(x) > 600 else ((732, -440), (732, -330))), smooth((760, -372), (838, -386)), (852, -388), (852, -424), (740, -430)))  # fmt: skip
    return p


# ---------------------------------------------------------------- 蓋・譜面台・鍵盤の蓋
LID_FRONT, HINGE = -480.0, (-W - 5, RIM_TOP + 1)


def lid(api):
    p = Part(api, "Lid")
    p.extrude("y", RIM_TOP + 1, RIM_TOP + 23, "大屋根", BLACK, plan(-14, LID_FRONT))
    p.fillet(4, [(W + 14, RIM_TOP + 23, -600), (W + 14, RIM_TOP + 1, -600)], "縁の丸み")
    for z in (-660, -1260, -1860):
        p.extrude("z", z - 39, z - 1, f"蝶番 {z}", BRASS, circle(*HINGE, 6))
    p.extrude("y", RIM_TOP - 4, RIM_TOP + 2, "突上棒の受け皿", BRASS, circle(206, -895, 24), circle(206, -895, 11))
    return p


def flap(api):
    """手前の屋根。大屋根の上に折り返して置く。"""
    p = Part(api, "Flap")
    p.extrude("y", RIM_TOP + 1, RIM_TOP + 23, "前屋根", BLACK, rect(-W - 14, LID_FRONT + 1, W + 14, -238, 4))
    p.fillet(4, flat("y", RIM_TOP + 1), "縁の丸み")
    for x in (-560, 0, 560):
        p.extrude("x", x - 55, x + 55, f"長蝶番 {x}", BRASS, circle(RIM_TOP + 23, LID_FRONT, 4))
    return p


PROP = 860.0


def prop(api):
    """突上棒。原点は上の先、棒は −Y へ延びて、下の端の穴で側板の軸に付く。"""
    p = Part(api, "Prop")
    p.extrude("y", -PROP + 12, -22, "棒", BLACK, rect(-9, -7, 9, 7, 3))
    p.revolve("y", [(0, -24), (8.5, -24), (8.5, -18), smooth((7, -9), (0, 0))], "先の金具", BRASS)
    p.extrude("z", -8, 8, "軸の座", BRASS, circle(0, -PROP, 16))
    p.cut("z", -9, 9, "軸の穴", circle(0, -PROP, 5))
    return p


def fallboard(api):
    p = Part(api, "Fallboard")
    p.extrude("x", -W + WALL + 1, W - WALL - 1, "鍵盤の蓋", BLACK, chain(
        (729, -184), (850, -184), smooth((880, -189), (897, -203), (902, -222)), (902, -236), (729, -236)))  # fmt: skip
    p.extrude("z", -185, -183, "銘", BRASS, text(0, 782, "AgentCAD", 36, align="center"))
    p.extrude("x", -611, 611, "赤いフェルト", RED, rect(724, -190, 729, -180))
    return p


SHELF = 958.0


def music_shelf(api):
    p = Part(api, "MusicShelf")
    p.extrude(
        "y",
        SHELF,
        SHELF + 14,
        "棚",
        BLACK,
        chain((-655, -470), (-655, -262), smooth((-560, -244), (0, -238), (560, -244), (655, -262)), (655, -470)),
    )
    p.cut("y", SHELF - 1, SHELF + 15, "肉抜き", rect(-560, -458, 560, -400, 20))
    for s in (-1, 1):
        a, b = sorted((s * 655, s * (W - WALL - 1)))
        p.extrude("y", SHELF, SHELF + 8, f"レール {s:+d}", BLACK, rect(a, -462, b, -300))
    p.extrude("y", SHELF + 13, SHELF + 24, "譜面の受け", BLACK, rect(-480, -268, 480, -256, 3))
    p.extrude("x", -470, 470, "支えの軸", BRASS, circle(SHELF + 19, -300, 4))
    return p


def music_desk(api):
    """譜面板。原点は下の縁の中央で、立てた形。蔓草の透かし彫り。"""
    p = Part(api, "MusicDesk")
    p.extrude(
        "z",
        -12,
        0,
        "譜面板",
        BLACK,
        chain(
            (-480, 0),
            (480, 0),
            (480, 150),
            smooth((440, 196), (330, 206), (170, 214), (0, 238), (-170, 214), (-330, 206), (-440, 196), (-480, 150)),
        ),
    )
    leaf = lambda s, x, y, L, w, deg: spline(*[
        (s * (x + u * math.cos(math.radians(deg)) - v * math.sin(math.radians(deg))),
         y + u * math.sin(math.radians(deg)) + v * math.cos(math.radians(deg)))
        for u, v in ((0, 0), (0.25 * L, 0.42 * w), (0.55 * L, 0.5 * w), (L, 0.12 * w), (0.6 * L, -0.2 * w), (0.25 * L, -0.3 * w))])  # fmt: skip
    leaves = [(28, 40, 120, 60, 62), (70, 34, 130, 56, 35), (120, 28, 150, 46, 14), (190, 88, 120, 48, 32), (255, 34, 130, 44, 20),
              (318, 92, 110, 40, 22)]  # fmt: skip
    for i, (x, y, L, w, deg) in enumerate(leaves):
        p.cut("z", -13, 1, f"葉 {i + 1}", leaf(1, x, y, L, w, deg), leaf(-1, x, y, L, w, deg))
    p.cut("z", -13, 1, "中央の雫", spline((0, 40), (13, 70), (17, 110), (0, 188), (-17, 110), (-13, 70)))
    return p


# ---------------------------------------------------------------- 脚・ペダル
def leg(api):
    """脚。原点は床。"""
    p = Part(api, "Leg")
    p.extrude("y", 596, RIM_LOW - 20, "上の台", BLACK, rect(-78, -78, 78, 78, 10))
    p.loft([("y", 598, rect(-66, -66, 66, 66, 12)), ("y", 470, rect(-60, -60, 60, 60, 12)), ("y", 300, rect(-46, -46, 46, 46, 10)),
            ("y", 128, rect(-37, -37, 37, 37, 8))], "脚", BLACK)  # fmt: skip
    p.extrude("y", 545, 557, "飾りの帯", BRASS, rect(-66.5, -66.5, 66.5, 66.5, 12))
    p.extrude("y", 112, 140, "金具", BRASS, rect(-41, -41, 41, 41, 8))
    p.fillet(3, flat("y", 140, lambda P: np.abs(P[:, [0, 2]]).max() > 40), "金具の丸み")
    p.revolve("y", [(0, 86), (17, 86), (17, 100), (26, 113), (0, 113)], "首", BRASS)
    return p


def caster(api):
    p = Part(api, "Caster")
    p.extrude(
        "x",
        -7,
        7,
        "支え",
        BRASS,
        chain((86, -24), (86, 14), smooth((70, 26), (45, 34), (26, 26)), (26, 10), smooth((44, -8), (60, -20))),
    )
    p.extrude("x", -31, 31, "軸", STEEL, circle(43, 18, 6))
    for s, name in ((-1, "左"), (1, "右")):
        a, b = sorted((s * 10, s * 27))
        p.extrude("x", a, b, f"車輪 {name}", BRASS, circle(43, 18, 40))
        p.extrude("x", a + 2, b - 2, f"タイヤ {name}", RUBBER, circle(43, 18, 43))
    return p


LYRE_Z = -330.0


def lyre(api):
    """ペダルを吊る竪琴形の支柱。"""
    p = Part(api, "Lyre")
    z0, z1 = LYRE_Z - 20, LYRE_Z + 20
    p.extrude("y", 588, KEYBED, "上の台", BLACK, rect(-120, LYRE_Z - 45, 120, LYRE_Z + 45, 8))
    out = [(82, 590), (92, 520), (128, 430), (134, 340), (100, 250), (76, 190), (74, 152)]
    inn = [(44, 152), (46, 190), (68, 256), (98, 340), (92, 426), (60, 516), (50, 590)]
    for s, name in ((-1, "左"), (1, "右")):
        o, i = [(s * x, y) for x, y in out], [(s * x, y) for x, y in inn]
        p.extrude("z", z0, z1, f"支柱 {name}", BLACK, chain(o[0], smooth(*o[1:]), i[0], smooth(*i[1:])))
    p.extrude("y", 84, 154, "ペダルの箱", BLACK, rect(-140, LYRE_Z - 60, 140, LYRE_Z + 50, 10))
    p.fillet(5, flat("y", 154), "箱の丸み")
    p.cut("y", 80, 118, "ペダルの口", rect(-105, LYRE_Z - 40, 105, LYRE_Z + 60))
    for x in (-24, 0, 24):
        p.extrude("y", 150, 592, f"突上げ棒 {x}", BRASS, circle(x, LYRE_Z - 4, 4))
    p.extrude("z", LYRE_Z - 24, LYRE_Z + 24, "飾り", BRASS, circle(0, 340, 14))
    p.extrude("x", -100, 100, "棒の受け", BLACK, rect(330, LYRE_Z - 9, 350, LYRE_Z + 9, 3))
    for s, name in ((-1, "左"), (1, "右")):
        a, b = sorted((s * 96, s * 110))
        p.extrude(
            "x",
            a,
            b,
            f"筋交い {name}",
            BRASS,
            poly((100, LYRE_Z - 58), (114, LYRE_Z - 58), (KEYBED, -468), (KEYBED - 16, -468)),
        )
    return p


def pedal(api):
    """ペダル。原点は箱の中の支点。"""
    p = Part(api, "Pedal")
    p.extrude("y", -5, 5, "ペダル", BRASS, chain(
        (-13, -30), (-13, 70), smooth((-15, 105), (-24, 140), (-25, 168), (0, 190), (25, 168), (24, 140), (15, 105), (13, 70)), (13, -30)))  # fmt: skip
    p.fillet(3.5, [(-25, 5, 168), (-13, 5, 20), (13, 5, 20)], "縁の丸み")
    return p


# ---------------------------------------------------------------- 椅子
SEAT = 470.0


def bench_seat(api):
    """座面。原点は底の中央。革張りにボタン留め。"""
    p = Part(api, "BenchSeat")
    p.extrude("y", 0, 22, "座枠", BLACK, rect(-365, -175, 365, 175, 8))
    p.extrude("y", 20, 86, "クッション", LEATHER, rect(-362, -172, 362, 172, 22))
    p.fillet(22, flat("y", 86), "クッションの丸み")
    first = p.revolve(
        "y",
        [(0, 66), (3, 68), smooth((14, 78), (42, 88)), (0, 88)],
        "ボタンのくぼみ",
        LEATHER,
        center=(-275, -100),
        op="cut",
    )
    button = p.revolve(
        "y", [(0, 64), (9, 64), (9, 70), smooth((5, 73), (0, 74))], "ボタン", LEATHER, center=(-275, -100)
    )
    p.linear([first, button], "x", 110, 6, "ボタンの並び", second=("z", 100, 3))
    return p


def bench_base(api):
    """椅子の脚。原点は床。座面の高さは両側のつまみで変える。"""
    p = Part(api, "BenchBase")
    p.extrude("y", 385, 440, "幕板", BLACK, rect(-335, -148, 335, 148, 6), rect(-315, -128, 315, 128, 4))
    for i, (x, z) in enumerate(((-300, -113), (300, -113), (300, 113), (-300, 113))):
        s = lambda r, x=x, z=z: rect(x - r, z - r, x + r, z + r, 5)
        p.loft([("y", 440, s(30)), ("y", 330, s(27)), ("y", 170, s(21)), ("y", 12, s(17))], f"脚 {i + 1}", BLACK)
        p.extrude("y", 0, 26, f"脚の金具 {i + 1}", BRASS, s(19))
    for s, name in ((-1, "左"), (1, "右")):
        a, b = sorted((s * 330, s * 362))
        p.extrude("x", a, b, f"つまみの軸 {name}", BRASS, circle(412, 0, 9))
        a, b = sorted((s * 358, s * 384))
        p.extrude("x", a, b, f"つまみ {name}", BLACK, gear_outline(24, 2.4, center=(412, 0)))
    for x in (-200, 200):
        p.extrude("y", 420, SEAT, f"昇降の柱 {x}", STEEL, circle(x, 0, 12))
    return p


# ---------------------------------------------------------------- 組み立て
CHORD = (40, 44, 47, 52)  # 弾いている和音（C4・E4・G4・C5）


def keyboard(api, P):
    a = Asm(api, "Keyboard_asm")
    names = "A A# B C C# D D# E F F# G G#".split()
    for n in NOTES:
        c = names[(n - 1) % 12]
        part = P["KeyFirst"] if n == 1 else P["KeyLast"] if n == 88 else P["KeySharp"] if is_black(n) else P["Key" + c]
        down = turn("x", 2.6) if n in CHORD else None  # 中桟（z = -247）を支点に、手前が 10 mm 下がる
        at = (key_x(n), 0, 0)
        if down:
            s, c0 = math.sin(math.radians(2.6)), math.cos(math.radians(2.6))
            y, z = 702.0, -247.0
            at = (key_x(n), y - (y * c0 - z * s), z - (y * s + z * c0))
        a.place(part, at, down)
    a.report()
    return a


def hammer_pose(n):
    """ハンマーの軸の高さと角度。弾いている音は、頭が弦の近くまで上がる。"""
    return 818.0, (13.0 if n in CHORD else 0.0)


def action(api, P):
    a = Asm(api, "Action_asm")
    a.place(P["ActionRails"])
    for n in NOTES:
        x = at_z(n, STRIKE)[0]
        y, deg = hammer_pose(n)
        a.place(P["Hammer"], (x, y, -414), turn("x", -deg) if deg else None)
        a.place(P["Wippen"], (x, 742, -424), turn("x", -3) if n in CHORD else None)
        if n <= 68:
            z = DAMP - (30 if n <= 26 else 0)
            lift = 7 if n in CHORD else 0
            a.place(
                P["Damper"],
                (at_z(n, z)[0], (BASS_Y if n <= 26 else WIRE_Y) + wire_radius(n) - 0.9 + lift, z),
                turn("y", -SLANT[group(n)]),
            )
    a.report()
    return a


def lid_asm(api, P):
    a = Asm(api, "Lid_asm")
    a.place(P["Lid"])
    over = 2 * (RIM_TOP + 23.5)
    a.place(P["Flap"], (0, over, 2 * LID_FRONT), turn("x", 180))
    return a


def leg_asm(api, P):
    a = Asm(api, "Leg_asm")
    a.place(P["Leg"])
    a.place(P["Caster"])
    return a


def lyre_asm(api, P):
    a = Asm(api, "Lyre_asm")
    a.place(P["Lyre"])
    for x in (-68, 0, 68):
        a.place(P["Pedal"], (x, 98, LYRE_Z), turn("x", 6 if x > 0 else 0))
    return a


def rack_asm(api, P):
    a = Asm(api, "MusicRack_asm")
    a.place(P["MusicShelf"])
    a.place(P["MusicDesk"], (0, SHELF + 15, -272), turn("x", -22))
    return a


def bench_asm(api, P):
    """座面の高さは変数 height で決まる。"""
    a = Asm(api, "Bench_asm", height=SEAT)
    base = a.place(P["BenchBase"])
    seat = a.add(P["BenchSeat"], (0, SEAT, 0))
    for plane in ("Right", "Front"):
        a.mate("coincident", (base, plane), (seat, plane), aligned=True)
    a.mate("distance", (base, "Top"), (seat, "Top"), "height", aligned=True)
    return a


def assemble(api, P, S):
    """全体。open = 大屋根の角度（度）。突上棒の長さから、開けるのは 35° くらいまで。"""
    a = Asm(api, "GrandPiano_asm", open=34)
    rim_ = a.place(P["Rim"])
    for n in ("Frame", "Soundboard", "Plate", "TuningPins", "Fallboard"):
        a.place(P[n])
    for which, deg in SLANT.items():
        a.place(P["Strings" + which.capitalize()], (0, 0, 0), turn("y", -deg))
    for n in ("Keyboard_asm", "Action_asm", "Lyre_asm"):
        a.place(S[n])
    for x, z in ((-640, -330), (640, -330), (-330, -2560)):
        a.place(S["Leg_asm"], (x, 0, z))
    a.place(S["Bench_asm"], (0, 0, 330))
    # 大屋根: 蝶番の軸で回り、角度は変数で決まる
    q = turn("z", 34)
    c, s = math.cos(math.radians(34)), math.sin(math.radians(34))
    hx, hy = HINGE
    lid_ = a.add(S["Lid_asm"], (hx - (hx * c - hy * s), hy - (hx * s + hy * c), 0), q)
    inside = lambda name: f"Lid<1>/{name}"
    a.mate("concentric", (rim_, P["Rim"].cylinder(6, (*HINGE, 0))), (lid_, inside(P["Lid"].cylinder(6, (*HINGE, 0)))))
    a.mate("coincident", (rim_, "Front"), (lid_, "Front"), aligned=True)
    a.mate("angle", (rim_, "Top"), (lid_, "Top"), "open", aligned=True)
    # 突上棒: 下の穴が側板の軸に付き、上の先は大屋根の裏に触れたまま滑る
    ax, ay = W - WALL - 26, 962.0
    d = (ax - hx) * -s + (ay - hy) * c  # 軸から大屋根の裏の面までの距離（負 = 下）
    reach = math.sqrt(PROP**2 - d**2)
    ux, uy = -s * -d + c * -reach, c * -d + s * -reach
    tip = (ax + ux, ay + uy, -895)
    stick = a.add(P["Prop"], tip, turn("z", math.degrees(math.atan2(uy, ux)) - 90))
    a.mate("concentric", (rim_, P["Rim"].cylinder(5, (ax, ay, 0))), (stick, P["Prop"].cylinder(5, (0, -PROP, 0))))
    a.mate("distance", (rim_, "Front"), (stick, "Front"), 895, aligned=True)
    a.mate("coincident", (lid_, inside(P["Lid"].face(0, RIM_TOP + 1, -900))), (stick, "Origin"))
    # 譜面台: 左右と高さだけを決め、前後には滑る
    rack = a.add(S["MusicRack_asm"], (0, 0, 0))
    for plane in ("Right", "Top"):
        a.mate("coincident", (rim_, plane), (rack, plane), aligned=True)
    a.report()
    return a


def main():
    api = new_api()
    P = make_parts(api, HERE, [
        rim, frame, soundboard, plate, strings_bass, strings_tenor, strings_treble, tuning_pins, white_keys, black_key, hammer, wippen,
        damper, action_rails, lid, flap, prop, fallboard, music_shelf, music_desk, leg, caster, lyre, pedal, bench_seat, bench_base,
    ])  # fmt: skip
    S = {}
    for make in (keyboard, action, lid_asm, leg_asm, lyre_asm, rack_asm, bench_asm):
        a = make(api, P)
        S[a.name] = a
        save(api, HERE, {a.name: a})
    save(api, HERE, {"GrandPiano_asm": assemble(api, P, S)})


if __name__ == "__main__":
    main()
