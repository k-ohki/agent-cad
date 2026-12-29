"""AI エージェントの道具（D67）。CAD の API をそのまま呼べる（全権限。利用者の指示）。

道具:
- cad_call: API のメソッドを 1 つ呼ぶ。doc を省くと「今の CAD データ」
- cad_batch: 複数の呼び出しを順に（途中で失敗したらそこで止まる）
- api_help: メソッドの引数と説明
- render_view: 形を画像にして見る（render.py）
- photo_look: パートに付けた写真を、座標の目盛や形を重ねて見る（D181）
- screen_look: 利用者が見ている画面を見る（利用者が「AI と画面を共有」を押している間だけ。D182）
- ui_action: 画面だけの操作（断面表示・表示方向・表示スタイル・CAD データの切り替え・全体表示）。画面に頼む
- run_python: Python を実行する。形はこれで書くのが中心（D103）。modeling.py の Part・Asm・Drawing などが使え、変数は次の呼び出しに残る
結果は要約した JSON（メッシュなどの大きな配列は除く）。
"""

from __future__ import annotations

import base64
import contextlib
import functools
import io
import json
import math
import os
import traceback
from collections.abc import Callable
from typing import Any

import numpy as np

from . import modeling
from .cad import Cad, CadError
from .providers import ToolOutput
from .render import VIEWS, clip_triangles, render_png

#: 結果の JSON の長さの上限（文字）。超えた分は切る
MAX_RESULT = 24000
#: 要約で除くキー（画面用の大きなデータ）
DROP_KEYS = {
    "mesh",
    "parts",
    "positions",
    "indices",
    "face_of_triangle",
    "edges",
    "edge_of_segment",
    "segs",
    "snaps",
    "items",
    "edge_faces",
    "matrix",
    "data",
}

#: 断面の平面 → 法線（viewer.js の断面表示と同じ。法線の向きの側を消して奥を残す）
SECTION_NORMALS = {"Front": (0.0, 0.0, 1.0), "Top": (0.0, 1.0, 0.0), "Right": (1.0, 0.0, 0.0)}
#: CAD データを作るメソッド・変えないメソッド
CREATE = ("doc.new", "doc.demo", "doc.open", "asm.new", "drw.new")
READ_ONLY = (
    "doc.state",
    "doc.faces",
    "doc.list",
    "doc.save",
    "doc.export",
    "kernel.info",
    "api.help",
    "feature.params",
    "feature.dims",
    "photo.look",
    "screen.look",
    "photo.locate",
    "photo.data",
    "asm.mate_options",
    "asm.interference",
    "ui.settings",
)
UI_ACTIONS = ("show_document", "set_view", "section", "section_off", "set_style", "fit", "normal_to")

