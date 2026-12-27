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


def arm(api):
    """軸 (5, 6) のまわりに回るピンの列: 1（固定）← 2 ← 3 と、3 にロックした 4、つながりの無い 5。横に、溝を滑る長さ 60 の箱。"""
    pin = make_part(api, "circle", [[0, 0], [10, 0]], 50, "Pin")
    bar = make_part(api, "rect", [[0, 0], [60, 20]], 10, "Bar")
    a = api.call("asm.new", {"name": "Arm"})["doc"]
    for z in range(5):
        st = api.call("asm.add", {"doc": a, "part": pin, "position": [5, 6, 80 * z], "fixed": z == 0})
    api.call("asm.add", {"doc": a, "part": bar, "position": [100, 0, 0], "fixed": False})
    side = next(n for n in st["parts"][pin]["face_names"] if "side" in n)
    mate = lambda kind, a_, b_: api.call("asm.mate", {"doc": a, "type": kind, "a": a_, "b": b_})
    mate("concentric", ["Pin<3>", side], ["Pin<2>", side])  # 付けた順でなく、固定した部品からたどる
    mate("concentric", ["Pin<1>", side], ["Pin<2>", side])
    mate("lock", ["Pin<3>", "Front"], ["Pin<4>", "Front"])
    mate("coincident", ["Pin<1>", "Front"], ["Bar<1>", "Front"])
    mate("coincident", ["Pin<1>", "Top"], ["Bar<1>", "Top"])
    return a


def test_mates_move_when_nothing_is_set(tmp_path):
    """動きの設定が無ければ、合致が残している動きで動く（D178）。先の部品は手前の部品に載り、ロックした部品は付いてくる。"""
    api = App("brep")
    a = arm(api)
    path = str(tmp_path / "arm.cadscene")
    assert api.call("doc.export", {"doc": a, "path": path})["movable"] == 3
    _, motion = exported(api, a, path)
    joints = {j["id"]: j for j in motion["joints"]}
    assert set(joints) == {"Pin<2>", "Pin<3>", "Bar<1>"}
    near, far, bar = (joints[k] for k in ("Pin<2>", "Pin<3>", "Bar<1>"))
    assert near["kind"] == "hinge" and near["origin"][:2] == pytest.approx([5, 6]) and "on" not in near
    assert (near["min"], near["max"]) == (-180, 180) and abs(near["axis"][2]) == pytest.approx(1)
    assert far["on"] == "Pin<2>" and far["parts"] == ["Pin_3", "Pin_4"]
    assert bar["kind"] == "slide" and abs(bar["axis"][0]) == pytest.approx(1)
    assert (bar["min"], bar["max"]) == (pytest.approx(-60), pytest.approx(60))
    # 設定を 1 つでも付ければ、それだけが動く
    add(api, a, kind="slide", parts=["Pin<5>"], axis=[["Pin<5>", "Front"]])
    _, motion = exported(api, a, path)
    assert [j["parts"] for j in motion["joints"]] == [["Pin_5"]]


def test_motions_inside_a_subassembly(cabinet, tmp_path):
    """中のアセンブリの動きも、置いた場所と向きで書き出され、外の動きに載る（D178）。"""
    api, a, d = cabinet
    all_motions(api, a, d)
    top = api.call("asm.new", {"name": "Room"})["doc"]
    half = 2**-0.5  # y 軸のまわりに 90°: (x, y, z) → (z, y, -x)
    api.call(
        "asm.add", {"doc": top, "part": a, "position": [0, 0, 1000], "rotation": [half, 0, half, 0], "name": "Unit"}
    )
    _, before = exported(api, top, tmp_path / "still.cadscene")
    assert len(before["joints"]) == 3 and all(j.get("on") != "Motion1" for j in before["joints"])
    add(api, top, kind="slide", parts=["Unit<1>"], axis=[["Unit<1>", "Top"]])
    _, motion = exported(api, top, tmp_path / "room.cadscene")
    unit, door, key, drawer = motion["joints"]
    assert (unit["id"], unit["parts"]) == ("Motion1", [])  # 部品は、すべて中の動きのもの
    assert door["id"] == "Unit<1>/Motion1" and door["on"] == drawer["on"] == "Motion1" and key["on"] == door["id"]
    assert door["origin"][0::2] == pytest.approx([300, 600]) and door["axis"] == pytest.approx([0, 1, 0])
    assert drawer["axis"] == pytest.approx([1, 0, 0]) and drawer["parts"] == ["Unit_1__Drawer_1"]
    assert motion["lights"][0]["when"] == {"button": key["id"]}
    assert motion["actions"] == [{"button": key["id"], "joint": door["id"]}]
    # 合致だけのアセンブリを中に置いても動く
    room = api.call("asm.new", {"name": "Hall"})["doc"]
    api.call("asm.add", {"doc": room, "part": arm(api), "position": [0, 0, 1000]})
    _, motion = exported(api, room, tmp_path / "hall.cadscene")
    assert [(j["id"], j.get("on")) for j in motion["joints"]][:2] == [
        ("Arm<1>/Pin<2>", None),
        ("Arm<1>/Pin<3>", "Arm<1>/Pin<2>"),
    ]


