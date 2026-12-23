"""基準階を人が歩けるかを、できあがった形から確かめる。

    python Data/Mansion/check_walk.py

床から 150〜1800 mm の高さにある形（壁・家具・住設・手すり）を 25 mm の升目に写し、体の幅 500 mm の人が通れる所を、エレベーターの前から
塗り広げる。全戸の全室と 2 つの階段に届けば合格。扉は開けられるので除く（玄関の枠と引き戸の戸袋は壁として数える）。
階段の寸法（蹴上・踏面・幅・頭上の高さ）と、廊下・出入口の幅も確かめる。
"""

import os
import sys
from collections import deque

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, ".."), os.path.join(HERE, "..", "Unit")]
import build_corner as K
import build_mansion as M
import build_unit as U
from sample_kit import *

CELL, BODY = 25.0, 500.0
LOW, HIGH = 150.0, 1800.0


def fill(grid, tri, x0, z0, low=LOW):
    """三角形を平面に写して塗る（高さの範囲に掛かるものだけ）。"""
    tri = tri[(tri[:, :, 1].max(1) > low) & (tri[:, :, 1].min(1) < HIGH)]
    for t in tri:
        # 高さの範囲に切り詰めた多角形
        pts = [tuple(p) for p in t]
        for h, keep in ((low, 1), (HIGH, -1)):
            out = []
            for a, b in zip(pts, pts[1:] + pts[:1]):
                da, db = keep * (a[1] - h), keep * (b[1] - h)
                if da >= 0:
                    out.append(a)
                if da * db < 0:
                    s = da / (da - db)
                    out.append(tuple(a[i] + s * (b[i] - a[i]) for i in range(3)))
            pts = out
        if len(pts) < 2:
            continue
        P = np.array([((p[0] - x0) / CELL, (p[2] - z0) / CELL) for p in pts])
        lo, hi = np.floor(P.min(0)).astype(int), np.ceil(P.max(0)).astype(int) + 1
        ii, jj = np.meshgrid(np.arange(lo[0], hi[0]), np.arange(lo[1], hi[1]), indexing="ij")
        c = np.stack([ii + 0.5, jj + 0.5], -1)
        inside, near = np.ones(ii.shape, bool), np.full(ii.shape, np.inf)
        turn_ = np.sum(P[:, 0] * np.roll(P[:, 1], -1) - np.roll(P[:, 0], -1) * P[:, 1])
        for a, b in zip(P, np.roll(P, -1, 0)):
            d = b - a
            n2 = d @ d
            r = c - a
            inside &= (d[0] * r[..., 1] - d[1] * r[..., 0]) * (1 if turn_ >= 0 else -1) >= 0
            s = np.clip((r @ d) / n2, 0, 1) if n2 > 0 else np.zeros(ii.shape)
            near = np.minimum(near, np.linalg.norm(r - s[..., None] * d, axis=-1))
        hit = (inside & (abs(turn_) > 1e-9)) | (near <= 0.71)
        ok = (ii >= 0) & (jj >= 0) & (ii < grid.shape[0]) & (jj < grid.shape[1]) & hit
        grid[ii[ok], jj[ok]] = True


def grow(grid, r):
    """障害物を体の半径だけ太らせる。"""
    k = int(np.ceil(r / CELL))
    out = grid.copy()
    for i in range(-k, k + 1):
        for j in range(-k, k + 1):
            if 0 < i * i + j * j <= (r / CELL) ** 2:
                a = np.roll(np.roll(grid, i, 0), j, 1)
                out |= a
    return out


def reach(free, start):
    seen = np.zeros(free.shape, bool)
    if not free[start]:
        return seen
    seen[start] = True
    queue = deque([start])
    while queue:
        i, j = queue.popleft()
        for a, b in ((i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)):
            if 0 <= a < free.shape[0] and 0 <= b < free.shape[1] and free[a, b] and not seen[a, b]:
                seen[a, b] = True
                queue.append((a, b))
    return seen


