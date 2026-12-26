"""スポーツカーの色を変える例: 配色の失敗例。面ごと・フィーチャーごとに、手当たりしだいに違う色を付ける。

    python Data/SportsCar/build_multicolor.py     （先に build_car.py。色を変えない部品はその CAD データをそのまま使う）

色は面ごとに付くので、色を変えたい所に幅 2 mm の溝を切って面を分ける。元からあるパネルの継ぎ目も境に使う。
色は PALETTE を順に使うだけで、組み合わせは何も考えていない。
"""

from itertools import cycle

import build_car as car
from build_car import *

PALETTE = [
    "#ff2d95", "#19e3d1", "#ffd400", "#6a2be2", "#ff6a00", "#22c13a", "#1f5bff", "#c8ff00", "#e01b24", "#8fd3ff", "#8b4a1f", "#ffb3d9",
]  # fmt: skip
LINE = 2.0  # 溝の幅
BELLY = 400.0  # ドアの上下の境の高さ
# 上から見た線（左側。X, Z）: 屋根の後ろの中央と、後ろのフェンダーの境
BACK = [(745, -560), (690, -900), (610, -1400), (560, -1800), (530, -2200)]
# 横から見た線（高さ, Z）: ドアの線の続き（前の上・後ろの線と吸気口の間）、後ろのフェンダーの帯
DOOR = (
    [(684, 641), (760, 622), (840, 600)],
    [(420, -436), (450, -450), (495, -466)],
    [(640, -656), (670, -648), (700, -637)],
)
BAR = [(752, -560), (806, -900), (826, -1320), (800, -1750), (768, -1700), (786, -1320), (766, -900)]


def body(api):
    p = car.body(api)
    p.cut("y", 560, 1000, "ボンネットの後ろの線", rect(-642, 930, 642, 930 + LINE), color="black")
    p.cut("z", 960, 2400, "前の真ん中の線", rect(-LINE / 2, 100, LINE / 2, 1000), color="black")
    p.cut("z", -2200, 900, "屋根の真ん中の線", rect(-LINE / 2, 700, LINE / 2, 1300), color="black")
    for s, side in ((1, "左"), (-1, "右")):
        outer = lambda x, s=s: sorted((s * x, s * 1100))
        p.cut("y", 560, 1000, f"背の線（{side}）", band(LINE, *[(s * x, z) for x, z in BACK]), color="black")
        p.cut("x", *outer(620), f"ドアの線の続き（{side}）", *[band(LINE, *q) for q in DOOR], color="black")
        p.cut("x", *outer(700), f"ドアの上下の境（{side}）", rect(BELLY, -1000, BELLY + LINE, 660), color="black")
        p.cut("x", *outer(560), f"帯の線（{side}）", spline(*BAR), spline(*inset(BAR, LINE)), color="black")
    return clash(p, faces=("屋根", "車体"))


def clash(p, faces=(), keep=()):
    """フィーチャーごとに次の色を付ける。faces に挙げたフィーチャーは、面ごとに変える。keep は元の色のまま。"""
    p.name += "Multicolor"
    colors = cycle(PALETTE)
    ids = {}
    for f in p.call("doc.state")["tree"]:
        ids[f["name"]] = f["id"]
        if f["type"] not in ("sketch", "plane") and f["name"] not in keep:
            p.call("appearance.set", color=next(colors), feature=f["id"])
    if faces:  # 大きい面から順に。主な面どうしは必ず違う色になる
        m, colors = p.mesh(), cycle(PALETTE)
        tri = m["positions"][m["indices"].reshape(-1, 3)]
        area = np.linalg.norm(np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]), axis=1)
        size = np.bincount(m["face_of_triangle"], area, len(m["face_names"]))
        for i in np.argsort(-size):
            if m["face_names"][i].startswith(tuple(ids[name] + "/" for name in faces)):
                p.call("appearance.set", color=next(colors), face=m["face_names"][i])
    return p


def mirrors(api):
    return [clash(p) for p in car.mirrors(api)]


def wheel_front(api):
    return clash(car.wheel_front(api), keep=("タイヤ", "溝"))


def wheel_rear(api):
    return clash(car.wheel_rear(api), keep=("タイヤ", "溝"))


def trim(api):
    return clash(car.trim(api))


if __name__ == "__main__":
    api = new_api()
    P = make_parts(api, HERE, [body, mirrors, wheel_front, wheel_rear, trim])
    for name in ("Body", "MirrorL", "MirrorR", "WheelF", "WheelR", "Trim"):
        P[name] = P[name + "Multicolor"]
    assemble(api, P, "Car_multicolor")
