"""スプライン・楕円・文字と、ロフト・抜き勾配・リブ（実カーネル。D104〜D108）。"""

import math

import pytest
from helpers import App, names, states


@pytest.fixture
def part():
    api = App("brep")
    return Part(api, api.call("doc.new", {"name": "Shapes"})["doc"])


class Part:
    def __init__(self, api, doc):
        self.api, self.doc = api, doc

    def __call__(self, method, **params):
        return self.api.call(method, {"doc": self.doc, **params})

    def faces(self):
        return names(self.api, self.doc, "face")


def sketch(call, plane, *shapes):
    """スケッチを描いて ID を返す。shapes は (種類, 点, ほかの引数)。"""
    where = plane if isinstance(plane, dict) else {"plane": plane}
    call("sketch.new", plane=where)
    for kind, points, *more in shapes:
        call("sketch.add", kind=kind, points=points, **(more[0] if more else {}))
    return call("sketch.end")["tree"][-1]["id"]


def level(call, offset):
    return {"feature": call("feature.add", type="plane", offset=offset)["tree"][-1]["id"]}


def ok(st):
    assert set(states(st).values()) <= {"ok", "warning"}, [t["message"] for t in st["tree"]]
    return st


def box(call, w, h, d):
    s = sketch(call, "Front", ("rect", [[0, 0], [w, h]]))
    return ok(call("feature.add", type="extrude", sketch=s, distance=d))


def test_splines_and_ellipses_make_single_walls(part):
    s = sketch(part, "Front", ("ellipse", [[0, 0], [20, 0], [3, 10]]))
    st = ok(part("feature.add", type="extrude", sketch=s, distance=5))
    assert st["volume"] == pytest.approx(math.pi * 20 * 10 * 5, rel=1e-6)
    assert len(part.faces()) == 3
    # 開いたスプラインを線で閉じ、フィレットまで付ける
    s = sketch(part, "Front", ("spline", [[40, 0], [50, 6], [60, 0], [70, 6]]))
    part("sketch.begin", id=s)
    st = part("doc.state")
    spline = next(e for e in st["sketch"]["entities"] if e["type"] == "spline")
    first, last = spline["points"][0], spline["points"][-1]
    assert len(spline["paths"][0]) == 10
    part("sketch.add", kind="polyline", points=[last, [70, 20], [40, 20], first], closed=False)
    part("sketch.end")
    st = ok(part("feature.add", type="extrude", sketch=s, distance=5, op="new"))
    assert len(part.faces()) == 6
    edge = f"E[Extrude2/end|Extrude2/side/{spline['id']}]"
    ok(part("feature.add", type="fillet", edges=[edge], radius=0.5))


def test_text_is_embossed_and_can_be_edited(part):
    before = box(part, 60, 20, 5)["volume"]
    s = sketch(part, {"face": "Extrude1/end"}, ("text", [[30, 5]], {"text": "Ab8", "height": 8, "align": "center"}))
    st = ok(part("feature.add", type="extrude", sketch=s, distance=1))
    raised = st["volume"] - before
    assert 20 < raised < 200
    part("sketch.begin", id=s)
    text = next(e for e in part("doc.state")["sketch"]["entities"] if e["type"] == "text")
    assert text["text"] == "Ab8" and "outline" not in text and len(text["paths"]) > 10
    part("sketch.text", id=text["id"], height=4)
    st = ok(part("sketch.end"))
    assert st["volume"] - before == pytest.approx(raised / 4, rel=1e-3)
    # 彫り込み
    st = ok(part("feature.set", id="Extrude2", key="op", value="cut"))
    assert st["volume"] - before == pytest.approx(-raised / 4, rel=1e-3)


