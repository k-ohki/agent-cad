"""スポーツカーの色を変える例: シジュウカラの配色。

    python Data/SportsCar/build_shijukara.py     （先に build_car.py。色の変わらない部品はその文書をそのまま使う）

車の前を頭に見立てる: 黒い頭（ボンネット）・白い頬（前のフェンダー）・黄緑の背（屋根と後ろの中央）・青灰の翼と白い帯（ドアと後ろのフェンダー）・
白い腹（ドアの下）。色は面ごとに付くので、色の変わる所に幅 2 mm の溝を切って面を分け、面のある場所（zone）で色を決める。
"""

import build_car as car
from build_car import *

BLACK, WHITE, GREEN, BLUE = "#15171b", "#f1f2ee", "#a3ad3f", "#71869b"
COLORS["paint"] = BLACK  # 面ごとに塗らない所（ミラーなど）は、頭の色
LINE = 2.0  # 溝の幅
BELLY = 400.0  # 腹と翼の境の高さ
COLLAR = 500.0  # 頭と体の境（Z）
# 上から見た線（左側。X, Z）: 頬の内側、背と翼の境
CHEEK = [(1100, 690), (860, 715), (725, 830), (668, 1050), (664, 1300), (720, 1480), (860, 1545), (1100, 1570)]
BACK = [(745, -560), (690, -900), (610, -1400), (560, -1800), (530, -2200)]
# 横から見た、翼の白い帯の上の縁と下の縁（高さ, Z）
BAR = [(752, -560), (806, -900), (826, -1320), (800, -1750)], [(768, -1700), (786, -1320), (766, -900)]


def zone(x, y, z):
    """車体の表面の点の色。"""
    x = abs(x)
    inner, zs = zip(*CHEEK)
    if zs[0] < z < zs[-1] and x > np.interp(z, zs, inner):
        return WHITE
    if z > COLLAR:
        return BLACK
    if y < BELLY:
        return WHITE
    edge, zs = zip(*BACK[::-1])
    if z < BACK[0][1] and x < np.interp(z, zs, edge):
        return GREEN
    high, low = (np.interp(z, *zip(*sorted((b, a) for a, b in side))) for side in (BAR[0], [BAR[0][0], *BAR[1]]))
    return WHITE if -1700 < z < -620 and low < y < high else BLUE


def body(api):
    p = car.body(api)
    p.name = "BodyShijukara"
    ring = [*BAR[0], *BAR[1]]
    for s, side in ((1, "左"), (-1, "右")):
        outer = lambda x, s=s: sorted((s * x, s * 1100))
        line = lambda pts, s=s: band(LINE, *[(s * x, z) for x, z in pts])
        p.cut("y", 0, 1000, f"頬の線（{side}）", line(CHEEK), color="black")
        p.cut("y", 560, 1000, f"背の線（{side}）", line(BACK), color="black")
        p.cut("x", *outer(700), f"腹の線（{side}）", rect(BELLY, -1000, BELLY + LINE, 705), color="black")
        p.cut("x", *outer(620), f"襟の線（{side}）", rect(BELLY - 300, COLLAR, 830, COLLAR + LINE), color="black")
        p.cut("x", *outer(560), f"翼の帯の線（{side}）", spline(*ring), spline(*inset(ring, LINE)), color="black")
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
        p.name += "Shijukara"
    return pair


if __name__ == "__main__":
    api = new_api()
    P = make_parts(api, HERE, [body, mirrors])
    for name in ("Body", "MirrorL", "MirrorR"):
        P[name] = P[name + "Shijukara"]
    assemble(api, P, "Car_shijukara")
