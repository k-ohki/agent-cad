//! 干渉チェック: 部品どうしの食い込みを、表示用のメッシュと格子の点で調べる（近似）。

type P3 = [f64; 3];
pub type Range = (P3, P3);

/// 内外の判定に使う半直線の向き（座標軸に平行な面・辺にちょうど当たらない向き）。
const RAY: P3 = [0.8728, 0.3911, 0.2918];
/// 半直線に垂直な面に分ける升目の数（1 辺）
const CELLS: usize = 64;

fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn bounds<const N: usize>(points: impl Iterator<Item = [f64; N]>) -> ([f64; N], [f64; N]) {
    points.fold(([f64::INFINITY; N], [f64::NEG_INFINITY; N]), |(lo, hi), p| {
        (
            std::array::from_fn(|k| lo[k].min(p[k])),
            std::array::from_fn(|k| hi[k].max(p[k])),
        )
    })
}

/// 半直線との交点を調べるための三角形。
struct Triangle {
    a: P3,
    e1: P3,
    e2: P3,
    p: P3,
    inv: f64,
}

impl Triangle {
    /// 半直線に平行な三角形は None。
    fn new([a, b, c]: [P3; 3]) -> Option<Self> {
        let (e1, e2) = (sub(b, a), sub(c, a));
        let p = cross(RAY, e2);
        let det = dot(e1, p);
        (det.abs() > 1e-14).then_some(Self {
            a,
            e1,
            e2,
            p,
            inv: 1.0 / det,
        })
    }

    /// 点 x から出る半直線が横切るか。
    fn crossed_from(&self, x: P3) -> bool {
        let t = sub(x, self.a);
        let u = dot(t, self.p) * self.inv;
        if !(0.0..=1.0).contains(&u) {
            return false;
        }
        let q = cross(t, self.e1);
        let v = dot(q, RAY) * self.inv;
        v >= 0.0 && u + v <= 1.0 && dot(q, self.e2) * self.inv > 0.0
    }
}

/// 閉じたメッシュ。三角形を、半直線の向きに見て升目に分けておく。
struct Body {
    range: Range,
    triangles: Vec<Triangle>,
    low: [f64; 2],
    step: [f64; 2],
    cells: Vec<Vec<u32>>,
}

/// 半直線の向きに見た 2 次元の座標。
fn flat(p: P3) -> [f64; 2] {
    [p[1] - p[0] * (RAY[1] / RAY[0]), p[2] - p[0] * (RAY[2] / RAY[0])]
}

impl Body {
    fn new(corners: &[[P3; 3]]) -> Self {
        let range = bounds(corners.iter().flatten().copied());
        let (low, high) = bounds(corners.iter().flatten().map(|&p| flat(p)));
        // 丸め誤差で隣の升目に落ちた点も拾えるように、三角形の範囲を少し広げて登録する
        let slack = 1e-9 * (0..2).map(|k| high[k] - low[k]).fold(1.0, f64::max);
        let step = [0, 1].map(|k| ((high[k] - low[k]) / CELLS as f64).max(1e-12));
        let mut body = Self {
            range,
            triangles: Vec::new(),
            low,
            step,
            cells: vec![Vec::new(); CELLS * CELLS],
        };
        for &t in corners {
            let Some(triangle) = Triangle::new(t) else {
                continue;
            };
            let (lo, hi) = bounds(t.into_iter().map(flat));
            let [i0, j0] = body.cell(lo.map(|v| v - slack));
            let [i1, j1] = body.cell(hi.map(|v| v + slack));
            for i in i0..=i1 {
                for j in j0..=j1 {
                    body.cells[i * CELLS + j].push(body.triangles.len() as u32);
                }
            }
            body.triangles.push(triangle);
        }
        body
    }

    fn cell(&self, p: [f64; 2]) -> [usize; 2] {
        // 負の数は as で 0 になる
        [0, 1].map(|k| (((p[k] - self.low[k]) / self.step[k]) as usize).min(CELLS - 1))
    }

