"""作例で、アセンブリに動き（D173・D175）を付けるための道具。"""

import os
import sys

sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "Data")]
from sample_kit import Asm, ModelingError


class Machine(Asm):
    """手で動かすアセンブリ。部品は名前で指す（同じ部品は 1 つずつ置く）。"""

    def motion(self, kind, name, parts, at, toward=None, lamps=None, **p):
        """動きを付けて、その ID を返す。

        at = 軸を決める面: [(部品, 面の上の点), …]。toward = 値の増える向き（回るものは、右ねじの軸の向き）。
        lamps = {部品の名前: 光る色}。ほかは asm.motion の引数。
        """
        faces = [[f"{part.name}<1>", part.face(*point)] for part, point in at]
        p |= {"kind": kind, "parts": [f"{x}<1>" for x in parts], "axis": faces}
        if toward:
            tried = self.call("asm.motion_try", **p)
            if tried["error"]:
                raise ModelingError(f"{name}: {tried['error']}")
            p["flip"] = sum(a * b for a, b in zip(tried["dir"], toward)) < 0
        lit = [{"part": f"{part}<1>", "color": color} for part, color in (lamps or {}).items()]
        return self.call("asm.motion", name=name, lamps=lit, **p)["created"][0]

    def export(self, folder, name, quality="fine"):
        self.call("doc.export", path=os.path.join(folder, name + ".cadscene"), quality=quality)
