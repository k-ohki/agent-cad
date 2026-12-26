"""形を Python で書くための道具（D103）。AI の run_python と、公開する作例（Data/sample_kit.py）で共用する。
すべて本体の API を呼ぶだけで、画面で作るのと同じスケッチとフィーチャーができる。

- Part: パート 1 つ。形は座標軸に沿った押し出し・回転・規格の穴。面・エッジは位置と形から探す
- Asm: アセンブリ。部品の置き方と合致
- Drawing: 図面。寸法の相手をモデルの座標で探す

座標は X = 左右、Y = 高さ、Z = 手前。断面は押し出す軸以外の 2 軸で (y → (x, z)、z → (x, y)、x → (y, z)) の順に書く。
使い方の一覧は prompt.py（AI への指示）にもある。変えたら両方を直す。
"""

import base64
import math
import os
import sys

import numpy as np


class ModelingError(Exception):
    """形が作れない・探したものが無い。文面は、直し方が分かるように書く。"""


def _start(api, method, name, **p):
    """名前の付いた CAD データを作る。AI の道具では、同じ名前で作り直すと、前の CAD データの中身を入れ替える（api.reuse）。"""
    reuse = getattr(api, "reuse", None)
    if doc := reuse and reuse(method, name, p):
        api.call("doc.clear", {"doc": doc, "_mesh": False})
        return doc, True
    return api.call(method, p if method == "drw.new" else {"name": name, **p})["doc"], False


BASE = {"x": "Right", "y": "Top", "z": "Front"}


def decode_mesh(m):
    """API のメッシュ（base64）を numpy の配列に直す。"""

    def array(key, kind, *shape):
        return np.frombuffer(base64.b64decode(m[key]), kind).reshape(-1, *shape)

    return {
        **m,
        "positions": array("positions", "<f4", 3).astype(float),
        "indices": array("indices", "<u4", 3),
        "face_of_triangle": array("face_of_triangle", "<u4"),
        "edges": array("edges", "<f4", 2, 3).astype(float),
        "edge_of_segment": array("edge_of_segment", "<u4"),
    }


# 断面の要素（Part.extrude などに並べて渡す。輪郭が入れ子なら内側は穴になる）
def circle(p, q, r):
    return ("circle", p, q, r)


def rect(p0, q0, p1, q1, r=0.0):
    """対角の 2 点。r = 角の丸み。"""
    return ("rect", p0, q0, p1, q1, r)


def poly(*pts):
    return ("poly", list(pts))


def slot(c1, c2, r):
    return ("slot", c1, c2, r)


def via(m, p):
    """chain の中で、直前の点から m を通って p まで行く円弧。"""
    return ("via", m, p)


def smooth(*pts):
    """chain・path の中で、直前の点から pts を順に通って最後の点まで行く、なめらかな曲線。"""
    return ("smooth", *pts)


def spline(*pts):
    """点を順に通る、なめらかに閉じた曲線。"""
    return ("spline", list(pts))


def ellipse(p, q, a, b, deg=0.0):
    """中心 (p, q)、半径 a・b の楕円。deg = a の向き（スケッチの座標で、横から反時計回りの度）。"""
    return ("ellipse", p, q, a, b, deg)


def text(p, q, string, height, align="left", deg=0.0, font=""):
    """文字。(p, q) = 1 行目の下端の、そろえる位置（align = left / center / right）。height = 大文字の高さ。軸の正の側から読める向き。"""
    return ("text", p, q, string, height, align, deg, font)


def chain(*items):
    """線分と曲線をつないだ輪郭（最後は最初の点へ戻る）。items = 点か via(途中の点, 終点)、smooth(点, …, 終点)。"""
    return ("chain", list(items), True)


def path(*items):
    """線分と曲線をつないだ、閉じていない線（スイープの経路・リブの線）。"""
    return ("chain", list(items), False)


def bend(center, p, q):
    """center のまわりの円弧で、直前の点 p から q へ（短いほうの側）。chain に渡す。"""
    c, a, b = (np.array(v, float) for v in (center, p, q))
    m = (a + b) / 2 - c
    return via(tuple((c + m / np.linalg.norm(m) * np.linalg.norm(a - c)).tolist()), q)


def polar(r, deg, center=(0.0, 0.0)):
    a = math.radians(deg)
    return (center[0] + r * math.cos(a), center[1] + r * math.sin(a))


def sector(r0, r1, a0, a1, c0=0.0, c1=0.0):
    """扇形の窓: 半径 r0..r1、角度 a0..a1（度）。c0・c1 = 両側に残すスポークの幅の半分（内側・外側）。"""
    d = lambda r, c: math.degrees(math.asin(min(0.99, c / r)))
    i0, i1, o0, o1 = a0 + d(r0, c0), a1 - d(r0, c0), a0 + d(r1, c1), a1 - d(r1, c1)
    return chain(
        polar(r0, i0), polar(r1, o0), via(polar(r1, (o0 + o1) / 2), polar(r1, o1)), polar(r0, i1),
        via(polar(r0, (i0 + i1) / 2), polar(r0, i0)),
    )  # fmt: skip