TOOLS: list[dict] = [
    {
        "name": "cad_call",
        "description": "CAD の API のメソッドを 1 つ呼ぶ。状態を調べる、寸法を 1 つ変える、保存・書き出しなど、小さな操作に使う"
        "（形を作るのは run_python）。params に doc を書かなければ『今の CAD データ』を使う。"
        "引数が分からないときは先に api_help を呼ぶ。",
        "input_schema": {
            "type": "object",
            "properties": {
                "method": {"type": "string", "description": "メソッド名（例: sketch.add, feature.add, doc.state）"},
                "params": {"type": "object", "description": "引数（JSON）"},
            },
            "required": ["method"],
        },
    },
    {
        "name": "cad_batch",
        "description": "複数の API 呼び出しを順に実行する（いくつかの寸法・色を一度に変えるときなど、往復を減らすため）。"
        "途中で失敗したらそこで止まり、それまでの結果と失敗の理由を返す。",
        "input_schema": {
            "type": "object",
            "properties": {
                "calls": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {"method": {"type": "string"}, "params": {"type": "object"}},
                        "required": ["method"],
                    },
                }
            },
            "required": ["calls"],
        },
    },
    {
        "name": "api_help",
        "description": "API のメソッドの引数と説明を返す。method を省くと一覧（名前と 1 行の説明）。名前の前方一致でも引ける（例: 'sketch.'）。",
        "input_schema": {"type": "object", "properties": {"method": {"type": "string"}}, "required": []},
    },
    {
        "name": "render_view",
        "description": "パートかアセンブリの形を画像にして返す（作った形が意図どおりかを目で確かめるために、形を作ったら呼ぶ）。"
        f"view: all（等角・正面・平面・右側面の 4 つを 1 枚に。まずこれ）, {', '.join(VIEWS)}。細かい所は box で範囲を拡大する。section を付けると平面で切って奥の側だけを描く（空洞や内部の部品を見る。"
        "画面の断面表示と同じ指定。切り口は塗らない）。",
        "input_schema": {
            "type": "object",
            "properties": {
                "doc": {"type": "string"},
                "view": {"type": "string", "enum": ["all", *VIEWS]},
                "width": {"type": "integer"},
                "height": {"type": "integer"},
                "look": {
                    "type": "array",
                    "items": {"type": "number"},
                    "description": "view の代わりに向きを角度で: [yaw, pitch]（度。正面 = [0, 0]、右側面 = [90, 0]、上から = [0, 90]）",
                },
                "box": {
                    "type": "array",
                    "items": {"type": "array", "items": {"type": "number"}},
                    "description": "拡大する範囲 [[x0, y0, z0], [x1, y1, z1]]（モデルの mm）",
                },
                "section": {
                    "type": "object",
                    "description": "{plane: Front|Top|Right, offset: 平面からの距離 mm, flip: 反対側を残す}",
                    "properties": {
                        "plane": {"type": "string", "enum": ["Front", "Top", "Right"]},
                        "offset": {"type": "number"},
                        "flip": {"type": "boolean"},
                    },
                },
            },
            "required": [],
        },
    },
    {
        "name": "screen_look",
        "description": "利用者が今見ている画面（ツールバー・ツリー・3D・パネルの全部）を画像にして返す。「この画面の」「ここ」「今選んでいるもの」などと言われたとき、"
        "画面の表示や操作で困っていると言われたときに使う。利用者が「AI と画面を共有」を押している間だけ使え、押していなければエラーになる。",
        "input_schema": {"type": "object", "properties": {}, "required": []},
    },
    {
        "name": "photo_look",
        "description": "パートに付けた写真を、座標の目盛を重ねた画像にして返す。写真の上の点の座標を読む・合わせた形が写真と合うか確かめるときに使う。"
        "普段の目盛は写真の画素（左上が原点、下が +y）。flat か plane で、平面を真正面から見た形に直す（目盛はスケッチの座標。正しいのはその平面の上だけ）。",
        "input_schema": {
            "type": "object",
            "properties": {
                "id": {"type": "string", "description": "写真の ID（Photo1 など）"},
                "doc": {"type": "string"},
                "box": {
                    "type": "array",
                    "items": {"type": "number"},
                    "description": "拡大する範囲 [x0, y0, x1, y1]（目盛の座標）。座標を読むときは、300 画素四方くらいまで狭める",
                },
                "show": {
                    "type": "array",
                    "items": {"type": "array", "items": {"type": "number"}},
                    "description": "印を付ける点（目盛の座標）。読んだ座標が狙った角に乗っているか確かめる",
                },
                "flat": {"type": "boolean", "description": "合わせた平面（カメラなら正面）を真正面から見る"},
                "plane": {"type": "object", "description": "真正面から見る平面（photo.match のあと）"},
                "offset": {"type": "number", "description": "plane から法線の向きに離す距離"},
                "model": {"type": "string", "description": "形を重ねる CAD データの ID（自分でもよい）"},
                "bright": {"type": "number", "description": "明るさ。黒い部品は 2 くらい"},
                "grid": {"type": "boolean"},
                "marks": {"type": "boolean"},
                "size": {"type": "integer", "description": "長い方の画素（既定 1000）"},
            },
            "required": ["id"],
        },
    },
    {
        "name": "ui_action",
        "description": "画面だけの操作を画面に頼む（モデルは変わらない）。"
        "show_document {doc}: その CAD データを画面に出す / set_view {view: front|back|left|right|top|bottom|iso} / "
        "section {plane: Front|Top|Right, offset: mm, flip: bool}: 断面表示 / section_off / "
        "set_style {style: shaded_edges|shaded|hlr|wire|render} / fit: 全体表示 / normal_to {face}: 面に正対。",
        "input_schema": {
            "type": "object",
            "properties": {"action": {"type": "string", "enum": list(UI_ACTIONS)}, "args": {"type": "object"}},
            "required": ["action"],
        },
    },
    {
        "name": "run_python",
        "description": "Python のコードを実行する（全権限）。形を作る・作り直すときの中心の道具。Part・Asm・Drawing と輪郭・条件の関数"
        "（使い方はシステムプロンプト）、call(method, **params)（API を呼ぶ。doc を省くと今の CAD データ）、doc（今の CAD データの ID）、np、math が使える。"
        "変数・関数は次の呼び出しに残る。print した内容、変数 result の値、さわった CAD データの要約（フィーチャーのエラー・外形・体積・"
        "離れた固まりの数）を返す。失敗したら、どの行かと理由を返す。1 回の実行は、利用者が 1 回で元に戻せる。",
        "input_schema": {"type": "object", "properties": {"code": {"type": "string"}}, "required": ["code"]},
    },
]


