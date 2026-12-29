"""UI の通し確認（開発用）: 本体を立て、ヘッドレス Chrome で実際に操作し、結果を確かめて画面を撮る。

    python scripts/ui_smoke.py [出力フォルダ]

必要: playwright（pip install playwright）と Chrome。環境変数 CHROME で Chrome の場所を指定できる。
本体（先に core/agentcad_app で cargo build）は別のプロセスで動かし、HTTP の API だけで話す（agentcad.py）。
確認に失敗すると AssertionError で止まる。
"""

import base64
import json
import math
import os
import re
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

from playwright.sync_api import sync_playwright

from agentcad import AgentCAD

OUT = sys.argv[1] if len(sys.argv) > 1 else "."
os.environ["AGENTCAD_NO_DIALOG"] = "1"
os.environ["AGENTCAD_AGENT_CONFIG"] = os.path.join(
    tempfile.mkdtemp(), "agent.json"
)  # 利用者の AI の設定に触れない      # 実機（tkinter がある）でも本物のダイアログを出さない（パスの入力欄で操作する）
# AI の確認は偽のモデルだけで行う。接続先を間違えても、本物の API には届かせない
os.environ["ANTHROPIC_BASE_URL"] = "http://127.0.0.1:9"
os.makedirs(OUT, exist_ok=True)


class AppServer(AgentCAD):
    """確かめる相手の本体。"""

    def __init__(self):
        with open(os.path.join(OUT, "server.log"), "w", encoding="utf-8") as log:
            super().__init__(log=log)

    def sketch_state(self, did):
        """編集中のスケッチの状態（編集していなければ None）。"""
        return self.call("doc.state", {"doc": did, "mesh": False})["sketch"]


def tree_states(pg):
    """フィーチャーの順と状態（未定義のスケッチは ok とみなす。入れ子で隠れた行も数える）。"""
    return pg.evaluate(
        """() => window.__agentcad.app.state.tree.map(t =>
        t.id + ':' + (t.message === 'スケッチが未定義です' && t.state === 'warning' ? 'ok' : t.state))"""
    )


def row(pg, fid):
    """ツリーの行。フィーチャーの下に折りたたまれたスケッチなら、先に開く。"""
    sel = f"#tree li.item[data-id='{fid}']"
    if not pg.locator(sel).count():
        parent = pg.evaluate(
            "id => window.__agentcad.app.state.tree.find(t => t.type !== 'sketch' && t.uses.includes(id)).id", fid
        )
        pg.click(f"#tree li.item[data-id='{parent}'] .fold")
    return sel


def cmd(pg, sel, **kw):
    """CommandManager のボタンを押す（入っているタブが隠れていれば、先にそのタブを開く）。"""
    pg.evaluate(
        """s => { const b = document.querySelector(s), p = b && b.closest('.cm-panel');
        if (p && p.hidden) document.querySelector(`#cm-tabs [data-tab=${p.dataset.panel}]`).click(); }""",
        sel,
    )
    pg.click(sel, **kw)


def view(pg, name):
    """表示方向メニューから選ぶ。"""
    pg.click("#btn-views")
    pg.click(f"#views-menu [data-view={name}]")


def assert_menu_visible(pg, menu):
    """メニューの項目が、ほかの要素に隠れずに見えていること（ツールバーで切れる不具合の確認）。"""
    hidden = pg.evaluate(f"""() => [...document.querySelectorAll('{menu} button')].filter((b) => {{
        const r = b.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
        const hit = document.elementFromPoint(x, y);
        return !hit || !(hit === b || b.contains(hit));
    }}).map((b) => b.textContent)""")
    assert not hidden, f"{menu} の項目が隠れています: {hidden}"


def scenario_features(pg, shot):
    """E1: ロールバックバー、変数、式、エラー表示、視点。"""
    bar = pg.locator("#tree li.rollback").bounding_box()
    tgt = pg.locator("#tree li.item[data-id='Extrude2']").bounding_box()
    pg.mouse.move(bar["x"] + 50, bar["y"] + 3)
    pg.mouse.down()
    pg.mouse.move(tgt["x"] + 50, tgt["y"] + 4, steps=8)
    pg.mouse.up()
    time.sleep(0.5)
    assert tree_states(pg)[2:] == [
        f"{n}:rolled_back" for n in ("Sketch2", "Extrude2", "Sketch3", "Extrude3", "Fillet1")
    ]
    shot("ui_rollback")
    pg.keyboard.press("Control+z")
    time.sleep(0.4)
    inp = pg.locator("#vars input").first
    inp.fill("150")
    inp.press("Enter")
    time.sleep(0.5)
    pg.fill("#var-add input[name=name]", "t")
    pg.fill("#var-add input[name=expr]", "width / 5")
    pg.click("#var-add button")
    time.sleep(0.4)
    pg.click("#tree li.item[data-id='Extrude1']")
    pg.wait_for_selector("#prop .param input.expr")
    e = pg.locator("#prop .param input.expr").first
    e.fill("t")
    e.press("Enter")
    time.sleep(0.6)
    assert pg.input_value("#prop .param input.value") == "30"
    e = pg.locator("#prop .param input.expr").first
    e.fill("1 +")
    e.press("Enter")
    time.sleep(0.4)
    assert "式が読めません" in pg.inner_text("#toast")
    view(pg, "front")
    time.sleep(0.3)
    shot("ui_front")
    # 画面でちょうど重なる手前と奥の縁は、手前のほうが選ばれる
    behind = pg.evaluate("""async () => {
        const { edgeAt } = await import('./core.js'), { viewer, app } = window.__agentcad, m = app.mesh, out = [];
        const { eye, fwd } = viewer.cam, at = (k, i) => [0, 1, 2].map((j) => (m.edges[6 * k + j] + m.edges[6 * k + 3 + j]) / 2)[i];
        const depth = (k) => [0, 1, 2].reduce((s, i) => s + (at(k, i) - eye[i]) * fwd[i], 0);
        const near = {};  // エッジごとの、いちばん手前の深さ
        m.edgeOfSegment.forEach((e, k) => { near[e] = Math.min(near[e] ?? Infinity, depth(k)); });
        for (let k = 0; k < m.edgeOfSegment.length; k++) {
            const e = edgeAt(viewer.project([0, 1, 2].map((i) => at(k, i))), -1);
            if (near[e] > near[m.edgeOfSegment[k]] + 1e-3) out.push([m.edgeNames[m.edgeOfSegment[k]], m.edgeNames[e]]);
        }
        return out;
    }""")
    assert not behind, behind[:3]


def scenario_sketch(pg, api, shot):
    """E2: 新規 → 正面にスケッチ → 原点から線を連続で引いて閉じる → 寸法（式も）→ 円弧・トリム → 拘束 → 押し出し → 面にスケッチ。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.3)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def S(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v):
        x, y = S(u, v)
        pg.mouse.move(x, y)
        time.sleep(0.05)
        pg.mouse.click(x, y)
        time.sleep(0.3)

    st = lambda: api.sketch_state(did)
    pg.keyboard.press("l")
    for uv in [(0, 0), (40, 0.4), (40.3, 25), (0, 25), (0, 0)]:
        click(*uv)
    s = st()
    assert sorted(c["type"] for c in s["constraints"]) == ["horizontal", "horizontal", "vertical", "vertical"]
    assert sum(e.get("fixed", False) for e in s["entities"] if e["type"] == "point") == 1 and s["profiles"] == 1
    pts = {e["id"]: e for e in s["entities"] if e["type"] == "point"}
    lines = [e for e in s["entities"] if e["type"] == "line"]
    mid = lambda l: ((pts[l["p1"]]["x"] + pts[l["p2"]]["x"]) / 2, (pts[l["p1"]]["y"] + pts[l["p2"]]["y"]) / 2)
    pg.keyboard.press("d")
    for i, val in ((0, "40"), (1, None)):
        click(*mid(lines[i]))
        pg.mouse.click(vb["x"] + 30, vb["y"] + vb["height"] - 60)
        time.sleep(0.4)
        if val is None:
            first = next(c["id"] for c in st()["constraints"] if c["type"] == "length")
            val = f"={s['name']}.{first} * 0.5"
        ed = pg.locator(".dim-editor")
        ed.fill(val)
        ed.press("Enter")
        time.sleep(0.4)
    s = st()
    assert (s["solve"]["state"], s["solve"]["dof"]) == ("full", 0)
    pg.keyboard.press("a")
    for uv in [(60, 10), (68, 10), (60, 18)]:
        click(*uv)
    pg.keyboard.press("l")
    for uv in [(55, 0), (75, 20)]:
        click(*uv)
    pg.keyboard.press("Escape")
    pg.keyboard.press("t")
    click(58, 3)
    s = st()
    dl = [e for e in s["entities"] if e["type"] == "line"][-1]
    pp = {e["id"]: e for e in s["entities"] if e["type"] == "point"}
    assert abs(pp[dl["p1"]]["x"] - 67.57) < 0.05  # 円弧との交点まで切れた
    shot("ui_sketch")
    cmd(pg, "#cmd [data-tool=select]")
    click(*((pp[dl["p1"]]["x"] + pp[dl["p2"]]["x"]) / 2, (pp[dl["p1"]]["y"] + pp[dl["p2"]]["y"]) / 2))
    pg.click("#prop .btns button:has-text('水平')")
    time.sleep(0.4)
    assert any(c["type"] == "horizontal" and dl["id"] in c["refs"] for c in st()["constraints"])
    pg.keyboard.press("Control+z")
    time.sleep(0.4)
    assert not any(dl["id"] in c["refs"] and c["type"] == "horizontal" for c in st()["constraints"])
    cmd(pg, "#btn-extrude")
    time.sleep(0.8)  # 編集中のまま押し出せる
    assert "体積" not in pg.inner_text("#status-info")  # 体積は既定で非表示（D66）
    pg.check("#show-volume")
    time.sleep(0.5)
    assert "体積 8000.00" in pg.inner_text("#status-info"), pg.inner_text("#status-info")
    assert pg.evaluate("() => JSON.parse(localStorage.getItem('agentcad.settings')).show_volume") is True
    assert pg.locator("#prop select[data-opt=op]").input_value() == "add"
    # エッジの選択（上面と前面の間）→ フィレットのボタンが押せるようになる
    view(pg, "iso")
    time.sleep(0.4)
    sx, sy = pg.evaluate("() => window.__agentcad.viewer.project([20, 20, 10])")
    pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.3)
    pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.3)
    sel = pg.evaluate("() => [...window.__agentcad.app.selEdges]")
    assert len(sel) == 1 and "Extrude1/end" in sel[0], sel
    assert not pg.locator("#btn-fillet").is_disabled()
    shot("ui_edge")
    pg.keyboard.press("Escape")
    view(pg, "front")
    time.sleep(0.3)
    sx, sy = pg.evaluate("() => window.__agentcad.viewer.project([20, 12, 10])")
    pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.2)
    pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.app.pickedName") == "Extrude1/end"
    cmd(pg, "#btn-sketch")
    time.sleep(0.5)  # 面を選んであれば、その面にすぐ描ける
    assert math.dist(api.sketch_state(did)["plane"]["origin"], [0, 0, 10]) < 1e-9
    pg.click("#btn-sketch-end")
    time.sleep(0.3)
    view(pg, "iso")
    time.sleep(0.3)
    shot("ui_extruded")


def scenario_sketch_ux(pg, api, shot):
    """スケッチの使い勝手: 置く位置で水平/垂直が変わる寸法、円は直径、線のドラッグ、寸法の移動・ダブルクリック編集、エンティティ変換。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.3)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.4)
    ln = api.call("sketch.add", {"doc": did, "kind": "line", "points": [[0, 0], [30, 20]]})["created"][0]
    c = api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[60, 10], [66, 10]]})["created"][0]
    pg.evaluate("async () => { await window.__agentcad.refresh(); window.__agentcad.sketch._fitSketch(); }")
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def S(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v):
        x, y = S(u, v)
        pg.mouse.move(x, y)
        time.sleep(0.08)
        pg.mouse.click(x, y)
        time.sleep(0.35)

    st = lambda: api.sketch_state(did)
    cons = lambda t: [k for k in st()["constraints"] if k["type"] == t]
    pg.keyboard.press("d")
    click(15, 10)
    x, y = S(15, 40)
    pg.mouse.move(x, y)
    time.sleep(0.2)
    shot("ui_dim_preview")
    pg.mouse.click(x, y)
    time.sleep(0.4)  # 線の上に置く → 水平距離
    ed = pg.locator(".dim-editor")
    ed.fill("35")
    ed.press("Enter")
    time.sleep(0.4)
    assert [k["value"] for k in cons("hdistance")] == [35], st()["constraints"]
    s = st()
    P = {e["id"]: e for e in s["entities"]}
    L = P[ln]
    mid = ((P[L["p1"]]["x"] + P[L["p2"]]["x"]) / 2, (P[L["p1"]]["y"] + P[L["p2"]]["y"]) / 2)
    click(*mid)
    click(-6, mid[1])  # 線の横に置く → 垂直距離
    pg.locator(".dim-editor").press("Escape")
    time.sleep(0.2)
    assert [round(k["value"], 6) for k in cons("vdistance")] == [20], st()["constraints"]
    click(66, 10)
    click(80, 28)  # 円 → 直径
    pg.locator(".dim-editor").press("Escape")
    time.sleep(0.2)
    dia = cons("diameter")
    assert [k["value"] for k in dia] == [12] and dia[0]["label"] == pytest_approx([80 - 60, 28 - 10]), dia
    # 選択ツール: 線をドラッグ（平行移動）
    cmd(pg, "#cmd [data-tool=select]")
    s = st()
    P = {e["id"]: e for e in s["entities"]}
    L = P[ln]
    p1 = (P[L["p1"]]["x"], P[L["p1"]]["y"])
    a = ((P[L["p1"]]["x"] * 3 + P[L["p2"]]["x"]) / 4, (P[L["p1"]]["y"] * 3 + P[L["p2"]]["y"]) / 4)
    x, y = S(*a)
    pg.mouse.move(x, y)
    pg.mouse.down()
    x2, y2 = S(a[0] + 10, a[1] - 6)
    pg.mouse.move(x2, y2, steps=8)
    pg.mouse.up()
    time.sleep(0.6)
    s = st()
    P = {e["id"]: e for e in s["entities"]}
    assert abs(P[L["p1"]]["x"] - (p1[0] + 10)) < 0.3 and abs(P[L["p1"]]["y"] - (p1[1] - 6)) < 0.3, (p1, P[L["p1"]])
    assert api.call("doc.state", {"doc": did, "mesh": False})["undo"] == "線をドラッグ"
    # 寸法の文字をドラッグして移動 → ダブルクリックで値の編集
    x, y = S(80, 28)
    pg.mouse.move(x, y)
    pg.mouse.down()
    pg.mouse.move(x + 40, y + 10, steps=5)
    pg.mouse.up()
    time.sleep(0.5)
    lab = cons("diameter")[0]["label"]
    assert lab[0] > 21 and api.call("doc.state", {"doc": did, "mesh": False})["undo"] == "寸法を移動", lab
    x, y = S(60 + lab[0], 10 + lab[1])
    pg.mouse.dblclick(x, y)
    time.sleep(0.3)
    ed = pg.locator(".dim-editor")
    assert ed.input_value() == "12"
    ed.fill("16")
    ed.press("Enter")
    time.sleep(0.4)
    r = next(e for e in st()["entities"] if e["id"] == c)["radius"]
    assert abs(r - 8) < 1e-6, (r, cons("diameter"))
    shot("ui_sketch_dims")
    # エンティティ変換: 円を押し出し → 上面にスケッチ → 面をクリック → 変換
    cmd(pg, "#btn-extrude")
    time.sleep(0.8)
    api.call("sketch.new", {"doc": did, "plane": {"face": "Extrude1/end"}})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.5)
    cmd(pg, "#cmd [data-tool=select]")
    click(60, 10)  # 面の中（スケッチ要素は無い）
    assert pg.evaluate("() => [...window.__agentcad.app.selEdges]") and not pg.locator("#btn-convert").is_disabled()
    cmd(pg, "#btn-convert")
    time.sleep(0.6)
    s = st()
    assert [e["type"] for e in s["entities"] if e["type"] != "point"] == ["circle"] and s["solve"]["state"] == "full", s
    assert any(k["type"] == "on_edge" for k in s["constraints"])
    shot("ui_convert")
    pg.click("#btn-sketch-end")
    time.sleep(0.3)


def scenario_sketch_u2(pg, api, shot):
    """U2: 中心矩形、線の中点・線上へのスナップ（拘束が付く）、範囲選択（左→右 / 右→左）、ミラー。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.3)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.4)
    ax = api.call("sketch.add", {"doc": did, "kind": "line", "points": ["ORIGIN", [0, 60]]})["created"][0]
    api.call("sketch.construction", {"doc": did, "ids": [ax]})
    base = api.call("sketch.add", {"doc": did, "kind": "line", "points": [[10, 0], [50, 0]]})["created"][0]
    pg.evaluate("async () => { await window.__agentcad.refresh(); window.__agentcad.sketch._fitSketch(); }")
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def S(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v):
        x, y = S(u, v)
        pg.mouse.move(x, y)
        time.sleep(0.08)
        pg.mouse.click(x, y)
        time.sleep(0.35)

    st = lambda: api.sketch_state(did)
    types = lambda: sorted(k["type"] for k in st()["constraints"])
    # 線: 中点から始めて、もう一度線の上で終える
    pg.keyboard.press("l")
    click(30.3, 0.2)
    click(30, 25)
    click(42, 0.3)
    pg.keyboard.press("Escape")
    assert types().count("midpoint") == 1 and types().count("point_on_line") == 1, types()
    assert types().count("vertical") == 2  # 軸と、中点から真上に引いた線
    # 中心矩形
    cmd(pg, "#cmd button[data-tool=crect]")
    click(30, 45)
    click(40, 52)
    s = st()
    assert sum(e["type"] == "line" and e["construction"] for e in s["entities"]) == 3 and s["profiles"] >= 1, s[
        "profiles"
    ]
    cmd(pg, "#cmd [data-tool=select]")
    shot("ui_snap_crect")

    # 範囲選択: 左→右は完全に入ったものだけ（矩形の 4 辺 + 対角 2 本 + 点）
    def drag(a, b):
        x, y = S(*a)
        pg.mouse.move(x, y)
        pg.mouse.down()
        x2, y2 = S(*b)
        pg.mouse.move((x + x2) / 2, (y + y2) / 2, steps=3)
        pg.mouse.move(x2, y2, steps=3)

    drag((15, 58), (45, 34))
    shot("ui_box_select")
    pg.mouse.up()
    time.sleep(0.3)
    sel = pg.evaluate("() => [...window.__agentcad.sketch.sel]")
    E = {e["id"]: e for e in st()["entities"]}
    assert sum(E[i]["type"] == "line" for i in sel if i in E) == 6 and base not in sel, sel
    drag((45, 10), (38, -5))
    pg.mouse.up()
    time.sleep(0.3)  # 右→左: かかった線も
    sel = pg.evaluate("() => [...window.__agentcad.sketch.sel]")
    assert base in sel and len([i for i in sel if E.get(i, {}).get("type") == "line"]) == 2, sel
    # ミラー: 全部を囲んで（軸の作図線も入る）→ ミラー
    api.call(
        "sketch.delete",
        {
            "doc": did,
            "ids": [e["id"] for e in st()["entities"] if e["type"] == "line" and e["construction"] and e["id"] != ax],
        },
    )
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    n = sum(e["type"] == "line" for e in st()["entities"])
    drag((-3, 65), (56, -5))
    pg.mouse.up()
    time.sleep(0.3)
    pg.click("#btn-mirror")
    time.sleep(0.6)
    s = st()
    assert sum(e["type"] == "line" for e in s["entities"]) == 2 * n - 1, (
        n,
        pg.inner_text("#toast"),
        pg.evaluate("() => [...window.__agentcad.sketch.sel]"),
    )
    assert types().count("symmetric") >= 6 and s["solve"]["status"] == "ok" and not s["solve"]["redundant"], s["solve"]
    pg.evaluate("() => window.__agentcad.sketch._fitSketch()")
    time.sleep(0.3)
    shot("ui_mirror")
    pg.click("#btn-sketch-end")
    time.sleep(0.3)


def scenario_sketch_infer_pattern(pg, api, shot):
    """D61: 作図中の推測（直角・正接・平行が付く）と、直線・円形スケッチパターン（プレビュー → ✓）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.3)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.4)
    api.call(
        "sketch.add", {"doc": did, "kind": "line", "points": [[0, 0], [60, 60]]}
    )  # 視野を決めるための線（あとで消す）
    api.call("sketch.add", {"doc": did, "kind": "line", "points": [[-20, 0], [-19, 0]]})
    pg.evaluate("async () => { await window.__agentcad.refresh(); window.__agentcad.sketch._fitSketch(); }")
    time.sleep(0.4)
    api.call(
        "sketch.delete",
        {"doc": did, "ids": [e["id"] for e in api.sketch_state(did)["entities"] if e["type"] == "line"]},
    )
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    vb = pg.locator("#view").bounding_box()

    def S(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v):
        x, y = S(u, v)
        pg.mouse.move(x, y)
        time.sleep(0.08)
        pg.mouse.click(x, y)
        time.sleep(0.35)

    st = lambda: api.sketch_state(did)
    types = lambda: [k["type"] for k in st()["constraints"]]
    # 斜めの線 → 続けて、ほぼ直角に（2° ずれた所をクリック）→ 直角が付く
    pg.keyboard.press("l")
    click(0, 0)
    click(30, 15)
    d = (-15, 30)
    a = math.radians(2)
    q = (30 + d[0] * math.cos(a) - d[1] * math.sin(a), 15 + d[0] * math.sin(a) + d[1] * math.cos(a))
    x, y = S(*q)
    pg.mouse.move(x, y)
    time.sleep(0.2)
    assert pg.evaluate("() => window.__agentcad.sketch.hint") == "⊥", pg.evaluate("() => window.__agentcad.sketch.hint")
    shot("ui_infer_perp")
    pg.mouse.click(x, y)
    time.sleep(0.4)
    pg.keyboard.press("Escape")
    assert types().count("perpendicular") == 1, types()
    # 離れた所から、最初の線にほぼ平行に → 平行
    click(40, -10)
    x, y = S(40 + 30, -10 + 15 + 1)
    pg.mouse.move(x, y)
    time.sleep(0.2)
    assert pg.evaluate("() => window.__agentcad.sketch.hint") == "∥"
    pg.mouse.click(x, y)
    time.sleep(0.4)
    pg.keyboard.press("Escape")
    assert types().count("parallel") == 1, types()
    assert st()["solve"]["status"] == "ok" and not st()["solve"]["conflicting"]
    pg.keyboard.press("Escape")
    # 円を描いて、直線パターン（3 個、間隔 20、向き 90°）
    api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[60, 0], [68, 0]]})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    cid = next(e["id"] for e in st()["entities"] if e["type"] == "circle")
    click(68, 0)
    assert pg.evaluate("() => [...window.__agentcad.sketch.sel]") == [cid], (
        pg.evaluate("() => [...window.__agentcad.sketch.sel]"),
        cid,
        pg.evaluate("() => window.__agentcad.sketch.tool"),
    )
    cmd(pg, "#btn-slpattern")
    time.sleep(0.3)
    assert pg.inner_text("#prop-title") == "直線スケッチパターン"
    pg.fill("#pat-angle", "90")
    pg.dispatch_event("#pat-angle", "input")
    time.sleep(0.2)
    shot("ui_spattern_preview")
    pg.click("#btn-pat-ok")
    time.sleep(0.5)
    cs = [e for e in st()["entities"] if e["type"] == "circle"]
    assert len(cs) == 3, len(cs)
    # 円形パターン: 中心を最初の線の始点に（点を選ぶ → クリック）、6 個
    click(68, 40)
    c3 = pg.evaluate("() => [...window.__agentcad.sketch.sel]")
    assert len(c3) == 1
    cmd(pg, "#btn-scpattern")
    time.sleep(0.3)
    pg.fill("#pat-count", "6")
    pg.dispatch_event("#pat-count", "input")
    pg.click("#btn-pat-center")
    click(30, 15)
    assert pg.evaluate("() => window.__agentcad.sketch.patternMode.center") != "ORIGIN"
    shot("ui_scpattern_preview")
    pg.click("#btn-pat-ok")
    time.sleep(0.5)
    assert len([e for e in st()["entities"] if e["type"] == "circle"]) == 8
    # Esc で取り消せる
    click(68, 0)
    cmd(pg, "#btn-slpattern")
    time.sleep(0.2)
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    assert pg.evaluate("() => window.__agentcad.sketch.patternMode") is None
    assert len([e for e in st()["entities"] if e["type"] == "circle"]) == 8
    pg.evaluate("() => window.__agentcad.sketch._fitSketch()")
    time.sleep(0.3)
    shot("ui_spattern")
    pg.click("#btn-sketch-end")
    time.sleep(0.3)