def test_loft_between_sketches(part):
    a = sketch(part, "Front", ("crect", [[0, 0], [10, 10]]))
    b = sketch(part, level(part, 15), ("circle", [[0, 0], [5, 0]]))
    st = ok(part("feature.add", type="loft", sections=[a, b]))
    # 角と、円の 45° の点をつなぐ。断面積は高さの 2 次式で、積分すると 高さ/3 ×（四角 + 混ざりの項 + 円）
    assert st["volume"] == pytest.approx(5 * (400 + 400 * math.sqrt(2) / math.pi + 25 * math.pi), rel=1e-6)
    c = sketch(part, level(part, 30), ("ellipse", [[0, 0], [12, 0], [0, 6]]))
    part("feature.reorder", ids=["Loft1"])
    st = ok(part("feature.set", id="Loft1", key="sections", value=[a, b, c]))
    smooth = st["volume"]
    st = ok(part("feature.set", id="Loft1", key="straight", value=True))
    assert st["volume"] != pytest.approx(smooth, rel=1e-3)
    with pytest.raises(Exception, match="断面にできません"):
        part("feature.set", id="Loft1", key="sections", value=["Loft1"])


def test_a_loft_can_be_hollowed(part):
    a = sketch(part, "Front", ("ellipse", [[0, 0], [12, 0], [0, 7]]))
    b = sketch(part, level(part, 30), ("circle", [[0, 0], [6, 0]]))
    ok(part("feature.add", type="loft", sections=[a, b]))
    st = ok(part("feature.add", type="shell", faces=["Loft1/end"], thickness=0.01))
    # ごく薄い壁の体積は、底と側面の面積 × 厚さ。側面は、だ円のまわりの長さと傾きから、台形の帯として数値積分する
    steps, side = 2000, 0.0
    for k in range(steps):
        t = 2 * math.pi * (k + 0.5) / steps
        for m in range(20):
            z = (m + 0.5) / 20
            x, y = 12 - 6 * z, 7 - z
            along = (-x * math.sin(t), y * math.cos(t), 0.0)
            up = (-6 * math.cos(t) / 30, -1 * math.sin(t) / 30, 1.0)
            n = (along[1], -along[0], along[0] * up[1] - along[1] * up[0])
            side += math.hypot(*n) * (2 * math.pi / steps) * (30 / 20)
    assert st["volume"] == pytest.approx(0.01 * (side + math.pi * 12 * 7), rel=3e-3)


def test_loft_between_leaning_planes_and_different_corners(part):
    # 正面と右側面に立つ同じ四角をまっすぐつなぐ: 切り口は、(10, 0)・(20, 0)・(0, 20)・(0, 10) の台形
    a = sketch(part, "Front", ("rect", [[10, -5], [20, 5]]))
    b = sketch(part, "Right", ("rect", [[10, -5], [20, 5]]))
    st = ok(part("feature.add", type="loft", sections=[a, b], straight=True))
    assert st["volume"] == pytest.approx((200 - 50) * 10, rel=1e-6)
    assert len(part.faces()) == 6
    # 四角から三角へ: 余った角は、三角の辺を 1 本、2 つに分ける
    three = sketch(part, level(part, 30), ("polygon", [[0, 0], [8, 0]], {"sides": 3}))
    part("feature.reorder", ids=["Loft1"])
    st = ok(part("feature.set", id="Loft1", key="sections", value=[a, three]))
    assert len(part.faces()) == 6


def test_drafted_extrusions(part):
    s = sketch(part, "Front", ("crect", [[0, 0], [10, 10]]), ("circle", [[0, 0], [3, 0]]))
    st = ok(part("feature.add", type="extrude", sketch=s, distance=10, draft=3))
    lean = math.tan(math.radians(3)) * 10
    outer = 10 / 3 * (400 + (20 - 2 * lean) ** 2 + 20 * (20 - 2 * lean))
    hole = math.pi * 10 / 3 * (9 + (3 + lean) ** 2 + 3 * (3 + lean))
    assert st["volume"] == pytest.approx(outer - hole, rel=1e-5)
    # 両側へ
    st = ok(part("feature.set", id="Extrude1", key="end", value="mid"))
    lean = math.tan(math.radians(3)) * 5
    outer = 10 / 3 * (400 + (20 - 2 * lean) ** 2 + 20 * (20 - 2 * lean))
    hole = math.pi * 10 / 3 * (9 + (3 + lean) ** 2 + 3 * (3 + lean))
    assert st["volume"] == pytest.approx(outer - hole, rel=1e-5)
    st = ok(part("feature.set", id="Extrude1", key="draft_outward", value=True))
    assert st["volume"] > 4000 - math.pi * 90


