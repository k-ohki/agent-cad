"""アセンブリの干渉チェック・複製・パターン（D56）。"""

import numpy as np
import pytest
from helpers import RpcError, comp


def test_asm_interference_and_copy(setup):
    api, a, *_ = setup
    api.call("asm.drag", {"doc": a, "comp": "Pin<1>", "position": [100, 0, 0], "final": True})
    r = api.call("asm.interference", {"doc": a})
    assert r["checked"] == 2 and r["interferences"] == []
    # 上面に載せて接しているだけなら、干渉ではない
    api.call("asm.drag", {"doc": a, "comp": "Pin<1>", "position": [20, 10, 10], "final": True})
    assert api.call("asm.interference", {"doc": a})["interferences"] == []
    # ピンをブロックに半分刺す（ピンの軸を z、ブロック上面 z=10 から 5 下げる）
    api.call("asm.drag", {"doc": a, "comp": "Pin<1>", "position": [20, 10, 5], "final": True})
    r = api.call("asm.interference", {"doc": a})["interferences"]
    assert len(r) == 1 and {r[0]["a"], r[0]["b"]} == {"Block<1>", "Pin<1>"}
    assert r[0]["volume"] == pytest.approx(np.pi * 25 * 5, rel=0.15)
    st = api.call("asm.copy", {"doc": a, "comp": "Pin<1>", "offset": [0, 0, 30]})
    lo, hi = r[0]["bbox"]
    assert (lo[2], hi[2]) == pytest.approx((5, 10), abs=0.5)
    c = comp(st, st["created"][0])
    assert c["id"] == "Pin<2>" and c["position"] == pytest.approx([20, 10, 35]) and not c["fixed"]


def test_linear_and_circular_pattern(setup):
    api, a, *_ = setup
    pin0 = comp(api.call("doc.state", {"doc": a}), "Pin<1>")["position"]
    st = api.call("asm.pattern", {"doc": a, "comp": "Pin<1>", "kind": "linear", "axis": "y", "count": 3, "spacing": 25})
    assert st["created"] == ["Pin<2>", "Pin<3>"]
    assert comp(st, "Pin<3>")["position"] == pytest.approx(np.add(pin0, [0, 50, 0]))
    assert sum(m["type"] == "lock" for m in st["mates"]) == 2 and st["solve"]["status"] == "ok"
    # 種を動かすとついてくる
    st = api.call("asm.drag", {"doc": a, "comp": "Pin<1>", "position": np.add(pin0, [5, 0, 0]).tolist(), "final": True})
    p1 = comp(st, "Pin<1>")["position"]
    assert p1 != pytest.approx(pin0)
    assert np.linalg.norm(np.subtract(comp(st, "Pin<3>")["position"], p1)) == pytest.approx(
        50, abs=1e-6
    )  # 形を保ってついてくる
    # 円形: z 軸まわりに 4 個（90° ずつ）。ブロックの円筒ではなく座標軸で
    st = api.call("asm.pattern", {"doc": a, "comp": "Pin<1>", "kind": "circular", "axis": "z", "count": 4})
    p1 = comp(st, "Pin<1>")["position"]
    q = comp(st, st["created"][0])["position"]
    assert q == pytest.approx([-p1[1], p1[0], p1[2]], abs=1e-6)
    # 円形パターンの軸に、ピンの円筒の面を使う
    st = api.call(
        "asm.pattern",
        {"doc": a, "comp": "Block<1>", "kind": "circular", "ref": ["Pin<1>", "Extrude1/side/C2"], "count": 2},
    )
    assert len(st["created"]) == 1
    with pytest.raises(RpcError):
        api.call("asm.pattern", {"doc": a, "comp": "Pin<1>", "kind": "circular", "ref": ["Block<1>", "Extrude1/end"]})


def test_place_moves_connected_components(setup):
    """配置（D162）: 縦の軸で 90° 回してから動かす。つながった部品もいっしょに動き、Undo は 1 回。"""
    api, a, *_ = setup
    st = api.call("asm.copy", {"doc": a, "comp": "Pin<1>", "offset": [0, 0, 30]})
    st = api.call("asm.mate", {"doc": a, "type": "lock", "a": ["Pin<1>", ""], "b": ["Pin<2>", ""]})
    before = {c["id"]: c["position"] for c in st["components"]}
    assert api.call("asm.group", {"doc": a, "comp": "Pin<1>"}) == {"comps": ["Pin<1>", "Pin<2>"], "fixed": None}
    st = api.call("asm.place", {"doc": a, "comp": "Pin<1>", "angle": 90, "about": [1, 2, 3], "shift": [10, 20, 30]})
    for name in ("Pin<1>", "Pin<2>"):
        x, y, z = before[name]  # 点 (1, 3) のまわりに、(x, z) → (z, -x)
        assert comp(st, name)["position"] == pytest.approx([1 + (z - 3) + 10, y + 20, 3 - (x - 1) + 30], abs=1e-9)
    assert comp(st, "Block<1>")["position"] == before["Block<1>"] and st["undo"] == "部品を配置"
    st = api.call("edit.undo", {"doc": a})
    assert {c["id"]: c["position"] for c in st["components"]} == before
    # 固定の部品と、向きの無い軸は断る
    for wrong in ({"comp": "Block<1>", "shift": [1, 0, 0]}, {"comp": "Pin<1>", "axis": [0, 0, 0], "angle": 10}):
        with pytest.raises(RpcError):
            api.call("asm.place", {"doc": a, **wrong})