def scenario_section(pg, api, shot):
    """D62: 断面表示。右側面で切る → 切り口が塗られる（オレンジ）、距離・反対側、ピックは消した側を通り抜ける、やめる。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-new")
    time.sleep(0.8)
    pg.keyboard.press("Control+7")
    time.sleep(0.4)
    pg.click("#btn-section")
    time.sleep(0.3)
    assert pg.is_visible("#section-panel") and pg.evaluate("() => !!window.__agentcad.viewer.section")
    pg.click("#section-panel [data-sec=Right]")
    time.sleep(0.2)
    lo, hi = float(pg.get_attribute("#sec-range", "min")), float(pg.get_attribute("#sec-range", "max"))
    mid = (lo + hi) / 2
    pg.fill("#sec-offset", str(mid))
    pg.dispatch_event("#sec-offset", "input")
    time.sleep(0.3)
    sec = pg.evaluate("() => window.__agentcad.viewer.section")
    assert sec["normal"] == [1, 0, 0] and abs(sec["offset"] - mid) < 1e-6, sec

    def cap_pixels():
        return pg.evaluate("""() => { const v = window.__agentcad.viewer, gl = v.gl, w = gl.drawingBufferWidth, h = gl.drawingBufferHeight;
          v.capColor = [1, 0, 1]; v._draw(); v.capColor = null; const px = new Uint8Array(w * h * 4); gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
          let n = 0; for (let i = 0; i < px.length; i += 4) if (px[i] > 230 && px[i + 1] < 30 && px[i + 2] > 230) n++;   // 試しに塗った色（マゼンタ）
          v.redraw(); return n; }""")

    n1 = cap_pixels()
    assert n1 > 500, n1  # 切り口が塗られている
    shot("ui_section")
    pg.check("#sec-flip")
    time.sleep(0.3)
    sec2 = pg.evaluate("() => window.__agentcad.viewer.section")
    assert sec2["normal"] == [-1, 0, 0] and abs(sec2["offset"] + mid) < 1e-6
    # 等角の視点（+x 側から見る）では、反対側を表示すると切り口は奥を向いて見えない
    assert cap_pixels() < n1 / 4
    shot("ui_section_flip")
    pg.uncheck("#sec-flip")
    time.sleep(0.2)
    # ハンドル: 矢印を法線の向きへドラッグ → 距離が増える
    vb = pg.locator("#view").bounding_box()
    G = lambda: pg.evaluate("""() => { const v = window.__agentcad.viewer, g = v._gizmoFrame();
      const P = (w) => v.project(w), at = (a, k) => g.c.map((x, i) => x + a[i] * k);
      return { s0: P(g.c), arrow: P(at(g.n, g.L * 0.6)), tip: P(at(g.n, g.L)), ring: P(at(g.v, g.r)), ring2: P(at(g.n, g.r)) }; }""")
    g = G()
    x, y = vb["x"] + g["arrow"][0], vb["y"] + g["arrow"][1]
    d = (g["tip"][0] - g["s0"][0], g["tip"][1] - g["s0"][1])
    dl = math.hypot(*d)
    pg.mouse.move(x, y)
    time.sleep(0.15)
    assert pg.evaluate("() => window.__agentcad.viewer._gHover") == "move"
    pg.mouse.down()
    pg.mouse.move(x + 40 * d[0] / dl, y + 40 * d[1] / dl, steps=5)
    pg.mouse.up()
    time.sleep(0.3)
    sec3 = pg.evaluate("() => window.__agentcad.viewer.section")
    assert sec3["normal"] == [1, 0, 0] and sec3["offset"] > mid + 1, (sec3, mid)
    assert abs(float(pg.input_value("#sec-offset")) - sec3["offset"]) < 1e-3
    # 輪（u のまわり）を回す → 平面が傾く（正面・平面・右側面のどれでもなくなる）
    x, y = vb["x"] + g["ring"][0], vb["y"] + g["ring"][1]
    pg.mouse.move(x, y)
    time.sleep(0.15)
    hv = pg.evaluate("() => window.__agentcad.viewer._gHover")
    assert hv in ("rotU", "rotV"), hv
    s0 = (vb["x"] + g["s0"][0], vb["y"] + g["s0"][1])
    pg.mouse.down()
    for k in range(1, 6):  # 中心のまわりに少しずつ回す
        t = math.atan2(y - s0[1], x - s0[0]) + 0.08 * k
        r = math.hypot(x - s0[0], y - s0[1])
        pg.mouse.move(s0[0] + r * math.cos(t), s0[1] + r * math.sin(t))
    pg.mouse.up()
    time.sleep(0.3)
    n = pg.evaluate("() => window.__agentcad.viewer.section.normal")
    assert abs(n[0]) < 0.999 and abs(math.hypot(*n) - 1) < 1e-9, n
    assert not pg.locator("#section-panel [data-sec].on").count()
    assert cap_pixels() > 300
    shot("ui_section_gizmo")
    pg.click("#sec-ok")
    time.sleep(0.2)
    assert not pg.is_visible("#section-panel") and pg.evaluate("() => !!window.__agentcad.viewer.section")
    assert not pg.evaluate("() => window.__agentcad.viewer.sectionGizmo")
    pg.click("#btn-section")
    time.sleep(0.2)  # 閉じていれば開き直す
    assert pg.is_visible("#section-panel") and pg.evaluate("() => window.__agentcad.viewer.sectionGizmo")
    pg.click("#btn-section")
    time.sleep(0.2)  # 開いているときに押すとやめる
    assert pg.evaluate("() => window.__agentcad.viewer.section") is None and cap_pixels() == 0


def tool_call(n, name, args):
    """偽のモデルの、道具の呼び出し 1 つ。"""
    return {"id": n, "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}


def fake_model(api, turns):
    """台本（[(言葉, 道具の呼び出し), …]）どおりに答える、OpenAI 互換の偽の API を立て、AI の接続先にする。"""

    class Model(BaseHTTPRequestHandler):
        """台本どおりに答える、OpenAI 互換の偽の API。"""

        def log_message(self, *a):
            pass

        def do_POST(self):
            self.rfile.read(int(self.headers["Content-Length"]))
            text, calls = turns.pop(0)
            message = {"role": "assistant", "content": text, **({"tool_calls": calls} if calls else {})}
            body = json.dumps({"choices": [{"message": message, "finish_reason": "stop"}]}).encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    model = HTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=model.serve_forever, daemon=True).start()
    api.call("agent.settings", {"provider": "openai", "base_url": f"http://127.0.0.1:{model.server_address[1]}"})
    return model


def scenario_agent(pg, api, shot):
    """D67: AI パネル。台本どおりに答える偽のモデルで、依頼 → 新しいパート → 画像で確認 → 断面の依頼 → 返事 を画面で確かめる。"""
    corners = [[0, 0], [60, 0], [60, 10], [10, 10], [10, 40], [0, 40]]
    build = [
        {"method": "sketch.new", "params": {"plane": {"plane": "Front"}}},
        {"method": "sketch.add", "params": {"kind": "polyline", "points": corners}},
        {"method": "sketch.end"},
        {"method": "feature.add", "params": {"type": "extrude", "sketch": "Sketch1", "distance": 30}},
    ]
    turns = [
        ("L 字の台を作ります。", [tool_call("1", "cad_call", {"method": "doc.new", "params": {"name": "AIPart"}})]),
        (None, [tool_call("2", "cad_batch", {"calls": build})]),
        (
            None,
            [
                tool_call("3", "render_view", {"view": "iso", "width": 360, "height": 260}),
                tool_call("4", "ui_action", {"action": "section", "args": {"plane": "Front", "offset": 15}}),
            ],
        ),
        ("**60×40×30** の L 字の台を作り、中央で断面を表示しました。", []),
    ]

    model = fake_model(api, turns)
    cmd(pg, "#btn-ai")
    time.sleep(0.3)
    assert pg.is_visible("#ai") and pg.evaluate("() => document.body.classList.contains('ai-open')")
    if pg.is_visible("#ai-settings"):  # キー未設定なら設定が開く: キーを入れて保存
        pg.fill("#ai-settings [name=api_key]", "sk-test-0000")
        pg.click("#ai-settings button.primary")
        time.sleep(0.4)
    assert not pg.is_visible("#ai-settings")
    before = pg.evaluate("() => window.__agentcad.app.doc")
    pg.fill("#ai-input", "L 字の台を作って、断面を見せて")
    pg.press("#ai-input", "Enter")
    for _ in range(60):
        time.sleep(0.25)
        if (
            not pg.evaluate("() => document.querySelector('#ai').classList.contains('running')")
            and pg.locator("#ai .ai-msg.assistant").count() >= 2
        ):
            break
    model.shutdown()
    model.server_close()
    doc = pg.evaluate("() => window.__agentcad.app.doc")
    assert doc != before and api.call("doc.state", {"doc": doc, "mesh": False})["name"] == "AIPart", (doc, before)
    assert pg.locator("#ai .ai-render").count() == 1 and pg.locator("#ai .ai-tool").count() == 4
    sec = pg.evaluate("() => window.__agentcad.viewer.section")
    assert sec and sec["normal"] == [0, 0, 1] and abs(sec["offset"] - 15) < 1e-9, sec
    assert "断面を表示しました" in pg.inner_text("#ai-log") and pg.locator("#ai .ai-msg.assistant b").count() == 1
    time.sleep(1.2)  # 1 秒ごとの更新で形が出る
    shot("ui_agent")
    pg.click("#btn-section")
    time.sleep(0.1)
    pg.click("#btn-section")
    time.sleep(0.1)  # 断面を片付ける（開く → やめる）
    pg.click("#ai .ai-head button[title=閉じる]")
    time.sleep(0.3)
    assert not pg.is_visible("#ai")


def scenario_part_ux(pg, api, shot):
    """F2 の画面: ツリーの平面 → スケッチ、✓ / ✗、押し出し状態、右クリックメニュー、名前の変更、参照平面、
    パターン（向きを 3D のエッジで指定）、表示スタイル、表示方向のキー、正対。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    tree = lambda: {t["id"]: t for t in api.call("doc.state", {"doc": did, "mesh": False})["tree"]}
    # ツリーで「平面」を選んで スケッチ → その平面に描ける
    pg.click("#tree li.item.plane:has-text('平面')")
    time.sleep(0.2)
    assert pg.evaluate("() => window.__agentcad.app.selPlane") == {"plane": "Top"}
    shot("ui_plane_selected")
    cmd(pg, "#btn-sketch")
    time.sleep(0.5)
    assert api.sketch_state(did)["plane"]["normal"] == [0, 1, 0]
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [80, -50]]})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    # 押し出し → ✓ / ✗ が出る。✗（Esc）で取り消すとフィーチャーが消える
    cmd(pg, "#btn-extrude")
    pg.wait_for_selector("#btn-confirm")
    assert "Extrude1" in tree()
    pg.keyboard.press("Escape")
    time.sleep(0.5)
    assert "Extrude1" not in tree() and pg.locator("#btn-confirm").count() == 0
    pg.click(row(pg, "Sketch1"))
    cmd(pg, "#btn-extrude")
    pg.wait_for_selector("#btn-confirm")
    pg.select_option("#prop select[data-opt=end]", "mid")
    time.sleep(0.5)
    st = api.call("doc.state", {"doc": did})
    assert [round(v, 3) for v in (st["mesh"]["bbox"][0][1], st["mesh"]["bbox"][1][1])] == [-5, 5], st["mesh"]["bbox"]
    v = pg.locator("#prop .param input.value").first
    v.fill("20")
    v.press("Enter")
    time.sleep(0.5)
    assert pg.locator("#btn-confirm").count() == 1  # 値を変えてもまだ確定前
    pg.locator("#view").focus() if False else pg.evaluate("() => document.activeElement.blur()")
    pg.keyboard.press("Enter")
    time.sleep(0.3)
    assert pg.locator("#btn-confirm").count() == 0 and tree()["Extrude1"]["state"] == "ok"
    shot("ui_extrude_mid")
    # 右クリックメニュー → 名前を変更（F2 と同じ）
    pg.click("#tree li.item[data-id='Extrude1']", button="right")
    pg.wait_for_selector("#ctx-menu:not([hidden])")
    shot("ui_tree_menu")
    pg.click("#ctx-menu button:has-text('名前を変更')")
    box = pg.locator("#tree input.rename")
    box.fill("ベース")
    box.press("Enter")
    time.sleep(0.4)
    assert tree()["Extrude1"]["name"] == "ベース"
    # 上面にボス → 直線パターン（✓）→ 向きを 3D のエッジで指定
    api.call("sketch.new", {"doc": did, "plane": {"face": "Extrude1/end"}})
    api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[10, -10], [14, -10]]})
    api.call("sketch.end", {"doc": did})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    pg.click(row(pg, "Sketch2"))
    cmd(pg, "#btn-extrude")
    pg.wait_for_selector("#btn-confirm")
    pg.click("#btn-confirm")
    time.sleep(0.3)
    assert not pg.locator("#btn-lpattern").is_disabled()  # 押し出しを選んでいるのでパターンにできる
    cmd(pg, "#btn-lpattern")
    pg.wait_for_selector("#btn-confirm")
    time.sleep(0.4)
    assert tree()["LPattern1"]["state"] == "ok"
    c = pg.locator("#prop .param:has(label:has-text('個数')) input.value").first
    c.fill("3")
    c.press("Enter")
    time.sleep(0.5)
    vol3 = api.call("doc.state", {"doc": did, "mesh": False})["volume"]
    pg.click("#prop button[data-pick=direction]")
    time.sleep(0.3)
    assert "エッジをクリック" in pg.inner_text("#status-pick")
    vb = pg.locator("#view").bounding_box()
    sx, sy = pg.evaluate("() => window.__agentcad.viewer.project([80, 10, 25])")  # 板の右上の辺（Z 方向）
    pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.2)
    pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.6)
    p = api.call("feature.params", {"doc": did, "id": "LPattern1"})
    assert "edge" in p["options"]["direction"], p["options"]
    assert (
        tree()["LPattern1"]["state"] == "ok"
        and abs(api.call("doc.state", {"doc": did, "mesh": False})["volume"] - vol3) < 1e-6
    )
    pg.click("#btn-confirm")
    time.sleep(0.2)
    shot("ui_pattern")
    # 参照平面: 面を選んで → 参照平面。ツリーに出て、選ぶと 3D に表示される
    sx, sy = pg.evaluate("() => window.__agentcad.viewer.project([60, 10, 40])")
    pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.app.pickedName") == "Extrude1/end"
    area = float(pg.inner_text("#status-pick").split("面積 ")[1].split()[0])
    assert abs(area - (80 * 50 - 16 * math.pi)) < 1, area  # 元のボスの足元を除いた面。円は折れ線で測る
    cmd(pg, "#btn-plane")
    pg.wait_for_selector("#btn-confirm")
    pg.click("#btn-confirm")
    time.sleep(0.3)
    assert tree()["Plane1"]["state"] == "ok" and pg.evaluate("() => window.__agentcad.app.selPlane") == {
        "feature": "Plane1"
    }
    shot("ui_ref_plane")
    # 表示スタイルと表示方向（Ctrl+1 = 正面、正対 = 選んだ平面）
    pg.click("#btn-views")
    time.sleep(0.2)
    assert_menu_visible(pg, "#views-menu")
    shot("ui_views_menu")
    pg.keyboard.press("Escape")
    pg.mouse.click(5, 300)
    time.sleep(0.1)
    pg.click("#tree li.item.plane:has-text('正面')")
    cmd(pg, "#btn-sketch", modifiers=["Alt"])
    time.sleep(0.2)
    assert_menu_visible(pg, "#sketch-menu")
    pg.mouse.click(5, 300)
    time.sleep(0.1)
    pg.click("#tree li.item[data-id='Plane1']")
    time.sleep(0.3)  # 正対の対象を参照平面に戻す
    pg.click("#btn-style")
    pg.click("#style-menu [data-style=hlr]")
    time.sleep(0.3)
    shot("ui_style_hlr")
    pg.click("#btn-style")
    pg.click("#style-menu [data-style=wire]")
    time.sleep(0.2)
    shot("ui_style_wire")
    pg.click("#btn-style")
    pg.click("#style-menu [data-style=shaded_edges]")
    pg.evaluate("() => document.activeElement.blur()")
    pg.keyboard.press("Control+1")
    time.sleep(0.5)
    assert pg.evaluate(
        "() => [Math.round(window.__agentcad.viewer.yaw) % 360, Math.round(window.__agentcad.viewer.pitch)]"
    ) == [0, 0]
    pg.click("#btn-normal")
    time.sleep(0.5)  # Plane1（上向き）に正対
    assert pg.evaluate("() => Math.round(window.__agentcad.viewer.pitch)") == 90
    view(pg, "iso")
    time.sleep(0.4)
    # 3D の右クリックメニュー（面の上）
    sx, sy = pg.evaluate("() => window.__agentcad.viewer.project([60, 10, 40])")
    pg.mouse.click(vb["x"] + sx, vb["y"] + sy, button="right")
    pg.wait_for_selector("#ctx-menu:not([hidden])")
    assert "この面にスケッチ" in pg.inner_text("#ctx-menu")
    shot("ui_view_menu")
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    assert pg.locator("#ctx-menu").is_hidden()


def scenario_origin_dims(pg, api, shot):
    """原点から矩形を寸法で位置決めする: 原点と辺を選ぶ → 付けられる拘束だけが出る → D → 置く → 値。
    角の点と原点は、置く位置で水平距離・垂直距離になる。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    pg.click("#tree li.item.plane:has-text('正面')")
    cmd(pg, "#btn-sketch")
    time.sleep(0.5)
    assert "拘束・寸法の付け方" in pg.inner_text("#prop")
    rect = api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[10, 5], [50, 25]]})["created"]
    pg.evaluate(
        "async () => { await window.__agentcad.refresh(); window.__agentcad.sketch._fitSketch(); window.__agentcad.viewer.dist *= 1.6; window.__agentcad.viewer.redraw(); }"
    )
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def S(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v, ctrl=False):
        x, y = S(u, v)
        pg.mouse.move(x, y)
        time.sleep(0.08)
        if ctrl:
            pg.keyboard.down("Control")
        pg.mouse.click(x, y)
        if ctrl:
            pg.keyboard.up("Control")
        time.sleep(0.3)

    st = lambda: api.sketch_state(did)
    pts = lambda: {e["id"]: e for e in st()["entities"]}
    # 原点 + 左の辺（x = 10）を選ぶ
    click(0, 0)
    click(10, 15, ctrl=True)
    assert pg.evaluate("() => [...window.__agentcad.sketch.sel]") == ["ORIGIN", rect[3]]
    cons = pg.eval_on_selector_all("#prop button[data-con]", "bs => bs.map((b) => b.dataset.con)")
    assert cons == ["coincident", "midpoint"], cons  # 点と線に付けられるものだけ
    shot("ui_origin_selected")
    pg.click("#btn-dim-sel")
    time.sleep(0.2)
    x, y = S(5, 30)
    pg.mouse.move(x, y)
    time.sleep(0.2)
    shot("ui_origin_dim_preview")
    pg.mouse.click(x, y)
    time.sleep(0.4)
    ed = pg.locator(".dim-editor")
    ed.fill("20")
    ed.press("Enter")
    time.sleep(0.4)
    P = pts()
    L = P[rect[3]]
    assert abs(P[L["p1"]]["x"] - 20) < 1e-6 and abs(P[L["p2"]]["x"] - 20) < 1e-6, (P[L["p1"]], P[L["p2"]])
    # 角の点（下の辺の左端）と原点 → D を押してから選ぶ → 横に置くと垂直距離
    pg.keyboard.press("Escape")
    pg.keyboard.press("d")
    corner = P[rect[0]]["p1"]
    click(P[corner]["x"], P[corner]["y"])
    click(0, 0)
    click(-12, 2)
    ed = pg.locator(".dim-editor")
    ed.fill("10")
    ed.press("Enter")
    time.sleep(0.4)
    P = pts()
    assert abs(P[corner]["y"] - 10) < 1e-6, P[corner]
    vd = [k for k in st()["constraints"] if k["type"] == "vdistance"]
    assert len(vd) == 1 and vd[0]["value"] == 10
    cmd(pg, "#cmd [data-tool=select]")
    shot("ui_origin_dims")
    pg.click("#btn-sketch-end")
    time.sleep(0.3)


def scenario_chamfer_shell(pg, api, shot):
    """面取り・シェルのボタンと、シェルの「取り除く面」を 3D で足す・外す流れ。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [80, 50]]})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 30})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    view(pg, "iso")
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def at(p, button="left"):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.15)
        pg.mouse.click(vb["x"] + sx, vb["y"] + sy, button=button)
        time.sleep(0.4)

    at([40, 50, 30])  # 上の面と奥の面の間のエッジ
    assert not pg.locator("#btn-chamfer").is_disabled()
    cmd(pg, "#btn-chamfer")
    pg.wait_for_selector("#btn-confirm")
    time.sleep(0.3)
    p = api.call("feature.params", {"doc": did, "id": "Chamfer1"})
    assert len(p["options"]["edges"]) == 1 and not p["message"], p
    state = lambda: api.call("doc.state", {"doc": did, "mesh": False, "volume": True})
    assert abs(state()["volume"] - (80 * 50 * 30 - 80 / 2)) < 1e-6  # 1 mm の面取り
    pg.click("#btn-cancel")
    time.sleep(0.4)
    assert "Chamfer1" not in [t["id"] for t in api.call("doc.state", {"doc": did, "mesh": False})["tree"]]
    # シェル: 前の面を選んで → シェル → 右のパネルで上の面を足す → もう一度クリックで外す
    at([40, 25, 30])
    front = pg.evaluate("() => window.__agentcad.app.pickedName")
    cmd(pg, "#btn-shell")
    pg.wait_for_selector("#btn-confirm")
    time.sleep(0.3)
    faces = lambda: api.call("feature.params", {"doc": did, "id": "Shell1"})["options"]["faces"]
    assert faces() == [front]
    pg.click("#prop button[data-pick=faces]")
    time.sleep(0.4)
    at([40, 50, 15])  # 上の面（y = 50）
    assert len(faces()) == 2, faces()
    assert "選んでいます" in pg.inner_text("#prop")
    shot("ui_shell_faces")
    at([40, 50, 15])  # もう一度 → 外す
    assert faces() == [front], faces()
    pg.keyboard.press("Escape")
    time.sleep(0.3)  # 選ぶのを終える（フィーチャーは残る）
    assert pg.evaluate("() => window.__agentcad.app.pickFor") is None
    pg.click("#btn-confirm")
    time.sleep(0.3)
    assert [t["id"] for t in api.call("doc.state", {"doc": did, "mesh": False})["tree"]][-1] == "Shell1"
    assert abs(state()["volume"] - (80 * 50 * 30 - 76 * 46 * 28)) < 1e-6, state()["volume"]  # 厚さ 2 の箱


