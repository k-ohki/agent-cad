"""画面の設定（D176）: 本体を起動し直しても残る。"""

from helpers import App


def test_preferences_outlive_the_program(tmp_path, monkeypatch):
    monkeypatch.setenv("AGENTCAD_PREFERENCES", str(tmp_path / "AgentCAD" / "preferences.json"))
    first = App("prism")
    assert first.call("ui.preferences") == {}
    first.call("ui.preferences", {"change": {"show_howto": False, "render_lines": 0.3}})
    assert first.call("ui.preferences", {"change": {"render_lines": None}}) == {"show_howto": False}
    first.close()
    assert App("prism").call("ui.preferences") == {"show_howto": False}


def test_scripts_leave_no_preferences(monkeypatch):
    """スクリプトから起動した本体は、利用者の設定を読みも書きもしない。"""
    monkeypatch.delenv("AGENTCAD_PREFERENCES", raising=False)
    first = App("prism")
    first.call("ui.preferences", {"change": {"show_howto": False}})
    assert App("prism").call("ui.preferences") == {}
