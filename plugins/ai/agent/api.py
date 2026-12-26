"""このプラグインが受け持つ API のメソッド（agent.*）。会話は 1 つ（個人用なので）。"""

from __future__ import annotations

import base64

from .cad import Cad
from .config import save_config, update_config
from .session import AgentSession

IMAGE_TYPES = ("image/png", "image/jpeg", "image/gif", "image/webp")


class AgentApi:
    def __init__(self, cad: Cad):
        self.session = AgentSession(cad)
        self.methods = {
            "agent.settings": self.settings,
            "agent.chat": self.chat,
            "agent.poll": self.poll,
            "agent.stop": self.stop,
            "agent.reset": self.reset,
        }

    def call(self, method: str, params: dict | None = None):
        params = {k: v for k, v in (params or {}).items() if k != "_client"}
        return self.methods[method](**params)

    def settings(self, **values):
        """AI の設定を変えて（引数なしなら読むだけ）返す。provider / api_key（空文字は変えない、"-" で消す）/ model / base_url /
        effort / web_search / max_steps。保存先は ~/.agentcad/agent.json。接続先・キー・モデルを変えると会話は新しくなる。"""
        s = self.session
        if values:
            update_config(s.cfg, values)
            save_config(s.cfg)
            if any(k in values for k in ("provider", "api_key", "model", "base_url")):
                s.reset()
        return {**s.cfg.public(), "running": s.running}

    def chat(self, text: str, images: list | None = None, doc: str | None = None):
        """依頼を送る（裏で動き始めてすぐ返る。経過は agent.poll）。images: [{media_type, data（base64）}]。doc: 今の CAD データ。"""
        found = []
        for im in images or []:
            kind = im.get("media_type", "image/png")
            if kind not in IMAGE_TYPES:
                raise ValueError(f"使えない画像の形式: {kind}")
            found.append((kind, base64.b64decode(im["data"])))
        self.session.chat(text, found, doc)
        return {"running": True}

    def poll(self, since: int = 0, wait: float = 0.0, talk: int | None = None):
        """since 番目より後のイベントと、次の番号・会話の番号（talk）・実行中か。wait 秒まで新しいイベントを待つ。
        talk を渡すと、会話が新しくなっていたときは最初から返す。"""
        return self.session.poll(int(since), min(float(wait), 25.0), talk)

    def stop(self):
        self.session.stop()
        return {"running": self.session.running}

    def reset(self):
        """新しい会話にする。"""
        self.session.reset()
        return {"running": self.session.running}
