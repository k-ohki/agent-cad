//! 断面（プロファイル）のループ: つながる順に並べる、内外の判定、多角形の近似。

use crate::curves2::{distance, Curve, P2};
use crate::geom::{bounds, Placement, Plane, P3};

/// 端点がこれより近ければ、つながっているとみなす。
const TOUCHING: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegmentKind {
    /// 点は [始点, 終点]
    Line,
    /// 反時計回り。点は [中心, 始点, 終点]
    Arc,
    /// 時計回り（スイープの経路を逆向きにたどるとき）
    ArcClockwise,
    /// 点は [中心]
    Circle { radius: f64 },
    /// なめらかにつながった 3 次ベジェの制御点の列（`agentcad_core::bezier`）
    Spline,
}

/// 断面・経路の要素 1 つ（平面の座標）。
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub kind: SegmentKind,
    /// スケッチの要素の ID（面の由来・命名に使う）。
    pub tag: String,
    pub points: Vec<P2>,
}

impl Segment {
    pub fn line(tag: &str, a: P2, b: P2) -> Segment {
        Segment {
            kind: SegmentKind::Line,
            tag: tag.into(),
            points: vec![a, b],
        }
    }

    /// 線かスプラインを、断面の要素にする。
    pub fn of_curve(tag: &str, curve: &Curve) -> Segment {
        match curve {
            Curve::Spline(points) => Segment {
                kind: SegmentKind::Spline,
                tag: tag.into(),
                points: points.to_vec(),
            },
            line => Segment::line(tag, line.start(), line.end()),
        }
    }

    /// 始点と終点（円・閉じたスプラインは無し）。
    pub fn ends(&self) -> Option<[P2; 2]> {
        match (self.kind, self.points.as_slice()) {
            (SegmentKind::Circle { .. }, _) => None,
            (SegmentKind::Spline, &[a, .., b]) => (distance(a, b) > TOUCHING).then_some([a, b]),
            (_, &[.., a, b]) => Some([a, b]),
            _ => None,
        }
    }

    /// 逆向きにたどる同じ形。
    pub fn reversed(mut self) -> Segment {
        if self.kind == SegmentKind::Spline {
            self.points.reverse();
            return self;
        }
        self.kind = match self.kind {
            SegmentKind::Arc => SegmentKind::ArcClockwise,
            SegmentKind::ArcClockwise => SegmentKind::Arc,
            same => same,
        };
        if let [.., a, b] = self.points.as_mut_slice() {
            std::mem::swap(a, b);
        }
        self
    }

    pub fn curve(&self) -> Curve {
        let p = &self.points;
        match self.kind {
            SegmentKind::Line => Curve::line(p[0], p[1]),
            SegmentKind::Circle { radius } => Curve::circle(p[0], radius),
            SegmentKind::Spline => Curve::Spline(p.as_slice().into()),
            kind => Curve::arc_through(p[0], p[1], p[2], kind == SegmentKind::ArcClockwise),
        }
    }

    /// v を反転した形（反時計回りを保つため、円弧は始点と終点を入れ替える）。
    fn flipped(&self) -> Segment {
        let mut out = self.clone();
        out.points.iter_mut().for_each(|p| p[1] = -p[1]);
        if out.kind == SegmentKind::Arc {
            out.points.swap(1, 2);
        }
        out
    }
}

pub type Loop = Vec<Segment>;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub plane: Plane,
    /// 閉じた輪。どれが外形でどれが穴かは [`group_loops`] が決める。スイープの経路なら、始点から順に並べた 1 本。
    pub loops: Vec<Loop>,
}

impl Profile {
    pub fn segments(&self) -> impl Iterator<Item = &Segment> {
        self.loops.iter().flatten()
    }

    /// 置き直す。鏡映のときは平面が左手系にならないよう、平面の v を反転して法線を鏡映する
    /// （y' = n' × x' = −(鏡映した y) なので、v → −v でちょうど元の形の鏡映になる）。
    pub fn placed(&self, by: &Placement) -> Profile {
        let plane = Plane {
            origin: by.point(self.plane.origin),
            x_dir: by.vector(self.plane.x_dir),
            normal: by.vector(self.plane.normal),
        };
        let loops = match by.is_mirror() {
            true => self
                .loops
                .iter()
                .map(|l| l.iter().map(Segment::flipped).collect())
                .collect(),
            false => self.loops.clone(),
        };
        Profile { plane, loops }
    }

    /// 外接箱（ワールドの座標）の中心。スイープでは、この点を経路の始点に合わせる。
    pub fn center(&self) -> P3 {
        let points = self.segments().flat_map(|s| s.curve().sample(72));
        let (lo, hi) = bounds(points.map(|p| self.plane.to_world(p)));
        std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0)
    }

    /// 輪郭の点のうち、中心からいちばん遠いもの（平面の座標）。寸法線を引き出す所。
    pub fn far_corner(&self) -> P2 {
        let points: Vec<P2> = self.segments().flat_map(|s| s.curve().sample(32)).collect();
        let (lo, hi) = bounds(points.iter().map(|&[x, y]| [x, y, 0.0]));
        let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let away = |p: P2| (distance(p, center) * 1e6).round();
        let mut far = points.first().copied().unwrap_or_default();
        for p in points {
            if away(p) > away(far) {
                far = p;
            }
        }
        far
    }
}