def gear_outline(z, m, phase=0.0, center=(0.0, 0.0), add=1.0, ded=1.25, thick=0.46):
    """歯車の輪郭（歯先の丸い、時計・玩具風の歯）。phase = 最初の歯の角度（度）。"""
    r, pitch = m * z / 2, 360 / z
    items = []
    for k in range(z):
        c = phase + k * pitch
        at = lambda rad, f, c=c: polar(rad, c + f * pitch, center)
        side = [(r - ded * m, 0.31), (r, thick / 2), (r + 0.7 * add * m, 0.13), (r + add * m, 0.05)]
        items += [at(rad, -f) for rad, f in side] + [at(rad, f) for rad, f in reversed(side)]
    return poly(*items)


def mesh_angle(a, b, za, zb, phase_a):
    """歯車 a（歯数 za、角度 phase_a）とかみ合うように、b の角度（度）を決める。"""
    d = math.degrees(math.atan2(b[1] - a[1], b[0] - a[0]))
    k = (d - phase_a) / (360 / za)  # a の歯の番号で測った、b の向き
    return d + 180 + (k % 1.0 - 0.5) * (360 / zb)


def flow(keys, ease=0.0):
    """なめらかな線: {位置: 値} を通る関数 f(位置) を返す。値は、与えた点の間で行き過ぎない（単調な 3 次補間）。
    ease > 0 なら、前後 ease の範囲でならして、点の所の曲がりの急な変わり目を消す（点からは少し外れる。両端は動かない）。
    車体・翼・胴など、峰や裾の線を先に決めておいて、ロフトの断面をその値から作るのに使う。"""
    x = np.array(sorted(keys), float)
    y = np.array([keys[k] for k in sorted(keys)], float)
    h, d = np.diff(x), np.diff(y) / np.diff(x)
    m = np.array([d[0], *[0.0] * (len(x) - 2), d[-1]])
    for i in range(1, len(x) - 1):
        if d[i - 1] * d[i] > 0:
            p, q = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            m[i] = (p + q) / (p / d[i - 1] + q / d[i])

    def f(at):
        i = int(np.clip(np.searchsorted(x, at) - 1, 0, len(h) - 1))
        t = (min(max(at, x[0]), x[-1]) - x[i]) / h[i]
        a, b = t * t * (3 - 2 * t), t * (1 - t)
        return float((1 - a) * y[i] + a * y[i + 1] + b * h[i] * ((1 - t) * m[i] - t * m[i + 1]))

    def eased(at):
        reach = min(ease, 0.8 * (at - x[0]), 0.8 * (x[-1] - at))
        w = [(k / 8, 1 - abs(k / 8)) for k in range(-7, 8)]
        return sum(c * f(at + u * reach) for u, c in w) / sum(c for _, c in w) if reach > 0 else f(at)

    return eased if ease else f


def inset(pts, d):
    """閉じた輪郭の点を、内側へ d だけ寄せる（d < 0 なら外側）。ロフトの断面から、厚みの内側の断面を作るのに使う。"""
    p = np.array(pts, float)
    side = lambda a, b: (b - a) / max(np.linalg.norm(b - a), 1e-12)
    turn = sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(p, np.roll(p, -1, 0)))
    out = []
    for before, at, after in zip(np.roll(p, 1, 0), p, np.roll(p, -1, 0)):
        (a, b), (c, e) = side(before, at), side(at, after)
        k = d * (1 if turn > 0 else -1) / max(1 + a * c + b * e, 0.2)
        out.append((at[0] - (b + e) * k, at[1] + (a + c) * k))
    return [(float(u), float(v)) for u, v in out]


def ring_xy(r, n, phase=0.0, center=(0.0, 0.0)):
    """半径 r の円の上の n 点（phase は度）。"""
    a = [math.radians(phase) + 2 * math.pi * k / n for k in range(n)]
    return [(center[0] + r * math.cos(t), center[1] + r * math.sin(t)) for t in a]


