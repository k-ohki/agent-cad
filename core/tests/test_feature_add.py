"""フィーチャーを作るときの引数と、3D に出す寸法。"""

import math

import pytest
from helpers import App, RpcError, names, needs_real_kernel

pytestmark = needs_real_kernel


def test_feature_add_arguments_and_missing_ids():
    api = App("solidcore")
    d = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [10, 5]]})
    # ほかの種類の引数（distance）は無視する。どの種類にも無い引数はエラー
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "radius": 3})
    assert st["created"] == ["Extrude1"]
    with pytest.raises(RpcError):
        api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "nope": 1})
    with pytest.raises(RpcError):
        api.call("feature.add", {"doc": d, "type": "nope"})
    with pytest.raises(RpcError, match="Nope1"):
        api.call("feature.params", {"doc": d, "id": "Nope1"})


def test_fillet_created_before_choosing_edges():
    """ボタンを先に押したとき: 空の一覧で作り、あとからエッジを足す（D87）。"""
    api = App("solidcore")
    d = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [10, 5]]})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1"})
    edge = names(api, d)[0]
    for t in ("fillet", "chamfer"):
        with pytest.raises(RpcError, match="選んでください"):  # 書き忘れ（AI やスクリプト）はその場でエラー
            api.call("feature.add", {"doc": d, "type": t})
        fid = api.call("feature.add", {"doc": d, "type": t, "edges": []})["created"][0]
        state = lambda st, fid=fid: next(x for x in st["tree"] if x["id"] == fid)
        assert "選んでください" in state(api.call("doc.state", {"doc": d}))["message"]
        api.call("view.rollback", {"doc": d, "id": fid})
        st = api.call("feature.set", {"doc": d, "id": fid, "key": "edges", "value": [edge, edge], "keep_view": True})
        assert state(st)["state"] == "rolled_back"  # 選んでいる間は、作る前の形を見せ続ける
        assert api.call("feature.params", {"doc": d, "id": fid})["options"]["edges"] == [edge]
        assert state(api.call("view.rollback", {"doc": d}))["state"] == "ok"
        api.call("feature.delete", {"doc": d, "id": fid})


def test_feature_dims_in_3d():
    """3D に出す寸法（D88）: 測っている 2 点の間隔が寸法の値と同じで、使っているスケッチの寸法も付く。"""
    api = App("solidcore")
    d = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Top"}})
    st = api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [40, 20]]})
    line = next(e["id"] for e in st["sketch"]["entities"] if e["type"] == "line")
    api.call("sketch.dimension", {"doc": d, "refs": [line]})
    add = lambda type, **p: api.call("feature.add", {"doc": d, "type": type, **p})["created"][0]

    def spans(fid):
        r = api.call("feature.dims", {"doc": d, "id": fid})
        for q in r["dims"]:
            if "a" in q:
                assert math.dist(q["a"], q["b"]) == pytest.approx(q["value"])
        return {q["key"] for q in r["dims"] if "a" in q}, {q["key"] for q in r["dims"]}, r["sketches"]

    ext = add("extrude", sketch="Sketch1", distance=12)
    lined, _, sketches = spans(ext)
    assert lined == {"distance"} and sketches[0]["id"] == "Sketch1" and len(sketches[0]["constraints"]) == 1
    for end in ("mid", "through"):  # 中間平面も両端の間、全貫通は距離を使わないので出さない
        api.call("feature.set", {"doc": d, "id": ext, "key": "end", "value": end})
        assert spans(ext)[0] == ({"distance"} if end == "mid" else set())
    api.call("feature.set", {"doc": d, "id": ext, "key": "end", "value": "blind"})
    assert spans(add("plane", base={"plane": "Top"}, offset=7, reverse=True))[0] == {"offset"}
    lined, keys, _ = spans(add("lpattern", seeds=[ext], direction={"axis": "X"}, spacing=60, count=3))
    assert lined == {"spacing"} and keys == {"spacing", "count"}
    edge = names(api, d)[0]
    assert spans(add("fillet", edges=[edge], radius=1))[:2] == (set(), {"radius"})
    r = api.call("feature.dims", {"doc": d, "id": "Sketch1"})
    assert not r["dims"] and len(r["sketches"]) == 1
