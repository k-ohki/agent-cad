"""形を PNG 画像にする（AI エージェントが作ったものを目で確かめるため。D67）。外部ライブラリなし（numpy と zlib）。

平行投影・面ごとの陰影・Z バッファ。面の境目（面番号が変わる所）と輪郭を濃い線で描くので、CAD の「エッジ付きシェーディング」に近い。
座標系は Y 上（画面と同じ）。表示方向は viewer.js の名前に合わせる。
"""

from __future__ import annotations

import math
import struct
import zlib

import numpy as np

#: 表示方向 → (yaw, pitch)（度）。viewer.js の setView と同じ
VIEWS = {
    "iso": (45.0, 35.264),
    "front": (0.0, 0.0),
    "back": (180.0, 0.0),
    "right": (90.0, 0.0),
    "left": (-90.0, 0.0),
    "top": (0.0, 89.999),
    "bottom": (0.0, -89.999),
    "iso_back": (225.0, 35.264),
    "iso_below": (45.0, -35.264),
}


def _camera(view):
    yaw, pitch = VIEWS.get(view, VIEWS["iso"]) if isinstance(view, str) else view
    pitch = max(-89.999, min(89.999, pitch))
    y, p = math.radians(yaw), math.radians(pitch)
    d = np.array([math.cos(p) * math.sin(y), math.sin(p), math.cos(p) * math.cos(y)])  # 目の向き（モデル → 目）
    fwd = -d
    right = np.cross(fwd, [0.0, 1.0, 0.0])
    right /= np.linalg.norm(right)
    up = np.cross(right, fwd)
    return fwd, right, up


def clip_triangles(tris: np.ndarray, face_ids: np.ndarray | None, normal, offset: float):
    """断面: 平面 n·p = offset より奥（n·p <= offset）だけを残す（画面の断面表示と同じ側）。切り口は塗らない。
    平面をまたぐ三角形は切って 1〜2 枚にする。"""
    tris = np.asarray(tris, float)
    n = np.asarray(normal, float)
    d = tris @ n - float(offset)  # (T,3)
    keep = (d <= 0).all(1)
    part = ~keep & (d <= 0).any(1)
    out_t, out_f = [tris[keep]], [face_ids[keep]] if face_ids is not None else None
    extra_t, extra_f = [], []
    for i in np.nonzero(part)[0]:
        poly = []
        for j in range(3):
            a, b, da, db = tris[i, j], tris[i, (j + 1) % 3], d[i, j], d[i, (j + 1) % 3]
            if da <= 0:
                poly.append(a)
            if (da <= 0) != (db <= 0):
                poly.append(a + (b - a) * (da / (da - db)))
        for k in range(1, len(poly) - 1):
            extra_t.append([poly[0], poly[k], poly[k + 1]])
            if face_ids is not None:
                extra_f.append(face_ids[i])
    if extra_t:
        out_t.append(np.asarray(extra_t, float))
        if face_ids is not None:
            out_f.append(np.asarray(extra_f, face_ids.dtype))
    return np.concatenate(out_t), (np.concatenate(out_f) if face_ids is not None else None)


def render_png(tris, face_ids=None, view="iso", width=800, height=600, face_colors=None, box=None) -> bytes:
    """三角形 (T, 3, 3) を描いた PNG。view = 表示方向の名前か (yaw, pitch)。"all" なら 等角・正面・右・平面 の 4 つを並べる。"""
    if view != "all":
        return _png(_draw(tris, face_ids, view, width, height, face_colors, box))
    w, h = width // 2, height // 2
    a, b, c, d = (_draw(tris, face_ids, v, w, h, face_colors, box) for v in ("iso", "front", "right", "top"))
    img = np.concatenate(
        [np.concatenate([a, b], 1), np.concatenate([d, c], 1)]
    )  # 上の段 = 等角・正面、下の段 = 平面・右側面
    img[h - 1 : h + 1] = img[:, w - 1 : w + 1] = 120
    return _png(img)


