"""README の、機能を紹介する画面を撮る。作例を小窓の画面で開き、マウスとキーで実際に操作して撮る。

python Data/take_feature_screenshots.py [名前 …]（playwright と pillow が要る。名前を省くと全部）
CAD データは保存しない。画像は docs/images/features、小さい画像は docs/images/thumbs。
ブラウザを選ぶときは、環境変数 CHROME に実行ファイルの場所を入れる。
"""

import io
import os
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from sample_kit import Desk

IMAGES = os.path.join(HERE, "..", "docs", "images")
SCALE = float(os.environ.get("SCALE", 2))  # 下見は 1
SCENES = {}


def scene(folder, windows):
    """作例のフォルダと、開く CAD データ（一覧なら最大化、{名前: 場所} なら並べる）。関数の名前が画像の名前になる。"""

    def add(f):
        SCENES[f.__name__] = folder, windows, f
        return f

    return add


class Screen(Desk):
    """手前の CAD データ（name）を操作する。"""

    name = None

    def load(self, name):
        return STARTS[name](self.api) if name in STARTS else super().load(name)

    def at(self, name):
        self.name = name
        return self

    @property
    def ui(self):
        return self.inner(self.name)

    def js(self, code, arg=None):
        return self.ui.locator("body").evaluate(
            f"(_, arg) => {{ const cad = window.__agentcad, v = cad.viewer; {code} }}", arg
        )

    def cmd(self, selector):
        """ツールバーのボタン（隠れていれば、先にそのタブを開く）。"""
        self.js(
            """const p = document.querySelector(arg)?.closest(".cm-panel");
            if (p?.hidden) document.querySelector(`#cm-tabs [data-tab=${p.dataset.panel}]`).click();""",
            selector,
        )
        self.ui.locator(selector).click()
        self.wait(0.4)

    def view(self, yaw, pitch, zoom=1.0, target=None, section=None):
        """向きを変えて全体を入れ、zoom 倍に寄る。"""
        self.js(
            """v.sectionGizmo = false; if (arg.section) v.setSection(arg.section);
            v.yaw = arg.yaw; v.pitch = arg.pitch; v.fit();""",
            dict(yaw=yaw, pitch=pitch, section=section),
        )
        self.wait(0.7)
        self.js(
            "v.animateTo({ yaw: arg.yaw, pitch: arg.pitch, target: arg.target || [...v.target], dist: v.dist / arg.zoom }, 0); v.redraw();",
            dict(yaw=yaw, pitch=pitch, zoom=zoom, target=target),
        )
        self.wait(0.4)

    def row(self, label):
        """ツリーの行。"""
        r = self.ui.locator("#tree li.item").filter(has_text=label).first
        r.scroll_into_view_if_needed()
        return r

    def edit_sketch(self, label):
        """フィーチャーのスケッチを編集する（ツリーで開いて、ダブルクリック）。"""
        self.row(label).locator(".fold").click()
        self.ui.locator("#tree li.item.child").first.locator(".name").dblclick()
        self.wait(1)

    def fold(self, k):
        """スケッチを使っているフィーチャーの、k 番目の行。"""
        return self.ui.locator("#tree li.item:not(.plane):not(.child)").filter(has=self.page.locator(".fold")).nth(k)

    def uv(self, u, v):
        """スケッチの点 → 画面の位置。"""
        return self.js(
            "const r = v.canvas.getBoundingClientRect(), q = cad.sketch.s(...arg); return [r.left + q[0], r.top + q[1]];",
            [u, v],
        )

    def tap(self, x, y):
        self.page.mouse.move(x - 2, y - 2)
        self.page.mouse.move(x, y)
        self.wait(0.25)
        self.page.mouse.click(x, y)
        self.wait(0.4)

    def xy(self, p):
        """形の上の点 → 画面の位置。"""
        x, y = self.js(
            "const r = v.canvas.getBoundingClientRect(), q = v.project(arg); return [r.left + q[0], r.top + q[1]];",
            list(p),
        )
        return x, y

    def click(self, p, **kw):
        x, y = self.xy(p)
        self.page.mouse.move(x - 2, y - 2)
        self.page.mouse.move(x, y)
        self.wait(0.25)
        self.page.mouse.click(x, y, **kw)
        self.wait(0.4)

    def drag(self, p, dx, dy, release=True):
        x, y = self.xy(p)
        self.page.mouse.move(x, y)
        self.wait(0.2)
        self.page.mouse.down()
        self.page.mouse.move(x + dx, y + dy, steps=12)
        self.wait(0.4)
        if release:
            self.page.mouse.up()

    def shot(self, name):
        self.wait(0.8)
        im = Image.open(io.BytesIO(self.page.screenshot())).convert("RGB")
        for folder, width, quality in (("features", im.width, 86), ("thumbs", 800, 82)):
            os.makedirs(os.path.join(IMAGES, folder), exist_ok=True)
            small = im if width == im.width else im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
            small.save(os.path.join(IMAGES, folder, name + ".webp"), quality=quality, method=6)
        print("撮影:", name, flush=True)


