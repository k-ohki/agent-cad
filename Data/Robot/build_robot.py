"""等身大の人型ロボット（全高 約 1.6 m）を、歩いている姿勢で作る。

    python Data/Robot/build_robot.py

X = 左右（ロボットの左が +X）、Y = 高さ、Z = 前。手足のパートは上の関節の中心を原点に、下へ伸ばして作る。
関節は「同心 + 中心の面の一致」の合致で、1 つにつき回転の自由度が 1 つ残る（「動かしてみる」で曲げられる）。骨盤だけ固定。
姿勢は POSE の角度から計算する。後ろ足のつま先が前足の裏と同じ床に着くように、足首の角度は解いて決める。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "shell": "#eceff2", "dark": "#24282e", "metal": "#b4bcc6", "chrome": "#e6e9ee", "accent": "#f0701c", "visor": "#0b0d10",
    "glow": "#5de6ff", "rubber": "#1b1d20", "grey": "#6d7681",
}  # fmt: skip

THIGH, SHIN, ANKLE = 380.0, 380.0, 82.0  # 股 → ひざ → 足首 → 足裏
UPPER, FORE = 275.0, 245.0  # 肩 → ひじ → 手首
HIP_X, WAIST, NECK = 92.0, 120.0, 432.0  # 股の左右の位置、骨盤 → 腰の回転面、腰 → 首の付け根
SHOULDER = (222.0, 362.0)  # 腰の原点から見た肩の中心
TOE, TIP = 132.0, 206.0  # つま先の曲がり目・先端（足首から前へ）
# 姿勢（度）。+ = 前へ振り出す。すねと前腕は鉛直からの角度
POSE = dict(thigh_l=31, shin_l=-3, thigh_r=-11, shin_r=-44, arm_l=-30, fore_l=14, arm_r=27, fore_r=92, twist=-7, head=5)


def drum(p, r, half, y=0.0, name="関節", ring=True):
    """関節のモータ: 軸 = X の太い円柱。両側に金属のふたと色の輪。"""
    p.revolve(
        "x",
        [(0, -half), (r - 5, -half), (r, 5 - half), (r, half - 5), (r - 5, half), (0, half)],
        name,
        "dark",
        center=(y, 0),
    )
    for s, side in ((1, "左"), (-1, "右")):
        a = lambda h, s=s: s * (half + h)
        p.revolve(
            "x",
            [(0, a(-1)), (r * 0.72, a(-1)), (r * 0.72, a(2)), (r * 0.6, a(4)), (0, a(4))],
            f"{name}のふた（{side}）",
            "metal",
            center=(y, 0),
        )
        if ring:
            p.revolve(
                "x",
                [(r * 0.76, a(-3)), (r * 0.84, a(-3)), (r * 0.84, a(1.2)), (r * 0.76, a(1.2))],
                f"{name}の輪（{side}）",
                "accent",
                center=(y, 0),
            )
        bolt = [circle(q[0], q[1], r * 0.055) for q in ring_xy(r * 0.46, 6, 0, (y, 0))]
        lo, hi = sorted((a(3), a(5.5)))
        p.extrude("x", lo, hi, f"{name}のボルト（{side}）", "dark", *bolt)


def fork(p, y, top, r, inner, thick, name):
    """下の関節を両側からはさむ腕。y = 軸の高さ、top = 腕の上の端。"""
    for s, side in ((1, "左"), (-1, "右")):
        lo, hi = sorted((s * inner, s * (inner + thick)))
        p.extrude("x", lo, hi, f"{name}（{side}）", "grey", slot((y, 0), (top, 0), r))
        lo, hi = sorted((s * (inner + thick - 1), s * (inner + thick + 3)))
        p.extrude("x", lo, hi, f"{name}の軸受（{side}）", "chrome", circle(y, 0, r * 0.55))


# ------------------------------------------------------------ 胴と頭
def pelvis(api):
    """骨盤。原点 = 股の軸の中央。"""
    p = Part(api, "Pelvis", COLORS)
    p.extrude("x", -42, 42, "股のモータの軸", "metal", circle(0, 0, 30))
    p.extrude(
        "z",
        -62,
        62,
        "骨盤の外装",
        "shell",
        chain(
            (-40, -52),
            via((0, -74), (40, -52)),
            (40, 34),
            (118, 66),
            via((124, 84), (112, 96)),
            (-112, 96),
            via((-124, 84), (-118, 66)),
            (-40, 34),
        ),
    )
    p.fillet(9, any_of(flat("z", 62), flat("z", -62)), "外装の丸み", "shell")
    p.extrude("z", 56, 64.5, "前の飾り", "dark", chain((-20, -30), via((0, -42), (20, -30)), (20, 70), (-20, 70)))
    p.extrude("z", 62, 66, "前の光", "glow", slot((0, -18), (0, 26), 3))
    p.revolve("y", [(0, 92), (84, 92), (84, 104), (74, 108), (74, WAIST), (0, WAIST)], "腰の回転台", "dark")
    p.revolve("y", [(70, 109), (77, 109), (77, 113), (70, 113)], "回転台の輪", "accent")
    return p


def torso(api):
    """胸。原点 = 腰の回転面の中央。"""
    p = Part(api, "Torso", COLORS)
    chest = poly(
        (-84, 80),
        (84, 80),
        (128, 160),
        (154, 270),
        (152, 360),
        (104, 420),
        (-104, 420),
        (-152, 360),
        (-154, 270),
        (-128, 160),
    )
    p.extrude("z", -98, 98, "胸の外装", "shell", chest)
    p.fillet(42, along("z"), "胸の角の丸み", "shell")
    p.fillet(32, any_of(flat("z", 98), flat("z", -98)), "胸の丸み", "shell")
    prof, y = [(0, 0)], 0.0
    while y < 96:  # 腰の蛇腹
        prof += [(60, y), via((69, y + 6), (60, y + 12))]
        y += 12.0
    p.revolve("y", [*prof, (52, y), (52, y + 14), (0, y + 14)], "腰の蛇腹", "rubber")
    p.extrude("y", -0.5, 3, "回転台の相手", "metal", circle(0, 0, 74))
    p.extrude(
        "z",
        94,
        101,
        "胸の窓",
        "visor",
        chain((-62, 312), via((0, 326), (62, 312)), (44, 232), via((0, 214), (-44, 232))),
    )
    p.fillet(3, flat("z", 101), "窓の丸み", "visor")
    p.revolve("z", [(17, 100), (24, 100), (24, 103), (17, 103)], "胸の光の輪", "glow", center=(0, 270))
    p.revolve("z", [(0, 100), (9, 100), (9, 102.5), (0, 102.5)], "胸の光", "accent", center=(0, 270))
    p.extrude("z", -128, -92, "背中の電池", "dark", rect(-92, 150, 92, 372, 26))
    p.fillet(9, flat("z", -128), "電池の丸み", "dark")
    p.cut("z", -129, -121, "放熱の溝", *[slot((-58, h), (58, h), 4) for h in range(186, 345, 16)], color="grey")
    for s, side in ((1, "左"), (-1, "右")):
        lo, hi = sorted((s * 120, s * 161))
        p.extrude("x", lo, hi, f"肩の台（{side}）", "dark", circle(SHOULDER[1], 0, 46))
        lo, hi = sorted((s * 158, s * 164))
        p.revolve("x", [(40, lo), (50, lo), (50, hi), (40, hi)], f"肩の輪（{side}）", "accent", center=(SHOULDER[1], 0))
        p.extrude("x", *sorted((s * 150, s * 166)), f"肩の軸（{side}）", "metal", circle(SHOULDER[1], 0, 26))
    p.revolve("y", [(0, 410), (62, 410), (56, 424), (44, 428), (44, NECK), (0, NECK)], "首の台", "dark")
    return p


def head(api):
    """頭。原点 = 首の付け根。黒い面は、頭より少し大きい回転体の前だけを残したもの。"""
    p = Part(api, "Head", COLORS)
    skull = lambda e: [
        (0, 58 - e),
        via((52, 64 - e), (76 + e, 98)),
        via((92 + e, 150), (84 + e, 200)),
        via((58, 244 + e), (0, 256 + e)),
    ]
    p.revolve("y", [(80, 148), (95.2, 148), (95.2, 160), (80, 160)], "目", "glow")
    p.cut("y", 140, 170, "目の後ろ", rect(-110, -110, 110, 20), color="glow")
    p.cut("z", -100, 100, "目の間", rect(-22, 140, 22, 170), color="glow")
    for s, side in ((1, "左"), (-1, "右")):
        p.cut(
            "z",
            -100,
            100,
            f"目の外（{side}）",
            poly((s * 54, 140), (s * 110, 140), (s * 110, 170), (s * 54, 170)),
            color="glow",
        )
    p.revolve("y", skull(1.8), "面", "visor")
    p.cut(
        "x",
        -110,
        110,
        "面の後ろ",
        poly((40, 34), (92, 34), (214, 48), (270, 20), (270, -120), (40, -120)),
        color="visor",
    )
    p.revolve("y", skull(0), "頭", "shell")
    for s, side in ((1, "左"), (-1, "右")):
        a = lambda h, s=s: s * h
        p.revolve(
            "x",
            [(0, a(70)), (30, a(70)), (30, a(93)), (26, a(97)), (0, a(97))],
            f"耳（{side}）",
            "dark",
            center=(152, -8),
        )
        p.revolve(
            "x",
            [(17, a(95)), (22, a(95)), (22, a(98.5)), (17, a(98.5))],
            f"耳の輪（{side}）",
            "accent",
            center=(152, -8),
        )
    p.revolve(
        "y",
        [(0, 0), (40, 0), (40, 8), (33, 14), (33, 22), (36, 26), (33, 30), (36, 38), (33, 46), (33, 62), (0, 62)],
        "首",
        "rubber",
    )
    return p


# ------------------------------------------------------------ 脚
def thigh(api):
    p, k = Part(api, "Thigh", COLORS), -THIGH
    drum(p, 60, 46, name="股のモータ")
    p.revolve(
        "y",
        [(0, -36), (44, -40), via((70, -92), (72, -150)), via((68, -220), (52, -286)), (46, -300), (0, -300)],
        "ももの外装",
        "shell",
    )
    p.revolve("y", [(66, -152), (74, -152), (74, -156), (66, -156)], "外装の継ぎ目", "dark", op="cut")
    p.revolve("y", [(0, -298), (45, -298), (45, -310), (38, -316), (0, -316)], "ひざの首", "dark")
    fork(p, k, -290, 34, 39, 11, "ひざの腕")
    p.extrude("z", 40, 73.5, "前の飾り", "accent", slot((0, -188), (0, -236), 5))
    return p


def shin(api):
    p, k = Part(api, "Shin", COLORS), -SHIN
    drum(p, 43, 33, name="ひざのモータ", ring=False)
    p.revolve(
        "y",
        [(0, -26), (38, -30), via((57, -78), (60, -128)), via((54, -210), (37, -292)), (33, -306), (0, -306)],
        "すねの外装",
        "shell",
        center=(0, -8),
    )
    p.extrude(
        "z", 18, 62, "ひざ当て", "shell", chain((-27, 28), via((0, 42), (27, 28)), (24, -62), via((0, -82), (-24, -62)))
    )
    p.fillet(12, flat("z", 62), "ひざ当ての丸み", "shell")
    p.extrude("z", 58, 63.5, "ひざ当ての飾り", "accent", slot((0, -8), (0, -38), 4))
    p.revolve("y", [(0, -304), (32, -304), (32, -316), (26, -322), (0, -322)], "足首の首", "dark", center=(0, -8))
    fork(p, k, -298, 23, 31, 9, "足首の腕")
    return p


def foot(api):
    p, g = Part(api, "Foot", COLORS), -ANKLE
    side = poly((g + 12, -80), (g + 58, -66), (g + 62, 34), (g + 36, 138), (g + 12, 190))
    p.extrude("x", -46, 46, "足の外装", "shell", side)
    p.fillet(22, along("x", y=(g + 20, 0)), "外装の角の丸み", "shell")
    rims = [flat("x", x, lambda P: P[:, 1].max() > g + 13) for x in (-46, 46)]  # 左右の面の、足裏より上の縁
    p.fillet(12, any_of(*rims), "外装の丸み", "shell")
    drum(p, 30, 26, name="足首のモータ", ring=False)
    p.extrude("x", -20, 20, "足首の台", "dark", poly((-20, -30), (-20, 34), (g + 24, 52), (g + 24, -46)))
    p.extrude(
        "y",
        g,
        g + 13,
        "足裏",
        "rubber",
        chain((-46, -72), via((0, -94), (46, -72)), (52, TOE), via((0, 208), (-52, TOE))),
    )
    p.cut("y", g - 1, g + 3, "足裏の溝", *[rect(-60, z, 60, z + 5) for z in range(-60, 180, 20)], color="rubber")
    p.cut("x", -60, 60, "つま先の曲がり目", rect(g + 8, TOE - 2, g + 60, TOE + 1), color="dark")
    p.extrude("y", g + 40, g + 59, "甲の飾り", "accent", slot((-14, 62), (14, 62), 4))
    return p


# ------------------------------------------------------------ 腕と手
def shoulder(api):
    """肩の玉（前後に振る）。原点 = 肩の中心。前後の軸 Z で二の腕が開く。"""
    p = Part(api, "Shoulder", COLORS)
    p.extrude("x", -64, 64, "振りの軸", "metal", circle(0, 0, 26))
    p.revolve("y", None, "肩の外装", "shell", ball=(0, 66))
    p.cut("y", -70, -22, "二の腕の逃げ", circle(0, 0, 58), color="dark")
    for z0, z1, n in ((56, 70, "前"), (-70, -56, "後ろ")):
        p.extrude("z", z0, z1, f"開く軸のふた（{n}）", "dark", circle(0, 0, 24))
    p.revolve("z", [(16, 68), (20, 68), (20, 71.5), (16, 71.5)], "ふたの輪", "accent")
    return p


def upper_arm(api):
    p, k = Part(api, "UpperArm", COLORS), -UPPER
    p.extrude("z", -36, 36, "肩の受け", "dark", circle(0, 0, 21), circle(0, 0, 14))
    p.revolve("y", [(0, -18), (34, -18), (34, -26), (0, -26)], "受けの首", "dark")
    p.revolve(
        "y",
        [(0, -24), (40, -26), via((50, -70), (50, -108)), via((47, -160), (39, -196)), (35, -206), (0, -206)],
        "二の腕の外装",
        "shell",
    )
    p.revolve("y", [(45, -112), (52, -112), (52, -120), (45, -120)], "二の腕の輪", "accent")
    p.revolve("y", [(0, -204), (34, -204), (34, -214), (28, -220), (0, -220)], "ひじの首", "dark")
    fork(p, k, -200, 25, 28, 9, "ひじの腕")
    return p


def forearm(api):
    p, k = Part(api, "Forearm", COLORS), -FORE
    drum(p, 33, 23, name="ひじのモータ", ring=False)
    p.revolve(
        "y",
        [(0, -20), (28, -22), via((43, -56), (45, -90)), via((41, -150), (30, -200)), (27, -210), (0, -210)],
        "前腕の外装",
        "shell",
    )
    p.revolve("y", [(40, -88), (47, -88), (47, -92), (40, -92)], "外装の継ぎ目", "dark", op="cut")
    p.revolve("y", [(0, -208), (26, -208), (26, -222), (22, -226), (22, k), (0, k)], "手首", "dark")
    p.revolve("y", [(20, -229), (24, -229), (24, -235), (20, -235)], "手首の輪", "accent")
    return p


def finger(p, x, w, lengths, bends, r, at, name):
    """X の軸で曲がる指。関節 = 金属のピン、節 = 角の丸い板。at = 付け根 (y, z)。"""
    y, z, deg = *at, 0.0
    for i, (length, bend_deg) in enumerate(zip(lengths, bends)):
        deg += bend_deg
        a = math.radians(deg)
        y1, z1 = y - length * math.cos(a), z + length * math.sin(a)
        q = r - 0.8 * i
        p.extrude(
            "x", x - w / 2, x + w / 2, f"{name}の節 {i + 1}", "dark" if i < 2 else "rubber", slot((y, z), (y1, z1), q)
        )
        p.extrude("x", x - w / 2 - 1.2, x + w / 2 + 1.2, f"{name}の関節 {i + 1}", "chrome", circle(y, z, q * 0.62))
        y, z = y1, z1


def hand(api, s):
    """手。原点 = 手首。手のひらは +Z の向き、親指は s·X の側。"""
    p = Part(api, "HandL" if s > 0 else "HandR", COLORS)
    p.extrude("z", -15, 15, "手の甲", "shell", rect(-42, -104, 42, -20, 15))
    p.fillet(6, any_of(flat("z", 15), flat("z", -15)), "手の甲の丸み", "shell")
    p.revolve("y", [(0, -22), (21, -22), (21, 0), (0, 0)], "手首の相手", "metal")
    p.extrude("z", 12, 17, "手のひらの当て", "rubber", rect(-28, -94, 28, -40, 9))
    for i, (x, size) in enumerate(((30, 0.94), (10, 1.04), (-10, 1.0), (-30, 0.82))):
        finger(
            p, s * x, 15, [42 * size, 28 * size, 22 * size], [16 + 5 * i, 32 + 3 * i, 26], 8.2, (-108, 0), f"指 {i + 1}"
        )
    a = lambda u, v: (s * (40 + u), -48 - v)
    p.extrude("z", -2, 14, "親指の付け根", "dark", slot(a(-4, 0), a(22, 20), 11))
    p.extrude("z", 0, 13, "親指の節", "dark", slot(a(22, 20), a(34, 52), 8.6))
    p.extrude("z", 0.8, 12.2, "親指の先", "rubber", slot(a(34, 52), a(33, 78), 7.6))
    p.extrude("z", -3.2, 15.2, "親指の関節", "chrome", circle(*a(22, 20), 5.4), circle(*a(34, 52), 4.8))
    return p


# ------------------------------------------------------------ 姿勢と組み立て
def spin(q, v):
    """四元数 q で v を回す。"""
    w, u, v = q[0], np.array(q[1:]), np.array(v, float)
    return v + 2 * np.cross(u, np.cross(u, v) + w * v)


def reach(thigh, shin):
    """股から足首までの、下と前への距離。"""
    a, b = math.radians(thigh), math.radians(shin)
    return THIGH * math.cos(a) + SHIN * math.cos(b), THIGH * math.sin(a) + SHIN * math.sin(b)


def toe_off():
    """前足が床に平らに着いたときの股の高さと、後ろ足のつま先が床に着く足首の角度（度。つま先が下）。"""
    hip = reach(POSE["thigh_l"], POSE["shin_l"])[0] + ANKLE
    left = hip - reach(POSE["thigh_r"], POSE["shin_r"])[0]
    tilt = math.degrees(math.asin(left / math.hypot(ANKLE, TIP)) - math.atan2(ANKLE, TIP))
    return hip, tilt


def assemble(api, P):
    a = Asm(api, "Robot_asm")
    hip, tilt = toe_off()
    swing = lambda deg: turn("x", -deg)  # 前へ振る
    root = np.array([0.0, hip, 0.0])
    base = a.place(P["Pelvis"], root)
    cyl = lambda n, c, r, at=None: (c, P[n].cylinder(r, at))

    def put(name, pos, q):
        return a.place(P[name], pos, q, fixed=False)

    def joint(parent, child, plane, offset=0.0):
        """parent・child = (部品, 円筒面)。軸を合わせ、軸の方向の位置を平面で決める。"""
        a.mate("concentric", parent, child)
        if offset:
            a.mate("distance", (parent[0], plane), (child[0], "Origin"), value=abs(offset))
        else:
            a.mate("coincident", (parent[0], plane), (child[0], "Origin"))

    # 胸と頭
    body_q = turn("y", POSE["twist"])
    body = root + [0, WAIST, 0]
    chest = put("Torso", body, body_q)
    joint(cyl("Pelvis", base, 74), cyl("Torso", chest, 74), "Top", WAIST)
    top = put("Head", body + [0, NECK, 0], turn("y", POSE["head"]))
    joint(cyl("Torso", chest, 44), cyl("Head", top, 40), "Top", NECK)
    for s, side in ((1, "l"), (-1, "r")):
        # 脚
        at, foot_deg = root + [s * HIP_X, 0, 0], (0.0 if s > 0 else -tilt)
        parent, plane, off = cyl("Pelvis", base, 30), "Right", HIP_X
        for name, r, deg, length, low in (
            ("Thigh", 60, POSE["thigh_" + side], THIGH, 34 * 0.55), ("Shin", 43, POSE["shin_" + side], SHIN, 23 * 0.55), ("Foot", 30, foot_deg, 0, 0),
        ):  # fmt: skip
            c = put(name, at, swing(deg))
            joint(parent, cyl(name, c, r, (0, 0, 0)), plane, off)
            at = at + spin(swing(deg), [0, -length, 0])
            if low:
                parent, plane, off = cyl(name, c, low, (0, -length, 0)), "Right", 0.0
        # 腕: 肩の玉（前後）→ 二の腕（横に開く）→ 前腕 → 手（ひねり）
        x, y = SHOULDER
        q = turn("y", POSE["twist"], turn("x", -POSE["arm_" + side]))
        at = body + spin(body_q, [s * x, y, 0])
        ball = put("Shoulder", at, q)
        joint(cyl("Torso", chest, 26, (0, y, 0)), cyl("Shoulder", ball, 26), "Right", x)
        q = tuple(quat_mul(q, turn("z", s * 9)))
        arm = put("UpperArm", at, q)
        joint(cyl("Shoulder", ball, 24), cyl("UpperArm", arm, 21), "Front")
        at = at + spin(q, [0, -UPPER, 0])
        q = tuple(quat_mul(q, turn("x", POSE["arm_" + side] - POSE["fore_" + side])))
        fore = put("Forearm", at, q)
        joint(cyl("UpperArm", arm, 25 * 0.55, (0, -UPPER, 0)), cyl("Forearm", fore, 33), "Right")
        at = at + spin(q, [0, -FORE, 0])
        hand_name = "HandL" if s > 0 else "HandR"
        palm = put(hand_name, at, tuple(quat_mul(q, turn("y", -s * 80))))
        joint(cyl("Forearm", fore, 22), cyl(hand_name, palm, 21), "Top", FORE)
    a.report()
    return a


def main():
    api = new_api()
    P = make_parts(api, HERE, [
        pelvis, torso, head, thigh, shin, foot, shoulder, upper_arm, forearm, (hand, 1), (hand, -1),
    ])  # fmt: skip
    save(api, HERE, {"Robot_asm": assemble(api, P)})


if __name__ == "__main__":
    main()
