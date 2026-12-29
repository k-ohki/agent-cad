"""AI アシスタント（D67）。実際の AI の API は呼ばない（台本どおりに答える偽のモデル・偽のクライアントで確かめる）。

    python -m pytest plugins/ai/tests

CAD の操作は、本体（先に core/agentcad_app で cargo build）を起動して確かめる。"""

import base64
import json
import re
import struct
import textwrap
import threading
import types

import numpy as np
import pytest

from agent import modeling
from agent.api import AgentApi
from agent.cad import Cad
from agent.config import AgentConfig, load_config, save_config, update_config
from agent.prompt import SYSTEM_PROMPT
from agent.providers import AnthropicProvider, OpenAICompatProvider, ToolCall, ToolOutput, Turn
from agent.render import _png
from agent.session import AgentSession
from agent.tools import TOOLS, CadTools
from agentcad import AgentCAD, CadError


@pytest.fixture
def app():
    with AgentCAD("prism") as app:
        yield app


@pytest.fixture
def cad(app):
    return Cad(app.url)


class ScriptedProvider:
    """台本（Turn の列）どおりに答える。受け取った道具の結果を記録する。"""

    def __init__(self, turns):
        self.turns = list(turns)
        self.user = []
        self.results = []

    def add_user(self, text, images=()):
        self.user.append((text, list(images)))

    def add_tool_results(self, outs):
        self.results.append(outs)

    def step(self, system, tools, on_text=lambda s: None, on_thinking=lambda s: None):
        t = self.turns.pop(0)
        if t.text:
            on_text(t.text)
        return t


def run_session(cad, turns, text="箱を作って", images=()):
    prov = ScriptedProvider(turns)
    s = AgentSession(cad, AgentConfig(api_key="x"), provider_factory=lambda cfg: prov)
    s.chat(text, images)
    s.thread.join(10)
    assert not s.running
    return s, prov, s.poll(0)["events"]


def test_session_builds_a_part_and_drives_the_ui(cad):
    turns = [
        Turn(calls=[ToolCall("1", "cad_call", {"method": "doc.new", "params": {"name": "Box"}})], stop="tool_use"),
        Turn(
            text="箱を作ります。",
            calls=[
                ToolCall(
                    "2",
                    "cad_batch",
                    {
                        "calls": [
                            {"method": "sketch.new", "params": {"plane": {"plane": "Front"}}},
                            {
                                "method": "sketch.add",
                                "params": {"kind": "polyline", "points": [[0, 0], [40, 0], [40, 20], [0, 20]]},
                            },
                            {"method": "sketch.end"},
                            {
                                "method": "feature.add",
                                "params": {"type": "extrude", "sketch": "Sketch1", "distance": 10},
                            },
                        ]
                    },
                )
            ],
            stop="tool_use",
        ),
        Turn(
            calls=[
                ToolCall("3", "render_view", {"view": "iso", "width": 320, "height": 240}),
                ToolCall("4", "ui_action", {"action": "section", "args": {"plane": "Front", "offset": 5}}),
            ],
            stop="tool_use",
        ),
        Turn(text="40×20×10 の箱を作りました。", stop="end_turn"),
    ]
    s, prov, ev = run_session(cad, turns)
    types_ = [e["type"] for e in ev]
    assert types_[0] == "user" and types_[-1] == "done" and "error" not in types_, ev
    doc = next(e["doc"] for e in ev if e["type"] == "doc")
    st = cad.call("doc.state", {"doc": doc, "mesh": False, "volume": True})
    assert st["name"] == "Box" and st["volume"] == pytest.approx(40 * 20 * 10)
    batch = prov.results[1][0]
    assert not batch.is_error and json.loads(batch.text)["ok"] == 4
    assert json.loads(batch.text)["last_state"]["volume"] == pytest.approx(8000)  # 要約に体積が入る
    img = next(e for e in ev if e["type"] == "tool_result" and e["name"] == "render_view")
    assert (
        img["image"].startswith("data:image/png;base64,") and prov.results[2][0].images[0][:8] == b"\x89PNG\r\n\x1a\n"
    )
    assert {"type": "ui", "action": "section", "args": {"plane": "Front", "offset": 5}} in ev
    assert "".join(e["text"] for e in ev if e["type"] == "text").endswith("作りました。")
    assert "今の CAD データ: なし" in prov.user[0][0]  # 依頼の文に今の CAD データを添える


