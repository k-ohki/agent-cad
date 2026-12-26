"""実カーネルでのフィーチャーツリー・命名・合致の通しテスト（実カーネルが無ければスキップ）。"""

import math
import threading
import time

import numpy as np
import pytest
from helpers import App, make_part, names, states


def block_with_hole_and_fillet(api):
    """10 × 5 × 4 の板の (5, 2.5) に半径 1 の貫通穴、上面と前面の間に半径 0.5 のフィレット。(CAD データ, 幅の寸法, 穴の壁) を返す。"""
    d = api.call("doc.new", {"name": "Block"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": d, **p})
    call("sketch.new", plane={"plane": "Front"})
    st = call("sketch.add", kind="rect", points=[[0, 0], [10, 5]])
    lines = st["created"]
    corner = next(e for e in st["sketch"]["entities"] if e["id"] == lines[0])["p1"]
    call("sketch.constrain", type="fix", refs=[corner])
    width = call("sketch.dimension", refs=[lines[0]], value=10)["created"][0]
    call("sketch.dimension", refs=[lines[1]], value=5)
    call("feature.add", type="extrude", sketch="Sketch1", distance=4)
    call("sketch.new", plane={"face": "Extrude1/end"})  # 上面にスケッチ
    st = call("sketch.add", kind="circle", points=[[5, 2.5], [6, 2.5]])
    circle = st["created"][0]
    center = next(e for e in st["sketch"]["entities"] if e["id"] == circle)["center"]
    call("sketch.constrain", type="fix", refs=[center])
    call("sketch.dimension", refs=[circle], type="radius")
    call("feature.add", type="extrude", sketch="Sketch2", distance=4, op="cut")
    call("feature.add", type="fillet", edges=[f"E[Extrude1/end|Extrude1/side/{lines[0]}]"], radius=0.5)
    return d, width, f"Extrude2/side/{circle}"


def fillet_loss(r, length):
    return (1 - math.pi / 4) * r * r * length


def test_feature_tree_on_real_kernel():
    api = App("brep")
    d, width, wall = block_with_hole_and_fillet(api)
    st = api.call("doc.state", {"doc": d})
    assert set(states(st).values()) == {"ok"} and len(st["tree"]) == 5
    assert st["volume"] == pytest.approx(200 - 4 * math.pi - fillet_loss(0.5, 10), rel=1e-3)
    faces = names(api, d, "face")
    assert any(n.startswith("Fillet1/fillet/") for n in faces) and wall in faces

    # 幅を 10 → 20。穴は上面の同じ位置（部品原点基準）に残り、フィレットはエッジを追って伸びる
    st = api.call("feature.edit", {"doc": d, "id": "Sketch1", "key": width, "value": 20})
    assert set(states(st).values()) == {"ok"}
    assert st["volume"] == pytest.approx(400 - 4 * math.pi - fillet_loss(0.5, 20), rel=1e-3)
    st = api.call("edit.undo", {"doc": d})
    assert st["volume"] == pytest.approx(200 - 4 * math.pi - fillet_loss(0.5, 10), rel=1e-3)


def test_assembly_mates_on_real_kernel():
    """穴に入れて上面に置いたピンが、板の幅・厚さを変えても付いてくる。"""
    api = App("brep")
    blk, width, wall = block_with_hole_and_fillet(api)
    pin = make_part(api, "circle", [[0, 0], [1, 0]], 8, "Pin")
    a = api.call("asm.new")["doc"]
    api.call("asm.add", {"doc": a, "part": blk})
    api.call("asm.add", {"doc": a, "part": pin, "position": [2, 9, 7]})
    mate = lambda t, x, y: api.call("asm.mate", {"doc": a, "type": t, "a": ["Block<1>", x], "b": ["Pin<1>", y]})
    mate("concentric", wall, "Extrude1/side/C2")
    st = mate("coincident", "Extrude1/end", "Extrude1/start")
    assert st["solve"]["status"] == "ok" and st["components"][1]["dof"] == 1
    assert st["components"][1]["position"] == pytest.approx((5, 2.5, 4), abs=1e-6)
    api.call("feature.edit", {"doc": blk, "id": "Sketch1", "key": width, "value": 20})
    api.call("feature.edit", {"doc": blk, "id": "Extrude1", "key": "distance", "value": 6})
    st = api.call("doc.state", {"doc": a})
    assert st["solve"]["status"] == "ok"
    assert st["components"][1]["position"] == pytest.approx((5, 2.5, 6), abs=1e-6)


def test_usd_save_on_real_kernel(tmp_path):
    """S: 実カーネルで USD 保存 → 開き直し。BRep は書かない（パートの .usda にメッシュ。開くとフィーチャーから作り直す）。"""
    api = App("brep")
    did = api.call("doc.demo")["doc"]
    vol = api.call("doc.state", {"doc": did, "mesh": False})["volume"]
    r = api.call("doc.save", {"doc": did, "path": str(tmp_path / "demo")})
    st = App("brep").call("doc.open", {"path": r["path"]})
    assert st["volume"] == pytest.approx(vol, rel=1e-6)


def test_convert_entities_on_real_kernel():
    """スケッチの使い勝手: 実カーネルのエッジ（穴の円・板の外形）を正面に投影して、完全定義の輪郭になること。"""
    api = App("brep")
    did = api.call("doc.demo")["doc"]
    m = api.call("doc.state", {"doc": did})["mesh"]
    fi = m["face_names"].index("Extrude1/start")
    edges = [n for n, f in zip(m["edge_names"], m["edge_faces"]) if fi in f]
    st = api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    st = api.call("sketch.convert", {"doc": did, "edges": edges})
    sk = st["sketch"]
    assert st["warnings"] == [] and len(st["created"]) == len(edges), st["warnings"]
    assert sk["solve"]["state"] == "full" and sk["profiles"] >= 1, sk["solve"]
    api.call("sketch.end", {"doc": did})
    st = api.call("variable.set", {"doc": did, "name": "width", "expr": "120"})
    t = next(t for t in st["tree"] if t["id"] == sk["id"])
    assert t["state"] == "ok", t


def test_new_features_on_real_kernel():
    """F2: 全貫通カット、穴の直線パターン・円形パターン、ミラー、参照平面（実カーネルで体積を確かめる）。"""
    api = App("brep")
    did = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[-50, -30], [50, 30]]})
    st = api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 10})
    base = 100 * 60 * 10
    assert st["volume"] == pytest.approx(base, rel=1e-6)
    node = lambda st, fid: next(t for t in st["tree"] if t["id"] == fid)
    # 上面に穴（半径 3）を全貫通でカット
    api.call("sketch.new", {"doc": did, "plane": {"face": "Extrude1/end"}})
    api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[-40, -20], [-37, -20]]})
    st = api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch2", "op": "cut", "end": "through"})
    hole = math.pi * 9 * 10
    assert node(st, "Extrude2")["state"] == "ok", node(st, "Extrude2")
    assert st["volume"] == pytest.approx(base - hole, rel=1e-3)
    # 直線パターン: X へ 4 個 × Y へ 2 個
    st = api.call("feature.add", {"doc": did, "type": "lpattern", "seeds": ["Extrude2"], "spacing": 20, "count": 4})
    lp = st["created"][0]
    assert node(st, lp)["state"] == "ok", node(st, lp)
    assert st["volume"] == pytest.approx(base - 4 * hole, rel=1e-3)
    api.call("feature.set", {"doc": did, "id": lp, "key": "direction2", "value": {"axis": "Y"}})
    api.call("feature.edit", {"doc": did, "id": lp, "key": "spacing2", "value": 40})
    st = api.call("feature.edit", {"doc": did, "id": lp, "key": "count2", "value": 2})
    assert node(st, lp)["state"] == "ok", node(st, lp)
    assert st["volume"] == pytest.approx(base - 8 * hole, rel=1e-3)
    # 中間平面のボス + 円形パターン（穴の円筒面を軸に）+ ミラー
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Top"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[40, -2], [60, -8]]})
    st = api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch3", "distance": 20, "end": "mid"})
    rib = st["created"][0]
    assert node(st, rib)["state"] == "ok", node(st, rib)
    v = st["volume"]
    st = api.call("feature.add", {"doc": did, "type": "mirror", "seeds": [rib], "plane": {"plane": "Right"}})
    assert node(st, st["created"][0])["state"] == "ok", node(st, st["created"][0])
    assert st["volume"] == pytest.approx(v + 10 * 6 * 20, rel=1e-3)
    st = api.call("feature.add", {"doc": did, "type": "cpattern", "seeds": [rib], "axis": {"axis": "Z"}, "count": 2})
    assert node(st, st["created"][0])["state"] == "ok", node(
        st, st["created"][0]
    )  # 180° 回した位置はミラーと同じ → 体積は変わらない
    assert st["volume"] == pytest.approx(v + 10 * 6 * 20, rel=1e-3)
    # 参照平面の上のスケッチ
    st = api.call("feature.add", {"doc": did, "type": "plane", "base": {"face": "Extrude1/end"}, "offset": 5})
    api.call("sketch.new", {"doc": did, "plane": {"feature": st["created"][0]}})
    api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[0, 0], [4, 0]]})
    st = api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch4", "distance": 5, "reverse": True})
    assert node(st, st["created"][0])["state"] == "ok", node(st, st["created"][0])
    assert st["volume"] == pytest.approx(v + 10 * 6 * 20 + math.pi * 16 * 5, rel=1e-3)


