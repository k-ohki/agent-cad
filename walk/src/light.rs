//! 部屋の光。書き出すときに 1 回だけ計算し、画面はそれを使って描くだけ。
//!
//! 1. 固定した部品を小さなます目（ボクセル）にする
//! 2. 約 20 cm おきの点から四方へ半直線を飛ばし、何が見えるかを調べる
//! 3. 見えた面の明るさ（空と照明の光の跳ね返り）を集めて、点の 6 方向の明るさにする。これを繰り返す
//!
//! 画面は、まわりの点の明るさを混ぜて使う。壁の向こうの点を混ぜると外の光が漏れるので、点ごとに壁までの近さも持つ。
//! 動かせる家具は計算に入れない（どこに動かしても合うように）。直射日光は無い。

use agentcad_app::geom::{cross, dot, norm, sub, P3};
use serde::Serialize;

const RAYS: usize = 128;
const BOUNCES: usize = 4;
/// ます目と点の間隔（m）。広いときは、個数の上限に収まるまで粗くする。
const CELL: f64 = 0.05;
const STEP: f64 = 0.2;
const MOST_CELLS: f64 = 6e7;
const MOST_POINTS: f64 = 4e5;
/// 面は、ます目のこの割合だけ内側にずらして書き込む（ます目の境の面が、外側に入らないように）。
/// 大きくすると、薄い板の表と裏が入れ替わり、板の前の点が壁の中に見える。
const INSET: f64 = 0.02;
/// 計算する範囲の上限（m）。敷地がこれより広ければ、天井がいちばん多くある所を選ぶ。
const WIDE: f64 = 40.0;
const HIGH: f64 = 10.0;
/// 照明の明るさと色。
const LAMP: P3 = [60.0, 51.6, 40.8];
const SKY: Sky = Sky {
    zenith: [0.55, 0.95, 1.75],
    horizon: [1.55, 1.75, 1.95],
    ground: [0.36, 0.38, 0.34],
};

#[derive(Clone, Copy, PartialEq)]
pub enum Stuff {
    Plain,
    Glass,
    Lamp,
}

/// 固定した部品の三角形（m）。`color` は光を返す割合。
pub struct Triangle {
    pub at: [P3; 3],
    pub color: [f32; 3],
    pub stuff: Stuff,
}

#[derive(Serialize, Clone, Copy)]
pub struct Sky {
    zenith: P3,
    horizon: P3,
    ground: P3,
}

#[derive(Serialize)]
pub struct Light {
    /// 点の数と、範囲の隅と、点の間隔。点は升の中心にある。
    pub size: [usize; 3],
    pub low: P3,
    pub step: f64,
    pub sky: Sky,
    /// 6 方向（+x -x +y -y +z -z）の壁までの近さ。間隔の 2 倍までを 1〜31 で表し、5 ビットずつ詰める。0 は壁の中。
    #[serde(skip)]
    pub near: Vec<u32>,
    /// 方向ごと・点ごとの RGBA（半精度）。使えない点は 0。
    #[serde(skip)]
    pub data: Vec<[u16; 4]>,
}

/// `out` を `size` 個ずつに分けて、手分けして埋める。
fn each<T: Send>(out: &mut [T], size: usize, fill: impl Fn(usize, &mut [T]) + Sync) {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = (out.len() / size).div_ceil(workers * 4).max(1);
    let work = std::sync::Mutex::new(out.chunks_mut(share * size).enumerate());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let Some((n, part)) = work.lock().unwrap().next() else {
                    break;
                };
                for (i, row) in part.chunks_mut(size).enumerate() {
                    fill(n * share + i, row);
                }
            });
        }
    });
}

struct Grid {
    low: P3,
    cell: f64,
    n: [usize; 3],
    /// ます目の中の面の向き。`1 << 向き`
    solid: Vec<u8>,
    color: Vec<[u8; 3]>,
}