def test_tool_errors_are_returned_to_the_model(cad):
    turns = [
        Turn(
            calls=[
                ToolCall("1", "cad_call", {"method": "no.such"}),
                ToolCall(
                    "2",
                    "cad_batch",
                    {"calls": [{"method": "doc.new"}, {"method": "sketch.add", "params": {"kind": "x"}}]},
                ),
                ToolCall("3", "run_python", {"code": "print(call('doc.list'))\nresult = 1 + 1"}),
                ToolCall("4", "bogus", {}),
            ],
            stop="tool_use",
        ),
        Turn(text="完了", stop="end_turn"),
    ]
    s, prov, ev = run_session(cad, turns)
    r = prov.results[0]
    assert r[0].is_error and "未知のメソッド" in r[0].text
    b = json.loads(r[1].text)
    assert b["stopped_at"] == 1 and "error" in b["results"][1]
    assert not r[2].is_error and "result = 2" in r[2].text
    assert r[3].is_error


def test_stop_and_max_steps(cad):
    loop = [Turn(calls=[ToolCall(str(i), "api_help", {"method": "doc."})], stop="tool_use") for i in range(5)]
    prov = ScriptedProvider(loop)
    s = AgentSession(cad, AgentConfig(api_key="x", max_steps=3), provider_factory=lambda cfg: prov)
    s.chat("x")
    s.thread.join(10)
    ev = s.poll(0)["events"]
    assert any(e["type"] == "error" and "上限" in e["message"] for e in ev)
    with pytest.raises(ValueError):
        s.chat("  ")


def test_agent_methods(cad, tmp_path, monkeypatch):
    monkeypatch.setenv("AGENTCAD_AGENT_CONFIG", str(tmp_path / "agent.json"))
    api = AgentApi(cad)
    st = api.call("agent.settings", {"api_key": "sk-test-123456", "effort": "high", "_client": "w1"})
    assert st["has_key"] and st["key_hint"] == "…3456" and "api_key" not in st
    assert json.load(open(tmp_path / "agent.json", encoding="utf-8"))["api_key"] == "sk-test-123456"
    prov = ScriptedProvider([Turn(text="こんにちは", stop="end_turn")])
    api.session.provider_factory = lambda cfg: prov
    api.call("agent.chat", {"text": "hi", "images": [{"media_type": "image/png", "data": "iVBORw0KGgo="}]})
    api.session.thread.join(10)
    out = api.call("agent.poll", {"since": 1, "wait": 5})
    assert [e["type"] for e in out["events"]] == ["text", "done"] and not out["running"]
    assert prov.user[0][1][0][0] == "image/png"
    # 会話が新しくなったら、前の会話で数えた since では取りこぼさず、最初から返す
    api.call("agent.settings", {"model": "other"})
    prov.turns = [Turn(text="別の会話", stop="end_turn")]
    api.call("agent.chat", {"text": "hi"})
    api.session.thread.join(10)
    new = api.call("agent.poll", {"since": out["next"], "talk": out["talk"]})
    assert [e["type"] for e in new["events"]] == ["user", "text", "done"] and new["talk"] != out["talk"]
    assert api.call("agent.poll", {"since": new["next"], "talk": new["talk"]})["events"] == []
    with pytest.raises(ValueError):
        api.call("agent.settings", {"provider": "nope"})


