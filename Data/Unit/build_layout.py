"""家具を置いてみる題材。角部屋（4LDK。build_corner.py）の部屋を固定し、LD の家具を 1 つずつの部品で置く。

    python Data/Unit/build_layout.py     （先に build_corner.py。部屋の部品はその CAD データをそのまま使う）

家具は、運び込んだばかりのように西側と廊下に寄せてある。開いて「配置」を押し、好きな所へ動かす。
部品の座標は部屋と同じなので、ずらさずに置くと、build_corner.py の間取りどおりの場所になる。天井とカーテンは、中が見えるように隠してある（書き出したウォークスルーでは付く。D164）。
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
sys.path.insert(0, HERE)
from sample_kit import *

import build_corner as K
from build_unit import FL, chair

ROOM = [n for n in K.NAMES if n != "CornerLiving"]
HIDDEN = ("CornerCeiling", "CornerCurtains")
FURNITURE = {  # 部品の名前: (画面の名前, 作る関数, [初めの場所。間取りの場所からのずれ (x, 高さ, p)])
    "Rug": ("ラグ", K.rug, [(0, 0, 0)]),
    "Sofa": ("ソファ", K.sofa, [(-1410, 0, 0)]),
    "LowTable": ("ローテーブル", K.low_table, [(-1700, 0, -500)]),
    "TvStand": ("テレビ台", K.tv_stand, [(-5975, 0, 0)]),
    "Tv": ("テレビ", K.tv, [(-5620, -415, 0)]),
    "DiningTable": ("食卓", K.dining_table, [(-500, 0, -500)]),
    "DiningChair": (
        "椅子",
        lambda p: chair(p, "椅子", *K.SEATS[0], 1),
        [(x - K.SEATS[0][0], 0, q - K.SEATS[0][1]) for q in (3150, 3700) for x in (4000, 4490)],
    ),
    "Vase": ("花瓶", K.vase, [(1475, -730, 870)]),
    "Plant": ("観葉植物", K.plant, [(2900, 0, 1200)]),
}


def furniture(api, name):
    p = K.new_part(api, name, False)
    FURNITURE[name][1](p)
    return p


def main():
    api = new_api()
    P = make_parts(api, HERE, [(furniture, name) for name in FURNITURE])
    a = Asm(api, "Layout_asm")
    for n in ROOM:
        part = a.place(P[n])
        if n in HIDDEN:
            a.call("asm.hide", comps=[part])
    for name, (label, _, spots) in FURNITURE.items():
        for x, y, q in spots:
            a.place(P["Corner" + name], (x, y, -q), name=label, fixed=False)
    a.report()
    save(api, HERE, {"Layout_asm": a})


if __name__ == "__main__":
    main()
