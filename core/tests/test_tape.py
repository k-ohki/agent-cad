"""プーリーに掛けたテープ（D168）。経路の計算そのものは `core/agentcad_tape/tests`。ここでは、部品としての働きを見る。"""

import math

import pytest
from helpers import App, RpcError, comp, make_part


def pulley(api, radius, width=40, name="Pulley"):
    return make_part(api, "circle", [[0, 0], [radius, 0]], width, name)


@pytest.fixture
def line():
    """リール（半径 40）→ プーリー（20）→ リール（40）。真ん中が 150 上にある。"""
    api = App()
    reel, roller = pulley(api, 40, name="Reel"), pulley(api, 20)
    a = api.call("asm.new", {"name": "Line"})["doc"]
    for part, at in ((reel, [0, 0, 0]), (roller, [200, 150, 0]), (reel, [400, 0, 0])):
        st = api.call("asm.add", {"doc": a, "part": part, "position": at, "fixed": False})
    face = next(n for n in st["parts"][reel]["face_names"] if "side" in n)
    stops = [{"comp": c, "face": face} for c in ("Reel<1>", "Pulley<1>", "Reel<2>")]
    return api, a, stops


def length(big, small, dx, dy, t=0.1):
    """外側どうしの共通接線 2 本と、真ん中の円弧。"""
    r, s = big + t / 2, small + t / 2
    d = math.hypot(dx, dy)
    turn = 2 * (math.atan2(dy, dx) - math.asin((r - s) / d))
    return 2 * math.sqrt(d * d - (r - s) ** 2) + s * turn, math.degrees(turn)


def test_a_tape_is_a_part_that_follows_its_pulleys(line):
    api, a, stops = line
    tried = api.call("asm.tape_try", {"doc": a, "stops": stops})
    assert tried["error"] is None and len(tried["rails"][0]) == len(tried["rails"][1])
    assert len(api.call("doc.state", {"doc": a})["components"]) == 3  # 試すだけなら増えない

    st = api.call("asm.tape", {"doc": a, "stops": stops})
    tape = comp(st, st["created"][0])
    want, wrap = length(40, 20, 200, 150)
    assert tape["tape"]["length"] == pytest.approx(want, abs=1e-6)
    assert tape["tape"]["passed"][1]["wrap"] == pytest.approx(wrap, abs=1e-6)
    assert tape["fixed"] and tape["tape"]["notes"] == []
    # 面は、帯の 6 つと、筒 2 つの 4 つずつだけ（平らな所と曲がった所で分けない）
    assert len(st["parts"][tape["source"]]["face_names"]) == 6 + 2 * 4
    assert api.call("asm.interference", {"doc": a})["interferences"] == []

    # プーリーを動かすと付いてくる。元に戻すと、テープも戻る
    before = st["parts"][tape["source"]]["positions"]
    st = api.call("asm.place", {"doc": a, "comp": "Pulley<1>", "shift": [0, 50, 0]})
    assert comp(st, tape["id"])["tape"]["length"] == pytest.approx(length(40, 20, 200, 200)[0], abs=1e-6)
    assert st["parts"][tape["source"]]["positions"] != before
    st = api.call("edit.undo", {"doc": a})
    assert comp(st, tape["id"])["tape"]["length"] == pytest.approx(want, abs=1e-6)
    assert st["parts"][tape["source"]]["positions"] == before

    # プーリーのパートの幅を 40 → 60 にすると、中央が 10 ずれる。テープはまっすぐ通るので、中央からのずれとして出る
    roller = comp(st, "Pulley<1>")["source"]
    api.call("feature.edit", {"doc": roller, "id": "Extrude1", "key": "distance", "value": 60})
    row = comp(api.call("doc.state", {"doc": a}), tape["id"])["tape"]
    assert row["passed"][1]["offset"] == pytest.approx([-10, -10], abs=1e-6)


def test_a_tape_can_be_edited_and_wound(line):
    api, a, stops = line
    st = api.call("asm.tape", {"doc": a, "stops": stops})
    tape = comp(st, st["created"][0])
    stops = tape["tape"]["stops"]
    assert all(s["side"] in (1, -1) for s in stops)
    stops[0]["wound"] = 100_000
    st = api.call("asm.tape", {"doc": a, "id": tape["id"], "stops": stops, "width": 25})
    row = comp(st, tape["id"])["tape"]
    assert row["width"] == 25
    assert row["passed"][0]["radius"] == pytest.approx(math.sqrt(40**2 + 100_000 * 0.1 / math.pi))
    assert len(st["components"]) == 4
    assert comp(api.call("edit.undo", {"doc": a}), tape["id"])["tape"]["width"] == 30


