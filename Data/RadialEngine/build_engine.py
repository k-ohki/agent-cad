"""星型 9 気筒の航空エンジンとプロペラ（ボア 68・ストローク 72 mm の展示模型）を作る。

    python Data/RadialEngine/build_engine.py

軸 = Z（前 = +Z）、1 番シリンダー = +Y。親コンロッドの大端に 8 本の子コンロッドがピンで付く、本物の星型と同じしくみ。
クランク角を決めてピストンとコンロッドの位置を計算し、合致でつなぐので「動かしてみる」で回せる（Engine_core）。
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

COLORS = {
    "case": "#5d6b7a",
    "steel": "#c9ced6",
    "fin": "#565d68",
    "head": "#aeb6c0",
    "rocker": "#22262c",
    "chrome": "#e6e9ee",
    "brass": "#d9a441",
    "exhaust": "#9a5b3c",
    "rod": "#b7bec8",
    "piston": "#d6dbe2",
    "red": "#c43a2c",
    "blade": "#2a2e35",
    "tip": "#f0b52a",
    "wood": "#6b3f22",
    "wire": "#c98a3a",
}
N = 9
STEP = 360 / N
THROW, ROD, KNUCKLE = 36.0, 140.0, 27.0  # クランクの腕、親コンロッドの長さ、大端の子ピンの半径
FLAT = 112.0  # クランクケースの平らな面までの距離
CRANK = 24.0  # クランク角（度。+Y から時計回り）


def crankcase(api):
    p = Part(api, "Crankcase", COLORS)
    p.extrude("z", -50, 50, "9 角形のケース", "case", poly(*ring_xy(FLAT / math.cos(math.pi / N), N, 90 + STEP / 2)))
    p.fillet(9, along("z"), "角の丸み", "case")
    p.revolve(
        "z",
        [(0, 45), (110, 45), (110, 60), (104, 66), via((84, 73), (66, 92)), via((56, 108), (40, 116)), (40, 122), (0, 122)],
        "減速機の鼻", "case",
    )  # fmt: skip
    p.revolve(
        "z",
        [(0, -45), (108, -45), (112, -52), (112, -88), via((108, -99), (97, -102)), (70, -102), (64, -112), (0, -112)],
        "過給機の胴",
        "case",
    )
    stud = p.extrude("z", 60, 67, "鼻の植込みボルト", "steel", poly(*ring_xy(3.6, 6, 0, (0, 105.5))))
    p.circular(stud, "z", 18, "植込みボルトの配列")
    rib = p.extrude("x", -2, 2, "鼻のリブ", "case", poly((55, 60), (103, 60), (103, 66), (83, 76), (66, 92), (55, 108)))
    p.circular(rib, "z", 9, "リブの配列")
    p.revolve("z", [(0, -40), (98, -40), (98, 40), (0, 40)], "クランク室", "head", op="cut")
    bore = p.cut("y", 90, FLAT + 2, "シリンダーの穴", circle(0, 0, 36.6))
    p.circular(bore, "z", N, "シリンダーの穴の配列")
    p.revolve("z", [(0, -120), (16.2, -120), (16.2, 130), (0, 130)], "主軸の穴", "steel", op="cut")
    return p


def cylinder(api):
    p = Part(api, "Cylinder", COLORS)
    # 冷却フィンつきのバレル。隣の気筒に当たらないように、付け根ほどフィンが小さい
    barrel, y = [(34, 92), (36.5, 92), (36.5, FLAT), (40, FLAT), (40, FLAT + 5), (36.5, FLAT + 5)], FLAT + 9
    while y < 196:
        r = min(54, y * math.tan(math.radians(STEP / 2)) - 0.8)
        barrel += [(36.5, y), (r, y), (r, y + 1.8), (36.5, y + 1.8)]
        y += 5.2
    p.revolve("y", [*barrel, (36.5, 206), (34, 206)], "バレルと冷却フィン", "fin")
    bolt = p.extrude("y", FLAT + 4, FLAT + 9, "取り付けボルト", "chrome", poly(*ring_xy(2.4, 6, 0, (0, 37.6))))
    p.circular(bolt, "y", 12, "取り付けボルトの配列")
    head, y = [(0, 206), (46, 206)], 206
    while y < 250:
        r = 63 - 0.012 * (y - 206) ** 2
        head += [(r, y), (r, y + 2), (46 - 0.008 * (y - 206) ** 2, y + 2), (46 - 0.008 * (y - 201) ** 2, y + 5.4)]
        y += 5.4
    p.revolve("y", [*head, (28, y + 4), (0, y + 6)], "シリンダーヘッド", "head")
    for s in (-1, 1):  # 動弁のケース。外側へ傾ける
        c, t = (s * 31, 262), math.radians(-s * 24)
        at = lambda u, v, c=c, t=t: (c[0] + u * math.cos(t) - v * math.sin(t), c[1] + u * math.sin(t) + v * math.cos(t))
        side = "右" if s > 0 else "左"
        for z0, z1, d, n in ((-33, 69, 0, "ロッカーケース"), (-36, 72, 2.5, "ケースの蓋")):
            arch = chain(at(d - 13, -22), at(13 - d, -22), at(13 - d, 4), via(at(0, 15 - d), at(d - 13, 4)))
            p.extrude("z", z0, z1, f"{n}（{side}）", "rocker", arch)
        for z in (-14, 18, 50):
            b = at(0, 0)
            p.extrude(
                "y",
                b[1] + 8,
                b[1] + 16.5,
                f"カバーのナット {side}{z}",
                "chrome",
                poly(*ring_xy(4, 6, 0, (at(0, 12)[0], z))),
            )
        p.extrude("y", 96, 256, f"プッシュロッドの筒（{side}）", "chrome", circle(s * 21, 63, 4.6))
        p.extrude("y", 100, 111, f"筒の座金（{side}）", "brass", circle(s * 21, 63, 7.5))
        p.extrude("y", 234, 243, f"筒のナット（{side}）", "brass", poly(*ring_xy(8, 6, 30, (s * 21, 63))))
    p.revolve(
        "z",
        [(0, 40), (6.5, 40), (6.5, 66), (4.6, 66), (4.6, 80), (3, 80), (3, 86), (0, 86)],
        "点火プラグ",
        "brass",
        center=(0, 222),
    )
    p.cut("y", 90, 207, "ボア", circle(0, 0, 34))
    return p


def manifold(api):
    """1 気筒分の吸気管・排気管・点火の線。"""
    p = Part(api, "Pipes", COLORS)
    k = 24 * math.sqrt(0.5)
    p.sweep(
        ("x", 21, path((100, -74), (206, -74), via((206 + k, -74 + 24 - k), (230, -50)), (230, -36))),
        ("y", 100, circle(21, -74, 9)),
        "吸気管",
        "chrome",
    )
    p.extrude("z", -54, -47, "吸気管のフランジ", "steel", circle(21, 230, 14))
    p.sweep(
        ("x", -21, path((230, -36), (230, -84), via((230 - 24 + k, -84 - k), (206, -108)), (180, -108))),
        ("z", -36, circle(-21, 230, 10)),
        "排気管",
        "exhaust",
    )
    p.extrude("z", -56, -47, "排気管のフランジ", "steel", circle(-21, 230, 14.5))
    p.sweep(
        ("x", 0, path((84, 98), (206, 98), via((206 + 16 * math.sqrt(0.5), 82 + 16 * math.sqrt(0.5)), (222, 82)))),
        ("y", 84, circle(0, 98, 2.2)),
        "点火の線",
        "wire",
    )
    return p


def rings(api):
    """排気の集合管と、点火の配線の環。"""
    p = Part(api, "Rings", COLORS)
    torus = lambda R, z, r: [(R - r, z), via((R, z + r), (R + r, z)), via((R, z - r), (R - r, z))]
    p.revolve("z", torus(180, -108, 14), "排気の集合管", "exhaust")
    p.revolve("z", torus(84, 98, 5), "点火の配線の環", "brass")
    post = p.extrude("z", 70, 98, "環の支え", "brass", circle(*polar(84, 90 + STEP / 2), 2.5))
    p.circular(post, "z", N, "支えの配列")
    return p


def crankshaft(api):
    p = Part(api, "Crankshaft", COLORS)
    p.revolve("z", [(0, -108), (16, -108), (16, -13), (0, -13)], "後ろの主軸", "steel")
    p.revolve("z", [(0, 13), (16, 13), (16, 150), (0, 150)], "前の主軸", "steel")
    p.revolve("z", [(0, -14), (14, -14), (14, 14), (0, 14)], "クランクピン", "chrome", center=(0, THROW))
    web = chain(
        (-20, THROW),
        via((0, THROW + 20), (20, THROW)),
        (26, 0),
        polar(80, -22),
        via((0, -80), polar(80, 202)),
        (-26, 0),
    )
    for z0, z1, n in ((13.5, 27, "前"), (-27, -13.5, "後ろ")):
        p.extrude("z", z0, z1, f"{n}の腕とおもり", "rod", web)
    for z, n in ((27, "前"), (-27, "後ろ")):
        p.chamfer(2, flat("z", z, lambda P: P[:, 1].min() < -20), f"おもりの面取り（{n}）", "rod")
    return p


def rod(p, y0, y1, w0, w1, name):
    """I 形断面の腕。"""
    p.extrude("z", -5, 5, name, "rod", poly((-w0, y0), (w0, y0), (w1, y1), (-w1, y1)))
    for z0, z1, n in ((3, 6, "前"), (-6, -3, "後ろ")):
        p.cut(
            "z",
            z0,
            z1,
            f"{name}の溝（{n}）",
            poly((-w0 + 3, y0 + 14), (w0 - 3, y0 + 14), (w1 - 2.6, y1 - 15), (2.6 - w1, y1 - 15)),
        )


def master_rod(api):
    p = Part(api, "MasterRod", COLORS)
    p.extrude("z", -12, 12, "大端の芯", "rod", circle(0, 0, 19.5))
    for z0, z1, n in ((6.5, 12, "前"), (-12, -6.5, "後ろ")):
        p.extrude("z", z0, z1, f"大端の円板（{n}）", "rod", circle(0, 0, 35))
    rod(p, 17, ROD - 9, 10, 7.5, "腕")
    p.extrude("z", -13, 13, "子ピン 2", "brass", circle(*polar(KNUCKLE, 90 + STEP), 5))
    for k in range(2, N):
        p.extrude("z", -13, 13, f"子ピン {k + 1}", "brass", circle(*polar(KNUCKLE, 90 + k * STEP), 5))
    p.extrude("z", -10, 10, "小端", "rod", circle(0, ROD, 12))
    p.cut("z", -14, 14, "クランクピンの穴", circle(0, 0, 14))
    p.cut("z", -14, 14, "ピストンピンの穴", circle(0, ROD, 7))
    return p


def link_rod(api):
    """子コンロッド。原点 = 大端側のピン。"""
    p, L = Part(api, "LinkRod", COLORS), ROD - KNUCKLE
    p.extrude("z", -6, 6, "下の輪", "rod", circle(0, 0, 8.2))
    rod(p, 5, L - 9, 6.5, 6.5, "腕")
    p.extrude("z", -10, 10, "上の輪", "rod", circle(0, L, 12))
    p.cut("z", -14, 14, "下の穴", circle(0, 0, 5))
    p.cut("z", -14, 14, "上の穴", circle(0, L, 7))
    return p


def piston(api):
    """原点 = ピストンピン。"""
    p = Part(api, "Piston", COLORS)
    p.revolve("y", [(0, -18), (33.7, -18), (33.7, 25), (31, 27), via((16, 29), (0, 29.5))], "ピストン", "piston")
    for y in (9, 14.5, 20):
        p.revolve("y", [(31.5, y), (35, y), (35, y + 2.4), (31.5, y + 2.4)], f"リングの溝 {y:g}", "rocker", op="cut")
    p.cut("y", -20, 7, "裏の肉抜き", circle(0, 0, 29))
    for z in (-1, 1):
        p.extrude("z", *sorted((z * 13, z * 31)), f"ピンの座 {z}", "piston", circle(0, 0, 11))
    p.extrude("z", -31, 31, "ピストンピン", "chrome", circle(0, 0, 7))
    return p


def propeller(api):
    p = Part(api, "Hub", COLORS)
    p.revolve("z", [(0, 124), (30, 124), (30, 138), (24, 142), (24, 176), (0, 176)], "ハブ", "steel")
    arm = p.extrude("y", 10, 58, "羽根の受け", "steel", circle(0, 158, 19))
    p.circular(arm, "z", 3, "羽根の受けの配列")
    p.revolve("z", [(0, 132), (66, 132), (66, 136), (0, 136)], "スピナーの背板", "chrome")
    p.revolve(
        "z",
        [(61, 136), (66, 136), via((57, 194), (0, 246)), (0, 241), via((53, 192), (61, 142))],
        "スピナー",
        "red",
    )
    slotted = p.cut("y", 40, 70, "羽根の通る穴", circle(0, 158, 21))
    p.circular(slotted, "z", 3, "羽根の通る穴の配列")
    return p


def blade(api):
    """羽根。翼の断面を伸ばし、平面形の外側を切り落とす。原点 = 回転軸の上、羽根の軸 = Y。"""
    p, tip = Part(api, "Blade", COLORS), 420
    foil = lambda e: chain((-46 - e, 0), via((-14, 8.5 + e), (46 + e, 0)), via((0, -2.5 - e), (-46 - e, 0)))
    p.extrude("y", 84, 382, "翼", "blade", foil(0))
    p.extrude("y", 382, tip, "先端の塗り分け", "tip", foil(0.25))
    for s in (-1, 1):
        c1, c2, c3 = (s * -512, 260), (s * -517, 260), (0, 394.1)  # なめらかにつながる 3 つの円弧
        q0, q1, q2, q3 = (s * 13, 80), (s * 43, 260), (s * 25.1, 400.6), (0, tip)
        edge = [q0, bend(c1, q0, q1), bend(c2, q1, q2), bend(c3, q2, q3)]
        p.cut(
            "z",
            -20,
            20,
            f"平面形（{'右' if s > 0 else '左'}）",
            chain(*edge, (0, tip + 9), (s * 60, tip + 9), (s * 60, 80)),
        )
    p.revolve("y", [(0, 40), (15, 40), (15, 82), via((13, 100), (4, 124)), (0, 124)], "根元", "chrome")
    return p


def stand(api):
    p = Part(api, "Stand", COLORS)
    p.extrude("y", -500, -468, "台座", "wood", rect(-190, -260, 190, 110, 40))
    p.chamfer(6, flat("y", -468), "台座の面取り", "wood")
    p.extrude("y", -468, -466.5, "銘板の縁", "brass", rect(-62, 60, 62, 92, 4))
    p.revolve(
        "y", [(0, -468), (52, -468), (52, -462), (26, -452), (26, -440), (0, -440)], "柱の座", "steel", center=(0, -178)
    )
    p.sweep(
        ("x", 0, path((-466, -178), (-50, -178), via((-50 + 50 * math.sqrt(0.5), -128 - 50 * math.sqrt(0.5)), (0, -128)), (0, -120))),
        ("y", -466, circle(0, -178, 17)),
        "柱", "chrome",
    )  # fmt: skip
    p.revolve("z", [(0, -126), (60, -126), (60, -112), (0, -112)], "取り付け板", "steel")
    b = p.extrude("z", -132, -126, "取り付けボルト", "brass", poly(*ring_xy(6, 6, 0, (0, 48))))
    p.circular(b, "z", 6, "取り付けボルトの配列")
    return p


# ---------------------------------------------------------------- 組み立て
def direction(k):
    """k 番目の気筒の向き（前から見て反時計回り）。"""
    return np.array(polar(1.0, 90 + k * STEP))


def motion(angle):
    """クランク角 → (クランクピン, 親コンロッドの傾き（度）, [ピストンピンの位置], [子コンロッドの (下端, 傾き)])。"""
    pin = np.array(polar(THROW, 90 - angle))
    lean = math.degrees(math.asin(pin[0] / ROD))  # 親コンロッドの向き（+Y から反時計回り）
    pistons, links = [np.array([0.0, pin[1] + ROD * math.cos(math.radians(lean))])], []
    for k in range(1, N):
        low, u, L = pin + np.array(polar(KNUCKLE, 90 + lean + k * STEP)), direction(k), ROD - KNUCKLE
        along_u = low @ u
        up = u * (along_u + math.sqrt(L**2 - (low @ low - along_u**2)))
        pistons.append(up)
        links.append((low, math.degrees(math.atan2(*(up - low)[::-1])) - 90))
    return pin, lean, pistons, links


def core(api, P, a):
    """クランク・コンロッド・ピストン。合致でつなぐ。"""
    pin, lean, pistons, links = motion(CRANK)
    case = a.place(P["Crankcase"])
    crank = a.place(P["Crankshaft"], rotation=turn("z", -CRANK), fixed=False)
    cyl = lambda name, comp, r, at=(0, 0, 0): (comp, P[name].cylinder(r, at))
    face = lambda comp: a.mate("coincident", (case, "Front"), (comp, "Front"), aligned=True)
    a.mate("concentric", cyl("Crankcase", case, 16.2), cyl("Crankshaft", crank, 16))
    face(crank)
    master = a.place(P["MasterRod"], (*pin, 0), turn("z", lean), fixed=False)
    a.mate("concentric", cyl("Crankshaft", crank, 14, (0, THROW, 0)), cyl("MasterRod", master, 14))
    face(master)
    for k in range(N):
        body = a.place(P["Cylinder"], rotation=turn("z", k * STEP))
        top = a.place(P["Piston"], (*pistons[k], 0), turn("z", k * STEP), fixed=False)
        a.mate("concentric", cyl("Cylinder", body, 34), cyl("Piston", top, 33.7))
        if k == 0:
            a.mate("concentric", cyl("MasterRod", master, 7, (0, ROD, 0)), cyl("Piston", top, 7))
            continue
        low, tilt = links[k - 1]
        link = a.place(P["LinkRod"], (*low, 0), turn("z", tilt), fixed=False)
        knuckle = (*polar(KNUCKLE, 90 + k * STEP), 0)
        a.mate("concentric", cyl("MasterRod", master, 5, knuckle), cyl("LinkRod", link, 5))
        a.mate("concentric", cyl("LinkRod", link, 7, (0, ROD - KNUCKLE, 0)), cyl("Piston", top, 7))
        face(link)
    return crank


def assemble(api, P, name, show=True):
    a = Asm(api, name)
    core(api, P, a)
    if show:
        for k in range(N):
            a.place(P["Pipes"], rotation=turn("z", k * STEP))
        a.place(P["Rings"])
        a.place(P["Hub"], rotation=turn("z", -14))
        for k in range(3):
            q = turn("z", -14 + 120 * k, turn("y", 24))
            a.place(P["Blade"], (0, 0, 158), q)
        a.place(P["Stand"])
    a.report()
    return a


def main():
    api = new_api()
    P = make_parts(api, HERE, [
        crankcase, cylinder, manifold, rings, crankshaft, master_rod, link_rod, piston, propeller, blade, stand,
    ])  # fmt: skip
    save(
        api, HERE, {"Engine_core": assemble(api, P, "Engine_core", False), "Engine_asm": assemble(api, P, "Engine_asm")}
    )


if __name__ == "__main__":
    main()
