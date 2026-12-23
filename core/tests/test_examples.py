"""公開している作例（Data/）を実カーネルで開き、フィーチャー・合致・図面の寸法がすべて生きていることを確かめる。

保存された名前（永続名）で面やエッジを指しているので、命名や履歴の作り方を変えたときの回帰をここで見つける。
図面を開けば、そのアセンブリも部品も読み込まれる。だから開くのは、ほかの文書から参照されない文書だけにして、
読み込まれた文書を 1 つずつ調べる（同じ部品を何度も作り直さない）。
普段のテストで開くのは住戸だけ。残りは `python -m pytest -m slow` で開く。
"""

import re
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
QUICK = "Unit/Unit_drawing"

pytestmark = needs_real_kernel

FILES = [p for f in FAMILIES for p in sorted((DATA / f).glob("*.usda")) if not p.stem.endswith("_body")]


def mentioned(path):
    """文書のファイルに書いてある、ほかの文書。引用符か @ の直後だけを見る（メッシュの長い数字の列をたどらない）。"""
    found = re.findall(r'(?<=[@"])[^\s@"\\]+\.usda', path.read_text(encoding="utf-8"))
    return {(path.parent / name).resolve() for name in found} & set(FILES) - {path}


USES = {path: mentioned(path) for path in FILES}
ROOTS = [path for path in FILES if not any(path in used for used in USES.values())]


def reached(path):
    """path を開くと読み込まれるはずの文書（自分も含む）。"""
    out, rest = set(), [path]
    while rest:
        if (here := rest.pop()) not in out:
            out.add(here)
            rest.extend(USES[here])
    return out


def example(path):
    name = path.relative_to(DATA).with_suffix("").as_posix()
    return pytest.param(path, id=name, marks=() if name == QUICK else pytest.mark.slow)


def broken(state):
    """文書の状態から、エラーになっている要素を集める。"""
    items = [*state.get("tree", []), *state.get("mates", []), *state.get("dims", [])]
    bad = [(x["id"], x.get("message") or x.get("error")) for x in items if x.get("state") == "error" or x.get("error")]
    return bad + ([("文書", state["error"])] if state.get("error") else [])


def test_every_example_is_reached():
    """輪になった参照などで、どこからも開かれない文書が無いこと。"""
    assert set().union(*map(reached, ROOTS)) == set(FILES)


@pytest.mark.parametrize("path", [example(p) for p in ROOTS])
def test_example_opens_without_errors(path):
    api = App("solidcore")
    api.call("doc.open", {"path": str(path)})
    opened = {Path(d["path"]).resolve(): d["doc"] for d in api.call("doc.list")}
    assert reached(path) <= set(opened)
    bad = {}
    for file, doc in opened.items():
        state = api.call("doc.state", {"doc": doc, "mesh": False})
        errors = broken(state)
        if state["kind"] == "assembly" and state["solve"]["status"] != "ok":
            errors.append(("合致", state["solve"]["status"]))
        if errors:
            bad[file.stem] = errors
    assert bad == {}
