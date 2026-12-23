"""穴ウィザード（D57）: 位置・名前・規格の寸法・パターン・エラー。形（体積）は test_part_real_kernel.py で見る。"""

import pytest
from helpers import App, RpcError, needs_real_kernel

pytestmark = needs_real_kernel


@pytest.fixture
def plate():
    api = App("solidcore")
    d = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [60, 40]]})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 20})
    return api, d


def hole_sketch(api, d, pts):
    api.call("sketch.new", {"doc": d, "plane": {"face": "Extrude1/end"}})
    st = None
    for p in pts:
        st = api.call("sketch.add", {"doc": d, "kind": "point", "points": [p]})
    sid = (st or api.call("doc.state", {"doc": d}))["sketch"]["id"]
    api.call("sketch.end", {"doc": d})
    return sid


def node(st, fid):
    return next(t for t in st["tree"] if t["id"] == fid)


def test_standard_sizes(plate):
    api, d = plate
    sk = hole_sketch(api, d, [[15, 20]])

    def sizes(kind, size):
        st = api.call("feature.add", {"doc": d, "type": "hole", "sketch": sk, "kind": kind, "size": size, "depth": 12})
        params = api.call("feature.params", {"doc": d, "id": st["created"][0]})["params"]
        return {x["key"]: x["value"] for x in params if "diameter" in x["key"] or x["key"] == "cbore_depth"}

    assert sizes("cbore", "M6") == {"diameter": 6.6, "cbore_diameter": 11.0, "cbore_depth": 6.5}
    assert sizes("tap", "M8") == {"diameter": 6.8}
    assert sizes("csink", "M4") == {"diameter": 4.5, "csink_diameter": 9.4}


def test_hole_positions_names_and_options(plate):
    api, d = plate
    sk = hole_sketch(api, d, [[15, 20], [45, 20]])
    st = api.call("feature.add", {"doc": d, "type": "hole", "sketch": sk, "kind": "cbore", "size": "M8", "depth": 12})
    h = st["created"][0]
    assert node(st, h)["state"] in ("ok", "warning"), node(st, h)
    faces = st["mesh"]["face_names"]
    assert f"{h}/side/cbore_wall" in faces and f"{h}~2/side/cbore_wall" in faces  # 点ごとに 1 つ
    p = api.call("feature.params", {"doc": d, "id": h})
    vals = {x["key"]: x["value"] for x in p["params"]}
    assert (vals["diameter"], vals["cbore_diameter"], vals["cbore_depth"], vals["depth"]) == (9.0, 14.0, 8.6, 12.0)
    assert "csink_diameter" not in vals and {m["key"] for m in p["option_meta"]} == {"kind", "size", "end", "reverse"}
    api.call("feature.set", {"doc": d, "id": h, "key": "size", "value": "M5"})
    vals = {x["key"]: x["value"] for x in api.call("feature.params", {"doc": d, "id": h})["params"]}
    assert (vals["diameter"], vals["cbore_diameter"]) == (5.5, 9.5)
    api.call("feature.set", {"doc": d, "id": h, "key": "kind", "value": "csink"})
    vals = {x["key"]: x["value"] for x in api.call("feature.params", {"doc": d, "id": h})["params"]}
    assert vals["csink_diameter"] == 10.4 and "cbore_diameter" not in vals
    api.call("feature.edit", {"doc": d, "id": h, "key": "diameter", "value": 6})
    assert api.call("feature.params", {"doc": d, "id": h})["options"]["size"] == "custom"
    st = api.call("feature.set", {"doc": d, "id": h, "key": "end", "value": "through"})
    keys = {x["key"] for x in api.call("feature.params", {"doc": d, "id": h})["params"]}
    assert "depth" not in keys and "tip_angle" not in keys


def test_hole_pattern_and_errors(plate):
    api, d = plate
    sk = hole_sketch(api, d, [[10, 10]])
    st = api.call("feature.add", {"doc": d, "type": "hole", "sketch": sk, "kind": "tap", "size": "M5", "depth": 10})
    h = st["created"][0]
    st = api.call(
        "feature.add",
        {"doc": d, "type": "lpattern", "seeds": [h], "direction": {"axis": "X"}, "spacing": 20, "count": 3},
    )
    assert node(st, st["created"][0])["state"] in ("ok", "warning"), node(st, st["created"][0])
    empty = hole_sketch(api, d, [])
    st = api.call("feature.add", {"doc": d, "type": "hole", "sketch": empty, "kind": "simple", "size": "M4"})
    assert node(st, st["created"][0])["state"] == "error"
    with pytest.raises(RpcError):
        api.call("feature.add", {"doc": d, "type": "hole", "sketch": sk, "kind": "nope"})
    with pytest.raises(RpcError):
        api.call("feature.add", {"doc": d, "type": "hole", "sketch": "Extrude1"})
