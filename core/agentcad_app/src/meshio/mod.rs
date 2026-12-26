//! 三角形メッシュのファイル（STL・3MF・OBJ・GLB・USDZ）の読み書き（D71・D74・D173）。
//!
//! 3D プリンタ（スライサ）・Blender とのやりとりに使う。単位は mm（STL・OBJ は単位を持たないので mm とみなす。3MF は unit 属性を
//! mm に直す。GLB・USDZ はメートルにする）。色は 3MF（basematerials）と OBJ（MTL の Kd）・GLB・USDZ（PBR のマテリアル）で
//! 三角形ごとに持てる。GLB・USDZ は書き出しだけ。

mod glb;
mod obj;
mod stl;
mod threemf;
pub(crate) mod usdz;

use std::collections::BTreeMap;
use std::fs;

use crate::error::{fail, Error, Result};
use crate::geom::{add, cross, dot, norm, scale, sub, P3};
use crate::part::appearance::{rgb, DEFAULT_PART};
use crate::paths::{extension, file_name};
use crate::usd::write_file;

/// 読み書きできる形式の拡張子。
const READABLE: [&str; 3] = ["stl", "3mf", "obj"];

pub fn is_mesh_file(path: &str) -> bool {
    READABLE.contains(&extension(path).as_str())
}

/// 書き出す / 読み込んだ 1 つの物体。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshObject {
    pub name: String,
    /// mm
    pub pos: Vec<P3>,
    /// 外向きに反時計回り。
    pub tri: Vec<[usize; 3]>,
    /// 三角形ごとの `palette` の番号。空なら色なし。
    pub colors: Vec<usize>,
    /// "#rrggbb"（小文字）か、仕上げの付いた "#rrggbb/metal"
    pub palette: Vec<String>,
    /// 三角形ごとの CAD の面の番号（GLB・USDZ の法線を、面ごとになめらかにする）。空なら三角形ごとに別の面。
    pub faces: Vec<usize>,
}

impl MeshObject {
    fn corners(&self, t: [usize; 3]) -> [P3; 3] {
        t.map(|i| self.pos[i])
    }

    /// 囲んでいる体積（mm³）。
    pub fn volume(&self) -> f64 {
        let six = |t: &[usize; 3]| {
            let [a, b, c] = self.corners(*t);
            dot(a, cross(b, c))
        };
        self.tri.iter().map(six).sum::<f64>() / 6.0
    }

    /// 三角形の色。
    fn color(&self, triangle: usize) -> Option<&str> {
        let index = self.colors.get(triangle)?;
        self.palette.get(*index).map(String::as_str)
    }
}

/// 物体のうち、1 つの色の三角形（レンダリング用の形式で使う）。頂点を CAD の面ごとに分け、法線を面の中だけで平均する:
/// 曲面はなめらか、面の境目（稜線）は角が立つ。
struct Surface<'a> {
    color: &'a str,
    pos: Vec<P3>,
    normals: Vec<P3>,
    tri: Vec<[usize; 3]>,
}

impl MeshObject {
    fn surfaces(&self) -> Vec<Surface<'_>> {
        let mut by_color: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for t in 0..self.tri.len() {
            let color = self.colors.get(t).copied().unwrap_or(0);
            by_color.entry(color).or_default().push(t);
        }
        let made = by_color.into_iter().map(|(color, triangles)| {
            let (pos, tri) = self.split_by_face(&triangles);
            Surface {
                color: self.palette.get(color).map_or(DEFAULT_PART, String::as_str),
                normals: smooth_normals(&pos, &tri),
                pos,
                tri,
            }
        });
        made.collect()
    }

    /// 使う頂点だけにし、(CAD の面, 元の頂点) ごとに 1 つの頂点にする。
    fn split_by_face(&self, triangles: &[usize]) -> (Vec<P3>, Vec<[usize; 3]>) {
        let face = |t: usize| self.faces.get(t).copied().unwrap_or(t);
        let keys = triangles.iter().flat_map(|&t| self.tri[t].map(|v| (face(t), v)));
        let mut number: BTreeMap<(usize, usize), usize> = keys.map(|k| (k, 0)).collect();
        number.values_mut().enumerate().for_each(|(n, slot)| *slot = n);
        let pos = number.keys().map(|&(_, v)| self.pos[v]).collect();
        let tri = triangles
            .iter()
            .map(|&t| self.tri[t].map(|v| number[&(face(t), v)]));
        (pos, tri.collect())
    }
}