class Part:
    def __init__(self, api, name, colors=None, **variables):
        self.api, self.name, self.colors = api, name, colors or {}
        self.doc, _ = _start(api, "doc.new", name)
        self.planes, self.painted = {}, False
        for k, v in variables.items():
            self.call("variable.set", name=k, expr=str(v))

    @classmethod
    def opened(cls, api, path):
        """保存してあるパートを、組み立てに使う形で開く。"""
        p = cls.__new__(cls)
        p.api, p.name = api, os.path.splitext(os.path.basename(path))[0]
        p.doc = api.call("doc.open", {"path": path})["doc"]
        return p

    def call(self, m, **p):
        return self.api.call(m, {"doc": self.doc, "_mesh": False, **p})

    # ------------------------------------------------------------ 平面とスケッチ
    def plane(self, axis, off):
        """軸に垂直な平面 axis = off の参照（無ければ作る）。axis が {"face": 名前} などの参照なら、それをそのまま使う。"""
        if isinstance(axis, dict):
            if abs(off) > 1e-9:
                raise ModelingError("面の上のスケッチは、面からの位置 0 で描いてください")
            return axis
        base = {"plane": BASE[axis]}
        key = (axis, round(off, 6))
        if abs(off) < 1e-9:
            return base
        if key not in self.planes:
            fid = self.call("feature.add", type="plane", base=base, offset=abs(off), reverse=off < 0)["created"][0]
            self.call("feature.rename", id=fid, name=f"平面 {axis.upper()} {off:g}")
            self.planes[key] = fid
        return {"feature": self.planes[key]}

    @staticmethod
    def uv(axis, a, b):
        """断面の座標 → スケッチの (u, v)。Top: (x, -z)、Front: (x, y)、Right: (-z, y)。面などの参照の上では、そのまま (u, v)。"""
        if isinstance(axis, dict):
            return [a, b]
        return {"y": [a, -b], "z": [a, b], "x": [-b, a]}[axis]

    def _draw(self, axis, shape):
        kind, *g = shape
        add = lambda kind, pts, **k: self.call("sketch.add", kind=kind, points=pts, **k)["created"]
        if kind == "circle":
            u, v = self.uv(axis, g[0], g[1])
            add("circle", [[u, v], [u + g[2], v]])
        elif kind == "chain":
            items, closed = g
            here = start = self.uv(axis, *items[0])
            for item in [*items[1:], *([items[0]] if closed else [])]:
                if item[0] == "via":
                    m, to = self.uv(axis, *item[1]), self.uv(axis, *item[2])
                    add("arc3", [here, to, m])
                elif item[0] == "smooth":
                    through = [self.uv(axis, *p) for p in item[1:]]
                    add("spline", [here, *through], closed=False)
                    to = through[-1]
                else:
                    to = self.uv(axis, *item)
                    if math.dist(here, to) > 1e-7:
                        add("line", [here, to])
                here = to
            assert not closed or math.dist(here, start) < 1e-6
        elif kind == "poly":
            add("polyline", [self.uv(axis, *p) for p in g[0]], closed=True)
        elif kind == "spline":
            add("spline", [self.uv(axis, *p) for p in g[0]], closed=True)
        elif kind == "ellipse":
            c, a, b, deg = self.uv(axis, *g[:2]), *g[2:]
            add("ellipse", [c, polar(a, deg, c), polar(b, deg + 90, c)])
        elif kind == "text":
            string, height, align, deg, font = g[2:]
            add("text", [self.uv(axis, *g[:2])], text=string, height=height, align=align, angle=deg, font=font)
        elif kind == "slot":
            a, b = self.uv(axis, *g[0]), self.uv(axis, *g[1])
            add("slot", [a, b, [a[0] + g[2], a[1] + g[2]]], radius=g[2])
        elif kind == "rect":
            (u0, v0), (u1, v1) = self.uv(axis, *g[:2]), self.uv(axis, *g[2:4])
            lines = add("rect", [[min(u0, u1), min(v0, v1)], [max(u0, u1), max(v0, v1)]])
            for i in range(4 if g[4] > 0 else 0):
                self.call("sketch.fillet", radius=g[4], l1=lines[i], l2=lines[(i + 1) % 4])

    def _end(self):
        return self.call("sketch.end")["tree"][-1]["id"]

    def _feature(self, type, name, color, exprs=None, **p):
        st = self.call("feature.add", type=type, **p)
        fid = st["created"][0]
        item = next(x for x in st["tree"] if x["id"] == fid)
        if item["state"] != "ok":
            raise ModelingError(f"{self.name}: フィーチャー「{name}」が {item['state']}: {item.get('message') or ''}")
        self.call("feature.rename", id=fid, name=name)
        for k, e in (exprs or {}).items():
            self.call("feature.edit", id=fid, key=k, expr=e)
        if color:
            self.color(color, fid)
            if not self.painted:  # 色を指定しない切り口などは、最初のフィーチャーと同じ色にする
                self.call("appearance.set", color=self.colors.get(color, color))
                self.painted = True
        return fid

    def color(self, color, *fids):
        self.call("appearance.set", color=self.colors.get(color, color), features=list(fids))

    # ------------------------------------------------------------ フィーチャー
    def extrude(self, axis, a0, a1, name, color, *shapes, op="add", exprs=None, draft=0.0):
        """a0..a1 の押し出し。カットは a1 側の平面から a0 まで掘る。軸の代わりに面の参照 {"face": 名前} を渡すと、
        その面から外へ 0..h の追加、中へ -h..0 のカット（断面の座標は面のスケッチの u, v）。
        draft = 壁の勾配（度）。輪郭を描いた面（追加は a0、カットは a1）から離れるほど細くなる（負なら広がる）。"""
        if a1 <= a0:
            raise ModelingError(f"{name}: 押し出しの範囲は a0 < a1 にしてください（{a0}..{a1}）")
        self.call("sketch.new", plane=self.plane(axis, a1 if op == "cut" else a0))
        for s in shapes:
            self._draw(axis, s)
        lean = {"draft": abs(draft), "draft_outward": draft < 0} if draft else {}
        return self._feature("extrude", name, color, exprs, sketch=self._end(), distance=a1 - a0, op=op, **lean)

    def cut(self, axis, a0, a1, name, *shapes, color=None, exprs=None, draft=0.0):
        return self.extrude(axis, a0, a1, name, color, *shapes, op="cut", exprs=exprs, draft=draft)

    def common(self, axis, a0, a1, name, *shapes, color=None):
        """今の形のうち、a0..a1 の押し出しと重なる所だけを残す。"""
        return self.extrude(axis, a0, a1, name, color, *shapes, op="common")

    def loft(self, sections, name, color, op="add", straight=False):
        """断面を順につなぐ。sections = [(軸, 位置, 輪郭), …]（輪郭は 1 つずつ）。op = add / cut / common（重なった所だけ残す）。3 つ以上なら、なめらかに通る（straight で直線）。"""
        ids = []
        for axis, off, shape in sections:
            self.call("sketch.new", plane=self.plane(axis, off))
            self._draw(axis, shape)
            ids.append(self._end())
        return self._feature("loft", name, color, sections=ids, op=op, straight=straight)

    def rib(self, axis, off, thickness, line, name, color=None, reverse=False):
        """補強の板。平面 axis = off の上に path(…) で描いた、壁から壁へ渡る線と、その奥の材料の間を埋める（厚さは両側に半分ずつ）。
        材料の側は、届くほうを自動で選ぶ。両側とも届く形で逆が埋まったら reverse。"""
        self.call("sketch.new", plane=self.plane(axis, off))
        self._draw(axis, line)
        return self._feature("rib", name, color, sketch=self._end(), thickness=thickness, reverse=reverse)

    def draft(self, degrees, faces, neutral, name="抜き勾配", outward=False):
        """面を傾ける。faces = 面の名前か、面の上の点の一覧。neutral = 大きさの変わらない平面: (軸, 位置) か、平らな面の名前・その上の点。"""
        faces = [f if isinstance(f, str) else self.face(f) for f in faces]
        if isinstance(neutral, str) or len(neutral) == 3:
            plane = {"face": neutral if isinstance(neutral, str) else self.face(neutral)}
        else:
            plane = self.plane(*neutral)
        return self._feature("draft", name, None, faces=faces, neutral=plane, angle=degrees, reverse=outward)

    def revolve(self, axis, pts, name, color, center=(0, 0), op="add", ball=None):
        """axis に平行な軸（断面の座標 center を通る）のまわりの回転体。pts = [(半径, 軸方向の位置), …] の閉じた折れ線
        （via・smooth で曲線にできる）。
        ball = (軸方向の位置, 半径) なら球。"""
        p, q = center
        plane, uv = {
            "z": (("x", p), lambda r, h: [-h, q + r]),
            "y": (("z", q), lambda r, h: [p + r, h]),
            "x": (("z", q), lambda r, h: [h, p + r]),
        }[axis]
        self.call("sketch.new", plane=self.plane(*plane))
        curved = lambda i: i[0] in ("via", "smooth")
        ends = [q for i in pts or [] for q in (i[1:] if curved(i) else [i])]
        lo, hi = (ball[0] - ball[1], ball[0] + ball[1]) if ball else (min(h for _, h in ends), max(h for _, h in ends))
        self.call("sketch.add", kind="line", points=[uv(0, lo), uv(0, hi)], construction=True)
        if ball:
            st = self.call("sketch.add", kind="arc3", points=[uv(0, lo), uv(0, hi), uv(ball[1], ball[0])])
            arc = next(e for e in st["sketch"]["entities"] if e["id"] == st["created"][0])
            self.call("sketch.add", kind="line", points=[arc["start"], arc["end"]])
        elif any(map(curved, pts)):
            to_plane = {"z": lambda r, h: (q + r, h), "y": lambda r, h: (p + r, h), "x": lambda r, h: (h, p + r)}[axis]
            back = [(i[0], *(to_plane(*p) for p in i[1:])) if curved(i) else to_plane(*i) for i in pts]
            self._draw(plane[0], chain(*back))
        else:
            self.call("sketch.add", kind="polyline", points=[uv(*p) for p in pts], closed=True)
        return self._feature("revolve", name, color, sketch=self._end(), op=op)

    def sweep(self, route, section, name, color, op="add"):
        """route = (軸, 位置, path(…))、section = (軸, 位置, 断面の要素, …)。断面は経路の始点に、経路と垂直に置く。"""
        ids = []
        for axis, off, *shapes in (route, section):
            self.call("sketch.new", plane=self.plane(axis, off))
            for s in shapes:
                self._draw(axis, s)
            ids.append(self._end())
        return self._feature("sweep", name, color, path=ids[0], sketch=ids[1], op=op)

    def shell(self, thickness, faces, name="シェル"):
        """中をくり抜く。faces = 取り除く面（名前か、面の上の点 (x, y, z)）。"""
        return self._feature(
            "shell", name, None, faces=[f if isinstance(f, str) else self.face(f) for f in faces], thickness=thickness
        )

    def holes(self, axis, off, centers, name, kind="clearance", size="M6", depth=None, reverse=False):
        """穴ウィザード。平面 axis = off から軸の負の向きへ（reverse で正の向きへ）掘る。depth を省くと全貫通。"""
        self.call("sketch.new", plane=self.plane(axis, off))
        for c in centers:
            self.call("sketch.add", kind="point", points=[self.uv(axis, *c)])
        p = {"end": "through"} if depth is None else {"depth": depth}
        return self._feature("hole", name, None, sketch=self._end(), kind=kind, size=size, reverse=reverse, **p)

    def mesh(self):
        return decode_mesh(self.api.call("doc.state", doc=self.doc)["mesh"])

    def edges(self, where):
        """エッジの名前の一覧。where = 点の配列 (n, 3) を受けて真偽を返す条件（ring_edge・along・flat など）、
        エッジの上の点 (x, y, z)（最も近い 1 本）、エッジの名前、またはそれらの一覧。"""
        m = self.mesh()
        lines = {}
        for i, name in enumerate(m["edge_names"]):
            lines.setdefault(name, []).append(m["edges"][m["edge_of_segment"] == i])
        out = []
        for w in where if isinstance(where, list) else [where]:
            if isinstance(w, str):
                found = [w] if w in lines else []
            elif callable(w):
                found = [n for n, parts in lines.items() if any(w(p.reshape(-1, 3)) for p in parts)]
            else:
                near = {n: min(segment_distance(p, w) for p in parts) for n, parts in lines.items()}
                lines = dict(sorted(lines.items(), key=lambda item: near[item[0]]))  # 無いときの一覧は近い順
                found = [n for n in list(lines)[:1] if near[n] <= self._reach(m)]
            if not found:
                what = f"点 {tuple(w)}" if isinstance(w, (tuple, list)) else w if isinstance(w, str) else "この条件"
                raise ModelingError(
                    f"{self.name}: {what} に合うエッジがありません。今のエッジの範囲と名前:\n{self._list_edges(lines)}"
                )
            out += found
        return list(dict.fromkeys(out))

    @staticmethod
    def _list_edges(lines, limit=20):
        """エッジの範囲の一覧（探す条件を直す手がかり）。"""
        rows = []
        for name, parts in list(lines.items())[:limit]:
            P = np.concatenate(parts).reshape(-1, 3)
            rows.append(f"  {np.round(P.min(0), 2).tolist()}..{np.round(P.max(0), 2).tolist()}  {name}")
        return "\n".join(rows + ([f"  …ほか {len(lines) - limit} 本"] if len(lines) > limit else []))

    @staticmethod
    def _reach(m):
        """点で指したときに許すずれ（大きさの 1%）。"""
        return 0.01 * float(np.linalg.norm(np.ptp(m["positions"], axis=0))) + 1e-6

    def face(self, *at):
        """点 (x, y, z) にある面の名前（最も近い面）。スケッチ・シェル・合致・色に使う。"""
        at = at[0] if len(at) == 1 else at
        m = self.mesh()
        far = triangle_distance(m["positions"][m["indices"]], at)
        i = int(np.argmin(far))
        if far[i] > self._reach(m):
            raise ModelingError(f"{self.name}: 点 {tuple(at)} の近くに面がありません（最も近い面まで {far[i]:.3g} mm）")
        return m["face_names"][m["face_of_triangle"][i]]

    def fillet(self, r, where, name="フィレット", color=None):
        """where は edges を参照。"""
        return self._feature("fillet", name, color, edges=self.edges(where), radius=r)

    def chamfer(self, c, where, name="面取り", color=None):
        return self._feature("chamfer", name, color, edges=self.edges(where), distance=c)

    def linear(self, seeds, axis, spacing, count, name, second=None, exprs=None):
        """直線パターン。second = (軸, 間隔, 個数) で格子。"""
        seeds = seeds if isinstance(seeds, list) else [seeds]
        fid = self._feature(
            "lpattern", name, None, seeds=seeds, direction={"axis": axis.upper()}, spacing=spacing, count=count
        )
        if second:
            self.call("feature.set", id=fid, key="direction2", value={"axis": second[0].upper()})
            self.call("feature.edit", id=fid, key="spacing2", value=second[1])
            self.call("feature.edit", id=fid, key="count2", value=second[2])
        for k, e in (exprs or {}).items():
            self.call("feature.edit", id=fid, key=k, expr=e)
        return fid

    def circular(self, seeds, axis, count, name):
        seeds = seeds if isinstance(seeds, list) else [seeds]
        return self._feature("cpattern", name, None, seeds=seeds, axis={"axis": axis.upper()}, count=count)

    def mirror(self, seeds, plane, name):
        seeds = seeds if isinstance(seeds, list) else [seeds]
        return self._feature("mirror", name, None, seeds=seeds, plane={"plane": plane})

    # ------------------------------------------------------------ 面を探す（合致用）
    def cylinder(self, r, at=None):
        """半径 r の円筒面の名前。at = 軸が通る点（モデルの座標）。"""
        for f in self.api.call("doc.faces", doc=self.doc):
            if f["kind"] != "cylinder" or abs(f["radius"] - r) > 1e-6:
                continue
            o, v = np.array(f["origin"]), np.array(f["direction"])
            if at is None or np.linalg.norm(np.cross(np.array(at, float) - o, v)) < 1e-6:
                return f["name"]
        raise ModelingError(f"{self.name}: 半径 {r} の円筒面がありません（{at}）")


