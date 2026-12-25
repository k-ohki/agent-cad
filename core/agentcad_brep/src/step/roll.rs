//! B スプラインで書かれた丸みを、転がった玉に戻す。
//!
//! 縁に沿って断面の変わる丸みには、STEP に名前が無い。どのソフトも B スプラインに写して書く。1 周する縁の丸みは、横にも縦にも大きく
//! 曲がり込むので、写しのままでは曲面として扱えない（[`Nurbs`]）。
//!
//! だが、写しから知りたいのは「半径いくつの玉が、どのあたりを転がったか」だけ。玉は両側の壁に触れているので、壁が分かれば、正確な
//! 中心の跡は壁から引き直せる（[`Track`]）。線を両側の曲面から解き直すのと同じで、ファイルの形は道案内になる。
//!
//! ```text
//!   写しの面の点 ──法線の逆へ r──▶ 玉の中心     どの点から戻っても同じ中心に集まるなら、玉の跡
//!   丸みの縁の点 ──壁の法線の向きへ r──▶ 玉の中心     中心に着くなら、その面は玉の触れた壁
//! ```

use std::sync::Arc;

use super::forms::{part_way, Aligned};
use crate::error::Result;
use crate::geom::bspline::Grid;
use crate::geom::{fit, Canal, Form, Nurbs, Surface, Track};
use crate::math::*;

/// 写しと、引き直した丸みの離れの上限（mm）。読むときに「同じ点」とみなす離れ（[`super::read`]）と同じで、形は変わらないとみなせる。
const SLACK: f64 = 1e-5;

/// 中心の見当のずれの上限（半径の何倍か）。ここでは玉らしいかだけを見る。形が合うかは、引き直してから写しの点で確かめる。
const LOOSE: f64 = 1e-2;

/// 断面の円の中心を見比べる所（断面の端から端までを 0〜1 として）。
const LOOKS: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// 断面の 1 つ: 写しの点と、玉の中心の見当（法線から求めるので、写しの点ほど正確ではない）。
#[derive(Clone, Copy, Debug)]
struct Stage {
    center: P3,
    points: [P3; LOOKS.len()],
}

/// 玉の転がった跡。
#[derive(Debug)]
pub struct Ball {
    grid: Grid,
    radius: f64,
    /// 写しの法線が、玉の中心から外を向いているか
    outward: bool,
    stages: Vec<Stage>,
    closed: bool,
}

/// 道の上の、点にいちばん近い所。
struct Nearest {
    /// 番号と、次までの割合を足したもの
    at: f64,
    off: f64,
}

impl Ball {
    /// どちらかの向きに円の弧を動かした面なら、その玉。
    pub fn of(grid: &Grid) -> Option<Ball> {
        (0..2).find_map(|k| Ball::along(grid, k))
    }

    /// k の向きへ転がる玉。
    fn along(grid: &Grid, k: usize) -> Option<Ball> {
        // 断面の点と、そこでの法線
        let slice = |x: f64| {
            LOOKS.map(|y| {
                let mut at = [x; 2];
                at[1 - k] = part_way(grid, 1 - k, y);
                let j = grid.at(at[0], at[1]);
                (j.at, unit(cross(j.slopes[0], j.slopes[1])))
            })
        };
        // 半径（写しの法線が中を向いていれば負）。断面の両端の、点の離れと法線の離れの比になる
        let signed = |x: f64| {
            let [(p, n), .., (q, m)] = slice(x);
            let turn = sub(m, n);
            dot(sub(q, p), turn) / dot(turn, turn)
        };
        let stops = fit::finely(&grid.knots[k].stops(), 4);
        // 曲がり方の跳ぶ所では、写しの法線が少し粗い。真ん中の値を取れば、そこに引きずられない
        let mut all: Vec<f64> = stops.iter().map(|&x| signed(x)).collect();
        all.sort_by(f64::total_cmp);
        let radius = all[all.len() / 2];
        if !radius.is_finite() || radius.abs() < TOLERANCE {
            return None;
        }
        // 切りのよい値のすぐそばなら、その値（写しの誤差を消す）
        let radius = Some(tidy(radius))
            .filter(|r| (r - radius).abs() < SLACK)
            .unwrap_or(radius);
        let stage = |&x: &f64| {
            let own = slice(x);
            let centers = own.map(|(p, n)| along(p, n, -radius));
            let center = centers[LOOKS.len() / 2];
            let is_round = centers
                .iter()
                .all(|&c| distance(c, center) < LOOSE * radius.abs());
            let points = own.map(|(p, _)| p);
            is_round.then_some(Stage { center, points })
        };
        let stages: Vec<Stage> = stops.iter().map(stage).collect::<Option<_>>()?;
        let mut ends = stages[0].points.iter().zip(&stages[stages.len() - 1].points);
        let closed = ends.all(|(&p, &q)| distance(p, q) < SLACK);
        Some(Ball {
            grid: grid.clone(),
            radius: radius.abs(),
            outward: radius > 0.0,
            stages,
            closed,
        })
    }

