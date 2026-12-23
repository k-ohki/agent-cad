"""作例の GLB を Blender（Cycles）で描く。sample_kit.render から呼ばれる（blender -b -P render_blender.py -- jobs.json）。

jobs.json = [{glb, out, yaw, pitch, target, dist, …}, …]。長さは mm、向きはアプリの画面と同じ（Y が上、yaw・pitch は度）。
- materials: {"#rrggbb": [金属度, 粗さ, 追加の設定]}。追加: {"glass": 1}・{"emit": 強さ}・{"wood": 1 か {"grain", "contrast", "upright"}}・{"gravel": 1}・{"coat": 0〜1}
  ほかに {"pane": 1}（窓の板ガラス。光を通す）・{"planks": [長さ, 幅]}（板張り）・{"tiles": 大きさ}・{"wall_tiles": [幅, 高さ]}（外壁のタイル）・{"weave": 1}（畳）・{"cloth": 1}（布）・
  {"through": 0〜1}（薄い布の透け）・{"leaves": [葉の大きさ, 密度]}（面の上に葉を散らす。木の球を葉の茂みに見せる）・{"grass": 1}・{"stucco": 1}・{"rough": 1}（舗装）
- hide: 描かない部品の名前（"Cylinder" なら Cylinder<1> など全部）
- cut: {"normal", "offset", "only": [部品の名前（"*" は全部）], "color": 切り口の色, "own": [切り口も自分の色にする部品]}。
  法線の側を切り落とす（カットモデル）。"normal2"・"offset2" を足すと 4 分の 1 カット
- up: "z" ならモデルの +Z を上にして寝かせる（yaw・pitch は寝かせたあとの向き）
- eye: カメラの位置（省くと target から yaw・pitch・dist で決める）
- sun: [方位, 高さ]（度。方位は yaw と同じ向き）。屋外・窓から日が入る室内。空も描く。省くとスタジオの照明
- clouds: 雲の量（0〜1）。sun のとき、上は雲の浮いた空、下は雲海と海にする（飛んでいる物の背景）
- roll: カメラの傾き（度）。正で、描いた物が時計回りに傾く
- ground: [高さ, 色]。sun のとき、地平線まで続く地面
- floor: 床の高さ（mm）。floor_color・sky（背景の色）、size（画素）、lens（mm）、fstop（ぼかし。省くと無し）
"""

import json
import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

MM = 0.001


