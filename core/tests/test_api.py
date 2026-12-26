import base64
import json
import urllib.error
import urllib.request

import numpy as np
import pytest
from helpers import App, RpcError, names


@pytest.fixture
def api():
    return App("prism")


def arr(s, dt):
    return np.frombuffer(base64.b64decode(s), dtype=np.dtype(dt).newbyteorder("<"))


def test_demo_state_tree_and_mesh(api):
    st = api.call("doc.demo")
    states = {t["name"]: t["state"] for t in st["tree"]}
    assert states["Extrude1"] == "ok" and states["Extrude2"] == "ok"
    assert states["Extrude3"] == "error" and states["Fillet1"] == "error"  # 簡易カーネルは差・フィレット非対応
    m = st["mesh"]
    pos, idx, fot = arr(m["positions"], np.float32), arr(m["indices"], np.uint32), arr(m["face_of_triangle"], np.uint32)
    assert len(idx) % 3 == 0 and idx.max() < len(pos) // 3 and len(fot) == len(idx) // 3
    assert "Extrude1/end" in m["face_names"] and "Extrude2/end" in m["face_names"]
    seg = arr(m["edges"], np.float32).reshape(-1, 2, 3)
    assert len(seg) == len(arr(m["edge_of_segment"], np.uint32)) and m["edge_names"]
    assert m["bbox"][1] == pytest.approx([100, 60, 35], abs=1e-4)
    assert st["undo"] is None and st["variables"][0]["value"] == 100


def test_edit_param_expr_variable_undo_redo(api):
    did = api.call("doc.demo")["doc"]
    p = api.call("feature.params", {"doc": did, "id": "Sketch1"})
    width = next(x for x in p["params"] if x["expr"] == "width")
    st = api.call("variable.set", {"doc": did, "name": "width", "expr": "150"})
    assert st["mesh"]["bbox"][1][0] == pytest.approx(150, abs=1e-4)
    st = api.call("feature.edit", {"doc": did, "id": "Extrude1", "key": "distance", "expr": "width / 10"})
    assert st["mesh"]["bbox"][1][2] == pytest.approx(15 + 15, abs=1e-4)
    st = api.call("feature.edit", {"doc": did, "id": "Sketch1", "key": width["key"], "value": 80})
    assert st["mesh"]["bbox"][1][0] == pytest.approx(80, abs=1e-4)
    assert st["undo"].startswith("Sketch1")
    st = api.call("edit.undo", {"doc": did})
    assert st["mesh"]["bbox"][1][0] == pytest.approx(150, abs=1e-4) and st["redo"]
    st = api.call("edit.redo", {"doc": did})
    assert st["mesh"]["bbox"][1][0] == pytest.approx(80, abs=1e-4)


def test_suppress_rollback_and_errors(api):
    did = api.call("doc.demo")["doc"]
    st = api.call("feature.suppress", {"doc": did, "id": "Extrude2", "value": True})
    states = {t["name"]: t["state"] for t in st["tree"]}
    assert states["Extrude2"] == "suppressed" and states["Sketch3"] == "error"  # ボスの上面が無い
    st = api.call("rollback.set", {"doc": did, "index": 2})
    assert [t["state"] for t in st["tree"]][2:] == ["rolled_back"] * 5 and st["rollback"] == 2
    st = api.call("rollback.set", {"doc": did, "index": 7})
    assert st["rollback"] is None
    with pytest.raises(RpcError):
        api.call("feature.edit", {"doc": did, "id": "Extrude1", "key": "nope", "value": 1})
    with pytest.raises(RpcError):
        api.call("feature.edit", {"doc": did, "id": "Extrude1", "key": "distance", "expr": "1 +"})
    with pytest.raises(RpcError):
        api.call("doc.state", {"doc": "nope"})
    with pytest.raises(RpcError):
        api.call("no.such")


def test_expression_error_shows_in_tree_not_exception(api):
    did = api.call("doc.demo")["doc"]
    st = api.call("feature.edit", {"doc": did, "id": "Extrude1", "key": "distance", "expr": "undefined_var"})
    e1 = next(t for t in st["tree"] if t["name"] == "Extrude1")
    assert e1["state"] == "error" and "式エラー" in e1["message"]


