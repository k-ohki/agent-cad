"""公開している作例（Data/）を実カーネルで開き、フィーチャー・合致・図面の寸法がすべて生きていることを確かめる。

保存された名前（永続名）で面やエッジを指しているので、命名や履歴の作り方を変えたときの回帰をここで見つける。
図面を開けば、そのアセンブリも部品も読み込まれる。だから開くのは、ほかの CAD データから参照されない CAD データだけにして、
読み込まれた CAD データを 1 つずつ調べる（同じ部品を何度も作り直さない）。
パートは、曲面から求めた体積とメッシュから求めた体積も比べる。2 つは別の道で計算しているので、裏返った面や抜けた面が見つかる。
普段のテストで開くのは住戸だけ。残りは `python -m pytest -m slow` で開く。
"""

import base64
import re
from pathlib import Path

import numpy as np
import pytest
from helpers import App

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
CHORD = 1e-3  # 表示メッシュの弦誤差（大きさに対する割合。本体の kernel/mod.rs の CHORD）

FILES = [p for f in FAMILIES for p in sorted((DATA / f).glob("*.usda")) if not p.stem.endswith("_body")]


def mentioned(path):
    """CAD データのファイルに書いてある、ほかの CAD データ。引用符か @ の直後だけを見る（メッシュの長い数字の列をたどらない）。"""
    found = re.findall(r'(?<=[@"])[^\s@"\\]+\.usda', path.read_text(encoding="utf-8"))
    return {(path.parent / name).resolve() for name in found} & set(FILES) - {path}


USES = {path: mentioned(path) for path in FILES}
ROOTS = [path for path in FILES if not any(path in used for used in USES.values())]


def reached(path):
    """path を開くと読み込まれるはずの CAD データ（自分も含む）。"""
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
    """CAD データの状態から、エラーになっている要素を集める。"""
    items = [*state.get("tree", []), *state.get("mates", []), *state.get("dims", [])]
    bad = [(x["id"], x.get("message") or x.get("error")) for x in items if x.get("state") == "error" or x.get("error")]
    return bad + ([("CAD データ", state["error"])] if state.get("error") else [])


def volume_gap(state):
    """曲面からの体積とメッシュからの体積の差を、許せる差で割ったもの。

    メッシュは曲面から弦誤差より離れないので、体積の差は「弦誤差 × 表面積」を超えない。
    """
    mesh = state["mesh"]
    points = np.frombuffer(base64.b64decode(mesh["positions"]), "<f4").reshape(-1, 3).astype(float)
    corners = points[np.frombuffer(base64.b64decode(mesh["indices"]), "<u4").reshape(-1, 3)]
    a, b, c = (corners[:, k] - points.mean(axis=0) for k in range(3))
    normals = np.cross(b - a, c - a) / 2
    volume = np.einsum("ij,ij->", a, normals) / 3
    area = np.linalg.norm(normals, axis=1).sum()
    size = np.linalg.norm(np.ptp(points, axis=0))
    return abs(volume - state["volume"]) / (CHORD * size * area)


def test_every_example_is_reached():
    """輪になった参照などで、どこからも開かれない CAD データが無いこと。"""
    assert set().union(*map(reached, ROOTS)) == set(FILES)


@pytest.mark.parametrize("path", [example(p) for p in ROOTS])
def test_example_opens_without_errors(path):
    api = App("brep")
    api.call("doc.open", {"path": str(path)})
    opened = {Path(d["path"]).resolve(): d["doc"] for d in api.call("doc.list")}
    assert reached(path) <= set(opened)
    bad = {}
    for file, doc in opened.items():
        state = api.call("doc.state", {"doc": doc, "volume": True})
        errors = broken(state)
        if state["kind"] == "part" and state["volume"] is not None and (gap := volume_gap(state)) > 1:
            errors.append(("体積", f"メッシュとの差が、許せる差の {gap:.2f} 倍"))
        if state["kind"] == "assembly" and state["solve"]["status"] != "ok":
            errors.append(("合致", state["solve"]["status"]))
        if errors:
            bad[file.stem] = errors
    assert bad == {}