def test_chamfer_and_shell_on_real_kernel():
    """面取り（fillet_edges xsect_type=0）とシェル（shell_brep）。k_probe のレポートから書いたので、実カーネルで体積を確かめる。"""
    api = App("brep")
    did = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    first = api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [100, 60]]})["created"][0]
    st = api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 20})
    base = 100 * 60 * 20
    assert st["volume"] == pytest.approx(base, rel=1e-6)
    node = lambda st, fid: next(t for t in st["tree"] if t["id"] == fid)

    # 上面の長い辺（長さ 100）を 2 mm 面取り → 0.5 × 2 × 2 × 100 = 200 減る
    edge = f"E[Extrude1/end|Extrude1/side/{first}]"
    st = api.call("feature.add", {"doc": did, "type": "chamfer", "edges": [edge], "distance": 2})
    c = st["created"][0]
    assert node(st, c)["state"] == "ok", node(st, c)
    assert st["volume"] == pytest.approx(base - 200, rel=1e-4)
    assert any(n.startswith(f"{c}/chamfer/") for n in st["mesh"]["face_names"]), st["mesh"]["face_names"]
    api.call("feature.suppress", {"doc": did, "id": c, "value": True})
    # 上面を取り除いて内側へ厚さ 2 のシェル → 100×60×20 − 96×56×18
    st = api.call("feature.add", {"doc": did, "type": "shell", "faces": ["Extrude1/end"], "thickness": 2})
    sh = st["created"][0]
    assert node(st, sh)["state"] == "ok", node(st, sh)
    assert st["volume"] == pytest.approx(base - 96 * 56 * 18, rel=1e-3)
    walls = [n for n in st["mesh"]["face_names"] if n.startswith(f"{sh}/wall/")]
    assert len(walls) >= 5, st["mesh"]["face_names"]
    inward = st["volume"]
    st = api.call("feature.set", {"doc": did, "id": sh, "key": "outward", "value": True})
    assert node(st, sh)["state"] == "ok", node(st, sh)
    assert st["volume"] > inward
    # 面取りを戻しても、シェルが続けて作れる（面取りの面も壁になる）
    api.call("feature.set", {"doc": did, "id": sh, "key": "outward", "value": False})
    st = api.call("feature.suppress", {"doc": did, "id": c, "value": False})
    assert node(st, sh)["state"] == "ok", node(st, sh)


