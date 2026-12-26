"""3D スケッチとフレーム（D170）。点と線・接続部の計算そのものは `core/agentcad_frame/tests`。ここでは、フィーチャーとしての働きを見る。"""

import math

import pytest
from helpers import App, RpcError, comp, make_part

# 30×30 溝 8 の断面積（角 R1.5、溝 4 つ、穴 φ6.8）
SLOT = 8 * 2 + 16.5 * 2 + (16.5 + 7) / 2 * 5
AREA = 900 - (4 - math.pi) * 1.5**2 - 4 * SLOT - math.pi * 3.4**2
# 600×800×400 の線の箱に 30 mm 角。支柱は上下の材の外側まで、横材・奥行材は支柱の間
STAND = 4 * 830 + 4 * 570 + 4 * 370


def new_part():
    api = App("brep")
    api.call("ui.settings", {"show_volume": True})
    return api, api.call("doc.new", {"name": "Stand"})["doc"]


def new_wire():
    api, d = new_part()
    assert api.call("feature.add", {"doc": d, "type": "wire"})["created"] == ["Sketch3D1"]
    return api, d


def draw(api, d, a, b, axis=None, **p):
    """線を引き、[線, 点, 点] を返す。a・b は座標か、点の ID か、{"at", "on"}。"""
    spot = lambda s: {"point": s} if isinstance(s, str) else s if isinstance(s, dict) else {"at": s}
    p = {"doc": d, "id": "Sketch3D1", "from": spot(a), "to": spot(b), "axis": axis, **p}
    return api.call("wire.draw", p)["created"]


def wire(api, d):
    return api.call("wire.state", {"doc": d, "id": "Sketch3D1"})


def fit(api, d, sketch="Sketch3D1", brackets="0"):
    st = api.call("feature.add", {"doc": d, "type": "frame", "sketch": sketch})
    assert st["created"] == ["Frame1"]
    return api.call("feature.set", {"doc": d, "id": "Frame1", "key": "brackets", "value": brackets})


@pytest.fixture
def frame():
    api, d = new_part()
    assert api.call("frame.box", {"doc": d})["created"] == ["Frame1", "Sketch3D1"]
    api.call("feature.set", {"doc": d, "id": "Frame1", "key": "brackets", "value": "0"})
    return api, d


def look(api, d):
    return api.call("frame.state", {"doc": d, "id": "Frame1"})


def change(api, d, **p):
    return api.call("frame.set", {"doc": d, "id": "Frame1", **p})


def lengths(s):
    return [(r["length"], r["count"]) for r in s["list"]]


def at(api, d, xyz):
    """座標が xyz の点の ID。"""
    return next(p["id"] for p in wire(api, d)["points"] if p["at"] == pytest.approx(xyz))


def line(api, d, a, b):
    ends = {at(api, d, a), at(api, d, b)}
    return next(x["id"] for x in wire(api, d)["lines"] if set(x["ends"]) == ends)


