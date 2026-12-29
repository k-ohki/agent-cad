//! 同じ点を写した写真から、カメラと点の位置を求める。
//!
//! 1. 出発点: 2 枚の写真の組（光が出会う条件）か、座標の分かっている点から、カメラの大まかな位置を探す。
//!    向きの見当が付かないので、いろいろな向きから始めて、合うものを残す
//! 2. 残りの写真を、位置の分かった点に合わせて置く
//! 3. 座標の分かっている点に合わせて、全体の向き・大きさ・位置を決める
//! 4. 全部をまとめて、写真の上のずれが小さくなるように直す。1 つだけ大きく外れた点に、全体が引っ張られないようにする

use crate::camera::{add, apply, dot, norm, rotation, rotation_vector, sub, transposed, Camera, M3};
use crate::fit::{deviations, minimize, Fit};
use crate::flat::times;
use crate::{locate, Error, Result, P2, P3};

/// 1 枚の写真。
#[derive(Clone, Copy, Debug)]
pub struct Photo {
    pub size: P2,
    /// 焦点距離（画素）。分からなければ `None`（点から求める）。
    pub focal: Option<f64>,
}

/// 写真に写った 1 つの点。
#[derive(Clone, Debug, Default)]
pub struct Mark {
    /// (写真の番号, 画素)
    pub seen: Vec<(usize, P2)>,
    /// 分かっている座標（分からない軸は `None`）。
    pub known: [Option<f64>; 3],
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub at: P3,
    /// 座標ごとの誤差の見込み（標準偏差）。分かっている軸は 0。
    pub deviation: P3,
    /// `Mark::seen` と同じ順の、写真の上のずれ（画素）。
    pub errors: Vec<f64>,
    /// ほかの点と合わない（選び間違いかもしれない）。
    pub doubtful: bool,
}

#[derive(Clone, Debug)]
pub struct Solved {
    pub cameras: Vec<Camera>,
    /// 位置の決まらない点（1 枚にしか写っていないなど）は `None`。
    pub marks: Vec<Option<Placed>>,
    /// 写真の上のずれの、2 乗の平均の平方根（画素）。
    pub error: f64,
    /// 同じくらいよく合う、別の答えがある。
    pub ambiguous: bool,
}

/// 焦点距離の分からない写真で、最初に仮定する値（長い辺に対する比。スマートフォンの広角に近い）。
const USUAL_FOCAL: f64 = 0.85;
/// 焦点距離の、対数での誤差の見込み（写真の情報にある値・分からないとき）。
const FOCAL_KNOWN: f64 = 0.02;
const FOCAL_GUESS: f64 = 0.35;

struct Problem<'a> {
    photos: &'a [Photo],
    marks: &'a [Mark],
    /// ずれの物差し（画素）。点を選ぶときの、ふつうの誤差くらい。
    unit: f64,
    /// 写真 → 焦点距離の組（大きさと焦点距離が同じ写真は、同じカメラとみなす）。
    group: Vec<usize>,
    focals: Vec<(f64, f64)>,
}

/// カメラと、分かった点。
#[derive(Clone)]
struct Scene {
    cameras: Vec<Option<Camera>>,
    points: Vec<Option<P3>>,
}

fn turns() -> Vec<M3> {
    let quarter = std::f64::consts::FRAC_PI_4;
    let mut found = Vec::new();
    for pitch in -2i32..=2 {
        for yaw in 0..8 {
            for roll in [-1.0, 0.0, 1.0, 2.0] {
                let a = rotation([0.0, f64::from(yaw) * quarter, 0.0]);
                let b = rotation([f64::from(pitch) * quarter * 0.9, 0.0, 0.0]);
                let c = rotation([0.0, 0.0, roll * 2.0 * quarter]);
                // 最初の diag(1, −1, −1) で、+z の側から正面に見る向きになる
                let front = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];
                found.push(times(c, times(front, times(b, a))));
            }
        }
    }
    found
}

