"""マンションの住戸（3LDK・約 86 m²）を作る。マンション（Data/Mansion）は、ここで作る住戸を実際に積んでできている。

    python Data/Unit/build_unit.py     （全室まで歩けるかは Data/Mansion/check_walk.py で確かめる）

平面の座標は (x, p)。x = 東が +、p = 北が +（南のサッシの外面が p = 0。モデルの Z は -p）。Y = 0 がスラブの上、床の仕上がりは FL。単位 mm。
隣の住戸は左右を反転したもの（名前の終わりが R）。水回りどうし・台所どうしが戸境で背中合わせになる。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from sample_kit import *

W, D, BAL = 7200, 12000, 2000  # 間口（戸境の壁の芯々）・奥行き・バルコニーの出
STORY, SLAB, WALL_H = 3000, 200, 2800  # 階高・スラブ・壁の高さ
FL, CEIL = 100, 2600  # 床の仕上がり（玄関の土間より 80 高い）・天井
HEAD = 2100  # 建具の上端

COLORS = {
    "wall": "#f4f1ea", "slab": "#b9b4aa", "ceiling": "#fbfaf6", "oak": "#c8a376", "tatami": "#b7b679", "tatami2": "#a9aa6c",
    "tile": "#cfcac2", "stone": "#8f8a84", "bathtile": "#dfe4e4", "deck": "#9d9a94", "walnut": "#6e4a33", "white": "#f8f8f6",
    "frame": "#3a3d41", "glass": "#a9c9d6", "steel": "#c3c8cd", "black": "#17191c", "counter": "#e9e6df", "cabinet": "#59645f",
    "lamp": "#fff1d6", "sofa": "#8d9aa0", "cushion": "#c9822f", "rug": "#ddd3c2", "linen": "#f3efe6", "blanket": "#5f7688",
    "blanket2": "#c5745a", "pot": "#e3ded5", "leaf": "#4d8a3f", "trunk": "#73563d", "curtain": "#ece7dc", "door": "#d9c3a0",
    "entry": "#4b3a2e", "leather": "#3b332d", "book1": "#a94438", "book2": "#2f5d7c", "book3": "#d8b04a", "mirror": "#e8edf0",
    "water": "#7fb3c4",
}  # fmt: skip

# 壁（x0, p0, x1, p1）。重なりはまとめて 1 つの輪郭にする
WALLS = [
    (0, 0, 100, D), (W - 100, 0, W, D),  # 戸境
    (0, 0, W, 180), (0, D - 180, 3000, D), (4800, D - 180, W, D),  # 南・北の外壁
    (2900, 11220, 4600, 11400), (2900, 5200, 3000, D), (4100, 5700, 4200, 10100),  # 玄関ドアの壁・廊下の両側
    (4100, 10000, 4600, 10100), (4500, 10000, 4600, 11400),  # 下駄箱のくぼみ
    (4100, 11220, 4200, D), (4100, 11300, 4900, 11400), (4800, 11300, 4900, D),  # メーターボックス
    (2900, 5700, 4200, 5800), (4100, 6200, W, 6300),  # LDK と廊下の境・台所の奥
    (5100, 6200, 5200, 7300), (4100, 7200, W, 7300), (5700, 7200, 5800, 8300), (4100, 8200, W, 8300),  # 物入・食品庫・トイレ
    (2600, 0, 2700, 5300), (0, 4400, 2700, 4500), (0, 5200, 3000, 5300),  # 和室・押入
    (1500, 5200, 1600, 7400), (0, 7300, 3000, 7400), (0, 8000, 3000, 8100),  # 浴室・洗面所・洋室 1 の収納
]  # fmt: skip
# 開口: 名前: (壁の向き, 壁の厚みの範囲, 壁に沿った範囲, 高さの範囲)。向き "z" = 東西に走る壁
OPENINGS = {
    "和室の窓": ("z", 0, 180, 500, 2200, FL, HEAD), "リビングの窓": ("z", 0, 180, 3000, 6700, FL, HEAD),
    "洋室 1 の窓": ("z", D - 180, D, 800, 2400, 1000, HEAD), "洋室 2 の窓": ("z", D - 180, D, 5400, 6700, 1000, HEAD),
    "玄関": ("z", 11220, 11400, 3080, 4000, 0, HEAD), "LDK の入口": ("z", 5700, 5800, 3130, 3960, FL, HEAD),
    "食品庫の入口": ("z", 6200, 6300, 6250, 7000, FL, HEAD), "押入": ("z", 4400, 4500, 250, 2450, FL, 2300),
    "洋室 1 の収納": ("z", 8000, 8100, 250, 2750, FL, 2300), "洋室 2 の収納": ("z", 8200, 8300, 5900, 7000, FL, 2300),
    "洗面所の入口": ("x", 2900, 3000, 6000, 6760, FL, HEAD), "洋室 1 の入口": ("x", 2900, 3000, 8200, 9000, FL, HEAD),
    "物入": ("x", 4100, 4200, 6400, 7100, FL, HEAD), "トイレの入口": ("x", 4100, 4200, 7390, 8110, FL, HEAD),
    "洋室 2 の入口": ("x", 4100, 4200, 8400, 9200, FL, HEAD), "浴室の入口": ("x", 1500, 1600, 6000, 6720, FL, HEAD),
    "和室の引き戸": ("x", 2600, 2700, 900, 3550, FL, HEAD),
}  # fmt: skip
ROOMS = [  # 室名、内法（面積の計算と床）、床の色、図面で名前を置く位置、歩いて行ける確認に使う位置
    ("LDK", [(2700, 180, W - 100, 4750), (2700, 4750, 2900, 5200), (2900, 4750, W - 100, 5700), (4200, 5700, W - 100, 6200)], "oak", (3780, 4350), (4300, 2700)),
    ("和室", [(100, 180, 2600, 4400)], "oak", (1350, 3300), (2200, 3700)),
    ("洋室 1", [(100, 8100, 2900, D - 180)], "oak", (1400, 8750), (2500, 9400)),
    ("洋室 2", [(4200, 8300, W - 100, 10000), (4600, 10000, W - 100, 11300), (4900, 11300, W - 100, D - 180)], "oak", (5600, 9250), (5600, 9300)),
    ("廊下", [(3000, 5800, 4100, 10100)], "oak", (3550, 9200), (3550, 7300)),
    ("洗面所", [(1600, 5300, 2900, 7300)], "tile", (2300, 6480), (2250, 6350)),
    ("浴室", [(100, 5300, 1500, 7300)], "bathtile", (1150, 7050), (1250, 6400)),
    ("トイレ", [(4200, 7300, 5700, 8200)], "tile", (4700, 7560), (4550, 7750)),
    ("食品庫", [(5200, 6300, W - 100, 7200)], "oak", (6150, 6950), (6600, 6600)),
    ("物入", [(4200, 6300, 5100, 7200)], "oak", (4650, 6950), None),
    ("押入", [(100, 4500, 2600, 5200)], "oak", (1350, 4850), None),
    ("収納", [(100, 7400, 2900, 8000)], "oak", (1500, 7700), None),
    ("収納", [(5800, 7300, W - 100, 8200)], "oak", (6450, 7700), None),
]  # fmt: skip
TATAMI = 1.62e6  # 1 畳（mm²）

FLIP = False  # 左右を反転した住戸を作っているとき True
WIDTH = W  # 作っている住戸の間口（角部屋 build_corner.py は広い）


def X(x):
    return WIDTH - x if FLIP else x


def R(x0, p0, x1, p1, r=0):
    """平面 (x, p) の矩形。"""
    return rect(X(x0), -p1, X(x1), -p0, r)


def C(x, p, r):
    return circle(X(x), -p, r)


def L(*pts):
    """平面 (x, p) の折れ線。"""
    return poly(*[(X(x), -p) for x, p in pts])


def outline(rects):
    """矩形の和の輪郭（外形と穴）を折れ線にする。"""
    xs, ps = (sorted({r[i] for r in rects} | {r[i + 2] for r in rects}) for i in (0, 1))
    full = {
        (i, j)
        for i in range(len(xs) - 1)
        for j in range(len(ps) - 1)
        if any(r[0] <= xs[i] < r[2] and r[1] <= ps[j] < r[3] for r in rects)
    }
    step = {}  # 中を左に見ながら回る向きの辺
    for i, j in full:
        for a, b, (di, dj) in (
            ((i, j), (i + 1, j), (0, -1)), ((i + 1, j), (i + 1, j + 1), (1, 0)),
            ((i + 1, j + 1), (i, j + 1), (0, 1)), ((i, j + 1), (i, j), (-1, 0)),
        ):  # fmt: skip
            if (i + di, j + dj) not in full:
                assert a not in step, "角だけで接する矩形がある"
                step[a] = b
    loops = []
    while step:
        a = here = next(iter(step))
        loop = []
        while True:
            loop.append(here)
            here = step.pop(here)
            if here == a:
                break
        n = len(loop)
        corner = [loop[k] for k in range(n) if len({loop[k - 1][0], loop[k][0], loop[(k + 1) % n][0]}) > 1
                  and len({loop[k - 1][1], loop[k][1], loop[(k + 1) % n][1]}) > 1]  # fmt: skip
        loops.append([(xs[i], ps[j]) for i, j in corner])
    return loops


class Room(Part):
    """左右の反転と、家具・住設でよく使う形を足したパート。"""

    def box(self, name, color, y0, y1, *shapes):
        return self.extrude("y", y0, y1, name, color, *shapes)

    def soft(self, name, color, x0, p0, x1, p1, y0, y1, r=40, top=20):
        """角と上の縁を丸めた箱（クッション・マットレスなど）。"""
        self.box(name, color, y0, y1, R(x0, p0, x1, p1, r))
        a, b = sorted((X(x0), X(x1)))
        self.fillet(
            top,
            flat("y", y1, lambda P: P[:, 0].min() > a - 1 and P[:, 0].max() < b + 1 and P[:, 2].min() > -p1 - 1 and P[:, 2].max() < -p0 + 1),
            name + "の丸み", color,
        )  # fmt: skip

    def slab_x(self, name, color, x0, x1, *shapes):
        """X 方向の押し出し（断面は (y, -p)）。"""
        a, b = sorted((X(x0), X(x1)))
        return self.extrude("x", a, b, name, color, *shapes)

    def hole_x(self, name, x0, x1, *shapes, color=None):
        a, b = sorted((X(x0), X(x1)))
        return self.cut("x", a, b, name, *shapes, color=color)

    def lathe(self, name, color, x, p, pts):
        return self.revolve("y", pts, name, color, center=(X(x), -p))


def new_part(api, name, flip, width=W):
    global FLIP, WIDTH
    FLIP, WIDTH = flip, width
    return Room(api, name + ("R" if flip else ""), COLORS)


# ------------------------------------------------------------ 躯体・仕上げ
def shell(api, flip):
    p = new_part(api, "Shell", flip)
    p.box("スラブ", "slab", -SLAB, 0, R(0, -BAL, W, D))
    p.box("壁", "wall", -20, WALL_H, *[L(*loop) for loop in outline(WALLS)])
    for name, (axis, t0, t1, a0, a1, y0, y1) in OPENINGS.items():
        y0 = 0 if y0 == FL and "窓" not in name else y0  # 出入口は床の仕上げの下まで抜く
        if axis == "z":
            p.cut("z", -t1 - 5, -t0 + 5, name, rect(X(a0), y0, X(a1), y1))
        else:
            p.hole_x(name, t0 - 5, t1 + 5, rect(y0, -a1, y1, -a0))
    return p


def finish(api, flip):
    """床の仕上げ（玄関だけ 80 低い）と巾木、バルコニーの床。"""
    p = new_part(api, "Finish", flip)
    for color, name in (("oak", "板の床"), ("tile", "水回りの床")):
        rects = [r for room in ROOMS for r in room[1] if room[2] == color]
        # 出入口の下（壁の厚みの分）もつなぐ
        rects += [(a0, t0, a1, t1) if ax == "z" else (t0, a0, t1, a1) for n, (ax, t0, t1, a0, a1, y0, _) in OPENINGS.items()
                  if color == "oak" and y0 == FL and n not in ("和室の窓", "リビングの窓", "浴室の入口")]  # fmt: skip
        # 水回りは 3 低くする（同じ高さで接する面は 1 枚にまとまり、床材を分けられない）
        p.box(name, color, 0, FL if color == "oak" else FL - 3, *[L(*q) for q in outline(rects)])
    p.box("浴室の床", "bathtile", 0, FL - 6, R(100, 5300, 1500, 7300), R(1500, 6000, 1600, 6720))
    p.box(
        "玄関の土間", "stone", 0, 20, R(3000, 10100, 4100, 11220), R(3080, 11220, 4000, 11400), R(3000, 11400, 4100, D)
    )
    p.box("上がり框", "walnut", 10, FL + 4, R(3000, 10080, 4100, 10130))
    # 和室: 縁なしの半畳 15 枚
    n = 0
    for i in range(3):
        for j in range(5):
            x, q, w, d = 100 + 2500 / 3 * i, 180 + 844 * j, 2500 / 3, 844
            p.box(
                f"畳 {(n := n + 1)}",
                "tatami" if (i + j) % 2 else "tatami2",
                FL - 10,
                FL + 12,
                R(x + 2, q + 2, x + w - 2, q + d - 2),
            )
    p.box("バルコニーの床", "deck", 0, 30, R(20, -BAL + 120, W - 20, -10))
    return p


def pendants(p, x, spots):
    """食卓のペンダント。浅くて広い白の傘で、食卓のまわりまで柔らかく照らす。"""
    outer = [(0, 1885), (60, 1880), (115, 1863), (160, 1838), (190, 1808), (200, 1780)]
    shade = [*outer, (196, 1780), (186, 1805), (157, 1833), (113, 1857), (59, 1874), (0, 1879)]
    for i, q in enumerate(spots):
        p.box(f"コード {i + 1}", "black", 1870, CEIL + 5, C(x, q, 4))
        p.lathe(f"ペンダント {i + 1}", "white", x, q, shade)
        p.revolve("y", None, f"電球 {i + 1}", "lamp", center=(X(x), -q), ball=(1790, 42))


def ceiling(api, flip):
    """天井と照明。室内を見せる絵では外す。"""
    p = new_part(api, "Ceiling", flip)
    p.box("天井", "ceiling", CEIL, CEIL + 30, *[
        L(*q) for room in ROOMS for q in outline(room[1])
    ], R(3000, 10100, 4100, 11220))  # fmt: skip
    spots = [
        (3300, 700), (3300, 1700), (3300, 2700), (6600, 700), (6600, 1700), (3450, 3900), (3450, 4900), (4700, 5150), (5700, 5150),
        (6600, 5150), (1350, 1300), (1350, 2900), (800, 9000), (2100, 9000), (800, 10900), (2100, 10900), (5200, 9000), (6500, 9000),
        (5900, 10800), (3550, 6300), (3550, 7700), (3550, 9100), (3550, 10650), (2250, 6000), (800, 6300), (4900, 7750),
    ]  # fmt: skip
    p.box("ダウンライトの枠", "white", CEIL - 6, CEIL + 10, *[C(x, q, 62) for x, q in spots])
    p.box("ダウンライト", "lamp", CEIL - 9, CEIL + 5, *[C(x, q, 45) for x, q in spots])
    pendants(p, 5425, (2750, 3500))
    p.box("間接照明の箱", "ceiling", CEIL - 90, CEIL + 10, R(W - 330, 400, W - 100, 2300))
    return p


# ------------------------------------------------------------ 建具
def across(p, axis, t0, t1, name, color, *rects):
    """壁の厚みの向き（"z" = 東西に走る壁、"x" = 南北に走る壁）の押し出し。rects = (沿う位置 a0, y0, a1, y1)。"""
    if axis == "z":
        return p.extrude("z", -t1, -t0, name, color, *[rect(X(a0), y0, X(a1), y1) for a0, y0, a1, y1 in rects])
    return p.slab_x(name, color, t0, t1, *[rect(y0, -a1, y1, -a0) for a0, y0, a1, y1 in rects])


def sash(p, name, x0, x1, y0, y1, q0, n, axis="z", out=1):
    """引き違い・片引きのサッシ。n = 障子の枚数。2 本の溝に交互に入る。q0 = 外の面、out = 室内の向き（+1 = 座標の増える側）。"""
    at = lambda a, b: sorted((q0 + out * a, q0 + out * b))
    across(p, axis, *at(20, 130), name + "の枠", "frame", (x0, y0, x1, y1), (x0 + 32, y0 + 28, x1 - 32, y1 - 28))
    w = (x1 - x0 - 64 + 45 * (n - 1)) / n
    for k in range(n):
        a, z = x0 + 32 + (w - 45) * k, 60 + 34 * (k % 2)
        across(p, axis, *at(z - 14, z + 14), f"{name}の障子 {k + 1}", "frame",
               (a, y0 + 20, a + w, y1 - 20), (a + 45, y0 + 85, a + w - 45, y1 - 70))  # fmt: skip
        across(p, axis, *at(z - 4, z + 4), f"{name}のガラス {k + 1}", "glass", (a + 40, y0 + 80, a + w - 40, y1 - 65))


def lever(p, name, x, q, axis, y=1050):
    """レバーハンドル（両面）。axis = 扉の厚みの向き。"""
    for s in (-1, 1):
        pts = [(-9, 0), (9, 0), (9, 40 * s), (115, 40 * s), (115, 58 * s), (-9, 58 * s)]
        pts = [(x + a, q + b) if axis == "z" else (x + b, q + a) for a, b in pts]
        p.box(f"{name}{'内' if s > 0 else '外'}", "steel", y - 9, y + 9, L(*pts))


def windows(api, flip):
    p = new_part(api, "Windows", flip)
    sash(p, "リビングの窓", 3000, 6700, FL, HEAD, 0, 4)
    sash(p, "和室の窓", 500, 2200, FL, HEAD, 0, 2)
    sash(p, "洋室 1 の窓", 800, 2400, 1000, HEAD, D - 180, 2)
    sash(p, "洋室 2 の窓", 5400, 6700, 1000, HEAD, D - 180, 2)
    for i, (x0, x1) in enumerate(((760, 2440), (5360, 6740))):  # 廊下に面した窓の格子
        p.extrude(
            "z",
            -(D + 60),
            -(D - 5),
            f"格子の枠 {i + 1}",
            "frame",
            rect(X(x0), 960, X(x1), HEAD + 40),
            rect(X(x0 + 25), 985, X(x1 - 25), HEAD + 15),
        )
        n = round((x1 - x0) / 105)
        p.extrude("z", -(D + 50), -(D + 25), f"格子 {i + 1}", "frame",
                  *[rect(X(x0 + (x1 - x0) * k / n - 9), 975, X(x0 + (x1 - x0) * k / n + 9), HEAD + 25) for k in range(1, n)])  # fmt: skip
    # バルコニーの手すり: 乳白のガラスと笠木
    p.box(
        "手すりの支柱",
        "frame",
        0,
        1180,
        *[R(x - 20, -BAL + 30, x + 20, -BAL + 80) for x in (60, 1240, 2420, 3600, 4780, 5960, W - 60)],
    )
    p.slab_x("手すりの笠木", "frame", 0, W, rect(1170, BAL - 95, 1215, BAL - 15))
    p.slab_x("手すりの下枠", "frame", 0, W, rect(70, BAL - 80, 110, BAL - 30))
    p.slab_x("手すりのガラス", "glass", 5, W - 5, rect(105, BAL - 61, 1175, BAL - 49))
    return p


def doors(api, flip):
    p = new_part(api, "Doors", flip)

    # 開けたドア（壁に沿って 90°）: LDK・洋室 1・洋室 2。閉めたドア: 玄関・トイレ・物入
    p.box("LDK のドア", "door", FL + 8, HEAD - 5, R(3135, 4900, 3172, 5715))
    p.slab_x("LDK のドアのガラス", "glass", 3130, 3177, rect(FL + 250, -5600, HEAD - 150, -5380))
    lever(p, "LDK のドアの取っ手", 3153, 4960, "x")
    p.box("洋室 1 のドア", "door", FL + 8, HEAD - 5, R(2110, 8205, 2915, 8242))
    lever(p, "洋室 1 のドアの取っ手", 2150, 8223, "z")
    p.box("洋室 2 のドア", "door", FL + 8, HEAD - 5, R(4185, 8405, 4990, 8442))
    lever(p, "洋室 2 のドアの取っ手", 4840, 8423, "z")
    p.box("トイレのドア", "door", FL + 8, HEAD - 5, R(4105, 7395, 4142, 8105))
    lever(p, "トイレのドアの取っ手", 4123, 7450, "x")
    p.box("物入のドア", "door", FL + 8, HEAD - 5, R(4105, 6405, 4142, 7095))
    lever(p, "物入のドアの取っ手", 4123, 6450, "x")
    p.box("洗面所の引き戸", "door", FL + 8, HEAD - 5, R(2862, 6745, 2896, 7295))
    p.box("食品庫の引き戸", "door", FL + 8, HEAD - 5, R(5510, 6160, 6260, 6194))
    # 玄関ドア: 縦の化粧溝とプッシュプルの取っ手
    p.box("玄関ドアの枠", "frame", 20, HEAD, R(3080, 11300, 3110, 11390), R(3970, 11300, 4000, 11390))
    p.box("玄関ドア", "entry", 22, HEAD - 5, R(3110, 11330, 3970, 11380))
    p.cut("z", -11385, -11372, "玄関ドアの溝", *[rect(X(x), 60, X(x + 8), HEAD - 40) for x in range(3200, 3900, 110)])
    p.box("玄関の取っ手", "steel", 850, 1250, R(3190, 11370, 3225, 11445, 8), R(3190, 11265, 3225, 11340, 8))
    p.box("メーターボックスの扉", "cabinet", 40, 2200, R(4205, D - 45, 4795, D - 5))
    p.box("メーターボックスの取っ手", "steel", 1000, 1080, R(4250, D - 10, 4280, D + 12))
    # 和室の 3 枚の引き戸（2 枚は開けて重ねる）と、押入・収納の折れ戸
    for i, q in enumerate((900, 960, 2660)):
        k = i % 3
        x = 2612 + 27 * k
        p.box(f"和室の引き戸 {i + 1}", "door", FL + 6, HEAD - 5, R(x, q, x + 22, q + 890))
    leaf = lambda a, b, n: [(a + (b - a) * k / n + 3, a + (b - a) * (k + 1) / n - 3) for k in range(n)]
    p.box("押入の戸", "door", FL + 8, 2292, *[R(a, 4412, b, 4442) for a, b in leaf(250, 2450, 4)])
    p.box("洋室 1 の収納の戸", "door", FL + 8, 2292, *[R(a, 8058, b, 8088) for a, b in leaf(250, 2750, 4)])
    p.box("洋室 2 の収納の戸", "door", FL + 8, 2292, *[R(a, 8258, b, 8288) for a, b in leaf(5900, 7000, 2)])
    p.box("戸の取っ手", "steel", 1000, 1200, *[R(x - 6, q, x + 6, q + s * 26) if s > 0 else R(x - 6, q - 26, x + 6, q)
          for x, q, s in ((750, 4414, -1), (1950, 4414, -1), (830, 8086, 1), (2170, 8086, 1), (6420, 8286, 1), (6480, 8286, 1))])  # fmt: skip
    # 浴室の折れ戸（曇りガラス）
    p.box("浴室の戸の枠", "steel", FL, HEAD, R(1530, 6000, 1575, 6025), R(1530, 6695, 1575, 6720))
    p.box("浴室の戸", "glass", FL + 10, HEAD - 10, R(1200, 6028, 1545, 6040), R(1200, 6060, 1545, 6072))
    return p


# ------------------------------------------------------------ 住設
def kitchen(api, flip):
    p = new_part(api, "Kitchen", flip)
    # 対面カウンター（リビング側は板張り）
    p.box("台輪", "black", FL, FL + 90, R(4760, 4000, 7098, 4680))
    p.box("引き出しの箱", "cabinet", FL + 90, 930, R(4740, 3980, 7098, 4720))
    for i, x in enumerate((5300, 5900, 6500)):
        p.cut("z", -4725, -4712, f"引き出しの縦の目地 {i + 1}", rect(X(x - 3), FL + 95, X(x + 3), 925))
    p.cut("z", -4725, -4700, "引き出しの手掛け", *[rect(X(4745), y, X(7095), y + 14) for y in (450, 700, 900)])
    p.box("リビング側の板", "walnut", FL, 930, R(4720, 3950, 7098, 3985))
    p.box("側板", "walnut", FL, 930, R(4700, 3950, 4745, 4725))
    p.box("天板", "counter", 925, 965, R(4690, 3900, 7098, 4750, 6))
    p.cut("y", 760, 970, "シンク", R(5080, 4180, 5830, 4600, 50), color="steel")
    p.lathe("排水口", "steel", 5450, 4390, [(0, 755), (55, 755), (55, 768), (0, 768)])
    x = X(5450)
    p.sweep(("x", x, path((950, -4120), (1190, -4120), via((1190 + 78, -4120 - 78 + 32), (1270, -4230)), (1240, -4275))),
            ("y", 950, circle(x, -4120, 13)), "水栓", "steel")  # fmt: skip
    p.lathe("水栓の根元", "steel", 5450, 4120, [(0, 960), (28, 960), (26, 1000), (0, 1000)])
    p.box("コンロ", "black", 960, 971, R(6230, 4170, 6980, 4640, 12))
    p.box(
        "コンロの輪",
        "steel",
        968,
        973,
        *[
            s
            for c, q, r in ((6420, 4430, 95), (6790, 4430, 95), (6605, 4260, 60))
            for s in (C(c, q, r), C(c, q, r - 5))
        ],
    )
    p.lathe("鍋", "blanket2", 6420, 4430, [(0, 973), (100, 973), (110, 985), (110, 1090), (0, 1090)])
    p.lathe(
        "鍋のふた", "blanket2", 6420, 4430, [(0, 1085), (113, 1085), (105, 1105), (14, 1118), (18, 1142), (0, 1142)]
    )
    p.box("換気扇", "steel", 1700, 1780, R(6200, 4000, 7098, 4650, 10))
    p.box("換気扇の筒", "steel", 1770, CEIL, R(6480, 4180, 7098, 4470))
    # 背面: 食器棚・つり戸棚・冷蔵庫
    p.box("背面の台輪", "black", FL, FL + 80, R(5010, 5810, 6140, 6195))
    p.box("背面の箱", "cabinet", FL + 80, 910, R(4990, 5770, 6160, 6195))
    p.cut("z", -5780, -5764, "背面の目地", *[rect(X(x - 3), FL + 85, X(x + 3), 905) for x in (5280, 5575, 5870)])
    p.box("背面の天板", "counter", 905, 940, R(4980, 5750, 6170, 6195, 4))
    p.box("つり戸棚", "cabinet", 1650, 2350, R(4990, 5850, 6160, 6195))
    p.cut("z", -5860, -5846, "つり戸棚の目地", *[rect(X(x - 3), 1655, X(x + 3), 2345) for x in (5380, 5770)])
    p.box("電子レンジ", "black", 938, 1230, R(5030, 5800, 5500, 6150, 15))
    p.box("炊飯器", "white", 938, 1130, R(5620, 5830, 5880, 6120, 60))
    p.box("冷蔵庫", "white", FL + 15, 1930, R(4235, 5500, 4925, 6185, 25))
    p.cut(
        "z",
        -5512,
        -5495,
        "冷蔵庫の目地",
        rect(X(4230), 950, X(4930), 958),
        rect(X(4230), 600, X(4930), 608),
        rect(X(4577), 958, X(4584), 1925),
    )
    # 食品庫の棚
    for i, y in enumerate((500, 900, 1300, 1700, 2100)):
        p.box(f"食品庫の棚 {i + 1}", "oak", y, y + 22, R(5205, 6900, W - 105, 7195))
    return p


def wet(api, flip):
    """浴室・洗面所・トイレ・玄関の収納・収納の棚。"""
    p = new_part(api, "Wet", flip)
    p.box("浴槽", "white", FL, FL + 560, R(105, 5305, 860, 7295, 20))
    p.cut("y", FL + 110, FL + 565, "浴槽の内側", R(180, 5400, 790, 7050, 170), color="white")
    p.box("お湯", "water", FL + 105, FL + 430, R(185, 5405, 785, 7045, 165))
    p.box("洗い場の台", "counter", FL + 560, FL + 600, R(1000, 5305, 1495, 5480, 20))
    p.box("浴室の鏡", "mirror", 1000, 1900, R(1080, 5302, 1380, 5312))
    p.box("シャワーのバー", "steel", 1000, 2000, C(960, 5350, 11))
    p.slab_x("シャワーの頭", "steel", 935, 985, rect(1880, -5470, 1925, -5340))
    # 洗面所: 洗濯機と洗面台
    p.box("洗濯機の防水パン", "white", FL, FL + 60, R(1615, 5315, 2275, 5955, 30))
    p.box("洗濯機", "white", FL + 55, FL + 1050, R(1640, 5320, 2250, 5920, 45))
    z = -5920
    p.extrude("z", z - 6, z + 5, "洗濯機の扉", "steel", circle(X(1945), 640, 205))
    p.extrude("z", z - 10, z + 5, "洗濯機の窓", "black", circle(X(1945), 640, 160))
    p.box("洗面台の箱", "walnut", 350, 800, R(1650, 6830, 2650, 7295))
    p.box("洗面台の天板", "counter", 795, 830, R(1640, 6800, 2660, 7295, 5))
    p.lathe("洗面ボウル", "white", 2150, 7030, [(0, 828), (120, 828), (185, 940), (178, 940), (115, 842), (0, 842)])
    p.sweep(("x", X(2150), path((830, -7245), (1000, -7245), via((1040, -7230), (1050, -7190)), (1050, -7130))),
            ("y", 830, circle(X(2150), -7245, 11)), "洗面の水栓", "steel")  # fmt: skip
    p.box("洗面の鏡", "mirror", 1050, 1950, R(1650, 7270, 2650, 7297))
    # トイレ: 奥（東）にタンク
    p.box("便器", "white", FL, 400, slot((X(5100), -7750), (X(5350), -7750), 150))
    p.box("便器の縁", "white", 390, 500, slot((X(5010), -7750), (X(5350), -7750), 185))
    p.box("便座のふた", "counter", 495, 525, slot((X(5015), -7750), (X(5350), -7750), 188))
    p.box("トイレのタンク", "white", 490, 900, R(5470, 7560, 5695, 7940, 30))
    p.box("手洗いの棚", "walnut", 850, 885, R(4950, 8060, 5698, 8197))
    p.box("紙巻き器", "steel", 800, 830, R(4930, 7303, 5090, 7400))
    # 玄関の収納: 上下に分けて、間に飾り棚
    p.box("下駄箱（下）", "door", 330, 1000, R(4115, 10105, 4498, 11215))
    p.box("下駄箱（上）", "door", 1450, 2350, R(4115, 10105, 4498, 11215))
    p.hole_x(
        "下駄箱の目地",
        4110,
        4122,
        *[rect(y0, -q - 3, y1, -q + 3) for q in (10475, 10845) for y0, y1 in ((335, 995), (1455, 2345))],
    )
    p.box("飾り棚の板", "walnut", 995, 1020, R(4110, 10105, 4498, 11215))
    p.lathe("花瓶", "blanket", 4310, 10400, [(0, 1018), (45, 1018), (70, 1090), (30, 1190), (36, 1215), (0, 1215)])
    p.revolve("y", None, "花", "leaf", center=(X(4310), -10400), ball=(1300, 95))
    # 収納の中: 枕棚とハンガーパイプ
    for n, x0, x1, q0, _q1 in (("洋室 1", 105, 2895, 7405, 7995), ("洋室 2", 5805, W - 105, 7305, 8195)):
        p.box(f"{n}の枕棚", "oak", 1950, 1975, R(x0, q0, x1, q0 + 420))
        p.slab_x(f"{n}のパイプ", "steel", x0, x1, circle(1850, -(q0 + 300), 14))
    p.box("押入の中段", "oak", 850, 880, R(105, 4520, 2595, 5195))
    for i, y in enumerate((600, 1000, 1400, 1800)):
        p.box(f"物入の棚 {i + 1}", "oak", y, y + 22, R(4600, 6305, 5095, 7195))
    # バルコニー: 室外機・物干し・避難ハッチ
    p.box("室外機", "white", 60, 660, R(6350, -480, 7050, -180, 15))
    p.box("室外機の足", "black", 25, 65, R(6420, -470, 6470, -190), R(6930, -470, 6980, -190))
    zf = 480
    p.extrude(
        "z",
        zf - 3,
        zf + 8,
        "室外機の網",
        "steel",
        *[s for r in (230, 180, 130, 80) for s in (circle(X(6640), 360, r), circle(X(6640), 360, r - 12))],
    )
    p.box("避難ハッチ", "steel", 25, 42, R(250, -1500, 950, -800, 20))
    return p


# ------------------------------------------------------------ 家具
def wave(x0, x1, q, n, sag=30, t=10, axis="z"):
    """カーテンのひだ（円弧をつないだ波）。axis = 掛ける壁の向き。"""
    at = (lambda a, b: (X(a), -b)) if axis == "z" else (lambda a, b: (X(b), -a))
    xs = [x0 + (x1 - x0) * k / n for k in range(n + 1)]
    run = lambda xs, q, s: [
        via(at((a + b) / 2, q + s * sag * (-1) ** (round((min(a, b) - x0) / (x1 - x0) * n))), at(b, q))
        for a, b in zip(xs, xs[1:])
    ]
    return chain(at(x0, q), *run(xs, q, 1), at(x1, q + t), *run(xs[::-1], q + t, 1))


def chair(p, name, x, q, face, seat="leather"):
    """食卓の椅子。face = 座った人の向き（+1 = 東、-1 = 西）。"""
    f = face
    p.soft(name + "の座", seat, x - 215, q - 215, x + 215, q + 215, 505, 550, 60, 18)
    legs = [(x + a * 175, q + b * 175) for a in (1, -1) for b in (1, -1)]
    p.box(name + "の脚", "walnut", FL, 510, *[C(a, b, 15) for a, b in legs])
    p.box(name + "の背の柱", "walnut", 500, 900, *[C(x - f * 200, q + b * 170, 14) for b in (1, -1)])
    p.box(
        name + "の背",
        "walnut",
        780,
        930,
        L(
            (x - f * 218, q - 210),
            (x - f * 190, q - 210),
            (x - f * 215, q),
            (x - f * 190, q + 210),
            (x - f * 218, q + 210),
            (x - f * 245, q),
        ),
    )


def living(api, flip):
    p = new_part(api, "Living", flip)
    p.box("ラグ", "rug", FL, FL + 14, R(3500, 350, 5900, 2350, 30))
    # ソファ（東のテレビを向く）
    p.box("ソファの脚", "black", FL + 10, FL + 120, *[C(x, q, 18) for x in (3350, 4080) for q in (480, 2320)])
    p.soft("ソファの台", "sofa", 3280, 420, 4150, 2380, FL + 110, FL + 280, 50, 15)
    p.soft("ソファの背", "sofa", 3260, 420, 3480, 2380, FL + 270, FL + 700, 70, 60)
    for i, q in enumerate((410, 2210)):
        p.soft(f"ソファの肘 {i + 1}", "sofa", 3486, q, 4150, q + 180, FL + 150, FL + 520, 60, 50)
    for i, q in enumerate((595, 1405)):
        p.soft(f"座のクッション {i + 1}", "sofa", 3486, q, 4180, q + 800, FL + 270, FL + 420, 60, 40)
    p.soft("クッション 1", "cushion", 3490, 640, 3640, 1040, FL + 410, FL + 760, 60, 50)
    p.soft("クッション 2", "blanket", 3490, 1790, 3640, 2170, FL + 410, FL + 740, 60, 50)
    p.lathe(
        "ローテーブル",
        "walnut",
        5000,
        1400,
        [(0, FL + 370), (420, FL + 370), (430, FL + 385), (420, FL + 400), (0, FL + 400)],
    )
    p.box(
        "ローテーブルの脚",
        "black",
        FL + 12,
        FL + 375,
        *[C(5000 + 300 * math.cos(t), 1400 + 300 * math.sin(t), 14) for t in (0.5, 2.6, 4.7)],
    )
    p.box("本 1", "book2", FL + 398, FL + 425, R(4880, 1180, 5130, 1360))
    p.box("本 2", "book3", FL + 423, FL + 445, R(4900, 1190, 5110, 1350))
    p.lathe(
        "カップ",
        "white",
        5120,
        1560,
        [(0, FL + 398), (34, FL + 398), (40, FL + 480), (35, FL + 480), (30, FL + 410), (0, FL + 410)],
    )
    # テレビと台
    p.box("テレビ台", "walnut", FL + 120, FL + 420, R(6680, 420, W - 110, 2280, 8))
    p.hole_x("テレビ台の目地", 6675, 6690, *[rect(FL + 125, -q - 3, FL + 415, -q + 3) for q in (885, 1350, 1815)])
    p.box("テレビ台の脚", "black", FL, FL + 125, *[R(x, q, x + 40, q + 40) for x in (6720, 7000) for q in (470, 2190)])
    p.box("テレビ", "black", FL + 480, FL + 1230, R(6880, 680, 6915, 2020, 8))
    p.box("テレビの足", "black", FL + 415, FL + 490, R(6820, 1150, 6980, 1550))
    # 食卓（短い辺を台所のカウンターに付ける）
    p.box("食卓", "walnut", FL + 700, FL + 732, R(5000, 2350, 5850, 3890, 30))
    p.box("食卓の脚", "black", FL, FL + 705, *[R(x, q, x + 45, q + 45) for x in (5040, 5765) for q in (2400, 3790)])
    for i, (x, q, f) in enumerate(((4830, 2750, 1), (4830, 3450, 1), (6020, 2750, -1), (6020, 3450, -1))):
        chair(p, f"椅子 {i + 1}", x, q, f)
    for i, (x, q) in enumerate(((5170, 2750), (5170, 3450), (5680, 2750), (5680, 3450))):
        p.lathe(
            f"皿 {i + 1}",
            "white",
            x,
            q,
            [(0, FL + 730), (80, FL + 730), (125, FL + 748), (120, FL + 752), (78, FL + 738), (0, FL + 738)],
        )
    p.lathe(
        "食卓の花瓶",
        "pot",
        5425,
        3100,
        [(0, FL + 730), (40, FL + 730), (62, FL + 800), (28, FL + 900), (33, FL + 920), (0, FL + 920)],
    )
    p.revolve("y", None, "食卓の花", "leaf", center=(X(5425), -3100), ball=(FL + 1010, 100))
    # 観葉植物（南東の角）
    p.lathe(
        "鉢", "pot", 6800, 2700, [(0, FL), (130, FL), (170, FL + 330), (150, FL + 330), (145, FL + 300), (0, FL + 300)]
    )
    p.box("幹", "trunk", FL + 290, FL + 1100, C(6800, 2700, 14))
    for i, (dx, dq, y, r) in enumerate(((-30, 0, 1350, 235), (-120, 90, 1130, 170), (60, -100, 1160, 170))):
        p.revolve("y", None, f"葉 {i + 1}", "leaf", center=(X(6800 + dx), -(2700 + dq)), ball=(FL + y, r))
    return p


def japanese(api, flip):
    """和室の家具: 座卓・座布団・飾り棚。"""
    p = new_part(api, "Japanese", flip)
    p.box("座卓", "walnut", FL + 330, FL + 365, R(750, 1450, 1850, 2250, 30))
    p.box(
        "座卓の脚", "walnut", FL + 10, FL + 335, *[R(x, q, x + 60, q + 60) for x in (800, 1740) for q in (1500, 2140)]
    )
    for i, (x, q) in enumerate(((1300, 1080), (1300, 2620), (430, 1850), (2170, 1850))):
        p.soft(
            f"座布団 {i + 1}",
            "blanket" if i % 2 else "blanket2",
            x - 260,
            q - 260,
            x + 260,
            q + 260,
            FL + 10,
            FL + 65,
            50,
            24,
        )
    p.lathe("湯のみ", "stone", 1100, 1800, [(0, FL + 363), (30, FL + 363), (34, FL + 440), (0, FL + 440)])
    p.box("飾り棚", "oak", FL + 10, FL + 450, R(110, 3850, 1000, 4180, 6))
    p.lathe(
        "和室の花瓶",
        "book2",
        350,
        4010,
        [(0, FL + 448), (45, FL + 448), (75, FL + 560), (28, FL + 680), (34, FL + 700), (0, FL + 700)],
    )
    p.revolve("y", None, "和室の花", "leaf", center=(X(350), -4010), ball=(FL + 790, 105))
    return p


def bed(p, name, x0, q0, x1, q1, head, blanket, n):
    """ベッド。head = 枕の側（"w" / "n"）、n = 枕の数。"""
    p.box(
        f"{name}のベッドの脚",
        "black",
        FL,
        FL + 90,
        *[C(x, q, 25) for x in (x0 + 90, x1 - 90) for q in (q0 + 90, q1 - 90)],
    )
    p.box(f"{name}のベッドの台", "walnut", FL + 80, FL + 230, R(x0, q0, x1, q1, 20))
    p.soft(f"{name}のマットレス", "linen", x0 + 25, q0 + 25, x1 - 25, q1 - 25, FL + 220, FL + 430, 60, 40)
    if head == "w":
        p.box(f"{name}のヘッドボード", "walnut", FL + 80, FL + 900, R(x0 - 40, q0 - 20, x0 + 12, q1 + 20, 8))
        p.soft(f"{name}の掛け布団", blanket, x0 + 620, q0 - 10, x1 + 5, q1 + 10, FL + 250, FL + 485, 70, 45)
        w = (q1 - q0) / n
        for i in range(n):
            p.soft(
                f"{name}の枕 {i + 1}",
                "white",
                x0 + 70,
                q0 + w * i + 60,
                x0 + 480,
                q0 + w * (i + 1) - 60,
                FL + 425,
                FL + 540,
                70,
                50,
            )
    else:
        p.box(f"{name}のヘッドボード", "walnut", FL + 80, FL + 900, R(x0 - 15, q1 - 12, x1 + 15, q1 + 30, 8))
        p.soft(f"{name}の掛け布団", blanket, x0 - 10, q0 - 5, x1 + 10, q1 - 620, FL + 250, FL + 485, 70, 45)
        w = (x1 - x0 - 80) / n
        for i in range(n):
            a = x0 + 40 + w * i
            label = f"{name}の枕" + (f" {i + 1}" if n > 1 else "")
            p.soft(label, "white", a + 90, q1 - 480, a + w - 90, q1 - 70, FL + 425, FL + 540, 70, 50)


def bedrooms(api, flip):
    p = new_part(api, "Bedrooms", flip)
    bed(p, "洋室 1", 160, 9650, 2160, 11050, "w", "blanket", 2)
    for i, q in enumerate((9230, 11180)):
        p.box(f"ナイトテーブル {i + 1}", "walnut", FL, FL + 430, R(130, q, 530, q + 350, 15))
        p.lathe(
            f"スタンドの足 {i + 1}",
            "steel",
            330,
            q + 175,
            [(0, FL + 428), (70, FL + 428), (70, FL + 440), (10, FL + 450), (10, FL + 640), (0, FL + 640)],
        )
        p.lathe(
            f"スタンドの傘 {i + 1}",
            "lamp",
            330,
            q + 175,
            [(0, FL + 620), (120, FL + 620), (85, FL + 800), (0, FL + 800)],
        )
    p.box("洋室 1 の絵", "walnut", 1500, 2000, R(100, 10000, 122, 10700))
    p.box("洋室 1 の絵の紙", "blanket", 1535, 1965, R(118, 10035, 126, 10665))
    # 洋室 2（子ども部屋）
    bed(p, "洋室 2", 6100, 9750, W - 120, 11760, "n", "blanket2", 1)
    p.box("机", "oak", FL + 690, FL + 720, R(4610, 10120, 5210, 11280, 10))
    p.box("机の脚", "white", FL, FL + 695, *[R(x, q, x + 35, q + 35) for x in (4630, 5150) for q in (10150, 11215)])
    p.box("机の引き出し", "white", FL + 250, FL + 692, R(4640, 10880, 5180, 11220))
    p.box("画面", "black", FL + 800, FL + 1130, R(4720, 10350, 4745, 10880, 6))
    p.box("画面の足", "steel", FL + 718, FL + 830, R(4680, 10570, 4735, 10660))
    p.lathe(
        "机の椅子の足",
        "black",
        5480,
        10600,
        [(0, FL), (250, FL), (250, FL + 25), (30, FL + 60), (30, FL + 400), (0, FL + 400)],
    )
    p.soft("机の椅子の座", "book2", 5260, 10380, 5700, 10820, FL + 390, FL + 460, 90, 25)
    p.soft("机の椅子の背", "book2", 5650, 10400, 5710, 10800, FL + 450, FL + 850, 25, 20)
    p.box("本棚", "oak", FL, FL + 1250, R(6780, 8420, W - 105, 9420))
    for i in range(3):
        y = FL + 40 + 400 * i
        p.hole_x(f"本棚の棚 {i + 1}", 6770, 7060, rect(y, -9390, y + 370, -8450))
    for i in range(3):
        y, q = FL + 39 + 400 * i, 8470
        groups = {"book1": [], "book2": [], "book3": [], "white": []}
        for k in range(18 - 4 * i):
            w = 28 + 9 * ((k * 7 + i * 3) % 4)
            groups[("book1", "book2", "white", "book3")[(k * 5 + i) % 4]].append((q, w, 200 + 25 * ((k * 3 + i) % 5)))
            q += w + 3
        for c, items in groups.items():
            for h in sorted({it[2] for it in items}):
                p.box(f"本 {i + 1} {c} {h}", c, y, y + h, *[R(6850, a, 7058, a + w) for a, w, hh in items if hh == h])
    return p


def curtains(api, flip):
    p = new_part(api, "Curtains", flip)
    for name, y0, q, sag, n, (a, b), (c, d) in (
        ("リビング", FL + 15, 262, 30, 9, (2860, 3420), (6290, 6850)),
        ("洋室 1", 850, D - 270, 25, 7, (640, 980), (2220, 2560)),
        ("洋室 2", 850, D - 270, 25, 7, (5250, 5560), (6540, 6850)),
    ):
        p.box(f"{name}のカーテン", "curtain", y0, 2182, wave(a, b, q, n, sag), wave(c, d, q, n, sag))
        p.box(f"{name}のレール", "steel", 2186, 2206, R(a - 10, q - 13, d + 10, q + 27))
    return p


BUILDERS = (shell, finish, ceiling, windows, doors, kitchen, wet, living, japanese, bedrooms, curtains)
NAMES = (
    "Shell",
    "Finish",
    "Ceiling",
    "Windows",
    "Doors",
    "Kitchen",
    "Wet",
    "Living",
    "Japanese",
    "Bedrooms",
    "Curtains",
)


def main():
    api = new_api()
    P = make_parts(api, HERE, [(f, flip) for f in BUILDERS for flip in (False, True)])
    a = Asm(api, "Unit_asm")
    base = a.add(P["Shell"])
    for n in NAMES[1:]:
        a.seat(a.add(P[n]), base)
    a.report()
    save(api, HERE, {"Unit_asm": a})


if __name__ == "__main__":
    main()