def test_lines_are_drawn_in_space():
    api, d = new_wire()
    first, start, corner = draw(api, d, [0, 0, 0], [0, 500, 0], "y", length=700)
    s = wire(api, d)
    assert s["dims"] == [{"id": "D1", "between": [start, corner], "axis": "y", "value": 700, "expr": None}]
    assert s["points"][0]["fixed"] and s["dof"] == 0
    # 斜めの線の先は、空間のどこへでも動く
    tip = draw(api, d, corner, [300, 900, 200])[2]
    s = wire(api, d)
    assert s["dof"] == 3 and [p["id"] for p in s["points"] if p["loose"]] == [tip]
    # 引っ張っても、確かめるだけなら変わらない
    tried = api.call("wire.try_drag", {"doc": d, "id": "Sketch3D1", "point": tip, "to": [100, 900, 0]})
    assert tried["points"][2]["at"] == pytest.approx([100, 900, 0], abs=0.1) and wire(api, d) == s
    api.call("wire.drag", {"doc": d, "id": "Sketch3D1", "point": tip, "to": [300, 1100, 0]})
    st = api.call("wire.measure", {"doc": d, "id": "Sketch3D1", "between": [corner, tip], "value": 250})
    assert st["created"] == ["D2"] and wire(api, d)["lines"][1]["length"] == pytest.approx(250)

    # 寸法はフィーチャーの寸法。式が使え、3D にも出る
    api.call("variable.set", {"doc": d, "name": "h", "expr": "200 * 3"})
    api.call("feature.edit", {"doc": d, "id": "Sketch3D1", "key": "D1", "expr": "h"})
    s = wire(api, d)
    assert s["dims"][0]["expr"] == "h" and s["points"][1]["at"] == pytest.approx([0, 600, 0])
    lines = {
        x["key"]: (x.get("a"), x.get("b")) for x in api.call("feature.dims", {"doc": d, "id": "Sketch3D1"})["dims"]
    }
    assert math.dist(*lines["D1"]) == pytest.approx(600)
    # 式の付いた寸法を消して戻す。線を消すと、その先だけにあった点も消える
    api.call("wire.delete", {"doc": d, "id": "Sketch3D1", "ids": ["D1"]})
    assert [x["id"] for x in wire(api, d)["dims"]] == ["D2"]
    assert api.call("edit.undo", {"doc": d}) and wire(api, d) == s
    api.call("wire.delete", {"doc": d, "id": "Sketch3D1", "ids": [first]})
    assert [p["id"] for p in wire(api, d)["points"]] == [corner, tip]

    for method, p, why in [
        ("draw", {"from": {"point": "P9"}, "to": {"at": [0, 0, 0]}}, "P9"),
        ("draw", {"from": {"point": tip}, "to": {"point": tip}}, "長さ"),
        ("measure", {"between": [corner, tip]}, "もう決まって"),
        ("box", {"size": [10, 0, 10]}, "正の値"),
        ("delete", {"ids": ["L9"]}, "L9"),
    ]:
        before = wire(api, d)
        with pytest.raises(RpcError, match=why):
            api.call(f"wire.{method}", {"doc": d, "id": "Sketch3D1", **p})
        assert wire(api, d) == before


def test_a_section_is_fitted_to_the_lines(frame):
    api, d = frame
    st = api.call("doc.state", {"doc": d})
    assert [t["state"] for t in st["tree"]] == ["ok", "ok"]
    assert st["volume"] == pytest.approx(AREA * STAND, rel=1e-9)
    s = look(api, d)
    assert lengths(s) == [(830, 4), (570, 4), (370, 4)] and s["total"] == pytest.approx(STAND)
    assert s["size"] == pytest.approx([630, 830, 430])
    # 線の寸法を変えると、材が付いてくる
    dims = api.call("feature.dims", {"doc": d, "id": "Frame1"})["dims"]
    assert [(x["label"], x["value"], x["owner"]) for x in dims if "owner" in x] == [
        ("幅 X (D1)", 600, "Sketch3D1"),
        ("高さ Y (D2)", 800, "Sketch3D1"),
        ("奥行 Z (D3)", 400, "Sketch3D1"),
    ]
    width = "D1"
    api.call("feature.edit", {"doc": d, "id": "Sketch3D1", "key": width, "value": 1000})
    assert lengths(look(api, d)) == [(970, 4), (830, 4), (370, 4)]
    # 材が入らない寸法は、理由を出す
    st = api.call("feature.edit", {"doc": d, "id": "Sketch3D1", "key": width, "value": 20})
    assert st["tree"][1]["state"] == "error" and look(api, d)["error"] == st["tree"][1]["message"]
    assert api.call("edit.undo", {"doc": d})["tree"][1]["state"] == "ok"
    # 箱とフレームは 1 つの操作。大きさも選べる
    d = api.call("doc.new", {"name": "Box"})["doc"]
    api.call("frame.box", {"doc": d, "size": [500, 300, 200]})
    assert look(api, d)["size"] == pytest.approx([530, 330, 230])
    assert api.call("edit.undo", {"doc": d})["tree"] == []