def test_drafted_walls_may_run_into_each_other(part):
    """太さ 4 の足の付いた L。足の壁どうしは途中で出会い、足だけが低くなる。"""
    corners = [[0, 0], [30, 0], [30, 4], [12, 4], [12, 20], [0, 20]]
    s = sketch(part, "Front", ("polyline", corners))
    tall, angle = 12, 14
    rate = math.tan(math.radians(angle))
    full = 240 * tall - 64 * rate * tall**2 / 2 + 4 * rate**2 * tall**3 / 3
    wanted = full + 18 * 4 * (2 / rate) / 2
    st = ok(part("feature.add", type="extrude", sketch=s, distance=tall, draft=angle))
    assert st["volume"] == pytest.approx(wanted, rel=1e-6)
    walls = [f for f in part.faces() if "/side/" in f]
    assert len(walls) == 6 and "Extrude1/end" in part.faces()
    # できた壁は、後のフィーチャーでも名前で指せる
    edge = next(n for n in names(part.api, part.doc, "edge") if "Extrude1/end" in n)
    assert ok(part("feature.add", type="fillet", edges=[edge], radius=0.5))["volume"] < wanted
    part("edit.undo")
    # あとから付ける抜き勾配でも、同じ形になる
    part("feature.edit", id="Extrude1", key="draft", value=0)
    st = ok(part("feature.add", type="draft", faces=walls, neutral={"face": "Extrude1/start"}, angle=angle))
    assert st["volume"] == pytest.approx(wanted, rel=1e-6)
    # 口まで無くなる角度は断る
    st = part("feature.edit", id="Draft1", key="angle", value=30)
    assert states(st)["Draft1"] == "error" and st["volume"] == pytest.approx(240 * tall + 72 * tall)


def crescent(slant, r):
    """水平に中へ延びる辺と、壁に沿って `slant` だけ外へ倒れた辺と、両方に触れる半径 r の円とにはさまれた所の (面積, 角からの横のモーメント)。"""
    half = (math.pi / 2 + slant) / 2
    reach, far, fan = r / math.tan(half), r / math.sin(half), math.pi / 2 - half
    center = far * (math.sin(slant) - 1) / (2 * math.cos(half))
    # 角・触れる点・中心の三角形 2 つから、中心の側の扇形を引く
    area = r * reach - r * r * fan
    moment = r * reach * (reach * (math.sin(slant) - 1) + 2 * center) / 6
    return area, moment - r * r * fan * center * (1 - 2 * r * math.sin(fan) / (3 * fan * far))


def test_rounding_the_mouths_of_a_drafted_post(part):
    """勾配付きの楕円の柱の口。壁の傾きが一定なので、丸みの断面はどこでも同じで、減る体積は口の縁の長さから出る。"""
    a, b, tall, lean = 8, 5, 10, math.radians(5)
    s = sketch(part, "Front", ("ellipse", [[0, 0], [a, 0], [0, b]]))
    plain = ok(part("feature.add", type="extrude", sketch=s, distance=tall, draft=5))["volume"]
    turns = [2 * math.pi * k / 1000 for k in range(1000)]
    around = sum(math.hypot(a * math.sin(t), b * math.cos(t)) for t in turns) * 2 * math.pi / 1000
    top, bottom = (next(n for n in names(part.api, part.doc, "edge") if k in n) for k in ("/end", "/start"))

    def removed(is_top, r):
        area, moment = crescent(lean if is_top else -lean, r)
        return area * (around - is_top * 2 * math.pi * tall * math.tan(lean)) + 2 * math.pi * moment

    st = ok(part("feature.add", type="fillet", edges=[top], radius=0.8))
    assert plain - st["volume"] == pytest.approx(removed(True, 0.8), rel=1e-4)
    ok(part("feature.set", id="Fillet1", key="edges", value=[top, bottom]))
    st = ok(part("feature.edit", id="Fillet1", key="radius", value=0.5))
    assert plain - st["volume"] == pytest.approx(removed(True, 0.5) + removed(False, 0.5), rel=1e-4)
    assert sum(n.startswith("Fillet1/fillet/") for n in part.faces()) == 2
    # 半径が、口の曲がり（長いほうの端で b²/a − 縮んだ分）より大きければ断って、元の形を残す
    st = part("feature.edit", id="Fillet1", key="radius", value=2.9)
    assert states(st)["Fillet1"] == "error" and st["volume"] == pytest.approx(plain)


