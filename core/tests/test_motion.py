"""手で動かすときの動き（D173）: 扉・引き出し・ボタンを付け、軸が寸法に付いてくることと、Vision Pro 向けの書き出しを見る。"""

import base64
import io
import json
import subprocess
import sys
import zipfile

import numpy as np
import pytest
from helpers import App, RpcError, make_part


def face(api, doc, normal):
    """パートの面のうち、外向きが normal のものの名前。"""
    m = api.call("doc.state", {"doc": doc})["mesh"]
    array = lambda key, kind: np.frombuffer(base64.b64decode(m[key]), kind)
    corners = array("positions", "<f4").reshape(-1, 3)[array("indices", "<u4").reshape(-1, 3)]
    out = np.cross(corners[:, 1] - corners[:, 0], corners[:, 2] - corners[:, 0])
    at = np.argmax(out @ normal / np.linalg.norm(out, axis=1))
    return m["face_names"][array("face_of_triangle", "<u4")[at]]


@pytest.fixture
def cabinet():
    """幅 400・高さ 600・厚さ 20 の扉（箱の手前 z = 300 に置く）と、その表のボタン、引き出し。"""
    api = App("brep")
    door = make_part(api, "rect", [[0, 0], [400, 600]], 20, "扉")
    key = make_part(api, "rect", [[0, 0], [30, 30]], 5, "Key")
    box = make_part(api, "rect", [[0, 0], [400, 200]], 250, "Drawer")
    a = api.call("asm.new", {"name": "棚"})["doc"]
    for part, at in ((door, [0, 0, 300]), (key, [50, 300, 320]), (box, [0, -250, 0])):
        api.call("asm.add", {"doc": a, "part": part, "position": at, "fixed": True})
    return api, a, {"door": door, "key": key, "box": box}


def add(api, a, **p):
    st = api.call("asm.motion", {"doc": a, **p})
    return st["created"][0], st


def all_motions(api, a, d):
    side, back = (face(api, d["door"], n) for n in ([1, 0, 0], [0, 0, -1]))
    hinge, _ = add(api, a, kind="hinge", name="扉", parts=["扉<1>"], axis=[["扉<1>", side], ["扉<1>", back]], max=110)
    key_front = face(api, d["key"], [0, 0, 1])
    button, _ = add(
        api, a, kind="button", parts=["Key<1>"], axis=[["Key<1>", key_front]], on=hinge, max=4, latching=True,
        lamps=[{"part": "Drawer<1>", "color": "#FF8000"}], drives=[hinge],
    )  # fmt: skip
    slide, st = add(api, a, kind="slide", parts=["Drawer<1>"], axis=[["Drawer<1>", face(api, d["box"], [0, 0, 1])]])
    return hinge, button, slide, st


def test_axes_come_from_faces_and_follow_the_size(cabinet):
    api, a, d = cabinet
    hinge, button, slide, st = all_motions(api, a, d)
    m = {x["id"]: x for x in st["motions"]}
    assert m[hinge]["origin"][0::2] == pytest.approx([400, 300]) and m[hinge]["dir"] == pytest.approx([0, 1, 0])
    assert m[button]["dir"] == pytest.approx([0, 0, -1])  # ボタンは奥へ入る
    assert m[slide]["dir"] == pytest.approx([0, 0, 1])  # 引き出しは手前へ出る
    assert m[button]["lamps"] == [{"part": "Drawer<1>", "color": "#ff8000"}]
    flipped = {"kind": "slide", "parts": ["Drawer<1>"], "axis": m[slide]["axis"], "flip": True}
    assert api.call("asm.motion_try", {"doc": a, **flipped})["dir"] == pytest.approx([0, 0, -1])
    # 扉の厚さを 20 → 35 にすると、表の面で決めた軸も付いてくる
    side, front = face(api, d["door"], [1, 0, 0]), face(api, d["door"], [0, 0, 1])
    add(api, a, id=hinge, kind="hinge", parts=["扉<1>"], axis=[["扉<1>", side], ["扉<1>", front]], max=110)
    api.call("feature.edit", {"doc": d["door"], "id": "Extrude1", "key": "distance", "value": 35})
    moved = api.call("doc.state", {"doc": a})["motions"][0]
    assert moved["id"] == hinge and moved["origin"][0::2] == pytest.approx([400, 335])


def test_axis_from_mates(cabinet):
    """面を選ばなければ、合致が残している動きを使う。無ければ断る。"""
    api, a, d = cabinet
    with pytest.raises(RpcError, match="回る軸の面"):
        add(api, a, kind="hinge", parts=["扉<1>"])
    pin = make_part(api, "circle", [[0, 0], [10, 0]], 50, "Pin")
    b = api.call("asm.new", {"name": "組"})["doc"]
    for at in ([5, 6, 0], [5, 6, 80]):
        st = api.call("asm.add", {"doc": b, "part": pin, "position": at})
    side = next(n for n in st["parts"][pin]["face_names"] if "side" in n)
    api.call("asm.mate", {"doc": b, "type": "concentric", "a": ["Pin<1>", side], "b": ["Pin<2>", side]})
    _, st = add(api, b, kind="hinge", parts=["Pin<2>"])
    assert st["motions"][0]["origin"][:2] == pytest.approx([5, 6]) and abs(st["motions"][0]["dir"][2]) == pytest.approx(
        1
    )


