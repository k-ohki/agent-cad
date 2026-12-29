//! 写真に座標の目盛・点・モデルの形を重ねた絵を作る（`photo.look`）。AI と人が、座標を読む・合い方を確かめるのに使う。
//!
//! 絵の座標は 2 通り: 写真の画素のままと、選んだ平面を真正面から見た形（平面の座標）。

use agentcad_photo::{Camera, Flat};

use super::image::Picture;
use crate::curves2::P2;
use crate::display::DisplayMesh;
use crate::geom::{cross, dot, sub, unit, Plane, P3};

type Color = [f64; 3];

const GRID: Color = [0.0, 225.0, 255.0];
const MARK: Color = [255.0, 40.0, 200.0];
const FOUND: Color = [255.0, 220.0, 0.0];
const EDGE: Color = [255.0, 90.0, 0.0];
const FACE: Color = [90.0, 160.0, 255.0];
const SKETCH: Color = [60.0, 255.0, 60.0];

/// 絵の座標と、写真の画素・平面の座標の関係。
pub struct View {
    /// 見せる範囲（[左, 上, 右, 下]）。写真なら画素、平面なら平面の座標（上の方が大きい）。
    pub area: [f64; 4],
    /// 1 目盛の単位あたりの、絵の画素。
    pub zoom: f64,
    /// 平面を真正面から見るときの、平面の座標 → 写真の画素。
    pub flat: Option<Flat>,
    pub width: usize,
    pub height: usize,
}

impl View {
    /// 範囲 `area`（[x0, y0, x1, y1]。順は問わない）を、長い方が `size` 画素になるように。
    pub fn new(area: [f64; 4], size: f64, flat: Option<Flat>) -> View {
        let [x0, x1] = [area[0].min(area[2]), area[0].max(area[2])];
        let [y0, y1] = [area[1].min(area[3]), area[1].max(area[3])];
        let zoom = size / (x1 - x0).max(y1 - y0);
        let pixels = |v: f64| ((v * zoom).round() as usize).max(1);
        View {
            area: if flat.is_some() {
                [x0, y1, x1, y0]
            } else {
                [x0, y0, x1, y1]
            },
            zoom,
            flat,
            width: pixels(x1 - x0),
            height: pixels(y1 - y0),
        }
    }

    fn down(&self) -> f64 {
        if self.flat.is_some() {
            -1.0
        } else {
            1.0
        }
    }

    /// 絵の点 → 目盛の座標。
    fn value(&self, [x, y]: P2) -> P2 {
        [
            self.area[0] + x / self.zoom,
            self.area[1] + self.down() * y / self.zoom,
        ]
    }

    /// 目盛の座標 → 絵の点。
    pub fn place(&self, [a, b]: P2) -> P2 {
        [
            (a - self.area[0]) * self.zoom,
            (b - self.area[1]) * self.down() * self.zoom,
        ]
    }

    /// 目盛の間隔: 長い方におよそ 10 本。
    pub fn step(&self) -> f64 {
        let wide = (self.area[2] - self.area[0]).max((self.area[3] - self.area[1]).abs());
        let rough = wide / 10.0;
        let ten = 10f64.powf(rough.log10().floor());
        let nice = [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .find(|k| k * ten >= rough * 0.999);
        nice.unwrap_or(10.0) * ten
    }
}

/// モデルの点を、目盛の座標と近さ（大きいほど手前。画面の上で直線的に変わる値）に移す。
pub enum Eye {
    /// 写真を撮ったカメラ
    Camera(Camera),
    /// 平面を真正面から（平行投影）
    Front(Plane),
    /// 1 つの平面に合わせた写真: 平面に投影してから、写真の上へ
    Through(Plane, Flat),
}

impl Eye {
    fn see(&self, p: P3) -> Option<(P2, f64)> {
        match self {
            Eye::Camera(c) => {
                let depth = dot(sub(p, c.position()), c.turn[2]);
                Some((c.project(p)?, 1.0 / depth))
            }
            Eye::Front(plane) => Some((plane.to_local(p), plane.height(p))),
            Eye::Through(plane, flat) => Some((flat.apply(plane.to_local(p))?, plane.height(p))),
        }
    }