def _draw(tris, face_ids, view, width, height, face_colors, box) -> np.ndarray:
    """1 方向の画像 (H, W, 3)。face_ids (T,) があれば面の境目に線を引く。face_colors: 面番号 → (r, g, b)（0〜1）。あれば面ごとに
    その色で塗る（外観。D69）。box = ((x0, y0, z0), (x1, y1, z1)) なら、その範囲が画面いっぱいになるように拡大する。"""
    W, H = int(width), int(height)
    img = np.full((H, W, 3), 244, np.uint8)
    img[:] = np.linspace(252, 222, H, dtype=np.uint8)[:, None, None]  # 背景のグラデーション
    if tris is None or len(tris) == 0:
        return img
    tris = np.asarray(tris, float)
    fwd, right, up = _camera(view)
    if box is None:
        frame = tris.reshape(-1, 3)
    else:
        frame = np.stack(np.meshgrid(*np.asarray(box, float).T), -1).reshape(-1, 3)  # 範囲の 8 つの角
    u, v = frame @ right, frame @ up
    k = 0.88 * min(W / max(np.ptp(u), 1e-9), H / max(np.ptp(v), 1e-9))
    X = (tris @ right - (u.min() + u.max()) / 2) * k + W / 2
    Y = H / 2 - (tris @ up - (v.min() + v.max()) / 2) * k
    Z = tris @ fwd
    n = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    n /= np.maximum(np.linalg.norm(n, axis=1), 1e-30)[:, None]
    n[(n @ fwd) > 0] *= -1  # こちらを向いた側の法線（両面）
    L1, L2 = np.array([0.2, 0.4, 1.0]), np.array([-0.6, -0.3, 0.4])
    L1 = L1[0] * right + L1[1] * up - L1[2] * fwd
    L1 /= np.linalg.norm(L1)  # 光は目の座標で決める（viewer と同じ）
    L2 = L2[0] * right + L2[1] * up - L2[2] * fwd
    L2 /= np.linalg.norm(L2)
    shade = 0.42 + 0.5 * np.clip(n @ L1, 0, None) + 0.15 * np.clip(n @ L2, 0, None)
    faces = np.asarray(face_ids, np.int64) if face_ids is not None else np.arange(len(tris))
    if face_colors is not None and face_ids is not None and len(face_colors):
        colors = np.asarray(face_colors, float)
        base = colors[np.clip(faces, 0, len(colors) - 1)]
    else:
        base = np.broadcast_to(np.array([0.72, 0.76, 0.83]), (len(tris), 3))
    tint = np.clip(base * shade[:, None] * 255, 0, 255).astype(np.uint8)
    top = _nearest(X, Y, Z, W, H)
    seen = top >= 0
    img[seen] = tint[top[seen]]
    # 面の境目と輪郭（隣の画素と面番号が違う所）を濃く
    face = np.where(seen, faces[top], -1)
    edge = np.zeros((H, W), bool)
    edge[:, 1:] |= face[:, 1:] != face[:, :-1]
    edge[1:, :] |= face[1:, :] != face[:-1, :]
    img[edge] = (35, 38, 46)
    return img


def _nearest(X, Y, Z, W, H) -> np.ndarray:
    """画素ごとの、いちばん手前の三角形の番号（無ければ -1）。大きさの近い三角形をまとめて塗る（部品の多いアセンブリでも数秒で済む）。"""
    zbuf, top = np.full(W * H, np.inf), np.full(W * H, -1, np.int64)
    x0, y0 = np.floor(X.min(1)), np.floor(Y.min(1))
    size = np.maximum(np.ceil(X.max(1)) - x0, np.ceil(Y.max(1)) - y0)
    den = (Y[:, 1] - Y[:, 2]) * (X[:, 0] - X[:, 2]) + (X[:, 2] - X[:, 1]) * (Y[:, 0] - Y[:, 2])
    shown = (np.abs(den) > 1e-12) & (X.max(1) > 0) & (X.min(1) < W) & (Y.max(1) > 0) & (Y.min(1) < H)

    def paint(t, gx, gy):
        """三角形 t（m 個）を、画素 gx・gy (m, 画素の数) の上で塗る。"""
        px, py, T = gx + 0.5, gy + 0.5, t[:, None]
        a = ((Y[T, 1] - Y[T, 2]) * (px - X[T, 2]) + (X[T, 2] - X[T, 1]) * (py - Y[T, 2])) / den[T]
        b = ((Y[T, 2] - Y[T, 0]) * (px - X[T, 2]) + (X[T, 0] - X[T, 2]) * (py - Y[T, 2])) / den[T]
        c = 1 - a - b
        inside = (a >= -1e-6) & (b >= -1e-6) & (c >= -1e-6) & (gx >= 0) & (gx < W) & (gy >= 0) & (gy < H)
        z = (a * Z[T, 0] + b * Z[T, 1] + c * Z[T, 2])[inside]
        pixel = (gy * W + gx)[inside].astype(np.int64)
        np.minimum.at(zbuf, pixel, z)
        front = z == zbuf[pixel]
        top[pixel[front]] = np.broadcast_to(T, inside.shape)[inside][front]

    low = 0
    for s in (2, 4, 8, 16, 32, 64):
        group = np.nonzero(shown & (size > low) & (size <= s))[0]
        dy, dx = (g.reshape(1, -1) for g in np.mgrid[0:s, 0:s])
        step = max(1, 2_000_000 // (s * s))
        for i in range(0, len(group), step):
            t = group[i : i + step]
            paint(t, x0[t, None] + dx, y0[t, None] + dy)
        low = s
    for t in np.nonzero(shown & (size > low))[0]:
        xs = np.arange(max(x0[t], 0), min(np.ceil(X[t].max()) + 1, W))
        ys = np.arange(max(y0[t], 0), min(np.ceil(Y[t].max()) + 1, H))
        gx, gy = np.meshgrid(xs, ys)
        paint(np.array([t]), gx.reshape(1, -1), gy.reshape(1, -1))
    return top.reshape(H, W)


def _png(img: np.ndarray) -> bytes:
    H, W, _ = img.shape
    raw = b"".join(b"\x00" + img[y].tobytes() for y in range(H))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 6))
        + chunk(b"IEND", b"")
    )