enum Seen {
    Nothing,
    Back,
    Face(usize),
}

impl Grid {
    fn index(&self, p: P3) -> Option<usize> {
        let at: [f64; 3] = std::array::from_fn(|k| ((p[k] - self.low[k]) / self.cell).floor());
        let inside = (0..3).all(|k| at[k] >= 0.0 && at[k] < self.n[k] as f64);
        inside.then(|| at[0] as usize + self.n[0] * (at[1] as usize + self.n[1] * at[2] as usize))
    }

    /// 三角形を書き込む。
    fn fill(&mut self, t: &Triangle) {
        let long = |k: usize| norm(sub(t.at[(k + 1) % 3], t.at[k]));
        let k = (0..3).max_by(|&a, &b| long(a).total_cmp(&long(b))).unwrap();
        let p: [P3; 3] = std::array::from_fn(|i| t.at[(k + i) % 3]); // p0-p1 がいちばん長い辺
        let (u, v) = (sub(p[1], p[0]), sub(p[2], p[0]));
        let n = cross(u, v);
        let double = norm(n);
        let high: P3 = std::array::from_fn(|k| self.low[k] + self.n[k] as f64 * self.cell);
        let outside =
            (0..3).any(|k| p.iter().all(|q| q[k] < self.low[k]) || p.iter().all(|q| q[k] > high[k]));
        if double < 1e-10 || outside {
            return;
        }
        let n = n.map(|x| x / double);
        let bits = faces(n.map(|x| if x.abs() > 0.3 { x } else { 0.0 }));
        let color = t.color.map(|c| (c.min(0.85) * 255.0).round() as u8);
        let (gap, foot) = (self.cell * 0.7, dot(u, v) / (long(k) * long(k)));
        let rows = (double / long(k) / gap).ceil().max(1.0) as usize;
        for r in 0..=rows {
            let f = r as f64 / rows as f64;
            let (a, b) = (foot * f, 1.0 + (foot - 1.0) * f);
            let cols = ((b - a) * long(k) / gap).ceil().max(1.0) as usize;
            for c in 0..=cols {
                let g = a + (b - a) * c as f64 / cols as f64 - foot * f;
                let at = std::array::from_fn(|k| p[0][k] + u[k] * g + v[k] * f - n[k] * self.cell * INSET);
                if let Some(i) = self.index(at) {
                    self.solid[i] |= bits;
                    self.color[i] = color;
                }
            }
        }
    }

    /// 点 `p` から向き `d` へ `far` まで進み、最初に当たるもの。
    fn march(&self, p: P3, d: P3, far: f64) -> Seen {
        let Some(mut i) = self.index(p) else {
            return Seen::Nothing;
        };
        let q: P3 = std::array::from_fn(|k| (p[k] - self.low[k]) / self.cell);
        let mut at = q.map(|v| v.floor() as i64);
        let hop = [1, self.n[0] as i64, (self.n[0] * self.n[1]) as i64];
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        let pace = d.map(|v| if v == 0.0 { f64::INFINITY } else { 1.0 / v.abs() });
        let mut next: P3 = std::array::from_fn(|k| match d[k] {
            0.0 => f64::INFINITY,
            v if v > 0.0 => (at[k] as f64 + 1.0 - q[k]) * pace[k],
            _ => (q[k] - at[k] as f64) * pace[k],
        });
        let front = faces(d.map(|v| -v));
        loop {
            let k = if next[0] < next[1] && next[0] < next[2] {
                0
            } else if next[1] < next[2] {
                1
            } else {
                2
            };
            at[k] += step[k];
            if next[k] > far / self.cell || at[k] < 0 || at[k] >= self.n[k] as i64 {
                return Seen::Nothing;
            }
            next[k] += pace[k];
            i = (i as i64 + step[k] * hop[k]) as usize;
            match self.solid[i] {
                0 => {}
                s if s & front != 0 => return Seen::Face(i),
                _ => return Seen::Back,
            }
        }
    }