/// 大きく外れたものの重みを下げる（そのまま 2 乗して足せば、外れが大きいほど線形にしか増えない）。
fn soft(e: P2) -> P2 {
    let size = e[0].hypot(e[1]);
    if size <= 3.0 {
        return e;
    }
    let k = (6.0 * size - 9.0).sqrt() / size;
    [e[0] * k, e[1] * k]
}

impl<'a> Problem<'a> {
    fn new(photos: &'a [Photo], marks: &'a [Mark]) -> Problem<'a> {
        let mut kinds: Vec<(P2, Option<f64>)> = Vec::new();
        let group = photos.iter().map(|p| {
            let kind = (p.size, p.focal);
            kinds.iter().position(|k| *k == kind).unwrap_or_else(|| {
                kinds.push(kind);
                kinds.len() - 1
            })
        });
        let group = group.collect();
        let focal = |(size, focal): &(P2, Option<f64>)| match focal {
            Some(f) => (*f, FOCAL_KNOWN),
            None => (USUAL_FOCAL * size[0].max(size[1]), FOCAL_GUESS),
        };
        let largest = photos.iter().flat_map(|p| p.size).fold(0.0, f64::max);
        Problem {
            photos,
            marks,
            unit: largest / 2000.0,
            group,
            focals: kinds.iter().map(focal).collect(),
        }
    }

    fn camera(&self, photo: usize, turn: M3, shift: P3) -> Camera {
        Camera {
            turn,
            shift,
            focal: self.focals[self.group[photo]].0,
            center: self.photos[photo].size.map(|v| v / 2.0),
        }
    }

    fn seen(&self, photo: usize) -> impl Iterator<Item = (usize, P2)> + '_ {
        let marks = self.marks.iter().enumerate();
        marks.filter_map(move |(i, m)| Some((i, m.seen.iter().find(|s| s.0 == photo)?.1)))
    }

    /// 2 枚の組の、相対的な置き方（合うものから順に、いくつか）。
    fn pairs(&self, a: usize, b: usize) -> Vec<Scene> {
        let other: Vec<(usize, P2)> = self.seen(b).collect();
        let common = self
            .seen(a)
            .filter_map(|(i, p)| Some((i, p, other.iter().find(|o| o.0 == i)?.1)));
        let common: Vec<(usize, P2, P2)> = common.collect();
        let first = self.camera(a, rotation([0.0; 3]), [0.0; 3]);
        let second = self.camera(b, rotation([0.0; 3]), [0.0; 3]);
        let rays: Vec<(P3, P3)> = common.iter().map(|c| (first.ray(c.1), second.ray(c.2))).collect();
        // 2 台のカメラと点は、1 つの平面に乗る。はみ出しを角度で測り、画素に直す
        let scale = first.focal / self.unit;
        let misfit = |x: &[f64]| -> Vec<f64> {
            let turn = rotation([x[0], x[1], x[2]]);
            let t = [x[3], x[4], x[5]];
            let t = t.map(|v| v / norm(t));
            let gap = |(p, q): &(P3, P3)| {
                let p = apply(&turn, *p);
                let n = cross(t, p);
                let m = cross(t, *q);
                scale * dot(*q, n) / (dot(n, n) + dot(m, m)).max(1e-12).sqrt()
            };
            rays.iter().map(gap).collect()
        };
        let mut fits: Vec<Fit> = Vec::new();
        for spin in around() {
            for t in directions() {
                fits.push(minimize([spin, t].concat(), 25, misfit));
            }
        }
        fits.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let mut found: Vec<Scene> = Vec::new();
        let mut kept: Vec<(M3, P3)> = Vec::new();
        let best = fits.first().map_or(0.0, |f| f.cost);
        for fit in fits {
            if kept.len() >= 6 || fit.cost > 9.0 * best + 30.0 * common.len() as f64 {
                break;
            }
            let turn = rotation([fit.x[0], fit.x[1], fit.x[2]]);
            let t = [fit.x[3], fit.x[4], fit.x[5]];
            for t in [t, t.map(|v| -v)] {
                let t = t.map(|v| v / norm(t));
                if kept
                    .iter()
                    .any(|(m, s)| angle(m, &turn) < 0.02 && norm(sub(*s, t)) < 0.05)
                {
                    continue;
                }
                let second = Camera {
                    turn,
                    shift: t,
                    ..second
                };
                let mut points = vec![None; self.marks.len()];
                let mut behind = 0;
                for (i, p, q) in &common {
                    let at = locate(&[(first, *p), (second, *q)]).map(|f| f.0);
                    let at = at.filter(|at| first.seen(*at)[2] > 0.0 && second.seen(*at)[2] > 0.0);
                    behind += usize::from(at.is_none());
                    points[*i] = at;
                }
                if behind * 5 <= common.len() {
                    kept.push((turn, t));
                    let mut cameras = vec![None; self.photos.len()];
                    (cameras[a], cameras[b]) = (Some(first), Some(second));
                    found.push(Scene { cameras, points });
                }
            }
        }
        found
    }

    /// 位置の分かった点に合わせて、写真 1 枚を置く（合うものから順に）。
    fn place(&self, photo: usize, points: &[Option<P3>]) -> Vec<(f64, Camera)> {
        let seen: Vec<(P3, P2)> = self
            .seen(photo)
            .filter_map(|(i, p)| Some((points[i]?, p)))
            .collect();
        if seen.len() < 4 {
            return Vec::new();
        }
        let n = seen.len() as f64;
        let mean: P3 = std::array::from_fn(|k| seen.iter().map(|s| s.0[k]).sum::<f64>() / n);
        let middle: P2 = std::array::from_fn(|k| seen.iter().map(|s| s.1[k]).sum::<f64>() / n);
        let size = seen
            .iter()
            .map(|s| norm(sub(s.0, mean)).powi(2))
            .sum::<f64>()
            .sqrt();
        let wide = seen
            .iter()
            .map(|s| (s.1[0] - middle[0]).powi(2) + (s.1[1] - middle[1]).powi(2));
        let wide = wide.sum::<f64>().sqrt().max(1.0);
        let base = self.camera(photo, rotation([0.0; 3]), [0.0; 3]);
        let far = base.focal * size / wide;
        let look = base.ray(middle);
        let pose = |x: &[f64]| {
            // 点の真ん中を中心に回し、奥行きは比で動かす（遠近に関係なく、同じくらい動きやすい）
            let turn = rotation([x[0], x[1], x[2]]);
            let depth = far * x[5].exp();
            let to = [
                depth * (look[0] / look[2] + x[3]),
                depth * (look[1] / look[2] + x[4]),
                depth,
            ];
            Camera {
                turn,
                shift: sub(to, apply(&turn, mean)),
                ..base
            }
        };
        let misfit = |x: &[f64]| -> Vec<f64> {
            let camera = pose(x);
            let miss = |(at, p): &(P3, P2)| match camera.project(*at) {
                Some(q) => soft([(q[0] - p[0]) / self.unit, (q[1] - p[1]) / self.unit]),
                None => [1e4; 2],
            };
            seen.iter().flat_map(miss).collect()
        };
        let mut found: Vec<(f64, Camera)> = Vec::new();
        for turn in turns() {
            let start = [rotation_vector(&turn).as_slice(), &[0.0; 3]].concat();
            let fit = minimize(start, 25, misfit);
            if fit.cost.is_finite() {
                found.push((fit.cost, pose(&fit.x)));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let best = found.first().map_or(0.0, |f| f.0);
        let mut kept: Vec<(f64, Camera)> = Vec::new();
        for (cost, camera) in found {
            if kept.len() >= 4 || cost > 9.0 * best + 20.0 * n {
                break;
            }
            if kept.iter().all(|k| angle(&k.1.turn, &camera.turn) > 0.03) {
                kept.push((cost, camera));
            }
        }
        kept
    }

    /// 残りの写真を置き、点の位置を増やしていく。
    fn grow(&self, mut scene: Scene) -> Option<Scene> {
        loop {
            let waiting = (0..self.photos.len()).filter(|&p| scene.cameras[p].is_none());
            let known = |p: usize| self.seen(p).filter(|(i, _)| scene.points[*i].is_some()).count();
            let Some(next) = waiting.max_by_key(|&p| known(p)) else {
                return Some(scene);
            };
            scene.cameras[next] = Some(self.place(next, &scene.points).first()?.1);
            for (point, mark) in scene.points.iter_mut().zip(self.marks) {
                if point.is_none() {
                    *point = self.locate(mark, &scene.cameras);
                }
            }
        }
    }

    fn locate(&self, mark: &Mark, cameras: &[Option<Camera>]) -> Option<P3> {
        let rays = mark.seen.iter().filter_map(|(p, at)| Some((cameras[*p]?, *at)));
        locate(&rays.collect::<Vec<_>>()).map(|f| f.0)
    }

    /// 座標の分かっている点に合わせて、全体を回し、大きさと位置を決める。分かっている座標が、それを決めきれなければ `None`。
    fn settle(&self, scene: &Scene) -> Option<Vec<Scene>> {
        let known: Vec<(P3, &[Option<f64>; 3])> = scene
            .points
            .iter()
            .zip(self.marks)
            .filter_map(|(p, m)| m.known.iter().any(Option::is_some).then_some(((*p)?, &m.known)))
            .collect();
        let n = known.len() as f64;
        let mean: P3 = std::array::from_fn(|k| known.iter().map(|p| p.0[k]).sum::<f64>() / n);
        let size = |of: &dyn Fn(usize) -> f64| (0..known.len()).map(of).fold(0.0, f64::max);
        let spread = size(&|i| norm(sub(known[i].0, mean))).max(1e-12);
        // 1 枚にしか写っていなくても、座標の全部分かっている点は、光の上に来なければならない
        let mut alone: Vec<(P3, Camera, P3)> = Vec::new();
        for (p, m) in scene.points.iter().zip(self.marks) {
            if let ([Some(x), Some(y), Some(z)], None) = (m.known, p) {
                let ray = |(photo, px): &(usize, P2)| {
                    let camera = scene.cameras[*photo]?;
                    Some(([x, y, z], camera, camera.ray(*px)))
                };
                alone.extend(m.seen.iter().filter_map(ray));
            }
        }
        let values = known.iter().flat_map(|k| k.1.iter().flatten());
        let values = values.chain(alone.iter().flat_map(|a| &a.0));
        let model = values.fold(0.0f64, |a, v| a.max(v.abs())).max(1e-9);
        let at = |x: &[f64], p: P3| -> P3 {
            let p = apply(&rotation([x[0], x[1], x[2]]), sub(p, mean).map(|v| v / spread));
            std::array::from_fn(|k| model * (x[3].exp() * p[k] + x[4 + k]))
        };
        let misfit = |x: &[f64]| -> Vec<f64> {
            let miss = |(p, known): &(P3, &[Option<f64>; 3])| {
                let p = at(x, *p);
                let gaps = (0..3).filter_map(|k| Some((p[k] - known[k]?) / model));
                gaps.collect::<Vec<_>>()
            };
            let back = transposed(&rotation([x[0], x[1], x[2]]));
            let away = |(to, camera, ray): &(P3, Camera, P3)| {
                let p = std::array::from_fn(|k| (to[k] / model - x[4 + k]) / x[3].exp());
                let from = sub(add(apply(&back, p).map(|v| v * spread), mean), camera.position());
                sub(from.map(|v| v / norm(from).max(1e-12)), *ray)
            };
            // 決まらない分は、動かさない
            let hold = x[3..].iter().map(|v| 1e-7 * v);
            let one = known.iter().flat_map(miss);
            one.chain(alone.iter().flat_map(away)).chain(hold).collect()
        };
        let fits = turns().into_iter().map(|turn| {
            let start = [rotation_vector(&turn).as_slice(), &[0.0; 4]].concat();
            minimize(start, 40, misfit)
        });
        let mut fits: Vec<Fit> = fits.filter(|f| f.cost.is_finite()).collect();
        fits.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let loose = deviations(&fits.first()?.x, 1.0, misfit)?;
        if loose.iter().any(|d| *d > 1e4) {
            return None;
        }
        let mut found: Vec<(f64, Scene)> = Vec::new();
        for fit in fits {
            let turn = rotation([fit.x[0], fit.x[1], fit.x[2]]);
            let grow = model * fit.x[3].exp() / spread;
            let moved = |c: &Camera| {
                // X = grow · turn (p − mean) + model · x なので、p から見た式に戻す
                let back = times(c.turn, transposed(&turn));
                let shift = add(c.shift, apply(&c.turn, mean)).map(|v| v * grow);
                let to: P3 = std::array::from_fn(|k| model * fit.x[4 + k]);
                Camera {
                    turn: back,
                    shift: sub(shift, apply(&back, to)),
                    ..*c
                }
            };
            let scene = Scene {
                cameras: scene.cameras.iter().map(|c| c.as_ref().map(moved)).collect(),
                points: scene.points.iter().map(|p| p.map(|p| at(&fit.x, p))).collect(),
            };
            found.push((fit.cost, scene));
        }
        let best = found.first().map_or(0.0, |f| f.0);
        let mut kept: Vec<Scene> = Vec::new();
        for (cost, scene) in found {
            if kept.len() >= 6 || cost > 4.0 * best + 1e-4 * n {
                break;
            }
            if kept.iter().all(|k| turned(k, &scene) > 0.03) {
                kept.push(scene);
            }
        }
        Some(kept)
    }

    /// 全部をまとめて直す。
    fn refine(&self, scene: Scene) -> Option<(f64, Solved)> {
        let cameras: Vec<Camera> = scene.cameras.into_iter().collect::<Option<_>>()?;
        // 変数: 焦点距離の組（対数）、カメラ（回転・移動）、点の分からない座標
        let used: Vec<usize> = (0..self.marks.len())
            .filter(|&i| {
                let mark = &self.marks[i];
                let fixed = mark.known.iter().flatten().count();
                scene.points[i].is_some() && !mark.seen.is_empty() && 2 * mark.seen.len() + fixed > 3
                    || fixed == 3
            })
            .collect();
        let sizes = used.iter().filter_map(|&i| scene.points[i]);
        let model = sizes.flatten().fold(1e-9f64, |a, v| a.max(v.abs()));
        let mut x: Vec<f64> = vec![0.0; self.focals.len()];
        for camera in &cameras {
            x.extend(rotation_vector(&camera.turn));
            x.extend(camera.shift.map(|v| v / model));
        }
        let mut slots: Vec<[Option<usize>; 3]> = Vec::new();
        for &i in &used {
            let mut slot = [None; 3];
            for k in 0..3 {
                if self.marks[i].known[k].is_none() {
                    slot[k] = Some(x.len());
                    x.push(scene.points[i]?[k] / model);
                }
            }
            slots.push(slot);
        }
        let camera = |x: &[f64], p: usize| {
            let v = &x[self.focals.len() + 6 * p..][..6];
            let (focal, _) = self.focals[self.group[p]];
            Camera {
                focal: focal * x[self.group[p]].exp(),
                ..self.camera(
                    p,
                    rotation([v[0], v[1], v[2]]),
                    [v[3], v[4], v[5]].map(|v| v * model),
                )
            }
        };
        let point = |x: &[f64], n: usize| -> P3 {
            std::array::from_fn(|k| match slots[n][k] {
                Some(s) => x[s] * model,
                None => self.marks[used[n]].known[k].unwrap_or_default(),
            })
        };
        let misses = |x: &[f64]| -> Vec<P2> {
            let cameras: Vec<Camera> = (0..self.photos.len()).map(|p| camera(x, p)).collect();
            let mut found = Vec::new();
            for (n, &i) in used.iter().enumerate() {
                let at = point(x, n);
                for (p, seen) in &self.marks[i].seen {
                    found.push(match cameras[*p].project(at) {
                        Some(q) => [(q[0] - seen[0]) / self.unit, (q[1] - seen[1]) / self.unit],
                        None => [1e4; 2],
                    });
                }
            }
            found
        };
        let guess = |x: &[f64]| -> Vec<f64> { self.focals.iter().zip(x).map(|((_, s), v)| v / s).collect() };
        let residuals = |x: &[f64]| -> Vec<f64> {
            let misses = misses(x).into_iter().flat_map(soft);
            misses.chain(guess(x)).collect()
        };
        if misses(&x).len() * 2 + self.focals.len() < x.len() {
            return None;
        }
        let fit = minimize(x, 60, residuals);
        if !fit.cost.is_finite() {
            return None;
        }
        let errors: Vec<f64> = misses(&fit.x)
            .iter()
            .map(|e| e[0].hypot(e[1]) * self.unit)
            .collect();
        let squares: f64 = errors.iter().map(|e| e * e).sum();
        // 誤差の見込みは、外れた点に左右されない真ん中の値から
        let mut sorted = errors.clone();
        sorted.sort_by(f64::total_cmp);
        let typical = sorted.get(sorted.len() / 2).copied().unwrap_or_default();
        let spare = (2 * errors.len() + self.focals.len()) as f64
            / (2 * errors.len() + self.focals.len() + 1 - fit.x.len()) as f64;
        let sigma = (typical / 1.18 / self.unit * spare.sqrt()).max(0.3);
        let deviation = deviations(&fit.x, sigma, residuals);
        let limit = (4.0 * typical).max(4.0 * self.unit);
        let mut marks: Vec<Option<Placed>> = vec![None; self.marks.len()];
        let mut rest = errors.iter().copied();
        for (n, &i) in used.iter().enumerate() {
            let errors: Vec<f64> = rest.by_ref().take(self.marks[i].seen.len()).collect();
            let doubt = |s: usize| deviation.as_ref().map_or(f64::INFINITY, |d| d[s] * model);
            marks[i] = Some(Placed {
                at: point(&fit.x, n),
                deviation: slots[n].map(|s| s.map_or(0.0, doubt)),
                doubtful: errors.iter().any(|e| *e > limit),
                errors,
            });
        }
        let solved = Solved {
            cameras: (0..self.photos.len()).map(|p| camera(&fit.x, p)).collect(),
            marks,
            error: (squares / errors.len().max(1) as f64).sqrt(),
            ambiguous: false,
        };
        Some((fit.cost, solved))
    }

    /// 座標の分かっている点が、向き・大きさ・位置を決めるのに足りているか。
    fn enough_known(&self) -> bool {
        let known = |m: &Mark| m.known.iter().flatten().count();
        let axes = (0..3).filter(|&k| self.marks.iter().any(|m| m.known[k].is_some()));
        self.marks.iter().map(known).sum::<usize>() >= 7 && axes.count() == 3
    }

    /// 裏返しの答えから選ぶ手がかり: 座標のそろった平面（z = 0 など）を、最初の写真が + の側から見ているか。
    fn seen_from_front(&self, solved: &Solved) -> bool {
        let eye = solved.cameras[0].position();
        let level = |k: usize| {
            let mut values = self.marks.iter().filter_map(|m| m.known[k]);
            let first = values.next()?;
            let rest: Vec<f64> = values.collect();
            (rest.len() >= 2 && rest.iter().all(|v| (v - first).abs() < 1e-9)).then_some(eye[k] >= first)
        };
        (0..3).filter_map(level).all(|front| front)
    }
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn angle(a: &M3, b: &M3) -> f64 {
    norm(rotation_vector(&times(*a, transposed(b))))
}

/// 2 つの置き方の、最初のカメラの向きの違い。
fn turned(a: &Scene, b: &Scene) -> f64 {
    let first = |s: &Scene| s.cameras.iter().flatten().next().map(|c| c.turn);
    match (first(a), first(b)) {
        (Some(a), Some(b)) => angle(&a, &b),
        _ => 0.0,
    }
}

/// 2 枚の写真の間の回転の、出発点。
fn around() -> Vec<P3> {
    let mut found = vec![[0.0; 3]];
    for axis in 0..3 {
        for degrees in [-90.0f64, -45.0, 45.0, 90.0] {
            let mut w = [0.0; 3];
            w[axis] = degrees.to_radians();
            found.push(w);
        }
    }
    found
}

/// 2 枚の写真の間の移動の、出発点（逆向きは同じ条件なので省く）。
fn directions() -> Vec<P3> {
    vec![
        [1.0, 0.1, 0.1],
        [0.1, 1.0, 0.1],
        [0.1, 0.1, 1.0],
        [1.0, 0.1, 1.0],
        [-1.0, 0.1, 1.0],
        [0.1, 1.0, 1.0],
        [0.1, -1.0, 1.0],
        [1.0, 1.0, 0.1],
        [-1.0, 1.0, 0.1],
    ]
}

/// カメラと点の位置を求める。
pub fn solve(photos: &[Photo], marks: &[Mark]) -> Result<Solved> {
    let problem = Problem::new(photos, marks);
    if marks.iter().any(|m| m.seen.iter().any(|s| s.0 >= photos.len())) || photos.is_empty() {
        return Err(Error::Count);
    }
    if !problem.enough_known() {
        return Err(Error::Known);
    }
    let fixed: Vec<Option<P3>> = marks
        .iter()
        .map(|m| Some([m.known[0]?, m.known[1]?, m.known[2]?]))
        .collect();
    let mut starts: Vec<Scene> = Vec::new();
    // 座標の全部分かっている点が 4 つ以上写った写真があれば、そこから始める
    let surveyed = |p: usize| problem.seen(p).filter(|(i, _)| fixed[*i].is_some()).count();
    let best = (0..photos.len()).max_by_key(|&p| surveyed(p)).unwrap_or(0);
    if surveyed(best) >= 4 {
        for (_, camera) in problem.place(best, &fixed) {
            let mut cameras = vec![None; photos.len()];
            cameras[best] = Some(camera);
            let points = fixed.clone();
            starts.extend(problem.grow(Scene { cameras, points }));
        }
    }
    if starts.is_empty() {
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        for a in 0..photos.len() {
            for b in a + 1..photos.len() {
                let common = problem
                    .seen(a)
                    .filter(|(i, _)| problem.seen(b).any(|o| o.0 == *i));
                pairs.push((common.count(), a, b));
            }
        }
        pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
        if pairs.first().is_none_or(|p| p.0 < 6) {
            return Err(Error::Count);
        }
        for (_, a, b) in pairs.into_iter().filter(|p| p.0 >= 6).take(3) {
            for scene in problem.pairs(a, b) {
                if let Some(scene) = problem.grow(scene) {
                    starts.extend(problem.settle(&scene).ok_or(Error::Known)?);
                }
            }
            if !starts.is_empty() {
                break;
            }
        }
    }
    let mut found: Vec<(f64, Solved)> = starts.into_iter().filter_map(|s| problem.refine(s)).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(best) = found.first().map(|f| f.0) else {
        return Err(Error::Shape);
    };
    // 同じくらい合うものの中では、平面を表から見ているものを選ぶ
    let close = |cost: f64| cost <= 2.0 * best + 1.0;
    let like = found.iter().filter(|f| close(f.0));
    let front: Vec<&Solved> = like
        .map(|f| &f.1)
        .filter(|s| problem.seen_from_front(s))
        .collect();
    let mut chosen = front.first().map_or_else(|| found[0].1.clone(), |s| (*s).clone());
    let differs = |s: &&Solved| angle(&s.cameras[0].turn, &chosen.cameras[0].turn) > 0.03;
    chosen.ambiguous = front.iter().any(differs);
    if chosen.error > 0.05 * photos.iter().flat_map(|p| p.size).fold(0.0, f64::max) {
        return Err(Error::Shape);
    }
    Ok(chosen)
}
