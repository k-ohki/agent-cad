"""AgentCAD の本体（実行ファイル）を起動して API を呼ぶ。作例のスクリプト・テスト・画面の自動確認で共用する。

    from agentcad import AgentCAD
    with AgentCAD() as cad:
        doc = cad.call("doc.new", name="Box")["doc"]

実行ファイルは、環境変数 AGENTCAD_EXE か、cargo build（または cargo build --release）で作ったもの（release と debug の新しいほう）。
Cargo の出力先（target-dir）を変えている PC でも、cargo に聞いて見つける。
メソッドの一覧と引数は cad.call("api.help")、または core/agentcad_app/src/api/help.txt。
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import urllib.request
from functools import cache
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class CadError(Exception):
    """API が返したエラー。"""


@cache
def target_directory() -> Path:
    """Cargo の出力先。PC の設定で変わるので cargo に聞き、cargo が使えなければ既定の場所とみなす。"""
    ask = ["cargo", "metadata", "--no-deps", "--format-version", "1"]
    try:
        answer = subprocess.run(ask, cwd=ROOT, capture_output=True, check=True, encoding="utf-8").stdout
        return Path(json.loads(answer)["target_directory"])
    except (OSError, subprocess.CalledProcessError):
        return ROOT / "target"


def find_executable() -> Path:
    if exe := os.environ.get("AGENTCAD_EXE"):
        return Path(exe)
    name = "agentcad.exe" if os.name == "nt" else "agentcad"
    built = [target_directory() / profile / name for profile in ("release", "debug")]
    built = [p for p in built if p.is_file()]
    if not built:
        raise FileNotFoundError("AgentCAD の本体がありません。リポジトリの場所で cargo build を実行してください")
    return max(built, key=lambda p: p.stat().st_mtime)


class AgentCAD:
    """動いている本体。標準入力を閉じると終わる（このプロセスが落ちても残らない）。log: 標準エラーを書くファイル。"""

    def __init__(self, kernel: str = "auto", log=None):
        self.process = subprocess.Popen(
            [find_executable(), "--kernel", kernel, "--port", "0", "--no-browser", "--exit-with-stdin"],
            cwd=ROOT,
            env={**os.environ, "AGENTCAD_ROOT": str(ROOT)},
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=log,
            text=True,
            encoding="utf-8",
        )
        line = self.process.stdout.readline()
        found = re.search(r"http://[\d.]+:\d+/", line)
        if not found:
            raise RuntimeError(f"AgentCAD が起動しません: {line!r}")
        self.url = found[0]

    def call(self, method: str, params: dict | None = None, **more):
        """メソッドを呼んで結果を返す。引数は dict でもキーワードでもよい。エラーは CadError。"""
        body = json.dumps({"id": 1, "method": method, "params": {**(params or {}), **more}}).encode("utf-8")
        request = urllib.request.Request(self.url + "rpc", body, {"Content-Type": "application/json"})
        with urllib.request.urlopen(request) as r:
            answer = json.load(r)
        if "error" in answer:
            raise CadError(answer["error"]["message"])
        return answer["result"]

    def close(self):
        self.process.stdin.close()
        self.process.wait()
        self.process.stdout.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()
