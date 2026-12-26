"""ウォークスルーの画面の確認。寸法の決まった部屋を作り、ヘッドレスのブラウザで歩いて、ぶつかる場所などを寸法から計算した値と比べる。

    cargo build && cargo build -p agentcad-walk --example unpack
    python -m pytest -q walk/tests

部屋（mm。床の上面が 0）: 居間 x 0〜4000・z 0〜3000 と、厚さ 100 の壁の向こうの奥の部屋 z 3100〜5100。間に幅 800 の出入口と閉じたドア。
ブラウザの場所は環境変数 CHROME で選べる（ui_smoke.py と同じ）。
"""

import functools
import math
import os
import subprocess
import sys
import threading
from contextlib import contextmanager
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "scripts"), str(ROOT / "plugins" / "ai")]
from agent.modeling import Asm, Part, rect  # noqa: E402
from agentcad import AgentCAD, target_directory  # noqa: E402

BODY = 0.17  # 体の半径（walk.js の GIRTH）
NEAR = 0.003  # 当たりの計算のゆとり


def unpack(model, folder):
    name = "unpack.exe" if os.name == "nt" else "unpack"
    built = [target_directory() / profile / "examples" / name for profile in ("release", "debug")]
    exe = max((p for p in built if p.is_file()), key=lambda p: p.stat().st_mtime)
    subprocess.run([exe, model, folder], check=True, capture_output=True)


@pytest.fixture(scope="module")
def room(tmp_path_factory):
    """部屋を作り、画面のフォルダにする。"""
    folder = tmp_path_factory.mktemp("walk")
    colors = {"wall": "#f0f0f0", "oak": "#c8a376"}
    with AgentCAD() as api:
        shell = Part(api, "Shell", colors)
        shell.extrude("y", -100, 0, "床", "oak", rect(-100, -100, 4100, 5200))
        shell.extrude(
            "y", 0, 2400, "壁", "wall", rect(-100, -100, 4100, 5200), rect(0, 0, 4000, 3000), rect(0, 3100, 4000, 5100)
        )
        shell.cut("y", 0, 2000, "出入口", rect(1000, 2990, 1800, 3110))
        shell.extrude("y", 2400, 2500, "天井", "wall", rect(-100, -100, 4100, 5200))
        door = Part(api, "Door", colors)
        door.extrude("y", 10, 1990, "奥のドア", "oak", rect(1003, 3030, 1797, 3070))
        door.extrude("y", 900, 940, "奥のドアの取っ手", "wall", rect(1040, 2990, 1140, 3030))
        cabinet = Part(api, "Cabinet", colors)
        cabinet.extrude("y", 0, 800, "棚", "oak", rect(-300, -200, 300, 200))
        vase = Part(api, "Vase", colors)
        vase.extrude("y", 0, 200, "花瓶", "wall", rect(-50, -50, 50, 50))
        a = Asm(api, "Room")
        a.place(shell)
        a.place(door)
        a.place(cabinet, (2000, 0, 1500), name="棚", fixed=False)
        a.place(vase, (2100, 800, 1500), name="花瓶", fixed=False)
        for doc in (shell, door, cabinet, vase, a):
            api.call("doc.save", {"doc": doc.doc, "path": str(folder / f"{doc.name}.usda")})
    unpack(folder / "Room.usda", folder / "page")
    return folder / "page"


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


@pytest.fixture(scope="module")
def browser():
    with sync_playwright() as p:
        chrome = os.environ.get("CHROME")
        flags = ["--use-gl=angle", "--use-angle=metal" if sys.platform == "darwin" else "--use-angle=swiftshader"]
        b = p.chromium.launch(executable_path=chrome, args=[*flags, "--enable-unsafe-swiftshader"])
        yield b
        b.close()