/// "#rrggbb"（sRGB）→ リニアの赤・緑・青。PBR のマテリアルで使う。
fn linear(color: &str) -> [f64; 3] {
    let straight = |v: f64| match v > 0.04045 {
        true => ((v + 0.055) / 1.055).powf(2.4),
        false => v / 12.92,
    };
    rgb(color).map(|v| (straight(v) * 1e5).round() / 1e5)
}

/// 三角形の外向きの単位法線。潰れていれば 0。
fn normal([a, b, c]: [P3; 3]) -> P3 {
    let n = cross(sub(b, a), sub(c, a));
    match norm(n) {
        0.0 => [0.0; 3],
        length => n.map(|v| v / length),
    }
}

/// 有効数字 6 桁の、短い書き方。
fn short(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let science = format!("{v:.5e}");
    let (digits, exponent) = science.split_once('e').unwrap_or((&science, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let trimmed = |s: &str| match s.contains('.') {
        true => s.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => s.to_owned(),
    };
    if (-4..6).contains(&exponent) {
        trimmed(&format!("{v:.*}", (5 - exponent) as usize))
    } else {
        format!("{}e{exponent:+03}", trimmed(digits))
    }
}

/// 拡張子で形式を決めて書く。返り値は書いたファイル（OBJ は .mtl も）。
pub fn write(path: &str, objects: &[MeshObject]) -> Result<Vec<String>> {
    let content = match extension(path).as_str() {
        "stl" => stl::written(objects),
        "3mf" => threemf::written(objects)?,
        "glb" => glb::written(objects)?,
        "usdz" => usdz::written(objects)?,
        "obj" => return obj::write(path, objects),
        other => {
            let other = if other.is_empty() {
                "拡張子なし".into()
            } else {
                format!(".{other}")
            };
            fail!("書き出せない形式です: {other}（.step / .stl / .3mf / .obj / .glb / .usdz / .cadscene）")
        }
    };
    write_file(path, content)?;
    Ok(vec![path.into()])
}

/// STL（バイナリ / テキスト）・3MF・OBJ を読む。単位は mm に直す。
pub fn read(path: &str) -> Result<Vec<MeshObject>> {
    let name = file_name(path);
    let bytes = fs::read(path).map_err(|e| Error(format!("{name} を読めません: {e}")))?;
    let read = match extension(path).as_str() {
        "stl" => stl::read,
        "3mf" => threemf::read,
        "obj" => obj::read,
        other => fail!("読み込めない形式です: .{other}（.stl / .3mf / .obj）"),
    };
    let mut objects =
        read(&bytes, crate::paths::stem(path)).map_err(|e| Error(format!("{name} を読めません: {e}")))?;
    objects.retain(|o| !o.tri.is_empty());
    if objects.is_empty() {
        fail!("{name} に三角形がありません");
    }
    if objects
        .iter()
        .any(|o| o.tri.iter().flatten().any(|&i| i >= o.pos.len()))
    {
        fail!("{name} の三角形の頂点の番号が正しくありません");
    }
    Ok(objects)
}

/// 頂点ごとの、まわりの三角形の法線の平均。角の角度で重みを付ける（三角形の分け方に左右されない）。
fn smooth_normals(pos: &[P3], tri: &[[usize; 3]]) -> Vec<P3> {
    let mut sums = vec![[0.0; 3]; pos.len()];
    for t in tri {
        let corners = t.map(|i| pos[i]);
        let n = normal(corners);
        for k in 0..3 {
            let e1 = sub(corners[(k + 1) % 3], corners[k]);
            let e2 = sub(corners[(k + 2) % 3], corners[k]);
            let cos = crate::geom::dot(e1, e2) / (norm(e1) * norm(e2)).max(1e-300);
            sums[t[k]] = add(sums[t[k]], scale(n, cos.clamp(-1.0, 1.0).acos()));
        }
    }
    let unit = |s: P3| match norm(s) {
        0.0 => [0.0, 1.0, 0.0],
        length => s.map(|v| v / length),
    };
    sums.into_iter().map(unit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 直方体。面ごとに別の頂点を持つ。
    fn block(size: P3, palette: &[&str]) -> MeshObject {
        let corner = |i: usize| [0, 1, 2].map(|k| if i >> (2 - k) & 1 == 1 { size[k] } else { 0.0 });
        let quads = [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ];
        let mut out = MeshObject {
            name: "箱 & <1>".into(),
            palette: palette.iter().map(|s| s.to_string()).collect(),
            ..MeshObject::default()
        };
        for (f, q) in quads.iter().enumerate() {
            let first = out.pos.len();
            out.pos.extend(q.map(corner));
            out.tri
                .extend([[0, 1, 2], [0, 2, 3]].map(|t| t.map(|i| first + i)));
            out.faces.extend([f, f]);
            if !palette.is_empty() {
                out.colors.extend([f % palette.len(); 2]);
            }
        }
        out
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("agentcad-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn numbers_have_six_digits() {
        let texts = [40.0, 0.1 + 0.2, -1234567.0, 0.00001234, 123456.7, -0.0].map(short);
        assert_eq!(texts, ["40", "0.3", "-1.23457e+06", "1.234e-05", "123457", "0"]);
    }

    #[test]
    fn what_is_written_reads_back() {
        let dir = folder("meshio");
        let object = block([40.0, 20.0, 10.0], &["#ff0000", "#00ff00"]);
        for ext in READABLE {
            let path = dir.join(format!("b.{ext}")).to_string_lossy().into_owned();
            let files = write(&path, std::slice::from_ref(&object)).unwrap();
            assert_eq!(files.len(), if ext == "obj" { 2 } else { 1 });
            let read = read(&path).unwrap();
            assert_eq!((read.len(), read[0].tri.len()), (1, 12), "{ext}");
            let (low, high) = crate::geom::bounds(read[0].pos.iter().copied());
            assert_eq!((low, high), ([0.0; 3], [40.0, 20.0, 10.0]));
            if ext == "3mf" {
                assert_eq!((&read[0].name, read[0].color(2)), (&object.name, Some("#00ff00")));
            }
            // OBJ は色の順に並べる
            let mut order: Vec<usize> = (0..12).collect();
            order.sort_by_key(|&t| if ext == "obj" { object.colors[t] } else { 0 });
            for (t, u) in order.into_iter().zip(&read[0].tri) {
                assert_eq!(object.corners(object.tri[t]), read[0].corners(*u), "{ext}");
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn other_files_are_refused() {
        let dir = folder("bad-mesh");
        let path = dir.join("x.stl").to_string_lossy().into_owned();
        fs::write(&path, "not an stl").unwrap();
        assert!(read(&path).is_err());
        let refused = write("x.ply", &[block([1.0; 3], &[])]).unwrap_err();
        assert!(refused.0.contains("形式"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn normals_are_flat_on_each_face_of_a_block() {
        let b = block([4.0, 2.0, 1.0], &[]);
        for n in smooth_normals(&b.pos, &b.tri) {
            assert!((norm(n) - 1.0).abs() < 1e-12 && n.iter().filter(|v| v.abs() > 1e-12).count() == 1);
        }
    }
}
