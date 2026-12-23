"""用紙に直接描く 2 次元図面（D115）: 作図・寸法・ハッチング・注記・縮尺・保存・書き出し。"""

import re

import pytest
from helpers import App, RpcError, make_part


@pytest.fixture
def sheet():
    app = App()
    return Sheet(app)


class Sheet:
    """白紙の図面 1 枚。"""

    def __init__(self, app):
        self.app = app
        self.st = app.call("drw.new", {"size": "A3"})
        self.doc = self.st["doc"]

    def __call__(self, method, **params):
        self.st = self.app.call(method, {"doc": self.doc, **params})
        return self.st

    def add(self, kind, points, **params):
        return self("sketch.add", kind=kind, points=points, **params)["created"]

    def entity(self, eid):
        return next(e for e in self.st["sketch"]["entities"] if e["id"] == eid)

    def dim(self, refs, label=None, **params):
        cid = self("sketch.dimension", refs=refs, label=label, **params)["created"][0]
        return next(c for c in self.st["sketch"]["constraints"] if c["id"] == cid)

    def constraint(self, cid):
        return next(c for c in self.st["sketch"]["constraints"] if c["id"] == cid)

    def export(self, path, fmt):
        self.app.call("drw.export", {"doc": self.doc, "format": fmt, "path": str(path)})
        return path.read_bytes()


def test_blank_drawing_has_no_model(sheet):
    st = sheet.st
    assert st["kind"] == "drawing" and st["views"] == [] and not st["model"]["doc"]
    assert st["draft"]["k"] == 1 and st["draft"]["origin"] == [210, 148.5]


def test_dimension_drives_the_shape_and_extra_ones_only_measure(sheet):
    lines = sheet.add("rect", [[0, 0], [41, 20]])
    bottom = next(i for i in lines if sheet.entity(i)["type"] == "line")
    first = sheet.dim([bottom], [0, -10])
    assert not first["driven"]
    sheet("sketch.dim_set", id=first["id"], value=40)
    # 向かい合う辺の長さはもう決まっている → 参照寸法。形が変われば値も変わる
    top = [i for i in lines if sheet.entity(i)["type"] == "line"][2]
    second = sheet.dim([top], [0, 10])
    assert second["driven"] and second["value"] == pytest.approx(40)
    assert not sheet.st["sketch"]["solve"]["redundant"] and not sheet.st["sketch"]["solve"]["conflicting"]
    sheet("sketch.dim_set", id=first["id"], value=55)
    assert sheet.constraint(second["id"])["value"] == pytest.approx(55)
    with pytest.raises(RpcError):
        sheet("sketch.dim_set", id=second["id"], value=10)


def test_dimension_text_and_tolerance(sheet):
    circle = sheet.add("circle", [[0, 0], [15, 0]])[0]
    d = sheet.dim([circle], [30, 30])
    sheet("drw.dim_text", id=d["id"], prefix="4×", suffix=" H7", tolerance=[0.021, 0])
    c = sheet.constraint(d["id"])
    assert c["mark"] == {"prefix": "4×", "suffix": " H7", "tolerance": [0.021, 0]}
    texts = [i["s"] for i in c["look"]["items"] if i["k"] == "text"]
    assert "4×Ø30 H7" in texts and "+0.021" in texts
    sheet("drw.dim_text", id=d["id"], prefix="", suffix="", tolerance=[])
    assert not sheet.constraint(d["id"]).get("mark")


def test_scale_keeps_real_size_and_paper_text_size(sheet):
    circle = sheet.add("circle", [[0, 0], [50, 0]])[0]
    d = sheet.dim([circle], [60, 60])
    height = next(i["h"] for i in d["look"]["items"] if i["k"] == "text")
    sheet("drw.sheet", scale="1:2")
    after = sheet.constraint(d["id"])
    assert sheet.st["draft"]["k"] == 0.5 and sheet.entity(circle)["radius"] == 50 and after["value"] == 100
    assert next(i["h"] for i in after["look"]["items"] if i["k"] == "text") == height
    assert next(i for i in sheet.st["draft"]["items"] if i["k"] == "circle")["r"] == pytest.approx(25)