@pytest.fixture(scope="module")
def site(tmp_path_factory):
    """60 m 四方の敷地に建つ、窓の無い小屋（真ん中から外れた所）。"""
    folder = tmp_path_factory.mktemp("site")
    with AgentCAD() as api:
        part = Part(api, "Site", {"wall": "#f0f0f0"})
        part.extrude("y", -100, 0, "地面", "wall", rect(-30000, -30000, 30000, 30000))
        part.extrude("y", 0, 2400, "壁", "wall", rect(19900, 9900, 25100, 15100), rect(20000, 10000, 25000, 15000))
        part.extrude("y", 2400, 2500, "屋根", "wall", rect(19900, 9900, 25100, 15100))
        a = Asm(api, "Land")
        a.place(part)
        for doc in (part, a):
            api.call("doc.save", {"doc": doc.doc, "path": str(folder / f"{doc.name}.usda")})
    unpack(folder / "Land.usda", folder / "page")
    return folder / "page"


@pytest.fixture
def page(room, browser):
    """開いて、使えるようになった画面。"""
    with opened(room, browser) as pg:
        yield pg


@contextmanager
def opened(room, browser):
    server = ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(room)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    context = browser.new_context(viewport={"width": 1000, "height": 700})
    pg = context.new_page()
    errors = []
    pg.on("pageerror", lambda e: errors.append(str(e)))
    pg.goto(f"http://127.0.0.1:{server.server_port}/index.html")
    ready(pg)
    yield pg
    context.close()
    server.shutdown()
    assert not errors


def ready(pg):
    pg.wait_for_function("window.walk", timeout=60000)


def at(pg, x, z, degrees, y=0.0):
    pg.evaluate(
        "([x, y, z, a]) => Object.assign(walk.me, { x, y, z, yaw: a, pitch: 0 })", [x, y, z, math.radians(degrees)]
    )


def walk(pg, seconds, key="KeyW"):
    """キーを押したまま、決まった時間だけ進める（画面の速さに左右されない）。"""
    pg.keyboard.down(key)
    pg.evaluate("(n) => { for (let i = 0; i < n; i++) walk.step(0.02); }", round(seconds / 0.02))
    pg.keyboard.up(key)
    return pg.evaluate("[walk.me.x, walk.me.z]")


def pose(pg, kind):
    return pg.evaluate("(k) => walk.layout.list.filter((s) => s.kind === k).map((s) => [s.x, s.y, s.z, s.a])", kind)


def click(pg, point):
    pg.mouse.click(*pg.evaluate("(p) => walk.project(p)", point))


def drag(pg, start, end):
    """つかんだ点 start（世界の座標）を、end の見えている場所まで運ぶ。"""
    a, b = (pg.evaluate("(p) => walk.project(p)", p) for p in (start, end))
    pg.mouse.move(*a)
    pg.mouse.down()
    pg.mouse.move(*b, steps=12)
    pg.mouse.up()


def test_walls_furniture_and_the_door(page):
    # yaw 0 = -Z、90 = -X、180 = +Z、-90 = +X
    at(page, 3, 0.8, -90)
    assert walk(page, 3) == pytest.approx([4 - BODY, 0.8], abs=NEAR)
    at(page, 0.5, 0.8, 90)
    assert walk(page, 3) == pytest.approx([BODY, 0.8], abs=NEAR)
    # 斜めに当たったら、壁に沿って滑る
    at(page, 3.5, 2.5, -45)
    x, z = walk(page, 1.5)
    assert x == pytest.approx(4 - BODY, abs=NEAR) and z < 1.5
    # 棚（x 1700〜2300）の側面で止まる
    at(page, 3.5, 1.5, 90)
    assert walk(page, 3) == pytest.approx([2.3 + BODY, 1.5], abs=NEAR)
    # 出入口から外れた所は通れない
    at(page, 3, 2.2, 180)
    assert walk(page, 3)[1] == pytest.approx(3 - BODY, abs=NEAR)
    assert page.evaluate("walk.doors.map((d) => [d.name, d.slides, d.t])") == [["奥のドア", False, 0]]
    # 出入口に向かって歩くと、ドアが開いて通れ、離れると閉まる
    at(page, 1.4, 2.2, 180)
    x, z = walk(page, 2.5)
    assert z > 3.1 + BODY and x == pytest.approx(1.4, abs=0.1)
    walk(page, 1.5)
    assert page.evaluate("walk.doors[0].t") == 0