def test_what_cannot_be_threaded_is_told(line):
    api, a, stops = line
    with pytest.raises(RpcError, match="2 つ以上"):
        api.call("asm.tape", {"doc": a, "stops": stops[:1]})
    flat = [{**stops[0], "face": "Extrude1/end"}, *stops[1:]]
    with pytest.raises(RpcError, match="円筒の面ではありません"):
        api.call("asm.tape", {"doc": a, "stops": flat})
    st = api.call("asm.tape", {"doc": a, "stops": stops})
    tape = st["created"][0]
    # プーリーをリールに重ねると掛からない。消しても、ほかの部品はそのまま使える
    st = api.call("asm.place", {"doc": a, "comp": "Pulley<1>", "shift": [-195, -150, 0]})
    assert comp(st, tape)["tape"]["error"]
    api.call("edit.undo", {"doc": a})
    st = api.call("asm.delete", {"doc": a, "ids": ["Pulley<1>"]})
    assert "Pulley<1>" in comp(st, tape)["tape"]["error"] and st["solve"]["status"] == "ok"


def test_a_tape_is_saved_and_opened_unchanged(line, tmp_path):
    api, a, stops = line
    stops[1]["turns"] = 1
    api.call("asm.place", {"doc": a, "comp": "Reel<2>", "shift": [0, 0, 90]})
    api.call("asm.place", {"doc": a, "comp": "Pulley<1>", "shift": [0, 0, 45]})
    want = api.call("asm.tape", {"doc": a, "stops": stops})
    path = str(tmp_path / "Line.usda")
    assert len(api.call("doc.save", {"doc": a, "path": path})["saved"]) == 4
    other = App()
    st = other.call("doc.open", {"path": path})
    old, new = (comp(s, want["created"][0])["tape"] for s in (want, st))
    assert new["length"] == pytest.approx(old["length"], abs=1e-6) and new["stops"] == old["stops"]
    assert new["passed"][1]["wrap"] > 360 and abs(new["passed"][1]["lean"]) > 1
    assert not any(d["modified"] for d in other.call("doc.list"))
    for kind in ("stl", "glb"):
        assert other.call("doc.export", {"doc": st["doc"], "path": str(tmp_path / f"Line.{kind}")})["triangles"] > 100


def test_a_tape_runs_without_changing_anything(line):
    """送った様子（D169）: 回転は送った長さから、巻き径は残りの長さから決まる。"""
    api, a, stops = line
    stops[0]["wound"], stops[2]["wound"] = 40_000, 5_000
    st = api.call("asm.tape", {"doc": a, "stops": stops})
    tape = st["created"][0]
    before = api.call("doc.state", {"doc": a})
    now = api.call("asm.tape_run", {"doc": a, "id": tape, "by": 1_000})
    assert now["range"] == [-5_000, 40_000] and now["wound"] == [39_000, 6_000]
    assert [t["comp"] for t in now["turns"]] == [s["comp"] for s in stops]
    assert abs(now["turns"][1]["angle"]) == pytest.approx(1_000 / 20.05, abs=1e-9)
    assert now["turns"][0]["radius"] == pytest.approx(math.sqrt(40**2 + 39_000 * 0.1 / math.pi))
    # リールとプーリーは、テープの上を同じ向きに転がる（どれもテープの同じ側にある）
    ways = {math.copysign(1, t["angle"] * t["dir"][2]) for t in now["turns"]}
    assert len(ways) == 1
    assert len(now["mesh"]["face_names"]) == 6 + 2 * 4
    assert api.call("doc.state", {"doc": a}) == before
    with pytest.raises(RpcError, match="送れる長さ"):
        api.call("asm.tape_run", {"doc": a, "id": tape, "by": 40_001})
    with pytest.raises(RpcError, match="テープではありません"):
        api.call("asm.tape_run", {"doc": a, "id": "Pulley<1>"})
