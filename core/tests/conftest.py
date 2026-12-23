"""テスト全体の設定。"""

import pytest
from helpers import App, make_part


@pytest.fixture(autouse=True)
def _close_apps():
    """テストで起動した本体を終わらせる。"""
    yield
    App.close_all()


@pytest.fixture
def setup():
    """板とピンを 1 つずつ置いたアセンブリ: (api, アセンブリ, 板, ピン, 状態)。"""
    api = App("prism")
    blk = make_part(api, "rect", [[0, 0], [40, 20]], 10, "Block")
    pin = make_part(api, "circle", [[0, 0], [5, 0]], 15, "Pin")
    a = api.call("asm.new")["doc"]
    api.call("asm.add", {"doc": a, "part": blk})
    st = api.call("asm.add", {"doc": a, "part": pin})
    return api, a, blk, pin, st
