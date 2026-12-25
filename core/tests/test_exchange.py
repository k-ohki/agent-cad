"""メッシュのファイル（STL・3MF・OBJ）の読み込み・書き出し（D71）。"""

import json
import math
import re
import struct
import zipfile

import numpy as np
import pytest
from helpers import App, RpcError, make_part


def box(lx=40.0, ly=20.0, lz=10.0):
    """直方体（外向き）。面ごとに別の頂点を持つ三角形スープにして、溶接を確かめる。"""
    P = np.array([[x, y, z] for x in (0, lx) for y in (0, ly) for z in (0, lz)], float)
    quads = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    tri = [t for a, b, c, d in quads for t in ((a, b, c), (a, c, d))]
    T = P[np.array(tri)]
    return T.reshape(-1, 3), np.arange(len(T) * 3).reshape(-1, 3)


def cylinder(r=5.0, h=12.0, n=48):
    ang = np.linspace(0, 2 * math.pi, n, endpoint=False)
    ring = np.c_[r * np.cos(ang), r * np.sin(ang)]
    P = np.vstack([np.c_[ring, np.zeros(n)], np.c_[ring, np.full(n, h)], [[0, 0, 0], [0, 0, h]]])
    tri = []
    for i in range(n):
        j = (i + 1) % n
        tri += [(i, j, n + j), (i, n + j, n + i), (2 * n, j, i), (2 * n + 1, n + i, n + j)]
    return P, np.array(tri)


def write_mesh(path, P, T):
    """バイナリの STL を書く。"""
    data = np.zeros(len(T), dtype=[("normal", "<f4", 3), ("corners", "<f4", (3, 3)), ("extra", "<u2")])
    data["corners"] = P[T]
    path.write_bytes(bytes(80) + struct.pack("<I", len(T)) + data.tobytes())
    return str(path)


def bbox(api, path):
    """メッシュのファイルを開いたときの、外接箱。"""
    return api.call("doc.open", {"path": str(path)})["mesh"]["bbox"]


@pytest.fixture
def api():
    return App("prism")


def test_open_mesh_as_part_sketch_and_save(api, tmp_path):
    P, T = box()
    st = api.call("doc.open", {"path": write_mesh(tmp_path / "blk.stl", P, T)})
    d = st["doc"]
    assert st["name"] == "blk" and st["path"] is None and st["modified"]
    assert [(t["id"], t["type"], t["state"]) for t in st["tree"]] == [("Import1", "import", "ok")]
    assert st["volume"] == pytest.approx(8000) and len(st["mesh"]["face_names"]) == 6
    assert not st["mesh"]["closed"]  # 開いた形かもしれないので、裏の面も描く
    top = next(n for n in st["mesh"]["face_names"] if n.startswith("Import1/F"))
    # 面にスケッチは描けるが、形を変える演算はエラー（ツリーは壊れない）
    api.call("sketch.new", {"doc": d, "plane": {"face": top}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[1, 1], [3, 3]]})
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 5})
    assert st["tree"][-1]["state"] == "error" and "メッシュ" in st["tree"][-1]["message"]
    r = api.call("doc.save", {"doc": d, "path": str(tmp_path / "blk.usda")})
    st2 = App("prism").call("doc.open", {"path": r["path"]})
    assert st2["tree"][0]["state"] == "ok" and st2["volume"] == pytest.approx(8000)


def test_imported_part_in_assembly_with_mate_and_export(api, tmp_path):
    P, T = cylinder()
    pin = api.call("doc.open", {"path": write_mesh(tmp_path / "pin.stl", P, T)})
    blk = make_part(api, "rect", [[0, 0], [40, 20]], 10, "Block")
    a = api.call("asm.new")["doc"]
    api.call("asm.add", {"doc": a, "part": blk})
    st = api.call("asm.add", {"doc": a, "part": pin["doc"]})
    assert st["parts"][pin["doc"]]["face_names"] == ["Import1/F1", "Import1/F2", "Import1/F3"]
    bottom = "Import1/F2"  # cylinder() の三角形の順: 側面・底・上
    st = api.call(
        "asm.mate", {"doc": a, "type": "coincident", "a": ["Block<1>", "Extrude1/end"], "b": ["pin<1>", bottom]}
    )
    assert st["solve"]["status"] == "ok"
    r = api.call("doc.export", {"doc": a, "path": str(tmp_path / "asm.3mf")})
    assert r["objects"] == 2
    model = zipfile.ZipFile(r["path"]).read("3D/3dmodel.model").decode()
    assert re.findall(r'<object [^>]*name="([^"]*)"', model) == ["Block&lt;1&gt;", "pin&lt;1&gt;"]
    lo, hi = bbox(api, r["path"])
    assert hi[2] == pytest.approx(10 + 12, abs=1e-4) or lo[2] == pytest.approx(10 - 12, abs=1e-4)


@pytest.mark.parametrize("ext", ["stl", "3mf", "obj"])
def test_export_part_with_colors(api, tmp_path, ext):
    d = make_part(api, "rect", [[0, 0], [40, 20]], 10, "Block")
    api.call("appearance.set", {"doc": d, "face": "Extrude1/end", "color": "#00ff00"})
    r = api.call("doc.export", {"doc": d, "path": str(tmp_path / f"b.{ext}")})
    assert r["triangles"] >= 12
    assert bbox(api, r["path"])[1] == pytest.approx([40, 20, 10])
    if ext == "3mf":
        model = zipfile.ZipFile(r["path"]).read("3D/3dmodel.model").decode().lower()
        colors = set(re.findall(r'color="(#[0-9a-f]{6})', model))
        assert "#00ff00" in colors and len(colors) == 2
    if ext == "obj":
        assert "Kd 0.0000 1.0000 0.0000" in (tmp_path / "b.mtl").read_text()