def scenario_sketch_u3(pg, api, shot):
    """U3 の作図ツール: 中心線、スロット、多角形（辺の数を聞く）、3 点円弧、正接円弧、フィレット、面取り、オフセット、延長。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    pg.click("#tree li.item.plane:has-text('正面')")
    cmd(pg, "#btn-sketch")
    time.sleep(0.5)
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [60, 40]]})
    pg.evaluate(
        "async () => { await window.__agentcad.refresh(); window.__agentcad.sketch._fitSketch(); window.__agentcad.viewer.dist *= 2.2; window.__agentcad.viewer.redraw(); }"
    )
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def S(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v):
        x, y = S(u, v)
        pg.mouse.move(x, y)
        time.sleep(0.08)
        pg.mouse.click(x, y)
        time.sleep(0.35)

    def tool(name, value=None):
        cmd(pg, f"#cmd button[data-tool={name}]")
        if value is not None:
            box = pg.locator(".modal input")
            box.wait_for(timeout=5000)
            box.fill(str(value))
            box.press("Enter")
        time.sleep(0.2)

    st = lambda: api.sketch_state(did)
    kinds = lambda: sorted(e["type"] for e in st()["entities"] if e["type"] != "point")
    types = lambda: [k["type"] for k in st()["constraints"]]
    tool("fillet", 6)
    click(60, 40)  # 角の点をクリック
    assert kinds().count("arc") == 1 and "tangent" in types()
    tool("chamfer", 5)
    click(0, 40)
    assert kinds().count("line") == 5 and st()["profiles"] == 1
    tool("cline")
    click(-20, -10)
    click(-20, 50)
    pg.keyboard.press("Escape")
    assert sum(e["type"] == "line" and e["construction"] for e in st()["entities"]) == 1
    tool("slot")
    click(80, 10)
    click(110, 10)
    click(95, 16)
    assert kinds().count("arc") == 3 and st()["profiles"] == 2
    tool("polygon", 5)
    click(95, 45)
    click(105, 45)
    assert kinds().count("line") == 5 + 1 + 3 + 5 and st()["profiles"] == 3
    tool("arc3")
    click(-60, 0)
    click(-40, 0)
    click(-50, 8)
    assert kinds().count("arc") == 4
    tool("line")
    click(-60, 30)
    click(-45, 30)
    pg.keyboard.press("Escape")
    tool("tarc")
    click(-45, 30)
    click(-35, 40)
    pg.keyboard.press("Escape")
    assert kinds().count("arc") == 5 and types().count("tangent") >= 6
    shot("ui_sketch_tools")
    # オフセット: スロットの 4 要素をクリックして、外側をクリック
    tool("offset", 3)
    for uv in ((95, 4), (95, 16), (116, 10), (74, 10)):
        click(*uv)
    picked = pg.evaluate("() => [...window.__agentcad.sketch.sel]")
    assert len(picked) == 4, (picked, pg.inner_text("#toast"))
    click(95, 25)
    assert kinds().count("arc") == 7 and st()["profiles"] == 4 and types().count("offset") == 2, (
        kinds().count("arc"),
        st()["profiles"],
        types().count("offset"),
    )
    assert st()["solve"]["status"] == "ok" and not st()["solve"]["redundant"]
    # 延長: 線を引いて、矩形の辺まで伸ばす
    tool("line")
    click(20, 20)
    click(40, 20)
    pg.keyboard.press("Escape")
    tool("extend")
    click(38, 20)
    s = st()
    P = {e["id"]: e for e in s["entities"]}
    last = [e for e in s["entities"] if e["type"] == "line"][-1]
    assert (
        abs(P[last["p2"]]["x"] - 60) < 1e-6 and "延長" in api.call("doc.state", {"doc": did, "mesh": False})["undo"]
    ), (
        P[last["p1"]],
        P[last["p2"]],
        pg.inner_text("#toast"),
        api.call("doc.state", {"doc": did, "mesh": False})["undo"],
    )
    assert "延長" in pg.inner_text("#status-pick")  # ツールの説明がステータスバーに出る
    # 右クリックメニュー
    pg.keyboard.press("Escape")
    x, y = S(30, -20)
    pg.mouse.click(x, y, button="right")
    pg.wait_for_selector("#ctx-menu:not([hidden])")
    assert "スケッチ終了" in pg.inner_text("#ctx-menu")
    shot("ui_sketch_menu")
    pg.click("#ctx-menu button:has-text('スケッチ終了')")
    time.sleep(0.4)
    assert api.sketch_state(did) is None


def pytest_approx(v, tol=0.5):
    class A:
        def __eq__(self, o):
            return all(abs(a - b) <= tol for a, b in zip(v, o))

        def __repr__(self):
            return f"≈{v}"

    return A()


def scenario_assembly(pg, api, shot):
    """E4: パート 2 つ → 新規アセンブリ → 部品を追加 → 面を 2 つ選んで一致 → ドラッグ（合致を保つ）→ Undo。"""

    def part(kind, pts, dist):
        pg.click("#btn-new-menu")
        pg.click("#btn-newdoc")
        time.sleep(0.3)
        cmd(pg, "#btn-sketch")
        pg.click("#sketch-menu button[data-plane=Front]")
        time.sleep(0.3)
        did = pg.evaluate("() => window.__agentcad.app.doc")
        api.call("sketch.add", {"doc": did, "kind": kind, "points": pts})  # 描画は E2 で確認済みなので API で
        cmd(pg, "#btn-extrude")
        time.sleep(0.5)
        pg.locator("#prop .param input.value").first.fill(str(dist))
        pg.keyboard.press("Enter")
        time.sleep(0.4)
        return did

    part("rect", [[0, 0], [40, 20]], 10)
    part("circle", [[0, 0], [5, 0]], 15)
    pg.click("#btn-new-menu")
    pg.click("#btn-newasm")
    time.sleep(0.4)
    a = pg.evaluate("() => window.__agentcad.app.doc")
    opts = pg.eval_on_selector_all("#asm-add select option", "os => os.map(o => o.value)")
    for v in opts[-2:]:
        pg.select_option("#asm-add select", v)
        pg.click("#asm-add button")
        time.sleep(0.4)
    st = api.call("doc.state", {"doc": a, "mesh": False})
    names = [c["id"] for c in st["components"]]
    assert len(names) == 2 and st["components"][0]["fixed"], st["components"]
    vb = pg.locator("#view").bounding_box()

    def click_world(p, ctrl=False):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.15)
        if ctrl:
            pg.keyboard.down("Control")
        pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.25)
        if ctrl:
            pg.keyboard.up("Control")

    pin = next(c for c in st["components"] if c["id"] == names[1])
    px = pin["position"]
    # 合致（一般的な 3D CAD の手順）: 合致 → 面を 2 つ → 既定の種類で付いて部品が動く → ポップアップで距離に変える → ✗ で元に戻る
    cmd(pg, "#btn-mate")
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.asm.mateMode") and "合致設定のエンティティ" in pg.inner_text("#prop")
    click_world([20, 10, 10])  # ブロックの上面
    click_world([px[0], px[1], px[2] + 15])
    time.sleep(0.5)  # ピンの上面 → 一致が付く（プレビュー）
    assert pg.locator("#mate-popup").is_visible()
    st = api.call("doc.state", {"doc": a, "mesh": False})
    assert [m["type"] for m in st["mates"]] == ["coincident"], st["mates"]
    assert pg.locator("#mate-popup button[data-mate=coincident]").get_attribute("class") == "on"
    pg.click("#mate-popup button[data-mate=distance]")
    time.sleep(0.5)
    pg.fill("#pop-value", "5")
    pg.press("#pop-value", "Enter")
    time.sleep(0.5)
    st = api.call("doc.state", {"doc": a, "mesh": False})
    assert st["mates"][0]["type"] == "distance" and abs(st["mates"][0]["value"] - 5) < 1e-9, st["mates"]
    shot("ui_asm_mate_popup")
    pg.click("#mate-pop-cancel")
    time.sleep(0.5)  # ✗: 合致は消え、ピンは元の位置
    st = api.call("doc.state", {"doc": a, "mesh": False})
    assert not st["mates"] and next(c for c in st["components"] if c["id"] == names[1])["position"] == px
    assert not pg.locator("#mate-popup").is_visible() and pg.evaluate("() => window.__agentcad.asm.mateMode")
    # もう一度: 2 面 → 一致のまま ✓ → PropertyManager の ✓ で終える
    click_world([20, 10, 10])
    click_world([px[0], px[1], px[2] + 15])
    time.sleep(0.5)
    sel = pg.evaluate("() => window.__agentcad.asm.sel.map(s => s.comp + '|' + s.face)")
    assert sel == [f"{names[0]}|Extrude1/end", f"{names[1]}|Extrude1/end"], sel
    shot("ui_asm_select")
    pg.click("#mate-pop-ok")
    time.sleep(0.3)
    pg.click("#btn-mate-ok")
    time.sleep(0.3)
    assert not pg.evaluate("() => window.__agentcad.asm.mateMode")
    st = api.call("doc.state", {"doc": a, "mesh": False})
    pin = next(c for c in st["components"] if c["id"] == names[1])
    assert st["mates"][0]["state"] == "ok" and pin["dof"] == 3, (st["mates"], pin)
    z0 = pin["position"][2]
    assert abs(z0 - 25) < 1e-6, z0  # 上面どうしを突き合わせ（ピンは裏返り、原点は z=25）
    # ピンの側面をドラッグ（面は z=10〜-5 の円筒。中ほどを掴む）
    view(pg, "iso")
    time.sleep(0.3)
    sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project([{pin['position'][0]}, {pin['position'][1]}, 25])")
    pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
    pg.mouse.down()
    pg.mouse.move(vb["x"] + sx - 120, vb["y"] + sy - 80, steps=10)
    pg.mouse.up()
    time.sleep(0.8)
    st = api.call("doc.state", {"doc": a, "mesh": False})
    pin2 = next(c for c in st["components"] if c["id"] == names[1])
    assert abs(pin2["position"][2] - 25) < 1e-6 and abs(pin2["position"][0] - pin["position"][0]) > 1, pin2
    assert st["undo"] == "部品をドラッグ"
    shot("ui_asm")
    pg.keyboard.press("Control+z")
    time.sleep(0.5)
    st = api.call("doc.state", {"doc": a, "mesh": False})
    assert next(c for c in st["components"] if c["id"] == names[1])["position"] == pin["position"]
    # 合致の編集（一覧で名前をクリック）→ 距離に変える → ✗ で元の一致に戻る
    pg.click("#asm-mates li .name.link >> nth=0")
    time.sleep(0.5)
    assert pg.locator("#mate-popup").is_visible() and "合致を編集" in pg.inner_text("#prop-title")
    pg.click("#mate-popup button[data-mate=distance]")
    time.sleep(0.5)
    assert api.call("doc.state", {"doc": a, "mesh": False})["mates"][0]["type"] == "distance"
    pg.click("#mate-pop-cancel")
    time.sleep(0.6)
    st = api.call("doc.state", {"doc": a, "mesh": False})
    assert [m["type"] for m in st["mates"]] == ["coincident"] and not pg.evaluate(
        "() => window.__agentcad.asm.mateMode"
    )
    # 複製・直線パターン（部品）・干渉チェック
    n0 = len(st["components"])
    pg.click(f"#asm-comps li:has-text('{names[1]}') button[data-act=copy]")
    time.sleep(0.5)
    assert len(api.call("doc.state", {"doc": a, "mesh": False})["components"]) == n0 + 1
    cmd(pg, "#btn-apattern")
    time.sleep(0.3)
    pg.select_option("#pat-comp", names[1])
    pg.click("#prop button[data-axis=y]")
    pg.fill("#pat-count", "3")
    pg.press("#pat-count", "Tab")
    pg.fill("#pat-spacing", "30")
    pg.press("#pat-spacing", "Tab")
    pg.click("#btn-pattern-ok")
    time.sleep(0.6)
    st = api.call("doc.state", {"doc": a, "mesh": False})
    assert len(st["components"]) == n0 + 3 and sum(m["type"] == "lock" for m in st["mates"]) == 2, st["mates"]
    cmd(pg, "#btn-interference")
    time.sleep(0.8)
    assert pg.locator("#interf-table, #interf-none").count() == 1
    shot("ui_asm_tools")


def scenario_light_drawing(pg, api, shot):
    """弱い GPU のための描き方（D160）: 部品を動かしても形を送り直さない、カーソルの下の面の絵を使い回す、遅いときだけ軽く描く。"""
    found = pg.evaluate("""() => { const { viewer: v, asm } = window.__agentcad, gl = v.gl, out = {};
        let sent = 0, drawn = 0; const send = gl.bufferData, draw = gl.drawElementsInstanced;
        gl.bufferData = function (t, d, u) { sent += d.byteLength ?? d; return send.call(this, t, d, u); };
        gl.drawElementsInstanced = function (...a) { drawn++; return draw.apply(this, a); };
        const moved = asm.st.components.at(-1), home = moved.matrix;
        moved.matrix = home.map((x, i) => (i === 3 ? x + 1 : x)); asm.rebuild(); v._draw(); out.sent = sent;
        moved.matrix = home; asm.rebuild(); v._draw();
        const w = v.canvas.clientWidth, h = v.canvas.clientHeight;
        v.pick(w / 2, h / 2); drawn = 0; for (let x = 10; x < w; x += 50) v.pick(x, h / 2); out.reused = drawn;
        v.yaw += 1; v.pick(w / 2, h / 2); out.turned = drawn; v.yaw -= 1;
        out.shapes = v.scene.parts.size; out.parts = v.scene.items.length;
        delete gl.bufferData; delete gl.drawElementsInstanced; v.redraw(); return out; }""")
    assert found["sent"] < 4000, found  # 姿勢と軸だけ（部品 1 つの形より小さい）
    assert found["reused"] == 0 and found["turned"] > 0, found  # 視点が変わったときだけ描き直す
    assert found["shapes"] == 2 and found["parts"] > 2, found  # 形は部品の種類ごとに 1 つ
    # 描き方の選び方: 遅いコマの時間を渡して、何を選ぶかを見る
    chosen = pg.evaluate("""() => { const P = window.__agentcad.viewer.pace.constructor, gl = window.__agentcad.viewer.gl;
        return [[10, 30, 10, 30], [40, 40, 12], [40, 40, 60, 12], [100, 100, 95, 95, 20], [100, 100, 90, 90, 70, 70, 40, 40, 60, 60],
            [100, 100, 90, 90, 95, 95, 99, 99, 97, 97], [40, 40, 12, 3]].map((times) => {
            const p = new P(gl); for (const ms of times) p.learn(ms); return p.plan; }); }""")
    assert chosen == [0, 1, 1, 2, 3, 0, 0], chosen
    # 軽く描いている間は画素が減り、止まると元に戻る（時間を測らず、描き方だけを決めておく）
    widths = pg.evaluate("""async () => { const v = window.__agentcad.viewer, pace = v.pace, wait = (ms) => new Promise((r) => setTimeout(r, ms));
        await wait(300); const full = v.canvas.width, yaw = v.yaw; let least = full;
        pace._read = () => {}; pace.wait = {}; pace.plan = 2;
        for (let i = 0; i < 6; i++) { v.yaw += 2; v.redraw(); await wait(40); least = Math.min(least, v.canvas.width); }
        await wait(400); const after = v.canvas.width;
        delete pace._read; pace.wait = null; pace.reset(); v.yaw = yaw; v.redraw(); return [full, least, after]; }""")
    assert widths[1] == round(widths[0] / 2) and widths[2] == widths[0], widths


def scenario_render_modes(pg, api, shot):
    """描画モード（D161）: 切り替えと覚え、隠れた部品を省いても絵が同じこと、画面での大きさに合わせた細かさ。"""
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    path = os.path.join(root, "Data", "Gearbox", "Gearbox_asm.usda")
    did, url = api.call("doc.open", {"path": path})["doc"], api.url
    pg, bad = pg.context.new_page(), []
    pg.on("console", lambda m: bad.append(m.text) if m.type == "error" else None)
    pg.on("pageerror", lambda e: bad.append(str(e)))
    ready = "() => window.__agentcad?.viewer.mesh"
    # 落ち着く = 欲しい形がすべて届き、隠れた部品をどれも今の視点で確かめた
    settled = """() => { const v = window.__agentcad.viewer;
        return !v._dirty && !v.scene.missing.size && !v._fetching && (v.mode === 'quality' || (!v.occlusion.pending.length && v._sure())); }"""

    def choose(mode):
        pg.click("#btn-style")
        pg.click(f"#style-menu [data-mode={mode}]")
        pg.wait_for_function(settled, timeout=60000)
        return pg.evaluate("""() => { const v = window.__agentcad.viewer, used = {};
            for (const x of v.scene.items) for (const [k, s] of Object.entries(x.part.shapes)) if (s === x.shape) used[k] = (used[k] || 0) + 1;
            return { mode: v.mode, used, drawn: v.scene.runs.reduce((s, r) => s + r.count, 0), hidden: v.scene.seen.filter((x) => x.occ.hidden).length }; }""")

    same = """() => { const v = window.__agentcad.viewer, g = v.gl, read = () => { const p = new Uint8Array(v.cam.w * v.cam.h * 4);
            g.readPixels(0, 0, v.cam.w, v.cam.h, g.RGBA, g.UNSIGNED_BYTE, p); return p; };
        v._draw(undefined, { view: v._seen, moving: false }); const a = read(), some = v.scene.runs.reduce((s, r) => s + r.count, 0);
        v._draw(); const b = read(), all = v.scene.runs.reduce((s, r) => s + r.count, 0);
        v.redraw(); return [a.reduce((s, x, i) => s + (x !== b[i]), 0), some, all]; }"""
    pg.goto(f"{url}?doc={did}")
    pg.wait_for_function(ready, timeout=60000)
    assert pg.evaluate("() => window.__agentcad.viewer.mode") == "auto"  # 既定
    pg.wait_for_function(settled, timeout=60000)
    for yaw in (0, 130):
        pg.evaluate("(a) => { const v = window.__agentcad.viewer; v.yaw += a; v.redraw(); }", yaw)
        time.sleep(0.3)
        pg.wait_for_function(settled, timeout=60000)
        differ, some, all_ = pg.evaluate(same)
        assert differ == 0 and some < all_, (differ, some, all_)
    speed = choose("speed")
    assert speed["used"].get("rough", 0) + speed["used"].get("far", 0) > 0 and "fine" not in speed["used"], speed
    pg.reload()  # 選んだモードは、次に開いたときも続く
    pg.wait_for_function(ready, timeout=60000)
    assert pg.evaluate("() => window.__agentcad.viewer.mode") == "speed"
    pg.click("#btn-style")
    time.sleep(0.2)
    assert pg.evaluate(
        "() => [...document.querySelectorAll('#style-menu [data-mode].on')].map((b) => b.dataset.mode)"
    ) == ["speed"]
    pg.screenshot(path=os.path.join(OUT, "ui_render_modes.png"))
    pg.click("#btn-style")
    quality = choose("quality")
    assert set(quality["used"]) <= {"standard", "fine"} and quality["used"].get("fine") and quality["hidden"] == 0, (
        quality
    )
    auto = choose("auto")
    assert auto["hidden"] > 0, auto
    assert not bad, bad
    pg.evaluate("() => localStorage.removeItem('agentcad.settings.render_mode')")
    pg.close()


def scenario_render(pg, api, shot):
    """簡易レンダリング（D165）: 仕上がると描くのをやめる、床の影の位置と濃さ、断面、選択、画像の保存、やめたらメモリを返す。"""
    did = api.call("doc.new", {"name": "Pillar"})["doc"]
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [20, 100]]})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 20})
    pg, bad = pg.context.new_page(), []
    pg.set_viewport_size({"width": 1000, "height": 560})  # ソフトウェア描画でも早く仕上がる大きさ
    pg.on("console", lambda m: bad.append(m.text) if m.type == "error" else None)
    pg.on("pageerror", lambda e: bad.append(str(e)))
    pg.goto(f"{api.url}?doc={did}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh", timeout=60000)
    pg.evaluate("() => { const v = window.__agentcad.viewer; v.widen(2.2); }")
    time.sleep(0.4)
    pg.click("#btn-style")
    time.sleep(0.2)
    assert_menu_visible(pg, "#style-menu")
    # 輪郭線の初期値は「普通」= 0.5 画素（D167）。先に、線なしで光と影を確かめる
    assert pg.evaluate("() => window.__agentcad.viewer.render.lines") == 0.5 and pg.input_value("#line-width") == "0.5"
    assert pg.inner_text("#menu-lines button.on") == "普通"
    pg.click("#menu-lines [data-lines='0']")
    pg.click("#style-menu [data-style=render]")
    done = "() => { const v = window.__agentcad.viewer; return v.render.count === 128 && !v._dirty; }"
    pg.wait_for_function(done, timeout=90000)

    # 床の点の明るさ。背景（影の無い床）は 0.8、主光源の影の中は 0.8 ×（0.12 + 0.38 × 見えている空の割合）
    light = lambda points: pg.evaluate(
        """(points) => { const v = window.__agentcad.viewer, gl = v.gl, px = new Uint8Array(4), dpr = window.devicePixelRatio || 1;
        v._frame();
        return points.map((p) => { const [x, y] = v.project(p);
            gl.readPixels(Math.round(x * dpr), Math.round(v.cam.h - y * dpr), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); return (px[1] / 255) ** 2.2; }); }""",
        points,
    )
    tip = [100 * 0.35 / 0.85, -100 * 0.6 / 0.85]  # 高さ 100 の角の影が落ちる所（光は [-0.35, 0.85, 0.6] の向きから）
    inside, beyond, front = light([[10 + k * tip[0], 0, 10 + k * tip[1]] for k in (0.5, 1.4, -0.9)])
    assert 0.8 * (0.12 + 0.38 * 0.8) < inside < 0.8 * 0.5 + 0.01, inside
    assert min(beyond, front) > 0.72, (beyond, front)
    shot("ui_render", pg)

    # 面を選ぶと重ね直し、また落ち着く
    vb = pg.locator("#view").bounding_box()
    x, y = pg.evaluate("() => window.__agentcad.viewer.project([10, 60, 20])")
    pg.mouse.click(vb["x"] + x, vb["y"] + y)
    pg.wait_for_function("() => window.__agentcad.viewer.sel >= 0")
    pg.wait_for_function(done, timeout=90000)
    pg.keyboard.press("Escape")

    # 断面: 高さ 40 で切ると、影も短くなる
    pg.evaluate("() => window.__agentcad.viewer.setSection({ normal: [0, 1, 0], offset: 40 })")
    time.sleep(0.2)
    pg.wait_for_function(done, timeout=90000)
    assert light([[10 + 0.6 * tip[0], 0, 10 + 0.6 * tip[1]]])[0] > 0.7
    assert light([[10, 40, 10]])[0] < 0.6  # 切り口は部品の色（塗れていなければ、奥の床の 0.8）
    shot("ui_render_section", pg)
    pg.evaluate("() => window.__agentcad.viewer.setSection(null)")

    # 影なし: 影のあった所も背景と同じ明るさになり、選んだことは次に開いたときも続く
    pg.click("#btn-style")
    assert "on" in pg.get_attribute("#menu-shadow", "class")  # 既定は影あり
    pg.click("#menu-shadow")
    pg.click("#btn-style")
    plain = (
        "() => { const v = window.__agentcad.viewer; return !v.render.shadows && v.render.count === 16 && !v._dirty; }"
    )
    pg.wait_for_function(plain, timeout=90000)
    here, there = light([[10 + k * tip[0], 0, 10 + k * tip[1]] for k in (0.5, 1.4)])
    assert here == there > 0.72, (here, there)
    shot("ui_render_plain", pg)

    # 輪郭線（D167）: 正面から見た柱の右の縁（x = 20）で、線の太さを測る。面の内側には線が無い
    pg.evaluate("() => { const v = window.__agentcad.viewer; v.setView('front'); }")
    time.sleep(0.5)
    widths = {}
    for px in ("1", "1.5", "2", "2.4", "3.5", "6"):
        pg.click("#btn-style")
        pg.fill("#line-width", px)
        pg.click("#btn-style")
        pg.wait_for_function(
            f"() => {{ const v = window.__agentcad.viewer; return v.render.lines === {px} && v.render.count === 32 && !v._dirty; }}",
            timeout=90000,
        )
        # 線の明るさはほぼ 0 なので、暗くなった割合を画素ごとに足すと太さになる（左右で地の明るさが違うので、縁で分ける）
        widths[px], inner = pg.evaluate(
            """() => { const v = window.__agentcad.viewer, gl = v.gl, dpr = window.devicePixelRatio || 1, n = 24, px = new Uint8Array(8 * n);
            v._frame();
            const [x, y] = v.project([20, 50, 20]).map((c) => c * dpr), x0 = Math.floor(x) - n;
            gl.readPixels(x0, Math.round(v.cam.h - y), 2 * n, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
            const c = Array.from({ length: 2 * n }, (_, i) => (px[4 * i + 1] / 255) ** 2.2), edge = x - x0;
            const dark = c.reduce((s, l, i) => s + Math.max(0, 1 - l / (i + 0.5 < edge ? c[0] : c[2 * n - 1])), 0);
            return [dark / dpr, c[0]]; }"""
        )
        assert inner > 0.3, inner
    assert all(abs(got - float(px)) < 0.15 for px, got in widths.items()), widths
    print("輪郭線の太さ", widths)
    # 数値の欄: 0.1 刻み。細かすぎる値は丸め、範囲の外は端の値にする
    pg.click("#btn-style")
    lines = "() => window.__agentcad.viewer.render.lines"
    pg.click("#menu-lines [data-lines='2']")
    assert pg.evaluate(lines) == 2 and pg.input_value("#line-width") == "2" and pg.is_visible("#style-menu")
    for typed, used in (("1.3", 1.3), ("2.46", 2.5), ("-1", 0), ("99", 20), ("2.7", 2.7)):
        pg.fill("#line-width", typed)
        pg.keyboard.press("Tab")
        assert pg.evaluate(lines) == used and float(pg.input_value("#line-width")) == used, (typed, pg.evaluate(lines))
    pg.focus("#line-width")
    pg.keyboard.press("ArrowUp")
    assert pg.evaluate(lines) == 2.8 and pg.is_visible("#style-menu")
    pg.click("#btn-style")
    view(pg, "iso")
    pg.wait_for_timeout(600)
    shot("ui_render_lines", pg)
    pg.click("#btn-style")
    assert_menu_visible(pg, "#style-menu")
    shot("ui_render_menu", pg)
    pg.click("#btn-style")

    pg.reload()  # 影と線の選びは、次に開いたときも続く
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh && document.body.dataset.ready === '1'", timeout=60000)
    assert pg.evaluate("() => { const r = window.__agentcad.viewer.render; return [r.shadows, r.lines]; }") == [
        False,
        2.8,
    ]
    pg.click("#btn-style")
    pg.click("#menu-shadow")
    pg.click("#btn-style")

    # 画像の保存: 画面の 2 倍の細かさの PNG
    path = os.path.join(tempfile.mkdtemp(), "pillar")
    pg.click("#btn-style")
    pg.click("#menu-picture")
    pg.fill(".modal input", path)
    pg.keyboard.press("Enter")
    pg.wait_for_function("() => document.querySelector('#toast').textContent.includes('pillar.png')", timeout=90000)
    with open(path + ".png", "rb") as f:
        head = f.read(24)
    size = pg.evaluate("() => { const { w, h } = window.__agentcad.viewer._camera(); return [w, h]; }")
    assert [int.from_bytes(head[k : k + 4], "big") for k in (16, 20)] == [2 * v for v in size], (head, size)

    pg.click("#btn-style")
    pg.click("#style-menu [data-style=shaded_edges]")
    time.sleep(0.3)
    assert pg.evaluate(
        "() => { const v = window.__agentcad.viewer; return [v.render.main, v.render.pics, v.gl.getError()]; }"
    ) == [
        None,
        None,
        0,
    ]
    assert not bad, bad
    pg.close()


def scenario_tape(pg, api, shot):
    """テープ（D168）: リール → プーリー → リールの面を順にクリックして掛け、向きを変え、動かすと付いてくる。長さは寸法から決まる。"""

    def pulley(name, radius):
        did = api.call("doc.new", {"name": name})["doc"]
        api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
        api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[0, 0], [radius, 0]]})
        api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 40})
        api.call("appearance.set", {"doc": did, "color": "#4a7fb5"})
        return did

    a = api.call("asm.new", {"name": "Line"})["doc"]
    reel, roller = pulley("Reel", 100), pulley("Roller", 30)
    for part, at in ((reel, [0, 0, 0]), (roller, [300, 220, 0]), (reel, [600, 0, 0])):
        api.call("asm.add", {"doc": a, "part": part, "position": at, "fixed": False})
    pg.goto(f"{api.url}?doc={a}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh")
    time.sleep(0.6)
    vb = pg.locator("#view").bounding_box()
    made = "window.__agentcad.asm.tool?.made"

    def click(x, y):
        """プーリーの円筒の、上の面の点（奥行きの中央）をクリックする。"""
        u, v = pg.evaluate(f"() => window.__agentcad.viewer.project([{x}, {y}, 20])")
        pg.mouse.click(vb["x"] + u, vb["y"] + v)
        time.sleep(0.3)

    cmd(pg, "#btn-tape")
    click(0, 100)
    click(300, 250)
    click(600, 100)
    pg.wait_for_function(f"() => {made}?.passed?.length === 3")
    # 外側どうしの共通接線 2 本と、プーリーの上の円弧
    r, s, d, t = 100, 30.05, math.hypot(300, 220), 0.1
    reel_r = math.sqrt(r * r + 10_000 * t / math.pi) - t / 2  # 初めの値は 10 m 巻き
    want = lambda s, d, up: (
        2 * math.sqrt(d * d - (reel_r - s) ** 2) + s * 2 * (math.atan2(up, 300) - math.asin((reel_r - s) / d))
    )
    length = pg.evaluate(f"() => {made}.length")
    assert abs(length - want(s, d, 220)) < 1e-6, (length, want(s, d, 220))
    shot("ui_tape_pick")
    # 初めのリールを逆に回す（下から出す）と、プーリーに巻き付く角度が増える。もう一度で戻る
    flip = pg.locator("#prop .tape-stop").first.locator("button", has_text="⟲")
    wrap = pg.evaluate(f"() => {made}.passed[1].wrap")
    flip.click()
    pg.wait_for_function(f"() => {made}?.passed?.[1].wrap > {wrap} + 10")
    flip.click()
    pg.wait_for_function(f"() => Math.abs({made}?.length - {length}) < 1e-6")
    pg.click("#btn-tape-ok")
    pg.wait_for_function("() => window.__agentcad.app.state.components.length === 4")
    # プーリーが動くと付いてくる
    api.call("asm.place", {"doc": a, "comp": "Roller<1>", "shift": [0, 80, 0]})
    row = lambda: next(c for c in api.call("doc.state", {"doc": a, "mesh": False})["components"] if c.get("tape"))
    assert abs(row()["tape"]["length"] - want(s, math.hypot(300, 300), 300)) < 1e-6
    time.sleep(1.5)  # 画面が、よその変更に気付くまで
    # 名前をクリックして通り道を編集: 厚さを変える
    pg.locator("#asm-comps .name", has_text="テープ").click()
    pg.wait_for_selector("#tape-thickness")
    pg.fill("#tape-thickness", "0.2")
    pg.keyboard.press("Enter")
    pg.wait_for_function(f"() => {made}?.thickness === 0.2")
    pg.click("#btn-tape-ok")
    pg.wait_for_function("() => !window.__agentcad.asm.tool")
    assert row()["tape"]["thickness"] == 0.2
    pg.keyboard.press("Escape")
    time.sleep(0.4)
    shot("ui_tape")
    # 動かしてみる（D169）: 送ると、リールとプーリーが回り、巻き径が変わる。CAD データは変わらず、終わると元に戻る
    run = "window.__agentcad.asm.tool"
    spun = "() => window.__agentcad.asm.comp('Roller<1>').matrix"
    still, before = pg.evaluate(spun), json.dumps(row(), sort_keys=True)
    pg.click("#asm-comps .tape-play")
    pg.wait_for_function(f"() => {run}?.now")
    assert pg.evaluate(f"() => {run}.now.range") == [-10_000, 10_000]
    pg.fill("#tape-speed", "60")
    pg.keyboard.press("Tab")
    pg.click("#tape-go")
    pg.wait_for_function(f"() => {run}.by > 500")
    pg.click("#tape-go")  # もう一度で止まる
    pg.wait_for_function(f"() => !{run}.busy")
    by, turns, moved = pg.evaluate(f"() => [{run}.by, {run}.now.turns, ({spun})()]")
    assert abs(abs(turns[1]["angle"]) - by / 30.1) < 1e-9
    assert abs(moved[0] - math.cos(by / 30.1)) < 1e-9 and moved[3] == still[3], moved
    assert abs(turns[0]["radius"] - math.sqrt(100**2 + (10_000 - by) * 0.2 / math.pi)) < 1e-9
    assert abs(turns[2]["radius"] - math.sqrt(100**2 + (10_000 + by) * 0.2 / math.pi)) < 1e-9
    shot("ui_tape_run")
    pg.locator("#tape-by").focus()
    pg.keyboard.press("End")  # つまみを端へ: 初めのリールが空になるまで
    pg.wait_for_function(f"() => {run}.by === 10_000 && !{run}.busy")
    pg.keyboard.press("Escape")
    pg.wait_for_function(f"() => !{run}")
    assert pg.evaluate(spun) == still and json.dumps(row(), sort_keys=True) == before


def scenario_finish(pg, api, shot):
    """仕上げ（D174）: ガラスの箱の中の赤い箱が透けて見え、隠れた部品として省かれない。クリックでは手前のガラスが取れる。"""

    def block(name, size, color):
        did = api.call("doc.new", {"name": name})["doc"]
        api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
        api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[-size / 2, -size / 2], [size / 2, size / 2]]})
        api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": size})
        api.call("appearance.set", {"doc": did, "color": color})
        return did

    a = api.call("asm.new", {"name": "Showcase"})["doc"]
    glass = block("Glass", 100, "#dfeff5/glass")
    for part, at in (
        (glass, [0, 0, 0]),
        (block("Red", 50, "#e01010"), [0, 0, 25]),
        (block("Steel", 60, "#9aa3ab/metal"), [100, 0, 0]),
        (block("Paint", 60, "#2050c0/gloss"), [-100, 0, 0]),
    ):
        api.call("asm.add", {"doc": a, "part": part, "position": at, "fixed": True})
    pg.goto(f"{api.url}?doc={a}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh")
    pg.evaluate("() => window.__agentcad.viewer.setView('front')")
    time.sleep(0.8)
    middle = """() => { const v = window.__agentcad.viewer, gl = v.gl, px = new Uint8Array(4), c = v._camera();
      v._draw(); const [x, y] = v.project([0, 0, 100]), k = c.w / c.cw;
      gl.readPixels(Math.round(x * k), Math.round(c.h - y * k), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); return [...px]; }"""
    r, g, b, _ = pg.evaluate(middle)
    assert r > 1.8 * g and r > 1.8 * b, (r, g, b)
    hit = pg.evaluate("() => { const v = window.__agentcad.viewer; return v.pick(...v.project([0, 0, 100])); }")
    assert 0 <= hit < 6, hit  # 1 つ目の部品（ガラス）の面
    pg.evaluate("() => window.__agentcad.viewer.setView('iso')")
    time.sleep(0.8)
    assert not pg.evaluate("() => window.__agentcad.viewer.scene.items.some((x) => x.occ.hidden)")
    shot("ui_finish")
    pg.evaluate("() => window.__agentcad.viewer.setStyle('render')")
    pg.wait_for_function(
        "() => { const r = window.__agentcad.viewer.render; return r.count >= r.samples; }", timeout=60000
    )
    shot("ui_finish_render")
    pg.evaluate("() => window.__agentcad.viewer.setStyle('shaded_edges')")
    # パレットの仕上げ: 色はそのままで、金属に替わる
    pg.goto(f"{api.url}?doc={glass}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh")
    vb = pg.locator("#view").bounding_box()
    pg.mouse.click(vb["x"] + 30, vb["y"] + vb["height"] - 30, button="right")
    pg.click("#ctx-menu button:has-text('パートの色')")
    assert pg.inner_text("#ctx-menu .pal-finish .on") == "ガラス"
    shot("ui_finish_palette")
    pg.click("#ctx-menu .pal-finish button:has-text('金属')")
    pg.wait_for_function("() => window.__agentcad.app.mesh.partColor === '#dfeff5/metal'", timeout=5000)


def scenario_motions(pg, api, shot):
    """手で動かすときの動き（D173）: 扉とボタンに動きを付け、つまみとボタンで試す。姿勢は画面の中だけで動き、終わると元に戻る。"""

    def block(name, w, h, d, color):
        did = api.call("doc.new", {"name": name})["doc"]
        api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
        api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [w, h]]})
        api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": d})
        api.call("appearance.set", {"doc": did, "color": color})
        return did

    a = api.call("asm.new", {"name": "Cabinet"})["doc"]
    for part, at in (
        (block("Body", 400, 600, 300, "#dfe3e8"), [0, 0, -300]),
        (block("Door", 400, 600, 20, "#4a7fb5"), [0, 0, 0]),
        (block("Key", 60, 60, 10, "#30343a"), [100, 350, 20]),
    ):
        api.call("asm.add", {"doc": a, "part": part, "position": at, "fixed": True})
    pg.goto(f"{api.url}?doc={a}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh")
    time.sleep(0.6)
    vb = pg.locator("#view").bounding_box()
    tool = "window.__agentcad.asm.tool"
    matrix = lambda c: pg.evaluate(f"() => window.__agentcad.asm.comp('{c}').matrix")
    motions = lambda: api.call("doc.state", {"doc": a, "mesh": False})["motions"]

    def click(*p):
        u, v = pg.evaluate("(p) => window.__agentcad.viewer.project(p)", list(p))
        pg.mouse.click(vb["x"] + u, vb["y"] + v)
        time.sleep(0.3)

    # 扉: 部品をクリックし、右の側面と表の面の交わる線を軸にする
    cmd(pg, "#btn-motions")
    pg.click("[data-add-motion=hinge]")
    click(300, 100, 20)
    assert "回る軸の面" in pg.inner_text("#motion-error")
    pg.click("[data-pick=axis] > button")
    click(400, 300, 10)
    click(300, 100, 20)
    pg.wait_for_function(f"() => {tool}.draft.dir")
    origin, d = pg.evaluate(f"() => [{tool}.draft.origin, {tool}.draft.dir]")
    assert abs(origin[0] - 400) + abs(origin[2] - 20) < 1e-6 and abs(abs(d[1]) - 1) < 1e-9, (origin, d)
    pg.fill("#motion-max", "120")
    pg.keyboard.press("Tab")
    if d[1] < 0:  # 値が増えると手前へ開く向き（+Y のまわり）にする
        pg.check("#motion-flip")
        pg.wait_for_function(f"() => {tool}.draft.dir?.[1] > 0.9")
    shot("ui_motion_edit")
    pg.click("#btn-motion-ok")
    pg.wait_for_selector("[data-motion=Motion1]")
    # ボタン: 表をクリックすれば向きも決まる。扉に載せ、押すと扉が開き、体が光る
    pg.click("[data-add-motion=button]")
    click(130, 380, 30)
    pg.wait_for_function(f"() => {tool}.draft.dir?.[2] < -0.9")
    pg.select_option("#motion-on", "Motion1")
    pg.check("#motion-latching")
    pg.check("[data-drives=Motion1]")
    pg.click("[data-pick=lamps] > button")
    click(200, 600, -150)
    pg.click("#btn-motion-ok")
    pg.wait_for_selector("[data-motion=Motion2]")
    door, key = motions()
    assert (door["max"], door["parts"], key["on"], key["latching"], key["drives"]) == (
        120, ["Door<1>"], "Motion1", True, ["Motion1"],
    )  # fmt: skip
    assert key["lamps"] == [{"part": "Body<1>", "color": "#ffd27a"}]
    # つまみで 90° 開く: 扉の角 (0, 0, 20) は (400, 0, 420) へ。扉のボタンも付いてくる
    before = json.dumps(motions(), sort_keys=True)
    still = [matrix("Door<1>"), matrix("Key<1>")]
    pg.locator("[data-motion=Motion1] .motion-try").evaluate(
        "(e) => { e.value = 90; e.dispatchEvent(new Event('input')); }"
    )
    at = lambda m, p: [sum(m[4 * i + k] * p[k] for k in range(3)) + m[4 * i + 3] for i in range(3)]
    assert math.dist(at(matrix("Door<1>"), [0, 0, 20]), [400, 0, 420]) < 1e-6
    assert math.dist(at(matrix("Key<1>"), [0, 0, 0]), [400, 350, 320]) < 1e-6
    time.sleep(0.4)
    shot("ui_motion_try")
    push = pg.locator("[data-motion=Motion2] .motion-push")
    push.click()  # 開いているので閉じる
    assert matrix("Door<1>") == still[0] and "入" in push.inner_text()
    push.click()
    assert math.dist(at(matrix("Door<1>"), [400, 0, 20]), [400, 0, 20]) < 1e-6 and matrix("Door<1>") != still[0]
    pg.keyboard.press("Escape")
    pg.wait_for_function(f"() => !{tool}")
    assert [matrix("Door<1>"), matrix("Key<1>")] == still and json.dumps(motions(), sort_keys=True) == before

    # 手順・速さ・自由な部品（D175）
    state = lambda: api.call("doc.state", {"doc": a, "mesh": False})

    def until(what, want):
        end = time.time() + 8
        while (got := what()) != want:
            assert time.time() < end, (got, want)
            time.sleep(0.1)
        time.sleep(0.2)  # 画面の描き直し

    cmd(pg, "#btn-motions")
    pg.click("[data-motion=Motion1] .name")
    pg.fill("#motion-speed", "60")
    pg.keyboard.press("Tab")
    pg.click("#btn-motion-ok")
    until(lambda: motions()[0]["speed"], 60)
    pg.click("[data-motion=Motion1] .name")  # 名前だけ変えても、速さは残る
    pg.fill("#motion-name", "前の扉")
    pg.keyboard.press("Tab")
    pg.click("#btn-motion-ok")
    until(lambda: (motions()[0]["name"], motions()[0]["speed"]), ("前の扉", 60))
    pg.click("[data-add-step=press]")
    until(lambda: state()["sequence"], [{"do": "press", "button": "Motion2"}])
    pg.click("[data-add-step=move]")
    until(lambda: len(state()["sequence"]), 2)
    pg.fill("[data-step='1'] input", "45")
    pg.keyboard.press("Tab")
    until(lambda: state()["sequence"][1], {"do": "move", "to": {"Motion1": 45}})
    pg.click("[data-add-step=wait]")
    until(lambda: len(state()["sequence"]), 3)
    pg.click("[data-step='2'] button[title=上へ]")
    until(lambda: [s["do"] for s in state()["sequence"]], ["press", "wait", "move"])
    pg.click("[data-pick=loose] > button")
    click(200, 600, -150)
    until(lambda: state()["loose"], {"Body<1>": 1})
    pg.fill("[data-loose] input", "0.5")
    pg.keyboard.press("Tab")
    until(lambda: state()["loose"], {"Body<1>": 0.5})
    shot("ui_motion_steps")
    click(200, 600, -150)
    until(lambda: state()["loose"], {})
    # コインを待つ手順（D177）: 残りの数を映す面を 3D で選ぶ。1 つ選ぶと、選ぶのは終わる
    pg.click("[data-add-step=coin]")
    until(lambda: state()["sequence"][-1], {"do": "coin", "button": "Motion2"})
    pg.click("[data-pick=display] > button")
    click(200, 600, -150)
    until(lambda: state()["sequence"][-1].get("display", [None])[0], "Body<1>")
    assert not pg.locator("[data-pick=display].on").count()
    shot("ui_motion_coin")
    pg.click("[data-pick=display] button[title=外す]")
    until(lambda: state()["sequence"][-1], {"do": "coin", "button": "Motion2"})
    pg.keyboard.press("Escape")
    pg.wait_for_function(f"() => !{tool}")


def scenario_share(pg, api, shot):
    """D182: 画面を AI と共有する。押している間だけ見え、絵は画面の撮影と同じになる。パスワードの欄は写らない。小窓を並べた画面でも。"""

    def look():
        out = api.call("screen.look")
        return base64.b64decode(out["png"]), out

    def refused():
        try:
            api.call("screen.look")
        except Exception as e:
            return "共有されていません" in str(e)
        return False

    def keep(name, png):
        with open(os.path.join(OUT, name + ".png"), "wb") as f:
            f.write(png)

    def compare(a, b, *tops):
        """2 枚の違う画素の割合（文字の縁の濃さの差は数えない）と、足した欄の中のいちばん暗い所（a, b の順）。"""
        return pg.evaluate(
            """async ([pics, tops]) => {
            const [a, b] = await Promise.all(pics.map(async (p) => {
              const i = new Image(); i.src = "data:image/png;base64," + p; await i.decode();
              const c = document.createElement("canvas"); c.width = i.width; c.height = i.height;
              const g = c.getContext("2d"); g.drawImage(i, 0, 0); return g; }));
            const all = (g) => g.getImageData(0, 0, g.canvas.width, g.canvas.height).data, x = all(a), y = all(b);
            if (x.length !== y.length || a.canvas.width !== b.canvas.width) return { off: 1 };
            let n = 0;
            for (let i = 0; i < x.length; i += 4) n += Math.max(...[0, 1, 2].map((k) => Math.abs(x[i + k] - y[i + k]))) > 60;
            const dark = (g, top) => Math.min(...g.getImageData(404, top + 4, 190, 16).data);
            return { off: n / (x.length / 4), dark: tops.map((t) => [dark(a, t), dark(b, t)]) }; }""",
            [[base64.b64encode(p).decode() for p in (a, b)], tops],
        )

    def lit(on, page):
        page.wait_for_function("on => document.querySelector('#btn-share').classList.contains('on') === on", arg=on)

    d = api.call("doc.demo")["doc"]
    pg.goto(f"{api.url}?doc={d}")
    pg.wait_for_selector("body[data-ready='1']")
    assert refused()
    pg.click("#btn-share")
    lit(True, pg)
    pg.wait_for_function("!document.querySelector('#toast')?.classList.contains('show')", timeout=15000)
    pg.click("#tree >> text=Extrude1")
    # AI の API キーのような欄と、書きかけの欄
    pg.evaluate("""() => { for (const [type, value, top] of [["password", "SECRET-KEY", 300], ["text", "written", 340]]) {
        const i = document.createElement("input"); i.type = type; i.id = `try-${type}`; i.value = value;
        i.style.cssText = `position:fixed;left:400px;top:${top}px;width:200px;height:24px;z-index:99`; document.body.append(i); } }""")
    pg.mouse.move(5, 5)
    pg.wait_for_timeout(600)
    seen, about = look()
    real = pg.screenshot()
    keep("ui_share_seen", seen)
    keep("ui_share", real)
    assert about["doc"] == d and about["selected"] == "Extrude1", about
    got = compare(seen, real, 300, 340)
    assert got["off"] < 0.01, got
    secret, written = got["dark"]
    assert secret[0] > 230 and secret[1] < 120, f"パスワードの欄が写っている: {got}"
    assert written[0] < 120, f"書いた文字が写っていない: {got}"
    pg.click("#btn-share")
    lit(False, pg)
    assert refused()

    # 小窓を並べた画面。どの小窓で始めても、全部のボタンが点き、並べたまま写る
    desk = pg.context.new_page()
    desk.goto(f"{api.url}desk.html")
    desk.wait_for_selector("body[data-ready='1']", timeout=15000)
    other = api.call("doc.demo", {"kind": "car"})["doc"]
    desk.evaluate("([a, b]) => agentcadDesk.open(a).then(() => agentcadDesk.open(b))", [d, other])
    front = next(f for f in desk.frames if f.url.endswith(f"?doc={other}"))
    front.wait_for_selector("body[data-ready='1']")
    front.click("#btn-share")
    lit(True, front)
    lit(True, pg)  # ほかのウィンドウにも出る
    desk.bring_to_front()
    desk.mouse.click(700, 4)
    front.wait_for_function("!document.querySelector('#toast')?.classList.contains('show')", timeout=15000)
    desk.mouse.move(5, 5)
    desk.wait_for_timeout(1500)
    seen, about = look()
    real = desk.screenshot()
    keep("ui_share_desk_seen", seen)
    keep("ui_share_desk", real)
    assert about["doc"] == other, about
    got = compare(seen, real)
    assert got["off"] < 0.01, got
    # 小窓を重ねる: 手前の窓が、後ろの窓の 3D を隠す
    desk.click("#arrange button >> nth=0")
    desk.wait_for_timeout(1500)
    seen, about = look()
    real = desk.screenshot()
    keep("ui_share_cascade_seen", seen)
    keep("ui_share_cascade", real)
    got = compare(seen, real)
    assert got["off"] < 0.01, got
    # ツリーを送ったところも、そのまま写る
    moved = front.evaluate("""() => { const t = [...document.querySelectorAll("*")].find((e) =>
        e.contains(document.querySelector("#tree")) && e.scrollHeight > e.clientHeight + 40 && getComputedStyle(e).overflowY === "auto");
        if (t) t.scrollTop = 40; return t?.scrollTop; }""")
    assert moved == 40, moved
    desk.wait_for_timeout(300)
    seen, real = look()[0], desk.screenshot()
    keep("ui_share_scrolled_seen", seen)
    keep("ui_share_scrolled", real)
    got = compare(seen, real)
    assert got["off"] < 0.01, got
    api.call("screen.share", {"on": False})
    lit(False, front)
    desk.close()


def scenario_photo(pg, api, shot):
    """写真の下絵（D181）: 写真を付けて 4 点をクリックし、斜めの写真をまっすぐに直して敷く。もう 1 枚と点を対応させ、形を重ねて見る。"""
    sys.path.append(os.path.join(os.path.dirname(__file__), "..", "core", "tests"))
    from test_photo import ABOVE, LEFT, RIGHT, marks, png

    folder = tempfile.mkdtemp()
    for name, camera in (("left", LEFT), ("right", RIGHT), ("above", ABOVE)):
        with open(os.path.join(folder, f"{name}.png"), "wb") as f:
            f.write(png(camera.picture()))
    d = api.call("doc.new", {"name": "Traced"})["doc"]
    pg.goto(f"{api.url}?doc={d}")
    pg.wait_for_selector("body[data-ready='1']")
    photos = lambda: api.call("doc.state", {"doc": d, "mesh": False}).get("photos", {"list": [], "points": []})
    cmd(pg, "#btn-photo")
    # 写真が無ければ、すぐにファイルを聞く
    pg.fill(".modal input", os.path.join(folder, "left.png"))
    pg.press(".modal input", "Enter")
    pg.wait_for_selector("#ph-tabs button.on")
    pg.wait_for_function("() => document.querySelector('#ph-side .ph-way')")
    time.sleep(0.5)

    def pick(px):
        """写真の画素の所をクリックする。"""
        box = pg.locator("#ph-view").bounding_box()
        k = min(box["width"] / 600, box["height"] / 800)
        left, top = (box["width"] - 600 * k) / 2, (box["height"] - 800 * k) / 2
        pg.mouse.click(box["x"] + left + k * px[0], box["y"] + top + k * px[1])

    for i, at in enumerate([(0, 0), (60, 0), (60, 30), (0, 30)]):
        pick(LEFT.px((*at, 0)))
        for k, v in enumerate(at):
            pg.locator(f"#ph-row-{i} input").nth(k).fill(str(v))
    shot("ui_photo_pick")
    pg.click("#ph-solve")
    pg.wait_for_selector("#ph-shown:checked")
    # クリックは画面の 1 画素まで。直した座標は、およそ 1 mm まで合う
    [at] = api.call("photo.locate", {"doc": d, "points": [{"Photo1": LEFT.px((25, 15, 0))}]})
    assert math.dist(at["uv"], (25, 15)) < 0.6, at
    pg.click("#ph-close")

    # 下絵は、スケッチの座標に合っている: 市松模様の明るい所と暗い所が、交互に並ぶ
    api.call("sketch.new", {"doc": d, "plane": {"plane": "Front"}})
    pg.evaluate("() => window.__agentcad.refresh()")
    pg.wait_for_function("() => window.__agentcad.sketch.active")
    pg.evaluate("() => window.__agentcad.viewer.setView('front')")
    wait_still(pg)
    pg.wait_for_timeout(300)

    def light(points):
        """3D の点の明るさ（重なった 2D の線は含まない）。"""
        return pg.evaluate(
            """points => { const v = window.__agentcad.viewer; v._draw(); const gl = v.gl, c = v.canvas, r = c.width / c.clientWidth;
            return points.map(p => { const q = v.project(p), b = new Uint8Array(4);
              gl.readPixels(Math.round(q[0] * r), Math.round(c.height - q[1] * r), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, b); return b[0]; }); }""",
            points,
        )

    spots = [(u, v) for u in range(-15, 76, 10) for v in range(-5, 36, 10)]
    for (u, v), got in zip(spots, light([[*p, 0] for p in spots]), strict=True):
        dark = (u // 10 + v // 10) % 2 == 0
        assert (got < 80) == dark and got > 20, (u, v, got)
    shot("ui_photo_underlay")

    # 2 枚目からは、写真どうしで。画面で 1 点を拾い、残りは API で
    for name in ("right", "above"):
        api.call("photo.add", {"doc": d, "path": os.path.join(folder, f"{name}.png"), "focal35": 30.3})
    pg.evaluate("() => window.__agentcad.refresh()")
    cmd(pg, "#btn-photo")
    pg.click("#ph-side [data-way=camera]")
    pick(LEFT.px((0, 0, 0)))
    pg.wait_for_selector("#ph-row-0")
    pg.locator("#ph-tabs button", has_text="right").click()
    pg.click("#ph-side [data-way=camera]")
    assert "?" in pg.inner_text("#ph-row-0 b")  # この写真では、まだ拾っていない
    pick(RIGHT.px((0, 0, 0)))
    assert "?" not in pg.inner_text("#ph-row-0 b")
    api.call("photo.match", {"doc": d, "points": marks(Photo1=LEFT, Photo2=RIGHT, Photo3=ABOVE)})
    api.call("sketch.add", {"doc": d, "kind": "rect", "points": [[0, 0], [60, 30]]})
    api.call("feature.add", {"doc": d, "type": "extrude", "sketch": "Sketch1", "distance": 40, "reverse": True})
    pg.evaluate("() => window.__agentcad.refresh()")
    pg.wait_for_selector("#ph-error")  # AI が合わせた答えが、開いているパネルにも出る
    assert pg.locator(".ph-points li").count() == len(photos()["points"]) == 10
    pg.click("#ph-over")
    pg.wait_for_selector("#ph-over:checked")
    time.sleep(0.3)
    shot("ui_photo_over")
    pg.keyboard.press("Escape")
    assert not pg.locator("#photo-panel").count()


def scenario_frame(pg, api, shot):
    """フレーム（D170）: 箱から始める。3D スケッチで線を描く → 断面を当てはめる → 接続部ごとに通す材と切り方を選ぶ → 断面を差し替える。"""
    d = api.call("doc.new", {"name": "Stand"})["doc"]
    pg.goto(f"{api.url}?doc={d}")
    pg.wait_for_function("() => window.__agentcad?.app.state")
    wire = lambda: api.call("wire.state", {"doc": d, "id": "Sketch3D1"})
    look = lambda: api.call("frame.state", {"doc": d, "id": "Frame1"})
    spans = lambda: [round(x["length"], 3) for x in wire()["lines"]]

    def until(want, what, run=lambda: None):
        """操作して、本体の値が want になるまで待つ。"""
        run()
        end = time.time() + 8
        while (got := what()) != want:
            assert time.time() < end, (got, want)
            time.sleep(0.1)
        time.sleep(0.3)  # 画面の描き直し

    def aim(x, y, z):
        vb = pg.locator("#view").bounding_box()
        u, v = pg.evaluate(f"() => window.__agentcad.viewer.project([{x}, {y}, {z}])")
        pg.mouse.move(vb["x"] + u, vb["y"] + v)
        time.sleep(0.15)
        return vb["x"] + u, vb["y"] + v

    def click(x, y, z):
        pg.mouse.click(*aim(x, y, z))
        time.sleep(0.3)

    def type_length(text):
        pg.keyboard.type(text)
        pg.keyboard.press("Enter")

    # 何も無ければ、箱から始まる。出ている寸法をダブルクリックして、幅を変える
    cmd(pg, "#btn-frame")
    pg.wait_for_selector("#frame-list")
    pg.wait_for_function("() => window.__agentcad.dims().length === 3")
    time.sleep(0.6)
    vb = pg.locator("#view").bounding_box()
    u, v = pg.evaluate("() => window.__agentcad.dims().find((h) => h.dim.key === 'D1').center")
    pg.mouse.dblclick(vb["x"] + u, vb["y"] + v)
    size = lambda: [round(x, 6) for x in look()["size"]]
    until([930, 830, 430], size, lambda: (pg.fill(".dim-editor", "900"), pg.press(".dim-editor", "Enter")))
    shot("ui_frame_box")
    api.call("edit.undo", {"doc": d})
    api.call("edit.undo", {"doc": d})
    pg.reload()
    pg.wait_for_function("() => window.__agentcad?.app.state?.tree.length === 0")

    # 箱でない形は、3D スケッチの線から
    cmd(pg, "#btn-wire")
    pg.wait_for_selector("#wire-tools")
    time.sleep(0.6)
    click(0, 0, 0)
    aim(0, 300, 0)
    until([800], spans, lambda: type_length("800"))
    time.sleep(0.5)
    aim(300, 800, 0)
    until([800, 600], spans, lambda: type_length("600"))
    time.sleep(0.5)
    shot("ui_wire_draw")
    pg.keyboard.press("z")  # 下の角が見えるように縮める
    time.sleep(0.4)
    # 始めの点と同じ高さで止まり、そこでクリックすると下の角になる
    until([800, 600, 800], spans, lambda: click(600, 0, 0))
    pg.keyboard.press("Escape")
    s = wire()
    assert [x["axis"] for x in s["lines"]] == ["y", "x", "y"] and [x["value"] for x in s["dims"]] == [800, 600]
    assert [p["at"] for p in s["points"]][-1] == [600, 0, 0] and s["dof"] == 1
    # 残りは箱で足す。重なる線は増えない
    pg.click("[data-wire=box]")
    click(0, 0, 0)
    until(12, lambda: len(spans()), lambda: type_length("600, 800, 400"))
    assert wire()["dof"] == 0
    time.sleep(0.6)
    # 支柱の途中から、奥行の線の途中へ斜めの線
    pg.click("[data-wire=line]")
    click(0, 500, 400)
    click(300, 800, 400)
    s = wire()
    brace = s["lines"][-1]
    foot, top = (next(p for p in s["points"] if p["id"] == e) for e in brace["ends"])
    assert len(s["lines"]) == 13 and foot["on"] and top["on"] and brace["axis"] is None and s["dof"] == 2
    # 寸法: 点を 2 つクリックして、値を直す
    pg.click("[data-wire=dim]")
    corner = [0, 800, 400]
    click(*foot["at"])
    click(*corner)
    pg.wait_for_selector(".dim-editor")
    until(1, lambda: wire()["dof"], lambda: (pg.fill(".dim-editor", "300"), pg.press(".dim-editor", "Enter")))
    # 点のドラッグは、線の上だけを動く
    pg.keyboard.press("Escape")
    at = lambda k: next(p["at"] for p in wire()["points"] if p["id"] == k)
    x, y = aim(*at(top["id"]))
    x1, y1 = aim(250, 800, 400)
    pg.mouse.move(x, y)
    pg.mouse.down()
    pg.mouse.move((x + x1) / 2, (y + y1) / 2)
    pg.mouse.move(x1, y1)
    time.sleep(0.3)
    pg.mouse.up()
    time.sleep(0.5)
    p = at(top["id"])
    assert abs(p[0] - 250) < 6 and p[1:] == [800, 400] and at(foot["id"])[1] == 500, p
    shot("ui_wire")

    # 3D スケッチを終えて、フレームのボタンで断面を当てはめる
    pg.keyboard.press("Control+Enter")
    pg.click("#btn-wire-frame")
    pg.wait_for_selector("#frame-list")
    pg.click("#btn-confirm")
    assert len(look()["members"]) == 13 and look()["error"] is None
    pg.wait_for_selector("#frame-section")
    time.sleep(0.6)
    # 接続部をクリックして、横材を先に通す
    rail = next(x["id"] for x in wire()["lines"] if x["axis"] == "x" and at(x["ends"][0]) == corner)
    node = next(p["id"] for p in wire()["points"] if p["at"] == corner)
    order = lambda: next(n for n in look()["nodes"] if n["id"] == node)["members"]
    assert order()[0] != rail
    click(*corner)
    pg.wait_for_selector("#frame-node")
    shot("ui_frame_joint")
    until(rail, lambda: order()[0], lambda: pg.click(f"[data-through={rail}]"))
    assert look()["joints"][node]["order"][0] == rail
    shot("ui_frame_through")
    # 材をクリックして、1 本だけ断面を替える
    click(430, 815, 415)
    pg.wait_for_selector("#frame-own", timeout=8000)
    section = lambda: next(m["section"] for m in look()["members"] if m["id"] == rail)
    until("アルミ 30×60 溝 8", section, lambda: pg.select_option("#frame-own", label="アルミ 30×60 溝 8"))
    until("アルミ 30×30 溝 8", section, lambda: pg.select_option("#frame-own", label="フレームと同じ"))
    # 置かない・戻す
    count = lambda: len(look()["members"])
    until(12, count, lambda: pg.click("#frame-remove"))
    until(13, count, lambda: pg.locator("#frame-panel button", has_text="戻す").click())
    # 全体の断面を差し替える。線は動かず、材の長さが変わる
    whole = lambda: look()["section"]["standard"]
    until("slot10-40x40", whole, lambda: pg.select_option("#frame-section", label="アルミ 40×40 溝 10"))
    assert look()["size"] == [640, 840, 440]
    shot("ui_frame_swap")
    # CSV（ダイアログの代わりに、パスを打つ）
    pg.click("#frame-export")
    out = os.path.join(tempfile.mkdtemp(), "cut.csv")
    pg.fill(".modal input", out)
    pg.keyboard.press("Enter")
    pg.wait_for_function("() => document.querySelector('#toast')?.textContent.includes('cut.csv')")
    with open(out, encoding="utf-8-sig") as f:
        assert f.readline().strip() == "品名,長さ (mm),切り口 1 (°),切り口 2 (°),本数,材"
    # 線に戻って高さを変えると、フレームが付いてくる。編集中は線だけが見える
    pg.click("#frame-lines")
    pg.wait_for_selector("#wire-tools")
    assert pg.evaluate("() => !window.__agentcad.app.mesh")
    api.call("feature.edit", {"doc": d, "id": "Sketch3D1", "key": "D1", "value": 900})
    pg.click("#btn-wire-end")
    pg.wait_for_function("() => window.__agentcad.app.mesh && !document.querySelector('#wire-tools')")
    assert [round(v, 6) for v in look()["size"]] == [640, 940, 440]
    assert [t["state"] for t in api.call("doc.state", {"doc": d, "mesh": False})["tree"]] == ["ok", "ok"]

    # 四角の枠の角を、45° の留めにする
    d2 = api.call("doc.new", {"name": "Rim"})["doc"]
    api.call("feature.add", {"doc": d2, "type": "wire"})
    around = [[0, 0, 0], [300, 0, 0], [300, 200, 0], [0, 200, 0]]
    for i in range(4):
        ends = {"from": {"at": around[i]}, "to": {"at": around[(i + 1) % 4]}, "axis": "xy"[i % 2]}
        api.call("wire.draw", {"doc": d2, "id": "Sketch3D1", **ends})
    pg.goto(f"{api.url}?doc={d2}")
    pg.wait_for_function("() => window.__agentcad?.app.state")
    cmd(pg, "#btn-frame")  # 使っていない 3D スケッチを、そのまま使う
    pg.wait_for_selector("#frame-list")
    pg.click("#btn-confirm")
    time.sleep(0.6)
    click(300, 200, 0)
    miter = lambda: [n["at"] for n in api.call("frame.state", {"doc": d2, "id": "Frame1"})["nodes"] if n["miter"]]
    until([[300, 200, 0]], miter, lambda: pg.click("[data-joint=miter]"))
    shot("ui_frame_miter")

    # 押し出した立体の辺に、そのまま材を付ける（D171）。立体の寸法を変えると、材が付いてくる
    d3 = api.call("doc.new", {"name": "Around"})["doc"]
    api.call("sketch.new", {"doc": d3, "plane": {"plane": "Front"}})
    api.call(
        "sketch.add", {"doc": d3, "kind": "polyline", "points": [[0, 0], [600, 0], [600, 400], [300, 800], [0, 800]]}
    )
    api.call("sketch.end", {"doc": d3})
    api.call("feature.add", {"doc": d3, "type": "extrude", "sketch": "Sketch1", "distance": 400})
    pg.goto(f"{api.url}?doc={d3}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh")
    time.sleep(0.6)
    cmd(pg, "#btn-frame")
    pg.wait_for_selector("#frame-list")
    pg.wait_for_function("() => window.__agentcad.dims().some((h) => h.dim.key === 'distance')")
    time.sleep(0.6)
    solid = lambda: api.call("frame.state", {"doc": d3, "id": "Frame1"})
    assert len(solid()["members"]) == 15 and solid()["error"] is None
    vb = pg.locator("#view").bounding_box()
    u, v = pg.evaluate("() => window.__agentcad.dims().find((h) => h.dim.key === 'distance').center")
    pg.mouse.dblclick(vb["x"] + u, vb["y"] + v)
    depth = lambda: round(solid()["size"][2], 6)
    until(730, depth, lambda: (pg.fill(".dim-editor", "700"), pg.press(".dim-editor", "Enter")))
    shot("ui_frame_solid")
    pg.click("#btn-confirm")
    time.sleep(0.6)
    # 要らない辺は、クリックして外す
    click(300, 0, 715)
    pg.wait_for_selector("#frame-remove")
    until(14, lambda: len(solid()["members"]), lambda: pg.click("#frame-remove"))
    pg.hover("[data-line]")
    time.sleep(0.3)
    shot("ui_frame_solid_without")
    # 角を 10 mm 落とした立体は、角の材どうしが当たる。一覧から置かない線を選んでいくと組める
    d4 = api.call("doc.new", {"name": "Notched"})["doc"]
    api.call("sketch.new", {"doc": d4, "plane": {"plane": "Front"}})
    api.call(
        "sketch.add", {"doc": d4, "kind": "polyline", "points": [[0, 0], [600, 0], [600, 790], [590, 800], [0, 800]]}
    )
    api.call("sketch.end", {"doc": d4})
    api.call("feature.add", {"doc": d4, "type": "extrude", "sketch": "Sketch1", "distance": 400})
    api.call("feature.add", {"doc": d4, "type": "frame"})
    pg.goto(f"{api.url}?doc={d4}")
    pg.wait_for_function("() => window.__agentcad?.app.state")
    pg.locator("#tree >> text=Frame1").first.click()
    notched = lambda: api.call("frame.state", {"doc": d4, "id": "Frame1"})
    assert notched()["error"] and not notched()["members"]
    pg.wait_for_selector("[data-line]")
    time.sleep(0.6)  # 開いた直後の、視点の動きが終わるまで
    pg.hover("[data-line]")
    shot("ui_frame_trouble")
    near = lambda p: p[0] >= 590 and p[1] >= 790
    extra = [x["id"] for x in notched()["lines"] if all(near(p) for p in x["ends"])]
    assert len(extra) == 4  # 落とした角の斜めの辺 2 本と、奥行の辺 2 本
    for i, line in enumerate(extra[:3]):
        until(extra[: i + 1], lambda: notched()["without"], lambda line=line: pg.click(f"[data-line={line}]"))


def scenario_place(pg, api, shot):
    """配置（D162）: 床・台・壁に沿って置く、隣に付ける、矢印と輪、数値、つながった部品、固定、元に戻す。値は寸法から決まる。"""

    def box(name, size):
        did = api.call("doc.new", {"name": name})["doc"]
        api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
        api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], size[:2]]})
        api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": size[2]})
        return did

    a = api.call("asm.new", {"name": "Room"})["doc"]
    put = lambda part, at, fixed=False: api.call("asm.add", {"doc": a, "part": part, "position": at, "fixed": fixed})
    put(box("Floor", [4000, 100, 3000]), [0, -100, 0], True)
    put(box("Wall", [4000, 2400, 100]), [0, 0, -100], True)
    put(box("Table", [1200, 700, 800]), [2400, 0, 1503])
    put(box("Shelf", [600, 1800, 400]), [407, 0, 1511])
    put(box("Lamp", [200, 300, 200]), [1500, 0, 2500])
    pg.goto(f"{api.url}?doc={a}")
    pg.wait_for_function("() => window.__agentcad?.viewer.mesh")
    time.sleep(0.6)
    vb = pg.locator("#view").bounding_box()
    vec = lambda v: pg.evaluate(
        f"() => {{ const {{ viewer: v, asm }} = window.__agentcad, P = asm.placer; return {v}; }}"
    )

    def scr(p):
        x, y = vec(f"v.project({[float(c) for c in p]})")
        return vb["x"] + x, vb["y"] + y

    def drag(start, end, alt=False):
        (x0, y0), (x1, y1) = start, end
        pg.mouse.move(x0, y0)
        pg.mouse.down()
        time.sleep(0.15)
        if alt:
            pg.keyboard.down("Alt")
        for k in range(1, 7):
            pg.mouse.move(x0 + (x1 - x0) * k / 6, y0 + (y1 - y0) * k / 6)
            time.sleep(0.04)
        pg.mouse.up()
        if alt:
            pg.keyboard.up("Alt")
        time.sleep(0.4)

    def carry(face, to, **k):
        """部品の表の点 face をクリックして選び、ピボットの丸をつかんで、底の中心を to へ動かす。"""
        pg.mouse.click(*scr(face))
        time.sleep(0.25)
        drag(scr(vec("P.pivot")), scr(to), **k)

    where = lambda name: next(
        c for c in api.call("doc.state", {"doc": a, "mesh": False})["components"] if c["id"] == name
    )
    at = lambda name: where(name)["position"]
    close = lambda p, q, tol=1e-3: all(abs(x - y) < tol for x, y in zip(p, q, strict=True))
    cmd(pg, "#btn-place")
    time.sleep(0.2)
    assert "動かす部品をクリック" in pg.inner_text("#prop")
    # 床の上を動かす: 底の中心は 10 mm きざみ、高さは床（0）のまま
    carry([707, 1200, 1911], [1003, 0, 1207])
    p = at("Shelf<1>")
    assert p[1] == 0 and close([p[0] + 300, p[2] + 200], [1000, 1210], 10.01), p
    assert close([(v % 10 + 5) % 10 for v in (p[0] + 300, p[2] + 200)], [5, 5]), p
    # 壁へ: 背がぴったり付く。選んでいない部品は、表をつかんでそのまま動かせる
    pg.keyboard.press("Escape")
    (fx, fy), (bx, by), (tx, ty) = (
        scr([p[0] + 300, 1200, p[2] + 400]),
        scr([p[0] + 300, 0, p[2] + 200]),
        scr([900, 300, 0]),
    )
    drag((fx, fy), (fx + tx - bx, fy + ty - by))
    p = at("Shelf<1>")
    assert close(p[1:], [0, 0]), p
    # 机を、壁と棚の両方に付ける（棚の右の面は x = 1200）
    t = at("Table<1>")
    carry([t[0] + 600, 700, t[2] + 400], [p[0] + 600 + 600 + 30, 0, 400 + 25])
    assert close(at("Table<1>"), [p[0] + 600, 0, 0]), at("Table<1>")
    # ランプを机の上へ: 天板の高さ（700）に載る
    lamp = at("Lamp<1>")
    carry([lamp[0] + 100, 300, lamp[2] + 100], [1803, 700, 403])
    q = at("Lamp<1>")
    assert close([q[1]], [700]) and close([q[0] + 100, q[2] + 100], [1800, 400], 10.01), q
    # すき間: ランプの背から壁まで
    assert [
        round(g) for g in vec("P._gaps.filter((g) => g.to[2] < 1 && g.from[2] > g.to[2] + 1).map((g) => g.gap)")
    ] == [round(q[2])]
    shot("ui_place_table")
    # 矢印: その軸だけが変わる
    tip = lambda name: vec(f"P._handles().find((h) => h[0] === '{name}')[1]")
    ax = [(vb["x"] + x, vb["y"] + y) for x, y in tip("ax")]
    end = tuple(e + (e - s) * 0.5 for s, e in zip(*ax, strict=True))
    drag(ax[1], end)
    r = at("Lamp<1>")
    assert r[0] > q[0] + 50 and close(r[1:], q[1:], 1e-9) and close([(r[0] + 100) % 10 % 10], [0], 1e-6), (q, r)
    # 輪: 15° きざみ。底の中心は動かない
    center = lambda name: [
        sum(m * v for m, v in zip(row, (100, 0, 100, 1), strict=True))
        for row in (where(name)["matrix"][i : i + 4] for i in (0, 4, 8))
    ]
    before, ring = center("Lamp<1>"), tip("ry")
    px = [(vb["x"] + ring[i][0], vb["y"] + ring[i][1]) for i in (3, 9)]
    drag(*px)
    m = where("Lamp<1>")["matrix"]
    turn = math.degrees(math.atan2(m[2], m[0]))
    assert abs(turn) > 14 and close([turn / 15], [round(turn / 15)], 1e-6) and close(center("Lamp<1>"), before, 1e-6), (
        turn,
        before,
    )
    # 数値: ピボットの位置。R: 90°（底の中心のまわり）
    pg.fill("#place-x", "2000")
    pg.keyboard.press("Enter")
    time.sleep(0.4)
    assert close(center("Lamp<1>"), [2000, *before[1:]], 1e-6), center("Lamp<1>")
    pg.keyboard.press("r")
    time.sleep(0.4)
    m = where("Lamp<1>")["matrix"]
    assert close([math.degrees(math.atan2(m[2], m[0])) % 360], [(turn + 90) % 360], 1e-6)
    api.call("edit.undo", {"doc": a})  # 1 回の操作は、1 回で元に戻る
    m = where("Lamp<1>")["matrix"]
    assert close([math.degrees(math.atan2(m[2], m[0]))], [turn], 1e-6)
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    # 途中で Esc: 元の場所のまま
    x, y = scr([center("Lamp<1>")[0], 1000, center("Lamp<1>")[2]])
    pg.mouse.move(x, y)
    pg.mouse.down()
    time.sleep(0.15)
    pg.mouse.move(x + 80, y + 60, steps=5)
    time.sleep(0.1)
    shown = lambda: [float(pg.input_value(f"#place-{n}")) for n in "xyz"]
    api.call("asm.fix", {"doc": a, "comp": "Shelf<1>", "value": True})  # 別の窓での変更が届いても、つかんだまま
    time.sleep(1.3)
    assert vec("!!P.drag")
    assert close(shown(), vec("P.pivot")) and not close(shown(), center("Lamp<1>"), 1), shown()  # 位置の欄もついてくる
    pg.keyboard.press("Escape")
    pg.mouse.up()
    time.sleep(0.3)
    assert close(shown(), center("Lamp<1>")), shown()
    pg.wait_for_function("() => window.__agentcad.asm.comp('Shelf<1>').fixed", timeout=5000)  # 離したあとに届く
    api.call("asm.fix", {"doc": a, "comp": "Shelf<1>", "value": False})
    pg.wait_for_function("() => !window.__agentcad.asm.comp('Shelf<1>').fixed", timeout=5000)
    # 断面表示で壁を消していても、壁までのすき間は同じ
    gaps = "P._gaps.map((g) => Math.round(g.gap * 1000))"
    before = vec(gaps)
    vec("v.setSection({ normal: [0, 0, -1], offset: -1 })")
    vec("P._gaps = null")
    vec("v.redraw()")
    time.sleep(0.3)
    assert len(before) >= 1 and vec(gaps) == before, (before, vec(gaps))
    vec("v.setSection(null)")
    assert where("Lamp<1>")["matrix"] == m and vec("asm.comp('Lamp<1>').matrix") == m
    # ロックでつないだ机とランプは、いっしょに動く。固定した壁は動かない
    api.call("asm.mate", {"doc": a, "type": "lock", "a": ["Table<1>", ""], "b": ["Lamp<1>", ""]})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    t, c = at("Table<1>"), center("Lamp<1>")
    carry([t[0] + 100, 700, t[2] + 700], [2503, 0, 1604])
    t2, c2 = at("Table<1>"), center("Lamp<1>")
    assert t2 != t and close(
        [x - y for x, y in zip(t2, t, strict=True)], [x - y for x, y in zip(c2, c, strict=True)], 1e-6
    ), (t2, c2)
    assert "2 個がいっしょに動きます" in pg.inner_text("#prop")
    drag(scr([3500, 2000, 0]), scr([3500, 1000, 0]))
    assert at("Wall<1>") == [0, 0, -100] and "固定されています" in pg.inner_text("#prop")
    # 真上から見て壁の上を通っても、床の高さのまま（狭い所には載らない）
    view(pg, "top")
    time.sleep(0.5)
    p = at("Shelf<1>")
    carry([p[0] + 300, 1800, p[2] + 200], [2000, 2400, -40], alt=True)
    assert close([at("Shelf<1>")[1]], [0]) and at("Shelf<1>") != p, at("Shelf<1>")
    # 新しく置いた部品は、そのまま選ばれる。Esc で選択を外し、もう一度で終わる
    put(
        next(
            c["source"] for c in api.call("doc.state", {"doc": a, "mesh": False})["components"] if c["id"] == "Lamp<1>"
        ),
        [100, 0, 2500],
    )
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    assert vec("P.comp") == "Lamp<2>"
    pg.keyboard.press("Escape")
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    assert vec("P") is None and "合致が付きます" in pg.inner_text("#prop")


def scenario_sketch_ext(pg, api, shot):
    """ほかのスケッチの表示（使っていないスケッチ・選んだスケッチ）、3D でのクリック選択、点・線へのスナップ。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [40, 20]]})
    api.call("sketch.end", {"doc": did})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    view(pg, "front")
    time.sleep(0.4)
    pg.evaluate("() => window.__agentcad.viewer.fit()")
    time.sleep(0.3)
    vb = pg.locator("#view").bounding_box()

    def scr(p):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        return vb["x"] + sx, vb["y"] + sy

    assert pg.evaluate("() => window.__agentcad.app.state.sketches.map(s => s.shown)") == [True]
    x, y = scr([20, 20, 0])
    pg.mouse.move(x, y)
    time.sleep(0.2)
    pg.mouse.click(x, y)
    time.sleep(0.4)  # 上の辺をクリック
    assert pg.evaluate("() => window.__agentcad.app.selected") == "Sketch1"
    shot("ui_sketch_shown")
    # 新しいスケッチで、Sketch1 の角（点）から下の辺（線上）へ線を引く
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.5)
    pg.keyboard.press("l")
    time.sleep(0.2)
    for p in ([40, 20, 0], [10, 0, 0]):
        x, y = scr(p)
        pg.mouse.move(x, y)
        time.sleep(0.2)
        pg.mouse.click(x, y)
        time.sleep(0.5)
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    types = pg.evaluate("() => window.__agentcad.app.state.sketch.constraints.map(c => c.type)")
    assert "ext_point" in types and "ext_line" in types, types
    assert pg.evaluate("() => window.__agentcad.sketch.extHits.length") > 0  # 参照した後もほかのスケッチは見えている
    shot("ui_sketch_ext_snap")
    pg.keyboard.press("Control+Enter")
    time.sleep(0.4)
    # 押し出すと Sketch1 は使われて隠れる。ツリーで選ぶと表示される
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 5})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    sk = lambda: pg.evaluate("() => window.__agentcad.app.state.sketches.find(s => s.id === 'Sketch1')")
    assert not sk()["shown"]
    pg.click(row(pg, "Sketch1"))
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.visibleSketches().map(s => s.id)").count("Sketch1") == 1
    pg.click(row(pg, "Sketch1"), button="right")
    time.sleep(0.2)
    pg.click("#ctx-menu button:has-text('スケッチを表示')")
    time.sleep(0.4)
    assert sk()["shown"]