def test_the_app_runs_the_plugin(app, tmp_path, monkeypatch):
    """本体が plugin.json のとおりに起動し、agent.* を取り次ぐ。待っている間も、ほかの呼び出しに答える。"""
    (listed,) = [p for p in app.call("plugins.list") if p["id"] == "ai"]
    assert listed["panel"] == "/plugins/ai/panel.js" and not listed["running"]
    assert app.call("agent.poll", since=0) == {"events": [], "next": 0, "talk": 0, "running": False}
    (listed,) = [p for p in app.call("plugins.list") if p["id"] == "ai"]
    assert listed["running"]
    with pytest.raises(CadError, match="依頼の文を入れてください"):
        app.call("agent.chat", text=" ")
    with pytest.raises(CadError, match="bogus"):
        app.call("agent.poll", bogus=1)


def test_render_view_places_the_parts_of_an_assembly(cad):
    t = CadTools(cad)
    t.call("doc.new")
    part = t.doc
    t.call("sketch.new", {"plane": {"plane": "Front"}})
    t.call("sketch.add", {"kind": "rect", "points": [[0, 0], [10, 20]]})
    t.call("sketch.end")
    t.call("feature.add", {"type": "extrude", "sketch": "Sketch1", "distance": 5})
    t.call("asm.new")
    t.call("asm.add", {"part": part})
    t.call("asm.add", {"part": part, "position": [100, 0, 0]})
    out = t.run("render_view", {"view": "front", "width": 200, "height": 150}, "x")
    assert "[0.0, 0.0, 0.0] 〜 [110.0, 20.0, 5.0]" in out.text and len(out.images) == 1, out.text


def test_config_roundtrip(tmp_path, monkeypatch):
    monkeypatch.setenv("AGENTCAD_AGENT_CONFIG", str(tmp_path / "a.json"))
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)
    c = load_config()
    assert c.provider == "anthropic" and c.model_name == "claude-opus-5-5" and c.api_key == ""
    update_config(c, {"provider": "openai", "api_key": "k", "base_url": "http://localhost:11434/v1", "model": "llama3"})
    save_config(c)
    c2 = load_config()
    assert (c2.provider, c2.api_key, c2.url, c2.model_name) == ("openai", "k", "http://localhost:11434/v1", "llama3")
    update_config(c2, {"api_key": ""})
    assert c2.api_key == "k"  # 空文字は変えない
    update_config(c2, {"api_key": "-"})
    assert c2.api_key == ""


# ---------------------------------------------------------------- 接続先（偽のクライアント）


class FakeStream:
    def __init__(self, events, final):
        self.events, self.final = events, final

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def __iter__(self):
        return iter(self.events)

    def get_final_message(self):
        return self.final


def test_anthropic_request_and_parsing():
    pytest.importorskip("anthropic")  # AnthropicProvider.step が SDK を import する（SDK の無い環境では飛ばす）
    seen = {}
    final = types.SimpleNamespace(
        stop_reason="tool_use",
        stop_details=None,
        content=[
            types.SimpleNamespace(type="thinking", thinking="…"),
            types.SimpleNamespace(type="text", text="作ります"),
            types.SimpleNamespace(type="tool_use", id="tu1", name="cad_call", input={"method": "doc.new"}),
        ],
    )

    def stream(**params):
        seen.update(params)
        return FakeStream(
            [
                types.SimpleNamespace(type="text", text="作り"),
                types.SimpleNamespace(type="text", text="ます"),
                types.SimpleNamespace(type="thinking", thinking="考え中"),
            ],
            final,
        )

    client = types.SimpleNamespace(beta=types.SimpleNamespace(messages=types.SimpleNamespace(stream=stream)))
    p = AnthropicProvider(AgentConfig(api_key="k", effort="high"), client=client)
    p.add_user("箱", [("image/png", b"\x89PNG")])
    texts, thoughts = [], []
    t = p.step("SYS", TOOLS, on_text=texts.append, on_thinking=thoughts.append)
    assert seen["model"] == "claude-opus-5-5" and seen["max_tokens"] == 64000
    assert seen["thinking"] == {"type": "adaptive", "display": "summarized"} and seen["output_config"] == {
        "effort": "high"
    }
    assert seen["fallbacks"] == "default" and seen["betas"] == ["server-side-fallback-2026-07-01"]
    assert seen["cache_control"] == {"type": "ephemeral"} and seen["system"][0]["text"] == "SYS"
    assert all(x.get("eager_input_streaming") for x in seen["tools"] if "input_schema" in x)
    assert any(x.get("type") == "web_search_20260209" for x in seen["tools"])
    assert seen["messages"][0]["content"][0]["type"] == "image"
    assert texts == ["作り", "ます"] and thoughts == ["考え中"]
    assert t.stop == "tool_use" and t.text == "作ります" and t.calls[0].name == "cad_call"
    assert p.messages[-1] == {"role": "assistant", "content": final.content}  # 思考のブロックもそのまま返す
    p.add_tool_results([ToolOutput("tu1", "ok", [b"\x89PNG"])])
    blk = p.messages[-1]["content"][0]
    assert blk["type"] == "tool_result" and blk["tool_use_id"] == "tu1" and blk["content"][0]["type"] == "image"
    # 代替の無いモデル・effort なしでは送らない
    q = AnthropicProvider(
        AgentConfig(api_key="k", model="claude-haiku-4-5", effort="", web_search=False), client=client
    )
    prm = q.params("S", TOOLS)
    assert (
        "fallbacks" not in prm
        and "output_config" not in prm
        and not any(x.get("type") == "web_search_20260209" for x in prm["tools"])
    )