# ---------------------------------------------------------------- 基本の操作（新しい部品で）
def block(name, w, h, depth, holes=(), extrude=True):
    """幅 w・高さ h の板。holes = [(x, y, 半径), …] のスケッチから始める。"""

    def start(api):
        doc = api.call("doc.new", {"name": name})["doc"]
        call = lambda m, **p: api.call(m, {"doc": doc, **p})
        call("sketch.new", plane={"plane": "Front"})
        call("sketch.add", kind="rect", points=[[0, 0], [w, h]])
        for x, y, r in holes:
            call("sketch.add", kind="circle", points=[[x, y], [x + r, y]])
        if extrude:
            call("sketch.end")
            call("feature.add", type="extrude", sketch="Sketch1", distance=depth)
        return doc

    return start


def tape_line(name, items, **p):
    """リールとプーリーを並べて、テープを掛ける。items = [(半径, 幅, 位置, 軸, 色, つば, 通り道の設定), …]。つば = 付ける側。"""

    def start(api):
        doc, stops = api.call("asm.new", {"name": name})["doc"], []
        for i, (radius, width, at, axis, color, flanges, more) in enumerate(items):
            part = api.call("doc.new", {"name": f"P{i + 1}"})["doc"]
            call = lambda m, part=part, **p: api.call(m, {"doc": part, **p})
            for k, (r, z0, z1) in enumerate([(radius, 0, width), *((radius + f, z, z + 3) for f, z in flanges)]):
                plane = call("feature.add", type="plane", base={"plane": "Front"}, offset=abs(z0), reverse=z0 < 0)
                call("sketch.new", plane={"feature": plane["created"][0]})
                call("sketch.add", kind="circle", points=[[0, 0], [r, 0]])
                sketch = call("sketch.end")["tree"][-1]["id"]
                made = call("feature.add", type="extrude", sketch=sketch, distance=z1 - z0)["created"]
                call("appearance.set", color=color if k == 0 else "#3d4650", features=made)
            # Z を軸の向きに回す四元数。幅の中央が at に来るように置く
            q = [1 + axis[2], -axis[1], axis[0], 0]
            put = [a - d * width / 2 for a, d in zip(at, axis)]
            st = api.call("asm.add", {"doc": doc, "part": part, "position": put, "rotation": q, "fixed": True})
            faces = api.call("doc.faces", {"doc": part})
            face = next(f["name"] for f in faces if f["kind"] == "cylinder" and f["name"].startswith("Extrude1/"))
            stops.append({"comp": st["components"][-1]["id"], "face": face, **more})
        api.call("asm.tape", {"doc": doc, "stops": stops, **p})
        return doc

    return start