def test_model_references_on_real_kernel():
    """D54: モデルの円エッジの中心・直線エッジの中点 / 端点への外部参照が実カーネルの形状で正しく、モデルに追従する。"""
    api = App("brep")
    d = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [40, 20]]})
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[60, 10], [65, 10]]})
    api.call("sketch.end", {"doc": d})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 10})
    names = api.call("doc.state", {"doc": d})["mesh"]["edge_names"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    got = {}
    for n in names:
        for at in ("center", "mid", "vertex"):
            try:
                st = api.call("sketch.reference", {"doc": d, "source": f"edge:{n}@{at}", "x": 100, "y": 100})
            except Exception:
                continue
            P = {
                e["id"]: (round(e["x"], 6), round(e["y"], 6)) for e in st["sketch"]["entities"] if e["type"] == "point"
            }
            got.setdefault(at, set()).add(P[st["created"][0]])
    assert (60, 10) in got["center"]
    assert {(20, 0), (40, 10), (20, 20), (0, 10)} <= got["mid"]
    assert (40, 20) in got["vertex"]


def test_hole_wizard_on_real_kernel():
    """D57: 穴ウィザード（全貫通のキリ穴 2 個、先端付きのザグリ穴、皿穴、穴の直線パターン）の体積と面の名前。"""
    api = App("brep")
    d = api.call("doc.new")["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [100, 60]]})
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 20})
    v = st["volume"]
    node = lambda st, fid: next(t for t in st["tree"] if t["id"] == fid)
    cone = lambda r1, r2, h: math.pi * h * (r1 * r1 + r1 * r2 + r2 * r2) / 3

    def holes(pts, **kw):
        api.call("sketch.new", {"doc": d, "plane": {"face": "Extrude1/end"}})
        for p in pts:
            sk = api.call("sketch.add", {"doc": d, "kind": "point", "points": [p]})["sketch"]["id"]
        api.call("sketch.end", {"doc": d})
        st = api.call("feature.add", {"doc": d, "type": "hole", "sketch": sk, **kw})
        h = st["created"][0]
        assert node(st, h)["state"] == "ok", node(st, h)
        return st, h

    st, h = holes([[15, 15], [15, 45]], kind="clearance", size="M6", end="through")
    cut = 2 * math.pi * 3.3**2 * 20
    assert v - st["volume"] == pytest.approx(cut, rel=2e-3)
    assert f"{h}/side/wall" in st["mesh"]["face_names"] and f"{h}~2/side/wall" in st["mesh"]["face_names"]
    st, h = holes([[50, 30]], kind="cbore", size="M8", depth=15)
    r, R, hc = 4.5, 7.0, 8.6
    cut += math.pi * R * R * hc + math.pi * r * r * (15 - hc) + cone(r, 0, r / math.tan(math.radians(59)))
    assert v - st["volume"] == pytest.approx(cut, rel=3e-3)
    st, h = holes([[80, 15]], kind="csink", size="M6", end="through")
    r, Rs = 3.3, 6.3
    one = cone(Rs, r, Rs - r) + math.pi * r * r * (20 - (Rs - r))
    cut += one
    assert v - st["volume"] == pytest.approx(cut, rel=3e-3)
    st = api.call(
        "feature.add",
        {"doc": d, "type": "lpattern", "seeds": [h], "direction": {"axis": "Y"}, "spacing": 30, "count": 2},
    )
    assert node(st, st["created"][0])["state"] == "ok", node(st, st["created"][0])
    assert v - st["volume"] == pytest.approx(cut + one, rel=3e-3)