def test_openai_compatible_tool_roundtrip():
    calls = []

    def post(url, body, headers):
        calls.append((url, body, headers))
        if len(calls) == 1:
            return {
                "choices": [
                    {
                        "finish_reason": "tool_calls",
                        "message": {
                            "role": "assistant",
                            "content": None,
                            "tool_calls": [
                                {
                                    "id": "c1",
                                    "type": "function",
                                    "function": {"name": "cad_call", "arguments": json.dumps({"method": "doc.list"})},
                                }
                            ],
                        },
                    }
                ]
            }
        return {"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": "完了"}}]}

    p = OpenAICompatProvider(AgentConfig(provider="openai", api_key="k", model="gpt-x"), post=post)
    p.add_user("やって", [("image/png", b"\x89PNG")])
    t = p.step("SYS", TOOLS)
    url, body, headers = calls[0]
    assert url == "https://api.openai.com/v1/chat/completions" and headers["Authorization"] == "Bearer k"
    assert body["model"] == "gpt-x" and body["messages"][0] == {"role": "system", "content": "SYS"}
    assert (
        body["tools"][0]["function"]["name"] == "cad_call" and body["messages"][1]["content"][0]["type"] == "image_url"
    )
    assert t.stop == "tool_use" and t.calls[0].input == {"method": "doc.list"}
    p.add_tool_results([ToolOutput("c1", "[]", [b"\x89PNG"])])
    assert p.messages[-2]["role"] == "tool" and p.messages[-1]["content"][0]["type"] == "image_url"
    t = p.step("SYS", TOOLS)
    assert t.stop == "end_turn" and t.text == "完了"


def test_cad_tools_defaults_to_current_doc(cad):
    events = []
    t = CadTools(cad, emit=events.append)
    t.call("doc.new", {"name": "A"})
    assert t.doc and events[-1] == {"type": "doc", "doc": t.doc}
    st = t.call("doc.state", {"mesh": False})  # doc を省くと今の CAD データ
    assert st["name"] == "A"
    out = t.run("api_help", {"method": "sketch.add"}, "x")
    assert "polyline" in out.text and not out.is_error