    fn clear(&self, p: P3, d: P3, far: f64) -> bool {
        matches!(self.march(p, d, far), Seen::Nothing)
    }
}

/// 向き `d` を成分に持つ面。
fn faces(d: P3) -> u8 {
    (0..3).fold(0, |bits, k| match d[k] {
        0.0 => bits,
        v => bits | 1 << (2 * k + usize::from(v < 0.0)),
    })
}

fn half(v: f32) -> u16 {
    // 0 以上の数だけ
    if v < 6.2e-5 {
        return 0;
    }
    (((v.min(65000.0).to_bits() + 0x1000) >> 13) - (112 << 10)) as u16
}

/// 計算する範囲: 部屋の全体。広すぎれば、天井（下を向いた面）がいちばん多い所。
fn range(triangles: &[Triangle]) -> [P3; 2] {
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in triangles.iter().flat_map(|t| &t.at) {
        low = std::array::from_fn(|k| low[k].min(p[k]));
        high = std::array::from_fn(|k| high[k].max(p[k]));
    }
    let bottom = low[1];
    low = low.map(|v| v - 0.1);
    high = [high[0] + 0.1, high[1] + 0.6, high[2] + 0.1];
    // 1 m ごとの、天井の面積。地面の裏は数えない
    let n: [usize; 2] = [0, 2].map(|k| (high[k] - low[k]).ceil() as usize);
    let mut roofs = vec![0.0; n[0] * n[1]];
    for t in triangles {
        let area = cross(sub(t.at[1], t.at[0]), sub(t.at[2], t.at[0]));
        if area[1] >= 0.0 || t.at.iter().any(|p| p[1] < bottom + 1.5) {
            continue;
        }
        // 大きな三角形は、細かく分けて数える
        let long = (0..3)
            .map(|k| norm(sub(t.at[(k + 1) % 3], t.at[k])))
            .fold(0.0, f64::max);
        let m = long.ceil().clamp(1.0, 200.0) as usize;
        for i in 0..m {
            for j in 0..m - i {
                let (a, b) = (
                    (i as f64 + 1.0 / 3.0) / m as f64,
                    (j as f64 + 1.0 / 3.0) / m as f64,
                );
                let at = |k: usize| t.at[0][k] * (1.0 - a - b) + t.at[1][k] * a + t.at[2][k] * b - low[k];
                roofs[at(0) as usize + n[0] * at(2) as usize] -= area[1] / (m * (m + 1)) as f64;
            }
        }
    }
    let window = |line: Vec<f64>| {
        let wide = WIDE as usize;
        let sum = |a: usize| line[a..(a + wide).min(line.len())].iter().sum::<f64>();
        // 同じ面積なら、その真ん中
        let best = (0..=line.len().saturating_sub(wide)).map(sum).fold(0.0, f64::max);
        let good: Vec<usize> = (0..=line.len().saturating_sub(wide))
            .filter(|&a| sum(a) >= best * 0.999)
            .collect();
        good[good.len() / 2] as f64
    };
    let lines = [
        (0..n[0])
            .map(|x| (0..n[1]).map(|z| roofs[x + n[0] * z]).sum())
            .collect(),
        (0..n[1])
            .map(|z| (0..n[0]).map(|x| roofs[x + n[0] * z]).sum())
            .collect(),
    ];
    for (k, line) in [0, 2].into_iter().zip(lines) {
        if high[k] - low[k] > WIDE {
            low[k] += window(line);
            high[k] = high[k].min(low[k] + WIDE);
        }
    }
    high[1] = high[1].min(low[1] + HIGH);
    [low, high]
}

struct Bulb {
    at: P3,
    normal: P3,
    area: f64,
}

