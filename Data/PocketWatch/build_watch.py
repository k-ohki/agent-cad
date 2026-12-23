"""スケルトンの懐中時計（手巻き・アンクル脱進機）を 10 倍の大きさで作る。

    python Data/PocketWatch/build_watch.py

軸 = Z（文字盤側 = +Z、竜頭 = +Y）。香箱 → 2 番 → 3 番 → 4 番 → ガンギ → アンクル → テンプの輪列で、歯数は実際に 1 時間・
1 分になる組み合わせ（香箱 96/12、2 番 80/10、3 番 75/10、4 番 80/8）。歯車は隣と歯がかみ合う角度に置き、軸のまわりは合致で回せる。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "gold": "#e0b04c",
    "rose": "#d89a72",
    "steel": "#d4d9e0",
    "dark": "#4a5260",
    "plate": "#8b93a0",
    "bridge": "#dfe3e8",
    "blue": "#2446b8",
    "ruby": "#d1173f",
    "spring": "#3a5fd0",
    "case": "#e8c27a",
    "white": "#f4f1e8",
    "black": "#22252b",
}
R_PLATE = 172.0
# 高さ（Z）: 地板 -30..-22、輪列 -14..14、受け 20..28、文字盤の輪 40
TRAIN = {  # 名前: (歯車の歯数, モジュール, かなの歯数, かなのモジュール, 歯車の高さ, かなの高さ)
    "Barrel": (96, 1.35, 0, 0, -14, 0),
    "CenterWheel": (80, 1.62, 12, 1.35, 6, -14),
    "ThirdWheel": (75, 1.42, 10, 1.62, -6, 6),
    "FourthWheel": (80, 1.18, 10, 1.42, 12.6, -6),
}
THICK = 5.0


def center_of(base, dist, deg):
    return tuple(np.add(base, polar(dist, deg)).tolist())


def layout():
    """軸の位置（文字盤側から見る）と、かみ合う向き。"""
    c = {"CenterWheel": (0.0, 0.0)}
    c["Barrel"] = center_of((0, 0), 1.35 * (96 + 12) / 2, 128)
    c["ThirdWheel"] = center_of((0, 0), 1.62 * (80 + 10) / 2, 28)
    c["FourthWheel"] = center_of(c["ThirdWheel"], 1.42 * (75 + 10) / 2, -72)
    c["EscapeWheel"] = center_of(c["FourthWheel"], 1.18 * (80 + 8) / 2, -142)
    c["Pallet"] = center_of(c["EscapeWheel"], 33.0, 190)
    c["Balance"] = center_of(c["Pallet"], 48.0, 205)
    return c


C = layout()


def ring(r0, r1, z0, z1):
    return [(r0, z0), (r1, z0), (r1, z1), (r0, z1)]


def spokes(p, z0, z1, n, r0, r1, w0, w1, name="抜き窓", phase=0.0):
    seed = p.cut("z", z0 - 1, z1 + 1, name, sector(r0, r1, phase, phase + 360 / n, w0, w1))
    p.circular(seed, "z", n, name + "の配列")


def arbor(p, z0, z1, r=4.0):
    """両端に細いほぞのある軸。"""
    p.revolve(
        "z",
        [(0, z0), (1.8, z0), (1.8, z0 + 7), (r, z0 + 9), (r, z1 - 9), (1.8, z1 - 7), (1.8, z1), (0, z1)],
        "軸",
        "steel",
    )


def wheel(api, name, n_spoke, z_low=-30, z_high=28):
    z, m, zp, mp, h, hp = TRAIN[name]
    p, r = Part(api, name, COLORS), m * z / 2
    p.extrude("z", h, h + THICK, f"歯車（{z} 歯）", "gold", gear_outline(z, m))
    spokes(p, h, h + THICK, n_spoke, 13, r - 9, 2.6, 2.0)
    p.extrude("z", h - 1, h + THICK + 1, "ボス", "gold", circle(0, 0, 10))
    p.extrude("z", hp - 1, hp + THICK + 2, f"かな（{zp} 歯）", "steel", gear_outline(zp, mp, add=0.9))
    arbor(p, z_low, z_high)
    return p


def barrel(api):
    p = Part(api, "Barrel", COLORS)
    z, m, *_ = TRAIN["Barrel"]
    r = m * z / 2
    p.extrude("z", -14, -14 + THICK, f"香箱の歯車（{z} 歯）", "gold", gear_outline(z, m))
    p.revolve("z", [(0, -14), (r - 7, -14), (r - 7, 4), (r - 10, 4), (r - 10, -9), (0, -9)], "香箱", "gold")
    # ぜんまい: 半円をつないだ渦巻き
    p.sweep(("z", -2.5, spiral(16, r - 13, 8)), ("y", 0, rect(16 - 1.0, -8, 16 + 1.0, 3)), "ぜんまい", "spring")
    p.revolve("z", [(0, -30), (6, -30), (6, -9), (14, -9), (14, 10), (6, 10), (6, 28), (0, 28)], "香箱真", "steel")
    return p


def spiral(r0, r1, turns):
    """半径 r0 から r1 まで、半円をつないで巻く線。(r0, 0) から始まり +Y へ進む。"""
    n = turns * 2
    step = (r1 - r0) / n
    items, x, s = [(r0, 0.0)], r0, 1
    for k in range(n):
        d = r0 * 2 + step * (2 * k + 1)  # 半円の直径
        to = x - s * d
        mid = ((x + to) / 2, s * d / 2)
        items.append(via(mid, (to, 0.0)))
        x, s = to, -s
    return path(*items)


def escape_wheel(api):
    """ガンギ車（15 歯）。かなは 4 番車とかみ合う。"""
    p, n, R = Part(api, "EscapeWheel", COLORS), 15, 27.0
    items = []
    for k in range(n):
        a = 360 / n * k
        items += [polar(19, a), polar(R - 1.5, a + 7.5), polar(R, a + 13), polar(R - 2.5, a + 13.5), polar(20.5, a + 9)]
        items += (
            [via(polar(18.6, a + 16), polar(19, a + 24))] if k < n - 1 else [via(polar(18.6, a + 16), polar(19, 360))]
        )
    p.extrude("z", -6, -2, "ガンギ車（15 歯）", "steel", chain(*items[:-1], via(polar(18.6, 352), polar(19, 0))))
    spokes(p, -6, -2, 4, 6.5, 15.5, 1.5, 1.3)
    p.extrude("z", 11.6, 18.4, "ガンギかな（8 歯）", "steel", gear_outline(8, 1.18, add=0.9))
    arbor(p, -30, 28, 2.8)
    return p


def pallet(api):
    """アンクル。原点 = 軸、+X = ガンギ車の側、-X = テンプの側。"""
    p = Part(api, "Pallet", COLORS)
    arm = chain(
        (4, 6), via((14, 20), (20, 25)), (26, 21), via((15, 9), (12, 0)), via((15, -9), (26, -21)), (20, -25),
        via((14, -20), (4, -6)), (-24, -2.2), (-34, -6), (-38, -5), (-33, -1.6), (-33, 1.6), (-38, 5), (-34, 6), (-24, 2.2),
    )  # fmt: skip
    p.extrude("z", -7, -2, "アンクル", "steel", arm)
    p.extrude("z", -7, -2, "ボス", "steel", circle(0, 0, 7))
    for s in (-1, 1):
        p.extrude("z", -8, -1, f"つめ石 {s}", "ruby", poly((19, s * 23), (23, s * 25), (27.5, s * 17), (23.5, s * 15)))
    arbor(p, -30, 5, 2.4)
    return p


R_BAL = 47.0


def balance(api):
    """テンプ: 輪・腕・調整ねじ・ひげぜんまい・振り座。"""
    p = Part(api, "Balance", COLORS)
    p.revolve("z", ring(R_BAL - 6, R_BAL, 13, 20), "テンワ", "gold")
    p.extrude("z", 14.5, 18.5, "腕", "gold", rect(-R_BAL + 4, -3, R_BAL - 4, 3))
    p.extrude("z", 13, 20, "ボス", "gold", circle(0, 0, 8))
    for k in range(16):
        if k % 8 == 0:
            continue
        a = 360 / 16 * k
        u, v = polar(1, a), polar(1, a + 90)
        at = lambda d, w, u=u, v=v: (u[0] * d + v[0] * w, u[1] * d + v[1] * w)
        p.extrude(
            "z",
            14,
            19,
            f"調整ねじ {k}",
            "rose",
            poly(at(R_BAL - 1, -2.4), at(R_BAL + 5, -2.4), at(R_BAL + 5, 2.4), at(R_BAL - 1, 2.4)),
        )
    p.revolve(
        "z", [(0, -30), (1.6, -30), (1.6, -20), (3, -18), (3, 30), (1.6, 32), (1.6, 38), (0, 38)], "天真", "steel"
    )
    p.extrude("z", -8, -4, "振り座", "steel", circle(0, 0, 11))
    p.extrude("z", -8, 0, "振り石", "ruby", circle(8, 0, 1.6))
    p.extrude("z", 21, 28, "ひげ玉", "steel", circle(0, 0, 6))
    p.sweep(("z", 25, spiral(5, 30, 11)), ("y", 0, rect(5 - 0.4, 23.2, 5 + 0.4, 26.8)), "ひげぜんまい", "spring")
    return p


def jewel_seat(p, at, z0, z1, d=8.0, name=""):
    """赤い石と金の座（シャトン）。z1 側が見える面。"""
    p.extrude("z", z0, z1 + 0.6, f"シャトン {name}", "gold", circle(*at, d + 3.5))
    p.revolve(
        "z",
        [(1.9, z0 - 0.4), (d, z0 - 0.4), (d, z1 + 1.2), (5.5, z1 + 1.2), via((3, z1 + 0.4), (1.9, z1 - 1.5))],
        f"受け石 {name}",
        "ruby",
        center=at,
    )


def plate(api):
    """地板。輪列が透けて見えるように大きく抜く。"""
    p = Part(api, "MainPlate", COLORS)
    p.revolve("z", ring(0, R_PLATE, -38, -28), "地板", "plate")
    p.revolve("z", ring(R_PLATE - 16, R_PLATE, -28, -16), "縁の壁", "plate")
    comb = [(20, -20)]  # 同心円の飾り溝（ギョーシェ）
    for r in range(20, 156, 4):
        comb += [(r, -28), (r + 2, -28.7)]
    p.revolve("z", [*comb, (156, -28), (156, -20)], "飾り溝", "plate", op="cut")
    windows = [
        ("香箱の窓", "Barrel", 48, 6),
        ("2 番車の窓", "CenterWheel", 26, 4),
        ("3 番車の窓", "ThirdWheel", 34, 5),
        ("テンプの窓", "Balance", 40, 4),
    ]
    for name, who, r, n in windows:
        cuts = [sector(17, r, 360 / n * k + 12, 360 / n * (k + 1) + 12, 4, 4)[1] for k in range(n)]
        p.cut("z", -40, -27, name, *(chain(*(shift(i, C[who]) for i in items)) for items in cuts))
    for name in ("Barrel", "CenterWheel", "ThirdWheel", "FourthWheel", "EscapeWheel", "Pallet", "Balance"):
        jewel_seat(p, C[name], -39, -28, 7 if name not in ("Barrel",) else 9, name)
    p.fillet(1.5, any_of(ring_edge("z", -38, R_PLATE), ring_edge("z", -16, R_PLATE)), "縁の丸み", "plate")
    return p


def shift(item, d):
    if item[0] == "via":
        return via(shift(item[1], d), shift(item[2], d))
    return (item[0] + d[0], item[1] + d[1])


def screw(p, at, z, r=6.5, name="", slot_deg=30.0):
    """青焼きのねじ。"""
    p.revolve(
        "z",
        [(0, z - 4), (r, z - 4), (r, z + 2.2), (r - 1.2, z + 3.4), (0, z + 3.4)],
        f"青ねじ {name}",
        "blue",
        center=at,
    )
    u, v = polar(1, slot_deg), polar(1, slot_deg + 90)
    q = lambda a, b: (at[0] + u[0] * a + v[0] * b, at[1] + u[1] * a + v[1] * b)
    p.cut("z", z + 1.6, z + 4, f"すりわり {name}", poly(q(-r - 1, -0.9), q(r + 1, -0.9), q(r + 1, 0.9), q(-r - 1, 0.9)))


def limb(a, b, ra, rb):
    """2 つの円をなめらかに結ぶ、中ほどの細い腕の輪郭。"""
    a, b = np.array(a, float), np.array(b, float)
    d = b - a
    L = float(np.linalg.norm(d))
    u, n = d / L, np.array([-d[1], d[0]]) / L
    P = lambda t, w: tuple((a + u * t + n * w).tolist())
    w = 0.55 * min(ra, rb)
    return chain(P(0, ra * 0.8), via(P(L / 2, w), P(L, rb * 0.8)), P(L, -rb * 0.8), via(P(L / 2, -w), P(0, -ra * 0.8)))


def bridge(api, name, z0, z1, nodes, links, feet):
    """透かし彫りの受け。nodes = {名前: (位置, 半径)}、links = 結ぶ組、feet = 足とねじの位置。"""
    p = Part(api, name, COLORS)
    for n, (at, r) in nodes.items():
        p.extrude("z", z0, z1, f"受け {n}", "bridge", circle(*at, r))
    for a, b in links:
        p.extrude("z", z0, z1, f"腕 {a}-{b}", "bridge", limb(nodes[a][0], nodes[b][0], nodes[a][1], nodes[b][1]))
    p.chamfer(1.0, flat("z", z1), "面取り（鏡面）", "steel")
    for i, f in enumerate(feet):
        at, r = nodes[f]
        p.extrude("z", -28, z0, f"足 {f}", "bridge", circle(*at, r - 3))
        screw(p, at, z1 + 1, r=min(7.5, r - 4), name=f, slot_deg=25 + 50 * i)
    for n in nodes:
        if n not in feet:
            jewel_seat(p, nodes[n][0], z0 - 0.5, z1, 6.5 if nodes[n][1] < 20 else 9, n)
    return p


def rim(deg, r=148.0):
    return polar(r, deg)


def bridges(api):
    train = bridge(
        api, "TrainBridge", 19, 27,
        {
            "2番": (C["CenterWheel"], 19), "3番": (C["ThirdWheel"], 16), "4番": (C["FourthWheel"], 16),
            "ガンギ": (C["EscapeWheel"], 15), "足A": (rim(28), 14), "足B": (rim(-24), 14), "足C": (rim(-66), 14),
        },
        [("2番", "3番"), ("3番", "足A"), ("3番", "4番"), ("4番", "足B"), ("4番", "ガンギ"), ("ガンギ", "足C"), ("2番", "ガンギ")],
        ["足A", "足B", "足C"],
    )  # fmt: skip
    barrel_b = bridge(
        api, "BarrelBridge", 19, 27,
        {"香箱": (C["Barrel"], 24), "足D": (rim(84), 15), "足E": (rim(172), 15), "足F": (rim(128, 152), 13)},
        [("香箱", "足D"), ("香箱", "足E"), ("香箱", "足F")],
        ["足D", "足E", "足F"],
    )  # fmt: skip
    cock = bridge(
        api, "BalanceCock", 30, 38,
        {"天真": (C["Balance"], 17), "足G": (rim(math.degrees(math.atan2(C["Balance"][1], C["Balance"][0])), 152), 15)},
        [("天真", "足G")], ["足G"],
    )  # fmt: skip
    # アンクルの受け（低い位置）
    a = C["Pallet"]
    p = bridge(
        api, "PalletBridge", 0, 4,
        {"アンクル": (a, 10), "足I": (center_of(a, 30, -72), 9)}, [("アンクル", "足I")], ["足I"],
    )  # fmt: skip
    return [train, barrel_b, cock, p]


def dial(api):
    """文字盤の輪: 白い輪、金の時の印、分の目盛り。"""
    p = Part(api, "Dial", COLORS)
    p.revolve("z", [(134, 40), (R_PLATE, 40), (R_PLATE, 44), (134, 44)], "白い輪", "white")
    p.revolve("z", [(131, 39), (135, 39), (135, 46), (131, 46)], "内側の縁", "gold")
    p.revolve("z", [(R_PLATE - 2, 39), (R_PLATE + 3, 39), (R_PLATE + 3, 46), (R_PLATE - 2, 46)], "外側の縁", "gold")
    minute = p.extrude("z", 43, 44.6, "分の目盛り", "black", rect(-0.6, 162, 0.6, 168))
    p.circular(minute, "z", 60, "分の目盛りの配列")
    hour = p.extrude(
        "z",
        43,
        47,
        "時の印",
        "blue",
        chain((-3, 140), (-4.6, 158), via((0, 161.5), (4.6, 158)), (3, 140), via((0, 138.5), (-3, 140))),
    )
    p.circular(hour, "z", 12, "時の印の配列")
    p.extrude("z", 43, 47.4, "12 時の印", "ruby", circle(0, 165.2, 2.6))
    for k in range(4):  # 地板から文字盤を支える柱
        p.extrude("z", -28, 40, f"柱 {k}", "gold", circle(*polar(163, 45 + 90 * k + (6 if k == 0 else 0)), 4))
    return p


def hands(api):
    out = []
    for name, L, w, z in (("HourHand", 92, 7, 47), ("MinuteHand", 146, 5, 51)):
        p = Part(api, name, COLORS)
        y = L * 0.62
        p.extrude(
            "z",
            z,
            z + 2.2,
            "針",
            "blue",
            chain(
                (-w * 0.45, 0),
                (-w * 0.32, y - 12),
                via((-w * 0.8, y - 4), (-w * 1.25, y + 4)),
                (0, L),
                (w * 1.25, y + 4),
                via((w * 0.8, y - 4), (w * 0.32, y - 12)),
                (w * 0.45, 0),
            ),
        )
        p.extrude("z", z, z + 2.2, "飾りの輪", "blue", circle(0, y - 4, w * 1.35))
        p.cut("z", z - 1, z + 4, "輪の穴", circle(0, y - 4, w * 0.78))
        p.extrude(
            "z",
            z,
            z + 2.2,
            "おもり",
            "blue",
            poly((-w * 0.45, 2), (-w * 0.7, -L * 0.2), (w * 0.7, -L * 0.2), (w * 0.45, 2)),
        )
        p.extrude("z", z - 1, z + 3, "はかま", "blue", circle(0, 0, 10 - (z - 47) * 0.5))
        out.append(p)
    p = Part(api, "Cannon", COLORS)
    p.revolve("z", [(0, 26), (5.5, 26), (5.5, 54), (4, 56), (0, 56)], "筒かな", "gold")
    return [*out, p]


def small_seconds(api):
    """4 番車の軸の秒針と、小さな秒の輪。原点 = 4 番車の軸。"""
    p = Part(api, "Seconds", COLORS)
    p.revolve("z", ring(27, 35, 31, 33.5), "秒の輪", "white")
    p.revolve("z", ring(34, 36.5, 30.5, 34.5), "秒の輪の縁", "gold")
    t = p.extrude("z", 33, 34, "秒の目盛り", "black", rect(-0.45, 29, 0.45, 33))
    p.circular(t, "z", 12, "秒の目盛りの配列")
    p.extrude("z", 28, 31, "支え", "gold", rect(-36, -1.6, 36, 1.6))
    p.revolve("z", [(0, 26), (2.4, 26), (2.4, 38), (0, 38)], "秒針の軸", "steel")
    p.extrude("z", 35.5, 37, "秒針", "blue", poly((-0.9, -11), (0.9, -11), (0.5, 30), (-0.5, 30)))
    p.extrude("z", 35.2, 37.6, "秒針のはかま", "blue", circle(0, 0, 4))
    return p


def case(api):
    p = Part(api, "Case", COLORS)
    # 胴: 丸みのある輪。裏も表もガラス
    p.revolve(
        "z",
        [
            (R_PLATE + 1, -40), (R_PLATE + 1, 50), (R_PLATE - 3, 54), (R_PLATE - 3, 66), (R_PLATE + 3, 70),
            via((R_PLATE + 13, 64), (R_PLATE + 14, 50)), (R_PLATE + 12, 46), via((R_PLATE + 24, 5), (R_PLATE + 12, -36)),
            (R_PLATE + 14, -40), via((R_PLATE + 13, -54), (R_PLATE + 3, -60)), (R_PLATE - 6, -56), (R_PLATE - 6, -44),
        ],
        "胴", "case",
    )  # fmt: skip
    p.revolve(
        "y", [(0, 186), (15, 186), (13, 200), (17, 204), (17, 210), (11, 214), (0, 214)], "首", "case", center=(0, 5)
    )
    p.revolve("y", [(0, 212), (8, 212), (8, 220), (0, 220)], "巻真", "steel", center=(0, 5))
    p.revolve(
        "y",
        [
            (0, 219),
            (19, 219),
            (22, 222),
            (22, 238),
            (18, 242),
            via((9, 246), (0, 247)),
        ],
        "竜頭",
        "case",
        center=(0, 5),
    )
    p.cut("y", 218, 243, "竜頭のローレット", circle(23.2, 5, 2.4))
    for k in range(1, 20):
        q = polar(23.2, 360 / 20 * k, (0, 5))
        p.cut("y", 218, 243, f"竜頭のローレット {k + 1}", circle(*q, 2.4))
    return p


def bow(api):
    """首に付く、つり環。"""
    p = Part(api, "Bow", COLORS)
    p.revolve("x", [(0, -35), (4.5, -35), (4.5, 35), (0, 35)], "軸", "steel", center=(208, 5))
    p.sweep(
        ("z", 5, path((-31, 203), (-31, 240), via((0, 271), (31, 240)), (31, 203))),
        ("y", 203, circle(-31, 5, 5)),
        "つり環",
        "case",
    )
    return p


def glass(api):
    p = Part(api, "Crystal", COLORS)
    R = R_PLATE - 3.5
    p.revolve(
        "z", [(0, 76), via((R * 0.6, 73), (R, 62)), (R, 58), via((R * 0.6, 69), (0, 72))], "風防ガラス", "#eef6fb"
    )
    return p


def assemble(api, P, full=True):
    a = Asm(api, "Watch_asm" if full else "Watch_movement")
    base = a.place(P["MainPlate"])
    ang = {"CenterWheel": 0.0}
    ang["Barrel"] = mesh_angle(C["CenterWheel"], C["Barrel"], 12, 96, 0)
    ang["ThirdWheel"] = mesh_angle(C["CenterWheel"], C["ThirdWheel"], 80, 10, 0)
    ang["FourthWheel"] = mesh_angle(C["ThirdWheel"], C["FourthWheel"], 75, 10, ang["ThirdWheel"])
    ang["EscapeWheel"] = mesh_angle(C["FourthWheel"], C["EscapeWheel"], 80, 8, ang["FourthWheel"])
    toward = lambda p, q: math.degrees(math.atan2(C[q][1] - C[p][1], C[q][0] - C[p][0]))
    ang["Pallet"] = toward("Pallet", "EscapeWheel") - 3
    ang["Balance"] = toward("Balance", "Pallet")
    for n, deg in ang.items():
        cid = a.place(P[n], (*C[n], 0), turn("z", deg), fixed=False)
        a.mate("coincident", (base, "Front"), (cid, "Front"), aligned=True)
        d = {"Barrel": 9, "CenterWheel": 7}.get(n, 7)
        shaft = {"Barrel": 6, "EscapeWheel": 2.8, "Pallet": 2.4, "Balance": 3}.get(n, 4.0)
        a.mate("concentric", (base, P["MainPlate"].cylinder(d, (*C[n], 0))), (cid, P[n].cylinder(shaft)))
    for n in ("TrainBridge", "BarrelBridge", "BalanceCock", "PalletBridge"):
        a.place(P[n])
    if full:
        for n in ("Dial", "Cannon", "Case", "Bow", "Crystal"):
            a.place(P[n])
        a.place(P["Seconds"], (*C["FourthWheel"], 0))
        a.place(P["HourHand"], rotation=turn("z", -(10 + 9 / 60) * 30))  # 10 時 9 分
        a.place(P["MinuteHand"], rotation=turn("z", -9 * 6))
    a.report()
    return a


def main():
    api = new_api()
    wheels = [(wheel, name, 5) for name in ("CenterWheel", "ThirdWheel", "FourthWheel")]
    P = make_parts(api, HERE, [
        plate, barrel, *wheels, escape_wheel, pallet, balance, bridges, dial, hands, small_seconds, case, bow, glass,
    ])  # fmt: skip
    save(api, HERE, {"Watch_movement": assemble(api, P, False), "Watch_asm": assemble(api, P)})


if __name__ == "__main__":
    main()