    /// 点 `p` から見る人への向き。
    fn toward(&self, p: P3) -> P3 {
        match self {
            Eye::Camera(c) => unit(sub(c.position(), p)),
            Eye::Front(plane) | Eye::Through(plane, _) => plane.normal,
        }
    }
}

/// 点の印。
pub struct Spot {
    pub at: P2,
    pub number: usize,
}

/// 重ねるもの。
#[derive(Default)]
pub struct Over<'a> {
    pub grid: bool,
    /// 明るさ（1 = そのまま。大きいほど、暗い所が見えるようになる）
    pub bright: f64,
    pub marks: Vec<Spot>,
    /// 求めた位置（小さな×）
    pub found: Vec<P2>,
    pub model: Option<(&'a DisplayMesh, Eye)>,
    /// スケッチなどの線
    pub lines: Vec<Vec<P3>>,
    pub lines_eye: Option<Eye>,
}

struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<Color>,
}

pub fn draw(picture: &Picture, view: &View, over: &Over) -> Vec<u8> {
    let mut canvas = develop(picture, view, over.bright);
    if let Some((mesh, eye)) = &over.model {
        canvas.model(view, mesh, eye);
    }
    if let Some(eye) = &over.lines_eye {
        for line in &over.lines {
            let points: Vec<Option<P2>> = line.iter().map(|p| Some(view.place(eye.see(*p)?.0))).collect();
            for pair in points.windows(2) {
                if let [Some(a), Some(b)] = pair {
                    canvas.line(*a, *b, SKETCH, 1.0, |_| true);
                }
            }
        }
    }
    if over.grid {
        canvas.grid(view);
    }
    for &at in &over.found {
        let [x, y] = view.place(at);
        for (s, t) in [(1.0, 1.0), (1.0, -1.0)] {
            canvas.line(
                [x - 5.0 * s, y - 5.0 * t],
                [x + 5.0 * s, y + 5.0 * t],
                FOUND,
                1.0,
                |_| true,
            );
        }
    }
    for spot in &over.marks {
        canvas.spot(view.place(spot.at), &spot.number.to_string());
    }
    let byte = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    canvas.pixels.iter().flat_map(|c| c.map(byte)).collect()
}