def test_sweep_on_real_kernel():
    """D58: スイープ（円の断面を 直線 → 円弧 → 直線 の経路に沿って）の体積・面の名前、逆向きに描いた経路、スイープカット、
    S 字の経路（時計回りにたどる円弧を含む）、閉じた経路。"""
    api = App("brep")
    node = lambda st, fid: next(t for t in st["tree"] if t["id"] == fid)

    def sk(d, plane, adds):
        api.call("sketch.new", {"doc": d, "plane": {"plane": plane}})
        for kind, pts in adds:
            st = api.call("sketch.add", {"doc": d, "kind": kind, "points": pts})
        api.call("sketch.end", {"doc": d})
        return st["sketch"]["id"]

    L = 20 + 15 + 10 * math.pi / 2
    for order in ("forward", "backward"):
        d = api.call("doc.new")["doc"]
        segs = [("line", [[0, 0], [20, 0]]), ("arc", [[20, 10], [20, 0], [30, 10]]), ("line", [[30, 10], [30, 25]])]
        if order == "backward":  # 終点側から描いた（線の向きも逆）
            segs = [("line", [[30, 25], [30, 10]]), ("arc", [[20, 10], [20, 0], [30, 10]]), ("line", [[20, 0], [0, 0]])]
        path = sk(d, "Top", segs)
        prof = sk(d, "Right", [("circle", [[0, 0], [2, 0]])])
        st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prof, "path": path})
        sw = st["created"][0]
        assert node(st, sw)["state"] == "ok", (order, node(st, sw).get("message"))
        assert st["volume"] == pytest.approx(math.pi * 4 * L, rel=2e-3), order
        names = st["mesh"]["face_names"]
        assert {f"{sw}/start", f"{sw}/end"} <= set(names), names
        assert any(n.startswith(f"{sw}/side/") for n in names), names
    # スイープカット: 板（厚さ 10、中間平面）の中を通る半径 2 の溝。経路は板の外から入って外へ抜ける
    d = api.call("doc.new")["doc"]
    sk(d, "Top", [("rect", [[-10, -40], [50, 30]])])
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 10, "end": "mid"})
    v0 = st["volume"]
    path = sk(
        d,
        "Top",
        [("line", [[-20, 0], [20, 0]]), ("arc", [[20, 10], [20, 0], [30, 10]]), ("line", [[30, 10], [30, 40]])],
    )
    prof = sk(d, "Right", [("circle", [[0, 0], [2, 0]])])
    # 断面（原点）は経路の始点 (-20, 0) からずれている → カーネルが始点へ動かす（警告）
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prof, "path": path, "op": "cut"})
    assert node(st, st["created"][0])["state"] in ("ok", "warning"), node(st, st["created"][0]).get("message")
    assert v0 - st["volume"] == pytest.approx(math.pi * 4 * (30 + 5 * math.pi + 20), rel=3e-3)
    # S 字（2 つ目の円弧は時計回りにたどる）
    d = api.call("doc.new")["doc"]
    path = sk(
        d,
        "Top",
        [("line", [[0, 0], [10, 0]]), ("arc", [[10, 10], [10, 0], [20, 10]]), ("arc", [[30, 10], [30, 20], [20, 10]])],
    )
    prof = sk(d, "Right", [("circle", [[0, 0], [1.5, 0]])])
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prof, "path": path})
    assert node(st, st["created"][0])["state"] == "ok", node(st, st["created"][0]).get("message")
    assert st["volume"] == pytest.approx(math.pi * 2.25 * (10 + 2 * 10 * math.pi / 2), rel=3e-3)
    # 閉じた経路（長方形の輪）
    d = api.call("doc.new")["doc"]
    path = sk(d, "Top", [("rect", [[0, 0], [40, 30]])])
    prof = sk(d, "Right", [("circle", [[0, 0], [2, 0]])])
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prof, "path": path})
    assert node(st, st["created"][0])["state"] == "ok", node(st, st["created"][0]).get("message")
    assert st["volume"] == pytest.approx(math.pi * 4 * 140, rel=3e-3)
    # 経路に垂直でない断面を、角をまたいで運ぶ（D141）。体積 = 面積 × cos 30° × 経路の長さ
    d = api.call("doc.new")["doc"]
    rise = 30 * math.tan(math.radians(30))
    path = sk(d, "Top", [("line", [[0, 0], [30, rise]]), ("line", [[30, rise], [70, rise]])])
    prof = sk(d, "Right", [("rect", [[-2, -2], [2, 2]])])
    st = api.call("feature.add", {"doc": d, "type": "sweep", "sketch": prof, "path": path})
    # 描いた傾きのまま作り、垂直でないことを知らせる
    assert node(st, st["created"][0])["state"] == "warning"
    assert "垂直ではありません" in node(st, st["created"][0])["message"]
    cos = math.cos(math.radians(30))
    assert st["volume"] == pytest.approx(16 * cos * (30 / cos + 40), rel=1e-6)


