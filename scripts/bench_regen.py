"""再生成の速さの計測（D65）。本体は実カーネル（solidcore）入りの release でビルドしておく。

    cargo build --release
    python scripts/bench_regen.py
    python scripts/bench_regen.py --names out.json   # 車・板の面とエッジの名前を書き出す（高速化の前後で比べる）

計るもの（API の 1 回の呼び出しの時間。状態の返却と通信を含む）:
- car: 車のデモを作る（スケッチ・フィーチャーを 1 つずつ足す）
- car_regen: できた車の全フィーチャーを作り直す（変数 width を毎回新しい値にする = 全体の再生成）
- plate: 板のデモ
"""

from __future__ import annotations

import json
import sys
import time

from agentcad import AgentCAD, find_executable


def measure(cad: AgentCAD):
    car = cad.call("doc.demo", kind="car")["doc"]
    width = [80.0]

    def regenerate():
        width[0] += 0.5
        cad.call("variable.set", doc=car, name="width", expr=str(width[0]))

    cases = {
        "car": lambda: cad.call("doc.demo", kind="car"),
        "car_regen": regenerate,
        "plate": lambda: cad.call("doc.demo", kind="plate"),
    }
    for name, run in cases.items():
        run()  # 一度目（キャッシュ）を除く
        times = []
        for _ in range(5):
            start = time.perf_counter()
            run()
            times.append(time.perf_counter() - start)
        print(f"{name:10s} 最小 {min(times):6.3f} s  （5 回: {', '.join(f'{x:.3f}' for x in times)}）")


def names(cad: AgentCAD, path: str):
    """車（width 80 と 90）と板の、面の名前・エッジの名前・体積を JSON に書く。"""

    def summary(doc):
        state = cad.call("doc.state", doc=doc, volume=True)
        mesh = state["mesh"]
        return {
            "faces": sorted(mesh["face_names"]),
            "edges": sorted(mesh["edge_names"]),
            "volume": round(state["volume"], 6),
        }

    out = {"plate": summary(cad.call("doc.demo", kind="plate")["doc"])}
    car = cad.call("doc.demo", kind="car")["doc"]
    out["car"] = summary(car)
    cad.call("variable.set", doc=car, name="width", expr="90")
    out["car90"] = summary(car)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
    print("書き出し:", path, {k: (len(v["faces"]), len(v["edges"])) for k, v in out.items()})


def main():
    print("本体:", find_executable())
    with AgentCAD("solidcore") as cad:
        if "--names" in sys.argv:
            names(cad, sys.argv[sys.argv.index("--names") + 1])
        else:
            measure(cad)


if __name__ == "__main__":
    main()
