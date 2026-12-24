//! ロフト。断面を、並びの順につなぐ。
//!
//! | 段 | 所 | すること |
//! |---|---|---|
//! | 1 | [`gather`] | 断面ごとに、進む向きを z とする座標を決め、輪を反時計回りにそろえる |
//! | 2 | [`pair`] | 断面の角どうしを対応させ、どの断面も同じ数の要素の、同じ所から始まる輪にする |
//! | 3 | [`level`]・[`fan`] | 対応する要素の組から側面を作る（平行な断面と、そうでない断面） |
//! | 4 | [`Skin`] | 縁と角を作り、最初と最後の断面でふたをする |
//!
//! ```text
//!   ┌──┐            ┌──┐
//!   │  │  z →       │  │  z ↗      断面の座標は、前の断面の座標を、折れた分だけ回したもの。
//!   └──┘            └──┘           だから、どの断面も同じ向きから見て、平面の上で比べられる
//! ```

mod fan;
mod level;
mod pair;

use std::ops::Range;

use fan::Fan;

use crate::error::{Error, Result};
use crate::geom::section::{is_simple, validate, Loop, Region, Segment, View};
use crate::geom::{Curve, Plane, Surface};
use crate::math::*;
use crate::op::extrude::lifted;
use crate::op::outline::{backward, forward, Made, Origin};
use crate::op::reface::clash;
use crate::topo::{Draft, EdgeId, VertexId};

const TANGLED: Error = Error::Unsupported("側面が自分と交わるロフト");

/// 断面 1 つ。
struct Section {
    /// z は進む向き。原点は、前の断面の原点の真上
    frame: Frame,
    /// `frame` の座標での、反時計回りの輪
    outline: Loop,
    /// 要素ごとの、入力での番号
    from: Vec<usize>,
}

impl Section {
    /// 輪の上の点。
    fn sampled(&self) -> Vec<P3> {
        const PARTS: usize = 24;
        let along = |s: &Segment| {
            (0..PARTS)
                .map(|k| s.point(k as f64 / PARTS as f64))
                .collect::<Vec<_>>()
        };
        let points = self.outline.iter().flat_map(along);
        points.map(|p| self.frame.point(p, 0.0)).collect()
    }
}

/// 側面 1 枚と、その始まりの側の縁。
struct Wall {
    surface: Surface,
    flipped: bool,
    rail: (Curve, (f64, f64)),
}

/// 断面（平面と、反時計回りの輪）を順につなぐ。`straight` なら隣どうしを直線で、でなければ全部をなめらかに通る面でつなぐ。
///
/// 側面の由来は、最初の断面の要素の番号で答える。
pub fn loft(sections: &[(Frame, Loop)], straight: bool) -> Result<Made> {
    let mut sections = gather(sections)?;
    pair::pair_up(&mut sections)?;
    let mut skin = Skin {
        draft: Draft::default(),
        origins: vec![],
        rims: vec![],
        names: sections[0].from.clone(),
    };
    // 縁のエッジは、側面の端になる断面にだけ要る
    skin.rim(&sections[0]);
    let is_level = sections.windows(2).all(|w| w[0].frame.z == w[1].frame.z);
    let smooth = (!straight && !is_level).then(|| Fan::new(&sections));
    for span in spans(&sections, straight) {
        let part = &sections[span.start..=span.end];
        let walls = match &smooth {
            _ if is_level => level::walls(part)?,
            Some(fan) => fan.walls(span.clone())?,
            None => Fan::new(part).walls(0..1)?,
        };
        skin.rim(&sections[span.end]);
        skin.walls(walls);
    }
    skin.close(&sections, is_level)
}