def frame(name, section=None, end=(300, 800, 400)):
    """箱に、中段の 4 本と筋交いの線を足した架台。section が無ければ、線だけ。"""

    def start(api):
        doc = api.call("doc.new", {"name": name})["doc"]
        api.call("feature.add", {"doc": doc, "type": "wire"})
        sketch = {"doc": doc, "id": "Sketch3D1"}
        api.call("wire.box", {**sketch, "size": [600, 800, 400]})
        corners = [[0, 300, 0], [600, 300, 0], [600, 300, 400], [0, 300, 400]]

        def post(p):
            """足もとが p の真下にある支柱。"""
            state = api.call("wire.state", sketch)
            foot = next(q["id"] for q in state["points"] if q["at"] == [p[0], 0, p[2]])
            return next(x["id"] for x in state["lines"] if x["axis"] == "y" and foot in x["ends"])

        on = [{"at": p, "on": post(p)} for p in corners]
        for i in range(4):
            api.call("wire.draw", {**sketch, "from": on[i], "to": on[(i + 1) % 4], "axis": "xz"[i % 2]})
        state = api.call("wire.state", sketch)
        at = {tuple(q["at"]): q["id"] for q in state["points"]}
        api.call("wire.measure", {**sketch, "between": [at[0, 0, 400], at[0, 300, 400]], "axis": "y"})
        rail = next(x["id"] for x in state["lines"] if {at[0, 800, 400], at[600, 800, 400]} == set(x["ends"]))
        if section:
            brace = {"from": {"at": [0, 500, 400], "on": post([0, 0, 400])}, "to": {"at": list(end), "on": rail}}
            api.call("wire.draw", {**sketch, **brace})
            api.call("feature.add", {"doc": doc, "type": "frame", "sketch": "Sketch3D1"})
            api.call("frame.set", {"doc": doc, "id": "Frame1", "section": {"standard": section}})
        return doc

    return start


def rim(api):
    """四角の枠。左上のほかの 3 つの角は、45° の留め。"""
    doc = api.call("doc.new", {"name": "Rim"})["doc"]
    api.call("feature.add", {"doc": doc, "type": "wire"})
    around = [[0, 0, 0], [420, 0, 0], [420, 260, 0], [0, 260, 0]]
    for i in range(4):
        ends = {"from": {"at": around[i]}, "to": {"at": around[(i + 1) % 4]}, "axis": "xy"[i % 2]}
        api.call("wire.draw", {"doc": doc, "id": "Sketch3D1", **ends})
    api.call("feature.add", {"doc": doc, "type": "frame", "sketch": "Sketch3D1"})
    nodes = api.call("frame.state", {"doc": doc, "id": "Frame1"})["nodes"]
    miters = {n["id"]: {"miter": True} for n in nodes if n["at"] != [0, 260, 0]}
    api.call("frame.set", {"doc": doc, "id": "Frame1", "joints": miters})
    return doc


def hood(framed):
    """斜めの前面の立体。`framed` なら、その辺に材を付ける。"""

    def start(api):
        doc = api.call("doc.new", {"name": "Around" if framed else "Solid"})["doc"]
        api.call("sketch.new", {"doc": doc, "plane": {"plane": "Front"}})
        corners = [[0, 0], [600, 0], [600, 400], [300, 800], [0, 800]]
        api.call("sketch.add", {"doc": doc, "kind": "polyline", "points": corners})
        api.call("sketch.end", {"doc": doc})
        api.call("feature.add", {"doc": doc, "type": "extrude", "sketch": "Sketch1", "distance": 400})
        if framed:
            api.call("feature.add", {"doc": doc, "type": "frame"})
        return doc

    return start


REEL, ROLL, DRUM = "#59636e", "#4a7fb5", "#8fa6b8"
X, Z = (1, 0, 0), (0, 0, 1)
BACK, BOTH = [(45, -3)], [(6, -3), (6, 34)]

STARTS = {
    # 90° ひねって、軸の向きを変える
    "TwistLine": tape_line(
        "TwistLine",
        [
            (40, 32, (0, 0, 0), Z, REEL, BACK, {"wound": 40_000}),
            (20, 34, (150, 90, 0), Z, ROLL, BOTH, {}),
            (20, 34, (270, -10, 0), Z, ROLL, BOTH, {}),
            (20, 34, (290.1, 290, -20.1), X, ROLL, BOTH, {}),
            (40, 32, (290.1, 200, -240), X, REEL, BACK, {"wound": 20_000}),
        ],
    ),
    # ドラムにらせんに巻く
    "HelixLine": tape_line(
        "HelixLine",
        [
            (40, 32, (-280, 0, -80), Z, REEL, BACK, {"wound": 40_000}),
            (60, 260, (0, 0, 0), Z, DRUM, [], {"turns": 3}),
            (40, 32, (280, 0, 80), Z, REEL, BACK, {"wound": 20_000}),
        ],
    ),
    "Box": lambda api: api.call("doc.new", {"name": "Box"})["doc"],
    "Lines": frame("Lines"),
    "Stand": frame("Stand", "slot8-30x30"),
    "Rim": rim,
    "Solid": hood(False),
    "Around": hood(True),
    "Slot30": frame("Slot30", "slot8-30x30"),
    "Slot40x80": frame("Slot40x80", "slot10-40x80"),
    "Tube50": frame("Tube50", "tube-50x50"),
    "Bracket": block("Bracket", 90, 50, 12, [(20, 25, 7), (68, 25, 13)], extrude=False),
    "HolePlate": block("HolePlate", 90, 55, 14),
    "Tray": block("Tray", 100, 60, 35),
}