def scenario_model_refs(pg, api, shot):
    """モデルの円の中心・エッジの中点へのスナップ、推測線、モデルの角を相手にしたスマート寸法（D54）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [40, 20]]})
    api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[60, 10], [65, 10]]})
    api.call("sketch.end", {"doc": did})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 10})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.6)
    vb = pg.locator("#view").bounding_box()

    def scr(p):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        return vb["x"] + sx, vb["y"] + sy

    def click(p, wait=0.5):
        x, y = scr(p)
        pg.mouse.move(x - 3, y - 3)
        pg.mouse.move(x, y)
        time.sleep(0.2)
        pg.mouse.click(x, y)
        time.sleep(wait)

    pg.keyboard.press("l")
    time.sleep(0.2)
    x, y = scr([60, 10, 10])
    pg.mouse.move(x, y)
    time.sleep(0.3)
    assert "中心" in (pg.evaluate("() => window.__agentcad.sketch.hint") or "")
    click([60, 10, 10])  # 円柱の中心から
    click([20, 0, 10])  # 下のエッジの中点へ
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    st = pg.evaluate("() => window.__agentcad.app.state.sketch")
    srcs = sorted(c["source"].split("@")[-1] for c in st["constraints"] if c["type"] == "ext_point")
    assert srcs == ["center", "mid"], srcs
    shot("ui_model_snaps")
    # 推測線: 正対していれば、既存の点と縦に揃う
    pg.keyboard.press("p")
    time.sleep(0.2)
    x0, y0 = scr([40, 20, 10])
    x1, _ = scr([40, 40, 10])
    _, y1 = scr([40, 40, 10])
    pg.mouse.move(x0 + 3, y1)
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.sketch.infer.length") >= 1
    pg.mouse.click(x0 + 3, y1)
    time.sleep(0.5)
    pts = [e for e in pg.evaluate("() => window.__agentcad.app.state.sketch.entities") if e["type"] == "point"]
    assert any(abs(p["x"] - 40) < 1e-6 and abs(p["y"] - 40) < 1e-3 for p in pts), pts
    pg.keyboard.press("Escape")
    # スマート寸法: モデルの角（端点）と、置いた点 → 値 15
    cmd(pg, "#cmd button[data-tool=dim]")
    time.sleep(0.2)
    pid = next(p["id"] for p in pts if abs(p["y"] - 40) < 1e-3)
    click([40, 20, 10])  # モデルの角 → 参照の点ができる
    st = pg.evaluate("() => window.__agentcad.app.state.sketch")
    ref = [c for c in st["constraints"] if c["type"] == "ext_point" and c["source"].endswith("@vertex")]
    assert ref, st["constraints"]
    click([40, 40, 10])  # 置いた点
    x, y = scr([55, 30, 10])
    pg.mouse.move(x, y)
    time.sleep(0.2)
    pg.mouse.click(x, y)
    time.sleep(0.6)
    pg.keyboard.type("15")
    pg.keyboard.press("Enter")
    time.sleep(0.6)
    st = pg.evaluate("() => window.__agentcad.app.state.sketch")
    dims = [
        c
        for c in st["constraints"]
        if c.get("value") is not None and ref[0]["refs"][0] in c["refs"] and pid in c["refs"]
    ]
    assert dims and abs(dims[0]["value"] - 15) < 1e-9, st["constraints"]
    shot("ui_dim_to_model")
    pg.keyboard.press("Control+Enter")
    time.sleep(0.4)


def scenario_select_measure(pg, api, shot):
    """選択フィルタ・ループ選択・別の選択・計測・質量特性（D55）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [40, 20]]})
    api.call("sketch.end", {"doc": did})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 10})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    view(pg, "iso")
    time.sleep(0.4)
    pg.evaluate("() => window.__agentcad.viewer.fit()")
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()

    def scr(p):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        return vb["x"] + sx, vb["y"] + sy

    def click(p, **kw):
        x, y = scr(p)
        pg.mouse.move(x - 2, y - 2)
        pg.mouse.move(x, y)
        time.sleep(0.15)
        pg.mouse.click(x, y, **kw)
        time.sleep(0.35)

    # ループ選択: 前面（z=10）の上のエッジ → 右クリック → ループを選択 → 4 本
    x, y = scr([20, 20, 10])
    pg.mouse.move(x, y + 1)
    time.sleep(0.2)
    pg.mouse.click(x, y + 1, button="right")
    time.sleep(0.3)
    pg.click("#ctx-menu button:has-text('ループを選択')")
    time.sleep(0.3)
    n = pg.evaluate("() => window.__agentcad.app.selEdges.size")
    assert n == 4, n
    # 別の選択: 前面の中央 → 奥の面（背面）を選ぶ
    x, y = scr([20, 10, 10])
    pg.mouse.move(x, y)
    time.sleep(0.2)
    pg.mouse.click(x, y, button="right")
    time.sleep(0.3)
    pg.click("#ctx-menu button:has-text('別の選択')")
    time.sleep(0.3)
    items = pg.locator("#ctx-menu button").all_inner_texts()
    assert len(items) >= 2 and "end" in items[0] and "start" in items[1], items
    pg.click("#ctx-menu button >> nth=1")
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.app.pickedName").endswith("start")
    # 選択フィルタ: 面だけ → エッジの近くをクリックしても面
    pg.click("#btn-filter")
    pg.click("#filter-menu [data-filter=face]")
    time.sleep(0.2)
    click([20, 20, 10])
    assert pg.evaluate("() => window.__agentcad.app.selEdges.size") == 0
    pg.click("#btn-filter")
    pg.click("#filter-menu [data-filter=all]")
    time.sleep(0.2)
    # 計測: 頂点 2 つ → 距離。平行なエッジ 2 本 → 距離
    cmd(pg, "#btn-measure")
    time.sleep(0.2)
    click([0, 20, 10])
    click([40, 0, 10])
    rows = pg.locator("#measure-table tr").all_inner_texts()
    assert any("44.721" in r for r in rows), rows
    shot("ui_measure")
    pg.mouse.click(vb["x"] + 15, vb["y"] + vb["height"] - 15)
    time.sleep(0.3)  # 何もない所 → 選び直し
    click([20, 20, 10])
    click([20, 0, 10])
    rows = pg.locator("#measure-table tr").all_inner_texts()
    assert any("平行な線の距離" in r and "20" in r for r in rows), rows
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    assert pg.locator("#float-panel").is_hidden()
    cmd(pg, "#btn-massprops")
    time.sleep(0.3)
    rows = pg.locator("#mass-table tr").all_inner_texts()
    assert any("8000" in r for r in rows) and any("(20, 10, 5)" in r for r in rows), rows
    shot("ui_massprops")