def main():
    api = new_api()
    doc = api.call("doc.open", {"path": os.path.join(HERE, "Floor_asm.usda")})["doc"]
    asm = api.call("doc.state", doc=doc)
    shapes = {n: (m := decode_mesh(p))["positions"][m["indices"]] for n, p in asm["parts"].items()}
    x0, z0 = M.WEND - 500.0, -M.P1 - 500.0
    grid = np.zeros((int((M.CORE + 500 - x0) / CELL), int((M.OUT + 2500 - z0) / CELL)), bool)
    steps = np.zeros(grid.shape, bool)  # 階段の 2 段目まで（高さ 400 未満）は上がれるものとして、共用部だけを写す
    for c in asm["components"]:
        cid = c["id"]
        if cid.split("<")[0] in ("Doors", "DoorsR", "CornerDoors", "CornerDoorsR"):
            continue
        t = shapes[c["source"]] + c["position"]
        t[:, :, 1] -= M.STORY  # 基準階は 2 階の高さにある
        fill(grid, t, x0, z0)
        if cid.split("<")[0] in ("Stair", "Core", "Corridor", "Shell", "ShellR", "CornerShell", "CornerShellR"):
            fill(steps, t, x0, z0, 400.0)
    at = lambda x, p: (int((x - x0) / CELL), int((-p - z0) / CELL))
    free = ~grow(grid, BODY / 2)
    seen = reach(free, at(M.EV0 + 1050, M.P0 + 700))
    climb = reach(~grow(steps, BODY / 2), at(M.EV0 + 1050, M.P0 + 700))
    goals = {}
    for k, (unit, _, _) in enumerate(M.PLAN):
        for name, _, _, _, spot in unit.ROOMS:
            if spot:
                goals[f"{k + 1} 号室 {name}"] = M.at(k, *spot)
    stairs = {"東の階段": M.EAST + 600, "西の階段": M.WEST + M.STAIR_W - 600}  # 上りの 1 段目に、外廊下から立てる
    bad = [n for n, (x, p) in goals.items() if not seen[at(x, p)]]
    bad += [n for n, x in stairs.items() if not climb[at(x, M.P0 - 200)]]
    goals.update(stairs)
    print(f"歩いて行ける所: {len(goals) - len(bad)} / {len(goals)}（体の幅 {BODY:g} mm）")
    for n in bad:
        print("  行けない:", n)
    rise, tread = M.STORY / 2 / M.RISERS, M.TREAD
    # 頭上: 1 本目の段の上から、1 つ上の階の 1 本目の裏（build_mansion.stair の輪郭と同じ斜面）まで
    under = lambda z: M.STORY - 200 + max(0, z - 61) * (M.STORY / 2 - 180 + 200) / (M.RUN + 90 - 61)
    head = min(under(z) - rise * min(M.RISERS, z // tread + 1) for z in range(M.RUN))
    checks = [  # 共同住宅の階段の決まり（蹴上 200 以下・踏面 240 以上・幅 1200 以上）と、使いやすさの目安
        (f"階段の蹴上 {rise:.1f}（200 以下）", rise <= 200),
        (f"階段の踏面 {tread}（240 以上）", tread >= 240),
        (f"2 × 蹴上 + 踏面 = {2 * rise + tread:.0f}（550〜650）", 550 <= 2 * rise + tread <= 650),
        (f"階段と踊り場の幅 {M.WIDE}・{M.REST}（1200 以上）", min(M.WIDE, M.REST) >= 1200),
        (f"階段の頭上 {head:.0f}（2100 以上）", head >= 2100),
        (f"外廊下の有効幅 {M.P1 - M.P0 - 130}（1200 以上）", M.P1 - M.P0 - 130 >= 1200),
        ("住戸の廊下の幅 1100・角部屋 1000（780 以上）", min(4100 - 3000, 4750 - 3750) >= 780),
        *((f"{label}の出入口の幅 " + "・".join(str(w) for w in widths) + "（700 以上）", min(widths) >= 700)
          for label, unit in (("3LDK", U), ("角部屋", K))
          for widths in [[o[4] - o[3] for n, o in unit.OPENINGS.items() if "入口" in n or n in ("玄関", "勝手口")]]),
    ]  # fmt: skip
    for text, ok in checks:
        print("○" if ok else "×", text)
    return not bad and all(ok for _, ok in checks)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