@scene("", ["Bracket"])
def basic_sketch(s):
    s.at("Bracket").js("v.animateTo({ target: [47, 23, 0], dist: 50 / Math.tan(v.fovy / 2) }, 0); v.redraw();")
    s.cmd("#cmd [data-tool=dim]")
    for pick, put, value in (((45, 0), (45, -9), "90"), ((90, 40), (100, 25), "50"), ((20, 32), (8, 41), "14")):
        s.tap(*s.uv(*pick))
        s.tap(*s.uv(*put))
        s.ui.locator(".dim-editor").fill(value)
        s.page.keyboard.press("Enter")
        s.wait(0.5)
    s.tap(*s.uv(68, 38))
    s.tap(*s.uv(82, 45))
    s.ui.locator(".dim-editor").fill("=14 * 2")


@scene("", ["HolePlate"])
def basic_hole(s):
    s.at("HolePlate").view(0, 0)
    s.click([45, 27, 14])
    s.cmd("#btn-hole")
    for x in (20, 70):
        s.click([x, 27, 14])
    s.ui.locator("#btn-sketch-end").click()
    s.wait(1)
    s.ui.locator("#prop select[data-opt=size]").select_option("M10")
    s.wait(0.5)
    s.view(30, 28)


@scene("", ["Tray"])
def basic_shell(s):
    s.at("Tray").view(30, 38)
    s.click([50, 60, 17])
    s.cmd("#btn-shell")
    s.wait(0.5)


# ---------------------------------------------------------------- ロケット
@scene("Rocket", {"Pad_asm": [0, 0, 0.5, 0.58], "Ship": [0, 0.58, 0.5, 0.42], "Pad_drawing": [0.5, 0, 0.5, 1]})
def rocket_windows(s):
    s.at("Pad_asm").view(35, 14)
    s.at("Ship").view(30, 12)
    s.front("Pad_asm")


@scene("Rocket", ["GridFin"])
def rocket_dims(s):
    s.at("GridFin").view(30, 25)
    s.fold(0).locator(".name").dblclick()


@scene("Rocket", ["Rocket_drawing"])
def rocket_drawing(s):
    s.at("Rocket_drawing")


# ---------------------------------------------------------------- 車
@scene("SportsCar", ["Body"])
def car_loft(s):
    s.at("Body").view(35, 24, 1.15)
    s.row("車体").click(button="right")
    s.ui.locator("#ctx-menu button", has_text="ここまでロールバック").click()
    s.wait(1)
    tree = s.js("return cad.app.state.tree.map((t) => t.name)")
    s.api.call("rollback.set", {"doc": s.docs["Body"], "index": tree.index("車体")})  # 作る直前
    for k in range(17, 37):  # 車体の断面
        s.api.call("sketch.visible", {"doc": s.docs["Body"], "feature": f"Sketch{k}", "visible": True, "_mesh": False})
    s.wait(2.5)


@scene("SportsCar", ["Car_asm"])
def car_variable(s):
    s.at("Car_asm").view(28, 20)
    cell = s.ui.locator("#asm-left input[value='14'], #vars input, #asm-vars input").first
    cell.scroll_into_view_if_needed()
    cell.fill("30")
    cell.press("Enter")
    s.wait(1.5)


@scene("SportsCar", ["WheelF"])
def car_appearance(s):
    s.at("WheelF").view(35, 15)
    s.fold(2).click(button="right")
    s.ui.locator("#ctx-menu button", has_text="外観").first.click()