def test_drawing_on_real_kernel(tmp_path):
    """D60: 実カーネルのパート（板 60×40×10 + 円柱 Ø10×15 + 貫通穴 Ø8）の投影・隠線、寸法の追従、PDF / DXF。"""
    api = App("brep")
    d = api.call("doc.new", {"name": "Plate"})["doc"]
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [60, 40]]})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 10})
    api.call("sketch.new", {"doc": d, "plane": {"face": "Extrude1/end"}})
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[20, 20], [25, 20]]})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch2", "distance": 15})
    api.call("sketch.new", {"doc": d, "plane": {"face": "Extrude1/end"}})
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[45, 20], [49, 20]]})
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch3", "distance": 10, "op": "cut"})
    assert all(t["state"] == "ok" for t in st["tree"] if t["type"] == "extrude"), st["tree"]

    def length(segs):
        a = np.asarray(segs, float).reshape(-1, 4)
        return float(np.hypot(a[:, 2] - a[:, 0], a[:, 3] - a[:, 1]).sum())

    def model_view(orient):
        w = api.call("drw.new", {"model": d, "scale": "1:1", "standard": False})["doc"]
        vid = api.call("drw.view_add", {"doc": w, "orient": orient, "x": 100, "y": 100})["created"][0]
        return api.call("drw.view_set", {"doc": w, "id": vid, "hidden": True})["views"][0]

    def layer(view, name):
        return [s for i in view["items"] if i["k"] == "lines" and i["layer"] == name for s in i["segs"]]

    v = model_view("front")
    assert v["bbox"] == pytest.approx((0, 0, 60, 40), abs=1e-3)
    # 正面: 外形 + 円柱の円 + 穴の円（見える）。穴の壁の奥の線は重なるので隠線はほぼ無い
    assert length(layer(v, "visible")) == pytest.approx(200 + 2 * math.pi * 5 + 2 * math.pi * 4, rel=1e-2)
    circles = sorted(round(e["r"], 3) for e in v["edges"] if e["kind"] == "circle")
    assert 4 in circles and 5 in circles, v["edges"]
    # 平面図: 穴は隠線（板の厚さ 10 の縦線 2 本）
    assert length(layer(model_view("top"), "hidden")) == pytest.approx(2 * 10, rel=2e-2)
    # 図面: 標準 3 面図、円柱の直径寸法、モデルを変えると追従
    st = api.call("drw.new", {"model": d, "scale": "1:1"})
    drw, f = st["doc"], st["views"][0]
    assert len(st["views"]) == 3
    circ = next(e for e in f["edges"] if e["kind"] == "circle" and abs(e["r"] - 5) < 1e-3)
    st = api.call("drw.dim_add", {"doc": drw, "view": f["id"], "a": {"src": "edge:" + circ["name"]}, "pos": [20, 30]})
    assert st["dims"][0]["text"] == "Ø10"
    # PDF / DXF（日本語の表題欄を含む）
    p = api.call("drw.export", {"doc": drw, "format": "pdf", "path": str(tmp_path / "real")})["path"]
    data = open(p, "rb").read()
    assert data.startswith(b"%PDF-1.4") and b"HeiseiKakuGo-W5" in data
    p = api.call("drw.export", {"doc": drw, "format": "dxf", "path": str(tmp_path / "real.dxf")})["path"]
    L = open(p, encoding="cp932").read().split("\n")
    assert L.count("CIRCLE") >= 2 and "HIDDEN" in L and L[-2] == "EOF"


def test_car_demo_on_real_kernel():
    """D63: 車のデモ部品が全フィーチャー ok で作れる。変数 width を変えても通る（式でつないだ寸法）。"""
    api = App("brep")
    st = api.call("doc.demo", {"kind": "car"})
    d = st["doc"]
    bad = [(t["id"], t.get("message")) for t in st["tree"] if t["type"] != "sketch" and t["state"] != "ok"]
    assert not bad, bad
    assert st["undo"] is None
    v = st["volume"]
    st = api.call("variable.set", {"doc": d, "name": "width", "expr": "90"})
    assert all(t["state"] == "ok" for t in st["tree"] if t["type"] != "sketch")
    assert st["volume"] > v


def test_feature_that_changes_nothing_warns():
    """D68: ボディの中に埋まった追加・材料に届かないカットは、カーネルはエラーにしないが警告にする。"""
    api = App("brep")
    d = api.call("doc.new")["doc"]

    def box(x0, y0, x1, y1, **options):
        sk = api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})["sketch"]["id"]
        api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[x0, y0], [x1, y1]]})
        st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": sk, **options})
        return next(t for t in st["tree"] if t["id"] == st["created"][0])

    assert box(0, 0, 10, 10, distance=10)["state"] == "ok"
    inside = box(2, 2, 8, 8, distance=5)  # 中に埋まる
    # 平面から +Z へ掘る: 材料（0〜10）の中なので削れる
    assert box(2, 2, 8, 8, distance=5, op="cut", reverse=True)["state"] == "ok"
    away = box(20, 20, 25, 25, distance=5, op="cut")  # 材料の無い所
    for f in (inside, away):
        assert f["state"] == "warning" and "形が変わりませんでした" in f["message"], f