def test_save_and_open(api, tmp_path):
    did = api.call("doc.demo")["doc"]
    path = api.call("doc.save", {"doc": did, "path": str(tmp_path / "demo")})["path"]
    assert path.endswith(".usda")
    api.call("doc.close", {"doc": did})
    st = api.call("doc.open", {"path": path})
    assert (
        st["name"] == "demo"
        and st["modified"] is False
        and st["mesh"]["bbox"][1] == pytest.approx([100, 60, 35], abs=1e-4)
    )


def test_http_serves_the_pages_and_refuses_other_sites(api):
    base = api.url.rstrip("/")
    port = int(base.rpartition(":")[2])
    assert "AgentCAD" in urllib.request.urlopen(base + "/").read().decode()
    with pytest.raises(urllib.error.HTTPError):
        urllib.request.urlopen(base + "/../../README.md")
    with pytest.raises(RpcError, match="未知のメソッド"):
        api.call("x.y")

    # ほかのサイトからの呼び出しは拒む（D75）
    def post(headers):
        body = json.dumps({"id": 1, "method": "doc.list"}).encode()  # 害のないメソッドで確かめる
        try:
            return urllib.request.urlopen(urllib.request.Request(base + "/rpc", body, headers)).status
        except urllib.error.HTTPError as e:
            return e.code

    js = {"Content-Type": "application/json"}
    assert post({"Content-Type": "text/plain"}) == 403  # 事前確認の要らない形
    assert post({"Content-Type": "application/x-www-form-urlencoded"}) == 403
    assert post({**js, "Origin": "https://evil.example"}) == 403
    assert post({**js, "Origin": "null"}) == 403
    assert post({**js, "Host": f"evil.example:{port}"}) == 403  # DNS リバインディング
    assert post({**js, "Origin": f"http://127.0.0.1:{port}"}) == 200
    assert post({**js, "Host": f"localhost:{port}", "Origin": f"http://localhost:{port}"}) == 200


def test_the_server_ends_with_its_standard_input(api):
    """殻やスクリプトが落ちても、本体だけが残らない。"""
    api.process.stdin.close()
    assert api.process.wait(timeout=10) == 0


def test_paths_are_typed_when_there_is_no_dialog(monkeypatch):
    monkeypatch.setenv("AGENTCAD_NO_DIALOG", "1")
    answer = App("prism").call("ui.pick_path", {"mode": "open"})
    assert answer["path"] is None and answer["available"] is False and answer["reason"]


def test_pictures_are_saved_only_as_png(api, tmp_path):
    png = b"\x89PNG\r\n\x1a\n" + bytes(range(256))
    made = api.call("ui.save_picture", {"path": str(tmp_path / "絵"), "png": base64.b64encode(png).decode()})
    assert made["path"].endswith("絵.png") and (tmp_path / "絵.png").read_bytes() == png
    for bad in (base64.b64encode(b"MZ").decode(), "!"):
        with pytest.raises(RpcError):
            api.call("ui.save_picture", {"path": str(tmp_path / "x.png"), "png": bad})
    assert not (tmp_path / "x.png").exists()


def test_feature_options_delete_and_edge_faces(api):
    did = api.call("doc.demo")["doc"]
    st = api.call("doc.state", {"doc": did})
    m = st["mesh"]
    assert len(m["edge_faces"]) == len(m["edge_names"]) and all(
        0 <= i < len(m["face_names"]) for p in m["edge_faces"] for i in p
    )
    p = api.call("feature.params", {"doc": did, "id": "Extrude2"})
    assert p["options"] == {"end": "blind", "op": "add", "reverse": False, "draft_outward": False}
    st = api.call("feature.set", {"doc": did, "id": "Extrude2", "key": "reverse", "value": True})
    assert st["mesh"]["bbox"][1][2] == pytest.approx(20, abs=1e-4)  # ボスが板の中へ向く
    with pytest.raises(RpcError):
        api.call("feature.set", {"doc": did, "id": "Extrude2", "key": "op", "value": "nope"})
    with pytest.raises(RpcError):
        api.call("feature.set", {"doc": did, "id": "Extrude2", "key": "distance", "value": 3})
    st = api.call("feature.delete", {"doc": did, "id": "Fillet1"})
    assert [t["name"] for t in st["tree"]][-1] == "Extrude3" and st["undo"] == "Fillet1 を削除"
    st = api.call("edit.undo", {"doc": did})
    assert [t["name"] for t in st["tree"]][-1] == "Fillet1"


