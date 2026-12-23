"""AI アシスタントのプラグインの入口。AgentCAD の本体が起動する（plugin.json）。

標準入力から 1 行 1 つの依頼 {"id", "method", "params"} を読み、標準出力に 1 行 1 つの返事 {"id", "result"} か
{"id", "error": {"message"}} を書く。標準入力が閉じたら（本体が終わったら）終わる。本体の API の URL は環境変数 AGENTCAD_URL。
"""

import json
import os
import sys
import threading
import traceback

try:
    from agent.api import AgentApi
    from agent.cad import Cad
except ModuleNotFoundError as e:  # 最後の行が、本体の画面にそのまま出る
    sys.exit(
        f"{e.name} がありません。{sys.executable} -m pip install -r plugins/ai/requirements.txt を実行してください"
    )


def main():
    answers = sys.stdout
    sys.stdout = sys.stderr  # print（run_python など）が返事に混ざらないように
    api = AgentApi(Cad(os.environ["AGENTCAD_URL"]))
    lock = threading.Lock()

    def answer(request: dict):
        try:
            out = {"result": api.call(request["method"], request.get("params"))}
        except (ValueError, TypeError) as e:
            out = {"error": {"message": str(e)}}
        except Exception as e:
            traceback.print_exc()
            message = str(e) if type(e).__name__ == "ProviderError" else f"内部エラー: {type(e).__name__}: {e}"
            out = {"error": {"message": message}}
        with lock:
            print(json.dumps({"id": request["id"], **out}, ensure_ascii=False), file=answers, flush=True)

    for line in sys.stdin:  # agent.poll は待つことがあるので、依頼ごとにスレッドで答える
        threading.Thread(target=answer, args=(json.loads(line),), daemon=True).start()


if __name__ == "__main__":
    main()
