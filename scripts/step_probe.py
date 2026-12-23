"""STEP の読み書き（D89）の調査: 作例のパートを STEP にして読み戻し、体積・面の数・時間を比べる。引数に .step を渡すと、それを読むだけ。

cd core && python ../scripts/step_probe.py [ファイル.step …]
"""

import glob
import os
import sys
import time

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, os.path.join(ROOT, "core"))

import agentcad_kernel as ak  # noqa: E402

from cad.doc.workspace import Workspace  # noqa: E402


def faces(solid) -> int:
    return len(solid.mesh(1e-2, 1e-7).faces())


def read(path: str) -> None:
    with open(path, encoding="latin-1") as f:
        t0 = time.time()
        bodies, refused = ak.read_step(f.read())
    print(f"{os.path.basename(path)}: {time.time() - t0:.2f} 秒")
    for name, solid, color, face_colors, at in bodies:
        print(
            f"  {name!r} 体積 {solid.volume():.6g} 面 {faces(solid)} 色 {color} 面の色 {len(face_colors)} 個数 {len(at)}"
        )
    for r in refused:
        print("  読めない:", r)


def round_trip() -> None:
    ws = Workspace("solidcore")
    done = bad = 0
    for path in sorted(glob.glob(os.path.join(ROOT, "Data", "[GMRU]*", "**", "*.usda"), recursive=True)):
        did = ws.open(path)
        if ws.kind(did) != "part" or ws.get(did).body is None:
            continue
        raw = ws.get(did).body.raw
        if not isinstance(raw, ak.Solid):
            continue
        name = os.path.basename(path)
        try:
            t0 = time.time()
            text = ak.write_step(name, [(name, raw, None, [])], [])
            t1 = time.time()
            bodies, refused = ak.read_step(text)
            (body,) = bodies
            t2 = time.time()
            error = abs(body[1].volume() / raw.volume() - 1)
            ok = not refused and error < 1e-6 and faces(body[1]) == faces(raw)
            note = f"面 {faces(raw)} → {faces(body[1])} 体積の差 {error:.1e} 書く {t1 - t0:.2f} 読む {t2 - t1:.2f} 秒 {len(text) // 1024} KB"
        except Exception as e:
            ok, note = False, f"{e} {refused}"
        done += 1
        bad += not ok
        print("OK " if ok else "NG ", name, note)
    print(f"{done} 個中 {bad} 個が違う")


if __name__ == "__main__":
    if sys.argv[1:]:
        for p in sys.argv[1:]:
            read(p)
    else:
        round_trip()