@pytest.mark.skipif(sys.platform != "darwin", reason="usdchecker は Mac だけにある")
def test_apple_checker_accepts_usdz(cabinet, tmp_path):
    api, a, d = cabinet
    api.call("appearance.set", {"doc": d["door"], "color": "#ff0000", "faces": [face(api, d["door"], [0, 0, 1])]})
    api.call("doc.export", {"doc": a, "path": str(tmp_path / "a.usdz")})
    r = subprocess.run(["usdchecker", "--arkit", str(tmp_path / "a.usdz")], capture_output=True, text=True)
    assert r.returncode == 0, r.stdout + r.stderr


STEPS = lambda button, slide, hinge: [
    {"do": "hold", "button": button, "motion": slide},
    {"do": "move", "to": {hinge: 90, slide: 0}},
    {"do": "wait", "seconds": 0.5},
]


def loose_ball(api, a, name="Ball", at=(800, 0, 0)):
    """幅 100・高さ 50・厚さ 40 の、自由に動く塊。"""
    did = make_part(api, "rect", [[0, 0], [100, 50]], 40, name)
    api.call("asm.add", {"doc": a, "part": did, "position": list(at), "fixed": True})
    return f"{name}<1>"


def test_sequence_and_loose_parts(cabinet, tmp_path):
    """手順と自由な部品（D175）が CAD データに残り、書き出しに入る。重さは体積 × 密度。"""
    api, a, d = cabinet
    hinge, button, slide, _ = all_motions(api, a, d)
    m = {x["id"]: x for x in api.call("doc.state", {"doc": a})["motions"]}
    known = ("kind", "name", "parts", "axis", "max")
    add(api, a, id=hinge, speed=45, **{k: m[hinge][k] for k in known})
    st = api.call("asm.sequence", {"doc": a, "steps": STEPS(button, slide, hinge)})
    assert st["sequence"] == STEPS(button, slide, hinge)
    ball = loose_ball(api, a)
    st = api.call("asm.loose", {"doc": a, "parts": [ball], "density": 0.5})
    assert st["loose"] == {ball: 0.5}
    _, motion = exported(api, a, tmp_path / "play.cadscene")
    assert motion["steps"] == STEPS(button, slide, hinge) and motion["joints"][0]["speed"] == 45
    assert motion["bodies"] == [{"parts": ["Ball_1"], "mass": pytest.approx(0.1)}]  # 200 cm³ × 0.5 g/cm³
    assert motion["lights"][0]["when"] == {"turn": button}  # 手順で待つボタンは、押す番のときに光る
    for name, doc in [*d.items(), ("asm", a), ("ball", st["components"][-1]["source"])]:
        api.call("doc.save", {"doc": doc, "path": str(tmp_path / f"{name}.usda")})
    again = App("brep").call("doc.open", {"path": str(tmp_path / "asm.usda")})
    assert (again["sequence"], again["loose"]) == (st["sequence"], st["loose"]) and not again["modified"]
    # 消えた相手の手順だけが抜ける。ボタンを待つ所が無くなれば、手順ごと消える
    st = api.call("asm.delete", {"doc": a, "ids": [hinge]})
    assert st["sequence"][1] == {"do": "move", "to": {slide: 0}}
    st = api.call("asm.delete", {"doc": a, "ids": [button, ball]})
    assert st["sequence"] == [] and st["loose"] == {}