/// 1 枚の側面でつなぐ断面の、最初と最後の番号。まっすぐなら隣どうし、なめらかなら全部。ただし、大きく曲がり込むと 1 枚の面では表せないので、
/// 曲がった角度の合計が 1/4 周を超える前の断面で分ける。
fn spans(sections: &[Section], straight: bool) -> Vec<Range<usize>> {
    const MOST: f64 = std::f64::consts::FRAC_PI_2 + 1e-9;
    let (mut out, mut from, mut turned) = (vec![], 0, 0.0);
    for (k, w) in sections.windows(2).enumerate() {
        let turn = dot(w[0].frame.z, w[1].frame.z).clamp(-1.0, 1.0).acos();
        if k > from && (straight || turned + turn > MOST) {
            out.push(from..k);
            (from, turned) = (k, 0.0);
        }
        turned += turn;
    }
    out.push(from..sections.len() - 1);
    out
}

/// 断面ごとの座標を決める。
fn gather(sections: &[(Frame, Loop)]) -> Result<Vec<Section>> {
    const BACK: Error = Error::Unsupported("行き来する断面のロフト");
    const THROUGH: Error = Error::Unsupported("断面の平面が、隣の断面を横切るロフト");
    if sections.len() < 2 {
        return Err(Error::Invalid("ロフトには、断面が 2 つ以上いります"));
    }
    let middle = |(plane, outline): &(Frame, Loop)| plane.point(pair::center(outline), 0.0);
    let middles: Vec<P3> = sections.iter().map(middle).collect();
    let mut out: Vec<Section> = Vec::with_capacity(sections.len());
    for (k, (plane, outline)) in sections.iter().enumerate() {
        let region = Region {
            outer: outline.clone(),
            holes: vec![],
        };
        validate(std::slice::from_ref(&region))?;
        if !is_simple(&[region]) {
            return Err(Error::Unsupported("自分と触れ合う断面のロフト"));
        }
        let ahead = sub(middles[k.max(1)], middles[k.max(1) - 1]);
        let climb = dot(ahead, plane.z);
        if climb.abs() < TOLERANCE {
            let beside = &sections[if k == 0 { 1 } else { k - 1 }].0;
            let is_level = norm(cross(plane.z, beside.z)) < 1e-9;
            return Err(if is_level { BACK } else { THROUGH });
        }
        let frame = match out.last() {
            Some(last) => carried(&last.frame, plane, climb.signum()).ok_or(BACK)?,
            None if climb > 0.0 => *plane,
            None => Frame::new(plane.origin, plane.x, scale(plane.y, -1.0)),
        };
        let [x, y, _] = frame.local(plane.origin);
        let flat = |d: P3| [dot(d, frame.x), dot(d, frame.y)];
        let view = View {
            origin: [x, y],
            x: flat(plane.x),
            y: flat(plane.y),
        };
        let (outline, from) = view.outline(outline);
        let own = Section { frame, outline, from };
        if let Some(last) = out.last() {
            let beyond = |of: &Section, from: &Section, sign: f64| {
                let height = |p: P3| sign * from.frame.local(p)[2];
                of.sampled().into_iter().all(|p| height(p) > TOLERANCE)
            };
            if !beyond(&own, last, 1.0) || !beyond(last, &own, -1.0) {
                return Err(match frame.z == last.frame.z {
                    true => BACK,
                    false => THROUGH,
                });
            }
        }
        out.push(own);
    }
    Ok(out)
}

/// 前の断面の座標を、`plane` の向きまで、いちばん少なく回したもの。`side` は、`plane` の法線が進む向き（1）か逆（−1）か。
fn carried(last: &Frame, plane: &Frame, side: f64) -> Option<Frame> {
    let foot = |z: P3| along(last.origin, z, dot(sub(plane.origin, last.origin), z));
    let (z, axis) = (scale(plane.z, side), cross(last.z, scale(plane.z, side)));
    let cos = dot(last.z, z);
    if cos < -1.0 + 1e-6 {
        return None;
    }
    if norm(axis) < 1e-9 {
        return Some(last.moved_to(foot(last.z)));
    }
    let turned = |v: P3| {
        let once = cross(axis, v);
        add(add(v, once), scale(cross(axis, once), 1.0 / (1.0 + cos)))
    };
    let x = unit(turned(last.x));
    let x = unit(along(x, z, -dot(x, z)));
    Some(Frame::new(foot(z), x, cross(z, x)))
}