def segment_distance(segments, p):
    """線分の並び (n, 2, 3) と点の、最も近い距離。"""
    a, d = segments[:, 0], segments[:, 1] - segments[:, 0]
    q = np.asarray(p, float) - a
    t = np.clip((q * d).sum(1) / np.maximum((d * d).sum(1), 1e-30), 0, 1)
    return float(np.linalg.norm(q - t[:, None] * d, axis=1).min())


def triangle_distance(tris, p):
    """三角形の並び (n, 3, 3) のそれぞれと点の距離。"""
    p = np.asarray(p, float)
    normal = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    normal /= np.maximum(np.linalg.norm(normal, axis=1), 1e-30)[:, None]
    height = ((p - tris[:, 0]) * normal).sum(1)
    foot = p - height[:, None] * normal
    inside, border = np.ones(len(tris), bool), np.full(len(tris), np.inf)
    for i in range(3):
        a, d = tris[:, i], tris[:, (i + 1) % 3] - tris[:, i]
        inside &= (np.cross(d, foot - a) * normal).sum(1) >= -1e-9
        t = np.clip(((p - a) * d).sum(1) / np.maximum((d * d).sum(1), 1e-30), 0, 1)
        border = np.minimum(border, np.linalg.norm(p - a - t[:, None] * d, axis=1))
    return np.where(inside, np.abs(height), border)


