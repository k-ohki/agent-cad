"""写真の下絵（D181）。計算そのものは `core/agentcad_photo/tests`。ここでは、写真を作って API から通す。

写真は、位置の分かっているカメラで直方体（幅 60・奥行 40・高さ 30）を写したもの。正解は、どれも投影の式から決まる。
"""

import base64
import math
import struct
import zlib

import numpy as np
import pytest
from helpers import App, RpcError

SIZE = (600, 800)
FOCAL = 700.0
FRONT = {"plane": "Front"}

# 縦に持って撮った JPEG（中の画素は 32 × 16 で、向きの印が 6）。正しい向きでは 16 × 32 で、上が赤、下が青。
# 撮影の情報に、メーカーの名前（SECRET-MAKER）・位置・35 mm 判での焦点距離 26 mm が入っている
UPRIGHT = base64.b64decode(
    "/9j/4AAQSkZJRgABAQAAAQABAAD/4QCcRXhpZgAATU0AKgAAAAgABAEPAAIAAAANAAAAPgESAAMAAAABAAYAAIdpAAQAAAABAAAA"
    "TIglAAQAAAABAAAAXgAAAABTRUNSRVQtTUFLRVIAAAABpAUAAwAAAAEAGgAAAAAAAAACAAEAAgAAAAJOAAAAAAIABQAAAAMAAAB8"
    "AAAAAAAAACMAAAABAAAAAQAAAAEAAAACAAAAAf/bAEMAAwICAwICAwMDAwQDAwQFCAUFBAQFCgcHBggMCgwMCwoLCw0OEhANDhEO"
    "CwsQFhARExQVFRUMDxcYFhQYEhQVFP/bAEMBAwQEBQQFCQUFCRQNCw0UFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQU"
    "FBQUFBQUFBQUFBQUFBQUFP/AABEIABAAIAMBIgACEQEDEQH/xAAfAAABBQEBAQEBAQAAAAAAAAAAAQIDBAUGBwgJCgv/xAC1EAAC"
    "AQMDAgQDBQUEBAAAAX0BAgMABBEFEiExQQYTUWEHInEUMoGRoQgjQrHBFVLR8CQzYnKCCQoWFxgZGiUmJygpKjQ1Njc4OTpDREVG"
    "R0hJSlNUVVZXWFlaY2RlZmdoaWpzdHV2d3h5eoOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU"
    "1dbX2Nna4eLj5OXm5+jp6vHy8/T19vf4+fr/xAAfAQADAQEBAQEBAQEBAAAAAAAAAQIDBAUGBwgJCgv/xAC1EQACAQIEBAMEBwUE"
    "BAABAncAAQIDEQQFITEGEkFRB2FxEyIygQgUQpGhscEJIzNS8BVictEKFiQ04SXxFxgZGiYnKCkqNTY3ODk6Q0RFRkdISUpTVFVW"
    "V1hZWmNkZWZnaGlqc3R1dnd4eXqCg4SFhoeIiYqSk5SVlpeYmZqio6Slpqeoqaqys7S1tre4ubrCw8TFxsfIycrS09TV1tfY2dri"
    "4+Tl5ufo6ery8/T19vf4+fr/2gAMAwEAAhEDEQA/APEqKKK/Kj+/TyGiiiv9Uj/No//Z"
)


class Shot:
    """`eye` から `to` を見るカメラ。"""

    def __init__(self, eye, to=(30, 15, 0)):
        self.eye = np.array(eye, float)
        ahead = np.array(to, float) - self.eye
        ahead /= np.linalg.norm(ahead)
        right = np.cross(ahead, [0, 1, 0])
        right /= np.linalg.norm(right)
        self.turn = np.array([right, np.cross(ahead, right), ahead])

    def px(self, p):
        x, y, z = self.turn @ (np.array(p, float) - self.eye)
        return [FOCAL * x / z + SIZE[0] / 2, FOCAL * y / z + SIZE[1] / 2]

    def picture(self):
        """正面（z = 0）に、10 きざみの市松模様（u・v の偶奇で明るさが変わる）。"""
        x, y = np.meshgrid(np.arange(SIZE[0]) + 0.5, np.arange(SIZE[1]) + 0.5)
        rays = np.stack([(x - SIZE[0] / 2) / FOCAL, (y - SIZE[1] / 2) / FOCAL, np.ones_like(x)], -1) @ self.turn
        hit = self.eye + rays * (-self.eye[2] / rays[..., 2])[..., None]
        dark = (np.floor(hit[..., 0] / 10) + np.floor(hit[..., 1] / 10)) % 2 == 0
        return np.where(dark, 60, 180).astype(np.uint8)