def test_fillet_from_selected_edge_names():
    api = App("brep")
    did = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [10, 5]]})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1"})  # 編集中のまま押し出せる
    edge = names(api, did)[0]
    st = api.call("feature.add", {"doc": did, "type": "fillet", "edges": [edge], "radius": 1})
    assert st["sketch"] is None and [t["state"] for t in st["tree"]] == ["warning", "ok", "ok"]
    assert api.call("feature.params", {"doc": did, "id": "Fillet1"})["options"]["edges"] == [edge]


def test_volume_only_when_shown():
    """D66: 体積は既定では計算しない（has_body だけ）。ui.settings で切り替える。"""
    api = App("prism", show_volume=False)
    d = api.call("doc.demo")["doc"]
    st = api.call("doc.state", {"doc": d, "mesh": False})
    assert st["volume"] is None and st["has_body"] is True
    assert api.call("ui.settings", {"show_volume": True}) == {"show_volume": True}
    assert api.call("doc.state", {"doc": d, "mesh": False})["volume"] > 0
    with pytest.raises(RpcError):
        api.call("ui.settings", {"bogus": 1})


# ---------------------------------------------------------------- 閉じる前の確認（D86）
def test_untouched_documents_are_not_asked_about():
    api = App("prism")
    api.call("doc.new")
    api.call("asm.new")
    api.call("doc.demo")
    assert api.call("doc.unsaved") == []


def test_changed_documents_are_asked_about_until_saved(tmp_path):
    api = App("prism")
    d = api.call("doc.new", {"name": "P"})["doc"]
    api.call("variable.set", {"doc": d, "name": "w", "expr": "10"})
    assert [x["name"] for x in api.call("doc.unsaved")] == ["P"]
    assert api.call("doc.state", {"doc": d})["unsaved"] is True
    api.call("doc.save", {"doc": d, "path": str(tmp_path / "p.usda")})
    assert api.call("doc.unsaved") == []
    api.call("edit.undo", {"doc": d})  # 保存した内容から作ったばかりの状態に戻すのも変更
    assert len(api.call("doc.unsaved", {"doc": d})) == 1


def test_declined_documents_are_asked_about_only_after_another_change():
    api = App("prism")
    d = api.call("doc.new")["doc"]
    api.call("variable.set", {"doc": d, "name": "w", "expr": "10"})
    api.call("doc.dont_ask", {"docs": [d]})
    assert api.call("doc.unsaved") == []
    assert api.call("doc.state", {"doc": d})["modified"] is True  # 保存したことにはしない
    api.call("variable.set", {"doc": d, "name": "w", "expr": "11"})
    assert len(api.call("doc.unsaved")) == 1


def test_mesh_of_other_detail():
    """細かさを替えた表示メッシュ（D161）: 面・エッジの番号と名前は普段と同じで、三角形の数だけが変わる。"""
    api = App("brep")
    st = api.call("doc.demo")
    d, usual = st["doc"], st["mesh"]
    count = lambda m: len(arr(m["indices"], np.uint32)) // 3
    made = {k: api.call("doc.mesh", {"doc": d, "detail": k}) for k in ("far", "rough", "fine")}
    for m in made.values():
        for key in ("face_names", "edge_names", "edge_faces", "face_colors", "closed"):
            assert m.get(key) == usual.get(key), key
        assert np.array_equal(np.unique(arr(m["face_of_triangle"], np.uint32)), np.arange(len(usual["face_names"])))
        # 頂点の数は変わっても、平らな外形の範囲は同じ
        assert m["bbox"] == [pytest.approx(p, abs=1e-4) for p in usual["bbox"]]
    assert count(made["far"]) <= count(made["rough"]) < count(usual) < count(made["fine"])
    with pytest.raises(RpcError):
        api.call("doc.mesh", {"doc": d, "detail": "finest"})


def test_mesh_of_other_detail_is_null_when_unavailable(api):
    assert api.call("doc.mesh", {"doc": api.call("doc.demo")["doc"], "detail": "fine"}) is None