def scenario_button_first(pg, api, shot):
    """ボタンを先に押して、あとから対象を選ぶ（D87）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    tree = lambda: [t["id"] for t in api.call("doc.state", {"doc": did, "mesh": False})["tree"]]
    edges = lambda f: api.call("feature.params", {"doc": did, "id": f})["options"]["edges"]
    vb = pg.locator("#view").bounding_box()

    def at(p):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.15)
        pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.5)

    # 押し出し → 平面 → スケッチを描く → スケッチ終了 → 押し出しができる
    cmd(pg, "#btn-extrude")
    assert "使うスケッチを選んで" in pg.inner_text("#prop")
    shot("ui_button_first")
    pg.click('#tree li.plane[data-plane*="Front"]')
    pg.wait_for_function("() => window.__agentcad.app.state.sketch")
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [80, 50]]})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    pg.click("#btn-sketch-end")
    pg.wait_for_selector("#btn-confirm")
    assert tree() == ["Sketch1", "Extrude1"]
    assert pg.locator("#tree li.item[data-id=Sketch1]").count() == 0  # 使ったスケッチは、すぐ折りたたむ
    pg.keyboard.press("Enter")
    time.sleep(0.4)
    # 押し出しを作ったあと、もう一度: 今度はツリーのスケッチを選ぶ。選べないものは断って待ち続ける。Esc でやめる
    cmd(pg, "#btn-cut")
    pg.click("#tree li.item[data-id=Extrude1]")
    assert pg.evaluate("() => window.__agentcad.app.command.label") == "カット"
    pg.keyboard.press("Escape")
    assert pg.evaluate("() => window.__agentcad.app.command") is None
    cmd(pg, "#btn-cut")
    pg.click(row(pg, "Sketch1"))
    pg.wait_for_selector("#btn-confirm")
    assert tree() == ["Sketch1", "Extrude1", "Extrude2"]
    pg.keyboard.press("Escape")
    time.sleep(0.4)
    assert tree() == ["Sketch1", "Extrude1"]
    # フィレット: 何も選ばずに押す → エッジ・面を足す / 外す → ✓
    view(pg, "iso")
    time.sleep(0.4)
    pg.evaluate("() => window.__agentcad.viewer.setSelected(-1)")
    cmd(pg, "#btn-fillet")
    pg.wait_for_selector("#btn-confirm")
    time.sleep(0.4)
    assert edges("Fillet1") == []
    pg.click("#btn-confirm")  # 空のままでは確定しない
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.app.pending") == "Fillet1"
    at([40, 50, 5])  # 上の面 = まわりのエッジ 4 本
    assert len(edges("Fillet1")) == 4, edges("Fillet1")
    shot("ui_fillet_pick")
    assert pg.evaluate("() => window.__agentcad.app.selEdges.size") == 4
    at([40, 50, 5])  # もう一度 → 全部外れる
    assert edges("Fillet1") == []
    at([40, 50, 5])
    pg.click("#btn-confirm")
    time.sleep(0.5)
    assert pg.evaluate("() => [window.__agentcad.app.pickFor, window.__agentcad.app.pending]") == [None, None]
    assert tree()[-1] == "Fillet1" and len(edges("Fillet1")) == 4
    # 選んでいる途中の Esc は、作るのをやめる
    cmd(pg, "#btn-chamfer")
    pg.wait_for_selector("#btn-confirm")
    time.sleep(0.3)
    pg.keyboard.press("Escape")
    time.sleep(0.5)
    assert "Chamfer1" not in tree()
    # パターン: ツリーで元を選ぶ
    cmd(pg, "#btn-lpattern")
    pg.click("#tree li.item[data-id=Extrude1]")
    pg.wait_for_selector("#btn-confirm")
    assert any(t.startswith("LPattern") for t in tree()), tree()
    pg.keyboard.press("Escape")
    time.sleep(0.4)


def scenario_feature_dims(pg, api, shot):
    """フィーチャーの寸法を 3D に出して、ダブルクリックで直す（D88）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    st = api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [60, 40]]})
    line = next(e["id"] for e in st["sketch"]["entities"] if e["type"] == "line")
    dim = api.call("sketch.dimension", {"doc": did, "refs": [line]})["created"][0]
    api.call("sketch.end", {"doc": did})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 20})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    view(pg, "iso")
    time.sleep(0.5)
    vb = pg.locator("#view").bounding_box()
    labels = lambda: pg.evaluate("() => window.__agentcad.dims().map((h) => [h.owner, h.dim.key, ...h.center])")
    value = lambda f, k: next(
        q["value"] for q in api.call("feature.params", {"doc": did, "id": f})["params"] if q["key"] == k
    )

    def edit(key, text):
        x, y = next(h[2:] for h in labels() if h[1] == key)
        pg.mouse.move(vb["x"] + x, vb["y"] + y)
        pg.mouse.dblclick(vb["x"] + x, vb["y"] + y)
        pg.wait_for_selector(".dim-editor")
        pg.keyboard.type(text)
        pg.keyboard.press("Enter")
        time.sleep(0.6)

    assert labels() == []
    sx, sy = pg.evaluate("() => window.__agentcad.viewer.project([30, 20, 20])")
    pg.mouse.dblclick(vb["x"] + sx, vb["y"] + sy)  # 面 → それを作った押し出しと、そのスケッチの寸法
    time.sleep(0.5)
    assert sorted(h[:2] for h in labels()) == sorted([["Extrude1", "distance"], ["Sketch1", dim]])
    shot("ui_feature_dims")
    edit("distance", "35")
    assert value("Extrude1", "distance") == 35
    edit(dim, "=30*3")
    assert abs(value("Sketch1", dim) - 90) < 1e-6
    assert len(labels()) == 2  # 直しても出したまま
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    assert labels() == []
    pg.dblclick("#tree li.item[data-id=Extrude1]")  # ツリーからも
    time.sleep(0.4)
    assert len(labels()) == 2
    pg.mouse.click(vb["x"] + 15, vb["y"] + 80)  # 何もない所 → 消える
    time.sleep(0.2)
    assert labels() == []