/// 写真を絵の大きさに直す。縮めるときは、1 画素に入る写真の画素を平均する。
fn develop(picture: &Picture, view: &View, bright: f64) -> Canvas {
    let source = |at: P2| match &view.flat {
        Some(flat) => flat.apply(view.value(at)),
        None => Some(view.value(at)),
    };
    let row = |y: usize| -> Vec<Color> {
        let one = |x: usize| {
            let (x, y) = (x as f64, y as f64);
            let middle = [x + 0.5, y + 0.5];
            let apart = |b: P2| {
                let (a, b) = (source(middle)?, source(b)?);
                Some((a[0] - b[0]).hypot(a[1] - b[1]))
            };
            let coarse = apart([x + 1.5, y + 0.5])
                .into_iter()
                .chain(apart([x + 0.5, y + 1.5]));
            let n = coarse.fold(1.0, f64::max).ceil().min(6.0) as usize;
            let (mut sum, mut count) = ([0.0; 3], 0.0);
            for i in 0..n * n {
                let part = |k: usize| (k as f64 + 0.5) / n as f64;
                let found = source([x + part(i % n), y + part(i / n)]).and_then(|p| picture.sample(p));
                if let Some(c) = found {
                    sum = std::array::from_fn(|k| sum[k] + c[k]);
                    count += 1.0;
                }
            }
            if count == 0.0 {
                return [40.0; 3];
            }
            sum.map(|v| 255.0 * (v / count / 255.0).powf(1.0 / bright))
        };
        (0..view.width).map(one).collect()
    };
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let share = view.height.div_ceil(cores);
    let rows: Vec<usize> = (0..view.height).collect();
    let pixels = std::thread::scope(|s| {
        let parts: Vec<_> = rows
            .chunks(share)
            .map(|part| s.spawn(|| part.iter().flat_map(|&y| row(y)).collect::<Vec<Color>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|p| p.join().unwrap_or_default())
            .collect::<Vec<Color>>()
    });
    Canvas {
        width: view.width,
        height: view.height,
        pixels,
    }
}

impl Canvas {
    fn blend(&mut self, x: i64, y: i64, color: Color, alpha: f64) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        if let Some(c) = self.pixels.get_mut(y as usize * self.width + x as usize) {
            *c = std::array::from_fn(|k| c[k] * (1.0 - alpha) + color[k] * alpha);
        }
    }

    /// 太さ 2 画素の線。`show` は、始点からの割合の所を描くか。
    fn line(&mut self, a: P2, b: P2, color: Color, alpha: f64, show: impl Fn(f64) -> bool) {
        let Some((from, to)) = clipped(a, b, self.width as f64, self.height as f64) else {
            return;
        };
        let length = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let steps = ((to - from) * length).ceil() as usize;
        let flat = (b[0] - a[0]).abs() >= (b[1] - a[1]).abs();
        for i in 0..=steps {
            let t = from + (to - from) * i as f64 / steps.max(1) as f64;
            if !show(t) {
                continue;
            }
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
            self.blend(x, y, color, alpha);
            let (dx, dy) = if flat { (0, 1) } else { (1, 0) };
            self.blend(x + dx, y + dy, color, alpha * 0.6);
        }
    }

    /// 縁取りの付いた数字。`at` は左上。
    fn text(&mut self, at: P2, text: &str, color: Color) {
        const SIZE: i64 = 2;
        let (left, top) = (at[0].round() as i64, at[1].round() as i64);
        let dots: Vec<(i64, i64)> = text
            .chars()
            .enumerate()
            .flat_map(|(n, c)| {
                let rows = glyph(c);
                (0..5usize).flat_map(move |y| {
                    (0..3usize)
                        .filter(move |x| rows[y] >> (2 - x) & 1 == 1)
                        .map(move |x| (n as i64 * 4 + x as i64, y as i64))
                })
            })
            .collect();
        for (pad, color) in [(1, [0.0; 3]), (0, color)] {
            for (x, y) in &dots {
                for dy in -pad..SIZE + pad {
                    for dx in -pad..SIZE + pad {
                        self.blend(left + x * SIZE + dx, top + y * SIZE + dy, color, 1.0);
                    }
                }
            }
        }
    }

    fn grid(&mut self, view: &View) {
        let step = view.step();
        let digits = (-step.log10().floor()).max(0.0) as usize;
        let (w, h) = (self.width as f64, self.height as f64);
        for axis in 0..2 {
            let ends = [view.area[axis], view.area[axis + 2]];
            let (low, high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            let (first, last) = ((low / step).ceil() as i64, (high / step).floor() as i64);
            for i in first..=last {
                let v = i as f64 * step;
                let mut at = [view.area[0], view.area[1]];
                at[axis] = v;
                let place = view.place(at)[axis];
                let alpha = if view.flat.is_some() && i == 0 { 0.9 } else { 0.4 };
                let ([a, b], label) = match axis {
                    0 => ([[place, 0.0], [place, h]], [place + 3.0, 2.0]),
                    _ => ([[0.0, place], [w, place]], [2.0, place + 3.0]),
                };
                self.line(a, b, GRID, alpha, |_| true);
                // 端で切れる数字は出さない
                if label[axis] + if axis == 0 { 24.0 } else { 10.0 } < [w, h][axis] {
                    self.text(label, &format!("{v:.digits$}"), [255.0; 3]);
                }
            }
        }
    }

    fn spot(&mut self, [x, y]: P2, name: &str) {
        for (a, b) in [
            ([x - 9.0, y], [x - 3.0, y]),
            ([x + 3.0, y], [x + 9.0, y]),
            ([x, y - 9.0], [x, y - 3.0]),
            ([x, y + 3.0], [x, y + 9.0]),
        ] {
            self.line(a, b, MARK, 1.0, |_| true);
        }
        self.text([x + 7.0, y + 6.0], name, MARK);
    }

    /// 形を、面は薄い色、見えている辺と輪郭は線で重ねる。
    fn model(&mut self, view: &View, mesh: &DisplayMesh, eye: &Eye) {
        let (w, h) = (self.width, self.height);
        let seen: Vec<Option<(P2, f64)>> = mesh
            .positions
            .iter()
            .map(|p| eye.see(*p).map(|(at, near)| (view.place(at), near)))
            .collect();
        let mut nearest = vec![f64::NEG_INFINITY; w * h];
        let mut light = vec![0f32; w * h];
        for triangle in &mesh.indices {
            let [Some(a), Some(b), Some(c)] = triangle.map(|i| seen[i as usize]) else {
                continue;
            };
            let [p, q, r] = triangle.map(|i| mesh.positions[i as usize]);
            let normal = unit(cross(sub(q, p), sub(r, p)));
            let facing = dot(normal, eye.toward(p)).abs();
            let area = (b.0[0] - a.0[0]) * (c.0[1] - a.0[1]) - (b.0[1] - a.0[1]) * (c.0[0] - a.0[0]);
            if area.abs() < 1e-12 {
                continue;
            }
            let range = |k: usize, n: usize| {
                let v = [a.0[k], b.0[k], c.0[k]];
                let low = v.iter().copied().fold(f64::MAX, f64::min).clamp(0.0, n as f64);
                let high = v.iter().copied().fold(f64::MIN, f64::max).clamp(0.0, n as f64);
                low.floor() as usize..(high.ceil() as usize).min(n)
            };
            for y in range(1, h) {
                for x in range(0, w) {
                    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                    let side =
                        |s: P2, t: P2| ((t[0] - s[0]) * (py - s[1]) - (t[1] - s[1]) * (px - s[0])) / area;
                    let (k, l) = (side(c.0, a.0), side(a.0, b.0));
                    let m = 1.0 - k - l;
                    if m < 0.0 || k < 0.0 || l < 0.0 {
                        continue;
                    }
                    let near = a.1 * m + b.1 * k + c.1 * l;
                    let i = y * w + x;
                    if near > nearest[i] {
                        (nearest[i], light[i]) = (near, facing as f32);
                    }
                }
            }
        }
        let shown = nearest.iter().copied().filter(|v| v.is_finite());
        let (low, high) = shown.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let slack = 0.01 * (high - low).max(1e-6 * high.abs()).max(1e-12);
        let drawn = |x: i64, y: i64| {
            let inside = x >= 0 && y >= 0 && x < w as i64 && y < h as i64;
            !inside || nearest[y as usize * w + x as usize].is_finite()
        };
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                if !drawn(x, y) {
                    continue;
                }
                let shade = 0.35 + 0.65 * f64::from(light[y as usize * w + x as usize]);
                self.blend(x, y, FACE.map(|v| v * shade), 0.3);
                // 辺の無い曲面の輪郭は、面の終わる所
                if !(drawn(x - 1, y) && drawn(x + 1, y) && drawn(x, y - 1) && drawn(x, y + 1)) {
                    self.blend(x, y, EDGE, 1.0);
                }
            }
        }
        for [p, q] in &mesh.edges {
            let (Some((a, near_a)), Some((b, near_b))) = (eye.see(*p), eye.see(*q)) else {
                continue;
            };
            let (a, b) = (view.place(a), view.place(b));
            let visible = |t: f64| {
                let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let near = near_a + (near_b - near_a) * t;
                // 辺は面の端にあるので、まわりの画素の、いちばん遠い面と比べる
                let around = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j)));
                let behind = around.map(|(i, j)| {
                    let (x, y) = (at[0] as i64 + i, at[1] as i64 + j);
                    match x >= 0 && y >= 0 && x < w as i64 && y < h as i64 {
                        true => nearest[y as usize * w + x as usize],
                        false => f64::INFINITY,
                    }
                });
                near + slack >= behind.fold(f64::INFINITY, f64::min)
            };
            self.line(a, b, EDGE, 1.0, visible);
        }
    }
}

