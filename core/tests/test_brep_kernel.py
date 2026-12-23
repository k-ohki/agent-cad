"""自前のカーネル（`--kernel brep`。docs/KERNEL.md）を、本体の API から通しで使う。今の段階は押し出しだけ。"""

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


def test_what_it_cannot_do_yet_is_an_error_not_a_wrong_shape():
    api = App("brep")
    call = sketched(api, ("rect", [[0, 0], [10, 6]]), ("rect", [[10, 0], [20, 6]]))
    st = call("feature.add", type="extrude", sketch="Sketch1", distance=2)
    assert st["tree"][-1]["state"] == "error" and "まだ" in st["tree"][-1]["message"]
