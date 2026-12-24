//! 角のある経路を、なめらかな区間に分ける。区間は角の先までまっすぐ延ばしておき、あとで角を 2 等分する平面で切り落とす（留め継ぎ）。
//!
//! ```text
//!           ╱ 2 等分する平面
//!   ───────╳┄┄┄┄          ┄┄┄ は延ばした所。向かい合う 2 つの切り口は、同じ形になる
//!   ──────╱│   ┊
//!        ╱ │   │
//! ```
//!
//! 切り口がそろうのは、断面の幅の分だけ、角のそばがまっすぐなとき（か、角の両側が鏡に映した形のとき）。そろわない形は、合わせたあとに
//! 切り口が残るので分かる。
//!
//! 線と円弧の経路に垂直な断面を沿わせるときは、縁を式で求める [`super::sweep`] のほうを使う。こちらは、縁が式にならない組み合わせ
//! （スプラインの経路、傾いた断面、スプラインの断面）を、ブーリアンに任せる。

use crate::error::{Error, Result};
use crate::geom::section::{Region, Segment};
use crate::math::*;
use crate::op::boolean::Operation;
use crate::op::extrude::extrude;
use crate::op::outline::{joined, Made};

/// 角の無い区間。角の側の端は、延ばしてある。
pub struct Leg {
    pub steps: Vec<Segment>,
    mitres: Vec<Mitre>,
}

/// 角の所で切り落とす箱。平面から `ahead` の側へ `size`、横へも `size` ずつ。
struct Mitre {
    at: P2,
    ahead: P2,
    size: f64,
    is_start: bool,
}

/// `a` の終わりと `b` の始まりが、なめらかにつながるか。
fn is_smooth(a: &Segment, b: &Segment) -> bool {
    let (d, e) = (a.tangent(1.0), b.tangent(0.0));
    cross2(d, e).abs() < 1e-7 && dot2(d, e) > 0.0
}

/// 断面は、経路の上に立つ座標系 [左へ, 上へ, 前へ] の `section` の中にある。角が無ければ `None`。
pub fn legs(path: &[Segment], is_closed: bool, section: &Bounds) -> Result<Option<Vec<Leg>>> {
    let n = path.len();
    let is_corner = |k: usize| (k + 1 < n || is_closed) && !is_smooth(&path[k], &path[(k + 1) % n]);
    let Some(first) = (0..n).find(|&k| is_corner(k)) else {
        return Ok(None);
    };
    // 閉じた経路は、角の次から始めて、角で終える
    let begin = if is_closed { first + 1 } else { 0 };
    let mut out = Vec::new();
    let mut steps = Vec::new();
    let mut last = is_closed.then_some(first);
    for k in (begin..begin + n).map(|k| k % n) {
        steps.push(path[k].clone());
        let is_end = is_corner(k);
        if is_end || (k + 1 == n && !is_closed) {
            let next = is_end.then_some(k);
            let corner = |k: usize| (&path[k], &path[(k + 1) % n]);
            let leg = Leg::new(
                std::mem::take(&mut steps),
                last.map(corner),
                next.map(corner),
                section,
            )?;
            leg.check(section)?;
            out.push(leg);
            last = next;
        }
    }
    Ok(Some(out))
}

type Corner<'a> = (&'a Segment, &'a Segment);

/// 座標の大きさの上限。
fn reach(section: &Bounds, k: usize) -> f64 {
    section.lo[k].abs().max(section.hi[k].abs())
}

impl Leg {
    fn new(
        mut steps: Vec<Segment>,
        before: Option<Corner>,
        next: Option<Corner>,
        section: &Bounds,
    ) -> Result<Leg> {
        let mut mitres = Vec::new();
        for (corner, is_start) in [(before, true), (next, false)] {
            let Some((a, b)) = corner else { continue };
            let (d, e) = (a.tangent(1.0), b.tangent(0.0));
            let sum = [d[0] + e[0], d[1] + e[1]];
            // 2 つの向きの間の角の半分の、余弦の 2 倍
            let size = norm2(sum);
            if size < 0.1 {
                return Err(Error::Invalid(
                    "経路の角が鋭すぎます（折り返しに近い角は作れません）",
                ));
            }
            let (side, lean) = (reach(section, 0), reach(section, 2));
            // 断面のいちばん外の点が、平面まで届く長さ
            let slope = (4.0 / (size * size) - 1.0).max(0.0).sqrt();
            let more = 1.1 * (side * slope + lean) + 0.1 * side;
            let (at, way) = (a.point(1.0), if is_start { -1.0 } else { 1.0 });
            let ahead = sum.map(|v| v * way / size);
            let far = along2(at, if is_start { e } else { d }, way * more);
            match is_start {
                true => steps.insert(0, Segment::Line { start: far, end: at }),
                false => steps.push(Segment::Line { start: at, end: far }),
            }
            mitres.push(Mitre {
                at,
                ahead,
                size: 1.2 * (more + side + lean),
                is_start,
            });
        }
        Ok(Leg { steps, mitres })
    }

    /// 断面のどの点も、箱へ 1 回だけ、延ばした端へ向かって入ること。
    fn check(&self, section: &Bounds) -> Result<()> {
        const PARTS: u32 = 32;
        let sides = [section.lo[0], 0.0, section.hi[0]];
        let leans = [section.lo[2], section.hi[2]];
        for m in &self.mitres {
            for (a, c) in sides.iter().flat_map(|&a| leans.map(|c| (a, c))) {
                let is_in = |step: &Segment, t: f64| {
                    let d = step.tangent(t);
                    let p = along2(along2(step.point(t), [-d[1], d[0]], a), d, c);
                    let off = sub2(p, m.at);
                    let depth = dot2(off, m.ahead);
                    depth > 0.0 && depth < m.size && cross2(off, m.ahead).abs() < m.size
                };
                let steps = self.steps.iter();
                let mut spots: Vec<bool> = steps
                    .flat_map(|s| (0..=PARTS).map(move |k| is_in(s, f64::from(k) / f64::from(PARTS))))
                    .collect();
                if m.is_start {
                    spots.reverse();
                }
                let changes = spots.windows(2).filter(|w| w[0] != w[1]).count();
                if spots[0] || changes != 1 {
                    return Err(Error::Invalid(
                        "経路の角のそばの要素が、断面の幅に対して短すぎます",
                    ));
                }
            }
        }
        Ok(())
    }

    /// 掃引した立体から、平面の先を切り落とす。
    pub fn trimmed(&self, ground: &Frame, section: &Bounds, made: Made) -> Result<Made> {
        let mut parts = vec![made];
        for m in &self.mitres {
            // x は左、y は上、z は切り落とす向き
            let left = add(scale(ground.x, -m.ahead[1]), scale(ground.y, m.ahead[0]));
            let plane = Frame::new(ground.point(m.at, 0.0), left, ground.z);
            let (low, high) = (section.lo[1] - m.size, section.hi[1] + m.size);
            let corners = [[-m.size, low], [m.size, low], [m.size, high], [-m.size, high]];
            let side = |i: usize| Segment::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            };
            let region = Region {
                outer: (0..4).map(side).collect(),
                holes: vec![],
            };
            parts.push(extrude(&plane, &[region], 0.0, m.size)?);
        }
        joined(Operation::Cut, parts)
    }
}