def linear(c):
    v = [int(c[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in v]


def world(p):
    """アプリの座標（mm、Y が上）→ Blender（m、Z が上）。"""
    return LAY @ Vector((p[0] * MM, -p[2] * MM, p[1] * MM))


LAY = Matrix.Identity(4)  # up = "z" のとき、モデルを寝かせる（+Z を上にする）回転


def setup(job):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("METAL", "OPTIX", "CUDA", "HIP"):  # GPU があれば使う
        try:
            prefs.compute_device_type = kind
            prefs.get_devices()
            for d in prefs.devices:
                d.use = True
            sc.cycles.device = "GPU"
            break
        except TypeError:
            continue
    sc.cycles.samples = int(os.environ.get("SAMPLES", job.get("samples", 160)))
    sc.cycles.use_denoising = True
    sc.cycles.max_bounces = 10
    sc.render.resolution_x, sc.render.resolution_y = job.get("size", [1600, 1000])
    sc.render.image_settings.file_format, sc.render.image_settings.quality = "JPEG", 90
    sc.view_settings.view_transform = "AgX"
    sc.view_settings.look = "AgX - Medium High Contrast"
    sc.view_settings.exposure = job.get("exposure", 0.0)
    return sc


def paint(job):
    """面の色（GLB のマテリアル）を、質感つきのマテリアルにする。"""
    table = {tuple(round(x, 3) for x in linear(k)): v for k, v in job.get("materials", {}).items()}
    for mat in bpy.data.materials:
        if not mat.use_nodes:
            continue
        b = mat.node_tree.nodes.get("Principled BSDF")
        if b is None:
            continue
        rgb = tuple(b.inputs["Base Color"].default_value[:3])
        hit = next((v for k, v in table.items() if max(abs(x - y) for x, y in zip(k, rgb)) < 0.004), None)
        metal, rough, more = (*(hit or job.get("default", [0.0, 0.45])), {})[:3]
        b.inputs["Metallic"].default_value, b.inputs["Roughness"].default_value = metal, rough
        b.inputs["Coat Weight"].default_value = more.get("coat", 0.0)
        b.inputs["Coat Roughness"].default_value = 0.05
        if more.get("glass"):
            b.inputs["Transmission Weight"].default_value = more["glass"]
            b.inputs["IOR"].default_value = more.get("ior", 1.45)
        if more.get("emit"):
            b.inputs["Emission Color"].default_value = (*rgb, 1)
            b.inputs["Emission Strength"].default_value = more["emit"]
        if more.get("cloth"):
            b.inputs["Sheen Weight"].default_value = 0.4
        if more.get("pane"):
            pane(mat, rgb)
        if more.get("through"):
            thin(mat, b, rgb, more["through"])
        if more.get("wood"):
            wood(mat, b, rgb, more["wood"] if isinstance(more["wood"], dict) else {})
        elif more.get("gravel"):
            gravel(mat, b, rgb)
        elif more.get("planks"):
            bricks(mat, b, rgb, *more["planks"], vary=0.35, gap=1.2, offset=0.37)
        elif more.get("tiles"):
            bricks(mat, b, rgb, more["tiles"], more["tiles"], vary=0.06, gap=3, offset=0.0)
        elif more.get("wall_tiles"):
            bricks(mat, b, rgb, *more["wall_tiles"], vary=0.12, gap=8, offset=0.5, wall=True)
        elif more.get("weave") or more.get("cloth"):
            weave(mat, b, 6 if more.get("weave") else 4)
        elif more.get("grass") or more.get("stucco") or more.get("rough"):
            speckle(
                mat,
                b,
                rgb,
                *(
                    (9, 0.45, 0.03)
                    if more.get("grass")
                    else (160, 0.08, 0.002)
                    if more.get("stucco")
                    else (90, 0.2, 0.003)
                ),
            )
        elif more.get("bevel", 1):  # 角にわずかな丸みを見せる（光を拾って、作り物らしさが減る）
            n = mat.node_tree.nodes.new("ShaderNodeBevel")
            n.samples = 4
            n.inputs["Radius"].default_value = job.get("bevel", 0.4) * MM
            mat.node_tree.links.new(n.outputs["Normal"], b.inputs["Normal"])


def gravel(mat, b, rgb):
    """砂利: 粒ごとに明るさを変え、でこぼこを付ける。"""
    N, L = mat.node_tree.nodes, mat.node_tree.links
    coord, cells, ramp, bump = (N.new(f"ShaderNode{k}") for k in ("TexCoord", "TexVoronoi", "ValToRGB", "Bump"))
    cells.inputs["Scale"].default_value = 260
    ramp.color_ramp.elements[0].color = (*[c * 0.35 for c in rgb], 1)
    ramp.color_ramp.elements[1].color = (*[min(1, c * 1.5) for c in rgb], 1)
    bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = 1.0, 0.0025
    bump.invert = True
    L.new(coord.outputs["Object"], cells.inputs["Vector"])
    L.new(cells.outputs["Color"], ramp.inputs["Fac"])
    L.new(ramp.outputs["Color"], b.inputs["Base Color"])
    L.new(cells.outputs["Distance"], bump.inputs["Height"])
    L.new(bump.outputs["Normal"], b.inputs["Normal"])


def object_xy(mat, flat=True):
    """模様の座標。床の模様は Blender の (x, y)、単位 m。"""
    N, L = mat.node_tree.nodes, mat.node_tree.links
    coord = N.new("ShaderNodeNewGeometry")
    return N, L, coord.outputs["Position"]


def bricks(mat, b, rgb, length, width, vary, gap, offset, wall=False):
    """板張り・タイル。1 枚ごとに色を少し変え、目地をへこませる。"""
    N, L, at = object_xy(mat)
    br, bump, grain, mix = (N.new(f"ShaderNode{k}") for k in ("TexBrick", "Bump", "TexNoise", "Mix"))
    br.offset, br.squash = offset, 1.0
    br.inputs["Scale"].default_value = 1.0
    br.inputs["Brick Width"].default_value, br.inputs["Row Height"].default_value = length * MM, width * MM
    br.inputs["Mortar Size"].default_value, br.inputs["Mortar Smooth"].default_value = gap * MM / 2, 0.1
    br.inputs["Bias"].default_value = 0.0
    br.inputs["Color1"].default_value = (*[c * (1 - vary) for c in rgb], 1)
    br.inputs["Color2"].default_value = (*[min(1, c * (1 + vary)) for c in rgb], 1)
    br.inputs["Mortar"].default_value = (*[c * 0.35 for c in rgb], 1)
    if wall:  # 立った面: 横 = x + y、縦 = z
        cut_, add, join = (N.new(f"ShaderNode{k}") for k in ("SeparateXYZ", "Math", "CombineXYZ"))
        L.new(at, cut_.inputs["Vector"])
        L.new(cut_.outputs["X"], add.inputs[0])
        L.new(cut_.outputs["Y"], add.inputs[1])
        L.new(add.outputs["Value"], join.inputs["X"])
        L.new(cut_.outputs["Z"], join.inputs["Y"])
        at = join.outputs["Vector"]
    L.new(at, br.inputs["Vector"])
    stretch = N.new("ShaderNodeMapping")  # 木目（板の長さの方向へ伸ばす）
    stretch.inputs["Scale"].default_value = (2, 45, 45)
    grain.inputs["Scale"].default_value, grain.inputs["Detail"].default_value = 1.5, 8
    L.new(at, stretch.inputs["Vector"])
    L.new(stretch.outputs["Vector"], grain.inputs["Vector"])
    mix.data_type, mix.blend_type = "RGBA", "OVERLAY"
    mix.inputs["Factor"].default_value = min(1.0, vary * 1.6)
    L.new(br.outputs["Color"], mix.inputs["A"])
    L.new(grain.outputs["Fac"], mix.inputs["B"])
    L.new(mix.outputs["Result"], b.inputs["Base Color"])
    bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value, bump.invert = 0.4, 0.001, True
    L.new(br.outputs["Fac"], bump.inputs["Height"])
    L.new(bump.outputs["Normal"], b.inputs["Normal"])


def weave(mat, b, pitch):
    """布・畳の織り目。"""
    N, L, at = object_xy(mat)
    noise, bump = N.new("ShaderNodeTexNoise"), N.new("ShaderNodeBump")
    noise.inputs["Scale"].default_value, noise.inputs["Detail"].default_value = 1000 / pitch, 3
    bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = 0.5, 0.002
    L.new(at, noise.inputs["Vector"])
    L.new(noise.outputs["Fac"], bump.inputs["Height"])
    L.new(bump.outputs["Normal"], b.inputs["Normal"])


def speckle(mat, b, rgb, scale, vary, depth):
    """芝・吹き付け・舗装のむらと、細かいでこぼこ。"""
    N, L, at = object_xy(mat)
    big, small, ramp, bump, add = (
        N.new(f"ShaderNode{k}") for k in ("TexNoise", "TexNoise", "ValToRGB", "Bump", "Math")
    )
    big.inputs["Scale"].default_value, big.inputs["Detail"].default_value = scale * 0.05, 4
    small.inputs["Scale"].default_value, small.inputs["Detail"].default_value = scale, 6
    ramp.color_ramp.elements[0].position, ramp.color_ramp.elements[1].position = 0.3, 0.7
    ramp.color_ramp.elements[0].color = (*[c * (1 - vary) for c in rgb], 1)
    ramp.color_ramp.elements[1].color = (*[min(1, c * (1 + vary)) for c in rgb], 1)
    add.operation, add.inputs[1].default_value, add.inputs[2].default_value = "MULTIPLY_ADD", 0.5, 0.0
    L.new(at, big.inputs["Vector"])
    L.new(at, small.inputs["Vector"])
    L.new(small.outputs["Fac"], add.inputs[0])
    half = N.new("ShaderNodeMath")
    half.operation, half.inputs[1].default_value = "MULTIPLY", 0.5
    L.new(big.outputs["Fac"], half.inputs[0])
    L.new(half.outputs["Value"], add.inputs[2])
    L.new(add.outputs["Value"], ramp.inputs["Fac"])
    L.new(ramp.outputs["Color"], b.inputs["Base Color"])
    bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = 0.6, depth
    L.new(small.outputs["Fac"], bump.inputs["Height"])
    L.new(bump.outputs["Normal"], b.inputs["Normal"])


def pane(mat, rgb):
    """窓ガラス: ほとんど素通し＋浅い角度の映り込み（屈折させると、室内に光が入りにくい）。"""
    N, L = mat.node_tree.nodes, mat.node_tree.links
    clear, shine, mix, look = (
        N.new(f"ShaderNode{k}") for k in ("BsdfTransparent", "BsdfGlossy", "MixShader", "Fresnel")
    )
    clear.inputs["Color"].default_value = (*[0.8 + 0.2 * c for c in rgb], 1)
    shine.inputs["Roughness"].default_value = 0.0
    side, ior = (
        N.new("ShaderNodeNewGeometry"),
        N.new("ShaderNodeMath"),
    )  # 裏から見た面でも、表と同じ割合だけ映り込ませる
    ior.operation, ior.inputs[1].default_value, ior.inputs[2].default_value = "MULTIPLY_ADD", 1 / 1.5 - 1.5, 1.5
    L.new(side.outputs["Backfacing"], ior.inputs[0])
    L.new(ior.outputs["Value"], look.inputs["IOR"])
    L.new(look.outputs["Fac"], mix.inputs["Fac"])
    L.new(clear.outputs["BSDF"], mix.inputs[1])
    L.new(shine.outputs["BSDF"], mix.inputs[2])
    out = next(n for n in N if n.type == "OUTPUT_MATERIAL")
    L.new(mix.outputs["Shader"], out.inputs["Surface"])


def thin(mat, b, rgb, amount):
    """薄い布: 裏からの光が透ける。"""
    N, L = mat.node_tree.nodes, mat.node_tree.links
    back, mix = N.new("ShaderNodeBsdfTranslucent"), N.new("ShaderNodeMixShader")
    back.inputs["Color"].default_value, mix.inputs["Fac"].default_value = (*rgb, 1), amount
    L.new(b.outputs["BSDF"], mix.inputs[1])
    L.new(back.outputs["BSDF"], mix.inputs[2])
    out = next(n for n in N if n.type == "OUTPUT_MATERIAL")
    L.new(mix.outputs["Shader"], out.inputs["Surface"])


def foliage(job):
    """葉の色の面を、その上に散らした葉（1 枚 = 折った四角）に置き換える。同じ部品どうしは 1 つのメッシュを使い回す。"""
    looks = {
        tuple(round(x, 3) for x in linear(k)): v[2]["leaves"]
        for k, v in job.get("materials", {}).items()
        if len(v) > 2 and "leaves" in v[2]
    }
    slots = {}
    for mat in bpy.data.materials:
        b = mat.node_tree.nodes.get("Principled BSDF") if mat.use_nodes else None
        if b:
            rgb = tuple(b.inputs["Base Color"].default_value[:3])
            hit = next((v for k, v in looks.items() if max(abs(x - y) for x, y in zip(k, rgb)) < 0.004), None)
            if hit:
                slots[mat.name] = hit
    done = set()
    rng = np.random.default_rng(7)
    for ob in [o for o in bpy.data.objects if o.type == "MESH"]:
        me = ob.data
        which = [i for i, m in enumerate(me.materials) if m and m.name in slots]
        if not which or me.name in done:
            continue
        size, density = slots[me.materials[which[0]].name]
        size *= MM
        me.calc_loop_triangles()
        tri = [t for t in me.loop_triangles if t.material_index in which]
        P = np.array([[me.vertices[v].co[:] for v in t.vertices] for t in tri])
        mats = np.array([t.material_index for t in tri])
        cr = np.cross(P[:, 1] - P[:, 0], P[:, 2] - P[:, 0])
        area = np.linalg.norm(cr, axis=1) / 2
        n = min(60000, int(area.sum() / size**2 * 2.6 * density))
        k = rng.choice(len(tri), n, p=area / area.sum())
        u, v = rng.random((2, n))
        u, v = np.where(u + v > 1, 1 - u, u), np.where(u + v > 1, 1 - v, v)
        at = P[k, 0] + u[:, None] * (P[k, 1] - P[k, 0]) + v[:, None] * (P[k, 2] - P[k, 0])
        nn = cr[k] / np.linalg.norm(cr[k], axis=1)[:, None]
        at += nn * (rng.normal(-0.6, 1.0, n) * size)[:, None]  # 表面の内と外へ散らす
        a = rng.normal(size=(n, 3)) + nn * 0.6
        a /= np.linalg.norm(a, axis=1)[:, None]
        c = np.cross(a, rng.normal(size=(n, 3)))
        c /= np.linalg.norm(c, axis=1)[:, None]
        up = np.cross(a, c)
        s = (size * rng.uniform(0.7, 1.3, n))[:, None]
        V = np.stack([at - up * s, at + c * s * 0.45, at + up * s, at - c * s * 0.45], 1).reshape(-1, 3)
        bm = bmesh.new()
        bm.from_mesh(me)
        gone = [f for f in bm.faces if f.material_index in which]
        bmesh.ops.delete(bm, geom=gone, context="FACES")
        verts = [bm.verts.new(q) for q in V.tolist()]
        for i in range(n):
            f = bm.faces.new(verts[4 * i : 4 * i + 4])
            f.material_index = int(mats[k[i]])
        bm.to_mesh(me)
        bm.free()
        done.add(me.name)
    for name in slots:
        mat = bpy.data.materials[name]
        b = mat.node_tree.nodes["Principled BSDF"]
        N, L = mat.node_tree.nodes, mat.node_tree.links
        info, hue = N.new("ShaderNodeNewGeometry"), N.new("ShaderNodeHueSaturation")
        spread = N.new("ShaderNodeMapRange")
        spread.inputs["To Min"].default_value, spread.inputs["To Max"].default_value = 0.55, 1.6
        hue.inputs["Color"].default_value = b.inputs["Base Color"].default_value
        L.new(info.outputs["Random Per Island"], spread.inputs["Value"])
        L.new(spread.outputs["Result"], hue.inputs["Value"])
        L.new(hue.outputs["Color"], b.inputs["Base Color"])
        thin(mat, b, b.inputs["Base Color"].default_value[:3], 0.35)


def share(job):
    """平行移動しただけの複製は、同じメッシュを使う（読み込んだ頂点はワールドの座標なので、位置を物体の側に移す）。"""
    seen = {}
    for ob in [o for o in bpy.data.objects if o.type == "MESH"]:
        me = ob.data
        V = np.empty(len(me.vertices) * 3, np.float32)
        me.vertices.foreach_get("co", V)
        V = V.reshape(-1, 3)
        key = (ob.name.split("<")[0], len(V), len(me.polygons))
        for first, V0 in seen.setdefault(key, []):
            by = V - V0
            if np.abs(by - by[0]).max() < 2e-5:
                ob.data = first
                ob.matrix_world = ob.matrix_world @ Matrix.Translation(Vector(by[0].tolist()))
                bpy.data.meshes.remove(me)
                break
        else:
            seen[key].append((me, V))
    bpy.context.view_layer.update()


def named(ob, names):
    """部品 "Cylinder<3>" は "Cylinder" に当てはまる。"""
    return ob.type == "MESH" and ("*" in names or any(ob.name.split("<")[0].split(".")[0] == n for n in names))


def cut(job):
    """平面で切って、法線の側を取り除く。normal2 があれば、両方の平面の外側だけを取り除く（4 分の 1 カット）。"""
    c = job["cut"]
    planes = [
        (world(c[k]).normalized(), c.get(o, 0)) for k, o in (("normal", "offset"), ("normal2", "offset2")) if k in c
    ]
    skin = bpy.data.materials.new("cut")
    skin.use_nodes = True
    b = skin.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value, b.inputs["Roughness"].default_value = (*linear(c["color"]), 1), 0.4
    red = skin
    for ob in [o for o in bpy.data.objects if named(o, [*c["only"], *c.get("own", [])])]:
        skin = (ob.data.materials[0] or red) if named(ob, c.get("own", [])) else red
        spans = []
        for normal, offset in planes:
            far = [(ob.matrix_world @ Vector(q)).dot(normal) / MM - offset for q in ob.bound_box]
            spans.append((min(far), max(far)))
        if all(lo > -1e-3 for lo, _ in spans):  # 全部が切り落とす側
            bpy.data.objects.remove(ob)
            continue
        if any(hi < 1e-3 for _, hi in spans):
            continue
        if len(planes) == 1:
            halve(ob, *planes[0], skin)
            continue
        other = ob.copy()  # 1 枚目の平面の外側に残る分
        other.data = ob.data.copy()
        bpy.context.scene.collection.objects.link(other)
        (n0, d0), second = planes
        halve(ob, n0, d0, skin)
        halve(other, -n0, -d0, skin)
        halve(other, *second, skin)


def halve(ob, normal, offset, skin):
    if ob.data.users > 1:
        ob.data = ob.data.copy()
    inv, me = ob.matrix_world.inverted(), ob.data
    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    at, n = inv @ (normal * offset * MM), (inv.to_3x3() @ normal).normalized()
    geom = [*bm.verts, *bm.edges, *bm.faces]
    found = bmesh.ops.bisect_plane(bm, geom=geom, dist=1e-7, plane_co=at, plane_no=n, clear_outer=True)
    edges = [e for e in found["geom_cut"] if isinstance(e, bmesh.types.BMEdge)]
    if skin.name not in me.materials:
        me.materials.append(skin)
    slot = me.materials.find(skin.name)
    filled = bmesh.ops.triangle_fill(bm, use_beauty=True, use_dissolve=False, edges=edges, normal=n)
    for f in filled["geom"]:
        if isinstance(f, bmesh.types.BMFace):
            f.material_index = slot
    bm.to_mesh(me)
    bm.free()
    if "custom_normal" in me.attributes:  # 読み込んだときの法線は、切ったあとの面と合わない
        me.attributes.remove(me.attributes["custom_normal"])
    me.shade_smooth()
    me.set_sharp_from_angle(angle=math.radians(25))


def wood(mat, b, rgb, more):
    """木目。grain = 細かさ、contrast = 濃淡、upright = 立った面では縦の木目にする（扉・柱）。"""
    grain, contrast = more.get("grain", 1.0), more.get("contrast", 1.0)
    N, L = mat.node_tree.nodes, mat.node_tree.links
    coord, scale, noise, ramp = (N.new(f"ShaderNode{k}") for k in ("TexCoord", "Mapping", "TexNoise", "ValToRGB"))
    scale.inputs["Scale"].default_value = (6 * grain, 90 * grain, 90 * grain)
    noise.inputs["Scale"].default_value, noise.inputs["Detail"].default_value = 1.6, 9
    noise.inputs["Distortion"].default_value = 0.6
    ramp.color_ramp.elements[0].position, ramp.color_ramp.elements[1].position = 0.32, 0.7
    ramp.color_ramp.elements[0].color = (*[c * (1 - 0.65 * contrast) for c in rgb], 1)
    ramp.color_ramp.elements[1].color = (*[min(1, c * (1 + 0.5 * contrast)) for c in rgb], 1)
    L.new(coord.outputs["Object"], scale.inputs["Vector"])
    if more.get("upright"):
        face, split, up, pick = (N.new(f"ShaderNode{k}") for k in ("NewGeometry", "SeparateXYZ", "Math", "Mix"))
        stand = N.new("ShaderNodeMapping")
        stand.inputs["Scale"].default_value = (90 * grain, 90 * grain, 6 * grain)
        up.operation = "ABSOLUTE"
        pick.data_type = "VECTOR"
        L.new(coord.outputs["Object"], stand.inputs["Vector"])
        L.new(face.outputs["True Normal"], split.inputs["Vector"])
        L.new(split.outputs["Z"], up.inputs[0])
        L.new(up.outputs["Value"], pick.inputs[0])
        sockets = [q for q in pick.inputs if q.type == "VECTOR" and q.name in ("A", "B")]
        L.new(stand.outputs["Vector"], sockets[0])
        L.new(scale.outputs["Vector"], sockets[1])
        L.new(next(q for q in pick.outputs if q.type == "VECTOR"), noise.inputs["Vector"])
    else:
        L.new(scale.outputs["Vector"], noise.inputs["Vector"])
    L.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    L.new(ramp.outputs["Color"], b.inputs["Base Color"])


def camera(sc, job):
    y, p, dist = math.radians(job.get("yaw", 0)), math.radians(job.get("pitch", 0)), job.get("dist", 1)
    t = world(job["target"]) / MM
    t = [t.x, t.z, -t.y]
    eye = [t[0] + dist * math.cos(p) * math.sin(y), t[1] + dist * math.sin(p), t[2] + dist * math.cos(p) * math.cos(y)]
    if job.get("eye"):
        eye, dist = job["eye"], math.dist(job["eye"], job["target"])
    cam = bpy.data.cameras.new("cam")
    cam.lens, cam.clip_start, cam.clip_end = job.get("lens", 70), dist * MM * 0.01, dist * MM * 50
    if job.get("fstop"):
        cam.dof.use_dof, cam.dof.focus_distance, cam.dof.aperture_fstop = True, dist * MM, job["fstop"]
    ob = bpy.data.objects.new("cam", cam)
    e, c = (Vector((p[0], -p[2], p[1])) * MM for p in (eye, t))
    ob.matrix_world = Matrix.Translation(e) @ (c - e).to_track_quat("-Z", "Y").to_matrix().to_4x4()
    ob.matrix_world = ob.matrix_world @ Matrix.Rotation(math.radians(job.get("roll", 0)), 4, "Z")
    sc.collection.objects.link(ob)
    sc.camera = ob
    return e, c, ob


def area(sc, name, at, to, size, power, color=(1, 1, 1), size_y=None):
    light = bpy.data.lights.new(name, "AREA")
    light.energy, light.size, light.color = power, size, color
    if size_y:
        light.shape, light.size_y = "RECTANGLE", size_y
    ob = bpy.data.objects.new(name, light)
    ob.matrix_world = Matrix.Translation(at) @ (to - at).to_track_quat("-Z", "Y").to_matrix().to_4x4()
    sc.collection.objects.link(ob)


def cloudscape(N, L, sky, amount):
    """空の色に雲を重ねる。視線を、上と下の雲の平面に投影した模様なので、地平線に近いほど細かく並ぶ。"""

    def math_node(op, a, b=0.0):
        n = N.new("ShaderNodeMath")
        n.operation = op
        for i, v in enumerate((a, b)):
            if isinstance(v, (int, float)):
                n.inputs[i].default_value = v
            else:
                L.new(v, n.inputs[i])
        return n.outputs[0]

    def mix(k, a, b):
        n = N.new("ShaderNodeMix")
        n.data_type = "RGBA"
        for i, v in ((0, k), (6, a), (7, b)):
            if isinstance(v, tuple):
                n.inputs[i].default_value = v
            else:
                L.new(v, n.inputs[i])
        return n.outputs[2]

    def smooth(v, lo, hi):
        n = N.new("ShaderNodeMapRange")
        n.interpolation_type = "SMOOTHSTEP"
        L.new(v, n.inputs[0])
        n.inputs[1].default_value, n.inputs[2].default_value = lo, hi
        return n.outputs[0]

    where, parts, flat = N.new("ShaderNodeTexCoord"), N.new("ShaderNodeSeparateXYZ"), N.new("ShaderNodeCombineXYZ")
    L.new(where.outputs["Generated"], parts.inputs[0])
    depth = math_node("ADD", math_node("ABSOLUTE", parts.outputs[2]), 0.05)
    for i in range(2):
        L.new(math_node("DIVIDE", parts.outputs[i], depth), flat.inputs[i])
    noise = []
    for scale, shift in ((0.9, 0.0), (0.9, 0.12)):  # 2 枚目は少しずらす（日の当たる側と影の差に使う）
        n, move = N.new("ShaderNodeTexNoise"), N.new("ShaderNodeVectorMath")
        move.inputs[1].default_value = (shift, shift, 3.7)
        L.new(flat.outputs[0], move.inputs[0])
        L.new(move.outputs[0], n.inputs["Vector"])
        n.inputs["Scale"].default_value, n.inputs["Detail"].default_value = scale, 9
        n.inputs["Roughness"].default_value = 0.56
        noise.append(n.outputs["Fac"])
    light = smooth(math_node("SUBTRACT", noise[0], noise[1]), -0.07, 0.07)
    white = mix(light, (4.6, 5.0, 5.9, 1), (9.5, 9.3, 9.0, 1))
    up = smooth(parts.outputs[2], -0.02, 0.02)
    low = 0.62 - 0.3 * amount
    below = mix(smooth(noise[0], low, low + 0.16), (0.5, 1.1, 2.1, 1), white)
    above = mix(smooth(noise[0], low + 0.12, low + 0.34), sky, white)
    haze = smooth(math_node("ABSOLUTE", parts.outputs[2]), 0.0, 0.16)
    return mix(haze, (6.2, 6.9, 7.8, 1), mix(up, below, above))


def daylight(sc, job):
    """空と太陽。sun = [方位, 高さ]（方位 0 = モデルの +Z から照らす、90 = +X から）。"""
    az, el = (math.radians(v) for v in job["sun"])
    to = Vector((math.cos(el) * math.sin(az), -math.cos(el) * math.cos(az), math.sin(el)))
    w = bpy.data.worlds.new("w")
    w.use_nodes = True
    N, L = w.node_tree.nodes, w.node_tree.links
    bg, sky = N["Background"], N.new("ShaderNodeTexSky")
    sky.sun_disc = False
    sky.sun_elevation, sky.sun_rotation = el, math.atan2(to.x, to.y)
    bg.inputs["Strength"].default_value = job.get("sky_power", 0.12)
    L.new(sky.outputs["Color"], bg.inputs["Color"])
    if job.get("clouds"):
        L.new(cloudscape(N, L, sky.outputs["Color"], job["clouds"]), bg.inputs["Color"])
    sc.world = w
    light = bpy.data.lights.new("sun", "SUN")
    light.energy, light.angle, light.color = (
        job.get("sun_power", 3.5),
        math.radians(0.6),
        job.get("sun_color", (1.0, 0.94, 0.85)),
    )
    ob = bpy.data.objects.new("sun", light)
    ob.matrix_world = to.to_track_quat("Z", "Y").to_matrix().to_4x4()
    sc.collection.objects.link(ob)
    if job.get("ground"):  # 地平線までの地面（窓の外など）
        height, color = job["ground"]
        me = bpy.data.meshes.new("ground")
        me.from_pydata(
            [(x, y, height * MM) for x, y in ((-900, -900), (900, -900), (900, 900), (-900, 900))], [], [(0, 1, 2, 3)]
        )
        m = bpy.data.materials.new("ground")
        m.use_nodes = True
        m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*linear(color), 1)
        m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.9
        me.materials.append(m)
        sc.collection.objects.link(bpy.data.objects.new("ground", me))


def studio(sc, job, eye, c):
    """3 灯と、床から背景へつながる湾曲した幕。"""
    d = (eye - c).length
    back = Vector((c.x - eye.x, c.y - eye.y, 0)).normalized()
    side, up = back.cross(Vector((0, 0, 1))), Vector((0, 0, 1))
    k = job.get("light", 1.0) * 0.55 * d * d
    area(sc, "key", c - back * d * 0.35 - side * d * 0.7 + up * d * 0.85, c, d * 0.5, 34 * k, (1.0, 0.95, 0.88))
    area(sc, "fill", c - back * d * 0.5 + side * d * 0.9 + up * d * 0.35, c, d * 0.8, 10 * k, (0.82, 0.9, 1.0))
    area(sc, "rim", c + back * d * 0.75 + side * d * 0.4 + up * d * 0.75, c, d * 0.35, 34 * k, (0.9, 0.95, 1.0))
    area(sc, "top", c + up * d * 0.95, c, d * 0.25, 12 * k, size_y=d * 1.2)
    w = bpy.data.worlds.new("w")
    w.use_nodes = True
    bg = w.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (*linear(job.get("sky", "#8a94a3")), 1)
    bg.inputs["Strength"].default_value = job.get("ambient", 0.35)
    sc.world = w
    if job.get("floor") is None:
        return
    z, R, far = job["floor"] * MM, d * 0.7, d * 1.6
    prof = [(-6 * d, 0.0)] + [
        (far + R * math.sin(a), R - R * math.cos(a)) for a in (i * math.pi / 48 for i in range(25))
    ]
    prof.append((far + R, 8 * d))
    pts = [c * 1.0 + back * u + side * s * 8 * d for u, _ in prof for s in (-1, 1)]
    for p, (_, h) in zip(pts, (q for q in prof for _ in (0, 1))):
        p.z = z + h
    me = bpy.data.meshes.new("floor")
    me.from_pydata(pts, [], [(2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2) for i in range(len(prof) - 1)])
    for f in me.polygons:
        f.use_smooth = True
    m = bpy.data.materials.new("floor")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*linear(job.get("floor_color", "#c9ced6")), 1)
    b.inputs["Roughness"].default_value = job.get("floor_rough", 0.35)
    me.materials.append(m)
    sc.collection.objects.link(bpy.data.objects.new("floor", me))


for job in json.load(open(sys.argv[sys.argv.index("--") + 1], encoding="utf-8")):
    scene = setup(job)
    bpy.ops.import_scene.gltf(filepath=job["glb"])
    LAY = Matrix.Rotation(math.radians(-90), 4, "X") if job.get("up") == "z" else Matrix.Identity(4)
    for ob in bpy.data.objects:
        if ob.parent is None:
            ob.matrix_world = LAY @ ob.matrix_world
    bpy.context.view_layer.update()
    share(job)
    foliage(job)
    paint(job)
    for hidden in [o for o in bpy.data.objects if named(o, job.get("hide", []))]:
        bpy.data.objects.remove(hidden)
    if job.get("cut"):
        cut(job)
    eye_at, look_at, _ = camera(scene, job)
    if job.get("sun"):
        daylight(scene, job)
    else:
        studio(scene, job, eye_at, look_at)
    scene.render.filepath = job["out"]
    bpy.ops.render.render(write_still=True)
    print("描いた:", job["out"], flush=True)
