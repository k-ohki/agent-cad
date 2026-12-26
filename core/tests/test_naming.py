"""永続名（D154）: 分かれた面・エッジへの参照が、形を変えても同じものを指すこと。古い CAD データの名前が読み替えられること。"""

import math

import pytest
from helpers import App, RpcError, names, states


class Plate:
    """右の壁を傾けられる四角い板（厚さ 10）。上の面を、横に走る溝（深さ 3）で前後に分ける。"""

    def __init__(self, api, lean=0.0):
        self.api, self.doc = api, api.call("doc.new")["doc"]
        corners = [(0, 0), (40 + lean, 0), (40 - lean, 30), (0, 30)]
        self("sketch.new", plane={"plane": "Front"})
        lines = []
        for a, b in zip(corners, corners[1:] + corners[:1], strict=True):
            lines.append(self("sketch.add", kind="line", points=[a, b])["created"][0])
        self.front, self.right, self.back, self.left = (f"Extrude1/side/{x}" for x in lines)
        self("feature.add", type="extrude", sketch="Sketch1", distance=10)
        self("sketch.new", plane={"face": "Extrude1/end"})
        self("sketch.add", kind="rect", points=[(-5, 13), (60, 17)])
        self("feature.add", type="extrude", sketch="Sketch2", distance=3, op="cut")

    def __call__(self, method, **params):
        return self.api.call(method, {"doc": self.doc, **params})

    def fillet(self, *edges, radius=1):
        return self("feature.add", type="fillet", edges=list(edges), radius=radius)

    def touches_fillet(self, wall):
        """丸みの面が `wall` に接しているか。"""
        mesh = self("doc.state")["mesh"]
        faces = mesh["face_names"]
        pairs = [{faces[a], faces[b]} for a, b in mesh["edge_faces"]]
        return any(wall in p and any(n.startswith("Fillet1/") for n in p) for p in pairs)


@pytest.mark.parametrize("lean", [3, -3])
def test_a_fillet_stays_on_the_front_edge_when_the_wall_leans_the_other_way(lean):
    """右の壁の傾きを逆にすると、前後の面の重心の左右が入れ替わる。以前は、それでフィレットが奥の縁へ移った。"""
    plate = Plate(App("brep"), lean)
    edge = f"E[Extrude1/end|{plate.right}]{{{plate.front}}}"
    assert edge in names(plate.api, plate.doc)
    st = plate.fillet(edge)
    assert states(st)["Fillet1"] == "ok"
    assert plate.touches_fillet(plate.front) and not plate.touches_fillet(plate.back)
    # 選び直す画面には、今の名前で出る
    assert plate("feature.params", id="Fillet1")["options"]["edges"] == [edge]


def test_a_name_without_a_condition_means_every_piece():
    plate = Plate(App("brep"), 0)
    before = plate("doc.state")["volume"]
    edge = f"E[Extrude1/end|{plate.right}]"
    st = plate.fillet(edge)
    assert before - st["volume"] == pytest.approx((1 - math.pi / 4) * (13 + 13), rel=1e-6)
    pieces = plate("feature.params", id="Fillet1")["options"]["edges"]
    assert sorted(pieces) == sorted(f"{edge}{{{wall}}}" for wall in (plate.front, plate.back))
    # 分かれていても同じ平面なので、スケッチの面には使える
    plate("sketch.new", plane={"face": "Extrude1/end"})
    assert states(plate("sketch.end"))["Sketch3"] != "error"


def test_a_piece_that_is_gone_is_reported_with_candidates():
    plate = Plate(App("brep"), 0)
    plate.fillet(f"E[Extrude1/end|{plate.right}]{{Extrude1/side/none}}")
    row = plate("doc.state")["tree"][-1]
    assert row["state"] == "error"
    assert f"候補: E[Extrude1/end|{plate.right}]{{" in row["message"]


def test_numbered_names_of_old_documents_are_translated(tmp_path):
    """書式の版が 1 個の CAD データ: 番号の名前（#2）を、開くときに今の名前へ読み替える。"""
    plate = Plate(App("brep"), 3)
    # 前の面は重心が右にあるので、以前の名前では 2 番だった
    new, old = f"{{{plate.front}}}", "#2"
    edge = f"E[Extrude1/end|{plate.right}]{new}"
    st = plate.fillet(edge)
    plate("appearance.set", color="#ff0000", face=f"Extrude1/end{new}")
    path = plate("doc.save", path=str(tmp_path / "old"))["path"]
    with open(path, encoding="utf-8") as f:
        text = f.read()
    line = next(x for x in text.splitlines() if "agentcad:definition" in x)
    was = line.replace("agentcad.part/2", "agentcad.part/1")
    was = was.replace(edge, f"E[Extrude1/end#2|{plate.right}]").replace(f"Extrude1/end{new}", f"Extrude1/end{old}")
    assert "#2" in was and "{Extrude1" not in was
    with open(path, "w", encoding="utf-8") as f:
        f.write(text.replace(line, was))

    api = App("brep")
    again = api.call("doc.open", {"path": path})
    assert again["volume"] == pytest.approx(st["volume"], rel=1e-12)
    assert not again["modified"]  # 読み替えただけでは「変更あり」にしない
    assert api.call("feature.params", {"doc": again["doc"], "id": "Fillet1"})["options"]["edges"] == [edge]
    mesh = again["mesh"]
    red = [n for n, c in zip(mesh["face_names"], mesh["face_colors"], strict=True) if c == "#ff0000"]
    assert red == [f"Extrude1/end{new}"]


def test_an_ambiguous_edge_is_refused_where_only_one_will_do():
    plate = Plate(App("brep"), 0)
    plate("sketch.new", plane={"plane": "Front"})
    with pytest.raises(RpcError, match="分かれている"):
        plate("sketch.convert", edges=[f"E[Extrude1/end|{plate.right}]"])