def test_furniture_moves_against_the_wall_and_back(page):
    page.keyboard.press("Tab")
    page.evaluate("Object.assign(walk.orbit, { yaw: 0, pitch: 1.3, far: 9 })")
    click(page, [1.9, 0.8, 1.5])
    assert page.inner_text("#picked b") == "棚"
    # 壁の向こうまで引いても、壁に付いて止まる。上の花瓶もついてくる
    drag(page, [1.9, 0.8, 1.5], [3.95, 0.8, 1.5])
    [[x, y, z, a]], [[vx, vy, vz, _]] = pose(page, 0), pose(page, 1)
    assert (x, y, a) == (pytest.approx(4 - 0.3, abs=NEAR), pytest.approx(0, abs=1e-6), 0)
    assert (vx - x, vy - y, vz - z) == pytest.approx((0.1, 0.8, 0), abs=1e-6)
    # 90° 回すと、奥行きの半分だけ壁から離れていればよいので、押し戻されない
    page.keyboard.press("t")
    [[turned, _, _, a]] = pose(page, 0)
    assert abs(a) == pytest.approx(math.pi / 2) and turned == pytest.approx(x, abs=1e-6)
    # 壁ぎわで回し戻しても、壁に食い込まない
    drag(page, [turned, 0.8, z - 0.1], [4.2, 0.8, z - 0.1])  # 花瓶は手前に来ているので、その後ろをつかむ
    assert pose(page, 0)[0][0] == pytest.approx(4 - 0.2, abs=NEAR)
    page.keyboard.press("t")
    assert pose(page, 0)[0][0] == pytest.approx(4 - 0.3, abs=NEAR)
    # 複製と片付け（載っていた花瓶は床に落ちる）
    page.keyboard.press("c")
    assert len(pose(page, 0)) == 2
    page.keyboard.press("Control+z")
    click(page, [pose(page, 0)[0][0] + 0.15, 0.8, pose(page, 0)[0][2]])  # 半回転したので、花瓶は反対側
    page.keyboard.press("Delete")
    assert pose(page, 0) == [] and pose(page, 1)[0][1] == pytest.approx(0, abs=1e-6)
    # 5 回戻すと最初の配置
    for _ in range(5):
        page.keyboard.press("Control+z")
    assert pose(page, 0) == [[pytest.approx(2), pytest.approx(0, abs=1e-6), pytest.approx(1.5), 0]]
    assert page.is_disabled("#undo")


def test_three_plans_are_remembered(page):
    page.click("#plans button:nth-child(2)")
    page.keyboard.press("Tab")
    click(page, [1.9, 0.8, 1.5])
    page.click("[data-do=turn]")
    assert abs(pose(page, 0)[0][3]) == pytest.approx(math.pi / 2)
    page.reload()
    ready(page)
    assert abs(pose(page, 0)[0][3]) == pytest.approx(math.pi / 2)
    page.click("#plans button:nth-child(1)")
    assert pose(page, 0)[0][3] == 0


def test_vase_goes_on_and_off_the_cabinet(page):
    page.keyboard.press("Tab")
    page.evaluate("Object.assign(walk.orbit, { yaw: 0, pitch: 1.3, far: 9 })")
    click(page, [2.1, 1.0, 1.5])
    assert page.inner_text("#picked b") == "花瓶"
    drag(page, [2.1, 1.0, 1.5], [3.2, 0.2, 1.5])
    assert pose(page, 1)[0][1] == pytest.approx(0, abs=1e-6)
    x, _, z, _ = pose(page, 1)[0]
    drag(page, [x, 0.2, z], [1.9, 1.0, 1.5])
    assert pose(page, 1)[0][1] == pytest.approx(0.8, abs=1e-6)


def test_light_from_the_sky_and_none_in_a_closed_room(page):
    """屋根の上の面が受ける空の光は、空の明るさを半球で積分した値。窓の無い部屋には、外の光が入らない。"""
    top, inside = page.evaluate("""() => {
      const { data, size: m, low: lo, step } = walk.room.light, count = m[0] * m[1] * m[2];
      const read = (p, f) => { const [x, y, z] = p.map((v, k) => Math.floor((v - lo[k]) / step)), at = 4 * (x + m[0] * (y + m[1] * z) + f * count); return Array.from(data.slice(at, at + 4), (h) => (h ? 2 ** ((h >> 10) - 25) * (1024 + (h & 1023)) : 0)); };
      return [read([2, 2.9, 1.5], 2), read([3.4, 1.2, 0.6], 2)];
    }""")
    sky = page.evaluate("walk.room.light.sky")
    # 明るさ h + (z - h)√cosθ を cosθ の重みで積分: π(h + (z - h)·4/5)
    want = [math.pi * (h + (z - h) * 0.8) for h, z in zip(sky["horizon"], sky["zenith"])]
    assert top[:3] == pytest.approx(want, rel=0.03) and top[3] == 1
    assert max(inside[:3]) < 1e-3 and inside[3] == 1


