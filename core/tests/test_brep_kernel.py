"""自前のカーネル（`--kernel brep`。docs/KERNEL.md）を、本体の API から通しで使う。線・円弧・スプラインの断面の
押し出し・回転・スイープ・ロフトと、ブーリアン・フィレット・面取り・シェル・抜き勾配。"""

import math

import pytest
from helpers import App


def sketched(api, *shapes):
    doc = api.call("doc.new", {"name": "Own"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": doc, **p})
    call("sketch.new", plane={"plane": "Top"})
    for kind, points in shapes:
        call("sketch.add", kind=kind, points=points)
    call("sketch.end")
    return call


def test_a_plate_with_a_hole_through_the_api(tmp_path):
    call = sketched(App("brep"), ("rect", [[0, 0], [10, 6]]), ("circle", [[5, 3], [7, 3]]))
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=2)
    area = 60 - 4 * math.pi
    assert st["tree"][-1]["state"] == "ok" and st["volume"] == pytest.approx(2 * area, rel=1e-12)
    faces = st["mesh"]["face_names"]
    assert len(faces) == 7 and {"Extrude1/start", "Extrude1/end"} <= set(faces)
    assert len(st["mesh"]["edge_names"]) == 14
    # 寸法を変えても、面の名前は変わらない
    st = call("feature.edit", id="Extrude1", key="distance", value=5)
    assert st["volume"] == pytest.approx(5 * area, rel=1e-12) and st["mesh"]["face_names"] == faces


def test_touching_outlines_and_a_cut_through_the_api():
    """辺で接する 2 つの輪郭は 1 つの立体になり、カットの縁には両方の面の名前が付く。"""
    shapes = ("rect", [[0, 0], [40, 20]]), ("rect", [[40, 0], [60, 20]])
    call = sketched(App("brep"), *shapes)
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=5)
    assert st["volume"] == pytest.approx(60 * 20 * 5) and len(st["mesh"]["face_names"]) == 6
    call("sketch.new", plane={"face": "Extrude1/end"})
    call("sketch.add", kind="circle", points=[[5, 5], [7, 5]])
    call("sketch.end")
    st = call("feature.add", type="extrude", sketch="Sketch2", distance=5, op="cut")
    assert st["tree"][-1]["state"] == "ok"
    assert st["volume"] == pytest.approx(6000 - 20 * math.pi, rel=1e-9)
    assert "E[Extrude1/start|Extrude2/side/C2]" in "".join(st["mesh"]["edge_names"])


def test_a_turned_part_with_a_cross_hole_through_the_api():
    """円すいと円弧を含む断面を回し、横から穴をあける。"""
    call = App("brep").call
    doc = call("doc.new", {"name": "Own"})["doc"]
    on = lambda m, **p: call(m, {"doc": doc, **p})
    on("sketch.new", plane={"plane": "Front"})
    on("sketch.add", kind="line", points=[[0, 0], [0, 20]], construction=True)
    outline = [[4, 0], [12, 0], [8, 10], [4, 10]]
    for p, q in zip(outline, outline[1:] + outline[:1], strict=True):
        on("sketch.add", kind="line", points=[p, q])
    on("sketch.end")
    st = on("feature.add", type="revolve", sketch="Sketch1", axis_line="L3", angle=360)
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    solid = math.pi * 10 * (12**2 + 12 * 8 + 8**2) / 3 - math.pi * 4**2 * 10
    assert st["volume"] == pytest.approx(solid, rel=1e-12)
    on("sketch.new", plane={"plane": "Front"})
    on("sketch.add", kind="circle", points=[[0, 4], [2, 4]])
    on("sketch.end")
    st = on("feature.add", type="extrude", sketch="Sketch2", distance=30, op="cut", end="mid")
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    assert solid - math.pi * 4 * 24 < st["volume"] < solid - math.pi * 4 * 10


def test_a_bent_pipe_through_the_api():
    """折れ角のある線の経路に、丸い断面を通す。"""
    call = App("brep").call
    doc = call("doc.new", {"name": "Own"})["doc"]
    on = lambda m, **p: call(m, {"doc": doc, **p})
    on("sketch.new", plane={"plane": "Front"})
    on("sketch.add", kind="line", points=[[0, 0], [30, 0]])
    on("sketch.add", kind="line", points=[[30, 0], [30, 20]])
    on("sketch.end")
    on("sketch.new", plane={"plane": "Right"})
    on("sketch.add", kind="circle", points=[[0, 0], [2, 0]])
    on("sketch.end")
    st = on("feature.add", type="sweep", sketch="Sketch2", path="Sketch1")
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    assert st["volume"] == pytest.approx(math.pi * 4 * 50, rel=1e-9)
    names = set(st["mesh"]["face_names"])
    # 角の前後の管は、どちらの端に接するかで見分ける
    pipes = {f"Sweep1/side/C2{{Sweep1/{end}}}" for end in ("start", "end")}
    assert names == {"Sweep1/start", "Sweep1/end"} | pipes