@scene("SportsCar", {"Body": [0, 0, 0.5, 1], "Car_asm": [0.5, 0, 0.5, 1]})
def car_paint(s):
    """屋根と車体を青にして、アセンブリも更新し、パレットをもう一度開いたところ。"""

    def palette(label):
        s.row(label).click(button="right")
        s.ui.locator("#ctx-menu button", has_text="外観").first.click()
        s.wait(0.4)

    s.at("Car_asm").view(42, 16, 1.2)
    s.front("Body")
    s.at("Body").view(42, 16, 1.2)
    for label in ("屋根", "車体"):
        palette(label)
        s.ui.locator("#ctx-menu .pal-sw[title='#2f4f8f']").click()
        s.wait(1.5)
    s.front("Car_asm")
    s.wait(1)
    s.inner("Car_asm").locator("button", has_text="はい").first.click()
    s.wait(3)
    s.front("Body")
    palette("車体")


@scene("SportsCar", ["BodyMulticolor"])
def car_paint_face(s):
    s.at("BodyMulticolor").view(75, 20, 1.15)
    s.click((878, 300, 60), button="right")
    s.ui.locator("#ctx-menu button", has_text="この面の色").click()


# ---------------------------------------------------------------- 戦闘機
@scene("FighterJet", {"Jet_asm": [0, 0, 0.5, 1], "Jet_flight": [0.5, 0, 0.5, 1]})
def jet_compare(s):
    s.at("Jet_asm").view(35, 20, 1.35)
    s.at("Jet_flight").view(35, 20, 1.35)


@scene("FighterJet", ["Body"])
def jet_section(s):
    s.at("Body").view(28, 20, 1.6)
    s.cmd("#btn-section")
    s.ui.locator("#sec-offset").fill("1500")


@scene("FighterJet", ["FinTextL"])
def jet_text(s):
    s.at("FinTextL")
    s.edit_sketch("文字")


# ---------------------------------------------------------------- ピアノ
@scene("GrandPiano", ["GrandPiano_asm"])
def piano_mate(s):
    s.at("GrandPiano_asm").view(-30, 20)
    s.ui.locator("#asm-mates .name", has_text="角度").first.click()


@scene(
    "GrandPiano",
    {"GrandPiano_asm": [0, 0, 0.5, 1], "Action_asm": [0.5, 0, 0.5, 0.5], "Keyboard_asm": [0.5, 0.5, 0.5, 0.5]},
)
def piano_subassembly(s):
    s.at("GrandPiano_asm").view(-30, 24)
    s.at("Action_asm").view(-40, 25)
    s.at("Keyboard_asm").view(-30, 35)
    s.front("GrandPiano_asm")


@scene("GrandPiano", ["Plate"])
def piano_fillet(s):
    s.at("Plate").view(-25, 45)
    s.ui.locator("#tree li.item", has_text="丸み").first.locator(".name").click()


# ---------------------------------------------------------------- エンジン
@scene("RadialEngine", ["Engine_core"])
def engine_motion(s):
    s.at("Engine_core").view(12, 8, 1.15, section={"normal": [0, 0, 1], "offset": 0})
    s.cmd("#btn-asm-motion")
    s.drag([0, 172, 0], 0, 60)


@scene("RadialEngine", ["Pipes"])
def engine_sweep(s):
    s.at("Pipes").view(-150, 20)
    s.row("排気管").locator(".name").click()


@scene("RadialEngine", ["Crankcase"])
def engine_pattern(s):
    s.at("Crankcase").view(35, 22)
    s.row("シリンダーの穴の配列").locator(".name").click()


# ---------------------------------------------------------------- 懐中時計
@scene("PocketWatch", ["EscapeWheel"])
def watch_sketch(s):
    s.at("EscapeWheel")
    s.edit_sketch("ガンギ車")


@scene("PocketWatch", ["MainPlate"])
def watch_rollback(s):
    s.at("MainPlate").view(30, 35)
    ids = s.ui.locator("#tree li.item:not(.plane):not(.child)")
    ids.nth(8).click(button="right")
    s.ui.locator("#ctx-menu button", has_text="ここまでロールバック").click()


@scene("PocketWatch", ["Watch_movement"])
def watch_hide(s):
    s.at("Watch_movement").view(20, 40, 1.15)
    for part in ("TrainBridge", "BarrelBridge"):
        s.ui.locator("#asm-comps li", has_text=part).first.locator("[data-act=hide]").click()
        s.wait(0.8)


# ---------------------------------------------------------------- 機関車