    /// 壁を見ずに、書いてあるとおりの B スプラインにしたもの。
    pub fn plain(self) -> Result<Aligned> {
        Ok((Nurbs::new(self.grid)?.into(), true))
    }

    /// 玉が触れながら転がった壁を、となりの面から選んで、丸みを引き直す。`beside` は、となりの面と、共有する縁の点。`rim` は縁全部の点。
    pub fn between(&self, beside: &[(&Surface, Vec<P3>)], rim: &[P3]) -> Option<Aligned> {
        // 断面の始まりの側と、終わりの側の壁。値は (壁, 壁から中心までの高さ)
        let mut walls: [Vec<(Surface, f64)>; 2] = [vec![], vec![]];
        for (wall, path) in beside {
            if let Some((side, height)) = self.touched(wall, path) {
                walls[side].push(((*wall).clone(), height));
            }
        }
        let [starts, ends] = walls;
        let pairs = starts
            .iter()
            .flat_map(|a| ends.iter().map(move |b| [a.clone(), b.clone()]));
        let mut made = pairs.filter_map(|pair| self.rolled(pair, rim));
        Some((made.next()?, self.outward))
    }

    /// 縁 `path` に沿って壁に触れていれば、断面のどちらの端の側かと、壁から玉の中心までの高さ。
    fn touched(&self, wall: &Surface, path: &[P3]) -> Option<(usize, f64)> {
        let normals: Vec<P3> = path.iter().map(|&p| wall.normal(p)).collect();
        let height = [self.radius, -self.radius].into_iter().find(|&h| {
            let is_center = |(&p, &n): (&P3, &P3)| self.nearest(along(p, n, h)).off < LOOSE * self.radius;
            path.iter().zip(&normals).all(is_center)
        })?;
        // 断面の端の縁では、となりの丸みも同じ向きを向いている。そこでは、玉は動かない
        let center = |i: usize| along(path[i], normals[i], height);
        let gone = (1..path.len())
            .map(|i| distance(center(i), center(0)))
            .fold(0.0, f64::max);
        let middle = path.len() / 2;
        let stage = self.stages[self.nearest(center(middle)).at as usize];
        let across = sub(stage.points[LOOKS.len() - 1], stage.points[0]);
        let side = usize::from(dot(sub(path[middle], center(middle)), across) > 0.0);
        (gone > 1e-3 * self.radius).then_some((side, height))
    }

    /// 2 つの壁の間を転がした丸み。写しと合わなければ `None`。
    fn rolled(&self, walls: [(Surface, f64); 2], rim: &[P3]) -> Option<Surface> {
        let last = (self.stages.len() - 1) as f64;
        // 縁が使っている範囲
        let (from, to) = match self.closed {
            true => (0.0, last),
            false => rim.iter().fold((last, 0.0), |(lo, hi), &p| {
                let at = self.nearest(p).at;
                (at.min(lo), at.max(hi))
            }),
        };
        let guide = |s: f64| self.on(from + (to - from) * s);
        let (track, _) = Track::near(guide, self.closed, walls, Canal::MARGIN * self.radius).ok()?;
        let canal = Canal::new(Arc::new(track), self.radius).ok()?;
        let mut own = self.stages[from.ceil() as usize..=to.floor() as usize].iter();
        own.all(|s| s.points.iter().all(|&p| canal.height(p).abs() < SLACK))
            .then(|| canal.into())
    }

    /// 番号 `at`（割合つき）の所の、玉の中心のだいたいの位置。
    fn on(&self, at: f64) -> P3 {
        let i = (at as usize).min(self.stages.len() - 2);
        let [a, b] = [i, i + 1].map(|i| self.stages[i].center);
        along(a, sub(b, a), at - i as f64)
    }

    /// 中心の跡（断面から断面へ結んだ折れ線）の、p にいちばん近い所。
    fn nearest(&self, p: P3) -> Nearest {
        let mut best = Nearest {
            at: 0.0,
            off: f64::INFINITY,
        };
        for (i, w) in self.stages.windows(2).enumerate() {
            let (chord, to) = (sub(w[1].center, w[0].center), sub(p, w[0].center));
            let s = (dot(to, chord) / dot(chord, chord).max(1e-300)).clamp(0.0, 1.0);
            let off = norm(sub(to, scale(chord, s)));
            if off < best.off {
                best = Nearest {
                    at: i as f64 + s,
                    off,
                };
            }
        }
        best
    }
}
