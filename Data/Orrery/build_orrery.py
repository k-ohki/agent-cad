"""真鍮の太陽系儀（オーラリー）を作る。

    python Data/Orrery/build_orrery.py

Y = 上。惑星ごとに「歯車・筒・腕・惑星」が 1 つの部品で、柱のまわりに合致で回せる。歯車は横の軸の歯車とかみ合い、
1 組ごとの歯数の比で、内側の惑星ほど速く回る（本物の周期の比ではなく、見た目のための比）。大きさと距離も実物の比ではない。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "brass": "#d8a848",
    "dark": "#9c7433",
    "steel": "#cfd4db",
    "wood": "#5a3019",
    "sun": "#ffb627",
    "navy": "#1c2c4e",
    "grey": "#9a948c",
    "venus": "#e3b778",
    "sea": "#2f6fb5",
    "land": "#4f8f4a",
    "moon": "#d9d9d6",
    "mars": "#c2512d",
    "jup": "#d9b48a",
    "band": "#a0633d",
    "sat": "#e2c98f",
    "uranus": "#8fd0d4",
    "neptune": "#3553c4",
    "red": "#b5372a",
}
SKY = 330.0  # 太陽と惑星の高さ
M = 1.5  # 歯車のモジュール
TEETH = 104  # 組になる 2 つの歯数の和
SIDE = M * TEETH / 2  # 横の軸までの距離
SIDE_DEG = 150.0  # 横の軸の向き（XZ 面の角度）
# 名前: (軌道の半径, 惑星の半径, 歯数, 腕の角度)
PLANETS = {
    "Mercury": (46, 6, 28, 200),
    "Venus": (68, 9, 34, 320),
    "Earth": (97, 10, 40, 75),
    "Mars": (128, 8, 46, 165),
    "Jupiter": (168, 23, 58, 25),
    "Saturn": (212, 18, 64, 290),
    "Uranus": (246, 13, 70, 115),
    "Neptune": (276, 13, 76, 225),
}
ORDER = list(PLANETS)
gear_y = lambda k: 176.0 - 11 * k  # 内側の惑星ほど上の歯車
arm_y = lambda k: 262.0 - 9 * k
SHAFT = polar(SIDE, SIDE_DEG)


def torus(R, h, r):
    return [(R - r, h), via((R, h + r), (R + r, h)), via((R, h - r), (R - r, h))]


def bead(y, r, w):
    """軸を飾る、ふくらんだ輪の断面。"""
    return [(0, y - w), (r * 0.8, y - w), via((r, y), (r * 0.8, y + w)), (0, y + w)]


def spoked_gear(p, z, y, name, n=6, color="brass"):
    r = M * z / 2
    p.extrude("y", y, y + 5, f"{name}（{z} 歯）", color, gear_outline(z, M))
    if r > 24:
        cuts = [sector(11, r - 6, 360 / n * k, 360 / n * (k + 1), 2.2, 1.6) for k in range(n)]
        p.cut("y", y - 1, y + 6, f"{name}の抜き窓", *cuts)


def base(api):
    p = Part(api, "Base", COLORS)
    p.revolve(
        "y",
        [
            (0, 14), (150, 14), via((158, 20), (156, 30)), (148, 34), via((143, 42), (134, 45)), (130, 50),
            (130, 58), via((127, 64), (120, 66)), (0, 66),
        ],
        "ろくろ引きの台", "wood",
    )  # fmt: skip
    p.revolve("y", [(100, 60), (116, 60), (116, 68), (100, 68)], "暦の輪", "brass")
    tick = p.extrude("y", 67, 69, "暦の目盛り", "navy", rect(109, -0.5, 114.5, 0.5))
    p.circular(tick, "y", 72, "暦の目盛りの配列")
    month = p.extrude("y", 67, 69.6, "月の印", "red", circle(105, 0, 2.4))
    p.circular(month, "y", 12, "月の印の配列")
    p.revolve("y", [(0, 60), (92, 60), (92, 67.4), (0, 67.4)], "濃紺の円板", "navy")
    star = p.extrude(
        "y", 67, 68.2, "星", "brass", poly(*(polar(3.4 if i % 2 == 0 else 1.2, 45 * i, (78, 0)) for i in range(8)))
    )
    p.circular(star, "y", 16, "星の配列")
    foot = p.revolve(
        "y", [(0, 0), (9, 0), via((15, 7), (9, 14)), (6, 16), (0, 16)], "玉の足", "brass", center=polar(118, 45)
    )
    p.circular(foot, "y", 4, "玉の足の配列")
    # 手回しのハンドル（正面）
    p.revolve("z", [(0, 120), (5, 120), (5, 176), (0, 176)], "ハンドルの軸", "steel", center=(0, 38))
    p.revolve(
        "z", [(0, 140), (13, 140), (13, 158), via((9, 161), (5, 161)), (0, 161)], "軸の座", "brass", center=(0, 38)
    )
    p.extrude("z", 170, 175, "ハンドルの腕", "brass", slot((0, 38), (34, 52), 5))
    p.revolve(
        "z",
        [(0, 172), (3, 172), (3, 178), (6, 181), via((9, 194), (5, 205)), (0, 207)],
        "握り",
        "wood",
        center=(34, 52),
    )
    return p


def frame(api):
    """黄道の輪と、それを支える 4 本の弓形の腕。"""
    p, R = Part(api, "Frame", COLORS), 318.0
    p.revolve("y", [(R - 9, SKY - 5), (R + 9, SKY - 5), (R + 9, SKY + 5), (R - 9, SKY + 5)], "黄道の輪", "brass")
    p.revolve("y", torus(R + 9, SKY, 3.4), "輪の玉縁", "dark")
    p.revolve("y", [(R - 6, SKY + 4), (R + 6, SKY + 4), (R + 6, SKY + 5.6), (R - 6, SKY + 5.6)], "目盛りの帯", "navy")
    tick = p.extrude("y", SKY + 5, SKY + 6.4, "度の目盛り", "brass", rect(R - 5, -0.6, R + 1, 0.6))
    p.circular(tick, "y", 120, "度の目盛りの配列")
    sign = p.extrude("y", SKY - 7, SKY + 8.5, "十二宮の印", "brass", circle(R, 0, 11))
    p.circular(sign, "y", 12, "十二宮の印の配列")
    gem = p.revolve(
        "y", [(0, SKY + 8), (6, SKY + 8), via((4, SKY + 11), (0, SKY + 12))], "十二宮の石", "red", center=(R, 0)
    )
    p.circular(gem, "y", 12, "十二宮の石の配列")
    arm = p.sweep(
        ("z", 0, path((120, 40), (178, 40), via((178 + 140 * math.sqrt(0.5), 180 - 140 * math.sqrt(0.5)), (R, 180)), (R, SKY - 4))),
        ("x", 120, circle(40, 0, 6)),
        "弓形の腕", "brass",
    )  # fmt: skip
    p.circular(arm, "y", 4, "腕の配列")
    for y in (180, 300):
        k = p.revolve(
            "y", [(0, y - 7), (7, y - 7), via((11, y), (7, y + 7)), (0, y + 7)], f"腕の節 {y}", "dark", center=(R, 0)
        )
        p.circular(k, "y", 4, f"腕の節の配列 {y}")
    return p


def column(api):
    p = Part(api, "Column", COLORS)
    p.revolve(
        "y",
        [(0, 60), (34, 60), (34, 70), via((22, 74), (17, 84)), (17, 86), via((21, 89), (17, 92)), (11, 94), (6, 96), (6, 268), (0, 268)],
        "柱", "brass",
    )  # fmt: skip
    p.revolve("y", bead(272, 11, 4), "柱の頭", "dark")
    p.revolve("y", [(0, 274), (4, 274), (4, SKY - 24), (0, SKY - 24)], "太陽の柱", "steel")
    p.revolve("y", None, "太陽", "sun", ball=(SKY, 28))
    ray = p.extrude("y", SKY - 1.2, SKY + 1.2, "光の輪", "brass", poly((26, -3), (38, 0), (26, 3)))
    p.circular(ray, "y", 24, "光の輪の配列")
    # 横の軸を支える板
    for y in (92, 184):
        p.extrude("y", y, y + 4, f"軸受の板 {y}", "dark", slot((0, 0), SHAFT, 11))
    return p


def countershaft(api):
    p = Part(api, "Countershaft", COLORS)
    p.revolve("y", [(0, 68), (4, 68), (4, 196), (0, 196)], "横の軸", "steel", center=SHAFT)
    p.revolve("y", bead(196, 8, 5), "軸の頭", "dark", center=SHAFT)
    p.revolve("y", bead(74, 12, 6), "軸の足", "dark", center=SHAFT)
    return p


def drive(api, name):
    """惑星の歯車とかみ合う、横の軸の歯車。"""
    p, y, z = Part(api, f"Drive_{name}", COLORS), gear_y(ORDER.index(name)), TEETH - PLANETS[name][2]
    spoked_gear(p, z, y, f"{name} の相手", color="dark")
    p.revolve("y", [(4, y - 1.5), (9, y - 1.5), (9, y + 6.5), (4, y + 6.5)], "ボス", "dark")
    return p


def planet(api, name):
    """惑星 1 つ分: 歯車・筒・腕・おもり・惑星。腕は +X。"""
    k = ORDER.index(name)
    R, r, z, _ = PLANETS[name]
    p, y, top = Part(api, name, COLORS), arm_y(k), SKY - r
    spoked_gear(p, z, gear_y(k), "歯車")
    p.revolve(
        "y",
        [(6.2, gear_y(k) - 1.5), (13, gear_y(k) - 1.5), (13, gear_y(k) + 6.5), (6.2, gear_y(k) + 6.5)],
        "歯車の座",
        "brass",
    )
    p.revolve("y", [(6.2, y), (13, y), via((14.5, y + 3.7), (13, y + 7.4)), (6.2, y + 7.4)], "腕の座", "brass")
    mid = y + 3.7
    p.sweep(
        (
            "z",
            0,
            path(
                (10, mid),
                (R - 14, mid),
                via((R - 14 + 14 * math.sqrt(0.5), mid + 14 - 14 * math.sqrt(0.5)), (R, mid + 14)),
                (R, top + 1),
            ),
        ),
        ("x", 10, circle(mid, 0, 2.1)),
        "腕",
        "brass",
    )
    p.revolve("x", [(0, -34), (1.8, -34), (1.8, -10), (0, -10)], "おもりの腕", "brass", center=(mid, 0))
    p.revolve("x", [(0, -45), (3, -44), via((6, -38), (3, -32)), (0, -31)], "おもり", "dark", center=(mid, 0))
    p.revolve(
        "y",
        [(0, top - 8), (3.4, top - 8), via((5, top - 5), (3.4, top - 2)), (2.6, top + 1.5), (0, top + 1.5)],
        "惑星の受け",
        "dark",
        center=(R, 0),
    )
    at = (R, 0)
    skin = {
        "Mercury": "grey",
        "Venus": "venus",
        "Earth": "sea",
        "Mars": "mars",
        "Jupiter": "jup",
        "Saturn": "sat",
        "Uranus": "uranus",
        "Neptune": "neptune",
    }
    p.revolve("y", None, name, skin[name], center=at, ball=(SKY, r))

    def band(a0, a1, color, label, e=0.18):
        """緯度 a0..a1 の帯（球よりわずかに大きい）。"""
        q = lambda a, rr=r + e: (rr * math.cos(math.radians(a)), SKY + rr * math.sin(math.radians(a)))
        inner = lambda a: q(a, r * 0.8)
        p.revolve("y", [inner(a0), q(a0), via(q((a0 + a1) / 2), q(a1)), inner(a1)], label, color, center=at)

    if name == "Jupiter":
        for i, (a0, a1) in enumerate(((-52, -42), (-30, -14), (6, 20), (32, 38), (54, 62))):
            band(a0, a1, "band", f"しま {i + 1}")
        a = polar(r - 1.2, -20)
        p.revolve(
            "z",
            [
                (0, 0),
                (4, 0),
                (4, 22.7 * math.cos(math.radians(20)) + 0.6),
                (0, 22.7 * math.cos(math.radians(20)) + 1.4),
            ],
            "大赤斑",
            "red",
            center=(R, SKY + a[1]),
        )
    if name == "Mars":
        band(74, 89, "moon", "極冠")
    if name == "Earth":
        band(76, 89, "moon", "北極")
        # 月: 地球のまわりの輪と小さな腕
        p.revolve("y", torus(19, SKY - 13, 0.9), "月の軌道の輪", "steel", center=at)
        p.extrude("y", SKY - 13.8, SKY - 12.2, "月の輪の支え", "steel", rect(R - 19, -0.8, R + 19, 0.8))
        p.revolve(
            "y", [(0, SKY - 13), (0.9, SKY - 13), (0.9, SKY - 2), (0, SKY - 2)], "月の柱", "steel", center=(R + 19, 0)
        )
        p.revolve("y", None, "月", "moon", center=(R + 19, 0), ball=(SKY, 3.4))
    if name == "Saturn":
        for r0, r1, c in ((23.5, 28, "band"), (28.6, 35, "sat"), (35.8, 38.5, "band")):
            p.revolve(
                "y", [(r0, SKY - 0.5), (r1, SKY - 0.5), (r1, SKY + 0.5), (r0, SKY + 0.5)], f"輪 {r0:g}", c, center=at
            )
        for s in (-1, 1):
            p.extrude(
                "y",
                SKY - 0.3,
                SKY + 0.3,
                f"輪の支え {s}",
                "steel",
                rect(R + min(s * 17, s * 36), -0.5, R + max(s * 17, s * 36), 0.5),
            )
    if name in ("Uranus", "Neptune"):
        band(20, 26, "steel", "緯度の線", 0.12)
    return p


def assemble(api, P):
    a = Asm(api, "Orrery_asm")
    a.place(P["Base"])
    a.place(P["Frame"], rotation=turn("y", 45))
    column_id = a.place(P["Column"])
    shaft = a.place(P["Countershaft"])
    for name, (_, _, z, deg) in PLANETS.items():
        cid = a.place(P[name], rotation=turn("y", -deg), fixed=False)
        a.mate("coincident", (column_id, "Top"), (cid, "Top"), aligned=True)
        a.mate("concentric", (column_id, P["Column"].cylinder(6)), (cid, P[name].cylinder(6.2)))
        side, own = P[f"Drive_{name}"], mesh_angle((0, 0), SHAFT, z, TEETH - z, deg)
        cid = a.place(side, (SHAFT[0], 0, SHAFT[1]), turn("y", -own), fixed=False)
        a.mate("coincident", (column_id, "Top"), (cid, "Top"), aligned=True)
        a.mate("concentric", (shaft, P["Countershaft"].cylinder(4)), (cid, side.cylinder(4)))
    a.report()
    return a


def main():
    api = new_api()
    P = make_parts(api, HERE, [base, frame, column, countershaft, *((f, n) for f in (planet, drive) for n in ORDER)])
    save(api, HERE, {"Orrery_asm": assemble(api, P)})


if __name__ == "__main__":
    main()
