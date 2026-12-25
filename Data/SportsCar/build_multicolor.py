"""スポーツカーの色を変える例: 車体を 4 色に塗り分ける。

    python Data/SportsCar/build_multicolor.py     （先に build_car.py。色の変わらない部品はその文書をそのまま使う）

黒 = ボンネット、白 = 前のフェンダー・はな・ドアの下、黄緑 = 屋根と後ろの中央、青灰 = ドアと後ろのフェンダー（白い帯が入る）。
色は面ごとに付くので、色の変わる所に幅 2 mm の溝を切って面を分け、面のある場所（zone）で色を決める。元からあるパネルの継ぎ目も境に使う。
"""

import build_car as car
from build_car import *

BLACK, WHITE, GREEN, BLUE = "#15171b", "#f1f2ee", "#a3ad3f", "#71869b"
COLORS["paint"] = WHITE  # 面ごとに塗らない所（ミラーなど）
LINE = 2.0  # 溝の幅
BELLY = 400.0  # 青灰と、ドアの下の白との境の高さ
# 上から見た線（X, Z）: ボンネットの縁（build_car.py の「ボンネットの線」の右半分）と後ろの端、黄緑と青灰の境（左側）
HOOD_EDGE, HOOD_END = [(640, 930), (585, 1240), (470, 1650), (250, 1960), (0, 2030)], 930
BACK = [(745, -560), (690, -900), (610, -1400), (560, -1800), (530, -2200)]
# 横から見た線（高さ, Z）: ドアの前の線の続き、後ろのフェンダーの白い帯の上の縁と下の縁
DOOR = [(684, 641), (760, 622), (840, 600)]
BAR = [(752, -560), (806, -900), (826, -1320), (800, -1750)], [(768, -1700), (786, -1320), (766, -900)]


def zone(x, y, z):
    """車体の表面の点の色。"""
    x = abs(x)
    edge, zs = zip(*HOOD_EDGE)
    if z > HOOD_END and x < np.interp(z, zs, edge, right=0):
        return BLACK
    if z > DOOR[0][1] or y < BELLY:
        return WHITE
    edge, zs = zip(*BACK[::-1])
    if z < BACK[0][1] and x < np.interp(z, zs, edge):
        return GREEN
    high, low = (np.interp(z, *zip(*sorted((b, a) for a, b in side))) for side in (BAR[0], [BAR[0][0], *BAR[1]]))
    return WHITE if -1700 < z < -620 and low < y < high else BLUE


def body(api):
    p = car.body(api)
    p.name = "BodyMulticolor"
    ring = [*BAR[0], *BAR[1]]
    p.cut("y", 560, 1000, "ボンネットの後ろの線", rect(-642, HOOD_END, 642, HOOD_END + LINE), color="black")
    for s, side in ((1, "左"), (-1, "右")):
        outer = lambda x, s=s: sorted((s * x, s * 1100))
        p.cut("y", 560, 1000, f"背の線（{side}）", band(LINE, *[(s * x, z) for x, z in BACK]), color="black")
        p.cut("x", *outer(620), f"ドアの前の線の続き（{side}）", band(LINE, *DOOR), color="black")
        p.cut("x", *outer(700), f"ドアの下の色の境（{side}）", rect(BELLY, -1000, BELLY + LINE, 660), color="black")
        p.cut("x", *outer(560), f"白い帯の線（{side}）", spline(*ring), spline(*inset(ring, LINE)), color="black")
    paint(p)
    return p


def paint(p):
    """屋根は黄緑、車体の外板は、面のいちばん広い所の色にする。"""
    ids = {f["name"]: f["id"] for f in p.call("doc.state")["tree"]}
    p.call("appearance.set", color=GREEN, feature=ids["屋根"])
    m = p.mesh()
    tri = m["positions"][m["indices"].reshape(-1, 3)]
    area = np.linalg.norm(np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]), axis=1)
    faces = {}
    for i, name in enumerate(m["face_names"]):
        if name.startswith(ids["車体"] + "/side/S"):  # S = 上と横の曲面（L は床）
            on = m["face_of_triangle"] == i
            votes = dict.fromkeys((BLACK, WHITE, GREEN, BLUE), 0.0)
            for q, w in zip(tri[on].mean(1), area[on]):
                votes[zone(*q)] += w
            faces.setdefault(max(votes, key=votes.get), []).append(name)
    for color, names in faces.items():
        p.call("appearance.set", color=color, faces=names)


def mirrors(api):
    pair = car.mirrors(api)
    for p in pair:
        p.name += "Multicolor"
    return pair


if __name__ == "__main__":
    api = new_api()
    P = make_parts(api, HERE, [body, mirrors])
    for name in ("Body", "MirrorL", "MirrorR"):
        P[name] = P[name + "Multicolor"]
    assemble(api, P, "Car_multicolor")