/// 線分のうち、絵の中にある部分（始点からの割合）。
fn clipped(a: P2, b: P2, w: f64, h: f64) -> Option<(f64, f64)> {
    if !a.iter().chain(&b).all(|v| v.is_finite()) {
        return None;
    }
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (s, d, size) in [(a[0], b[0] - a[0], w), (a[1], b[1] - a[1], h)] {
        if d.abs() < 1e-12 {
            if s < -2.0 || s > size + 2.0 {
                return None;
            }
            continue;
        }
        let (p, q) = ((-2.0 - s) / d, (size + 2.0 - s) / d);
        (from, to) = (from.max(p.min(q)), to.min(p.max(q)));
    }
    (from <= to).then_some((from, to))
}

/// 3 × 5 の数字。
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 1, 1],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        '-' => [0, 0, 7, 0, 0],
        '.' => [0, 0, 0, 0, 2],
        _ => [0; 5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: usize, height: usize) -> Picture {
        Picture {
            width,
            height,
            rgb: vec![100; 3 * width * height],
        }
    }

    #[test]
    fn a_view_reads_both_ways() {
        let photo = View::new([100.0, 200.0, 300.0, 600.0], 1000.0, None);
        assert_eq!((photo.width, photo.height, photo.step()), (500, 1000, 50.0));
        assert_eq!(photo.place([100.0, 200.0]), [0.0, 0.0]);
        let flat = Flat([[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]);
        let plane = View::new([-10.0, -5.0, 10.0, 5.0], 400.0, Some(flat));
        assert_eq!(plane.place([-10.0, 5.0]), [0.0, 0.0]); // 平面は上が +v
        assert_eq!(plane.place([10.0, -5.0]), [400.0, 200.0]);
        assert_eq!(plane.value(plane.place([3.0, 2.0])), [3.0, 2.0]);
    }

    #[test]
    fn a_photo_is_shrunk_to_its_average() {
        let mut p = plain(8, 8);
        for (i, v) in p.rgb.iter_mut().enumerate() {
            *v = if (i / 3 + i / 24) % 2 == 0 { 0 } else { 200 }; // 市松
        }
        let view = View::new([0.0, 0.0, 8.0, 8.0], 2.0, None);
        let over = Over {
            bright: 1.0,
            ..Over::default()
        };
        let drawn = draw(&p, &view, &over);
        assert!(drawn.iter().all(|v| (90..=110).contains(v)), "{drawn:?}");
    }

    #[test]
    fn the_grid_lies_on_round_values() {
        let view = View::new([0.0, 0.0, 200.0, 200.0], 200.0, None);
        let over = Over {
            bright: 1.0,
            grid: true,
            ..Over::default()
        };
        let drawn = draw(&plain(200, 200), &view, &over);
        let at = |x: usize, y: usize| drawn[3 * (y * 200 + x)];
        assert!(
            at(140, 150) < 90 && at(150, 150) == 100,
            "{} {}",
            at(140, 150),
            at(150, 150)
        );
    }

    #[test]
    fn hidden_edges_are_not_drawn() {
        let square = |z: f64, s: f64| [[-s, -s, z], [s, -s, z], [s, s, z], [-s, s, z]];
        let (front, back) = (square(5.0, 20.0), square(0.0, 10.0));
        let around = |p: [P3; 4]| (0..4).map(move |i| [p[i], p[(i + 1) % 4]]);
        let mut mesh = DisplayMesh::default();
        mesh.positions = front.into_iter().chain(back).collect();
        mesh.indices = vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]];
        mesh.edges = around(front).chain(around(back)).collect();
        let plane = |z: f64| Plane {
            origin: [0.0; 3],
            x_dir: [1.0, 0.0, 0.0],
            normal: [0.0, 0.0, z],
        };
        let flat = Flat([[1.0, 0.0, 50.0], [0.0, -1.0, 50.0], [0.0, 0.0, 1.0]]);
        let view = View::new([-50.0, -50.0, 50.0, 50.0], 100.0, Some(flat));
        let edge = |z: f64, x: usize| {
            let model = Some((&mesh, Eye::Front(plane(z))));
            let over = Over {
                bright: 1.0,
                model,
                ..Over::default()
            };
            let drawn = draw(&plain(100, 100), &view, &over);
            drawn[3 * (50 * 100 + x)] == 255 // 辺の色の赤
        };
        assert!(edge(1.0, 70) && !edge(1.0, 60)); // 手前の大きい四角だけ
        assert!(edge(-1.0, 40) || edge(-1.0, 41)); // 裏から見ると、小さい方が見える
    }
}