# エッジの条件
def ring_edge(axis, h, r, center=(0, 0)):
    """軸方向の位置 h・半径 r の円のエッジ。"""
    i = "xyz".index(axis)
    jk = {"x": (1, 2), "y": (0, 2), "z": (0, 1)}[axis]
    return lambda P: (
        np.allclose(P[:, i], h, atol=1e-4)
        and np.allclose(np.hypot(P[:, jk[0]] - center[0], P[:, jk[1]] - center[1]), r, atol=0.02 * r)
        and len(P) > 4
    )


def along(axis, **near):
    """軸に平行な直線エッジ。near = x=…, y=…, z=… の範囲 (lo, hi)。"""
    i = "xyz".index(axis)

    def f(P):
        lo, hi = P.min(0), P.max(0)
        straight = all(hi[k] - lo[k] < 1e-4 for k in range(3) if k != i) and hi[i] - lo[i] > 1e-3
        return straight and all(a - 1e-3 <= lo["xyz".index(k)] <= b + 1e-3 for k, (a, b) in near.items())

    return f


def flat(axis, h, where=None):
    """軸に垂直な平面 h の上にあるエッジすべて。"""
    i = "xyz".index(axis)
    return lambda P: bool(np.allclose(P[:, i], h, atol=1e-4) and (where is None or where(P)))