def _round(x: Any) -> Any:
    if isinstance(x, float):
        return round(x, 4)
    if isinstance(x, dict):
        return {k: _round(v) for k, v in x.items() if k not in DROP_KEYS}
    if isinstance(x, (list, tuple)):
        if len(x) > 80:
            return [_round(v) for v in x[:80]] + [f"…（ほか {len(x) - 80} 件）"]
        return [_round(v) for v in x]
    return x


def _dump(x: Any) -> str:
    s = json.dumps(_round(x), ensure_ascii=False, default=str)
    return s if len(s) <= MAX_RESULT else s[:MAX_RESULT] + "…（長いので省略）"


def _array(text: str, dtype: str) -> np.ndarray:
    """API のメッシュの配列（リトルエンディアンの並びの base64）。"""
    return np.frombuffer(base64.b64decode(text), dtype)


def _triangles(mesh: dict) -> tuple[np.ndarray, np.ndarray, list]:
    """(三角形 (T, 3, 3), 面番号 (T,), 面番号 → 色 (r, g, b))。色は外観（D69）。"""
    points = _array(mesh["positions"], "<f4").reshape(-1, 3).astype(float)
    colors = [tuple(int(c[i : i + 2], 16) / 255 for i in (1, 3, 5)) for c in mesh["face_colors"]]
    triangles = points[_array(mesh["indices"], "<u4").reshape(-1, 3)]
    return triangles, _array(mesh["face_of_triangle"], "<u4").astype(np.int64), colors


def _lumps(mesh: dict) -> int:
    """つながっていない固まりの数。頂点を位置でまとめ、三角形でつながった組を数える（内部の空洞も 1 つと数える）。"""
    points = np.round(_array(mesh["positions"], "<f4").reshape(-1, 3).astype(float), 3)
    vertex = np.unique(points, axis=0, return_inverse=True)[1].reshape(-1)
    tris = vertex[_array(mesh["indices"], "<u4").reshape(-1, 3)]
    group = np.arange(vertex.max() + 1)
    while True:  # 三角形の 3 点を、いちばん小さい番号にそろえていく
        low = group[tris].min(1)
        new = group.copy()
        for k in range(3):
            np.minimum.at(new, group[tris[:, k]], low)
        new = new[new]
        if (new == group).all():
            return len(np.unique(group[tris]))
        group = new


class Desk:
    """run_python の 1 回の実行から、本体の API を呼ぶ口（modeling.py に渡す）。
    さわった CAD データを覚え、その間の操作を元に戻す 1 回分にまとめる。"""

    def __init__(self, tools: CadTools):
        self.tools = tools
        self.touched: list[str] = []

    def call(self, method: str, params: dict | None = None, **more) -> Any:
        params = {**(params or {}), **more}
        doc = self.tools.target(method, params)
        if doc and method not in READ_ONLY:
            self._touch(doc)
        res = self.tools.call(method, params)
        if method in CREATE:
            self._touch(res["doc"])
        return res

    def _touch(self, doc: str):
        if doc not in self.touched and doc in self.tools.cad.docs():
            self.touched.append(doc)
            self.tools.cad.call("edit.group", {"doc": doc, "label": "AI の Python"})

    def reuse(self, method: str, name: str, params: dict) -> str | None:
        """この会話で同じ名前の CAD データを作ってあれば、その ID（作り直すとき、CAD データを増やさずに中身を入れ替える）。図面はモデルも同じもの。"""
        key = (method, name, params.get("model"))
        doc = self.tools.made.get(key)
        if doc in self.tools.cad.docs():
            self.tools.doc = doc
            self.tools.emit({"type": "doc", "doc": doc})
            return doc
        self.naming = key
        return None

    def close(self):
        open_docs = self.tools.cad.docs()
        self.touched = [d for d in self.touched if d in open_docs]
        for doc in self.touched:
            self.tools.cad.call("edit.group", {"doc": doc})