def scenario_hole(pg, api, shot):
    """穴ウィザード（D57）: 面を選ぶ → 穴ウィザード → 点を 2 つ → スケッチ終了 → 穴の設定（種類・サイズ）→ ✓。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[0, 0], [60, 40]]})
    api.call("sketch.end", {"doc": did})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 10})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    view(pg, "front")
    time.sleep(0.4)
    pg.evaluate("() => window.__agentcad.viewer.fit()")
    time.sleep(0.3)
    vb = pg.locator("#view").bounding_box()

    def click(p):
        sx, sy = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        pg.mouse.move(vb["x"] + sx - 2, vb["y"] + sy - 2)
        pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.15)
        pg.mouse.click(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.4)

    cmd(pg, "#btn-hole")
    time.sleep(0.3)
    assert not pg.evaluate("() => window.__agentcad.app.state.sketch")  # 面を選ぶのを待つ
    assert "穴を開ける面" in pg.inner_text("#prop")
    pg.keyboard.press("Escape")
    assert pg.evaluate("() => window.__agentcad.app.command") is None
    click([30, 20, 10])  # 前面を選ぶ
    assert pg.evaluate("() => window.__agentcad.app.pickedName") == "Extrude1/end"
    cmd(pg, "#btn-hole")
    time.sleep(0.5)
    assert pg.evaluate("() => window.__agentcad.sketch.tool") == "point"
    click([15, 20, 10])
    click([45, 20, 10])
    pg.click("#btn-sketch-end")
    time.sleep(1.0)
    st = pg.evaluate("() => window.__agentcad.app.state")
    hole = next(t for t in st["tree"] if t["type"] == "hole")
    assert pg.evaluate("() => window.__agentcad.app.pending") == hole["id"]
    assert pg.locator("#prop select[data-opt=kind]").count() == 1
    pg.select_option("#prop select[data-opt=size]", "M10")
    time.sleep(0.5)
    p = api.call("feature.params", {"doc": did, "id": hole["id"]})
    assert {x["key"]: x["value"] for x in p["params"]}["cbore_diameter"] == 17.5
    assert hole["state"] == "ok", hole
    volume = api.call("doc.state", {"doc": did, "mesh": False, "volume": True})["volume"]
    assert abs(volume - (60 * 40 * 10 - 2 * math.pi * 8.75**2 * 10)) < 1e-6, volume  # ザグリが板を抜ける
    shot("ui_hole")
    pg.keyboard.press("Enter")
    time.sleep(0.3)


def scenario_shapes(pg, api, shot):
    """スプライン・楕円・文字の作図（D104・D105）と、ロフト・リブ・抜き勾配のボタン（D106〜D108）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[-60, -40], [60, 40]]})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    pg.evaluate("""() => { const v = window.__agentcad.viewer;
        v.target = [0, 0, 0]; v.dist = 55 / Math.tan(v.fovy / 2); v.redraw(); }""")
    time.sleep(0.2)
    vb = pg.locator("#view").bounding_box()
    entities = lambda kind: [e for e in api.sketch_state(did)["entities"] if e["type"] == kind]

    def at(u, v, count=1):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        pg.mouse.move(vb["x"] + sx, vb["y"] + sy)
        time.sleep(0.05)
        pg.mouse.click(vb["x"] + sx, vb["y"] + sy, click_count=count)
        time.sleep(0.2)

    # スプライン: 点を順にクリックし、ダブルクリックで終える
    cmd(pg, "#cmd [data-tool=spline]")
    for u, v in [(-50, 25), (-35, 32), (-20, 22)]:
        at(u, v)
    pg.mouse.move(*[vb[k] + d for k, d in zip("xy", pg.evaluate("() => window.__agentcad.sketch.s(-5, 33)"))])
    time.sleep(0.2)
    shot("ui_spline_preview")
    at(-5, 33, 2)
    (open_one,) = entities("spline")
    assert len(open_one["points"]) == 4 and not open_one["closed"], open_one
    # 最初の点をクリックすると閉じる
    for u, v in [(15, 15), (30, 32), (45, 15), (30, 8), (15, 15)]:
        at(u, v)
    closed = entities("spline")[1]
    assert len(closed["points"]) == 4 and closed["closed"], closed
    # 楕円
    cmd(pg, "#cmd [data-tool=ellipse]")
    for u, v in [(35, -20), (52, -20), (35, -12)]:
        at(u, v)
    assert len(entities("ellipse")) == 1
    # 文字: 置いて打つ → 右のパネルで高さを変える → ダブルクリックで中身を変える
    cmd(pg, "#cmd [data-tool=text]")
    at(-50, -25)
    pg.keyboard.type("Agent")
    pg.keyboard.press("Enter")
    pg.wait_for_selector("#text-height")
    pg.fill("#text-height", "14")
    pg.press("#text-height", "Enter")
    time.sleep(0.4)
    (text,) = entities("text")
    assert (text["text"], text["height"]) == ("Agent", 14.0), text
    pg.wait_for_function("() => document.querySelectorAll('#text-font option').length > 1")
    shot("ui_shapes_sketch")
    # 輪郭の点のうち、文字の基準の点から離れたもの（書体によっては始点が基準の点に重なり、点のほうが選ばれる）
    u, v = pg.evaluate("""() => { const k = window.__agentcad.sketch, e = k.sk.entities.find((x) => x.type === 'text');
        const at = k.P(e.at), far = (q) => Math.hypot(q[0] - at[0], q[1] - at[1]);
        return e.paths[0].reduce((a, b) => (far(b) > far(a) ? b : a)); }""")
    at(u, v, 2)
    pg.wait_for_selector("textarea.dim-editor")
    pg.keyboard.type("CAD")
    pg.keyboard.press("Enter")
    time.sleep(0.4)
    assert entities("text")[0]["text"] == "CAD"
    # 選ぶ・パターンの下描き・寸法の断り
    cmd(pg, "#btn-smartdim")
    at(-35, 32 - 0.01)
    pg.keyboard.press("Escape")
    pg.keyboard.press("Escape")
    api.call("sketch.end", {"doc": did})

    # ロフト: 使っていないスケッチを順につなぐ。右のパネルで並べ替える・外す・足す
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    options = lambda f: api.call("feature.params", {"doc": did, "id": f})["options"]
    sections = lambda: options("Loft1")["sections"]
    for z, r in ((0, 20), (30, 8)):
        api.call("feature.add", {"doc": did, "type": "plane", "base": {"plane": "Front"}, "offset": z or 1})
        plane = "Plane1" if z == 0 else "Plane2"
        api.call("sketch.new", {"doc": did, "plane": {"feature": plane}})
        api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[0, 0], [r, 0]]})
        api.call("sketch.end", {"doc": did})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    cmd(pg, "#btn-loft")
    pg.wait_for_selector("#btn-confirm")
    assert sections() == ["Sketch1", "Sketch2"]
    pg.click("#prop li[data-section=Sketch2] button[title=前へ]")
    time.sleep(0.4)
    assert sections() == ["Sketch2", "Sketch1"]
    pg.click("#prop li[data-section=Sketch2] button[title=外す]")
    time.sleep(0.4)
    pg.select_option("#prop select[data-opt=sections]", "Sketch2")
    time.sleep(0.4)
    assert sections() == ["Sketch1", "Sketch2"]
    volume = api.call("doc.state", {"doc": did, "mesh": False, "volume": True})["volume"]
    assert abs(volume - 29 / 3 * math.pi * (20**2 + 20 * 8 + 8**2)) < 1e-6, volume  # 高さ 1 〜 30 の円すい台
    shot("ui_loft")
    pg.keyboard.press("Escape")
    time.sleep(0.4)

    # 抜き勾配: 面を選んでから確定する。リブ: 線のスケッチから
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 20})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    cmd(pg, "#btn-draft")
    pg.wait_for_selector("#btn-confirm")
    time.sleep(0.3)
    pg.click("#btn-confirm")
    time.sleep(0.3)
    assert "面を選んで" in pg.inner_text("#toast") and options("Draft1")["faces"] == []
    shot("ui_draft")
    pg.click("#btn-cancel")
    time.sleep(0.4)
    pg.click(row(pg, "Sketch2"))
    time.sleep(0.3)
    cmd(pg, "#btn-rib")
    pg.wait_for_selector("#btn-confirm")
    assert pg.evaluate("() => window.__agentcad.app.pending") == "Rib1"
    pg.keyboard.press("Escape")
    time.sleep(0.4)


def scenario_thin_triangles(pg, api, shot):
    """平らな面は、細い三角形に分かれていても一様な色になる（三角形の外へ延ばした法線で、暗く塗らない）。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    outline = [[1, 2], [14.99, 0.9], [15.01, 0.9], [29, 2], [28, 19], [2, 19]]  # 下に 0.02 mm の短い辺
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
    api.call("sketch.add", {"doc": did, "kind": "polyline", "points": outline, "closed": True})
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 12})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    view(pg, "iso")
    time.sleep(0.4)
    for ortho in (True, False):
        colors = pg.evaluate(
            """(ortho) => { const v = window.__agentcad.viewer, gl = v.gl, before = v.ortho;
            v.ortho = ortho; v._draw();
            const seen = new Set(), px = new Uint8Array(4), dpr = window.devicePixelRatio || 1;
            for (let x = 4; x <= 26; x += 0.05) for (let y = 4; y <= 17; y += 0.5) {      // 前の面（z = 12）の内側
                const [sx, sy] = v.project([x, y, 12]);
                gl.readPixels(Math.round(sx * dpr), Math.round(v.cam.h - sy * dpr), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
                seen.add(px.join());
            }
            v.ortho = before; v.redraw(); return [...seen]; }""",
            ortho,
        )
        assert len(colors) == 1, (ortho, colors)
    shot("ui_thin_triangles")


def scenario_sweep(pg, api, shot):
    """スイープ（D58）: 断面のスケッチを選んで「スイープ」→ 経路は自動で選ばれ、右のパネルで断面・経路・操作を選べる。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.4)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Top"}})
    api.call("sketch.add", {"doc": did, "kind": "line", "points": [[0, 0], [20, 0]]})
    api.call("sketch.end", {"doc": did})
    api.call("sketch.new", {"doc": did, "plane": {"plane": "Right"}})
    api.call("sketch.add", {"doc": did, "kind": "circle", "points": [[0, 0], [2, 0]]})
    api.call("sketch.end", {"doc": did})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    pg.click(row(pg, "Sketch2"))
    time.sleep(0.3)
    cmd(pg, "#btn-sweep")
    time.sleep(0.8)
    sw = pg.evaluate("() => window.__agentcad.app.pending")
    assert sw and sw.startswith("Sweep"), sw
    assert pg.locator("#prop select[data-opt=path]").input_value() == "Sketch1"
    assert pg.locator("#prop select[data-opt=profile]").input_value() == "Sketch2"
    assert pg.locator("#prop select[data-opt=op] option").count() == 4  # 追加・カット・共通部分・新しいボディ
    volume = api.call("doc.state", {"doc": did, "mesh": False, "volume": True})["volume"]
    assert abs(volume - math.pi * 4 * 20) < 1e-6, volume
    shot("ui_sweep")
    pg.keyboard.press("Enter")
    time.sleep(0.3)


def scenario_drawing(pg, api, shot):
    """図面（D60）: 新規 → 図面（標準 3 面図）、縮尺、ビューの移動、等角投影図・投影図の追加、スマート寸法、隠線、PDF / DXF。"""
    import os
    import tempfile

    pg.click("#btn-new-menu")
    pg.click("#btn-new")
    time.sleep(0.6)  # デモ部品
    part = pg.evaluate("() => window.__agentcad.app.doc")
    pg.click("#btn-new-menu")
    pg.click("#btn-newdrw")
    time.sleep(1.0)
    S = lambda: pg.evaluate("() => window.__agentcad.app.state")
    st = S()
    drw = st["doc"]
    assert st["kind"] == "drawing" and [v["label"] for v in st["views"]] == ["正面図", "平面図", "右側面図"]
    assert pg.locator("#sheet").is_visible() and pg.locator("#cm-tabs [data-tab=drawing]").is_visible()
    assert not pg.locator("#hud").is_visible() and "シート" in pg.inner_text("#drw-tree")
    # 全体を見せている間は、画面の大きさが変わっても用紙の全体が入る。拡大していたら、その拡大率のまま
    scale = lambda: pg.evaluate("() => window.__agentcad.drawing.scale")
    size, whole = pg.viewport_size, scale()
    pg.set_viewport_size({"width": 1000, "height": size["height"]})
    pg.wait_for_function("(k) => window.__agentcad.drawing.scale < k", arg=whole)
    left, right = pg.evaluate(
        "() => { const d = window.__agentcad.drawing; return [d.S(0, 0)[0], d.w - d.S(d.st.sheet.width, 0)[0]]; }"
    )
    assert left >= 0 and right >= 0, (left, right)
    pg.locator("#sheet").hover()
    pg.mouse.wheel(0, -300)
    time.sleep(0.2)
    zoomed = scale()
    pg.set_viewport_size(size)
    time.sleep(0.4)
    assert scale() == zoomed
    pg.click("#btn-drw-fit")
    assert scale() == whole
    vb = pg.locator("#sheet").bounding_box()

    def scr(x, y):
        sx, sy = pg.evaluate(f"() => window.__agentcad.drawing.S({x}, {y})")
        return vb["x"] + sx, vb["y"] + sy

    def click(x, y, wait=0.5):
        sx, sy = scr(x, y)
        pg.mouse.move(sx - 2, sy - 2)
        pg.mouse.move(sx, sy)
        time.sleep(0.1)
        pg.mouse.click(sx, sy)
        time.sleep(wait)

    # 縮尺を 1:1 → 1:2（右のパネル）
    assert st["sheet"]["scale_text"] == "1:1"
    pg.select_option("#drw-scale", "1:2")
    time.sleep(0.6)
    st = S()
    f = st["views"][0]
    assert st["sheet"]["scale_text"] == "1:2" and abs((f["bbox"][2] - f["bbox"][0]) - 50) < 1e-6
    # 正面図をドラッグ → 平面図・右側面図がそろったままついてくる
    cx, cy = f["x"] + 25, f["y"] + 15
    a, b = scr(cx, cy), scr(cx - 30, cy - 20)
    pg.mouse.move(*a)
    pg.mouse.down()
    pg.mouse.move((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
    pg.mouse.move(*b)
    pg.mouse.up()
    time.sleep(0.6)
    st = S()
    f2, t2, r2 = st["views"]
    assert abs(f2["x"] - (f["x"] - 30)) < 0.5 and abs(t2["x"] - f2["x"]) < 1e-6 and abs(r2["y"] - f2["y"]) < 1e-6
    assert pg.evaluate("() => window.__agentcad.drawing.sel") == f2["id"] and "ビュー" in pg.inner_text("#prop-title")
    # 等角投影図を置く
    cmd(pg, "#btn-drw-view")
    pg.click("#drw-view-menu [data-orient=iso]")
    time.sleep(0.2)
    click(330, 210, 0.8)
    st = S()
    assert [v["label"] for v in st["views"]][-1] == "等角投影図"
    # 投影図: 右側面図を選んで、その右に（= 背面図）
    click(r2["x"] + (r2["bbox"][0] + r2["bbox"][2]) / 2, r2["y"] + 15)
    cmd(pg, "#btn-drw-proj")
    time.sleep(0.2)
    click(r2["x"] + r2["bbox"][2] + 45, r2["y"] + 10, 0.8)
    st = S()
    back = st["views"][-1]
    assert back["label"] == "背面図" and back["parent"] == r2["id"] and abs(back["y"] - r2["y"]) < 1e-6
    # スマート寸法: 正面図の下の辺（直線）→ 下に置く = 100。円 → 直径 30
    f = st["views"][0]
    cmd(pg, "#btn-drw-dim")
    time.sleep(0.2)
    click(f["x"] + 15, f["y"])
    click(f["x"] + 25, f["y"] - 12, 0.8)
    circ = next(e for e in f["edges"] if e["kind"] == "circle")
    click(f["x"] + circ["c"][0] + circ["r"], f["y"] + circ["c"][1])
    click(f["x"] + circ["c"][0] + 22, f["y"] + circ["c"][1] + 16, 0.8)
    # 2 点（端点どうし）: 左下と左上 → 左に置く = 60
    click(f["x"], f["y"])
    click(f["x"], f["y"] + 30)
    click(f["x"] - 12, f["y"] + 15, 0.8)
    st = S()
    assert [d["text"] for d in st["dims"]] == ["100", "Ø30", "60"], [d["text"] for d in st["dims"]]
    pg.keyboard.press("Escape")
    time.sleep(0.2)
    assert pg.evaluate("() => window.__agentcad.drawing.tool") == "select"
    # 注記（D73）: ボタン → 位置をクリック → 文字を入れる → 一覧に「注記 …」、右のパネルで文字を変える、Delete で消す
    cmd(pg, "#btn-drw-note")
    time.sleep(0.2)
    click(f["x"] + 30, f["y"] + 45, 0.3)
    box = pg.locator(".modal input")
    box.wait_for(timeout=5000)
    box.fill("リビング")
    box.press("Enter")
    time.sleep(0.6)
    note = next(d for d in S()["dims"] if d["kind"] == "note")
    assert note["text"] == "リビング" and "注記 リビング" in pg.inner_text("#drw-tree")
    pg.fill("#drw-note-text", "LDK")
    pg.press("#drw-note-text", "Enter")
    time.sleep(0.5)
    assert next(d for d in S()["dims"] if d["kind"] == "note")["text"] == "LDK"
    pg.keyboard.press("Escape")
    time.sleep(0.1)
    pg.keyboard.press("Delete")
    time.sleep(0.5)
    assert not any(d["kind"] == "note" for d in S()["dims"])
    # 寸法を選んで Delete、Ctrl+Z で戻す
    d0 = st["dims"][2]
    click(d0["x"] + (d0["box"][0] + d0["box"][2]) / 2, d0["y"] + (d0["box"][1] + d0["box"][3]) / 2)
    assert pg.evaluate("() => window.__agentcad.drawing.sel") == d0["id"]
    pg.keyboard.press("Delete")
    time.sleep(0.5)
    assert len(S()["dims"]) == 2
    pg.keyboard.press("Control+z")
    time.sleep(0.5)
    assert len(S()["dims"]) == 3
    # 断面図（D92）: 正面図の円の中心を通る縦の切断線 → 右に置く。詳細図: 円の所を囲む
    before = [v["id"] for v in S()["views"]]
    cx, cy = f["x"] + circ["c"][0], f["y"]
    cmd(pg, "#btn-drw-section")
    time.sleep(0.2)
    click(cx, cy - 6, 0.2)
    click(cx + 1, cy + 36, 0.2)
    click(f["x"] + 90, cy + 15, 0.8)
    sec = next(v for v in S()["views"] if v["id"] not in before)
    assert sec["label"] == "断面 A-A" and sec["side"] == "right" and abs(sec["y"] - f["y"]) < 1e-6
    layers = {i["layer"]: i for i in sec["items"] if i["k"] == "lines" and i["segs"]}
    assert layers["hatch"] and layers["section"] and "断面 A-A" in pg.inner_text("#drw-tree")
    pg.fill("#drw-cut-hatch", "0")
    pg.press("#drw-cut-hatch", "Enter")
    time.sleep(0.5)
    assert not any(i["layer"] == "hatch" for v in S()["views"] for i in v["items"])
    pg.keyboard.press("Control+z")
    time.sleep(0.5)
    cmd(pg, "#btn-drw-detail")
    time.sleep(0.2)
    click(cx, cy + circ["c"][1], 0.2)
    click(cx + circ["r"] + 3, cy + circ["c"][1], 0.2)
    click(70, 60, 0.8)
    det = S()["views"][-1]
    assert det["label"] == "詳細 B" and det["scale_text"] == "1:1" and abs(det["detail"]["r"] - (circ["r"] + 3) * 2) < 2
    shot("ui_drawing_section")
    pg.keyboard.press("Escape")
    # 隠線（背面図）と、モデルの変更への追従（幅 100 → 120）
    pg.click(f"#drw-tree li[data-id={back['id']}]")
    time.sleep(0.2)
    pg.check("#drw-view-hidden")
    time.sleep(0.6)
    assert next(v for v in S()["views"] if v["id"] == back["id"])["hidden"]
    api.call("variable.set", {"doc": part, "name": "width", "expr": "120"})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.6)
    assert S()["dims"][0]["text"] == "120"
    shot("ui_drawing")
    # 書き出し（ファイルダイアログが無い環境: パスの入力欄）
    out = tempfile.mkdtemp()
    for btn, name, head in (
        ("#btn-drw-pdf", "d.pdf", b"%PDF"),
        ("#btn-drw-dxf", "d.dxf", b"0\nSECTION"),
        ("#btn-drw-dxf-real", "r.dxf", b"0\nSECTION"),
    ):
        cmd(pg, btn)
        time.sleep(0.4)
        pg.fill(".modal input", os.path.join(out, name))
        pg.keyboard.press("Enter")
        time.sleep(0.8)
        assert open(os.path.join(out, name), "rb").read().startswith(head), name
    # パートへ戻ると 3D の画面に戻る
    pg.select_option("#doc-select", part)
    time.sleep(0.6)
    assert not pg.locator("#sheet").is_visible() and pg.locator("#hud").is_visible()
    pg.select_option("#doc-select", drw)
    time.sleep(0.6)
    assert pg.locator("#sheet").is_visible() and len(S()["views"]) == 7
    pg.select_option("#doc-select", part)
    time.sleep(0.5)  # 次の確認はパートから始める


def scenario_drafting(pg, api, shot):
    """用紙に直接描く 2 次元図面（D115）: 白紙の図面、線・円・寸法・トリム・ハッチング・注記・線の種類、PDF、タブの切り替え。"""
    import tempfile

    pg.click("#btn-new-menu")
    pg.click("#btn-newblank")
    time.sleep(0.6)
    S = lambda: pg.evaluate("() => window.__agentcad.app.state")
    st = S()
    assert st["kind"] == "drawing" and not st["views"] and not st["model"]["doc"]
    assert pg.locator("#cm-tabs [data-tab=draft]").get_attribute("class").count("on") and pg.is_visible(
        "#btn-draft-note"
    )
    assert not pg.is_visible("#btn-sketch") and pg.is_visible("#draft-style") and pg.is_visible("#drw-number")
    vb = pg.locator("#sheet").bounding_box()

    def at(u, v):
        sx, sy = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + sx, vb["y"] + sy

    def click(u, v, wait=0.35):
        x, y = at(u, v)
        pg.mouse.move(x - 2, y - 2)
        pg.mouse.move(x, y)
        time.sleep(0.08)
        pg.mouse.click(x, y)
        time.sleep(wait)

    def value(text):
        pg.wait_for_selector(".dim-editor")
        ed = pg.locator(".dim-editor")
        if text is None:
            ed.press("Escape")
        else:
            ed.fill(text)
            ed.press("Enter")
        time.sleep(0.4)

    ents = lambda t: [e for e in S()["sketch"]["entities"] if e["type"] == t]
    dims = lambda: [c for c in S()["sketch"]["constraints"] if c.get("look")]
    # 板の外形と穴
    pg.keyboard.press("r")
    click(-80, -30)
    click(21, 32)
    pg.keyboard.press("c")
    click(-30, 0)
    click(-18, 0)
    assert len(ents("line")) == 4 and len(ents("circle")) == 1, ents("line")
    # 寸法: 幅（下の辺）・高さ（左の辺）・直径
    pg.keyboard.press("d")
    click(-50, -30)
    click(-30, -45)
    value("100")
    pts = {e["id"]: e for e in ents("point")}
    xs = [pts[e[k]]["x"] for e in ents("line") for k in ("p1", "p2")]
    assert abs(max(xs) - min(xs) - 100) < 1e-6, xs
    circ = ents("circle")[0]
    c = pts[circ["center"]]
    click(c["x"] + circ["radius"] * 0.6, c["y"] + circ["radius"] * 0.8)
    click(c["x"] + 30, c["y"] + 45)
    value("20")
    assert abs(ents("circle")[0]["radius"] - 10) < 1e-6 and len(dims()) == 2
    pg.keyboard.press("Escape")
    pg.keyboard.press("Escape")
    # 右のパネル: 寸法の前後の文字と公差
    width = dims()[0]
    box = width["look"]["box"] if "box" in width["look"] else None
    pg.evaluate("id => { const s = window.__agentcad.sketch; s.sel = new Set([id]); s._selChanged(); }", width["id"])
    time.sleep(0.2)
    pg.fill("#dim-tolerance", "±0.1")
    pg.press("#dim-tolerance", "Enter")
    time.sleep(0.4)
    pg.fill("#dim-prefix", "2×")
    pg.press("#dim-prefix", "Enter")
    time.sleep(0.4)
    assert dims()[0]["mark"]["tolerance"] == [0.1, -0.1] and dims()[0]["mark"]["prefix"] == "2×", (dims()[0], box)
    pg.keyboard.press("Escape")
    # 線の種類を変えてから描く → 中心線
    pg.select_option("#draft-style", "center")
    pg.keyboard.press("l")
    click(40, 40)
    click(40, -40)
    pg.keyboard.press("Escape")
    pg.keyboard.press("Escape")
    assert ents("line")[-1]["style"] == "center", ents("line")[-1]
    # 選んだ線の種類を変える
    click(40, 10)
    pg.select_option("#draft-style", "phantom")
    time.sleep(0.4)
    assert ents("line")[-1]["style"] == "phantom"
    pg.keyboard.press("Escape")
    # ハッチング: 板の内側（穴は抜ける）
    cmd(pg, "#cmd [data-tool=hatch]")
    click(-60, 20)
    h = S()["sketch"]["hatches"]
    assert len(h) == 1 and h[0]["segs"], h
    pg.keyboard.press("Escape")
    # 引出線の注記・用紙の注記
    for btn, clicks, text in (("leader", [(-30, 10), (10, 60)], "キー溝"), ("note", [(60, 60)], "指示なき角部は C0.5")):
        cmd(pg, f"#btn-draft-{btn}")
        for q in clicks:
            click(*q)
        pg.fill(".modal input", text)
        pg.keyboard.press("Enter")
        time.sleep(0.5)
        pg.keyboard.press("Escape")
        pg.keyboard.press("Escape")
    notes = S()["dims"]
    assert [n["text"] for n in notes] == ["キー溝", "指示なき角部は C0.5"] and notes[0]["leader"], notes
    shot("ui_drafting")
    # 表題欄・縮尺（描いた形は実寸のまま、用紙の上で半分になる）
    pg.fill("#drw-number", "AC-001")
    pg.press("#drw-number", "Enter")
    time.sleep(0.4)
    pg.select_option("#drw-scale", "1:2")
    time.sleep(0.5)
    st = S()
    assert st["draft"]["k"] == 0.5 and st["sheet"]["block"]["number"] == "AC-001" and dims()[0]["value"] == 100
    pg.keyboard.press("Control+z")
    time.sleep(0.4)
    # 円の線をドラッグ（直径の寸法があるので、大きさは変わらず動く）
    q = {e["id"]: e for e in ents("point")}[ents("circle")[0]["center"]]
    a, b = at(q["x"], q["y"]), at(q["x"] - 10, q["y"] + 5)
    pg.mouse.move(*a)
    pg.mouse.down()
    pg.mouse.move(*b, steps=6)
    pg.mouse.up()
    time.sleep(0.5)
    q2 = {e["id"]: e for e in ents("point")}[ents("circle")[0]["center"]]
    assert abs(q2["x"] - q["x"] + 10) < 1 and abs(ents("circle")[0]["radius"] - 10) < 1e-6, (q, q2)
    # 図面のタブでは、紙に出る見た目だけ。戻ると続きを描ける
    pg.click("#cm-tabs [data-tab=drawing]")
    time.sleep(0.3)
    assert not pg.evaluate("() => window.__agentcad.sketch.active")
    shot("ui_drafting_sheet")
    pg.click("#cm-tabs [data-tab=draft]")
    time.sleep(0.3)
    assert pg.evaluate("() => window.__agentcad.sketch.active")
    out = tempfile.mkdtemp()
    for btn, name, head in (("#btn-drw-pdf", "d.pdf", b"%PDF"), ("#btn-drw-dxf", "d.dxf", b"0\nSECTION")):
        cmd(pg, btn)
        time.sleep(0.3)
        pg.fill(".modal input", os.path.join(out, name))
        pg.keyboard.press("Enter")
        time.sleep(0.6)
        assert open(os.path.join(out, name), "rb").read().startswith(head), name
    # パートを新しく作ると、スケッチの編集器は 3D に戻る
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.5)
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.4)
    assert pg.evaluate(
        "() => { const a = window.__agentcad; return a.sketch.active && !a.sketch.flat && a.sketch.v === a.viewer; }"
    )
    assert not pg.is_visible("#draft-style") and not pg.locator("#sheet").is_visible()
    shot("ui_drafting_back")
    cmd(pg, "#btn-exit-sketch") if pg.locator("#btn-exit-sketch").count() else pg.keyboard.press("Control+Enter")
    time.sleep(0.4)