def test_the_joint_decides_which_member_runs_through(frame):
    """接続部を 1 つずつ選ぶ。突き当てはどちらを通すか、留めは角の二等分で切る。"""
    api, d = frame
    corner = at(api, d, [0, 800, 0])
    s = look(api, d)
    node = next(n for n in s["nodes"] if n["id"] == corner)
    post, rail, deep = node["members"]
    assert node["at"] == pytest.approx([0, 800, 0]) and not node["miter"]
    length = lambda s, m: next(x["length"] for x in s["members"] if x["id"] == m)
    assert [length(s, m) for m in (post, rail, deep)] == pytest.approx([830, 570, 370])
    st = change(api, d, joints={corner: {"order": [rail, post, deep]}})
    s = look(api, d)
    # 横材が支柱の外側の面まで伸び、支柱は横材の下で止まる
    assert [length(s, m) for m in (post, rail, deep)] == pytest.approx([800, 600, 370])
    assert st["volume"] == pytest.approx(AREA * STAND, rel=1e-9)

    # 平面の四角の枠を、4 か所とも 45° の留めにする。体積は 断面積 × 線の長さ
    api, d = new_wire()
    around = [[0, 0, 0], [500, 0, 0], [500, 300, 0], [0, 300, 0]]
    for i in range(4):
        draw(api, d, around[i], around[(i + 1) % 4], "xy"[i % 2])
    fit(api, d)
    nodes = [n["id"] for n in look(api, d)["nodes"]]
    assert all(n["can_miter"] for n in look(api, d)["nodes"])
    st = change(api, d, joints={n: {"miter": True} for n in nodes})
    s = look(api, d)
    assert [(r["length"], r["slants"], r["count"]) for r in s["list"]] == [
        (pytest.approx(530), pytest.approx([45, 45]), 2),
        (pytest.approx(330), pytest.approx([45, 45]), 2),
    ]
    assert st["volume"] == pytest.approx(AREA * 1600, rel=1e-9)
    names = st["mesh"]["face_names"]
    assert all(f"Frame1/side/{m['id']}.{end}" in names for m in s["members"] for end in ("start", "end"))
    # 片方だけ突き当てに戻す
    change(api, d, joints={n: {"miter": True} for n in nodes[1:]})
    st = api.call("doc.state", {"doc": d})
    assert st["volume"] == pytest.approx(AREA * 1600, rel=1e-9)


def test_a_slanted_brace_is_cut_to_the_faces():
    """支柱と床の材の途中に渡した筋交い。両端は、相手の側面に沿って斜めに切れる。"""
    api, d = new_wire()
    post, foot, _ = draw(api, d, [0, 0, 0], [0, 800, 0], "y")
    floor = draw(api, d, foot, [800, 0, 0], "x")[0]
    brace = draw(api, d, {"at": [0, 400, 0], "on": post}, {"at": [300, 0, 0], "on": floor})[0]
    fit(api, d)
    change(api, d, section={"standard": "bar-30x30"})
    s = look(api, d)
    m = next(x for x in s["members"] if x["id"] == brace)
    # 筋交いは 3 : 4 : 5。中心の線 500 から、相手の半分の幅を斜めに引いた長さが、断面の中心を通る長さ
    middle = 500 - 15 / 0.6 - 15 / 0.8
    slants = [math.degrees(math.acos(c)) for c in (0.6, 0.8)]
    assert m["slants"] == pytest.approx(slants)
    assert m["length"] == pytest.approx(middle + 15 * (0.8 / 0.6 + 0.6 / 0.8))
    want = 900 * (middle + (800 + 15) + (800 - 15))
    assert api.call("doc.state", {"doc": d})["volume"] == pytest.approx(want, rel=1e-9)
    # 途中を通る材は、いつも通る
    node = next(n for n in s["nodes"] if post in n["passing"])
    assert node["members"] == [brace] and not node["can_miter"]