def test_appearance_colors_and_save(tmp_path):
    """D69: 外観。面 > フィーチャー > パート、パターンは元の色を引き継ぐ。保存して開いても残り、Undo できる。"""
    api = App("brep")
    did = api.call("doc.new", {"name": "C"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": did, **p})
    call("sketch.new", plane={"plane": "Front"})
    call("sketch.add", kind="rect", points=[[0, 0], [40, 20]])
    call("sketch.end")
    call("feature.add", type="extrude", sketch="Sketch1", distance=10)
    call("sketch.new", plane={"face": "Extrude1/end"})
    call("sketch.add", kind="circle", points=[[5, 5], [8, 5]])
    call("sketch.end")
    call("feature.add", type="extrude", sketch="Sketch2", distance=5)
    call("feature.add", type="lpattern", seeds=["Extrude2"], direction={"axis": "X"}, spacing=10, count=3)
    call("appearance.set", color="#336699")
    call("appearance.set", feature="Extrude2", color="#CC0000")
    st = call("appearance.set", face="Extrude1/start", color="#00aa00")
    m = st["mesh"]
    col = dict(zip(m["face_names"], m["face_colors"]))
    assert m["part_color"] == "#336699" and col["Extrude1/start"] == "#00aa00"
    assert m["closed"]
    assert col["Extrude1/side/" + next(n.split("/")[-1] for n in col if n.startswith("Extrude1/side/"))] == "#336699"
    assert all(c == "#cc0000" for n, c in col.items() if n.startswith(("Extrude2/", "LPattern1~")))
    assert any(n.startswith("LPattern1~") for n in col)
    path = str(tmp_path / "c.usda")
    call("doc.save", path=path)
    assert "primvars:displayColor" in open(path, encoding="utf-8").read()
    st2 = api.call("doc.open", {"path": path})
    assert st2["doc"] == did  # 開いている CAD データはそのまま
    call("edit.undo")
    assert call("doc.state")["appearance"]["faces"] == {}
    api.call("doc.close", {"doc": did})
    st3 = api.call("doc.open", {"path": path})
    assert st3["appearance"]["faces"] == {"Extrude1/start": "#00aa00"} and st3["appearance"]["part"] == "#336699"
    assert api.call("ui.progress") is None  # 開き終わったら進み具合は消える


def test_open_reports_progress(tmp_path):
    """D69: 開いている途中でも、別の呼び出しで進み具合が分かる。"""
    api = App("brep")
    d = api.call("doc.demo", {"kind": "car"})["doc"]
    path = api.call("doc.save", {"doc": d, "path": str(tmp_path / "p.usda")})["path"]
    api.call("doc.close", {"doc": d})
    opening = threading.Thread(target=api.call, args=("doc.open", {"path": path}))
    opening.start()
    seen = []
    while opening.is_alive():
        seen.append(api.call("ui.progress"))
        time.sleep(0.002)
    seen = [p for p in seen if p]
    assert "p を開いています" in [p["title"] for p in seen]
    assert api.call("ui.progress") is None


@pytest.mark.parametrize("spacing", [12, 8, 5])  # 離れている・接する・重なる
def test_pattern_of_a_boss_and_a_slot(spacing):
    """D80: 板に、ボス（追加）と、それを貫く穴（カット）を並べる。複製はまとめて合成しても、1 つずつ重ねたのと同じ形になる。"""
    api = App("brep")
    d = api.call("doc.new")["doc"]

    def box(x, y, w, h, **options):
        sk = api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})["sketch"]["id"]
        api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[x, y], [x + w, y + h]]})
        return api.call("feature.add", {"doc": d, "type": "extrude", "sketch": sk, **options})["created"][0]

    box(0, 0, 100, 20, distance=5)
    boss = box(2, 5, 8, 10, distance=12)
    slot = box(4, 8, 3, 4, distance=20, op="cut", reverse=True)
    for seeds in ([boss], [boss, slot]):
        st = api.call("feature.add", {"doc": d, "type": "lpattern", "seeds": seeds, "spacing": spacing, "count": 7})
    assert all(t["state"] != "error" for t in st["tree"]), st["tree"]
    covered = min(7 * 8, 8 + 6 * spacing)  # ボスの並びの幅
    assert st["volume"] == pytest.approx(100 * 20 * 5 + covered * 10 * 7 - 7 * 3 * 4 * 12, rel=1e-9)