/// 照明を 30 cm ごとにまとめて、1 つの光にする。
fn bulbs(triangles: &[Triangle]) -> Vec<Bulb> {
    let mut spots = std::collections::BTreeMap::new();
    for t in triangles.iter().filter(|t| t.stuff == Stuff::Lamp) {
        let n = cross(sub(t.at[1], t.at[0]), sub(t.at[2], t.at[0])).map(|v| v / 2.0);
        let mid: P3 = std::array::from_fn(|k| t.at.iter().map(|p| p[k]).sum::<f64>() / 3.0);
        let key = mid.map(|v| (v / 0.3).floor() as i64);
        let b = spots.entry(key).or_insert(Bulb {
            at: [0.0; 3],
            normal: [0.0; 3],
            area: 0.0,
        });
        let area = norm(n);
        b.at = std::array::from_fn(|k| b.at[k] + mid[k] * area);
        b.normal = std::array::from_fn(|k| b.normal[k] + n[k]);
        b.area += area;
    }
    let mut all: Vec<Bulb> = spots.into_values().filter(|b| b.area > 0.0).collect();
    for b in &mut all {
        b.at = b.at.map(|v| v / b.area);
        b.normal = b.normal.map(|v| v / b.area);
    }
    all
}

type Six = [[f32; 3]; 6];

