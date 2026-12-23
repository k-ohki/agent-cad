"""テストで共通に使う、本体の起動と部品作り。

テストは本体（Rust の実行ファイル）を起動して、画面と同じ API（HTTP）で確かめる。中の計算のテストは Rust の側
（core/agentcad_core・core/agentcad_app の `cargo test`）にある。
"""

import functools

import pytest

from agentcad import AgentCAD
from agentcad import CadError as RpcError


class App(AgentCAD):
    """1 つのテストの間だけ動く本体。体積で形を確かめるので、状態に体積を載せる（画面の既定は載せない。D66）。"""

    running = []

    def __init__(self, kernel="prism", show_volume=True):
        super().__init__(kernel)
        App.running.append(self)
        self.call("ui.settings", {"show_volume": show_volume})

    @classmethod
    def close_all(cls):
        while cls.running:
            cls.running.pop().close()


@functools.cache
def has_real_kernel():
    """実カーネルを入れてビルドした本体か。"""
    try:
        with AgentCAD("solidcore"):
            return True
    except RuntimeError:
        return False


needs_real_kernel = pytest.mark.skipif(not has_real_kernel(), reason="実カーネル（solidcore）が無い")


def make_part(api, kind, pts, dist, name):
    did = api.call("doc.new", {"name": name})["doc"]
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": kind, "points": pts})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": dist})
    return did


def comp(st, name):
    return next(c for c in st["components"] if c["id"] == name)


def names(api, doc, what="edge"):
    """ボディの面（what="face"）・エッジの名前。"""
    return api.call("doc.state", {"doc": doc})["mesh"][f"{what}_names"]


def states(st):
    """フィーチャーの ID → 状態。"""
    return {t["id"]: t["state"] for t in st["tree"]}


__all__ = ["App", "RpcError", "comp", "has_real_kernel", "make_part", "names", "needs_real_kernel", "states"]
