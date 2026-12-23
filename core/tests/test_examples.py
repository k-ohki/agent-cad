"""公開している作例（Data/）を実カーネルで開き、フィーチャー・合致・図面の寸法がすべて生きていることを確かめる。

保存された名前（永続名）で面やエッジを指しているので、命名や履歴の作り方を変えたときの回帰をここで見つける。
小さい作例だけを普段のテストで開き、残りは `python -m pytest -m slow` で開く。
"""

from pathlib import Path

import pytest
from helpers import App, needs_real_kernel

DATA = Path(__file__).resolve().parents[2] / "Data"
FAMILIES = (
    "FighterJet",
    "Gearbox",
    "GrandPiano",
    "Locomotive",
    "Mansion",
    "Orrery",
    "PocketWatch",
    "RadialEngine",
    "Robot",
    "Rocket",
    "SportsCar",
    "Unit",
)  # 利用者の手元だけの作業データは対象にしない
QUICK = {"Unit/Unit_asm", "Unit/Unit_drawing"}

pytestmark = needs_real_kernel


def example(path):
    name = path.relative_to(DATA).with_suffix("").as_posix()
    return pytest.param(path, id=name, marks=() if name in QUICK else pytest.mark.slow)


EXAMPLES = [example(p) for f in FAMILIES for p in sorted((DATA / f).glob("*.usda")) if not p.stem.endswith("_body")]


def broken(state):
    """文書の状態から、エラーになっている要素を集める。"""
    items = [*state.get("tree", []), *state.get("mates", []), *state.get("dims", [])]
    bad = [(x["id"], x.get("message") or x.get("error")) for x in items if x.get("state") == "error" or x.get("error")]
    return bad + ([("文書", state["error"])] if state.get("error") else [])


@pytest.mark.parametrize("path", EXAMPLES)
def test_example_opens_without_errors(path):
    api = App("solidcore")
    state = api.call("doc.open", {"path": str(path)})
    assert broken(state) == []
    if state["kind"] == "assembly":
        assert state["solve"]["status"] == "ok"
        for part in state["part_docs"]:
            assert (
                broken(api.call("doc.state", {"doc": part["doc"] if isinstance(part, dict) else part, "mesh": False}))
                == []
            )