LEFT, RIGHT, ABOVE = Shot((-60, 60, 150)), Shot((130, 40, 140)), Shot((40, 150, 120))
# 直方体の角（z = 0 が手前の面）と、上の面の印
SPOTS = {f"{x},{y},{z}": (x, y, z) for x in (0, 60) for y in (0, 30) for z in (0, -40)} | {
    "mark": (20, 30, -15),
    "dot": (45, 30, -25),
}


def png(gray, extra=b""):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    h, w = gray.shape
    rows = b"".join(b"\0" + row.tobytes() for row in gray)
    head = struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0)
    body = chunk(b"IHDR", head) + extra + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b"")
    return b"\x89PNG\r\n\x1a\n" + body


def pixels(data):
    """本体の返す PNG（RGB。行ごとの詰め方は 5 種類）を読む。"""
    at, body, size = 8, b"", None
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at : at + 8])
        if kind == b"IHDR":
            size = struct.unpack(">II", data[at + 8 : at + 16])
        if kind == b"IDAT":
            body += data[at + 8 : at + 8 + n]
        at += n + 12
    w, h = size
    raw = np.frombuffer(zlib.decompress(body), np.uint8).reshape(h, 1 + 3 * w)
    out = np.zeros((h + 1, w + 1, 3), int)
    for y in range(h):
        kind, line = raw[y, 0], raw[y, 1:].reshape(w, 3).astype(int)
        up = out[y, 1:]
        if kind == 0:
            out[y + 1, 1:] = line
        elif kind == 1:
            out[y + 1, 1:] = np.cumsum(line, 0) % 256
        elif kind == 2:
            out[y + 1, 1:] = (line + up) % 256
        else:
            for x in range(w):
                a, b, c = out[y + 1, x], up[x], out[y, x]
                if kind == 3:
                    guess = (a + b) // 2
                else:
                    p = a + b - c
                    da, db, dc = abs(p - a), abs(p - b), abs(p - c)
                    guess = np.where((da <= db) & (da <= dc), a, np.where(db <= dc, b, c))
                out[y + 1, x + 1] = (line[x] + guess) % 256
    return out[1:, 1:]


@pytest.fixture
def job(tmp_path):
    """写真 3 枚を付けたパート: (api, パート, フォルダ)。"""
    api = App()
    for name, shot in (("left", LEFT), ("right", RIGHT), ("above", ABOVE)):
        (tmp_path / f"{name}.png").write_bytes(png(shot.picture()))
    doc = api.call("doc.new")["doc"]
    # 焦点距離: 対角線の画角から
    f35 = FOCAL * math.hypot(36, 24) / math.hypot(*SIZE)
    for name in ("left", "right", "above"):
        api.call("photo.add", {"doc": doc, "path": str(tmp_path / f"{name}.png"), "focal35": f35})
    return api, doc, tmp_path


def marks(**shots):
    """どの写真にも写った点。座標が分かっているのは、原点・幅・手前の面の 1 点だけ。"""
    known = {"0,0,0": [0, 0, 0], "60,0,0": [60, 0, 0], "60,30,0": [None, None, 0]}
    return [{"name": n, "px": {i: s.px(p) for i, s in shots.items()}, "at": known.get(n)} for n, p in SPOTS.items()]


ALL = {"Photo1": LEFT, "Photo2": RIGHT, "Photo3": ABOVE}


