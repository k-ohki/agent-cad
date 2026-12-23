"""自動の回復用の保存（D114）: 本体が落ちても、次に起動した本体で保存していない変更を戻せる。"""

import pytest
from helpers import App, make_part


@pytest.fixture
def folder(tmp_path, monkeypatch):
    monkeypatch.setenv("AGENTCAD_RECOVERY", str(tmp_path / "recovery"))
    return tmp_path


def crash(api):
    """すぐ書かせてから（普段は 10 秒ごと）、いきなり止める。"""
    api.call("doc.close", {"doc": api.call("doc.new")["doc"]})
    api.process.kill()
    api.process.wait()


def test_changes_to_saved_files_and_assemblies_come_back(folder):
    api = App()
    box = make_part(api, "rect", [[0, 0], [10, 10]], 5, "Box")
    lid = make_part(api, "rect", [[0, 0], [4, 4]], 2, "Lid")
    asm = api.call("asm.new", {"name": "Set"})["doc"]
    for part in (box, lid):
        api.call("asm.add", {"doc": asm, "part": part})
    drawing = api.call("drw.new", {"model": asm})["doc"]
    api.call("doc.save", {"doc": asm, "path": str(folder / "Set.usda")})
    api.call("feature.edit", {"doc": box, "id": "Extrude1", "key": "distance", "value": 8})
    crash(api)

    api = App()
    found = api.call("recovery.list")
    assert sorted((f["name"], f["kind"]) for f in found) == [("Box", "part"), ("Set", "drawing")]
    restored = api.call("recovery.restore")
    assert restored["notes"] == []
    docs = {(d["name"], d["kind"]): d for d in api.call("doc.list")}
    assert docs["Box", "part"]["modified"] and not docs["Lid", "part"]["modified"]
    assert api.call("doc.state", {"doc": docs["Box", "part"]["doc"]})["volume"] == pytest.approx(800)
    state = api.call("doc.state", {"doc": docs["Set", "drawing"]["doc"]})
    assert state["error"] is None and len(state["views"]) == 3
    assert drawing != state["doc"] and restored["docs"][-1] == state["doc"]


def test_nothing_is_offered_after_saving_or_discarding(folder):
    api = App()
    doc = make_part(api, "rect", [[0, 0], [10, 10]], 5, "Box")
    api.call("doc.dont_ask", {"docs": [doc]})
    crash(api)
    api = App()
    assert api.call("recovery.list") == []
    make_part(api, "rect", [[0, 0], [10, 10]], 5, "Box")
    crash(api)
    api = App()
    assert [f["name"] for f in api.call("recovery.list")] == ["Box"]
    api.call("recovery.discard")
    assert api.call("recovery.list") == []