def scenario_exchange(pg, api, shot):
    """書き出し（保存 ▾ → STL / 3MF / OBJ / GLB・STEP、細かさ）と、メッシュのファイルを開く（取り込んだパート）。D71・D89。"""
    import zipfile

    pg.click("#btn-new-menu")
    pg.click("#btn-new")
    time.sleep(0.8)  # デモ部品
    pg.click("#btn-save-menu")
    time.sleep(0.2)
    assert_menu_visible(pg, "#save-menu")
    shot("ui_export_menu")
    pg.click("#save-menu [data-quality=fine]")
    time.sleep(0.1)  # 細かさを選んでもメニューは閉じない
    assert pg.locator("#save-menu [data-quality=fine]").get_attribute("class") == "on"
    out = tempfile.mkdtemp()
    for fmt in ("3mf", "stl", "obj", "glb"):
        if pg.locator("#save-menu").is_hidden():
            pg.click("#btn-save-menu")
            time.sleep(0.2)
        pg.click(f"#save-menu [data-export='{fmt}']")
        time.sleep(0.3)
        pg.fill(".modal input", os.path.join(out, "demo"))
        pg.keyboard.press("Enter")
        time.sleep(1.0)
        assert os.path.getsize(os.path.join(out, "demo." + fmt)) > 0, fmt
    assert zipfile.ZipFile(os.path.join(out, "demo.3mf")).namelist()
    assert os.path.exists(os.path.join(out, "demo.mtl"))
    # 開く → STL: インポートのフィーチャーだけのパートになる
    pg.click("#btn-open")
    time.sleep(0.3)
    pg.fill(".modal input", os.path.join(out, "demo.stl"))
    pg.keyboard.press("Enter")
    time.sleep(1.5)
    st = pg.evaluate("() => window.__agentcad.app.state")
    assert st["name"] == "demo" and [t["type"] for t in st["tree"]] == ["import"] and st["tree"][0]["state"] == "ok", (
        st["tree"]
    )
    assert len(st["mesh"]["face_names"]) >= 9
    view(pg, "iso")
    shot("ui_import_stl")
    # STEP: 取り込んだメッシュは書き出せないことが画面に出る（書き出しは tests/test_step.py）
    pg.click("#btn-save-menu")
    pg.click("#save-menu [data-export='step']")
    time.sleep(0.3)
    pg.fill(".modal input", os.path.join(out, "demo.step"))
    pg.keyboard.press("Enter")
    time.sleep(0.6)
    assert "STEP" in pg.locator("#toast").inner_text() and not os.path.exists(os.path.join(out, "demo.step"))


def scenario_windows(pg, api, shot, url):
    """CAD データごとのウィンドウ: ?doc= で開く。ほかのウィンドウでの変更が反映される。"""
    did = pg.evaluate("() => window.__agentcad.app.doc")
    other = api.call("doc.new", {"name": "Other"})["doc"]
    pg2 = pg.context.new_page()
    pg2.goto(f"{url}?doc={other}")
    pg2.wait_for_selector("body[data-ready='1']", timeout=15000)
    assert pg2.evaluate("() => window.__agentcad.app.doc") == other and pg2.title().startswith("Other")
    n = len(api.call("doc.state", {"doc": did, "mesh": False})["tree"])
    pg2.evaluate(
        f"() => fetch('/rpc', {{method: 'POST', headers: {{'Content-Type': 'application/json'}}, body: JSON.stringify({{id: 1, method: 'sketch.new', params: {{doc: '{did}', plane: {{plane: 'Top'}}, _client: 'w2'}}}})}})"
    )
    time.sleep(1.6)  # 1 秒ごとに確かめて取り直す
    assert len(pg.evaluate("() => window.__agentcad.app.state.tree")) == n + 1
    api.call("sketch.end", {"doc": did})
    # ほかのウィンドウの変更を取り直している間に CAD データを切り替えても、遅れて届いた前の CAD データを描かない
    held = []

    def hold(route):
        if not held and json.loads(route.request.post_data)["method"] == "doc.state":
            held.append((route, route.fetch()))
        else:
            route.continue_()

    pg2.route("**/rpc", hold)
    api.call("variable.set", {"doc": other, "name": "w", "expr": "1"})
    for _ in range(100):
        if held:
            break
        pg2.wait_for_timeout(50)
    assert held, "ほかのウィンドウの変更を取り直していない"
    pg2.select_option("#doc-select", did)
    pg2.wait_for_function("(doc) => window.__agentcad.app.state.doc === doc", arg=did)
    route, answer = held[0]
    route.fulfill(response=answer)
    pg2.wait_for_timeout(500)
    assert pg2.evaluate("() => [window.__agentcad.app.doc, window.__agentcad.app.state.doc]") == [did, did]
    pg2.unroute("**/rpc")
    # 開いている CAD データをほかで閉じられたら、残っている CAD データに移る
    gone = api.call("doc.new", {"name": "Gone"})["doc"]
    pg2.goto(f"{url}?doc={gone}")
    pg2.wait_for_selector("body[data-ready='1']", timeout=15000)
    api.call("doc.close", {"doc": gone})
    pg2.wait_for_function(
        "(doc) => { const a = window.__agentcad.app; return a.doc !== doc && a.state.doc === a.doc; }", arg=gone
    )
    with pg.expect_popup() as pop:  # ブラウザでは「⧉」→ CAD データ → 新しいウィンドウ
        pg.click("#btn-window")
        pg.click("#ctx-menu button:has-text('Other')")
    w = pop.value
    w.wait_for_selector("body[data-ready='1']", timeout=15000)
    assert w.evaluate("() => window.__agentcad.app.doc") == other
    w.close()
    pg2.close()


def scenario_save_open(pg, api, shot):
    """S: アセンブリを USD で保存（未保存のパートも一緒に）→ 変更マーク → 開き直す。"""
    import tempfile

    tmp = tempfile.mkdtemp(prefix="agentcad_ui_")
    os.environ["AGENTCAD_NO_DIALOG"] = "1"  # OS のダイアログは出さず、画面内の入力欄を使う

    def answer(text):
        box = pg.locator(".modal input")
        box.wait_for(timeout=5000)
        box.fill(text)
        box.press("Enter")

    a = pg.evaluate("() => window.__agentcad.app.doc")
    assert "未保存" in pg.inner_text("#doc-title")
    pg.click("#btn-save")
    shot_modal = pg.locator(".modal")
    shot_modal.wait_for(timeout=5000)
    shot("ui_save_dialog")
    pg.keyboard.press("Escape")
    time.sleep(0.2)  # 取り消し → 保存されない
    assert not os.listdir(tmp) and pg.locator(".modal").count() == 0
    pg.click("#btn-save")
    answer(os.path.join(tmp, "asm"))
    time.sleep(0.6)
    assert "保存しました" in pg.inner_text("#toast") and "部品 2 件も保存" in pg.inner_text("#toast"), pg.inner_text(
        "#toast"
    )
    files = sorted(os.listdir(tmp))
    assert files == ["Part.usda", "Part_2.usda", "asm.usda"], files
    assert pg.inner_text("#doc-title") == "asm"
    shot("ui_saved")
    api.call("asm.fix", {"doc": a, "comp": api.call("doc.state", {"doc": a, "mesh": False})["components"][1]["id"]})
    pg.click("#btn-save")
    time.sleep(0.5)  # パスが決まっているので聞かない。変更の無いパートは書かない
    assert pg.locator(".modal").count() == 0 and "部品" not in pg.inner_text("#toast"), pg.inner_text("#toast")
    # 別の CAD データから .usda を開く（開いているものは同じ CAD データに切り替わる）
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.3)
    # 前の CAD データの返事が、切り替えたあとに届いても、描かない（描くと、見えている CAD データと操作の宛先が食い違う）
    late, before = [], pg.evaluate("() => window.__agentcad.app.doc")

    def hold(route):
        asked = route.request.post_data_json
        is_late = asked["method"] == "doc.state" and asked["params"].get("doc") == before
        late.append(route) if is_late else route.continue_()

    pg.route("**/rpc", hold)
    with pg.expect_request(lambda q: q.url.endswith("/rpc") and q.post_data_json["method"] == "doc.state"):
        pg.keyboard.press("Control+b")
    pg.keyboard.press("Control+o")
    answer(os.path.join(tmp, "asm.usda"))
    pg.wait_for_function("(doc) => window.__agentcad.app.state.doc === doc", arg=a, timeout=10000)
    with pg.expect_response(lambda q: q.request.post_data_json["params"].get("doc") == before):
        late.pop().continue_()
    pg.evaluate("() => new Promise((done) => setTimeout(done, 0))")  # 届いた返事の続きを終わらせる
    pg.unroute("**/rpc")
    assert pg.evaluate("() => window.__agentcad.app.state.doc") == a
    assert pg.inner_text("#doc-title") == "asm"
    shot("ui_opened")


def scenario_close(pg, api, shot):
    """閉じる前の確認（D86）: 殻の代わりに agentcadRequestClose を呼び、答えと保存されたファイルを確かめる。"""
    import tempfile

    for d in api.call("doc.list"):
        api.call("doc.dont_ask", {"docs": [d["doc"]]})
    request = lambda last: pg.evaluate(
        "(last) => { window.replies = []; window.agentcadRequestClose(last, (r) => window.replies.push(r)); }", last
    )

    def replies(want):
        pg.wait_for_function("(n) => window.replies.length >= n", arg=len(want), timeout=5000)
        assert pg.evaluate("() => window.replies") == want

    request(True)  # 変更が無ければ何も聞かない
    replies(["wait", "close"])
    did = pg.evaluate("() => window.__agentcad.app.doc")
    other = api.call("doc.new", {"name": "Hidden"})["doc"]
    for d in (did, other):
        api.call("variable.set", {"doc": d, "name": "close_test", "expr": "1"})
    request(False)  # ほかのウィンドウが残るなら、この CAD データだけ
    pg.wait_for_selector("[data-answer=save]")
    assert pg.locator(".modal-list").count() == 0
    pg.keyboard.press("Escape")
    replies(["wait", "cancel"])
    request(True)  # 最後のウィンドウなら、開いている CAD データ全部
    pg.wait_for_selector("[data-answer=save]")
    assert pg.locator(".modal-list li").count() == 2
    shot("ui_close")
    pg.click("[data-answer=discard]")
    replies(["wait", "close"])
    request(True)  # 「保存しない」と答えた CAD データはもう聞かない
    replies(["wait", "close"])
    api.call("variable.set", {"doc": other, "name": "close_test", "expr": "2"})
    path = os.path.join(tempfile.mkdtemp(), "hidden.usda")
    request(True)
    pg.wait_for_selector("[data-answer=save]")
    pg.keyboard.press("Enter")  # 保存する → 保存先を聞かれる
    pg.wait_for_selector(".modal input")
    pg.fill(".modal input", path)
    pg.keyboard.press("Enter")
    replies(["wait", "close"])
    assert os.path.isfile(path)


def wait_still(page):
    """視点の動きが終わるのを待つ（途中で撮ると、部品の大きさが毎回変わる）。"""
    page.evaluate("window.__still = { view: '', since: performance.now() }")
    page.wait_for_function("""() => {
        const { yaw, pitch, dist, target } = window.__agentcad.viewer, still = window.__still;
        const view = JSON.stringify([yaw, pitch, dist, target]), now = performance.now();
        if (view !== still.view) Object.assign(still, { view, since: now });
        return now - still.since > 150;
    }""")


def scenario_recovery(pg, api, shot):
    """自動の回復用の保存（D114）: 本体が落ちたあと、次の起動で戻すか聞く。"""
    import tempfile

    from agentcad import AgentCAD

    os.environ["AGENTCAD_RECOVERY"] = tempfile.mkdtemp()
    first = second = None
    page = pg.context.new_page()
    try:
        first = AgentCAD()
        doc = first.call("doc.new", {"name": "Lost"})["doc"]
        first.call("sketch.new", {"doc": doc, "plane": {"plane": "Front"}})
        first.call("sketch.add", {"doc": doc, "kind": "rect", "points": [[0, 0], [60, 30]]})
        first.call("doc.close", {"doc": first.call("doc.new")["doc"]})  # 閉じると、すぐ書く
        first.process.kill()
        second = AgentCAD()
        page.goto(second.url)
        page.wait_for_selector("[data-answer=restore]")
        assert "Lost（未保存" in page.inner_text(".modal-list")
        wait_still(page)
        page.screenshot(path=os.path.join(OUT, "ui_recovery.png"))
        page.keyboard.press("Enter")
        page.wait_for_function("() => window.__agentcad.app.state?.name === 'Lost'")
        doc = next(d["doc"] for d in second.call("doc.list") if d["name"] == "Lost")
        assert [t["id"] for t in second.call("doc.state", {"doc": doc})["tree"]] == ["Sketch1"]
        assert second.call("recovery.list") == []
    finally:
        del os.environ["AGENTCAD_RECOVERY"]
        page.close()
        for app in (first, second):
            if app:
                app.close()


def scenario_appearance_open(pg, api, shot):
    """D69: ファイルを開く間の進み具合と、外観（右クリック → 色見本 → 面の色が変わる）。"""
    import tempfile

    tmp = tempfile.mkdtemp(prefix="agentcad_ui_")
    did = api.call("doc.new", {"name": "Colored"})["doc"]
    call = lambda m, **p: api.call(m, {"doc": did, **p})
    call("sketch.new", plane={"plane": "Front"})
    call("sketch.add", kind="rect", points=[[0, 0], [60, 30]])
    call("sketch.end")
    call("feature.add", type="extrude", sketch="Sketch1", distance=20)
    call("sketch.new", plane={"plane": "Front"})
    call("sketch.add", kind="rect", points=[[10, 30], [30, 50]])
    call("sketch.end")
    call("feature.add", type="extrude", sketch="Sketch2", distance=10)
    path = os.path.join(tmp, "colored.usda")
    call("doc.save", path=path)
    api.call("doc.close", {"doc": did})
    # 開くのを遅くして、進み具合のダイアログを見る（一瞬で開くので、画面への返事を差し替える）
    held = []

    def hold(route):
        method = route.request.post_data_json["method"]
        if method == "doc.open":
            held.append(route)  # 返事を待たせる
        elif method == "ui.progress" and held:
            progress = {"title": "colored を開いています", "step": "Extrude1", "done": 0, "total": 2}
            route.fulfill(json={"id": None, "result": progress})
        else:
            route.continue_()

    pg.route("**/rpc", hold)

    def answer(text):
        box = pg.locator(".modal input")
        box.wait_for(timeout=5000)
        box.fill(text)
        box.press("Enter")

    try:
        pg.keyboard.press("Control+o")
        answer(path)
        # ダイアログは中身より先に出る。中身は、次の進み具合の返事で入る
        pg.locator(".prog", has_text="（1 / 2）").wait_for(timeout=5000)
        assert "colored を開いています" in pg.inner_text(".prog"), pg.inner_text(".prog")
        shot("ui_progress")
        held.pop().continue_()
        pg.locator(".prog").wait_for(state="detached", timeout=5000)
    finally:
        pg.unroute("**/rpc")
    # ダイアログが消えてから、CAD データが切り替わる
    pg.locator("#doc-title", has_text=re.compile("^colored")).wait_for(timeout=5000)
    # フィーチャーの右クリック → 外観 → 赤 → その面が赤に
    pg.click("#tree li.item[data-id=Extrude2]", button="right")
    time.sleep(0.1)
    pg.click("#ctx-menu button:has-text('外観')")
    time.sleep(0.1)
    assert pg.locator("#ctx-menu .pal-sw").count() == 16
    pg.click("#ctx-menu .pal-sw[title='#b33a3a']")
    pg.wait_for_function("() => window.__agentcad.app.mesh.faceColors?.includes('#b33a3a')", timeout=5000)
    m = pg.evaluate("() => { const m = window.__agentcad.app.mesh; return { n: m.faceNames, c: m.faceColors }; }")
    col = dict(zip(m["n"], m["c"]))
    assert (
        all(c == "#b33a3a" for n, c in col.items() if n.startswith("Extrude2/")) and col["Extrude1/start"] != "#b33a3a"
    ), col
    # パート全体の色（3D ビューの何も無い所で右クリック）
    vb = pg.locator("#view").bounding_box()
    pg.mouse.click(vb["x"] + 30, vb["y"] + vb["height"] - 30, button="right")
    time.sleep(0.1)
    pg.click("#ctx-menu button:has-text('パートの色')")
    time.sleep(0.1)
    pg.click("#ctx-menu .pal-sw[title='#3f7fbf']")
    pg.wait_for_function("() => window.__agentcad.app.mesh.partColor === '#3f7fbf'", timeout=5000)
    st = api.call("doc.state", {"doc": pg.evaluate("() => window.__agentcad.app.doc"), "mesh": False})
    assert st["appearance"]["part"] == "#3f7fbf" and st["appearance"]["features"] == {"Extrude2": "#b33a3a"}, st[
        "appearance"
    ]
    shot("ui_appearance")


def scenario_keys(pg, api, shot):
    """N2: 作図中の寸法入力、S のバー、Enter で繰り返し、スペースの表示方向、断面の Enter / Esc、ツリーの入れ子とドラッグ。"""
    pg.click("#btn-new-menu")
    pg.click("#btn-newdoc")
    time.sleep(0.3)
    did = pg.evaluate("() => window.__agentcad.app.doc")
    cmd(pg, "#btn-sketch")
    pg.click("#sketch-menu button[data-plane=Front]")
    time.sleep(0.4)
    vb = pg.locator("#view").bounding_box()
    st = lambda: api.call("doc.state", {"doc": did, "mesh": False})
    dims = lambda: sorted(c["value"] for c in st()["sketch"]["constraints"] if c.get("value") is not None)

    def at(u, v):
        x, y = pg.evaluate(f"() => window.__agentcad.sketch.s({u}, {v})")
        return vb["x"] + x, vb["y"] + y

    def typed(text):
        pg.keyboard.type(text)
        assert pg.locator(".dim-editor").count() == 1
        pg.keyboard.press("Enter")
        time.sleep(0.4)

    # S のバーから矩形を選び、1 点目のあと「40,25」
    pg.mouse.move(*at(-30, 10))
    pg.keyboard.press("s")
    assert_menu_visible(pg, "#shortcut-bar")
    shot("ui_shortcut_bar")
    pg.click("#shortcut-bar [data-cmd=rect]")
    assert pg.locator("#shortcut-bar").is_hidden()
    pg.mouse.click(*at(0, 0))
    pg.mouse.move(*at(20, 12), steps=3)
    shot("ui_sketch_size")
    typed("40,25")
    assert dims() == [25, 40]
    assert st()["sketch"]["solve"]["state"] == "full"  # 原点から描いたので完全定義
    pg.keyboard.press("Escape")
    # 矩形の中に円（直径）。Enter で同じツールを繰り返す
    pg.keyboard.press("c")
    pg.mouse.click(*at(12, 12))
    pg.mouse.move(*at(15, 12), steps=3)
    typed("8")
    assert dims() == [8, 25, 40]
    pg.keyboard.press("Escape")
    pg.keyboard.press("Escape")
    assert pg.evaluate("() => window.__agentcad.sketch.tool") == "select"
    pg.keyboard.press("Enter")
    assert pg.evaluate("() => window.__agentcad.sketch.tool") == "circle"
    # 線: 水平の推測を保って長さだけ決まり、続けて描ける
    pg.keyboard.press("l")
    pg.mouse.click(*at(50, -10))
    pg.mouse.move(*at(65, -10), steps=3)
    typed("30")
    s = st()["sketch"]
    line = [e for e in s["entities"] if e["type"] == "line"][-1]
    assert any(c["type"] == "horizontal" and line["id"] in c["refs"] for c in s["constraints"]) and 30 in dims()
    assert pg.evaluate("() => window.__agentcad.sketch.pending.length") == 1
    pg.keyboard.press("Enter")
    assert pg.evaluate("() => window.__agentcad.sketch.pending.length") == 0
    for _ in range(5):  # 線と円を取り消す
        if dims() != [25, 40]:
            pg.keyboard.press("Control+z")
            time.sleep(0.4)
    pg.keyboard.press("Control+Enter")
    time.sleep(0.4)

    # 押し出し 2 つ。スケッチはフィーチャーの下に入る
    api.call("feature.add", {"doc": did, "type": "extrude", "sketch": "Sketch1", "distance": 5})
    for x in (60, 90):
        api.call("sketch.new", {"doc": did, "plane": {"plane": "Front"}})
        api.call("sketch.add", {"doc": did, "kind": "rect", "points": [[x, 0], [x + 10, 10]]})
        sid = api.call("sketch.end", {"doc": did})["tree"][-1]["id"]
        api.call("feature.add", {"doc": did, "type": "extrude", "sketch": sid, "distance": 5})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    pg.click("#tree li.item[data-id=Extrude1]")  # 選んでいるスケッチは開いて見えるので、選択を移す
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.3)
    rows = lambda: pg.eval_on_selector_all("#tree li.item[data-id]", "els => els.map(e => e.dataset.id)")
    assert rows() == ["Extrude1", "Extrude2", "Extrude3"]
    pg.click("#tree li.item[data-id=Extrude2] .fold")
    assert rows() == ["Extrude1", "Extrude2", "Sketch2", "Extrude3"]
    shot("ui_tree_nest")
    pg.click("#tree li.item[data-id=Extrude2] .fold")

    def drag(fid, to, dy):
        for _ in range(20):  # ツリーを描き直している間は、位置が取れない
            a, b = (pg.locator(f"#tree li.item[data-id={i}]").bounding_box() for i in (fid, to))
            if a and b:
                break
            time.sleep(0.1)
        pg.mouse.move(a["x"] + 60, a["y"] + 12)
        pg.mouse.down()
        pg.mouse.move(b["x"] + 60, b["y"] + dy, steps=6)
        shot("ui_tree_drag")
        pg.mouse.up()
        time.sleep(0.4)

    drag("Extrude3", "Extrude2", 3)
    assert [t["id"] for t in st()["tree"]] == ["Sketch1", "Extrude1", "Sketch3", "Extrude3", "Sketch2", "Extrude2"]
    assert rows() == ["Extrude1", "Extrude3", "Extrude2"]
    pg.keyboard.press("Control+z")
    time.sleep(0.4)
    assert rows() == ["Extrude1", "Extrude2", "Extrude3"]

    # 使っているものより上へは動かせない
    api.call("feature.add", {"doc": did, "type": "lpattern", "seeds": ["Extrude3"], "count": 2})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    drag(rows()[-1], "Extrude2", 3)
    assert "動かせません" in pg.inner_text("#toast") and rows()[:3] == ["Extrude1", "Extrude2", "Extrude3"]

    # スペース: 表示方向。断面: Esc でやめる、Enter で確定（断面は残る）
    pg.mouse.move(vb["x"] + 300, vb["y"] + 300)
    pg.keyboard.press("Space")
    assert_menu_visible(pg, "#ctx-menu")
    pg.click("#ctx-menu button:has-text('正面')")
    time.sleep(0.4)
    on = lambda: pg.evaluate("() => !!window.__agentcad.app.section")
    cmd(pg, "#btn-section")
    time.sleep(0.3)
    pg.evaluate("() => document.activeElement.blur()")
    pg.keyboard.press("Enter")
    assert on() and pg.locator("#section-panel").is_hidden()
    cmd(pg, "#btn-section")
    time.sleep(0.3)
    if pg.locator("#section-panel").is_visible():
        pg.evaluate("() => document.activeElement.blur()")
        pg.keyboard.press("Escape")
    assert not on()


