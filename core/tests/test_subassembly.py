"""サブアセンブリ・合致の式・部品の非表示・直線の「動かしてみる」（D109〜D112）。"""

import pytest
from helpers import App, RpcError, comp, make_part


@pytest.fixture
def nested():
    """台（10）に箱（4）を載せた「組」を、別の台の上に置いた「全体」。"""
    api = App("prism")
    base = make_part(api, "rect", [[0, 0], [20, 20]], 10, "Base")
    box = make_part(api, "rect", [[0, 0], [8, 8]], 4, "Box")
    api.call("appearance.set", {"doc": box, "color": "#ff0000"})
    inner = api.call("asm.new", {"name": "Inner"})["doc"]
    for part in (base, box):
        api.call("asm.add", {"doc": inner, "part": part})
    api.call(
        "asm.mate",
        {"doc": inner, "type": "coincident", "a": ["Base<1>", "Extrude1/end"], "b": ["Box<1>", "Extrude1/start"]},
    )
    whole = api.call("asm.new", {"name": "Whole"})["doc"]
    api.call("asm.add", {"doc": whole, "part": base})
    api.call("asm.add", {"doc": whole, "part": inner, "position": [50, 0, 0]})
    return api, whole, inner, base, box


TOP = ["Base<1>", "Extrude1/end"]
INNER_TOP = ["Inner<1>", "Box<1>/Extrude1/end"]


def test_a_subassembly_is_mated_by_the_faces_inside(nested):
    api, whole, inner, base, box = nested
    st = api.call("doc.state", {"doc": whole})
    assert [c["kind"] for c in st["components"]] == ["part", "assembly"]
    mesh = st["parts"][inner]
    assert INNER_TOP[1] in mesh["face_names"]
    assert mesh["face_colors"][mesh["face_names"].index(INNER_TOP[1])] == "#ff0000"
    # 箱の上の面（組の中では z = 14）を、台の上の面から 6 の所へ
    st = api.call("asm.mate", {"doc": whole, "type": "distance", "a": TOP, "b": INNER_TOP, "value": 6, "aligned": True})
    assert comp(st, "Inner<1>")["position"][2] == pytest.approx(2)
    # 中の箱を厚くすると、組の中でも外でも追従する
    api.call("feature.edit", {"doc": box, "id": "Extrude1", "key": "distance", "value": 5})
    assert comp(api.call("doc.state", {"doc": whole}), "Inner<1>")["position"][2] == pytest.approx(1)
    api.call("feature.edit", {"doc": base, "id": "Extrude1", "key": "distance", "value": 12})
    st = api.call("doc.state", {"doc": whole})
    assert comp(st, "Inner<1>")["position"][2] == pytest.approx(1)
    assert comp(api.call("doc.state", {"doc": inner}), "Box<1>")["position"][2] == pytest.approx(12)
    # 自分を使っているものは部品にできない
    assert whole not in [d["doc"] for d in api.call("doc.state", {"doc": inner})["part_docs"]]
    for doc, part in ((inner, whole), (whole, whole)):
        with pytest.raises(RpcError, match="自分自身"):
            api.call("asm.add", {"doc": doc, "part": part})


def test_a_subassembly_is_saved_opened_and_exported(nested, tmp_path):
    api, whole, inner, base, box = nested
    saved = api.call("doc.save", {"doc": whole, "path": str(tmp_path / "Whole.usda")})
    assert sorted(p.name for p in tmp_path.iterdir()) == ["Base.usda", "Box.usda", "Inner.usda", "Whole.usda"]
    # 孫の部品だけを変えても、全体を保存すれば一緒に保存する
    api.call("feature.edit", {"doc": box, "id": "Extrude1", "key": "distance", "value": 7})
    again = api.call("doc.save", {"doc": whole})
    assert any(p.endswith("Box.usda") for p in again["saved"])
    assert not any(d["modified"] for d in api.call("doc.list") if d["doc"] in (whole, inner, base, box))

    other = App("prism")
    st = other.call("doc.open", {"path": saved["path"]})
    assert st["solve"]["status"] == "ok" and len(st["parts"]) == 2 and len(other.call("doc.list")) == 4
    doc = st["doc"]
    out = other.call("doc.export", {"doc": doc, "path": str(tmp_path / "w.glb")})
    assert out["objects"] == 3
    # 図面・干渉チェックは、中の部品ごと
    drawing = other.call("drw.new", {"model": doc})
    assert "Inner<1>/Box<1>" in str(drawing)
    api.call("asm.drag", {"doc": whole, "comp": "Inner<1>", "position": [10, 0, 5], "final": True})
    found = api.call("asm.interference", {"doc": whole})
    assert found["checked"] == 3
    assert {(i["a"], i["b"]) for i in found["interferences"]} == {("Base<1>", "Inner<1>/Base<1>")}


def test_a_file_that_uses_itself_is_refused(nested, tmp_path):
    api, whole, *_ = nested
    path = api.call("doc.save", {"doc": whole, "path": str(tmp_path / "Whole.usda")})["path"]
    inner = tmp_path / "Inner.usda"
    inner.write_text(inner.read_text(encoding="utf-8").replace("Box.usda", "Whole.usda"), encoding="utf-8")
    with pytest.raises(RpcError, match="自分自身"):
        App("prism").call("doc.open", {"path": path})


def test_a_part_is_inserted_from_a_file_and_hidden(nested, tmp_path):
    api, whole, inner, base, box = nested
    path = api.call("doc.save", {"doc": box, "path": str(tmp_path / "Loose.usda")})["path"]
    other = App("prism")
    asm = other.call("asm.new")["doc"]
    st = other.call("asm.add", {"doc": asm, "path": path})
    assert [c["id"] for c in st["components"]] == ["Loose<1>"]
    st = api.call("asm.hide", {"doc": whole, "comps": ["Inner<1>"]})
    assert comp(st, "Inner<1>")["hidden"] and st["undo"] == "部品を隠す"
    assert not comp(api.call("asm.hide", {"doc": whole, "comps": ["Inner<1>"], "value": False}), "Inner<1>")["hidden"]


def test_mate_values_follow_expressions(nested):
    api, whole, *_ = nested
    api.call("variable.set", {"doc": whole, "name": "gap", "expr": "4"})
    st = api.call("asm.mate", {"doc": whole, "type": "distance", "a": TOP, "b": INNER_TOP, "expr": "gap * 2"})
    mate = st["created"][0]
    row = st["mates"][0]
    assert (row["expr"], row["value"], row["error"]) == ("gap * 2", 8, None)
    st = api.call("variable.set", {"doc": whole, "name": "gap", "expr": "5"})
    assert st["mates"][0]["value"] == 10 and st["variables"][0] == {
        "name": "gap",
        "expr": "5",
        "value": 5,
        "error": None,
    }
    st = api.call("variable.set", {"doc": whole, "name": "gap", "expr": ""})
    assert "gap" in st["mates"][0]["error"] and st["mates"][0]["value"] == 10
    st = api.call("asm.edit", {"doc": whole, "id": mate, "expr": ""})
    assert (st["mates"][0]["expr"], st["mates"][0]["value"], st["mates"][0]["error"]) == (None, 10, None)
    with pytest.raises(RpcError):
        api.call("asm.edit", {"doc": whole, "id": mate, "expr": "1 +"})
    flat = {"doc": whole, "id": mate, "type": "coincident", "a": TOP, "b": INNER_TOP}
    with pytest.raises(RpcError, match="距離と角度"):
        api.call("asm.mate_set", {**flat, "expr": "3"})