def test_solids_apart_are_all_kept():
    """離れた形を足すとどちらも残り、離れた所のカットでは何も消えない（同じ波形を一直線に並べると、カーネルが内外を取り違えて片方を消していた）。"""
    api = App("brep")
    doc = api.call("doc.new", {"name": "Waves"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": doc, **p})
    volumes = []
    for x0, op in ((640.0, "add"), (2220.0, "add"), (4640.0, "cut"), (5250.0, "cut")):
        call("sketch.new", plane={"plane": "Top"})
        xs = [x0 + 340 / 7 * k for k in range(8)]
        for q, side in ((0.0, xs), (10.0, xs[::-1])):
            for i, (a, b) in enumerate(zip(side, side[1:])):
                bulge = 25 * (-1) ** (i if q == 0 else 6 - i)
                call("sketch.add", kind="arc3", points=[[a, q], [b, q], [(a + b) / 2, q + bulge]])
        for x in (xs[0], xs[-1]):
            call("sketch.add", kind="line", points=[[x, 0.0], [x, 10.0]])
        sketch = call("sketch.end")["tree"][-1]["id"]
        st = call("feature.add", type="extrude", sketch=sketch, distance=1300, op=op, reverse=op == "cut")
        state = "ok" if op == "add" else "warning"  # 材料に届かないカットは「形が変わりませんでした」
        assert st["tree"][-1]["state"] == state, st["tree"][-1]
        volumes.append(st["volume"])
    assert volumes[1:] == pytest.approx([2 * volumes[0]] * 3, rel=1e-9)


def test_outlines_that_share_edges_or_corners():
    """1 つのスケッチの中で頂点や辺を共有する輪郭も、欠けずに形になる（以前は、つながった組ごと黙って消えていた。D118）。"""
    api = App("brep")

    def made(corners, extra=(), **feature):
        doc = api.call("doc.new", {"name": "Touching"})["doc"]
        call = lambda m, **p: api.call(m, {"doc": doc, **p})
        call("sketch.new", plane={"plane": "Front"})
        for x0, y0, x1, y1 in corners:
            call("sketch.add", kind="rect", points=[[x0, y0], [x1, y1]])
        for line in extra:
            call("sketch.add", kind="line", points=line)
        if feature.get("type") == "revolve":
            call("sketch.add", kind="line", points=[[0, -5], [0, 25]], construction=True)
        found = call("doc.state")["sketch"]["profiles"]
        sketch = call("sketch.end")["tree"][-1]
        st = call("feature.add", sketch=sketch["id"], **{"type": "extrude", "distance": 1, **feature})
        return found, sketch, st["tree"][-1], st.get("volume")

    row = [[0, 0, 10, 10], [10, 0, 20, 10], [20, 0, 30, 10]]
    grid = [*row[:2], [0, 10, 10, 20], [10, 10, 20, 20]]
    windows = [[0, 0, 10, 10], [2, 2, 4, 6], [4, 2, 8, 6]]
    corner_hole = [[0, 0, 20, 20], [0, 0, 10, 10]]
    for corners, area in ((row[:2], 200), (row, 300), (grid, 400), (windows, 76), (corner_hole, 300)):
        found, _, feature, volume = made(corners)
        assert found == len(corners) and feature["state"] == "ok", feature
        assert volume == pytest.approx(area, rel=1e-9)

    # 回転・勾配付きの押し出しは、輪郭ごとに作って合わせる
    *_, feature, volume = made([[5, 0, 10, 10], [10, 0, 20, 10]], type="revolve", angle=360)
    assert feature["state"] == "ok" and volume == pytest.approx(math.pi * (20**2 - 5**2) * 10, rel=1e-9)
    slope = math.tan(math.radians(5))
    tapered = 100 - 20 * slope + 4 / 3 * slope**2
    *_, feature, volume = made(row[:2], draft=5)
    assert feature["state"] == "ok" and volume == pytest.approx(2 * tapered, rel=1e-9)

    # 1 点だけで接する輪郭は、縁の線で触れ合う 2 つの固まりになる
    found, _, feature, volume = made([[0, 0, 10, 10], [10, 10, 20, 20]])
    assert found == 2 and feature["state"] == "ok" and volume == pytest.approx(200, rel=1e-9)
    # 線 1 本で仕切った長方形は使わないが、そのことを知らせる
    found, sketch, feature, volume = made([[0, 0, 10, 10], [20, 0, 30, 10]], [[[0, 0], [10, 10]]])
    assert found == 1 and feature["state"] == "ok" and volume == pytest.approx(100)
    assert sketch["state"] == "warning" and "枝分かれ" in sketch["message"]


def test_fillet_that_uses_the_walls_up():
    """薄い板の上の縁を、板の厚さより大きい半径で丸める。壁は無くなり、丸みは下の面で終わる。"""
    api = App("brep")
    d = api.call("doc.new", {"name": "Thin"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": d, **p})
    call("sketch.new", plane={"plane": "Top"})
    call("sketch.add", kind="rect", points=[[0, 0], [20, 12]])
    call("feature.add", type="extrude", sketch="Sketch1", distance=1.5)
    walls = {n for n in names(api, d, "face") if "/side/" in n}
    assert len(walls) == 4
    st = call("feature.add", type="fillet", edges=[f"E[Extrude1/end|{w}]" for w in sorted(walls)], radius=1)

    def left(r, depth=1.5):
        """上の面から z 下がった所の断面は、どの辺も同じだけ内側にある長方形。"""
        w = (np.arange(4000) + 0.5) / 4000 * math.sqrt(depth)  # 始まりの平方根を消す
        z = w * w
        inset = np.where(z < r, r - np.sqrt(np.maximum(r * r - (r - z) ** 2, 0)), 0)
        return float(((20 - 2 * inset) * (12 - 2 * inset) * 2 * w).mean()) * math.sqrt(depth)

    for radius in (1, 3, 1.2, 5):
        st = call("feature.edit", id="Fillet1", key="radius", value=radius)
        assert states(st)["Fillet1"] == "ok"
        assert st["volume"] == pytest.approx(left(radius), rel=1e-5)
        faces = set(names(api, d, "face"))
        assert {"Extrude1/start", "Extrude1/end"} <= faces
        assert faces & walls == (walls if radius < 1.5 else set())
        assert sum(n.startswith("Fillet1/fillet/") for n in faces) == 4
    # 上の面が無くなる半径は、理由を付けて断る
    st = call("feature.edit", id="Fillet1", key="radius", value=40)
    assert states(st)["Fillet1"] == "error"


def test_shell_of_a_thin_legged_l():
    """足の細い L のシェル。厚さが足の半分を超えると、足の中には空洞ができない。面の名前は、厚さを変えて戻しても同じ。"""
    api = App("brep")
    d = api.call("doc.new", {"name": "Leg"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": d, **p})
    call("sketch.new", plane={"plane": "Top"})
    corners = [[0, 0], [30, 0], [30, 4], [12, 4], [12, 20], [0, 20]]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        call("sketch.add", kind="line", points=[a, b])
    solid = call("feature.add", type="extrude", sketch="Sketch1", distance=10)["volume"]
    assert solid == pytest.approx((30 * 4 + 12 * 16) * 10, rel=1e-9)
    st = call("feature.add", type="shell", faces=["Extrude1/end"], thickness=1)
    seen = {}
    for t in (1, 3, 1.5, 3):
        st = call("feature.edit", id="Shell1", key="thickness", value=t)
        assert states(st)["Shell1"] == "ok"
        # 芯: 太い足は 1 辺ずつ t だけ縮み、細い足は幅が 4 − 2t
        core = (12 - 2 * t) * (20 - 2 * t) + (18 * (4 - 2 * t) if t < 2 else 0)
        assert solid - st["volume"] == pytest.approx(core * (10 - t), rel=1e-9)
        faces = names(api, d, "face")
        assert seen.setdefault(t, faces) == faces
    # 何も残らない厚さは断る
    st = call("feature.edit", id="Shell1", key="thickness", value=7)
    assert states(st)["Shell1"] == "error"


def rolled_fillet(big, thin, r):
    """太さ `big` の円柱に直角に付いた、太さ `thin` の円柱の付け根の丸みの体積。

    球を転がした跡の高さを、細い円柱の軸の向きに見て、点ごとに足す（カーネルは使わない）。
    """
    far = thin + r
    t = np.linspace(0, 2 * math.pi, 721)
    y, z = far * np.cos(t), far * np.sin(t)
    level = np.sqrt((big + r) ** 2 - y * y)
    total, turns, steps = 0.0, 90, 80
    for a in (np.arange(turns) + 0.5) * (math.pi / 2 / turns):
        w = (np.arange(steps) + 0.5) / steps * math.sqrt(r)  # 壁のそばを細かく刻む
        s = thin + w * w
        py, pz = s * math.cos(a), s * math.sin(a)
        off = (y[None] - py[:, None]) ** 2 + (z[None] - pz[:, None]) ** 2
        ball = np.where(off < r * r, level[None] - np.sqrt(np.maximum(r * r - off, 0)), np.inf)
        inside = np.hypot(py * (big + r) / big, pz) < far
        thick = np.where(inside, ball.min(axis=1) - np.sqrt(big * big - py * py), 0)
        total += float((np.maximum(thick, 0) * s * 2 * w).sum()) * math.sqrt(r) / steps
    return 4 * total * (math.pi / 2 / turns)


def test_fillet_along_a_general_rim(tmp_path):
    """円柱から横に出た円柱の付け根（断面が縁に沿って変わる）を丸めて、半径を直して、STEP で往復し、シェルにする。"""
    api = App("brep")
    d = api.call("doc.new", {"name": "Tee"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": d, **p})
    sides = []
    for k, (plane, radius) in enumerate([("Front", 6), ("Right", 2.5)], 1):
        call("sketch.new", plane={"plane": plane})
        circle = call("sketch.add", kind="circle", points=[[0, 0], [radius, 0]])["created"][0]
        st = call(
            "feature.add", type="extrude", sketch=f"Sketch{k}", distance=[20, 12][k - 1], end=["mid", "blind"][k - 1]
        )
        sides.append(f"Extrude{k}/side/{circle}")
    plain = st["volume"]
    st = call("feature.add", type="fillet", edges=[f"E[{sides[0]}|{sides[1]}]"], radius=0.8)
    assert states(st)["Fillet1"] == "ok"
    assert st["volume"] - plain == pytest.approx(rolled_fillet(6, 2.5, 0.8), rel=5e-3)
    faces = names(api, d, "face")
    assert sum(n.startswith("Fillet1/fillet/") for n in faces) == 1 and set(sides) <= set(faces)
    st = call("feature.edit", id="Fillet1", key="radius", value=1.5)
    assert st["volume"] - plain == pytest.approx(rolled_fillet(6, 2.5, 1.5), rel=5e-3)
    assert states(st)["Fillet1"] == "ok"
    out = tmp_path / "tee.step"
    call("doc.export", path=str(out))
    assert "B_SPLINE_SURFACE" in out.read_text(encoding="utf-8")
    again = api.call("doc.open", {"path": str(out)})
    assert list(states(again).values()) == ["ok"]
    assert again["volume"] == pytest.approx(st["volume"], rel=1e-7)
    assert len(names(api, again["doc"], "face")) == len(faces)
    # 丸みの内側の壁は、中心の跡が同じで、厚さだけ太い丸みになる
    solid = st["volume"]
    st = call("feature.add", type="shell", faces=["Extrude1/end"], thickness=1)
    assert states(st)["Shell1"] == "ok"
    inside = math.pi * 5**2 * 19  # 主の円柱の中。これに、枝の中（半径 1.5、長さ 6 ほど）が加わる
    assert inside < solid - st["volume"] < inside + math.pi * 1.5**2 * 8


def test_fillet_along_a_rim_with_ends():
    """真ん中で切った T 字の配管。付け根の縁は切り口で行き止まりになり、丸みの体積は、切る前のちょうど半分。"""
    api = App("brep")
    d = api.call("doc.new", {"name": "HalfTee"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": d, **p})
    sides = []
    for k, (plane, radius) in enumerate([("Front", 6), ("Right", 2.5)], 1):
        call("sketch.new", plane={"plane": plane})
        circle = call("sketch.add", kind="circle", points=[[0, 0], [radius, 0]])["created"][0]
        call("feature.add", type="extrude", sketch=f"Sketch{k}", distance=[20, 12][k - 1], end=["mid", "blind"][k - 1])
        sides.append(f"Extrude{k}/side/{circle}")
    call("sketch.new", plane={"plane": "Front"})
    call("sketch.add", kind="rect", points=[[-20, -20], [20, 20]])
    plain = call("feature.add", type="extrude", sketch="Sketch3", distance=30, op="cut")["volume"]
    st = call("feature.add", type="fillet", edges=[f"E[{sides[0]}|{sides[1]}]"], radius=0.8)
    for radius in (0.8, 1.5):
        st = call("feature.edit", id="Fillet1", key="radius", value=radius)
        assert states(st)["Fillet1"] == "ok"
        assert st["volume"] - plain == pytest.approx(rolled_fillet(6, 2.5, radius) / 2, rel=5e-3)