def test_hatch_leaves_holes_and_follows_the_shape(sheet):
    sheet.add("rect", [[-30, -20], [30, 20]])
    circle = sheet.add("circle", [[0, 0], [10, 0]])[0]
    sheet("sketch.hatch", x=-25, y=0)
    h = sheet.st["sketch"]["hatches"][0]

    def inside(r):
        mids = [((a + c) / 2, (b + d) / 2) for a, b, c, d in sheet.st["sketch"]["hatches"][0]["segs"]]
        return [m for m in mids if m[0] ** 2 + m[1] ** 2 < (r - 0.01) ** 2]

    assert h["segs"] and not inside(10)
    d = sheet.dim([circle], [20, 20])
    sheet("sketch.dim_set", id=d["id"], value=30)
    assert not inside(15)
    with pytest.raises(RpcError):
        sheet("sketch.hatch", x=100, y=0)  # 囲まれていない所


def test_line_styles_are_kept_by_edits_and_construction_is_not_printed(sheet):
    a = sheet.add("line", [[0, 0], [40, 0]], style="hidden")[0]
    sheet.add("line", [[20, -10], [20, 10]])
    sheet("sketch.trim", id=a, x=30, y=0)
    hidden = [e for e in sheet.st["sketch"]["entities"] if e.get("style") == "hidden"]
    assert len(hidden) == 1
    n = len(sheet.st["draft"]["items"])
    sheet.add("line", [[0, 30], [40, 30]], construction=True)
    assert len(sheet.st["draft"]["items"]) == n


def test_save_open_undo_and_export(sheet, tmp_path):
    sheet.add("rect", [[-30, -20], [30, 20]])
    circle = sheet.add("circle", [[0, 0], [10, 0]], style="center")[0]
    sheet("sketch.hatch", x=-25, y=0)
    d = sheet.dim([circle], [20, 20])
    sheet("drw.dim_text", id=d["id"], prefix="PCD ")
    sheet("drw.note_add", text="溝\n深さ 3", pos=[300, 200], leader=[220, 148.5])
    sheet("drw.sheet", title="板", number="A-1", material="SS400", author="製図")
    path = tmp_path / "d.usda"
    before = sheet.st
    sheet.app.call("doc.save", {"doc": sheet.doc, "path": str(path)})
    st = App().call("doc.open", {"path": str(path)})
    for key in ("sketch", "draft", "dims"):
        assert st[key] == before[key], key
    assert st["sheet"]["block"] == {"number": "A-1", "material": "SS400", "author": "製図"}
    pdf = sheet.export(tmp_path / "d.pdf", "pdf")
    dxf = sheet.export(tmp_path / "d.dxf", "dxf").decode("cp932")
    assert pdf.startswith(b"%PDF")
    layers = set(re.findall(r"\r?\n\s*8\r?\n(\w+)", dxf))
    assert {"VISIBLE", "CENTER", "HATCH", "DIM", "TITLE"} <= layers and "PCD " in dxf and "SS400" in dxf
    before = len(sheet.st["sketch"]["entities"])
    sheet("sketch.delete", ids=[circle])
    assert not [c for c in sheet.st["sketch"]["constraints"] if c["id"] == d["id"]]
    sheet("edit.undo")
    assert len(sheet.st["sketch"]["entities"]) == before


def test_draw_on_a_drawing_of_a_part(sheet):
    app = sheet.app
    part = make_part(app, "rect", [[0, 0], [30, 20]], 5, "Plate")
    st = app.call("drw.new", {"model": part})
    st = app.call("sketch.add", {"doc": st["doc"], "kind": "line", "points": [[0, 0], [20, 0]]})
    assert st["views"] and st["draft"]["items"]
    # パートだけの操作は、図面では断る
    with pytest.raises(RpcError):
        app.call("sketch.convert", {"doc": st["doc"], "edges": ["x"]})


def test_a_blank_drawing_comes_back_after_a_crash(tmp_path, monkeypatch):
    monkeypatch.setenv("AGENTCAD_RECOVERY", str(tmp_path / "recovery"))
    sheet = Sheet(App())
    sheet.add("circle", [[0, 0], [10, 0]])
    before = sheet.st["sketch"]["entities"]
    sheet.app.call("doc.close", {"doc": sheet.app.call("doc.new")["doc"]})  # すぐ書かせる
    sheet.app.process.kill()
    sheet.app.process.wait()
    app = App()
    restored = app.call("recovery.restore")
    assert restored["notes"] == []
    st = app.call("doc.state", {"doc": restored["docs"][-1]})
    assert st["kind"] == "drawing" and st["sketch"]["entities"] == before