def test_coins_and_the_display(cabinet, tmp_path):
    """コインを待つ手順（D177）: 残りを映す面が、世界座標の点と向きで書き出される。"""
    api, a, d = cabinet
    hinge, button, slide, _ = all_motions(api, a, d)
    ball = loose_ball(api, a)
    doc = next(c["source"] for c in api.call("doc.state", {"doc": a})["components"] if c["id"] == ball)
    coin = {"do": "coin", "button": button, "display": [ball, face(api, doc, [0, 0, 1])]}
    st = api.call("asm.sequence", {"doc": a, "steps": [coin, {"do": "move", "to": {slide: 0}}]})
    assert st["sequence"][0] == coin
    _, motion = exported(api, a, tmp_path / "coin.cadscene")
    display = motion["steps"][0]["display"]
    assert display["part"] == "Ball_1" and display["normal"] == pytest.approx([0, 0, 1])
    assert display["origin"][2] == pytest.approx(40)
    assert motion["lights"][0]["when"] == {"turn": button}
    st = api.call("asm.delete", {"doc": a, "ids": [ball]})  # 映す部品が消えても、手順は残る
    assert st["sequence"][0] == {"do": "coin", "button": button}
    with pytest.raises(RpcError, match="手順 1: 待つ相手は、ボタン"):
        api.call("asm.sequence", {"doc": a, "steps": [{"do": "coin", "button": hinge}]})


def test_sequence_mistakes_are_refused(cabinet):
    api, a, d = cabinet
    hinge, button, slide, _ = all_motions(api, a, d)
    ball = loose_ball(api, a)
    sequence = lambda *steps: api.call("asm.sequence", {"doc": a, "steps": list(steps)})
    press = {"do": "press", "button": button}
    for message, steps in (
        ("手順 1: 待つ相手は、ボタン", [{"do": "press", "button": hinge}]),
        ("手順 2: .*0 〜 110", [press, {"do": "move", "to": {hinge: 120}}]),
        ("手順で動かせるのは", [press, {"do": "move", "to": {button: 1}}]),
        ("ボタンを待つ所", [{"do": "wait", "seconds": 1}]),
        ("0 より大きく", [press, {"do": "wait", "seconds": 0}]),
    ):
        with pytest.raises(RpcError, match=message):
            sequence(*steps)
    sequence(*STEPS(button, slide, hinge))
    m = {x["id"]: x for x in api.call("doc.state", {"doc": a})["motions"]}
    p = lambda i, **more: {k: m[i][k] for k in ("kind", "name", "parts", "axis", "max")} | {"id": i} | more
    for message, change in (
        ("範囲の外", p(hinge, max=60)),
        ("種類は変えられません", p(slide, kind="button")),
        ("回る動きだけ", p(slide, force=100)),
        ("載っているので", p(hinge, force=100)),
        ("0 より大きく", p(hinge, speed=-1)),
    ):
        with pytest.raises(RpcError, match=message):
            add(api, a, **change)
    api.call("asm.loose", {"doc": a, "parts": [ball], "density": 1})
    with pytest.raises(RpcError, match="自由にはできません"):
        api.call("asm.loose", {"doc": a, "parts": ["扉<1>"], "density": 1})
    with pytest.raises(RpcError, match="自由に動く部品"):
        add(api, a, kind="slide", parts=[ball])


def test_finish_reaches_the_materials(cabinet, tmp_path):
    """仕上げ（D174）は、保存しても残り、GLB・USDZ・3MF・OBJ の材質になる。"""
    api, a, d = cabinet
    api.call("appearance.set", {"doc": d["door"], "color": "#9AA3AB/Metal"})
    st = api.call("appearance.set", {"doc": d["key"], "color": "#ffffff/glass"})
    assert st["appearance"]["part"] == "#ffffff/glass" and st["mesh"]["part_color"] == "#ffffff/glass"
    with pytest.raises(RpcError, match="仕上げは"):
        api.call("appearance.set", {"doc": d["key"], "color": "#ffffff/wood"})
    usda, _ = exported(api, a, tmp_path / "a.cadscene")
    assert usda.count("inputs:metallic = 1") == 1 and usda.count("inputs:opacity = 0.22") == 1
    out = {ext: tmp_path / f"a.{ext}" for ext in ("glb", "3mf", "obj")}
    for path in out.values():
        api.call("doc.export", {"doc": a, "path": str(path)})
    data = out["glb"].read_bytes()
    gltf = json.loads(data[20 : 20 + int.from_bytes(data[12:16], "little")])
    made = {m["name"]: m for m in gltf["materials"]}
    assert made["color_9aa3ab_metal"]["pbrMetallicRoughness"]["metallicFactor"] == 1
    assert made["color_ffffff_glass"]["alphaMode"] == "BLEND"
    with zipfile.ZipFile(out["3mf"]) as z:
        assert 'displaycolor="#FFFFFF38"' in z.read("3D/3dmodel.model").decode()
    assert "newmtl color_ffffff_glass\nKd 1.0000 1.0000 1.0000\nd 0.22" in (tmp_path / "a.mtl").read_text()