def test_anthropic_sdk_against_local_fake_server(tmp_path):
    """本物の SDK（anthropic）で、手元の偽の API サーバへ要求を送る。送る JSON・ヘッダと、ストリーミング（SSE）の読み取りを確かめる。"""
    pytest.importorskip("anthropic")
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    seen = {}

    def sse(name, data):
        return f"event: {name}\ndata: {json.dumps(data)}\n\n"

    body = "".join(
        [
            sse(
                "message_start",
                {
                    "type": "message_start",
                    "message": {
                        "id": "msg_1",
                        "type": "message",
                        "role": "assistant",
                        "model": "claude-opus-5-5",
                        "content": [],
                        "stop_reason": None,
                        "stop_sequence": None,
                        "usage": {"input_tokens": 10, "output_tokens": 0},
                    },
                },
            ),
            sse(
                "content_block_start",
                {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}},
            ),
            sse(
                "content_block_delta",
                {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "作り"}},
            ),
            sse(
                "content_block_delta",
                {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "ます"}},
            ),
            sse("content_block_stop", {"type": "content_block_stop", "index": 0}),
            sse(
                "content_block_start",
                {
                    "type": "content_block_start",
                    "index": 1,
                    "content_block": {"type": "tool_use", "id": "toolu_1", "name": "cad_call", "input": {}},
                },
            ),
            sse(
                "content_block_delta",
                {
                    "type": "content_block_delta",
                    "index": 1,
                    "delta": {
                        "type": "input_json_delta",
                        "partial_json": '{"method": "doc.new", "params": {"name": "A"}}',
                    },
                },
            ),
            sse("content_block_stop", {"type": "content_block_stop", "index": 1}),
            sse(
                "message_delta",
                {
                    "type": "message_delta",
                    "delta": {"stop_reason": "tool_use", "stop_sequence": None},
                    "usage": {"output_tokens": 20},
                },
            ),
            sse("message_stop", {"type": "message_stop"}),
        ]
    ).encode()

    class H(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def do_POST(self):
            seen["path"] = self.path
            seen["headers"] = dict(self.headers)
            seen["body"] = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    try:
        cfg = AgentConfig(api_key="sk-test", base_url=f"http://127.0.0.1:{srv.server_address[1]}", effort="high")
        p = AnthropicProvider(cfg)
        p.add_user("作って")
        texts = []
        t = p.step("SYS", TOOLS, on_text=texts.append)
    finally:
        srv.shutdown()
    b, h = seen["body"], {k.lower(): v for k, v in seen["headers"].items()}
    assert seen["path"].startswith("/v1/messages"), seen["path"]
    assert h.get("x-api-key") == "sk-test" or h.get("authorization") == "Bearer sk-test", sorted(h)
    assert "server-side-fallback-2026-07-01" in h.get("anthropic-beta", "")
    assert b["model"] == "claude-opus-5-5" and b["stream"] is True and b["fallbacks"] == "default"
    assert b["thinking"] == {"type": "adaptive", "display": "summarized"} and b["output_config"] == {"effort": "high"}
    assert b["cache_control"] == {"type": "ephemeral"} and b["tools"][0]["eager_input_streaming"] is True
    assert texts == ["作り", "ます"] and t.stop == "tool_use" and t.text == "作ります"
    assert t.calls[0].name == "cad_call" and t.calls[0].input == {"method": "doc.new", "params": {"name": "A"}}
    p.add_tool_results([ToolOutput("toolu_1", "ok")])
    assert p.messages[1]["role"] == "assistant" and p.messages[2]["content"][0]["tool_use_id"] == "toolu_1"


def test_clip_triangles_keeps_far_side():
    """render_view の section（D68）: n·p <= offset の側だけを残し、またぐ三角形は切る。"""
    import numpy as np

    from agent.render import clip_triangles

    tris = np.array(
        [
            [[0, 0, -1], [1, 0, -1], [0, 1, -2]],  # 全部奥 → そのまま
            [[0, 0, 1], [1, 0, 1], [0, 1, 2]],  # 全部手前 → 消える
            [[0, 0, -1], [1, 0, -1], [0, 1, 1]],
        ],
        float,
    )  # またぐ → 切る（頂点 2 つが奥: 四角形 → 2 枚）
    t, f = clip_triangles(tris, np.array([7, 8, 9]), (0, 0, 1), 0.0)
    assert sorted(f.tolist()) == [7, 9, 9] and (t[..., 2] <= 1e-12).all()
    t2, _ = clip_triangles(tris, None, (0, 0, -1), 0.0)  # 反対側（flip）
    assert (t2[..., 2] >= -1e-12).all() and len(t2) == 2


# ---------------------------------------------------------------- 形を Python で書く（D103）
@pytest.fixture(scope="module")
def solid():
    with AgentCAD() as app:
        yield Cad(app.url)


def python(tools, code):
    return tools.run("run_python", {"code": code}, "x")


def test_the_example_in_the_prompt_works(solid):
    """指示に書いた例がそのまま動き、書いた道具がすべてある。"""
    block = re.search(r"例:\n\n((?:    .*\n)+)", SYSTEM_PROMPT)[1]
    tools = CadTools(solid)
    out = python(tools, textwrap.dedent(block))
    assert not out.is_error and "離れた固まり" not in out.text and "error" not in out.text, out.text
    for kind, var in ((modeling.Part, "p"), (modeling.Asm, "a"), (modeling.Drawing, "d")):
        for name in re.findall(rf"\b{var}\.(\w+)\(", SYSTEM_PROMPT):
            assert hasattr(kind, name), f"{var}.{name}"
    for name in "rect circle poly slot chain via smooth spline ellipse text path sector gear_outline flow inset polar ring_xy bend mesh_angle turn".split():
        assert name in SYSTEM_PROMPT and callable(getattr(modeling, name))
    for name in "ring_edge along flat any_of".split():
        assert name in SYSTEM_PROMPT and callable(getattr(modeling, name))


def test_python_makes_free_shapes(solid):
    """なめらかな曲線・文字・ロフト・リブ・抜き勾配（D104〜D108）。"""
    tools = CadTools(solid)
    out = python(
        tools,
        """
p = Part("自由な形")
p.revolve("y", [(0, 0), (20, 0), smooth((30, 25), (15, 60), (18, 80)), (0, 80)], "胴", "#336699")
p.loft([("y", 100, ellipse(0, 0, 20, 10)), ("y", 120, circle(0, 0, 8)), ("y", 140, rect(-9, -9, 9, 9))], "首", None, op="new")
p.extrude("y", 200, 210, "台", None, spline((0, 0), (60, 0), (60, 40), (0, 40)), op="new", draft=3)
p.extrude("y", 209.5, 211, "銘", "#ffffff", text(30, 15, "CAD", 8, align="center"))
q = Part("受け")
q.extrude("x", -20, 20, "L 字", None, poly((0, 0), (40, 0), (40, 5), (5, 5), (5, 40), (0, 40)))
rib = q.rib("x", 0, 4, path((22, 8), (8, 22)), "補強")
q.draft(3, [(0, 2.5, 40)], (0, 0, 20), "先を傾ける")
print(len(q.edges(lambda P: True)))
# 特性線からの殻と、輪郭で切り抜いた皮（D116）
wide = flow({0: 20, 50: 40, 100: 10}, 20)
ring = lambda z: [(-wide(z), 0), (wide(z), 0), (wide(z) * 0.7, 25), (-wide(z) * 0.7, 25)]
s = Part("皮")
for d, op in ((0, "add"), (2, "cut")):
    s.loft([("z", z, poly(*inset(ring(z), d))) for z in (0, 25, 50, 75, 100)], f"殻 {d}", None, op)
s.common("y", 10, 60, "窓", circle(0, 50, 8))
print("幅", wide(0), wide(100), round(wide(50), 1))
""",
    )
    assert not out.is_error, out.text
    assert "幅 20.0 10.0" in out.text and "離れた固まり" not in out.text.split("皮")[-1]


def test_a_script_is_one_undo_and_rebuilds_the_same_document(solid):
    tools = CadTools(solid)
    code = 'p = Part("Plate")\np.extrude("y", 0, 5, "板", None, rect(0, 0, W, 20))\np.cut("y", 0, 5, "穴", circle(10, 10, 3))'
    assert not python(tools, "W = 40\n" + code).is_error
    doc = tools.doc
    before = solid.docs()
    out = python(tools, "W = 60\n" + code)
    assert not out.is_error and "[60.0, 5.0, 20.0]" in out.text
    assert solid.docs().keys() == before.keys() and tools.doc == doc  # CAD データは増えない
    st = solid.call("edit.undo", {"doc": doc})
    assert st["undo"] == "AI の Python" and st["mesh"]["bbox"][1][0] == pytest.approx(40)  # 1 回で前の形に戻る
    assert solid.call("edit.undo", {"doc": doc})["tree"] == []
    # 新しい会話では、前の会話の CAD データを書き換えない
    tools.reset()
    python(tools, "W = 5\n" + code)
    assert tools.doc != doc


def test_python_errors_say_where_and_why(solid):
    tools = CadTools(solid)
    out = python(
        tools,
        'p = Part("E")\nprint("ここまで")\np.extrude("y", 0, 5, "板", None, rect(0, 0, 40, 20))\np.fillet(1, (99, 0, 0))',
    )
    assert out.is_error and "4 行目: p.fillet" in out.text and "ここまで" in out.text
    assert "[40.0, 0.0, 0.0]" in out.text.split("名前:\n")[1].splitlines()[0]  # 近いエッジから並べる
    out = python(
        tools, 'p.fillet(1, (40, 2, 0))\np.extrude("y", 9, 12, "浮き", None, circle(5, 5, 2))'
    )  # p は残っている
    assert not out.is_error and "離れた固まり 2 個" in out.text
    assert "1 行目が読めません" in python(tools, "x = (").text
    assert "ZeroDivisionError" in python(tools, "1 / 0").text
    assert python(tools, "raise SystemExit").is_error  # プラグインは終わらない


def test_python_builds_an_assembly_and_a_drawing(solid):
    tools = CadTools(solid)
    out = python(tools, """
base = Part("Base"); base.extrude("y", 0, 10, "板", "#888888", rect(-30, -30, 30, 30)); base.cut("y", 0, 10, "穴", circle(0, 0, 5))
pin = Part("Pin"); pin.revolve("y", [(0, 0), (5, 0), (5, 30), (0, 30)], "軸", "#cc3333")
a = Asm("Joint")
b = a.add(base, fixed=True)
c = a.add(pin, (3, 5, 2))
a.mate("concentric", (b, base.cylinder(5)), (c, pin.cylinder(5)))
a.mate("coincident", (b, base.face(20, 0, 20)), (c, pin.face(1, 0, 1)), aligned=True)
print(a.interference())
d = Drawing(a, "A3", "1:1", "継手")
v = d.view("front", 150, 150)
d.dim(v, dict(x=-30, y=0), dict(x=30, y=0), "h", -20, prefix="□")
d.sheet(number="J-01", author="AI")
s = d.view(parent=v, side="right", section={"line": [[0, -5], [0, 40]]})
d.move(s, x=260)
d.span(s, (-30, 0), (30, 0), "h", -20)
d.balloon(1, d.on(v, 20, 5), d.on(v, 40, 25))
d.leader("軸", d.on(v, 0, 25), d.on(v, 25, 45))
d.table(300, 100, "部品表", (15, 50), [("番号", "名称"), (1, "台")], header=True)
d.line((20, 20), (60, 20), style="center")
print("文字:", [x["text"] for x in d.call("doc.state")["dims"]], [len(w["items"]) for w in d.call("doc.state")["views"]])
""")  # fmt: skip
    assert not out.is_error, out.text
    assert "部品 2、合致 2" in out.text and "ビュー 2、寸法・注記 2" in out.text and '"status": "ok"' in out.text
    assert "['□60', '軸'] [0, 0]" in out.text  # スクリプトには図形を返さない


def test_python_nests_assemblies_and_uses_variables(solid):
    tools = CadTools(solid)
    out = python(tools, """
block = Part("Block"); block.extrude("y", 0, 10, "箱", "#888888", rect(-10, -10, 10, 10))
stack = Asm("Stack"); stack.place(block); upper = stack.place(block, (0, 10, 0))
a = Asm("Whole", gap=4)
base = a.add(block, fixed=True); top = a.add(stack, (0, 50, 0))
a.mate("distance", (base, "Top"), (top, f"{upper}/{block.face(1, 10, 1)}"), "gap * 10", aligned=True)
st = a.call("doc.state")
print("高さ", st["components"][1]["position"][1], st["mates"][0]["value"])
""")  # fmt: skip
    assert not out.is_error, out.text
    height, value = out.text.split("高さ ")[1].split()[:2]
    assert float(height) == pytest.approx(20) and float(value) == 40
    assert not tools.run("render_view", {"width": 200, "height": 160}, "x").is_error


def test_render_view_can_look_closer(solid):
    tools = CadTools(solid)
    python(tools, 'p = Part("R")\np.extrude("y", 0, 5, "板", "#ff0000", rect(0, 0, 40, 20))')
    size = {"width": 200, "height": 160}
    for args in ({}, {"view": "all"}, {"look": [30, 90]}, {"view": "top", "box": [[0, 0, 0], [5, 5, 5]]}):
        out = tools.run("render_view", {**args, **size}, "x")
        assert not out.is_error and out.images[0][16:24] == struct.pack(">II", 200, 160), out.text
    assert tools.run("render_view", {"box": [1, 2]}, "x").is_error


def test_screen_look_needs_the_user_to_share(cad):
    """利用者が共有を始めるまで見られず、AI は自分で始められない（D182）。画面の代わりに、絵を渡す。"""
    tools = CadTools(cad)
    out = tools.run("screen_look", {}, "1")
    assert out.is_error and "AI と画面を共有" in out.text
    assert tools.run("cad_call", {"method": "screen.share", "params": {"on": True}}, "2").is_error
    assert not cad.call("ws.rev", {})["sharing"]

    cad.call("screen.share", {"on": True})
    picture = _png(np.full((30, 40, 3), 90, np.uint8))

    def page():
        ask = cad.call("screen.wait", {"page": "p", "used": 1})["ask"]
        about = {"name": "Plate", "selected": "Extrude1"}
        cad.call("screen.give", {"ask": ask, "png": base64.b64encode(picture).decode(), "about": about})

    try:
        waiting = threading.Thread(target=page)
        waiting.start()
        out = tools.run("screen_look", {}, "3")
        waiting.join()
    finally:
        cad.call("screen.share", {"on": False})
    assert out.images == [picture] and json.loads(out.text) == {"name": "Plate", "selected": "Extrude1"}


def test_photo_look_shows_the_photo_and_the_shape(cad, tmp_path):
    """写真を付けて合わせ、目盛と形を重ねて見る。目盛・形の正しさは core/tests/test_photo.py。"""
    (tmp_path / "front.png").write_bytes(_png(np.full((80, 120, 3), 200, np.uint8)))
    tools = CadTools(cad)
    doc = tools.call("doc.new", {"name": "Plate"})["doc"]
    tools.call("photo.add", {"path": str(tmp_path / "front.png")})
    pins = [{"px": [10, 70], "at": [0, 0]}, {"px": [110, 70], "at": [50, 0]}]
    out = tools.run("cad_call", {"method": "photo.align", "params": {"id": "Photo1", "points": pins}}, "1")
    (photo,) = json.loads(out.text)["photos"]["list"]
    assert photo["fit"] == "plane" and photo["underlay"]["shown"] and "laid" not in photo

    out = tools.run("photo_look", {"id": "Photo1", "flat": True, "model": doc, "size": 300}, "2")
    assert not out.is_error and out.images[0][:8] == b"\x89PNG\r\n\x1a\n"
    assert json.loads(out.text)["box"] == [-5, 35, 55, -5]  # 写真の全部が、平面の座標で
    assert tools.run("photo_look", {"id": "Photo2"}, "3").is_error

    # 依頼の文に、付いている写真が添えられる
    prov = ScriptedProvider([Turn(text="はい", stop="end_turn")])
    s = AgentSession(cad, AgentConfig(api_key="x"), provider_factory=lambda cfg: prov)
    s.chat("写真に合わせて", doc=doc)
    s.thread.join(10)
    assert "今の CAD データに付いている写真: Photo1（front）" in prov.user[0][0]