/// ループの要素を端点がつながる順に並べ、曲線の向きもそろえる（渡される順・向きはばらばらでよい）。
pub fn connected(segments: &[Segment]) -> Vec<(&Segment, Curve)> {
    let mut rest: Vec<(&Segment, Curve)> = segments.iter().map(|s| (s, s.curve())).collect();
    if rest.is_empty() {
        return rest;
    }
    let mut out = vec![rest.remove(0)];
    while !rest.is_empty() {
        let tail = out[out.len() - 1].1.end();
        let nearest = |among: &[(&Segment, Curve)]| {
            let mut best = (f64::INFINITY, 0, false);
            for (i, (_, c)) in among.iter().enumerate() {
                for (backwards, p) in [(false, c.start()), (true, c.end())] {
                    let gap = distance(tail, p);
                    if gap < best.0 {
                        best = (gap, i, backwards);
                    }
                }
            }
            best
        };
        // スケッチの輪郭はふつう、つながる順に並んでいる。全部と比べるのは、次の要素がつながっていないときだけ
        let mut found = nearest(&rest[..1]);
        if found.0 > TOUCHING {
            found = nearest(&rest);
        }
        let (_, i, backwards) = found;
        let (segment, curve) = rest.remove(i);
        out.push((segment, if backwards { curve.reversed() } else { curve }));
    }
    out
}

/// つながった曲線の列 → (多角形の頂点, 頂点 i から次の頂点への辺がどの曲線のものか)。
pub fn polygon(curves: impl IntoIterator<Item = Curve>, per_turn: usize) -> (Vec<P2>, Vec<usize>) {
    let (mut points, mut owner) = (Vec::new(), Vec::new());
    for (i, curve) in curves.into_iter().enumerate() {
        let mut part = curve.sample(per_turn);
        part.pop(); // 終点は次の曲線の始点と同じ
        owner.extend(std::iter::repeat_n(i, part.len()));
        points.extend(part);
    }
    (points, owner)
}

/// 多角形の面積（反時計回りなら正）。
pub fn signed_area(poly: &[P2]) -> f64 {
    let next = |i: usize| poly[(i + 1) % poly.len()];
    let twice: f64 = (0..poly.len())
        .map(|i| poly[i][0] * next(i)[1] - poly[i][1] * next(i)[0])
        .sum();
    twice / 2.0
}

/// ループを、反時計回り（`ccw` が false なら時計回り）に一周する、要素と曲線の列にする。
pub fn outline(segments: &[Segment], ccw: bool) -> Vec<(&Segment, Curve)> {
    let mut chain = connected(segments);
    let (poly, _) = polygon(chain.iter().map(|(_, c)| c.clone()), 32);
    if (signed_area(&poly) > 0.0) != ccw {
        chain.reverse();
        chain.iter_mut().for_each(|(_, c)| *c = c.reversed());
    }
    chain
}

/// 点が多角形の内側か（半直線との交差の数）。
fn is_inside(p: P2, poly: &[P2]) -> bool {
    let crossed = |i: usize| {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
    };
    (0..poly.len()).filter(|&i| crossed(i)).count() % 2 == 1
}

/// 多角形 a が多角形 b の内側か（互いに交わらないもの。頂点や辺で接していてもよい）。
fn lies_inside(a: &[P2], b: &[P2]) -> bool {
    const ON: f64 = 1e-6; // スケッチの端点を同じ点とみなす差と同じ
    let next = |i: usize| b[(i + 1) % b.len()];
    let on_edge = |p: P2| (0..b.len()).any(|i| Curve::line(b[i], next(i)).distance_to(p) < ON);
    // b の上に乗っている点では決められない。角がすべて乗っていれば辺の中点、それも乗っていれば重なっている
    let middle = |i: usize| {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]
    };
    let points = a.iter().copied().chain((0..a.len()).map(middle));
    let clear = points.into_iter().find(|&p| !on_edge(p));
    is_inside(clear.unwrap_or(a[0]), b)
}

/// 外形と、その中の穴。
#[derive(Clone, Debug)]
pub struct Region<'a> {
    pub outer: &'a Loop,
    pub holes: Vec<&'a Loop>,
}

