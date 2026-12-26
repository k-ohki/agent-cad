"""AgentCAD の書き出した GLB → Vision Pro で読む USDZ。

    python vision/tools/glb_to_usdz.py <入力.glb> <出力.usdz>

試作のあいだの橋渡し。正式には AgentCAD の本体（meshio）に USDZ の書き出しを足し、これは消す。
本体の .usda をそのまま使わないのは、RealityKit で要る材質（UsdPreviewSurface）と法線が入っていないため。

- 部品ごとに Mesh を 1 つ。motion.json は、この名前で部品を指す（英数字と _ だけ）。Door<1> は Door、Door<2> は Door_2 になる
- 色ごとに材質 1 つ。1 つの部品の中の色分けは GeomSubset
- 単位はメートル、上は +Y（GLB と同じ）

Mac に付いている usdcat・usdzip を使う。
"""

import json
import os
import re
import struct
import subprocess
import sys
import tempfile

import numpy as np

KINDS = {5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTH = {"SCALAR": 1, "VEC3": 3}


def read_glb(path):
    """(JSON, アクセサの番号 → numpy の配列)。"""
    with open(path, "rb") as f:
        data = f.read()
    magic, _, _ = struct.unpack_from("<4sII", data)
    if magic != b"glTF":
        raise ValueError(f"GLB ではありません: {path}")
    size = struct.unpack_from("<I", data, 12)[0]
    document, body = json.loads(data[20 : 20 + size]), data[20 + size + 8 :]

    def array(index):
        a = document["accessors"][index]
        start = document["bufferViews"][a["bufferView"]]["byteOffset"]
        width = WIDTH[a["type"]]
        return np.frombuffer(body, KINDS[a["componentType"]], a["count"] * width, start).reshape(-1, width)

    return document, array


def numbers(values):
    return "[" + ", ".join(map(str, values)) + "]"


def tuples(rows):
    return "[" + ", ".join("(" + ", ".join(f"{v:.6g}" for v in row) + ")" for row in rows.tolist()) + "]"


def material(index, m):
    pbr = m["pbrMetallicRoughness"]
    r, g, b, _ = pbr["baseColorFactor"]
    return f"""
        def Material "M{index}"
        {{
            token outputs:surface.connect = </Model/Materials/M{index}/Surface.outputs:surface>

            def Shader "Surface"
            {{
                uniform token info:id = "UsdPreviewSurface"
                color3f inputs:diffuseColor = ({r}, {g}, {b})
                float inputs:metallic = {pbr["metallicFactor"]}
                float inputs:roughness = {pbr["roughnessFactor"]}
                token outputs:surface
            }}
        }}
"""


def mesh(name, primitives, array):
    points, normals, triangles, subsets = [], [], [], []
    vertices = faces = 0
    for p in primitives:
        pos, tri = array(p["attributes"]["POSITION"]), array(p["indices"]).reshape(-1, 3)
        points.append(pos)
        normals.append(array(p["attributes"]["NORMAL"]))
        triangles.append(tri + vertices)
        subsets.append((p["material"], range(faces, faces + len(tri))))
        vertices, faces = vertices + len(pos), faces + len(tri)
    points = np.concatenate(points)
    bind = "rel material:binding = </Model/Materials/M{}>"
    api = '(\n        prepend apiSchemas = ["MaterialBindingAPI"]\n    )'
    if len(subsets) == 1:
        colors = f"        {bind.format(subsets[0][0])}\n"
    else:
        colors = '        uniform token subsetFamily:materialBind:familyType = "partition"\n' + "".join(
            f"""
        def GeomSubset "S{i}" {api}
        {{
            uniform token elementType = "face"
            uniform token familyName = "materialBind"
            int[] indices = {numbers(which)}
            {bind.format(m)}
        }}
"""
            for i, (m, which) in enumerate(subsets)
        )
    return f"""
    def Mesh "{name}" {api}
    {{
        float3[] extent = {tuples(np.array([points.min(0), points.max(0)]))}
        int[] faceVertexCounts = {numbers([3] * faces)}
        int[] faceVertexIndices = {numbers(np.concatenate(triangles).ravel().tolist())}
        point3f[] points = {tuples(points)}
        normal3f[] normals = {tuples(np.concatenate(normals))} (
            interpolation = "vertex"
        )
        uniform token subdivisionScheme = "none"
{colors}    }}
"""


def prim_name(component):
    return re.sub(r"<(\d+)>$", lambda m: "" if m[1] == "1" else f"_{m[1]}", component)


def usda(document, array):
    names = [prim_name(n["name"]) for n in document["nodes"]]
    bad = [n for n in names if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", n) or n == "Materials"]
    if bad or len(set(names)) < len(names):
        raise ValueError(f"部品の名前は、重ならない英数字と _ にしてください: {bad or names}")
    return (
        '#usda 1.0\n(\n    defaultPrim = "Model"\n    metersPerUnit = 1\n    upAxis = "Y"\n)\n\n'
        'def Xform "Model" (\n    kind = "component"\n)\n{\n    def Scope "Materials"\n    {'
        + "".join(material(i, m) for i, m in enumerate(document["materials"]))
        + "    }\n"
        + "".join(
            mesh(name, document["meshes"][node["mesh"]]["primitives"], array)
            for name, node in zip(names, document["nodes"])
        )
        + "}\n"
    )


def convert(glb, usdz):
    text = usda(*read_glb(glb))
    os.makedirs(os.path.dirname(os.path.abspath(usdz)), exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, "model.usda"), "w", encoding="utf-8") as f:
            f.write(text)
        run = lambda *command: subprocess.run(command, cwd=tmp, check=True, timeout=60)
        run("usdcat", "model.usda", "-o", "model.usdc")
        run("usdzip", "model.usdz", "model.usdc")
        with open(os.path.join(tmp, "model.usdz"), "rb") as made, open(usdz, "wb") as out:
            out.write(made.read())


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    convert(sys.argv[1], sys.argv[2])