@scene("Locomotive", ["Driver"])
def loco_measure(s):
    s.at("Driver").view(25, 12)
    s.cmd("#btn-measure")
    s.ui.locator("#btn-filter").click()
    s.ui.locator("#filter-menu [data-filter=edge]").click()
    s.click([20, 4, 62])  # クランクピンの縁
    s.click([-4.243, 4.243, 45])  # 車軸の縁


# ---------------------------------------------------------------- 太陽系儀
@scene("Orrery", ["Base"])
def orrery_revolve(s):
    s.at("Base").view(30, 25)
    s.row("ろくろ引きの台").locator(".name").dblclick()


@scene("Orrery", ["Saturn"])
def orrery_mass(s):
    s.at("Saturn").view(30, 20)
    s.cmd("#btn-massprops")


@scene("Orrery", ["Drive_Saturn"])
def orrery_gear(s):
    s.at("Drive_Saturn").view(30, 40)
    s.fold(0).locator(".name").click()


# ---------------------------------------------------------------- マンション
@scene("Mansion", ["Floor_asm"])
def mansion_section(s):
    s.at("Floor_asm").view(-20, 55, 1.2)
    s.cmd("#btn-section")
    s.ui.locator("#section-panel [data-sec=Top]").click()
    low = float(s.ui.locator("#sec-range").get_attribute("min"))
    s.ui.locator("#sec-offset").fill(f"{low + 1500:.0f}")


@scene("Mansion", ["Mansion_asm"])
def mansion_modes(s):
    s.at("Mansion_asm").view(-30, 18, 1.5)
    s.ui.locator("#btn-style").click()


@scene("SportsCar", ["Car_asm"])
def car_render(s):
    s.at("Car_asm").view(35, 16, 1.5)
    s.js("document.querySelector('#menu-lines [data-lines=\"0\"]').click();")
    rendered(s)


@scene("Unit", ["Layout_asm"])
def unit_render(s):
    s.at("Layout_asm").view(20, 58, 1.3)
    s.js("document.querySelector('#menu-lines [data-lines=\"0\"]').click();")
    rendered(s)


@scene("SportsCar", ["Car_asm"])
def car_lines(s):
    s.at("Car_asm").view(35, 16, 1.5)
    s.js("document.querySelector('#menu-shadow').click();")
    rendered(s)


@scene("Gearbox", ["Gearbox_asm"])
def gearbox_lines(s):
    s.at("Gearbox_asm").view(40, 25, 1.2)
    rendered(s)


def rendered(s):
    """簡易レンダリングに替え、仕上がるまで待つ。"""
    s.js("document.querySelector('#style-menu [data-style=render]').click();")
    for _ in range(120):
        s.wait(0.5)
        if s.js("return v.render.count === v.render.samples && !v._dirty && !v._fetching && !v.scene.missing.size;"):
            return
    raise TimeoutError("簡易レンダリングが仕上がりません")


@scene("Mansion", ["Mansion_drawing"])
def mansion_drawing(s):
    s.at("Mansion_drawing")


# ---------------------------------------------------------------- 住戸
@scene("Unit", ["Unit_drawing"])
def unit_drawing(s):
    s.at("Unit_drawing")


@scene("Unit", ["Living"])
def unit_shortcuts(s):
    s.at("Living").view(-25, 40)
    x, y = s.xy([0, 0, 0])
    box = s.ui.locator("#view").bounding_box()
    s.page.mouse.move(box["x"] + box["width"] * 0.3, box["y"] + box["height"] * 0.25)
    s.page.keyboard.press("s")


@scene("Unit", ["Unit_asm"])
def unit_export(s):
    s.at("Unit_asm").view(-25, 40, 1.1, section={"normal": [0, 1, 0], "offset": 1800})
    s.ui.locator("#btn-save-menu").click()


# ---------------------------------------------------------------- ロボット
@scene("Robot", ["Robot_asm"])
def robot_drag(s):
    s.at("Robot_asm").view(30, 12, 1.1)
    hand = s.js("return cad.asm.comp('HandL<1>').matrix")
    s.drag([hand[3], hand[7], hand[11]], 40, -150, release=False)


@scene("Robot", ["Torso"])
def robot_face(s):
    s.at("Torso").view(30, 15)
    box = s.ui.locator("#view").bounding_box()
    s.page.mouse.move(box["x"] + box["width"] * 0.56, box["y"] + box["height"] * 0.55)
    s.wait(0.4)
    s.page.mouse.click(box["x"] + box["width"] * 0.56, box["y"] + box["height"] * 0.55, button="right")