pub fn bake(triangles: &[Triangle]) -> Light {
    let [low, high] = range(triangles);
    // 範囲の外の壁も、少し先まで光をさえぎる
    let (wide, inner) = ([low[0] - 3.0, low[1], low[2] - 3.0], sub(high, low));
    let outer = [inner[0] + 6.0, inner[1], inner[2] + 6.0];
    let volume = |s: P3| s[0] * s[1] * s[2];
    let cell = CELL.max((volume(outer) / MOST_CELLS).cbrt());
    let step = STEP.max((volume(inner) / MOST_POINTS).cbrt());
    let n = outer.map(|v| (v / cell).ceil() as usize);
    let size = inner.map(|v| ((v / step).ceil() as usize).max(2));
    let cells = n[0] * n[1] * n[2];
    let mut grid = Grid {
        low: wide,
        cell,
        n,
        solid: vec![0; cells],
        color: vec![[0; 3]; cells],
    };
    triangles
        .iter()
        .filter(|t| t.stuff == Stuff::Plain)
        .for_each(|t| grid.fill(t));
    let (grid, lamps) = (grid, bulbs(triangles));

    let count = size[0] * size[1] * size[2];
    let place = |i: usize| -> P3 {
        let at = [i % size[0], i / size[0] % size[1], i / size[0] / size[1]];
        std::array::from_fn(|k| low[k] + (at[k] as f64 + 0.5) * step)
    };
    let rays: Vec<P3> = (0..RAYS)
        .map(|i| {
            let y = 1.0 - (2 * i + 1) as f64 / RAYS as f64;
            let (r, a) = ((1.0 - y * y).sqrt(), i as f64 * 2.399963229728653);
            [a.cos() * r, y, a.sin() * r]
        })
        .collect();
    let skies: Vec<[f32; 3]> = rays
        .iter()
        .map(|d| match d[1] {
            y if y < 0.0 => SKY.ground.map(|v| v as f32),
            y => {
                std::array::from_fn(|k| (SKY.horizon[k] + (SKY.zenith[k] - SKY.horizon[k]) * y.sqrt()) as f32)
            }
        })
        .collect();

    // 見えるもの: 面は「ます目 × 64 + 見えている向き」
    const NOTHING: u32 = u32::MAX;
    const BACK: u32 = u32::MAX - 1;
    let mut hits = vec![0u32; count * RAYS];
    each(&mut hits, RAYS, |i, row| {
        let p = place(i);
        for (hit, &d) in row.iter_mut().zip(&rays) {
            *hit = match grid.march(p, d, f64::INFINITY) {
                Seen::Nothing => NOTHING,
                Seen::Back => BACK,
                Seen::Face(c) => c as u32 * 64 + u32::from(grid.solid[c] & faces(d.map(|v| -v))),
            };
        }
    });
    let mut valid: Vec<bool> = (0..count)
        .map(|i| {
            let inside = hits[i * RAYS..][..RAYS].iter().filter(|&&h| h == BACK).count();
            inside * 5 < RAYS && grid.index(place(i)).is_some_and(|c| grid.solid[c] == 0)
        })
        .collect();
    let reach = 2.0 * step;
    let mut near = vec![0u32; count];
    each(&mut near, 1, |i, out| {
        if !valid[i] {
            return;
        }
        for f in 0..6 {
            let mut d = [0.0; 3];
            d[f / 2] = if f % 2 == 1 { -1.0 } else { 1.0 };
            let (mut a, mut b) = (0.0, reach);
            if grid.clear(place(i), d, reach) {
                a = reach;
            } else {
                for _ in 0..6 {
                    let mid = (a + b) / 2.0;
                    if grid.clear(place(i), d, mid) {
                        a = mid;
                    } else {
                        b = mid;
                    }
                }
            }
            out[0] |= ((a / reach * 31.0).round() as u32).max(1) << (5 * f);
        }
    });

    // 重なった戸の間のような狭いすき間の点は、暗さが板の表ににじむので使わない
    let wide_open = |i: usize, f: usize| f64::from(near[i] >> (5 * f) & 31) / 31.0 * reach;
    let narrow: Vec<usize> = (0..count)
        .filter(|&i| (0..3).any(|k| wide_open(i, 2 * k) + wide_open(i, 2 * k + 1) < 0.6 * step))
        .collect();
    for i in narrow {
        valid[i] = false;
        near[i] = 0;
    }

    // 見えた面ごとに 1 回だけ明るさを計算する
    let mut keys: Vec<Vec<u32>> = Vec::new();
    keys.resize_with(hits.len().div_ceil(1 << 18), Vec::new);
    each(&mut keys, 1, |i, out| {
        let part = &hits[i << 18..((i + 1) << 18).min(hits.len())];
        out[0] = part.iter().copied().filter(|&h| h < BACK).collect();
        out[0].sort_unstable();
        out[0].dedup();
    });
    let mut keys = keys.concat();
    keys.sort_unstable();
    keys.dedup();
    each(&mut hits, 1, |_, h| {
        if h[0] < BACK {
            h[0] = keys.binary_search(&h[0]).unwrap() as u32;
        }
    });
    struct Face {
        color: [f32; 3],
        normal: P3,
        /// 面の前の、間に何も無い点
        from: Option<usize>,
    }
    let nearest = |p: P3| {
        let at: [usize; 3] =
            std::array::from_fn(|k| (((p[k] - low[k]) / step).floor().max(0.0) as usize).min(size[k] - 1));
        at[0] + size[0] * (at[1] + size[1] * at[2])
    };
    let mut seen: Vec<Option<Face>> = Vec::new();
    seen.resize_with(keys.len(), || None);
    each(&mut seen, 1, |i, out| {
        let (c, bits) = ((keys[i] / 64) as usize, keys[i] % 64);
        let side = |f: usize| f64::from(bits >> f & 1);
        let normal: P3 = std::array::from_fn(|k| side(2 * k) - side(2 * k + 1));
        let normal = normal.map(|v| v / norm(normal));
        let at = [c % n[0], c / n[0] % n[1], c / n[0] / n[1]];
        let p: P3 = std::array::from_fn(|k| wide[k] + (at[k] as f64 + 0.5 + normal[k] * 1.6) * cell);
        let from = [0.5, 0.9, 1.4]
            .into_iter()
            .map(|r| nearest(std::array::from_fn(|k| p[k] + normal[k] * step * r)));
        let from = from.into_iter().find(|&q| {
            let way = sub(place(q), p);
            let far = norm(way);
            valid[q] && far < 3.0 * step && (far < 1e-3 || grid.clear(p, way.map(|v| v / far), far))
        });
        let color = grid.color[c].map(|v| f32::from(v) / 255.0 / std::f32::consts::PI);
        out[0] = Some(Face { color, normal, from });
    });

    // 照明からじかに届く光
    let mut own: Vec<Six> = vec![[[0.0; 3]; 6]; count];
    each(&mut own, 1, |i, out| {
        for l in lamps.iter().filter(|_| valid[i]) {
            let way = sub(l.at, place(i));
            let far = norm(way);
            if !(1e-6..6.0).contains(&far) {
                continue;
            }
            let w = way.map(|v| v / far);
            // 平らな照明は向いている方だけ、球や筒はどの向きも照らす
            let aim = if norm(l.normal) > 0.5 {
                -dot(w, l.normal)
            } else {
                0.5
            };
            if aim <= 0.0 || !grid.clear(place(i), w, far - 0.12) {
                continue;
            }
            let e = (l.area * aim / (far * far).max(0.04)).min(0.1);
            for k in 0..3 {
                let to = &mut out[0][2 * k + usize::from(w[k] < 0.0)];
                *to = std::array::from_fn(|c| to[c] + (e * LAMP[c] * w[k].abs()) as f32);
            }
        }
    });
    let mut light = own.clone();
    let unit = 4.0 * std::f32::consts::PI / RAYS as f32;
    let mut shown = vec![[0f32; 3]; keys.len()];
    for _ in 0..BOUNCES {
        each(&mut shown, 1, |i, out| {
            let face = seen[i].as_ref().unwrap();
            let Some(q) = face.from else { return };
            out[0] = std::array::from_fn(|c| {
                let part = |k: usize| {
                    let v = face.normal[k];
                    (v * v) as f32 * light[q][2 * k + usize::from(v < 0.0)][c]
                };
                face.color[c] * (0..3).map(part).sum::<f32>()
            });
        });
        let mut next = own.clone();
        each(&mut next, 1, |i, out| {
            if !valid[i] {
                return;
            }
            for (r, &hit) in hits[i * RAYS..][..RAYS].iter().enumerate() {
                let from = match hit {
                    BACK => continue,
                    NOTHING => skies[r],
                    c => shown[c as usize],
                };
                for k in 0..3 {
                    let w = rays[r][k].abs() as f32 * unit;
                    let to = &mut out[0][2 * k + usize::from(rays[r][k] < 0.0)];
                    *to = std::array::from_fn(|c| to[c] + w * from[c]);
                }
            }
        });
        light = next;
    }
    // となりの点（間に壁の無いもの）とならして、半直線の数の少なさによるむらを消す
    let open = |i: usize, f: usize| f64::from(near[i] >> (5 * f) & 31) / 31.0 * reach >= step;
    for axis in [0, 1, 2, 0, 1, 2] {
        let hop = [1, size[0], size[0] * size[1]][axis];
        let mut next = light.clone();
        each(&mut next, 1, |i, out| {
            if !valid[i] {
                return;
            }
            let after = (i + hop < count && open(i, 2 * axis)).then(|| i + hop);
            let before = (i >= hop && open(i, 2 * axis + 1)).then(|| i - hop);
            for q in [after, before].into_iter().flatten().filter(|&q| valid[q]) {
                for f in 0..6 {
                    for c in 0..3 {
                        out[0][f][c] += (light[q][f][c] - light[i][f][c]) * 0.25;
                    }
                }
            }
        });
        light = next;
    }
    let mut data = vec![[0u16; 4]; 6 * count];
    each(&mut data, count, |f, out| {
        for i in (0..count).filter(|&i| valid[i]) {
            let [r, g, b] = light[i][f].map(half);
            out[i] = [r, g, b, half(1.0)];
        }
    });
    Light {
        size,
        low,
        step,
        sky: SKY,
        near,
        data,
    }
}