def test_settings_of_each_member(frame):
    api, d = frame
    rail = line(api, d, [0, 800, 0], [600, 800, 0])
    # 1 本だけ断面を替える。横に置く長方形の断面は、縦長に立つ。回すこともできる
    change(api, d, own={rail: {"section": {"standard": "slot8-30x60"}}})
    tall = lambda: next(m for m in look(api, d)["members"] if m["id"] == rail)
    height = lambda m: [f([p[1] for e in m["edges"] for p in e]) for f in (min, max)]
    assert height(tall()) == pytest.approx([770, 830]) and tall()["section"] == "アルミ 30×60 溝 8"
    change(api, d, own={rail: {"section": {"standard": "slot8-30x60"}, "angle": 90}})
    assert height(tall()) == pytest.approx([785, 815])

    # 組めない設定は断り、何も変えない
    before = look(api, d)
    refused = [
        ({"own": {"L99": {"angle": 90}}}, "L99"),
        ({"without": ["L99"]}, "L99"),
        ({"joints": {"P99": {"miter": True}}}, "P99"),
        ({"joints": {at(api, d, [0, 0, 0]): {"order": ["L99"]}}}, "L99"),
        ({"section": {"standard": "?"}}, "断面"),
        ({"section": {"sketch": "Sketch1"}}, "スケッチ"),
        ({"path": "Frame1"}, "スケッチ"),
    ]
    for p, why in refused:
        with pytest.raises(RpcError, match=why):
            change(api, d, **p)
    assert look(api, d) == before

    # 線を消すと、その材も設定も消える
    api.call("wire.delete", {"doc": d, "id": "Sketch3D1", "ids": [rail]})
    s = look(api, d)
    assert len(s["members"]) == 11 and s["error"] is None
    change(api, d, without=[])
    assert look(api, d)["own"] == {}


def test_a_frame_survives_saving_and_exports_as_solids(frame, tmp_path):
    api, d = frame
    api.call("feature.set", {"doc": d, "id": "Frame1", "key": "brackets", "value": "1"})
    corner = at(api, d, [600, 800, 400])
    draw(api, d, {"at": [0, 200, 0], "on": line(api, d, [0, 0, 0], [0, 800, 0])}, [0, 200, 400], "z")
    draw(api, d, at(api, d, [600, 0, 0]), at(api, d, [600, 800, 400]))
    members = next(n["members"] for n in look(api, d)["nodes"] if n["id"] == corner)
    change(api, d, joints={corner: {"order": [members[1], members[0], *members[2:]]}})
    want, state = look(api, d), wire(api, d)
    volume = api.call("doc.state", {"doc": d})["volume"]
    assert want["error"] is None and want["brackets"][0]["label"] == "L 形の金具 30×30"
    path = str(tmp_path / "Stand.usda")
    api.call("doc.save", {"doc": d, "path": path})
    step = str(tmp_path / "Stand.step")
    api.call("doc.export", {"doc": d, "path": step})
    csv = api.call("frame.export", {"doc": d, "id": "Frame1", "path": str(tmp_path / "list")})["path"]
    with open(csv, encoding="utf-8-sig") as f:
        rows = f.read().splitlines()
    assert len(rows) == 1 + len(want["list"]) + 1
    assert any(r.startswith('"アルミ 30×30 溝 8",830,0,0,3,"支柱 L') for r in rows)

    api = App("brep")
    api.call("ui.settings", {"show_volume": True})
    st = api.call("doc.open", {"path": path})
    d = st["doc"]
    assert not st["modified"] and look(api, d) == want and wire(api, d) == state
    st = api.call("doc.open", {"path": step})
    d = st["doc"]
    parts = st.get("parts") or {d: None}
    total = sum(api.call("doc.state", {"doc": p})["volume"] for p in parts)
    assert total == pytest.approx(volume, rel=1e-9)