/// 断面を次の断面へつなぐ道のり（全体を 1 とした割合の平均）。面のどこを通っても、同じくらいの速さで進むようにする。
fn steps(sections: &[Section]) -> Vec<f64> {
    let rows: Vec<Vec<P3>> = sections.iter().map(Section::sampled).collect();
    let mut out = vec![0.0; sections.len() - 1];
    for i in 0..rows[0].len() {
        let gaps: Vec<f64> = rows.windows(2).map(|w| distance(w[0][i], w[1][i])).collect();
        let whole: f64 = gaps.iter().sum();
        out.iter_mut().zip(gaps).for_each(|(o, g)| *o += g / whole);
    }
    out
}

/// 組み立て中の立体。
struct Skin {
    draft: Draft,
    origins: Vec<Origin>,
    /// 側面の端になる断面ごとの、角とエッジ
    rims: Vec<(Vec<VertexId>, Vec<EdgeId>)>,
    /// 要素ごとの、最初の断面での番号
    names: Vec<usize>,
}

impl Skin {
    /// 断面の縁。
    fn rim(&mut self, section: &Section) {
        let (frame, n) = (section.frame, section.outline.len());
        let corners: Vec<VertexId> = section
            .outline
            .iter()
            .map(|s| self.draft.vertex(frame.point(s.point(0.0), 0.0)))
            .collect();
        let edges = section.outline.iter().enumerate().map(|(i, s)| {
            let (curve, range) = lifted(&frame, s, 0.0);
            self.draft.edge(curve, range, [corners[i], corners[(i + 1) % n]])
        });
        let edges = edges.collect();
        self.rims.push((corners, edges));
    }

    /// 最後に作った 2 つの縁の間に、側面を張る。
    fn walls(&mut self, walls: Vec<Wall>) {
        let [.., (bottom, below), (top, above)] = self.rims.as_slice() else {
            unreachable!("側面の前に、両端の縁を作る");
        };
        let n = walls.len();
        let (faces, rails): (Vec<_>, Vec<_>) = walls
            .into_iter()
            .map(|w| ((w.surface, w.flipped), w.rail))
            .unzip();
        let posts: Vec<EdgeId> = match n {
            1 => vec![], // 角が無いので、継ぎ目も無い
            _ => (rails.into_iter().enumerate())
                .map(|(i, (curve, range))| self.draft.edge(curve, range, [bottom[i], top[i]]))
                .collect(),
        };
        for (i, (surface, flipped)) in faces.into_iter().enumerate() {
            let loops = match posts.as_slice() {
                [] => vec![vec![forward(below[i])], vec![backward(above[i])]],
                posts => vec![vec![
                    forward(below[i]),
                    forward(posts[(i + 1) % n]),
                    backward(above[i]),
                    backward(posts[i]),
                ]],
            };
            self.draft.face(surface, flipped, loops);
            self.origins.push(Origin::Side {
                region: 0,
                outline: 0,
                segment: self.names[i],
            });
        }
    }

    /// 両端のふた。
    fn close(mut self, sections: &[Section], is_level: bool) -> Result<Made> {
        let (first, last) = (&self.rims[0].1, &self.rims[self.rims.len() - 1].1);
        let bottom = first.iter().rev().map(|&e| backward(e)).collect();
        let top = last.iter().map(|&e| forward(e)).collect();
        let (f, above) = (sections[0].frame, sections[sections.len() - 1].frame);
        let below = Frame::new(f.origin, f.x, scale(f.y, -1.0));
        self.draft.face(Surface::Plane(Plane(below)), false, vec![bottom]);
        self.draft.face(Surface::Plane(Plane(above)), false, vec![top]);
        self.origins
            .extend([Origin::Bottom { region: 0 }, Origin::Top { region: 0 }]);
        let body = match is_level {
            true => self.draft.finish()?,
            // 曲がり込んだ先が、離れた所の面に当たることがある
            false => self
                .draft
                .finish_after(|body| clash::check(body).map_err(|_| TANGLED))?,
        };
        Ok((body, self.origins))
    }
}