def scenario_subassembly(pg, api, shot):
    """N5: ファイルとサブアセンブリの挿入、合致の値の式と変数、部品を隠す・出す、直線と回転の「動かしてみる」。"""
    tmp = tempfile.mkdtemp(prefix="agentcad_ui_")

    def part(name, kind, points, depth, color):
        doc = api.call("doc.new", {"name": name})["doc"]
        sketch = api.call("sketch.new", {"doc": doc, "plane": {"plane": "Front"}})["sketch"]["id"]
        api.call("sketch.add", {"doc": doc, "kind": kind, "points": points})
        api.call("sketch.end", {"doc": doc})
        api.call("feature.add", {"doc": doc, "type": "extrude", "sketch": sketch, "distance": depth})
        api.call("appearance.set", {"doc": doc, "color": color})
        return doc

    # 引き出し（前板とつまみ）を 1 つのアセンブリにして、ファイルに保存しておく
    front = part("Front", "rect", [[0, 0], [60, 20]], 30, "#d9b26f")
    knob = part("Knob", "circle", [[30, 10], [34, 10]], 12, "#3f7fbf")
    drawer = api.call("asm.new", {"name": "Drawer"})["doc"]
    api.call("asm.add", {"doc": drawer, "part": front})
    api.call("asm.add", {"doc": drawer, "part": knob, "position": [0, 0, 30]})
    base = part("Base", "rect", [[0, -8], [60, 0]], 40, "#9aa3ad")
    saved = api.call("doc.save", {"doc": base, "path": os.path.join(tmp, "Base.usda")})["path"]

    pg.click("#btn-new-menu")
    pg.click("#btn-newasm")
    time.sleep(0.4)
    a = pg.evaluate("() => window.__agentcad.app.doc")
    st = lambda: api.call("doc.state", {"doc": a, "mesh": False})
    where = lambda i: next(c for c in st()["components"] if c["id"] == i)["position"]
    pg.click("#asm-add-file")
    box = pg.locator(".modal input")
    box.wait_for(timeout=5000)
    box.fill(saved)
    box.press("Enter")
    time.sleep(0.6)
    pg.select_option("#asm-add select", drawer)
    pg.click("#asm-add button >> nth=0")
    time.sleep(0.5)
    assert [(c["id"], c["kind"]) for c in st()["components"]] == [("Base<1>", "part"), ("Drawer<1>", "assembly")]

    # 引き出しを台の上に置き、奥からの距離を変数の式で決める
    for plane in ("Top", "Right"):
        ends = {"a": ["Base<1>", plane], "b": ["Drawer<1>", plane]}
        api.call("asm.mate", {"doc": a, "type": "coincident", "aligned": True, **ends})
    ends = {"a": ["Base<1>", "Front"], "b": ["Drawer<1>", "Front"]}
    api.call("asm.mate", {"doc": a, "type": "distance", "value": 3, "aligned": True, **ends})
    pg.evaluate("() => window.__agentcad.refresh()")
    time.sleep(0.4)
    pg.fill("#var-add input[name=name]", "out")
    pg.fill("#var-add input[name=expr]", "8")
    pg.click("#var-add button")
    time.sleep(0.4)
    pg.click("#asm-mates li >> nth=2 >> button[title=値を変更]")
    box.wait_for(timeout=5000)
    box.fill("=out * 2")
    box.press("Enter")
    time.sleep(0.5)
    assert abs(abs(where("Drawer<1>")[2]) - 16) < 1e-6 and st()["mates"][2]["expr"] == "out * 2", st()["mates"][2]
    pg.fill("#vars input", "5")
    pg.press("#vars input", "Enter")
    time.sleep(0.5)
    assert abs(abs(where("Drawer<1>")[2]) - 10) < 1e-6
    # 合致のパネル: 向きを変えても式は残り、数を入れると式は消える
    pg.click("#asm-mates li .name.link >> nth=2")
    time.sleep(0.5)
    assert pg.input_value("#pop-value") == "=out * 2"
    shot("ui_asm_expr")
    pg.click("#mate-popup button:has-text('反対方向')")
    time.sleep(0.5)
    assert st()["mates"][2]["expr"] == "out * 2"
    pg.fill("#pop-value", "4")
    pg.press("#pop-value", "Enter")
    time.sleep(0.5)
    assert st()["mates"][2]["expr"] is None and st()["mates"][2]["value"] == 4
    pg.click("#mate-pop-cancel")
    time.sleep(0.6)
    assert st()["mates"][2]["expr"] == "out * 2"

    # カーソルの下の部品を Tab で隠し、Shift+Tab で出す
    vb = pg.locator("#view").bounding_box()

    def hover(p):
        x, y = pg.evaluate(f"() => window.__agentcad.viewer.project({list(p)})")
        pg.mouse.move(vb["x"] + x, vb["y"] + y)
        time.sleep(0.2)
        return vb["x"] + x, vb["y"] + y

    pg.evaluate("() => window.__agentcad.viewer.setView('iso')")
    time.sleep(0.5)
    z = where("Drawer<1>")[2]
    hover([10, 20, z + 15])
    assert "Drawer<1> / Front<1>/" in pg.inner_text("#status-pick"), pg.inner_text("#status-pick")
    pg.keyboard.press("Tab")
    time.sleep(0.4)
    assert [c["hidden"] for c in st()["components"]] == [False, True]
    assert pg.evaluate("() => window.__agentcad.asm.faceRef.every(r => r[0] === 'Base<1>')")
    shot("ui_asm_hidden")
    pg.keyboard.press("Shift+Tab")
    time.sleep(0.4)
    assert not any(c["hidden"] for c in st()["components"])

    # 引き出しは Z にだけ滑る。やめると元に戻る
    before = st()["components"]
    place = lambda: pg.evaluate("() => window.__agentcad.asm.comp('Drawer<1>').matrix")
    cmd(pg, "#btn-asm-motion")
    time.sleep(0.3)
    m0 = place()
    hover([10, 20, z + 15])
    pg.mouse.down()
    x, y = pg.evaluate(f"() => window.__agentcad.viewer.project([10, 20, {z + 45}])")
    pg.mouse.move(vb["x"] + x, vb["y"] + y, steps=6)
    pg.mouse.up()
    time.sleep(0.3)
    moved = [round(q - p, 3) for p, q in zip(m0, place())]
    assert abs(moved[11] - 30) < 0.5 and not any(moved[:11]), moved
    shot("ui_asm_slide")
    pg.keyboard.press("Escape")
    time.sleep(0.3)
    assert place() == m0 and st()["components"] == before


def scenario_howto(pg, api, shot):
    """D176: ヘルプのメニューで操作の説明を消す。状態の表示は残り、本体を起動し直しても（ポートが変わっても）消えたまま。"""
    folder = tempfile.mkdtemp()
    os.environ["AGENTCAD_PREFERENCES"] = os.path.join(folder, "preferences.json")
    page, first, second = pg.context.new_page(), None, None
    shown = lambda: page.eval_on_selector_all(".howto", "es => es.filter(e => e.offsetParent).length")

    def show(app, doc):
        page.goto(f"{app.url}?doc={doc}")
        page.wait_for_selector("body[data-ready='1']")

    try:
        first = AgentCAD()
        part = first.call("doc.demo")["doc"]
        asm = first.call("asm.new", {"name": "Howto"})["doc"]
        first.call("asm.add", {"doc": asm, "part": part})
        show(first, asm)
        assert "「合致」を押して" in page.inner_text("#prop")
        page.click("#btn-help")
        assert_menu_visible(page, "#help-menu")
        assert page.eval_on_selector("#menu-howto", "b => b.classList.contains('on')")
        page.screenshot(path=os.path.join(OUT, "ui_howto_on.png"))
        page.click("#menu-howto")
        assert not page.inner_text("#asm-mates").strip()
        assert shown() == 0 and page.is_visible("#btn-mate-start") and page.is_hidden("#help-menu")
        page.screenshot(path=os.path.join(OUT, "ui_howto_off.png"))
        # スケッチ: 使い方は消え、解けた状態と輪郭の数は残る
        first.call("sketch.new", {"doc": part, "plane": {"plane": "Front"}})
        first.call("sketch.add", {"doc": part, "kind": "rect", "points": [[0, 0], [60, 30]]})
        show(first, part)
        assert shown() == 0 and page.is_hidden("#prop ol.howto")
        assert page.is_visible("#prop .sk-state") and "閉じた輪郭: 1" in page.inner_text("#prop")
        # ほかのウィンドウにも、すぐ届く
        other = page.context.new_page()
        other.goto(f"{first.url}?doc={asm}")
        other.wait_for_selector("body[data-ready='1'].no-howto")
        for on in (True, False):
            other.click("#btn-help")
            other.click("#menu-howto")
            page.wait_for_function("on => document.body.classList.contains('no-howto') !== on", arg=on)
            assert (shown() > 0) == on
        other.wait_for_function(
            "async () => (await (await fetch('/rpc', { method: 'POST', headers: { 'Content-Type': 'application/json' },"
            " body: JSON.stringify({ id: 1, method: 'ui.preferences', params: {} }) })).json()).result.show_howto === false"
        )
        other.close()
        second = AgentCAD()
        assert second.url != first.url
        show(second, second.call("doc.demo")["doc"])
        assert shown() == 0
    finally:
        del os.environ["AGENTCAD_PREFERENCES"]
        page.close()
        for app in (first, second):
            if app:
                app.close()


def scenario_desk(pg, api, shot):
    """D163: 1 つのウィンドウの中の小窓。タブ・並べる・共通のメニュー・アセンブリの更新・閉じる・AI のパネル・読み直し。"""
    for d in api.call("doc.list"):
        api.call("doc.dont_ask", {"docs": [d["doc"]]})
    box = api.call("doc.demo")["doc"]
    api.call("variable.set", {"doc": box, "name": "width", "expr": "100"})
    lone = api.call("doc.new", {"name": "Lone"})["doc"]
    hidden = api.call("doc.demo")["doc"]  # 窓に出さない部品
    asm = api.call("asm.new", {"name": "Desk"})["doc"]
    for part, x in ((box, 0), (box, 200), (hidden, 400)):
        api.call("asm.add", {"doc": asm, "part": part, "position": [x, 0, 0]})
    pg = pg.context.new_page()
    errors = []
    pg.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    pg.on("pageerror", lambda e: errors.append(str(e)))
    pg.goto(f"{api.url}desk.html")
    pg.wait_for_selector("body[data-ready='1']", timeout=15000)
    first = pg.get_attribute(".tab.on", "data-doc")
    inner = lambda doc: pg.frame_locator(f"iframe[data-doc='{doc}']")
    frame = lambda doc: next(f for f in pg.frames if f.url.endswith(f"?doc={doc}"))
    front = lambda: pg.get_attribute(".tab.on", "data-doc")
    tabs = lambda: pg.eval_on_selector_all(".tab", "ts => ts.map(t => t.dataset.doc)")
    pg.evaluate("([a, b]) => agentcadDesk.open(a).then(() => agentcadDesk.open(b))", [lone, asm])
    if first not in (lone, asm):  # 初めに出た CAD データは片付ける
        pg.click(f".tab[data-doc='{first}'] button")
        pg.wait_for_function("d => !document.querySelector(`.tab[data-doc='${d}']`)", arg=first)
    assert front() == asm and tabs() == [lone, asm]

    # 部品の「開く」は、同じウィンドウの新しい小窓。タブはアセンブリの隣で、同じ色
    inner(asm).locator("#asm-comps li:nth-child(1) [data-act=open]").click()
    pg.wait_for_function("d => document.querySelector('.tab.on')?.dataset.doc === d", arg=box)
    assert tabs() == [lone, asm, box] and len(pg.context.pages) == 2
    color = lambda doc: pg.eval_on_selector(f".tab[data-doc='{doc}']", "t => t.style.getPropertyValue('--group')")
    assert color(asm) == color(box) != "" == color(lone)
    assert inner(box).locator("#cmd [data-panel=features]").is_visible()

    # 同じ部品の形は、GPU にもメモリにも 1 つだけ
    assert pg.evaluate(
        "() => [agentcadDesk.gpu.parts.size, [...agentcadDesk.gpu.parts.values()].map(p => p.users)]"
    ) == [2, [2, 1]]

    # 左右に並べる → 手前でない小窓を押すと、メニューがその CAD データに替わる
    pg.click("#arrange [data-do=columns]")
    pg.wait_for_timeout(500)
    rects = pg.eval_on_selector_all(
        ".win", "ws => ws.map(w => { const r = w.getBoundingClientRect(); return [r.left, r.right, r.top]; })"
    )
    assert len({r[2] for r in rects}) == 1 and sorted(r[0] for r in rects)[1:] == sorted(r[1] for r in rects)[:-1], (
        rects
    )
    shot("ui_desk", pg)
    at = inner(lone).locator("#view").bounding_box()
    pg.mouse.click(at["x"] + at["width"] / 2, at["y"] + at["height"] / 2)
    assert front() == lone
    assert inner(lone).locator("#btn-new-menu").is_visible()
    pg.mouse.click(30, 16)
    # 上のメニューは手前の CAD データのもの。小窓からはみ出しても切れず、隠れない
    inner(lone).locator("#btn-new-menu").click()
    assert_menu_visible(frame(lone), "#new-menu")
    pg.wait_for_timeout(100)
    hit = inner(lone).locator("#btn-newblank").bounding_box()
    assert pg.evaluate("([x, y]) => document.elementFromPoint(x, y).dataset.doc", [hit["x"] + 9, hit["y"] + 9]) == lone
    shot("ui_desk_menu", pg)
    pg.keyboard.press("Escape")
    pg.mouse.click(700, 60)
    pg.wait_for_timeout(100)

    # 部品を変えても、アセンブリはすぐには変えない。戻ったときに聞く
    size = lambda: frame(asm).evaluate(
        "() => { const b = window.__agentcad.viewer.scene.items[0].box; return b[1][0] - b[0][0]; }"
    )
    count = lambda: inner(asm).locator("#btn-rebuild.warn").count()
    title = lambda doc: pg.click(f".win[data-doc='{doc}'] .title .name")
    was = size()

    def widen(value):
        title(box)
        assert front() == box
        cell = inner(box).locator("#vars input").first
        cell.fill(value)
        cell.press("Enter")
        pg.wait_for_timeout(300)

    widen("130")
    pg.wait_for_timeout(1300)
    assert size() == was and count() == 1  # 印だけ付く
    title(asm)
    ask = inner(asm).locator(".modal")
    ask.wait_for()
    assert "部品が変わっています" in ask.inner_text()
    shot("ui_desk_update", pg)
    ask.locator("[data-answer=never]").click()
    pg.wait_for_timeout(1300)
    assert size() == was and count() == 1
    inner(asm).locator("#btn-rebuild").click()
    pg.wait_for_timeout(400)
    assert abs(size() - was - 30) < 1e-3 and count() == 0, (size(), was)
    widen("140")
    title(asm)
    ask.wait_for()
    ask.locator("#choose-again").check()
    ask.locator("[data-answer=always]").click()  # 次からは聞かずに更新
    pg.wait_for_timeout(400)
    assert abs(size() - was - 40) < 1e-3
    widen("150")
    title(asm)
    pg.wait_for_timeout(600)
    assert abs(size() - was - 50) < 1e-3 and ask.count() == 0 and count() == 0
    # 「更新しない」のままアセンブリを操作すると、先に反映してから動く
    inner(asm).locator("#btn-rebuild-menu").click()
    inner(asm).locator("#rebuild-menu [data-how=never]").click()
    widen("160")
    title(asm)
    pg.wait_for_timeout(600)
    assert abs(size() - was - 50) < 1e-3 and count() == 1
    inner(asm).locator("#asm-comps li:nth-child(2)").hover()
    inner(asm).locator("#asm-comps li:nth-child(2) [data-act=hide]").click()
    pg.wait_for_timeout(500)
    assert abs(size() - was - 60) < 1e-3 and count() == 0
    widen("170")
    title(asm)
    pg.wait_for_timeout(600)
    assert count() == 1
    x, y = frame(asm).evaluate("""() => { const v = window.__agentcad.viewer, r = v.canvas.getBoundingClientRect();
        const b = v.scene.items.at(-1).box, p = v.project([0, 1, 2].map(k => (b[0][k] + b[1][k]) / 2)); return [r.left + p[0], r.top + p[1]]; }""")
    place = lambda: next(
        c for c in api.call("doc.state", {"doc": asm, "mesh": False})["components"] if c["source"] == hidden
    )
    before = place()["position"]
    pg.mouse.move(x, y)
    pg.mouse.down()
    pg.mouse.move(x + 40, y + 20, steps=8)
    pg.mouse.up()
    pg.wait_for_timeout(600)
    assert math.dist(before, place()["position"]) > 5 and count() == 0
    assert abs(size() - was - 70) < 1e-3
    # 目の前のアセンブリの部品を AI などが変えたら、すぐに反映する
    api.call("variable.set", {"doc": box, "name": "width", "expr": "100"})
    pg.wait_for_timeout(1500)
    assert abs(size() - was) < 1e-3 and count() == 0
    inner(asm).locator("#btn-rebuild-menu").click()
    inner(asm).locator("#rebuild-menu [data-how=ask]").click()

    # 枠: 動かす・大きさを変える・最大化・最小化
    rect = lambda doc: pg.locator(f".win[data-doc='{doc}']").bounding_box()
    r = rect(asm)
    pg.mouse.move(r["x"] + 100, r["y"] + 14)
    pg.mouse.down()
    pg.mouse.move(r["x"] + 60, r["y"] + 74, steps=4)
    pg.mouse.up()
    q = rect(asm)
    assert (q["x"] - r["x"], q["y"] - r["y"]) == (-40, 60)
    pg.mouse.move(q["x"] + q["width"] - 3, q["y"] + 200)
    pg.mouse.down()
    pg.mouse.move(q["x"] + q["width"] + 47, q["y"] + 200, steps=4)
    pg.mouse.up()
    assert rect(asm)["width"] == q["width"] + 50
    main = inner(asm).locator("main").bounding_box()
    assert abs(main["x"] - q["x"] - 4) <= 1 and abs(main["width"] - q["width"] - 42) <= 1
    pg.dblclick(f".win[data-doc='{asm}'] .title .name")
    assert not pg.locator(".win:visible").count() and front() == asm
    pg.keyboard.press("Control+F6")
    assert front() == box
    pg.keyboard.press("Control+Shift+F6")
    assert front() == asm
    pg.click("#arrange [data-do=min]")
    assert front() != asm and pg.locator(f".tab.min[data-doc='{asm}']").count() == 1
    pg.click(f".tab[data-doc='{asm}'] .name")
    assert front() == asm

    # 接続先は、パネルを開く前に決める（設定の欄は、開いたときの値で保存される）
    section = {"action": "section", "args": {"plane": "Front", "offset": 5}}
    turns = [
        ("作ります。", [tool_call("1", "cad_call", {"method": "doc.demo", "params": {}})]),
        (None, [tool_call("2", "ui_action", section)]),
        ("作りました。", []),
    ]
    model = fake_model(api, turns)
    # AI のパネルは、小窓ごとでなく 1 つ
    inner(asm).locator("#btn-ai").click()
    ai = pg.frame_locator("#home")
    ai.locator("#ai").wait_for()
    pg.wait_for_timeout(200)
    dock = ai.locator("#ai").bounding_box()
    view = inner(asm).locator("main").bounding_box()
    assert view["x"] + view["width"] == dock["x"] and dock["x"] + dock["width"] == 1400, (view, dock)
    ai.locator("#ai-input").click()
    assert front() == asm
    # AI に頼むと、作った部品が新しい小窓に出て、断面もその小窓に効く
    if ai.locator("#ai-settings").is_visible():
        ai.locator("#ai-settings [name=api_key]").fill("sk-test-0000")
        ai.locator("#ai-settings button.primary").click()
        pg.wait_for_timeout(400)
    ai.locator("#ai-input").fill("板を作って、断面を見せて")
    ai.locator("#ai-input").press("Enter")
    ai.locator("#ai .ai-msg.assistant", has_text="作りました。").wait_for(timeout=20000)
    model.shutdown()
    model.server_close()
    made = front()
    assert made not in (lone, asm, box) and len(tabs()) == 4
    assert frame(made).evaluate("() => window.__agentcad.viewer.section?.offset") == 5
    api.call("doc.dont_ask", {"docs": [made]})
    pg.click(f".tab[data-doc='{made}'] button")
    pg.wait_for_function("() => document.querySelectorAll('.tab').length === 3")
    pg.click(f".tab[data-doc='{asm}'] .name")
    shot("ui_desk_ai", pg)
    ai.locator("#ai .ai-head button[title=閉じる]").click()
    pg.wait_for_timeout(200)
    assert inner(asm).locator("main").bounding_box()["width"] == 1400

    # 読み直しても、同じ並びに戻る
    pg.reload()
    pg.wait_for_selector("body[data-ready='1']", timeout=15000)
    assert front() == asm and tabs() == [lone, asm, box]

    # 部品の小窓を閉じても、アセンブリが使っているので CAD データは残る。アセンブリを閉じると、部品も閉じる
    listed = lambda: {d["doc"] for d in api.call("doc.list")}
    pg.click(f".tab[data-doc='{box}'] button")
    pg.wait_for_function("() => document.querySelectorAll('.tab').length === 2")
    assert {box, hidden, asm} <= listed()
    pg.click(f".tab[data-doc='{asm}'] button")
    ask = inner(asm).locator(".modal")
    ask.wait_for()  # 保存していない部品も、一緒に閉じるので聞く
    assert ask.locator("li").count() >= 2, ask.inner_text()
    ask.locator("[data-answer=cancel]").click()
    pg.wait_for_timeout(200)
    assert front() == asm
    pg.click(f".tab[data-doc='{asm}'] button")
    ask.locator("[data-answer=discard]").click()
    pg.wait_for_function("() => document.querySelectorAll('.tab').length === 1")
    pg.wait_for_timeout(300)
    assert not {box, hidden, asm} & listed() and lone in listed()
    assert pg.evaluate("() => agentcadDesk.gpu.parts.size") == 0  # GPU のメモリも返す

    # 別のウィンドウに出す → 小窓は無くなり、上のメニューだけが残る → 新規で始められる
    with pg.expect_popup() as pop:
        inner(lone).locator("#btn-window").click()
    pop.value.wait_for_selector("body[data-ready='1']", timeout=15000)
    assert pop.value.evaluate("() => window.__agentcad.app.doc") == lone and tabs() == [] and lone in listed()
    pop.value.close()
    pg.frame_locator("#home").locator("#btn-new-menu").click()
    shot("ui_desk_empty", pg)
    pg.frame_locator("#home").locator("#btn-newdoc").click()
    pg.wait_for_function("() => document.querySelectorAll('.tab.on').length === 1")
    new = front()
    api.call("doc.close", {"doc": new})  # ほかで閉じられたら、小窓も無くなる
    pg.wait_for_function("() => !document.querySelector('.tab')")
    pg.close()
    assert not errors, errors


def main():
    api = AppServer()
    url = api.url
    errors = []
    try:
        with sync_playwright() as p:
            # Chrome の場所: 環境変数 CHROME > /usr/bin/google-chrome（クラウド環境）> playwright 同梱（Windows の実機）
            chrome = os.environ.get("CHROME") or (
                "/usr/bin/google-chrome" if os.path.exists("/usr/bin/google-chrome") else None
            )
            b = p.chromium.launch(
                executable_path=chrome,
                args=["--use-gl=angle", "--use-angle=metal"]  # Mac は GPU を使う（ソフトウェア描画は数倍遅い）
                if sys.platform == "darwin"
                else ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
            )
            pg = b.new_context(viewport={"width": 1400, "height": 820}).new_page()
            pg.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
            pg.on("pageerror", lambda e: errors.append(str(e) + str(e.stack)[:300]))
            shot = lambda name, page=None: (page or pg).screenshot(path=os.path.join(OUT, name + ".png"))
            pg.goto(url)
            pg.wait_for_selector("body[data-ready='1']", timeout=15000)
            scenario_features(pg, shot)
            scenario_sketch(pg, api, shot)
            scenario_sketch_ux(pg, api, shot)
            scenario_sketch_u2(pg, api, shot)
            scenario_part_ux(pg, api, shot)
            scenario_sketch_u3(pg, api, shot)
            scenario_sketch_infer_pattern(pg, api, shot)
            scenario_section(pg, api, shot)
            scenario_agent(pg, api, shot)
            scenario_origin_dims(pg, api, shot)
            scenario_chamfer_shell(pg, api, shot)
            scenario_sketch_ext(pg, api, shot)
            scenario_model_refs(pg, api, shot)
            scenario_select_measure(pg, api, shot)
            scenario_button_first(pg, api, shot)
            scenario_feature_dims(pg, api, shot)
            scenario_hole(pg, api, shot)
            scenario_sweep(pg, api, shot)
            scenario_shapes(pg, api, shot)
            scenario_thin_triangles(pg, api, shot)
            scenario_drawing(pg, api, shot)
            scenario_drafting(pg, api, shot)
            scenario_exchange(pg, api, shot)
            scenario_windows(pg, api, shot, url)
            scenario_assembly(pg, api, shot)
            scenario_light_drawing(pg, api, shot)
            scenario_render_modes(pg, api, shot)
            scenario_render(pg, api, shot)
            scenario_save_open(pg, api, shot)
            scenario_close(pg, api, shot)
            scenario_recovery(pg, api, shot)
            scenario_appearance_open(pg, api, shot)
            scenario_keys(pg, api, shot)
            scenario_subassembly(pg, api, shot)
            scenario_place(pg, api, shot)
            scenario_tape(pg, api, shot)
            scenario_motions(pg, api, shot)
            scenario_finish(pg, api, shot)
            scenario_frame(pg, api, shot)
            scenario_photo(pg, api, shot)
            scenario_share(pg, api, shot)
            scenario_howto(pg, api, shot)
            scenario_desk(pg, api, shot)
            b.close()
    finally:
        api.close()
    assert not errors, errors
    print("UI 確認 OK:", OUT)


if __name__ == "__main__":
    main()