def test_doors_stay_shut_when_the_clock_starts_early(page):
    """画面のコマの時刻が前の時刻より早くても、ドアは動かない（以前は引き戸が消えた）。"""
    page.add_init_script(
        "{ const real = requestAnimationFrame; let t = 0; window.requestAnimationFrame = (f) => real(() => f(t -= 20)); }"
    )
    page.reload()
    ready(page)
    page.wait_for_timeout(200)
    assert page.evaluate("walk.doors.map((d) => [d.t, ...d.place])") == [[0, 0, 0, 0, 0]]


def test_large_site_is_lit_around_the_roof(site, browser):
    """広い敷地では、屋根のある所のまわり 40 m 四方を計算する。窓の無い小屋の中は暗い。"""
    with opened(site, browser) as pg:
        light = pg.evaluate("(({ size, low, step }) => ({ size, low, step }))(walk.room.light)")
        assert light["step"] < 0.35
        for v, low, n, wide in zip((22.5, 1.2, 12.5), light["low"], light["size"], (40, 0, 40)):
            assert low + 1 < v < low + n * light["step"] - 1
            assert not wide or n * light["step"] == pytest.approx(wide, abs=light["step"])
        # はじめの場所も小屋の中
        x, z = pg.evaluate("[walk.me.x, walk.me.z]")
        assert 20 < x < 25 and 10 < z < 15
        assert pg.evaluate("walk.screen.brightness([22.5, 1.2, 12.5])") < 1e-3


def test_the_layout_is_saved_as_component_poses(page):
    """「配置を保存…」が渡す姿勢（mm）は、書き出したときの部品の姿勢を、動かした分だけ動かしたもの。"""
    sent = []

    def reply(route):
        sent.append(route.request.post_data_json)
        route.fulfill(json={"path": "C:\\置き場\\Room 案1.layout"})

    page.route("**/save", reply)
    parts = lambda: {(p["name"], p["copy"]): (p["position"], p["rotation"]) for p in sent[-1]["layout"]["parts"]}
    page.click("#save")
    page.wait_for_function("document.querySelector('#help').textContent.includes('Room 案1.layout')")
    assert sent[0]["name"] == "Room 案1" and sent[0]["layout"]["format"] == "agentcad.layout/1"
    still = [1, 0, 0, 0]
    assert parts() == {
        ("棚<1>", 0): (pytest.approx([2000, 0, 1500]), still),
        ("花瓶<1>", 0): (pytest.approx([2100, 800, 1500]), still),
    }

    # 棚を右へ 90° 回すと、棚の上の花瓶（中心から +X に 100）は +Z の側へ回る
    page.evaluate("walk.layout.picked = walk.layout.list[0]; walk.layout.turn(90)")
    half = math.sqrt(0.5)
    page.keyboard.press("Control+s")
    page.wait_for_function("!document.querySelector('#save').disabled")
    turned = pytest.approx([half, 0, -half, 0])
    assert parts() == {
        ("棚<1>", 0): (pytest.approx([2000, 0, 1500], abs=1e-6), turned),
        ("花瓶<1>", 0): (pytest.approx([2000, 800, 1600], abs=1e-6), turned),
    }

    # 花瓶を片付けて、棚を複製
    page.evaluate("walk.layout.picked = walk.layout.list[1]; walk.layout.remove()")
    assert page.evaluate("walk.layout.picked = walk.layout.list[0]; walk.layout.copy()")
    page.click("#save")
    page.wait_for_function("!document.querySelector('#save').disabled")
    assert sent[-1]["layout"]["removed"] == ["花瓶<1>"] and set(parts()) == {("棚<1>", 0), ("棚<1>", 1)}