def test_a_hole_through_a_joint_and_a_swap_of_the_section(frame):
    """触れ合う材をまたぐ穴が両方に開き、断面を差し替えても、面の上のスケッチの相手が切れない。"""
    api, d = frame
    change(api, d, section={"standard": "bar-30x30"})
    solid = api.call("doc.state", {"doc": d})["volume"]
    assert solid == pytest.approx(900 * STAND, rel=1e-9)
    # 手前（+Z）の左の支柱と、上の横材の継ぎ目（x = 15）に、手前から穴を開ける
    post = line(api, d, [0, 0, 400], [0, 800, 400])
    st = api.call("sketch.new", {"doc": d, "plane": {"face": f"Frame1/side/{post}.h+"}})
    sk, plane = st["sketch"]["id"], st["sketch"]["plane"]

    def flat(p):
        away = [a - b for a, b in zip(p, plane["origin"], strict=True)]
        return [sum(a * b for a, b in zip(away, plane[k], strict=True)) for k in ("x", "y")]

    points = [flat([15, 800, 415]), flat([20, 800, 415])]
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": points})
    api.call("sketch.end", {"doc": d})
    st = api.call("feature.add", {"doc": d, "type": "extrude", "sketch": sk, "op": "cut", "distance": 10})
    assert [t["state"] for t in st["tree"]] == ["ok", "ok", "warning", "ok"]  # 警告は、スケッチが未定義なこと
    assert st["volume"] == pytest.approx(solid - math.pi * 25 * 10, rel=1e-6)

    for key in ("tube-30x30", "slot8-30x30", "slot8-30x60", "slot10-40x40", "bar-30x30"):
        st = change(api, d, section={"standard": key})
        assert st["tree"][2]["state"] != "error", (key, st["tree"][2]["message"])
    assert st["volume"] == pytest.approx(solid - math.pi * 25 * 10, rel=1e-6)


def test_a_drawn_section_on_a_drawn_plane():
    """断面も線も、平面のスケッチで描ける。断面は、原点から離れて描いても、外形の中心を線に合わせる。"""
    api, d = new_part()
    section = api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})["sketch"]["id"]
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[100, 50], [120, 90]]})
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[110, 70], [115, 70]]})
    api.call("sketch.end", {"doc": d})
    path = api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})["sketch"]["id"]
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [600, 800]]})
    api.call("sketch.end", {"doc": d})
    fit(api, d, path)
    st = change(api, d, section={"sketch": section})
    s = look(api, d)
    # 幅 20・高さ 40 の断面。横材は高さが上を向く
    assert lengths(s) == [(840, 2), (580, 2)]
    assert st["volume"] == pytest.approx((800 - math.pi * 25) * s["total"], rel=1e-9)
    assert {"value": {"sketch": section}, "label": f"スケッチ: {section}"} in s["sections"]
    st = api.call("feature.delete", {"doc": d, "id": section})
    assert st["tree"][-1]["state"] == "error"

    # 曲がった線は断る
    d = api.call("doc.new", {"name": "Round"})["doc"]
    path = api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})["sketch"]["id"]
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[0, 0], [50, 0]]})
    api.call("sketch.end", {"doc": d})
    st = api.call("feature.add", {"doc": d, "type": "frame", "sketch": path})
    assert st["tree"][-1]["state"] == "error" and "直線だけ" in st["tree"][-1]["message"]