def test_a_photo_is_kept_beside_the_part_without_its_place(tmp_path):
    api = App()
    (tmp_path / "shot.jpg").write_bytes(UPRIGHT)
    doc = api.call("doc.new")["doc"]
    st = api.call("photo.add", {"doc": doc, "path": str(tmp_path / "shot.jpg")})
    assert st["created"] == ["Photo1"] and st["undo"] == "写真を追加"
    photo = st["photos"]["list"][0]
    assert (photo["name"], photo["size"], photo["missing"]) == ("shot", [16, 32], False)
    assert photo["focal"] == pytest.approx(26 / math.hypot(36, 24) * math.hypot(16, 32))

    # 保存すると、隣のフォルダに写しができる。撮影の情報は残らない
    path = tmp_path / "work" / "Part.usda"
    path.parent.mkdir()
    api.call("doc.save", {"doc": doc, "path": str(path)})
    copy = path.parent / "Part_photos" / "Photo1.jpg"
    assert b"SECRET" in UPRIGHT and b"SECRET" not in copy.read_bytes()
    assert "./Part_photos/Photo1.jpg" in path.read_text() and "shot.jpg" not in path.read_text()

    # フォルダごと動かして開いても、そのまま使える
    (tmp_path / "shot.jpg").unlink()
    path.parent.rename(tmp_path / "moved")
    api = App()
    st = api.call("doc.open", {"path": str(tmp_path / "moved" / "Part.usda")})
    assert not st["modified"] and not st["photos"]["list"][0]["missing"]
    seen = pixels(
        base64.b64decode(api.call("photo.look", {"doc": st["doc"], "id": "Photo1", "grid": False, "size": 100})["png"])
    )
    assert seen.shape == (100, 50, 3)  # 正しい向き
    assert seen[20, 25, 0] > 180 > 80 > seen[20, 25, 2] and seen[80, 25, 2] > 180 > 80 > seen[80, 25, 0]
    data = api.call("photo.data", {"doc": st["doc"], "id": "Photo1"})
    assert data["mime"] == "image/jpeg" and b"SECRET" not in base64.b64decode(data["data"])


def test_a_part_without_photos_is_saved_as_before(tmp_path):
    api = App()
    st = api.call("doc.demo")
    assert "photos" not in st
    api.call("doc.save", {"doc": st["doc"], "path": str(tmp_path / "a.usda")})
    assert "photos" not in (tmp_path / "a.usda").read_text() and len(list(tmp_path.iterdir())) == 1


def test_a_lost_photo_does_not_stop_the_part(job):
    api, doc, folder = job
    path = str(folder / "Part.usda")
    api.call("doc.save", {"doc": doc, "path": path})
    (folder / "Part_photos" / "Photo2.png").unlink()
    api = App()
    st = api.call("doc.open", {"path": path})
    assert [p["missing"] for p in st["photos"]["list"]] == [False, True, False]
    with pytest.raises(RpcError, match="Photo2.png を読めません"):
        api.call("photo.look", {"doc": st["doc"], "id": "Photo2"})
    api.call("variable.set", {"doc": st["doc"], "name": "w", "expr": "1"})
    api.call("doc.save", {"doc": st["doc"]})


def test_another_photo_of_the_same_name_is_not_overwritten(job):
    api, doc, folder = job
    path = str(folder / "Part.usda")
    api.call("doc.save", {"doc": doc, "path": path})
    first = (folder / "Part_photos" / "Photo1.png").read_bytes()
    api.call("photo.delete", {"doc": doc, "id": "Photo1"})
    api.call("photo.add", {"doc": doc, "path": str(folder / "right.png")})
    api.call("doc.save", {"doc": doc})
    assert (folder / "Part_photos" / "Photo1.png").read_bytes() == first
    assert (folder / "Part_photos" / "Photo1_2.png").exists()