def test_draft_on_chosen_faces(part):
    box(part, 20, 20, 10)
    s = next(e for e in part("feature.dims", id="Sketch1")["sketches"][0]["entities"] if e["type"] == "line")
    wall = f"Extrude1/side/{s['id']}"
    cut = math.tan(math.radians(5)) * 10 * 10 / 2 * 20
    for neutral in ({"face": "Extrude1/start"}, {"plane": "Front"}):
        st = ok(part("feature.add", type="draft", faces=[wall], neutral=neutral, angle=5))
        assert st["volume"] == pytest.approx(4000 - cut, rel=1e-6)
        part("edit.undo")
    st = ok(part("feature.add", type="draft", faces=[wall], neutral={"face": "Extrude1/end"}, angle=5, reverse=True))
    assert st["volume"] == pytest.approx(4000 + cut, rel=1e-6)


def test_a_rib_fills_up_to_the_walls(part):
    # L 字の断面を奥行き 20 に
    corners = [[0, 0], [40, 0], [40, 5], [5, 5], [5, 40], [0, 40]]
    s = sketch(part, "Front", ("polyline", corners))
    before = ok(part("feature.add", type="extrude", sketch=s, distance=20, end="mid"))["volume"]
    line = sketch(part, "Front", ("line", [[8, 22], [22, 8]]))
    st = ok(part("feature.add", type="rib", sketch=line, thickness=4))
    assert st["volume"] - before == pytest.approx(20 * 20 / 2 * 4, rel=1e-6)
    # 壁に届かない線
    open_line = sketch(part, "Front", ("line", [[8, 60], [22, 60]]))
    st = part("feature.add", type="rib", sketch=open_line, thickness=4)
    assert "届きません" in st["tree"][-1]["message"]


def test_ribs_between_round_walls_are_patterned(part):
    # 皿（底 + 円筒の壁）の中に軸。軸と壁の間のリブを、まわりに並べる
    s = sketch(part, "Front", ("circle", [[0, 0], [40, 0]]))
    part("feature.add", type="extrude", sketch=s, distance=30)
    s = sketch(part, {"face": "Extrude1/end"}, ("circle", [[0, 0], [36, 0]]), ("circle", [[0, 0], [8, 0]]))
    part("feature.add", type="extrude", sketch=s, distance=26, op="cut")
    before = ok(part("doc.state"))["volume"]
    s = sketch(part, "Top", ("line", [[15, -20], [30, -25]]))  # 平面（Top）の縦は −Z
    st = ok(part("feature.add", type="rib", sketch=s, thickness=3))
    one = st["volume"] - before
    assert one > 0
    side = [n for n in part.faces() if n.startswith("Rib1/")]
    assert {n.split("/")[1] for n in side} == {"side", "start", "end"}
    st = ok(part("feature.add", type="cpattern", seeds=["Rib1"], axis={"axis": "Z"}, count=6))
    assert st["volume"] - before == pytest.approx(6 * one, rel=1e-4)


def test_a_curved_rib(part):
    corners = [[0, 0], [60, 0], [60, 40], [55, 40], [55, 5], [5, 5], [5, 40], [0, 40]]
    s = sketch(part, "Front", ("polyline", corners))
    before = ok(part("feature.add", type="extrude", sketch=s, distance=20, end="mid"))["volume"]
    line = sketch(part, "Front", ("spline", [[10, 25], [30, 15], [50, 25]]))
    st = ok(part("feature.add", type="rib", sketch=line, thickness=4))
    assert 50 * 10 * 4 < st["volume"] - before < 50 * 25 * 4


def test_a_sweep_along_a_spline(part):
    path = sketch(part, "Front", ("spline", [[0, 100], [30, 120], [60, 90], [100, 100]]))
    part("sketch.begin", id=path)
    points = part("doc.state")["sketch"]["entities"]
    first = next(e for e in points if e["type"] == "spline")["paths"][0]
    part("sketch.end")
    assert len(first) == 10
    d = [first[1][0] - first[0][0], first[1][1] - first[0][1]]
    assert d[0] > 0
    profile = sketch(part, "Right", ("circle", [[0, 100], [0, 102]]))
    st = part("feature.add", type="sweep", sketch=profile, path=path, op="new")
    assert states(st)["Sweep1"] in ("ok", "warning"), st["tree"][-1]


