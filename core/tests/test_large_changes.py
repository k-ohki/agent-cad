"""寸法を一度に大きく変えても、少しずつ変えたときと同じ形になる（裏返らない。D113）。"""

import pytest
from helpers import App


@pytest.fixture
def rounded():
    """3 つの角を丸めた三角形。丸みの中心どうしの距離で大きさを決める。"""
    api = App("prism")
    doc = api.call("doc.new")["doc"]
    call = lambda method, **p: api.call(f"sketch.{method}", {"doc": doc, **p})["sketch"]
    call("new", plane={"plane": "Front"})
    sketch = call("add", kind="polyline", points=[[0, 0], [30, 0], [12, 18]], closed=True)
    lines = [e["id"] for e in sketch["entities"] if e["type"] == "line"]
    for i in range(3):
        sketch = call("fillet", radius=2, l1=lines[i], l2=lines[(i + 1) % 3])
    centers = [e["center"] for e in sketch["entities"] if e["type"] == "arc"]
    call("constrain", type="coincident", refs=["ORIGIN", centers[0]])
    for i in range(3):
        sketch = call("dimension", refs=[centers[i], centers[(i + 1) % 3]])
    dims = [(c["id"], c["value"]) for c in sketch["constraints"] if c["type"] == "distance"]
    return api, doc, dims


def shape(state):
    return [v for e in state["sketch"]["entities"] for v in (e.get("x"), e.get("y"), e.get("radius")) if v is not None]


@pytest.mark.parametrize("which, factor", [(2, 6.8), (2, 7.5), (2, 8.0), (0, 0.85), (1, 1.15)])
def test_one_large_step_equals_many_small_steps(rounded, which, factor):
    api, doc, dims = rounded
    key, start = dims[which]
    edit = lambda v: api.call("feature.edit", {"doc": doc, "id": "Sketch1", "key": key, "value": v})
    once = shape(edit(start * factor))
    api.call("edit.undo", {"doc": doc})
    for k in range(1, 61):
        slowly = edit(start * factor ** (k / 60))
    assert once == pytest.approx(shape(slowly), abs=1e-3)