def test_four_points_undo_the_slant(job):
    api, doc, _ = job
    corners = [(0, 0), (60, 0), (60, 30), (0, 30)]
    pins = [{"px": LEFT.px((*c, 0)), "at": c} for c in corners]
    st = api.call("photo.align", {"doc": doc, "id": "Photo1", "points": pins})
    laid = st["photos"]["list"][0]["laid"]
    m = np.array(laid["map"]) @ [17, 23, 1]
    assert m[:2] / m[2] == pytest.approx(LEFT.px((17, 23, 0)), abs=1e-6)
    assert (laid["x"], laid["y"]) == ([1, 0, 0], [0, 1, 0])

    spots = [{"Photo1": LEFT.px((12, 5, 0))}]
    [at] = api.call("photo.locate", {"doc": doc, "points": spots})
    assert at["at"] == pytest.approx([12, 5, 0], abs=1e-6) and at["uv"] == pytest.approx([12, 5], abs=1e-6)

    # 直した写真では、市松模様がまっすぐ並ぶ
    look = {"doc": doc, "id": "Photo1", "flat": True, "grid": False, "marks": False}
    r = api.call("photo.look", look | {"box": [-20, -10, 80, 40], "size": 500})
    assert (r["width"], r["height"], r["box"], r["zoom"]) == (500, 250, [-20, 40, 80, -10], 5)
    seen = pixels(base64.b64decode(r["png"]))[..., 0]
    for u in range(-15, 80, 10):
        for v in range(-5, 40, 10):
            dark = (u // 10 + v // 10) % 2 == 0
            got = seen[(40 - v) * 5, (u + 20) * 5]
            assert got == pytest.approx(60 if dark else 180, abs=3), (u, v)

    # 合わせた平面の外では使えないことを、直し方と一緒に言う
    with pytest.raises(RpcError, match="photo.match"):
        api.call("photo.underlay", {"doc": doc, "id": "Photo1", "offset": 5})
    with pytest.raises(RpcError, match="photo.match"):
        api.call("photo.look", look | {"plane": {"plane": "Top"}})
    with pytest.raises(RpcError, match="一直線"):
        line = [{"px": LEFT.px((x, 0, 0)), "at": [x, 0]} for x in (0, 10, 20, 40)]
        api.call("photo.align", {"doc": doc, "id": "Photo1", "points": line})
    assert api.call("doc.state", {"doc": doc})["photos"]["list"][0]["fit"]["points"][1]["at"] == [60, 0]


def test_two_points_are_enough_for_a_front_view(job):
    api, doc, _ = job
    pins = [{"px": [100, 700], "at": [0, 0]}, {"px": [500, 700], "at": [80, 0]}]
    st = api.call("photo.align", {"doc": doc, "id": "Photo2", "points": pins, "plane": {"plane": "Top"}, "offset": 3})
    laid = st["photos"]["list"][1]["laid"]
    assert laid["origin"] == [0, 3, 0]
    assert laid["area"] == pytest.approx([-20, -20, 100, 140])  # 写真の全部
    [at] = api.call("photo.locate", {"doc": doc, "points": [{"Photo2": [300, 600]}]})
    assert at["uv"] == pytest.approx([40, 20]) and at["at"] == pytest.approx([40, 3, -20])


def test_shared_points_give_the_cameras_and_the_shape(job):
    api, doc, folder = job
    st = api.call("photo.match", {"doc": doc, "points": marks(**ALL)})
    assert st["photos"]["error"] < 1e-3 and not st["warnings"]
    for p in st["photos"]["points"]:
        assert p["found"]["at"] == pytest.approx(SPOTS[p["name"]], abs=1e-2)
        assert not p["found"]["doubtful"] and max(p["found"]["deviation"]) < 1

    # 奥の面（z = −40）の上でも読める。2 枚以上なら、平面は要らない
    spot = (33, 11, -40)
    where = {"doc": doc, "points": [{"Photo1": LEFT.px(spot)}], "plane": FRONT, "offset": -40}
    assert api.call("photo.locate", where)[0]["at"] == pytest.approx(spot, abs=1e-2)
    both = {"doc": doc, "points": [{"Photo1": LEFT.px(spot), "Photo3": ABOVE.px(spot)}]}
    [at] = api.call("photo.locate", both)
    assert at["at"] == pytest.approx(spot, abs=1e-2) and at["gap"] < 1e-2

    # 保存して開いても同じ
    api.call("photo.underlay", {"doc": doc, "id": "Photo3", "plane": {"plane": "Top"}, "offset": 30, "opacity": 0.4})
    before = api.call("doc.state", {"doc": doc, "mesh": False})["photos"]
    api.call("doc.save", {"doc": doc, "path": str(folder / "Part.usda")})
    st = App().call("doc.open", {"path": str(folder / "Part.usda")})
    assert not st["modified"]
    for a, b in zip(st["photos"]["points"], before["points"], strict=True):
        assert a["px"] == b["px"] and a["found"]["at"] == pytest.approx(b["found"]["at"])
    a, b = (s["list"][2]["laid"] for s in (st["photos"], before))
    assert a["area"] == pytest.approx(b["area"]) and np.array(a["map"]) == pytest.approx(np.array(b["map"]))


def test_the_shape_is_drawn_over_the_photo_where_it_should_be(job):
    api, doc, folder = job
    api.call("photo.match", {"doc": doc, "points": marks(**ALL)})
    api.call("sketch.new", {"doc": doc, "plane": FRONT})
    api.call("sketch.add", {"doc": doc, "kind": "rect", "points": [[0, 0], [60, 30]]})
    api.call("feature.add", {"doc": doc, "type": "extrude", "sketch": "Sketch1", "distance": 40, "reverse": True})
    look = {"doc": doc, "grid": False, "marks": False, "model": doc, "size": 800}

    def reds(r):
        """橙の画素 (x, y)。"""
        seen = pixels((folder / "look.png").read_bytes())
        assert seen.shape == (r["height"], r["width"], 3)
        y, x = np.nonzero((seen[..., 0] > 230) & (seen[..., 2] < 60))
        return np.stack([x, y], 1)

    def drawn(points, at):
        return np.abs(points - np.array(at)).max(1).min() <= 2

    r = api.call("photo.look", look | {"id": "Photo1", "path": str(folder / "look.png")})
    assert "png" not in r and r["zoom"] == 1
    found = reds(r)
    middle = [(30, 0, 0), (30, 30, 0), (0, 15, 0), (60, 15, 0), (0, 30, -20), (30, 30, -40)]
    assert all(drawn(found, LEFT.px(p)) for p in middle)
    assert not drawn(found, LEFT.px((60, 15, -40)))  # 裏に隠れた縦の辺

    r = api.call("photo.look", look | {"id": "Photo3", "flat": True, "path": str(folder / "look.png")})
    x0, y0, _, _ = r["box"]
    found = reds(r)
    assert all(drawn(found, [(u - x0) * r["zoom"], (y0 - v) * r["zoom"]]) for u, v in [(30, 0), (60, 15), (0, 15)])


def test_a_slip_is_named(job):
    api, doc, _ = job
    points = marks(**ALL)
    points[5]["px"]["Photo2"][0] += 40
    st = api.call("photo.match", {"doc": doc, "points": points})
    assert [p["name"] for p in st["photos"]["points"] if p["found"]["doubtful"]] == [points[5]["name"]]
    assert points[5]["name"] in st["warnings"][0]


def test_too_little_is_refused_with_what_to_add(job):
    api, doc, _ = job
    before = api.call("doc.state", {"doc": doc})["photos"]
    few = marks(Photo1=LEFT, Photo2=RIGHT)[:5]
    with pytest.raises(RpcError, match="点が足りません"):
        api.call("photo.match", {"doc": doc, "points": few})
    free = [p | {"at": None} for p in marks(**ALL)]
    with pytest.raises(RpcError, match="座標の分かっている点"):
        api.call("photo.match", {"doc": doc, "points": free})
    with pytest.raises(RpcError, match="まだモデルに合わせていません"):
        api.call("photo.underlay", {"doc": doc, "id": "Photo1"})
    with pytest.raises(RpcError, match="Photo9 はありません"):
        api.call("photo.look", {"doc": doc, "id": "Photo9"})
    assert api.call("doc.state", {"doc": doc})["photos"] == before


def test_the_photos_serve_other_parts_and_a_fresh_start(job):
    """1 つの物を部品ごとに分けて作るときと、スクリプトで作り直すとき。"""
    api, doc, _ = job
    st = api.call("photo.match", {"doc": doc, "points": marks(**ALL)})
    api.call("doc.clear", {"doc": doc})
    assert api.call("doc.state", {"doc": doc})["photos"] == st["photos"]
    other = api.call("doc.new")["doc"]
    copied = api.call("photo.add", {"doc": other, "from": doc})
    assert copied["created"] == ["Photo1", "Photo2", "Photo3"] and copied["photos"] == st["photos"]
    with pytest.raises(RpcError, match="もう写真があります"):
        api.call("photo.add", {"doc": other, "from": doc})
    st = api.call("photo.delete", {"doc": other, "id": "Photo2"})
    assert all("Photo2" not in p["px"] for p in st["photos"]["points"])
    assert api.call("edit.undo", {"doc": other})["photos"] == copied["photos"]


def test_other_files_are_refused(tmp_path):
    api = App()
    doc = api.call("doc.new")["doc"]
    (tmp_path / "a.heic").write_bytes(b"\0\0\0\x18ftypheic" + b"\0" * 40)
    (tmp_path / "b.jpg").write_bytes(UPRIGHT[:60])
    with pytest.raises(RpcError, match="HEIC"):
        api.call("photo.add", {"doc": doc, "path": str(tmp_path / "a.heic")})
    with pytest.raises(RpcError, match="読めません"):
        api.call("photo.add", {"doc": doc, "path": str(tmp_path / "b.jpg")})