def read_glb(path):
    """テスト用の GLB の読み取り: (JSON, アクセサ番号 → numpy 配列)。"""
    b = open(path, "rb").read()
    magic, ver, total = struct.unpack_from("<4sII", b)
    assert (magic, ver, total) == (b"glTF", 2, len(b))
    jl, jt = struct.unpack_from("<I4s", b, 12)
    assert jt == b"JSON" and jl % 4 == 0
    doc = json.loads(b[20 : 20 + jl])
    bl, bt = struct.unpack_from("<I4s", b, 20 + jl)
    assert bt == b"BIN\x00" and bl == doc["buffers"][0]["byteLength"]
    blob = b[28 + jl : 28 + jl + bl]
    ncomp = {"SCALAR": 1, "VEC3": 3}
    dt = {5126: "<f4", 5125: "<u4"}

    def acc(i):
        a = doc["accessors"][i]
        v = doc["bufferViews"][a["bufferView"]]
        assert v["byteOffset"] % 4 == 0
        arr = np.frombuffer(blob, dt[a["componentType"]], a["count"] * ncomp[a["type"]], v["byteOffset"])
        return arr.reshape(a["count"], -1) if a["type"] != "SCALAR" else arr

    return doc, acc


def test_glb_normals_units_and_colors(api, tmp_path):
    n = 48
    d = api.call("doc.open", {"path": write_mesh(tmp_path / "c.stl", *cylinder(n=n))})["doc"]
    api.call("appearance.set", {"doc": d, "color": "#808080"})
    api.call("appearance.set", {"doc": d, "face": "Import1/F1", "color": "#00ff00"})  # 側面
    path = api.call("doc.export", {"doc": d, "path": str(tmp_path / "c.glb")})["path"]
    doc, acc = read_glb(path)
    color = lambda p: doc["materials"][p["material"]]["pbrMetallicRoughness"]["baseColorFactor"]
    primitives = sorted(doc["meshes"][0]["primitives"], key=lambda p: color(p)[0])
    assert color(primitives[0]) == [0.0, 1.0, 0.0, 1.0]
    assert color(primitives[1])[0] == pytest.approx(0.2158605, abs=1e-5)
    side, caps = primitives
    pos, nor = acc(side["attributes"]["POSITION"]), acc(side["attributes"]["NORMAL"])
    assert np.abs(pos).max() == pytest.approx(0.012, abs=1e-6)  # mm → m
    assert len(pos) == 2 * n  # 側面の頂点は共有（なめらか）
    radial = pos[:, :2] / np.linalg.norm(pos[:, :2], axis=1, keepdims=True)
    assert np.allclose(nor[:, :2], radial, atol=1e-6) and np.allclose(nor[:, 2], 0, atol=1e-6)
    cpos, cnor = acc(caps["attributes"]["POSITION"]), acc(caps["attributes"]["NORMAL"])
    assert len(cpos) == 2 * (n + 1)  # 底と上は側面と頂点を分ける（稜線が立つ）
    assert np.allclose(np.abs(cnor[:, 2]), 1, atol=1e-6)
    assert np.all(np.sign(cnor[:, 2]) == np.where(cpos[:, 2] > 0.006, 1, -1))
    idx = acc(caps["indices"])
    assert idx.max() < len(cpos) and len(idx) == 3 * 2 * n


def test_export_assembly_glb(api, tmp_path):
    d = make_part(api, "rect", [[0, 0], [40, 20]], 10, "Block")
    api.call("appearance.set", {"doc": d, "face": "Extrude1/end", "color": "#00ff00"})
    r = api.call("doc.export", {"doc": d, "path": str(tmp_path / "b.glb")})
    doc, acc = read_glb(r["path"])
    assert [m["name"] for m in doc["meshes"]] == ["Block"] and len(doc["materials"]) == 2
    pos = np.vstack([acc(p["attributes"]["POSITION"]) for p in doc["meshes"][0]["primitives"]])
    assert pos.max(0) == pytest.approx([0.04, 0.02, 0.01], abs=1e-6)
    nor = np.vstack([acc(p["attributes"]["NORMAL"]) for p in doc["meshes"][0]["primitives"]])
    assert np.allclose(np.sort(np.abs(nor), axis=1), [0, 0, 1], atol=1e-6)  # 箱の法線は軸に平行（平らな面）


def test_export_errors(api, tmp_path):
    d = api.call("doc.new")["doc"]
    with pytest.raises(RpcError, match="形状"):
        api.call("doc.export", {"doc": d, "path": str(tmp_path / "e.stl")})
    d = make_part(api, "rect", [[0, 0], [4, 2]], 1, "B")
    with pytest.raises(RpcError, match="形式"):
        api.call("doc.export", {"doc": d, "path": str(tmp_path / "e.iges")})
    with pytest.raises(RpcError, match="細かさ"):
        api.call("doc.export", {"doc": d, "path": str(tmp_path / "e.stl"), "quality": "ultra"})


def test_export_quality_real_kernel(tmp_path):
    api = App("brep")
    d = make_part(api, "circle", [[0, 0], [10, 0]], 5, "Disk")
    n = {
        q: api.call("doc.export", {"doc": d, "path": str(tmp_path / f"{q}.stl"), "quality": q})["triangles"]
        for q in ("coarse", "standard", "fine")
    }
    assert n["coarse"] <= n["standard"] < n["fine"]
    st = api.call("doc.open", {"path": str(tmp_path / "fine.stl")})
    assert st["volume"] == pytest.approx(math.pi * 100 * 5, rel=2e-3)
    assert len(st["mesh"]["face_names"]) == 3