/// ループを外形と穴に分ける。入れ子の深さが偶数なら外形、奇数なら穴。
pub fn group_loops(loops: &[Loop]) -> Vec<Region<'_>> {
    let polys: Vec<Vec<P2>> = loops
        .iter()
        .map(|l| polygon(connected(l).into_iter().map(|(_, c)| c), 32).0)
        .collect();
    let areas: Vec<f64> = polys.iter().map(|p| signed_area(p).abs()).collect();
    let around = |i: usize| -> Vec<usize> {
        let holds = |&j: &usize| areas[j] > areas[i] && lies_inside(&polys[i], &polys[j]);
        (0..polys.len()).filter(holds).collect()
    };
    let around: Vec<Vec<usize>> = (0..polys.len()).map(around).collect();
    let mut regions: Vec<(usize, Region)> = Vec::new();
    for (i, outer) in loops
        .iter()
        .enumerate()
        .filter(|(i, _)| around[*i].len().is_multiple_of(2))
    {
        regions.push((i, Region { outer, holes: vec![] }));
    }
    for (i, hole) in loops
        .iter()
        .enumerate()
        .filter(|(i, _)| around[*i].len() % 2 == 1)
    {
        let owner = around[i]
            .iter()
            .copied()
            .min_by(|&a, &b| areas[a].total_cmp(&areas[b]));
        if let Some((_, region)) = regions.iter_mut().find(|(j, _)| Some(*j) == owner) {
            region.holes.push(hole);
        }
    }
    regions.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(tag: &str, half: f64) -> Loop {
        let c = [[-half, -half], [half, -half], [half, half], [-half, half]];
        (0..4)
            .map(|i| Segment::line(&format!("{tag}{i}"), c[i], c[(i + 1) % 4]))
            .collect()
    }

    #[test]
    fn loops_are_put_in_order_and_turned() {
        let mut mixed = square("L", 5.0);
        mixed.swap(1, 2);
        mixed[3] = mixed[3].clone().reversed();
        for ccw in [true, false] {
            let around = outline(&mixed, ccw);
            for (i, (_, c)) in around.iter().enumerate() {
                assert_eq!(c.end(), around[(i + 1) % 4].1.start());
            }
            let area = signed_area(&polygon(around.into_iter().map(|(_, c)| c), 32).0);
            assert_eq!(area, if ccw { 100.0 } else { -100.0 });
        }
    }

    /// 外形に角や辺で接する穴も、外形のくぼみに接する別の外形も、描き始めの点によらず見分ける（D118）。
    #[test]
    fn touching_loops_are_told_apart_from_holes() {
        let of = |tag: &str, points: &[P2]| -> Loop {
            let n = points.len();
            (0..n)
                .map(|i| Segment::line(&format!("{tag}{i}"), points[i], points[(i + 1) % n]))
                .collect()
        };
        let outer = of(
            "a",
            &[
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 10.0],
                [5.0, 10.0],
                [5.0, 5.0],
                [0.0, 5.0],
            ],
        );
        let diamond = [[5.0, 0.0], [10.0, 2.5], [5.0, 5.0], [0.0, 2.5]]; // 4 つの角が外形の上
        let notch = [[0.0, 5.0], [5.0, 5.0], [5.0, 10.0], [0.0, 10.0]];
        for turn in 0..4 {
            for (points, regions) in [(diamond, 1), (notch, 2)] {
                let mut points = points;
                points.rotate_left(turn);
                let loops = [outer.clone(), of("b", &points)];
                assert_eq!(group_loops(&loops).len(), regions, "{points:?}");
            }
        }
    }

    #[test]
    fn nested_loops_alternate_between_outline_and_hole() {
        let loops = [square("a", 1.0), square("b", 9.0), square("c", 5.0)];
        let regions = group_loops(&loops);
        let names: Vec<(&str, Vec<&str>)> = regions
            .iter()
            .map(|r| {
                (
                    &r.outer[0].tag[..1],
                    r.holes.iter().map(|h| &h[0].tag[..1]).collect(),
                )
            })
            .collect();
        assert_eq!(names, [("a", vec![]), ("b", vec!["c"])]);
    }

    /// 鏡映しても、平面は右手系、円弧は反時計回りのまま。
    #[test]
    fn a_mirrored_profile_keeps_its_shape() {
        let arc = Segment {
            kind: SegmentKind::Arc,
            tag: "A".into(),
            points: vec![[0.0, 0.0], [5.0, 0.0], [0.0, 5.0]],
        };
        let outline = vec![
            arc,
            Segment::line("L1", [0.0, 5.0], [0.0, 0.0]),
            Segment::line("L2", [0.0, 0.0], [5.0, 0.0]),
        ];
        let plane = crate::geom::standard_plane("Front").unwrap();
        let loops = vec![outline];
        let mirrored = Profile { plane, loops }.placed(&Placement::reflect([0.0; 3], [1.0, 0.0, 0.0]));
        let arc = &mirrored.loops[0][0];
        let world: Vec<P3> = arc.points.iter().map(|&p| mirrored.plane.to_world(p)).collect();
        assert_eq!(world[0], [0.0; 3]);
        assert!(world.contains(&[-5.0, 0.0, 0.0]) && world.contains(&[0.0, 5.0, 0.0]));
        let [_, [su, sv], [eu, ev]] = arc.points[..] else {
            panic!()
        };
        assert!(arc.kind == SegmentKind::Arc && su * ev - sv * eu > 0.0);
    }
}
