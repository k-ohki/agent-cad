"""本体の API を呼ぶ口（POST /rpc）。"""

from __future__ import annotations

import json
import urllib.request
from typing import Any


class CadError(Exception):
    """本体が返したエラー（文面はそのまま AI に見せる）。"""


class Cad:
    def __init__(self, url: str):
        self.url = url.rstrip("/") + "/rpc"
        self._help: dict[str, dict] | None = None

    def call(self, method: str, params: dict | None = None) -> Any:
        body = json.dumps({"id": 1, "method": method, "params": params or {}}).encode("utf-8")
        req = urllib.request.Request(self.url, body, {"Content-Type": "application/json"})
        with urllib.request.urlopen(req) as r:  # 大きな再生成もあるので、時間は切らない
            res = json.load(r)
        if "error" in res:
            raise CadError(res["error"]["message"])
        return res["result"]

    @property
    def help(self) -> dict[str, dict]:
        """メソッド → {method, params, text}。"""
        if self._help is None:
            self._help = {h["method"]: h for h in self.call("api.help")}
        return self._help

    def docs(self) -> dict[str, dict]:
        """開いている CAD データ: ID → {doc, name, path, modified, kind}。"""
        return {d["doc"]: d for d in self.call("doc.list")}