def test_a_spline_outline_through_the_api():
    """閉じたスプラインの柱に、縦と横から丸い穴をあける。"""
    shapes = ("spline", [[0, 0], [20, -4], [30, 10], [15, 18], [0, 0]]), ("circle", [[15, 8], [18, 8]])
    call = sketched(App("brep"), *shapes)
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=5)
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    five = st["volume"]
    assert five > 0 and {"Extrude1/start", "Extrude1/end"} < set(st["mesh"]["face_names"])
    st = call("feature.edit", id="Extrude1", key="distance", value=10)
    assert st["volume"] == pytest.approx(2 * five, rel=1e-9)
    # 横から切り抜いた分だけ減る
    call("sketch.new", plane={"plane": "Front"})
    call("sketch.add", kind="circle", points=[[15, 5], [17, 5]])
    call("sketch.end")
    st = call("feature.add", type="extrude", sketch="Sketch2", distance=100, op="cut", end="mid")
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    assert 2 * five - math.pi * 4 * 24 < st["volume"] < 2 * five - math.pi * 4 * 8


def test_rounded_and_bevelled_edges_through_the_api():
    """上の縁を全部丸め、下の縁を 1 本面取りする。"""
    call = sketched(App("brep"), ("rect", [[0, 0], [10, 6]]))
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=5)
    top = [n for n in st["mesh"]["edge_names"] if "Extrude1/end" in n]
    st = call("feature.add", type="fillet", edges=top, radius=1)
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    removed = 32 * (1 - math.pi / 4) - 4 * (5 / 3 - math.pi / 2)
    assert st["volume"] == pytest.approx(300 - removed, rel=1e-9)
    assert sum("Fillet1/fillet/" in n for n in st["mesh"]["face_names"]) == 4
    bottom = next(n for n in st["mesh"]["edge_names"] if "Extrude1/start" in n)
    before = st["volume"]
    st = call("feature.add", type="chamfer", edges=[bottom], distance=0.5)
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    assert before - 0.125 * 10.01 < st["volume"] < before


def test_a_square_lofted_to_a_circle_through_the_api():
    """四角から円へつなぎ、横から穴をあける。"""
    call = App("brep").call
    doc = call("doc.new", {"name": "Own"})["doc"]
    on = lambda m, **p: call(m, {"doc": doc, **p})
    st = on("feature.add", type="plane", base={"plane": "Top"}, offset=15)
    far = st["tree"][-1]["id"]
    for plane, kind, points in (
        ({"plane": "Top"}, "rect", [[-10, -10], [10, 10]]),
        ({"feature": far}, "circle", [[0, 0], [5, 0]]),
    ):
        on("sketch.new", plane=plane)
        on("sketch.add", kind=kind, points=points)
        on("sketch.end")
    st = on("feature.add", type="loft", sections=["Sketch1", "Sketch2"])
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    # 角と、円の 45° の点をつなぐ。断面積は高さの 2 次式で、積分すると 高さ/3 ×（四角 + 混ざりの項 + 円）
    assert st["volume"] == pytest.approx(5 * (400 + 400 * math.sqrt(2) / math.pi + 25 * math.pi), rel=1e-6)
    names = set(st["mesh"]["face_names"])
    assert len(names) == 6 and {"Loft1/start", "Loft1/end"} <= names
    before = st["volume"]
    on("sketch.new", plane={"plane": "Front"})
    on("sketch.add", kind="circle", points=[[0, 7], [2, 7]])
    on("sketch.end")
    st = on("feature.add", type="extrude", sketch="Sketch3", distance=40, op="cut", end="mid")
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    assert before - math.pi * 4 * 20 < st["volume"] < before - math.pi * 4 * 11


def test_a_rounded_tray_through_the_api():
    """角を丸めた箱を、丸みより厚い壁のシェルにする。内側の面は、外側の面の名前から決まる。"""
    call = sketched(App("brep"), ("rect", [[0, 0], [20, 16]]))
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=10)
    posts = [n for n in st["mesh"]["edge_names"] if "Extrude1/start" not in n and "Extrude1/end" not in n]
    call("feature.add", type="fillet", edges=posts, radius=1)
    st = call("feature.add", type="shell", faces=["Extrude1/end"], thickness=2)
    assert st["tree"][-1]["state"] == "ok", st["tree"][-1]
    assert st["volume"] == pytest.approx((320 - 4 + math.pi) * 10 - 16 * 12 * 8, rel=1e-9)
    walls = [n for n in st["mesh"]["face_names"] if n.startswith("Shell1/wall/")]
    assert len(walls) == 5


def test_what_it_cannot_do_yet_is_an_error_not_a_wrong_shape():
    call = sketched(App("brep"), ("rect", [[0, 0], [10, 6]]))
    call("feature.add", type="extrude", sketch="Sketch1", distance=2)
    st = call("feature.add", type="shell", faces=["Extrude1/end"], thickness=4)
    assert st["tree"][-1]["state"] == "error" and "対応していません" in st["tree"][-1]["message"]