    fn contains(&self, x: P3) -> bool {
        let [i, j] = self.cell(flat(x));
        let near = &self.cells[i * CELLS + j];
        near.iter()
            .filter(|&&t| self.triangles[t as usize].crossed_from(x))
            .count()
            % 2
            == 1
    }
}

/// 2 つの部品の両方の内側にある所の (体積, 範囲)。無ければ None。
fn overlap(a: &Body, b: &Body, cells: f64, max_points: f64) -> Option<(f64, Range)> {
    let low: P3 = std::array::from_fn(|k| a.range.0[k].max(b.range.0[k]));
    let high: P3 = std::array::from_fn(|k| a.range.1[k].min(b.range.1[k]));
    let size = sub(high, low);
    if size.iter().any(|&s| s <= 1e-9) {
        return None;
    }
    let longest = size.iter().fold(0.0, |m: f64, &s| m.max(s));
    let pitch = (longest / cells).max((size.iter().product::<f64>() / max_points).cbrt());
    let count = size.map(|s| (s / pitch).ceil().max(1.0));
    let step: P3 = std::array::from_fn(|k| size[k] / count[k]);
    let count = count.map(|n| n as usize);
    let at = |k: usize, i: usize| low[k] + (i as f64 + 0.5) * step[k];
    let points = (0..count[0]).flat_map(|i| {
        (0..count[1]).flat_map(move |j| (0..count[2]).map(move |k| [at(0, i), at(1, j), at(2, k)]))
    });
    let mut inside = 0usize;
    let range = bounds(
        points
            .filter(|&x| a.contains(x) && b.contains(x))
            .inspect(|_| inside += 1),
    );
    (inside > 0).then(|| {
        let half = step.map(|s| s / 2.0);
        let outer = (sub(range.0, half), std::array::from_fn(|k| range.1[k] + half[k]));
        (inside as f64 * step.iter().product::<f64>(), outer)
    })
}

/// `parts` = 部品ごとの三角形。食い込んでいる組の (番号, 番号, 体積, (最小, 最大))。
/// 重なる範囲を、いちばん長い辺が cells 個、全部で約 max_points 個になる細かさの格子で調べる。
pub fn interference(parts: &[Vec<[P3; 3]>], cells: f64, max_points: f64) -> Vec<(usize, usize, f64, Range)> {
    let bodies: Vec<Body> = parts.iter().map(|m| Body::new(m)).collect();
    let mut found = Vec::new();
    for (i, a) in bodies.iter().enumerate() {
        for (j, b) in bodies.iter().enumerate().skip(i + 1) {
            if let Some((volume, range)) = overlap(a, b, cells, max_points) {
                found.push((i, j, volume, range));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(lo: P3, hi: P3) -> Vec<[P3; 3]> {
        let corner = |i: usize| [0, 1, 2].map(|k| if i >> k & 1 == 0 { lo[k] } else { hi[k] });
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let halves = |[a, b, c, d]: [usize; 4]| [[a, b, c], [a, c, d]];
        quads
            .into_iter()
            .flat_map(halves)
            .map(|t| t.map(corner))
            .collect()
    }

    #[test]
    fn only_overlapping_parts_are_reported() {
        let parts = [
            block([0.0; 3], [10.0; 3]),
            block([8.0, 2.0, 2.0], [20.0, 8.0, 8.0]),
            block([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]), // 1 つ目とは面で接しているだけ
        ];
        let found = interference(&parts, 40.0, 1e5);
        let pairs: Vec<_> = found.iter().map(|f| (f.0, f.1)).collect();
        assert_eq!(pairs, [(0, 1), (1, 2)]);
        let (_, _, volume, (lo, hi)) = &found[0];
        assert!((volume - 72.0).abs() < 0.08 * 72.0, "{volume}");
        assert!((lo[0] - 8.0).abs() < 0.3 && (hi[0] - 10.0).abs() < 0.3);
    }
}