def test_a_part_is_mated_to_a_frame(frame):
    """フレームはアセンブリの部品 1 つ。幅を変えると合致した相手が付いてきて、断面を差し替えても合致が切れない。"""
    api, d = frame
    post = line(api, d, [600, 0, 0], [600, 800, 0])
    rail = line(api, d, [0, 800, 0], [600, 800, 0])
    plate = make_part(api, "rect", [[0, 0], [20, 20]], 5, "Plate")
    a = api.call("asm.new")["doc"]
    api.call("asm.add", {"doc": a, "part": d})
    st = api.call("asm.add", {"doc": a, "part": plate, "position": [700, 500, 0]})
    back = next(n for n in st["parts"][plate]["face_names"] if n.endswith("/start"))
    names = st["parts"][d]["face_names"]
    side = [n for n in names if n.startswith(f"Frame1/side/{post}.w")]
    # 支柱の右の面（溝の口で 2 枚に分かれている）は、w+ か w- のどちらか
    corners = {n: [] for n in side}
    assert len(side) == 4
    api.call("asm.mate", {"doc": a, "type": "coincident", "a": ["Stand<1>", side[0]], "b": ["Plate<1>", back]})
    x = comp(api.call("doc.state", {"doc": a}), "Plate<1>")["matrix"][3]
    assert abs(x - 600) == pytest.approx(15), corners
    width = next(q["id"] for q in wire(api, d)["dims"] if q["value"] == 600)
    api.call("feature.edit", {"doc": d, "id": "Sketch3D1", "key": width, "value": 900})
    assert comp(api.call("doc.state", {"doc": a}), "Plate<1>")["matrix"][3] == pytest.approx(x + 300)

    # 横材の上の面の、溝の両側の 2 枚
    b = api.call("asm.new")["doc"]
    api.call("asm.add", {"doc": b, "part": d})
    api.call("asm.add", {"doc": b, "part": plate, "position": [0, 900, 0]})
    top = [n for n in names if n.startswith(f"Frame1/side/{rail}.h+")]
    assert len(top) == 2
    for strip in top:
        api.call("asm.mate", {"doc": b, "type": "coincident", "a": ["Stand<1>", strip], "b": ["Plate<1>", back]})
    tall = {"slot8-30x60": 60, "slot10-40x40": 40, "slot6-20x20": 20, "slot10-40x80": 80, "tube-30x30": 30}
    for key, high in {**tall, "bar-30x30": 30, "slot8-30x30": 30}.items():
        change(api, d, section={"standard": key})
        st = api.call("doc.state", {"doc": b})
        assert st["error"] is None and st["solve"]["status"] == "ok", key
        assert comp(st, "Plate<1>")["matrix"][7] == pytest.approx(800 + high / 2), key


# ---------------------------------------------------------------- 立体の辺（D171）
def new_box(size=(600, 800, 400)):
    """押し出しの箱。断面の寸法は D1（幅）・D2（高さ）。"""
    api, d = new_part()
    w, h, depth = size
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [w, h]]})
    api.call("sketch.end", {"doc": d})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": depth})
    return api, d


def around(api, d, brackets="0"):
    st = api.call("feature.add", {"doc": d, "type": "frame"})
    assert st["created"] == ["Frame1"]
    return api.call("feature.set", {"doc": d, "id": "Frame1", "key": "brackets", "value": brackets})


def cut(api, d, points, kind="rect", depth=1000):
    """手前（+Z）の面から切り取る。フレームより前に入れる。"""
    api.call("rollback.set", {"doc": d, "index": 2})
    sk = api.call("sketch.new", {"doc": d, "plane": {"face": "Extrude1/end"}})["sketch"]["id"]
    api.call("sketch.add", {"doc": d, "kind": kind, "points": points})
    api.call("sketch.end", {"doc": d})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": sk, "op": "cut", "distance": depth})
    return api.call("rollback.set", {"doc": d, "index": None})


def frame_row(st):
    return next(t for t in st["tree"] if t["id"] == "Frame1")


