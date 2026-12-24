"""STEP の読み書き（D89）。実カーネルが要る。"""

import numpy as np
import pytest
from helpers import App, RpcError, make_part, needs_real_kernel


@pytest.fixture(params=["solidcore", "brep"])
def api(request):
    return App(request.param)


def block(api, name="Block"):
    """40 x 20 x 10 の板に、半径 4 の貫通穴。"""
    d = make_part(api, "rect", [[0, 0], [40, 20]], 10, name)
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[10, 10], [14, 10]]})
    api.call("sketch.end", {"doc": d})
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch2", "op": "cut", "end": "through_both"})
    assert st["tree"][-1]["state"] == "ok", st["tree"]
    return d


@needs_real_kernel
def test_part_round_trip_stays_editable(api, tmp_path):
    d = block(api, "板")
    api.call("appearance.set", {"doc": d, "color": "#336699"})
    before = api.call("appearance.set", {"doc": d, "face": "Extrude1/end", "color": "#00ff00"})
    r = api.call("doc.export", {"doc": d, "path": str(tmp_path / "板.step")})
    assert r["files"] == [str(tmp_path / "板.step")]

    st = api.call("doc.open", {"path": r["path"]})
    assert (st["name"], st["kind"], st["path"], st["warnings"]) == ("板", "part", None, [])
    assert [(t["type"], t["state"]) for t in st["tree"]] == [("import", "ok")]
    assert st["volume"] == pytest.approx(before["volume"], rel=1e-9)
    assert st["appearance"]["part"] == "#336699" and list(st["appearance"]["faces"].values()) == ["#00ff00"]
    # 穴の円筒面に、同心の合致を付けられる
    asm, pin = api.call("asm.new")["doc"], make_part(api, "circle", [[0, 0], [4, 0]], 25, "Pin")
    for part in (st["doc"], pin):
        api.call("asm.add", {"doc": asm, "part": part})
    ends = lambda f: {"doc": asm, "a": ["板<1>", f], "b": ["Pin<1>", "Extrude1/side/C2"]}
    round_faces = [
        f
        for f in st["mesh"]["face_names"]
        if "concentric" in [t["type"] for t in api.call("asm.mate_options", ends(f))["types"]]
    ]
    assert len(round_faces) == 1
    placed = api.call("asm.mate", {**ends(round_faces[0]), "type": "concentric"})["components"][1]
    assert placed["position"][:2] == pytest.approx([10, 10])
    # 色を付けた面は上面。普通の立体なので、面にスケッチしてカットし、角を丸められる
    (top,) = st["appearance"]["faces"]
    new = st["doc"]
    on_top = api.call("sketch.new", {"doc": new, "plane": {"face": top}})["sketch"]["plane"]
    assert on_top["origin"][2] == pytest.approx(10)
    api.call("sketch.add", {"doc": new, "kind": "circle", "points": [[0, 0], [2, 0]]})
    api.call("sketch.end", {"doc": new})
    cut = api.call("feature.add", {"doc": new, "type": "extrude", "sketch": "Sketch1", "op": "cut", "distance": 3})
    assert cut["tree"][-1]["state"] == "ok", cut["tree"]
    edge = next(e for e in cut["mesh"]["edge_names"] if top in e)
    assert (
        api.call("feature.add", {"doc": new, "type": "fillet", "edges": [edge], "radius": 0.5})["tree"][-1]["state"]
        == "ok"
    )
    # 保存して開き直しても同じ形
    saved = api.call("doc.save", {"doc": new, "path": str(tmp_path / "b.usda")})
    volume = api.call("doc.state", {"doc": new})["volume"]
    again = App(st["kernel"])
    assert again.call("doc.open", {"path": saved["path"]})["volume"] == pytest.approx(volume)


@needs_real_kernel
def test_assembly_round_trip(api, tmp_path):
    a, plate, pin = (
        api.call("asm.new")["doc"],
        block(api, "Plate"),
        make_part(api, "circle", [[0, 0], [4, 0]], 25, "Pin"),
    )
    api.call("asm.add", {"doc": a, "part": plate})
    api.call("asm.add", {"doc": a, "part": pin, "position": [10, 10, 5]})
    api.call("asm.add", {"doc": a, "part": pin, "position": [60, 0, 0]})
    # 2 本目のピンは、板の側面に付けて寝かせる
    side = next(f for f in api.call("doc.state", {"doc": plate})["mesh"]["face_names"] if "/side/L" in f)
    api.call("asm.mate", {"doc": a, "type": "coincident", "a": ["Plate<1>", side], "b": ["Pin<2>", "Extrude1/start"]})
    r = api.call("doc.export", {"doc": a, "path": str(tmp_path / "asm.stp")})
    assert r["objects"] == 3

    old, n = api.call("doc.state", {"doc": a})["components"], len(api.call("doc.list"))
    assert not np.allclose(np.reshape(old[2]["matrix"], (4, 4))[:3, :3], np.eye(3), atol=0.1)
    st = api.call("doc.open", {"path": r["path"]})
    assert st["kind"] == "assembly" and len(api.call("doc.list")) == n + 3  # 同じ部品は 1 つのパートを共有する
    new = st["components"]
    assert [c["id"] for c in new] == [c["id"] for c in old] and all(c["fixed"] for c in new)
    for c, was in zip(new, old):
        assert np.allclose(c["matrix"], was["matrix"], atol=1e-9)
    assert api.call("doc.unsaved", {"doc": st["doc"]}) == []


@needs_real_kernel
def test_errors(api, tmp_path):
    bad = tmp_path / "bad.step"
    bad.write_text("hello")
    with pytest.raises(RpcError, match="bad.step を読めません"):
        api.call("doc.open", {"path": str(bad)})
    with pytest.raises(RpcError, match="形状がありません"):
        api.call("doc.export", {"doc": api.call("doc.new")["doc"], "path": str(tmp_path / "e.step")})
    d = block(api)
    stl = api.call("doc.export", {"doc": d, "path": str(tmp_path / "m.stl")})["path"]
    mesh = api.call("doc.open", {"path": stl})["doc"]
    with pytest.raises(RpcError, match="メッシュ"):
        api.call("doc.export", {"doc": mesh, "path": str(tmp_path / "m.step")})


def test_kernel_without_step(tmp_path):
    api = App("prism")
    d = make_part(api, "rect", [[0, 0], [4, 2]], 1, "B")
    with pytest.raises(RpcError, match="対応していません"):
        api.call("doc.export", {"doc": d, "path": str(tmp_path / "e.step")})