class CadTools:
    """道具の実行。"""

    def __init__(self, cad: Cad, emit: Callable[[dict], None] = lambda e: None):
        self.cad = cad
        self.emit = emit
        self.doc: str | None = None  # 今の CAD データ
        self.reset()

    def reset(self):
        """新しい会話: Python の変数と、作った CAD データの名前を忘れる。"""
        self.names: dict[str, Any] = {}  # run_python の変数（次の呼び出しに残る）
        self.made: dict[tuple, str] = {}  # (メソッド, 名前, モデル) → modeling.py で作った CAD データ

    # ------------------------------------------------------------ API
    def call(self, method: str, params: dict | None = None) -> Any:
        params = dict(params or {})
        if doc := self.target(method, params):
            params["doc"] = doc
        res = self.cad.call(method, params)
        self._track(method, params, res)
        return res

    def target(self, method: str, params: dict) -> str | None:
        """呼び出しの相手の CAD データ（省いてあれば今の CAD データ）。CAD データを取らないメソッドなら None。"""
        known = self.cad.help.get(method)
        if known is None:
            raise CadError(f"未知のメソッド: {method}（api_help で一覧を見られます）")
        return params.get("doc") or (self.doc if known["params"].startswith("(doc") else None)

    def _track(self, method: str, params: dict, res: Any):
        """CAD データが変わる呼び出しなら「今の CAD データ」を覚え、画面に知らせる。"""
        if method in CREATE:
            self.doc = res["doc"]
            self.emit({"type": "doc", "doc": self.doc})
            return
        if method == "doc.close" and params.get("doc") == self.doc:
            self.doc = None
        if method not in READ_ONLY:
            self.emit({"type": "changed", "doc": params.get("doc", self.doc)})

    def summary(self, res: Any) -> Any:
        """状態の要約。パートには体積と外形（外接箱）を足す（画面の既定では体積を計算しないので。D66）。"""
        if not (isinstance(res, dict) and res.get("kind") == "part"):
            return res
        out = dict(res)
        mesh = res.get("mesh")
        if res["has_body"]:
            out["volume"] = self.cad.call("doc.state", {"doc": res["doc"], "mesh": False, "volume": True})["volume"]
        if mesh:
            out["bbox"] = mesh["bbox"]
            out["face_names"] = mesh["face_names"]  # 面の名前（スケッチの面・フィレット・合致の指定に使う）
        out["sketches"] = [{k: s[k] for k in ("id", "name", "shown")} for s in res["sketches"]]
        if photos := res.get("photos"):
            keys = ("id", "name", "size", "focal", "missing", "error", "underlay")
            shown = [{k: p[k] for k in keys} | {"fit": (p["fit"] or {}).get("by")} for p in photos["list"]]
            out["photos"] = photos | {"list": shown}
        out["planes"] = [{k: p[k] for k in ("ref", "name")} for p in res["planes"]]
        return out

    # ------------------------------------------------------------ 道具
    def run(self, name: str, args: dict, call_id: str) -> ToolOutput:
        try:
            if "__invalid_json__" in args:
                raise ValueError(f"引数が JSON として読めません: {str(args['__invalid_json__'])[:200]}")
            fn = getattr(self, "t_" + name, None)
            if fn is None:
                raise ValueError(f"未知の道具: {name}")
            text, images = fn(**args)
            return ToolOutput(call_id, text, images)
        except TypeError as e:
            return ToolOutput(call_id, f"引数が違います: {e}", is_error=True)
        except (CadError, ValueError) as e:
            return ToolOutput(call_id, f"エラー: {e}", is_error=True)
        except Exception as e:
            return ToolOutput(
                call_id, f"内部エラー: {type(e).__name__}: {e}\n{traceback.format_exc()[-1500:]}", is_error=True
            )

    def t_cad_call(self, method: str, params: dict | None = None):
        if not isinstance(method, str):
            raise ValueError("method は文字列で指定してください")
        return _dump(self.summary(self.call(method, params if isinstance(params, dict) else {}))), []

    def t_cad_batch(self, calls: list):
        if not isinstance(calls, list):
            raise ValueError("calls は配列で指定してください")
        out = []
        for i, c in enumerate(calls):
            try:
                res = self.call(c.get("method", ""), c.get("params") or {})
            except (CadError, ValueError, TypeError) as e:
                out.append({"index": i, "method": c.get("method"), "error": str(e)})
                return _dump({"stopped_at": i, "results": out}), []
            short = {k: res[k] for k in ("doc", "created") if isinstance(res, dict) and k in res}
            out.append({"index": i, "method": c.get("method"), **short})
        last = self.summary(res) if calls else None  # 最後の状態だけ詳しく
        return _dump({"ok": len(calls), "results": out, "last_state": last}), []

    def t_api_help(self, method: str = ""):
        found = [h for name, h in sorted(self.cad.help.items()) if name.startswith(method)]
        if method and (method in self.cad.help or len(found) <= 8):
            rows = [f"{h['method']}{h['params']}\n{h['text']}" for h in found]
        else:
            rows = [f"{h['method']}: {h['text'].splitlines()[0]}" for h in found]
        return ("\n\n" if method else "\n").join(rows) or f"見つかりません: {method}", []

    def t_render_view(
        self,
        doc: str | None = None,
        view: str = "all",
        width: int = 800,
        height: int = 600,
        section: dict | None = None,
        look: list | None = None,
        box: list | None = None,
    ):
        did = doc or self.doc
        if did is None:
            raise ValueError("CAD データがありません（先に doc.new などで作ってください）")
        width, height = max(200, min(int(width), 1600)), max(150, min(int(height), 1200))
        tris, fids, colors = self._shape(did)
        if not len(tris):
            return "形がありません（ボディが無い）", []
        cut = ""
        if section:
            n = SECTION_NORMALS.get(section.get("plane", "Front"))
            if n is None:
                raise ValueError(f"section.plane は Front / Top / Right: {section.get('plane')}")
            off = float(section.get("offset") or 0)
            if section.get("flip"):
                n, off = tuple(-x for x in n), -off
            tris, fids = clip_triangles(tris, fids, n, off)
            cut = f"、{section.get('plane', 'Front')} から {float(section.get('offset') or 0):g} mm で切断"
            if not len(tris):
                return f"切った奥の側に形がありません{cut}", []
        if box is not None and np.shape(box) != (2, 3):
            raise ValueError("box は [[x0, y0, z0], [x1, y1, z1]] で指定してください")
        if look is not None:
            view = (float(look[0]), float(look[1]))
        png = render_png(tris, fids, view, width, height, colors, box)
        lo, hi = tris.reshape(-1, 3).min(0), tris.reshape(-1, 3).max(0)
        return f"view={view}{cut}、外形 {np.round(lo, 2).tolist()} 〜 {np.round(hi, 2).tolist()}（mm、Y が上）", [png]

    def t_photo_look(self, id: str, **params):
        res = self.call("photo.look", {"id": id, **params})
        png = base64.b64decode(res.pop("png"))
        return _dump(res), [png]

    def t_screen_look(self):
        res = self.call("screen.look", {})
        png = base64.b64decode(res.pop("png"))
        return _dump(res), [png]

    def _shape(self, did: str) -> tuple[np.ndarray, np.ndarray, list]:
        """CAD データの形: (三角形, 面番号, 面番号 → 色)。アセンブリは部品を置いた形。"""
        state = self.cad.call("doc.state", {"doc": did})
        if state["kind"] == "part":
            placed = [(state["mesh"], np.eye(4))]
        elif state["kind"] == "assembly":
            placed = [
                (state["parts"].get(c["source"]), np.reshape(c["matrix"], (4, 4)))
                for c in state["components"]
                if not c["hidden"]
            ]
        else:
            raise ValueError("画像にできるのはパートかアセンブリです（図面は drw.export で PDF にできます）")
        triangles, faces, colors = [np.empty((0, 3, 3))], [np.empty(0, np.int64)], []
        for mesh, m in placed:
            if mesh:
                t, f, c = _triangles(mesh)
                triangles.append(t @ m[:3, :3].T + m[:3, 3])
                faces.append(f + len(colors))
                colors += c
        return np.concatenate(triangles), np.concatenate(faces), colors

    def t_ui_action(self, action: str, args: dict | None = None):
        if action not in UI_ACTIONS:
            raise ValueError(f"未知の画面操作: {action}")
        args = dict(args or {})
        if action == "show_document":
            args.setdefault("doc", self.doc)
            if args["doc"] not in self.cad.docs():
                raise ValueError(f"CAD データ {args['doc']} は開かれていません")
            self.doc = args["doc"]
        self.emit({"type": "ui", "action": action, "args": args})
        return f"画面に頼みました: {action} {json.dumps(args, ensure_ascii=False)}", []

    def t_run_python(self, code: str):
        out, desk = io.StringIO(), Desk(self)
        error = None
        try:
            with contextlib.redirect_stdout(out):
                exec(
                    compile(code, "<agent>", "exec"), self._namespace(desk)
                )  # 全権限（利用者の指示: 個人用なので制限しない）
        except (Exception, SystemExit) as e:
            error = _where(e, code)
        finally:
            desk.close()
        parts = [out.getvalue().rstrip()[:MAX_RESULT]]
        if error is None and self.names.get("result") is not None:
            parts.append("result = " + _dump(self.summary(self.names["result"])))
        parts += [self._report(doc) for doc in desk.touched]
        text = "\n".join(p for p in parts if p)
        if error:
            raise ValueError(f"{error}\n{text}".rstrip())
        return text or "(出力なし)", []

    def _namespace(self, desk: Desk) -> dict:
        """実行するコードの変数。前の実行のものを残し、道具は今回の口につなぎ直す。"""
        kit = {k: v for k, v in vars(modeling).items() if not k.startswith("_")}
        for name in ("Part", "Asm", "Drawing"):
            kit[name] = functools.partial(self._make, desk, kit[name])
        for old in self.names.values():
            if isinstance(old, (modeling.Part, modeling.Asm, modeling.Drawing)):
                old.api = desk  # 前の実行で作った p などを、続けて使えるように
        call = lambda method, **params: desk.call(method, params)
        self.names.update(kit, cad=desk, call=call, doc=self.doc, np=np, math=math, os=os, result=None)
        return self.names

    def _make(self, desk: Desk, kind: type, *args, **kw):
        desk.naming = None
        made = kind(desk, *args, **kw)
        if desk.naming:
            self.made[desk.naming] = made.doc
        return made

    def _report(self, doc: str) -> str:
        """CAD データの短い要約。うまくいかなかったフィーチャー・合致・寸法は理由も出す。"""
        st = self.cad.call("doc.state", {"doc": doc, "volume": True})
        head = f"[{st['name']} ({doc})]"
        if st["kind"] == "part":
            bad = [f"  {t['name']}: {t['state']} {t['message']}" for t in st["tree"] if t["type"] != "sketch"
                   and t["state"] in ("error", "warning")]  # fmt: skip
            line = f"{head} フィーチャー {len(st['tree'])}"
            if mesh := st.get("mesh"):
                lo, hi = np.round(mesh["bbox"], 2).tolist()
                line += f"、外形 {lo}..{hi}、体積 {st['volume'] or 0:.6g} mm³"
                if (n := _lumps(mesh)) > 1:
                    line += f"、離れた固まり {n} 個（内部の空洞も 1 個と数える）"
            return "\n".join([line + ("" if mesh else "、形はまだ無い"), *bad])
        if st["kind"] == "assembly":
            bad = [f"  合致のエラー: {st['error']}"] if st["error"] else []
            return "\n".join(
                [f"{head} 部品 {len(st['components'])}、合致 {len(st['mates'])}、{_dump(st['solve'])}", *bad]
            )
        bad = [f"  寸法のエラー: {d['error']}" for d in st["dims"] if d.get("error")]
        return "\n".join([f"{head} ビュー {len(st['views'])}、寸法・注記 {len(st['dims'])}", *bad])


def _where(e: BaseException, code: str) -> str:
    """失敗した行（呼び出したコードの中のもの）と理由。"""
    if isinstance(e, SyntaxError):
        return f"{e.lineno} 行目が読めません: {e.msg}\n  {(e.text or '').strip()}"
    lines = code.splitlines()
    steps = [f.lineno for f in traceback.extract_tb(e.__traceback__) if f.filename == "<agent>"]
    trail = "\n".join(f"  {n} 行目: {lines[n - 1].strip()}" for n in steps if 0 < n <= len(lines))
    known = isinstance(e, (CadError, modeling.ModelingError))
    return f"{'' if known else type(e).__name__ + ': '}{e}\n{trail}"