def member_at(s, a, b):
    """両端が a・b の線の ID。"""
    near = lambda p, q: p == pytest.approx(q, abs=1e-6)
    return next(
        x["id"] for x in s["lines"] if any(near(x["ends"][0], p) and near(x["ends"][1], q) for p, q in ((a, b), (b, a)))
    )


def test_members_are_fitted_to_the_edges_of_a_solid():
    api, d = new_box()
    st = around(api, d)
    assert frame_row(st)["state"] == "ok"
    # 立体の代わりに、12 本の材が残る
    assert st["volume"] == pytest.approx(AREA * STAND, rel=1e-9)
    s = look(api, d)
    assert lengths(s) == [(830, 4), (570, 4), (370, 4)] and len(s["nodes"]) == 8
    assert [(p["id"], p["name"]) for p in s["paths"]] == [("@body", "立体の辺")] and s["path"] == "@body"

    # 接続部・材の設定をしてから、立体の寸法を変える。材が付いてきて、設定も残る
    corner = next(n for n in s["nodes"] if n["at"] == pytest.approx([0, 800, 0]))
    post, rail, deep = corner["members"]
    low = member_at(s, [0, 0, 400], [600, 0, 400])
    change(api, d, joints={corner["id"]: {"order": [rail, post, deep]}}, without=[low])
    dims = api.call("feature.dims", {"doc": d, "id": "Frame1"})
    assert [(x["key"], x["value"], x["owner"]) for x in dims["dims"] if "owner" in x] == [("distance", 400, "Extrude1")]
    assert [x["id"] for x in dims["sketches"]] == ["Sketch1"]
    api.call("feature.edit", {"doc": d, "id": "Extrude1", "key": "distance", "value": 1000})
    s = look(api, d)
    length = {x["id"]: x["length"] for x in s["members"]}
    assert len(length) == 11 and [length[m] for m in (post, rail, deep)] == pytest.approx([800, 600, 970])
    want = AREA * (4 * 830 + 3 * 570 + 4 * 970)
    assert api.call("doc.state", {"doc": d})["volume"] == pytest.approx(want, rel=1e-9)
    assert member_at(s, [0, 0, 1000], [600, 0, 1000]) == low and s["without"] == [low]

    api.call("edit.undo", {"doc": d})
    assert api.call("doc.state", {"doc": d})["volume"] == pytest.approx(want - AREA * 4 * 600, rel=1e-9)


def test_the_solid_may_have_any_shape_with_straight_edges(tmp_path):
    api, d = new_box()
    around(api, d)
    s = look(api, d)
    top, low = member_at(s, [0, 800, 400], [600, 800, 400]), member_at(s, [0, 0, 400], [600, 0, 400])
    change(api, d, own={top: {"section": {"standard": "bar-30x30"}}}, without=[low])

    # 上の右奥まで切り欠いて L 形にする。元の辺は同じ ID のまま、増えた辺には新しい ID が付く
    st = cut(api, d, [[300, 500], [700, 900]])
    assert frame_row(st)["state"] == "ok", frame_row(st)
    s = look(api, d)
    assert len(s["lines"]) == 18 and len(s["members"]) == 17
    # 中心の線の長さの合計は、L 形の周 2800 が 2 つと、奥行 400 が 6 本。置かない線は 600
    spans = [math.dist(*x["ends"]) for x in s["lines"]]
    assert sum(spans) == pytest.approx(2 * 2800 + 6 * 400)
    assert member_at(s, [0, 800, 400], [300, 800, 400]) == top and s["without"] == [low]
    assert next(m for m in s["members"] if m["id"] == top)["section"] == "角棒 30×30"

    # 上の辺の真ん中を溝で分けると、両側とも元の設定を継ぐ。開き直しても変わらない
    api.call("feature.suppress", {"doc": d, "id": "Extrude2"})
    st = cut(api, d, [[200, 500], [400, 900]])
    s = look(api, d)
    halves = [member_at(s, [0, 800, 400], [200, 800, 400]), member_at(s, [400, 800, 400], [600, 800, 400])]
    assert top in halves and all(s["own"][m] == {"section": {"standard": "bar-30x30"}} for m in halves)
    path = str(tmp_path / "Around.usda")
    api.call("doc.save", {"doc": d, "path": path})
    api = App("brep")
    st = api.call("doc.open", {"path": path})
    assert not st["modified"] and look(api, st["doc"]) == s