def test_mistakes_are_refused(cabinet):
    api, a, d = cabinet
    hinge, button, slide, _ = all_motions(api, a, d)
    back, front = face(api, d["door"], [0, 0, -1]), face(api, d["door"], [0, 0, 1])
    wrong = [
        ("もう「扉」で動きます", dict(kind="slide", parts=["扉<1>"], axis=[["扉<1>", front]])),
        ("もう 1 つ平らな面", dict(id=hinge, kind="hinge", parts=["扉<1>"], axis=[["扉<1>", back]])),
        ("平行", dict(id=hinge, kind="hinge", parts=["扉<1>"], axis=[["扉<1>", back], ["扉<1>", front]])),
        ("自分に戻ります", dict(id=hinge, kind="slide", parts=["扉<1>"], axis=[["扉<1>", back]], on=button)),
        ("ボタンにはできません", dict(id=hinge, kind="button", parts=["扉<1>"], axis=[["扉<1>", back]])),
        ("最小 ≦ 0 < 最大", dict(id=slide, kind="slide", parts=["Drawer<1>"], min=5, max=10)),
        ("ボタンだけ", dict(id=slide, kind="slide", parts=["Drawer<1>"], latching=True)),
        ("もう「ボタン」で光ります", dict(id=slide, kind="slide", parts=["Drawer<1>"],
                                          lamps=[{"part": "Drawer<1>", "color": "#ffffff"}])),
        ("動かす部品", dict(id=slide, kind="slide", parts=[])),
        ("動き Motion9 がありません", dict(id="Motion9", kind="slide", parts=["Drawer<1>"])),
    ]  # fmt: skip
    before = api.call("doc.state", {"doc": a})["motions"]
    for message, p in wrong:
        with pytest.raises(RpcError, match=message):
            add(api, a, **p)
    assert api.call("doc.state", {"doc": a})["motions"] == before
    tried = api.call("asm.motion_try", {"doc": a, "kind": "hinge", "parts": ["扉<1>"], "axis": [["扉<1>", back]]})
    assert tried["dir"] is None and "もう 1 つ" in tried["error"]


def test_deleting_undoing_and_saving(cabinet, tmp_path):
    api, a, d = cabinet
    hinge, button, slide, st = all_motions(api, a, d)
    before = st["motions"]
    st = api.call("asm.delete", {"doc": a, "ids": [hinge]})  # 載っていた・動かしていた相手が消える
    assert [m["id"] for m in st["motions"]] == [button, slide]
    assert "on" not in st["motions"][0] and "drives" not in st["motions"][0]
    assert api.call("edit.undo", {"doc": a})["motions"] == before
    st = api.call("asm.delete", {"doc": a, "ids": ["Drawer<1>"]})  # 部品が消えると、その動きとランプも消える
    assert [m["id"] for m in st["motions"]] == [hinge, button] and "lamps" not in st["motions"][1]
    api.call("edit.undo", {"doc": a})
    for name, doc in [*d.items(), ("asm", a)]:
        api.call("doc.save", {"doc": doc, "path": str(tmp_path / f"{name}.usda")})
    again = App("brep").call("doc.open", {"path": str(tmp_path / "asm.usda")})
    assert again["motions"] == before and not again["modified"]


def exported(api, doc, path):
    api.call("doc.export", {"doc": doc, "path": str(path)})
    with zipfile.ZipFile(path) as z:
        assert z.namelist() == ["model.usdz", "motion.json"]
        assert all(i.compress_type == zipfile.ZIP_STORED for i in z.infolist())
        with zipfile.ZipFile(io.BytesIO(z.read("model.usdz"))) as inner:
            return inner.read("model.usda").decode(), json.loads(z.read("motion.json"))


def test_cadscene(cabinet, tmp_path):
    api, a, d = cabinet
    hinge, button, slide, _ = all_motions(api, a, d)
    usda, motion = exported(api, a, tmp_path / "棚.cadscene")
    assert [usda.count(f'def Mesh "{n}"') for n in ("_1", "Key_1", "Drawer_1")] == [1, 1, 1]
    assert "(0.4, 0.6, 0.32)" in usda  # 扉の角。メートルで、置いた位置に
    door, key, drawer = motion["joints"]
    assert door["parts"] == ["_1"] and door["origin"][0::2] == pytest.approx([400, 300]) and door["max"] == 110
    assert key["on"] == hinge and key["latching"] and key["axis"] == pytest.approx([0, 0, -1])
    assert "origin" not in drawer and drawer["max"] == 300
    assert motion["lights"] == [{"part": "Drawer_1", "color": "#ff8000", "when": {"button": button}}]
    assert motion["actions"] == [{"button": button, "joint": hinge}]
    # パートだけでも、置いて眺めるものになる
    usda, motion = exported(api, d["key"], tmp_path / "key.cadscene")
    assert 'def Mesh "Key"' in usda and motion["joints"] == []


def test_subassembly_moves_as_one(cabinet, tmp_path):
    api, a, d = cabinet
    top = api.call("asm.new", {"name": "Room"})["doc"]
    api.call("asm.add", {"doc": top, "part": a, "position": [0, 0, 1000], "name": "Unit"})
    add(api, top, kind="slide", parts=["Unit<1>"], axis=[["Unit<1>", "Front"]])
    usda, motion = exported(api, top, tmp_path / "room.cadscene")
    parts = motion["joints"][0]["parts"]
    assert len(parts) == 3 and all(f'def Mesh "{p}"' in usda for p in parts)


@pytest.mark.skipif(sys.platform != "darwin", reason="usdchecker は Mac だけにある")
def test_apple_checker_accepts_usdz(cabinet, tmp_path):
    api, a, d = cabinet
    api.call("appearance.set", {"doc": d["door"], "color": "#ff0000", "faces": [face(api, d["door"], [0, 0, 1])]})
    api.call("doc.export", {"doc": a, "path": str(tmp_path / "a.usdz")})
    r = subprocess.run(["usdchecker", "--arkit", str(tmp_path / "a.usdz")], capture_output=True, text=True)
    assert r.returncode == 0, r.stdout + r.stderr