@scene("Robot", ["Robot_asm"])
def robot_style(s):
    s.at("Robot_asm").view(30, 12, 1.1)
    s.ui.locator("#btn-style").click()
    s.ui.locator("#style-menu [data-style=hlr]").click()
    s.wait(1)


# ---------------------------------------------------------------- 減速機
@scene("Gearbox", ["Gearbox_asm"])
def gearbox_interference(s):
    s.at("Gearbox_asm").view(35, 20, 1.2, section={"normal": [1, 0, 0], "offset": 0})
    s.cmd("#btn-interference")
    s.ui.locator("#interf-table tr").first.click()


@scene("Gearbox", ["RingGear"])
def gearbox_sketch(s):
    s.at("RingGear")
    s.edit_sketch("内歯")
    s.js("v.animateTo({ target: [0, 52, 40], dist: 17 / Math.tan(v.fovy / 2) }, 0); v.redraw();")


# ---------------------------------------------------------------- テープ
@scene("", ["TwistLine"])
def tape_twist(s):
    s.at("TwistLine").view(-35, 22, 1.15)
    s.ui.locator("#asm-comps .name", has_text="テープ").click()
    s.wait(1)


@scene("", ["HelixLine"])
def tape_helix(s):
    s.at("HelixLine").view(25, 25, 1.3)
    rendered(s)


# ---------------------------------------------------------------- アルミフレーム
@scene("", ["Box"])
def frame_box(s):
    """「フレーム」を押した直後: 箱の 12 本の辺に材が付き、幅・高さ・奥行の寸法が出ている。"""
    s.at("Box")
    s.cmd("#btn-frame")
    s.wait(1.5)
    s.view(32, 22, 0.92)
    s.wait(3)


@scene("", {"Solid": [0, 0, 0.42, 1], "Around": [0.42, 0, 0.58, 1]})
def frame_solid(s):
    """押し出した立体と、その辺に材を付けたもの。"""
    s.at("Solid").view(32, 22, 1.1, target=[300, 400, 200])
    s.front("Around")
    s.at("Around").view(32, 22, 1.1, target=[300, 400, 200])
    s.row("Frame1").dblclick()
    s.wait(3)


@scene("", ["Lines"])
def frame_lines(s):
    """3D スケッチの編集中: 支柱の途中から、斜めの線を引いているところ。"""
    s.at("Lines")
    s.row("Sketch3D1").dblclick()
    s.wait(1.2)
    s.view(32, 22, 0.92)
    s.ui.locator("[data-wire=line]").click()
    s.click([0, 500, 400])
    s.page.mouse.move(*s.xy([300, 800, 400]))
    s.wait(0.5)


@scene("", ["Stand"])
def frame_joint(s):
    """接続部を選び、横材を先に通したところ。"""
    s.at("Stand").view(32, 24, 2.3, target=[110, 700, 380])
    s.row("Frame1").click()
    s.wait(1)
    s.click([0, 800, 400])
    s.wait(0.5)
    s.ui.locator("#frame-node li", has_text="横材").locator("button").click()
    s.wait(1)
    s.page.mouse.move(*s.xy([-60, 560, 400]))


@scene("", ["Rim"])
def frame_miter(s):
    """同じ枠の、突き当てと 45° の留め。"""
    s.at("Rim").view(20, 24, 1)
    s.row("Frame1").click()
    s.wait(1)
    s.click([420, 260, 0])
    s.wait(1)


@scene("", {"Slot30": [0, 0, 0.34, 1], "Slot40x80": [0.34, 0, 0.33, 1], "Tube50": [0.67, 0, 0.33, 1]})
def frame_swap(s):
    """同じ線の断面だけを差し替えた 3 つ。"""
    for name in ("Tube50", "Slot40x80", "Slot30"):
        s.front(name)
        s.at(name).view(32, 24, 1.25, target=[300, 480, 200])


def main():
    names = sys.argv[1:] or list(SCENES)
    for name in names:
        folder, windows, run = SCENES[name]
        with Screen(os.path.join(HERE, folder), windows, size=(1440, 810), scale=SCALE) as s:
            try:
                run(s)
            finally:
                s.shot(name)


if __name__ == "__main__":
    main()