def test_curved_edges_are_left_out_with_a_warning():
    """丸い角・穴の縁には材を置かず、そう知らせる。丸みと平らな面の境目は、角ではないので数えない。"""
    api, d = new_box()
    around(api, d)
    st = cut(api, d, [[300, 400], [350, 400]], "circle")
    assert frame_row(st)["state"] == "warning" and "曲がった辺 2 本" in frame_row(st)["message"]
    assert st["volume"] == pytest.approx(AREA * STAND, rel=1e-9)

    api.call("feature.suppress", {"doc": d, "id": "Extrude2"})
    s = look(api, d)
    corner = next(n for n in s["nodes"] if n["at"] == pytest.approx([0, 800, 400]))
    change(api, d, joints={corner["id"]: {"order": corner["members"][::-1]}})
    api.call("rollback.set", {"doc": d, "index": 2})
    edge = "E[Extrude1/side/L7|Extrude1/side/L8]"  # 左上の奥行の辺
    api.call("feature.add", {"doc": d, "type": "fillet", "edges": [edge], "radius": 100})
    st = api.call("rollback.set", {"doc": d, "index": None})
    s = look(api, d)
    # 縦横の辺が 100 ずつ短くなり、丸めた奥行の辺は無くなる
    spans = [math.dist(*x["ends"]) for x in s["lines"]]
    assert len(spans) == 11 and sum(spans) == pytest.approx(4 * 1800 - 400 - 4 * 100)
    message = frame_row(st)["message"]
    assert frame_row(st)["state"] == "warning" and "曲がった辺 2 本" in message and "設定のうち 1 個" in message


def test_solids_that_cannot_be_framed_are_refused():
    api, d = new_part()
    with pytest.raises(RpcError, match="立体がありません"):
        api.call("feature.add", {"doc": d, "type": "frame"})
    # 円柱に、まっすぐな角は無い
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": d, "kind": "circle", "points": [[0, 0], [200, 0]]})
    api.call("sketch.end", {"doc": d})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 100})
    st = api.call("feature.add", {"doc": d, "type": "frame"})
    assert frame_row(st)["state"] == "error" and "まっすぐな辺がありません" in frame_row(st)["message"]

    # 材が入らない細かな形は、理由を出す。置かない線を選んでいけば組める
    api, d = new_box()
    around(api, d)
    st = cut(api, d, [[590, 790], [700, 900]])
    s = look(api, d)
    assert frame_row(st)["state"] == "error" and s["error"] and not s["members"] and len(s["lines"]) == 18
    small = [
        x["id"] for x in s["lines"] if min(p[0] for p in x["ends"]) >= 590 - 1e-6 and max(p[1] for p in x["ends"]) > 789
    ]
    for i in range(len(small)):
        st = change(api, d, without=small[: i + 1])
    assert frame_row(st)["state"] == "ok", look(api, d)["error"]

    # 3D スケッチの線のフレームは、今までどおり最初のボディだけ。フレームの材の辺は使わない
    api, d = new_box()
    api.call("feature.add", {"doc": d, "type": "wire"})
    draw(api, d, [0, 0, 0], [0, 500, 0], "y")
    st = fit(api, d)
    assert frame_row(st)["state"] == "error" and "最初のボディ" in frame_row(st)["message"]
    api, d = new_box()
    around(api, d)
    st = api.call("feature.add", {"doc": d, "type": "frame"})
    assert "別のフレーム" in st["tree"][-1]["message"]
