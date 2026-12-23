"""スイープ（D58）。形（体積）は実カーネルのテストで見る。ここでは経路のつなぎ方・名前・選び方・エラー。"""

import pytest
from helpers import App, RpcError, needs_real_kernel

pytestmark = needs_real_kernel


@pytest.fixture
def doc():
    api = App("solidcore")
    d = api.call("doc.new")["doc"]
    return api, d


def path_sketch(api, d, adds, plane="Top"):
    api.call("sketch.new", {"doc": d, "plane": {"plane": plane}})
    st = None
    for kind, pts in adds:
        st = api.call("sketch.add", {"doc": d, "kind": kind, "points": pts})
    api.call("sketch.end", {"doc": d})
    return st["sketch"]["id"]


def node(st, fid):
    return next(t for t in st["tree"] if t["id"] == fid)


def test_sweep_feature_chain_and_names(doc):
    api, d = doc
    # 経路（Top = XZ 平面）: 原点から +X へ 20、円弧で曲がって、さらに直線。断面（Right = YZ 平面）: 原点の円
    pth = path_sketch(
        api, d, [("line", [[0, 0], [20, 0]]), ("arc", [[20, 10], [20, 0], [30, 10]]), ("line", [[30, 10], [30, 25]])]
    )
    prf = path_sketch(api, d, [("circle", [[0, 0], [2, 0]])], plane="Right")
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prf})  # 経路は自動で選ぶ
    sw = st["created"][0]
    assert node(st, sw)["state"] in ("ok", "warning"), node(st, sw)
    p = api.call("feature.params", {"doc": d, "id": sw})
    assert (p["options"]["profile"], p["options"]["path"]) == (prf, pth)
    meta = {m["key"]: m for m in p["option_meta"]}
    assert meta["path"]["kind"] == "choice" and [pth, node(st, pth)["name"]] in meta["path"]["choices"]
    faces = set(st["mesh"]["face_names"])
    assert {f"{sw}/start", f"{sw}/end"} <= faces and any(n.startswith(f"{sw}/side/") for n in faces)
    # 断面と経路を入れ替えようとするとエラー
    with pytest.raises(RpcError):
        api.call("feature.set", {"doc": d, "id": sw, "key": "path", "value": sw})


def test_sweep_path_errors(doc):
    api, d = doc
    br = path_sketch(api, d, [("line", [[0, 0], [10, 0]]), ("line", [[10, 0], [20, 0]]), ("line", [[10, 0], [10, 10]])])
    prf = path_sketch(api, d, [("circle", [[0, 0], [1, 0]])], plane="Right")
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prf, "path": br})
    assert node(st, st["created"][0])["state"] == "error" and "枝分かれ" in node(st, st["created"][0])["message"]
    gap = path_sketch(api, d, [("line", [[0, 0], [10, 0]]), ("line", [[12, 0], [20, 0]])])
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prf, "path": gap})
    assert node(st, st["created"][0])["state"] == "error"
    with pytest.raises(RpcError):
        api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prf, "path": prf})