def any_of(*fs):
    return lambda P: any(f(P) for f in fs)


# ---------------------------------------------------------------- アセンブリ
def numbers(values):
    """API に渡す数の並び（numpy の数も受ける）。None はそのまま。"""
    return None if values is None else [float(v) for v in values]


def quat_mul(a, b):
    """四元数 (w, x, y, z) の積（b で回してから a で回す）。"""
    (w, x, y, z), (p, q, r, s) = a, b
    return (
        w * p - x * q - y * r - z * s,
        w * q + x * p + y * s - z * r,
        w * r - x * s + y * p + z * q,
        w * s + x * r - y * q + z * p,
    )


def rot_x(deg):
    a = math.radians(deg) / 2
    return (math.cos(a), math.sin(a), 0.0, 0.0)


def turn(axis, deg, then=(1.0, 0.0, 0.0, 0.0)):
    """軸のまわりに deg 度回す四元数。then = 先に回しておく向き。"""
    a = math.radians(deg) / 2
    q = [math.cos(a), 0.0, 0.0, 0.0]
    q[1 + "xyz".index(axis)] = math.sin(a)
    return tuple(float(v) for v in quat_mul(q, then))


class Asm:
    """部品（Part か、別の Asm = サブアセンブリ）を組む。変数は合致の値の式で使う。"""

    def __init__(self, api, name, **variables):
        self.api, self.name = api, name
        self.doc, _ = _start(api, "asm.new", name)
        for k, v in variables.items():
            self.call("variable.set", name=k, expr=str(v))

    def call(self, m, **p):
        return self.api.call(m, {"doc": self.doc, "_mesh": False, **p})

    def add(self, part, pos=(0, 0, 0), rotation=None, fixed=False):
        """部品を置く。最初の姿勢を合致の答えの近くにしておくと、合致は動かずにそのまま成り立つ。"""
        st = self.call("asm.add", part=getattr(part, "doc", part), position=numbers(pos), rotation=numbers(rotation))
        cid = st["components"][-1]["id"]
        if len(st["components"]) > 1 or fixed:
            self.call("asm.fix", comp=cid, value=fixed)
        return cid

    def place(self, part, pos=(0, 0, 0), rotation=None, name=None, fixed=True):
        """部品を決まった姿勢に置く（既定は固定）。"""
        st = self.call(
            "asm.add",
            part=part.doc,
            position=numbers(pos),
            rotation=numbers(rotation),
            fixed=fixed,
            name=name or part.name,
        )
        return st["components"][-1]["id"]

    def mate(self, type, a, b, value=None, aligned=None):
        """合致。value は数か、変数を使う式（文字）。サブアセンブリの中の面は "<中の部品 ID>/<面の名前>"。"""
        given = {"expr": value} if isinstance(value, str) else {"value": value}
        st = self.call("asm.mate", type=type, a=list(a), b=list(b), aligned=aligned, **given)
        if st["error"] or st["solve"]["status"] != "ok":
            raise ModelingError(f"{self.name}: 合致 {type} {a} {b} が解けません（{st['error'] or st['solve']}）")
        return st["created"][0]

    def seat(self, comp, base, x=0.0, y=0.0, z=0.0):
        """部品の標準平面と原点を、base の標準平面から (x, y, z) の所に合わせる。拘束に重複の無い組み合わせ（完全定義）。"""
        if y:
            self.mate("distance", (base, "Top"), (comp, "Top"), value=abs(y))
        else:
            self.mate("coincident", (base, "Top"), (comp, "Top"), aligned=True)
        self.mate("perpendicular", (base, "Right"), (comp, "Front"))
        for plane, v in (("Right", x), ("Front", z)):
            if v:
                self.mate("distance", (base, plane), (comp, "Origin"), value=abs(v))
            else:
                self.mate("coincident", (base, plane), (comp, "Origin"))

    def pattern(self, comp, kind, axis, count, **p):
        self.call("asm.pattern", comp=comp, kind=kind, axis=axis, count=count, **p)

    def interference(self):
        """食い込んでいる部品の組 [(部品, 部品, 体積 mm³)]。メッシュで調べる近似で、接している円筒どうしは小さな値が出ることがある。"""
        found = self.call("asm.interference")["interferences"]
        return [(i["a"], i["b"], round(i["volume"], 1)) for i in found]

    def report(self):
        """部品・合致の数。--check を付けて実行すると干渉も調べる（部品が多いと数十秒かかる）。"""
        st = self.call("doc.state", mesh=False)
        print(f"{self.name}: 部品 {len(st['components'])} 個、合致 {len(st['mates'])} 個、{st['solve']}", flush=True)
        if "--check" in sys.argv:
            print("干渉:", self.interference())


