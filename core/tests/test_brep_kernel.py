"""自前のカーネル（`--kernel brep`。docs/KERNEL.md）を、本体の API から通しで使う。今の段階は押し出しとブーリアン。"""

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


def test_what_it_cannot_do_yet_is_an_error_not_a_wrong_shape():
    call = sketched(App("brep"), ("rect", [[0, 0], [10, 6]]))
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=2)
    edge = st["mesh"]["edge_names"][0]
    st = call("feature.add", type="fillet", edges=[edge], radius=1)
    assert st["tree"][-1]["state"] == "error" and "対応していません" in st["tree"][-1]["message"]