def test_closed_splines_and_ellipses_are_sweep_paths(part):
    path = sketch(part, "Front", ("ellipse", [[0, 0], [30, 0], [0, 15]]))
    profile = sketch(part, "Top", ("circle", [[30, 0], [32, 0]]))
    st = ok(part("feature.add", type="sweep", sketch=profile, path=path))
    around = 145.3  # 楕円の周（30, 15）
    assert st["volume"] == pytest.approx(math.pi * 4 * around, rel=2e-3)


def test_free_curves_refuse_what_they_cannot_do(part):
    part("sketch.new", plane={"plane": "Front"})
    st = part("sketch.add", kind="spline", points=[[0, 0], [10, 5], [20, 0]])
    spline = st["created"][0]
    line = part("sketch.add", kind="line", points=[[10, -10], [10, 20]])["created"][0]
    for method, args in [
        ("sketch.trim", {"id": spline, "x": 5, "y": 3}),
        ("sketch.offset", {"ids": [spline], "distance": 1}),
        ("sketch.dimension", {"refs": [spline]}),
    ]:
        with pytest.raises(Exception, match="スプライン|寸法を付けられません"):
            part(method, **args)
    # 線は、スプラインとの交点で切れる
    st = part("sketch.trim", id=line, x=10, y=15)
    points = {e["id"]: e for e in st["sketch"]["entities"]}
    top = points[points[line]["p2"]]
    assert (top["x"], top["y"]) == (pytest.approx(10), pytest.approx(5))
    st = part(
        "sketch.mirror",
        ids=[spline],
        axis=part("sketch.add", kind="line", points=[[-5, -5], [-5, 5]], construction=True)["created"][0],
    )
    assert st["created"][0].startswith("S")
    # 楕円は、軸の直角を保つ
    st = part("sketch.add", kind="ellipse", points=[[0, 50], [20, 50], [0, 60]])
    ellipse = next(e for e in st["sketch"]["entities"] if e["id"] == st["created"][0])
    st = part("sketch.drag", point=ellipse["major"], x=10, y=70, final=True)
    at = {e["id"]: (e.get("x"), e.get("y")) for e in st["sketch"]["entities"]}
    (cx, cy), (ax, ay), (bx, by) = (at[ellipse[k]] for k in ("center", "major", "minor"))
    assert (ax - cx) * (bx - cx) + (ay - cy) * (by - cy) == pytest.approx(0, abs=1e-6)
    assert "Arial" in part.api.call("sketch.fonts", {}) or part.api.call("sketch.fonts", {})


def test_common_keeps_only_the_overlap(part):
    """共通部分（積。D116）: 重なった所だけが残り、面の名前と色は元のフィーチャーのもの。"""
    box(part, 40, 30, 20)
    plate = part("doc.state")["tree"][-1]["id"]
    s = sketch(part, "Front", ("circle", [[20, 15], [30, 15]]))
    st = ok(part("feature.add", type="extrude", sketch=s, distance=50, op="common"))
    cut = st["created"][0]
    assert st["volume"] == pytest.approx(math.pi * 100 * 20, rel=1e-6)
    faces = part.faces()
    assert {f"{plate}/start", f"{plate}/end"} <= set(faces) and any(f.startswith(cut) for f in faces)
    # 残っているのは元の範囲だけなので、繰り返せない
    with pytest.raises(Exception, match="共通部分は繰り返せません"):
        part("feature.add", type="lpattern", seeds=[cut], direction={"axis": "X"}, spacing=50, count=2)
    # あとから演算を変えられる。重ならなければ、そのフィーチャーだけがエラーになる
    st = part("feature.set", id=cut, key="op", value="add")
    assert st["volume"] == pytest.approx(1200 * 20 + math.pi * 100 * 30, rel=1e-6)
    far = sketch(part, "Front", ("circle", [[200, 0], [210, 0]]))
    st = part("feature.add", type="extrude", sketch=far, distance=5, op="common")
    bad = st["tree"][-1]
    assert bad["state"] == "error" and "重なっていません" in bad["message"]