# ---------------------------------------------------------------- 図面
class Drawing:
    def __init__(self, api, model, size, scale, title):
        self.api = api
        sheet = {"size": size, "scale": scale}
        self.doc, again = _start(api, "drw.new", title, model=getattr(model, "doc", model), standard=False, **sheet)
        self.call("drw.sheet", title=title, **(sheet if again else {}))
        self.refresh()

    def call(self, m, **p):
        return self.api.call(m, {"doc": self.doc, "_mesh": False, **p})

    def refresh(self):
        st = self.call("doc.state", _mesh=True)
        self.views, self._draft = {v["id"]: v for v in st["views"]}, st["draft"]

    def view(self, orient=None, x=None, y=None, scale=None, hidden=None, **p):
        """ビューを足す。x, y = 図の中心（用紙の mm）。"""
        vid = self.call(
            "drw.view_add", **{k: v for k, v in dict(orient=orient, x=x, y=y, **p).items() if v is not None}
        )["views"][-1]["id"]
        if scale:
            self.call("drw.view_set", id=vid, scale=scale)
        if hidden is not None:
            self.call("drw.view_set", id=vid, hidden=hidden)
        self.refresh()
        return vid

    def move(self, vid, x=None, y=None):
        """図の中心を用紙の (x, y) へ。"""
        v = self.views[vid]
        b = v["bbox"]
        nx = v["x"] if x is None else x - (b[0] + b[2]) / 2
        ny = v["y"] if y is None else y - (b[1] + b[3]) / 2
        self.call("drw.view_set", id=vid, x=nx, y=ny)
        self.refresh()

    def snap(self, vid, kinds=("vertex", "center", "mid"), tol=0.5, **want):
        """モデルの座標（x=…, y=…, z=…）に最も近いスナップ点。端点を優先する。"""
        best, bd = None, 1e18
        for s in self.views[vid]["snaps"]:
            if s["kind"] in kinds:
                dd = sum((s["w"]["xyz".index(k)] - v) ** 2 for k, v in want.items())
                dd += 0 if s["kind"] == "vertex" else 1e-3
                if dd < bd:
                    best, bd = s, dd
        if bd > tol**2:
            raise ModelingError(f"スナップ点がありません: {vid} {want}（最も近いもの {best and best['w']}）")
        return best

    def _mark(self, st, mark):
        """今付けた寸法に、値の前後の文字（prefix・suffix）と公差（tolerance=[上, 下]）を付ける。"""
        if mark:
            self.call("drw.dim_text", id=st["created"][0], **mark)

    def dim(self, vid, a, b, dir, off, **mark):
        """寸法。a・b = スナップ点か座標の dict。off = 寸法線の位置（h なら y、v なら x。ビューの原点からの用紙の mm）。
        mark = prefix・suffix・tolerance=[上, 下]。"""
        a, b = (self.snap(vid, **p) if "src" not in p else p for p in (a, b))
        mid = [(a["p"][0] + b["p"][0]) / 2, (a["p"][1] + b["p"][1]) / 2]
        ref = lambda s: {"src": s["src"], "hint": s["w"]}
        pos = [mid[0], off] if dir == "h" else [off, mid[1]]
        self._mark(self.call("drw.dim_add", view=vid, a=ref(a), b=ref(b), pos=pos, dir=dir), mark)

    def dia(self, vid, c, r, pos, part="", **mark):
        """中心 c・半径 r の円（用紙の mm、ビューの原点から）の直径寸法。"""
        for e in self.views[vid]["edges"]:
            if (
                e["kind"] == "circle"
                and e["name"].startswith(part)
                and np.allclose([*e["c"], e["r"]], [*c, r], atol=1e-3)
            ):
                self._mark(self.call("drw.dim_add", view=vid, a={"src": "edge:" + e["name"]}, pos=pos), mark)
                return
        raise ModelingError(f"円がありません: {vid} 中心 {c} 半径 {r}")

    def note(self, vid, text, x, y, h=3.5, sheet=False):
        """注記。sheet=True なら x, y は用紙の座標。"""
        v = self.views[vid]
        pos = [x - v["x"], y - v["y"]] if sheet else [x, y]
        self.call("drw.note_add", view=vid, text=text, pos=pos, h=h)

    def caption(self, vid, text, gap=12, h=4.5):
        v = self.views[vid]
        b = v["bbox"]
        self.note(vid, text, (b[0] + b[2]) / 2, b[1] - gap, h)

    # 用紙に直接描く（座標は用紙の mm、左下が原点）
    def sheet(self, **p):
        """表題欄など: number・material・author・title。描いた円の中心マークは centers=True で付ける。"""
        self.call("drw.sheet", **{"centers": False, **p})

    def on(self, vid, u, v):
        """ビューの中の点（投影したモデルの mm）の、用紙の位置。"""
        w = self.views[vid]
        return (w["x"] + u * w["k"], w["y"] + v * w["k"])

    def _paper(self, p):
        (ox, oy), k = self._draft["origin"], self._draft["k"]
        return [(p[0] - ox) / k, (p[1] - oy) / k]

    def line(self, *pts, style="thin", closed=False):
        """用紙に折れ線を描く。style: visible・thin・hidden・center・phantom。"""
        self.call("sketch.add", kind="polyline", points=[self._paper(p) for p in pts], closed=closed, style=style)

    def circle(self, c, r, style="thin"):
        self.call("sketch.add", kind="circle", points=[self._paper(c), self._paper((c[0] + r, c[1]))], style=style)

    def write(self, text, x, y, h=3.5, align="left"):
        """用紙に文字を書く。(x, y) = 1 行目の下端の、そろえる位置。"""
        k = self._draft["k"]
        self.call(
            "sketch.add", kind="text", points=[self._paper((x, y))], text=text, height=h / k, align=align, style="thin"
        )

    def span(self, vid, a, b, dir, off, **mark):
        """ビューの 2 点（投影したモデルの mm）の間の寸法を、用紙に描く。端点の無い曲面の端などに使う（モデルには追従しない）。
        ビューがシートと同じ縮尺のときだけ使える。off は dim と同じ。"""
        if abs(self.views[vid]["k"] - self._draft["k"]) > 1e-9:
            raise ModelingError("span は、シートと同じ縮尺のビューで使ってください")
        p, q = (self._paper(self.on(vid, *e)) for e in (a, b))
        ids = [self.call("sketch.add", kind="point", points=[e])["created"][0] for e in (p, q)]
        w = self.views[vid]
        x, y = self._paper((w["x"] + off, w["y"] + off))
        label = [0, y - (p[1] + q[1]) / 2] if dir == "h" else [x - (p[0] + q[0]) / 2, 0]
        type = {"h": "hdistance", "v": "vdistance"}[dir]
        self._mark(self.call("sketch.dimension", refs=ids, type=type, label=label), mark)

    def north(self, x, y, r=9):
        """方位記号。"""
        self.circle((x, y), r)
        self.line(
            (x - r * 0.45, y - r * 0.75),
            (x, y + r),
            (x + r * 0.45, y - r * 0.75),
            (x, y - r * 0.35),
            style="visible",
            closed=True,
        )
        self.write("N", x, y + r + 2, r * 0.5, "center")

    def axis(self, name, a, b, r=5):
        """通り芯。a から b への一点鎖線で、b の側に名前の丸が付く。"""
        self.line(a, b, style="center")
        d = math.dist(a, b)
        c = [q + (q - p) * r / d for p, q in zip(a, b)]
        self.circle(c, r)
        self.write(name, c[0], c[1] - r * 0.33, r * 0.66, "center")

    def leader(self, text, tip, at, h=3.5):
        """引出線の注記。tip = 指す所、at = 文字の中心。"""
        self.call("drw.note_add", text=text, pos=list(at), leader=list(tip), h=h)

    def balloon(self, no, tip, at, r=5.5):
        """部品番号の風船。tip = 部品の上の点（黒い点が付く）、at = 円の中心。"""
        d = math.dist(tip, at)
        edge = [a + (t - a) * r / d for t, a in zip(tip, at)]
        self.line(tip, edge)
        for q in (0.25, 0.6):
            self.circle(tip, q)
        self.circle(at, r)
        self.write(str(no), at[0], at[1] - r * 0.33, r * 0.66, "center")

    def table(self, x, y, title, widths, rows, header=False, dy=8.0, h=3.2):
        """罫線付きの表。(x, y) = 左上、widths = 列の幅、header=True なら rows の 1 行目が見出し。"""
        right, low = x + sum(widths), y - dy * len(rows)
        self.write(title, x, y + 2.5, h * 1.3)
        self.line((x, y), (right, y), (right, low), (x, low), style="visible", closed=True)
        for i in range(1, len(rows)):
            self.line((x, y - dy * i), (right, y - dy * i), style="visible" if header and i == 1 else "thin")
        at = x
        for w in widths[:-1]:
            at += w
            self.line((at, y), (at, low))
        for i, row in enumerate(rows):
            at = x
            for w, text in zip(widths, row):
                if text:
                    self.write(str(text), at + 2.5, y - dy * (i + 0.5) - h * 0.42, h)
                at += w

    def save(self, here, name):
        st = self.call("doc.state")
        bad = [d for d in st["dims"] if d.get("error")]
        if bad:
            raise ModelingError(f"寸法のエラー: {bad}")
        print("寸法:", [d["text"] for d in st["dims"] if d["kind"] != "note"])
        self.call("doc.save", path=os.path.join(here, name + ".usda"))
        self.call("drw.export", format="pdf", path=os.path.join(here, name + ".pdf"))
