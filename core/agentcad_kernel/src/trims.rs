//! STEP のファイルに書かれていない、面の上（曲面の (u, v)）でのエッジの曲線を作る（D89）。
//!
//! 平面・円柱などは式で決まる。スプラインの曲面では、エッジを曲面に落として求める。

use solidcore::curve::curve::{Curve as KernelCurve, CurveKind};
use solidcore::geom::extent1d::Extent1d;
use solidcore::kernel::Kernel;
use solidcore::nurbs::b_spline_curve::BSplineCurve;
use solidcore::nurbs::b_spline_surface::BSplineSurface;
use solidcore::nurbs::crv_basic::Curve as NurbCurve;
use solidcore::nurbs::math::{CPoint, NOW};
use solidcore::surface::surface::p4::NoObject;
use solidcore::surface::surface::Surface as KernelSurface;
use solidcore_ops::pcurve::{self, EdgeUse, TrimFace, Trims};
use solidcore_record::brep::{Curve, Curve2, Surface};

pub struct FaceTrims;

impl Trims for FaceTrims {
    fn trims(&self, face: &TrimFace<'_>) -> Result<Vec<Vec<Curve2>>, String> {
        let surface = face.nurbs.unwrap_or(face.surface);
        let uses: Vec<Vec<EdgeUse>> = face
            .loops
            .iter()
            .map(|uses| {
                uses.iter()
                    .map(|u| {
                        let edge = &face.edges[u.edge as usize];
                        EdgeUse {
                            edge: u.edge,
                            curve: edge.nurbs.unwrap_or(edge.curve),
                            interval: edge.interval,
                            forward: u.forward,
                            tolerance: edge.tolerance,
                            given: u.pcurve.as_ref(),
                        }
                    })
                    .collect()
            })
            .collect();
        if let Ok(all) = pcurve::pcurves_within(surface, &uses, face.tolerance, Some(face.domain)) {
            return Ok(all);
        }
        // まとめて決まらない面は、1 本ずつ作る
        let one = |u: &EdgeUse| {
            u.given
                .cloned()
                .or_else(|| pcurve::folded_pcurve(face.surface, face.nurbs, u.curve, u.interval))
                .map_or_else(|| dropped(surface, u, face.tolerance.max(u.tolerance)), Ok)
        };
        uses.iter().map(|l| l.iter().map(one).collect()).collect()
    }
}

/// エッジをスプラインの曲面に落とした、(u, v) の曲線。
fn dropped(surface: &Surface, edge: &EdgeUse, tolerance: f64) -> Result<Curve2, String> {
    let kernel = Kernel::default();
    let surface = kernel_surface(surface)?;
    let curve = kernel_curve(edge.curve)?;
    let domain = surface
        .natural_uv_domain_with_nurb(&kernel)
        .map_err(|e| format!("曲面の範囲: {e}"))?;
    let whole = Extent1d::from_min_max(edge.interval[0], edge.interval[1]);
    let found = surface
        .drop_and_trim_curve::<NoObject>(&kernel, &domain, &curve, &whole, tolerance, true, false, None)
        .map_err(|e| format!("エッジを曲面に落とせません: {e}"))?;
    let pieces = found
        .uv_curves
        .iter()
        .map(spline2)
        .collect::<Result<Vec<_>, _>>()?;
    let period = [domain.max.x - domain.min.x, domain.max.y - domain.min.y];
    joined(pieces, period)
}

/// (u, v) の曲線 1 本。節点はエッジのパラメータ。
struct Spline2 {
    knots: Vec<f64>,
    points: Vec<[f64; 2]>,
}

impl Spline2 {
    fn degree(&self) -> usize {
        self.knots.len() - self.points.len() - 1
    }

    /// 折れ線なら、同じ形の 3 次にする（ほかの区間とつなぐため）。
    fn cubic(self) -> Spline2 {
        if self.degree() != 1 {
            return self;
        }
        let mut cubic = Spline2 {
            knots: vec![self.knots[1]; 4],
            points: vec![self.points[0]],
        };
        for (i, ends) in self.points.windows(2).enumerate() {
            let between = |t: f64| [0, 1].map(|k| ends[0][k] + t * (ends[1][k] - ends[0][k]));
            cubic
                .points
                .extend([between(1.0 / 3.0), between(2.0 / 3.0), ends[1]]);
            cubic.knots.extend([self.knots[i + 2]; 3]);
        }
        cubic.knots.push(self.knots[self.knots.len() - 1]);
        cubic
    }
}

fn spline2(uv: &KernelCurve) -> Result<Spline2, String> {
    let CurveKind::BSpline(spline) = uv.kind() else {
        return Err("曲面に落としたエッジがスプラインではありません".into());
    };
    let form = spline.canonical().map_err(|e| e.to_string())?;
    let knots = form
        .knots
        .iter()
        .zip(form.knot_multiplicities.iter())
        .flat_map(|(&knot, &times)| std::iter::repeat_n(knot, times))
        .collect::<Vec<_>>();
    let points: Vec<_> = form.control_points.iter().map(|p| [p.x, p.y]).collect();
    if points.is_empty() || knots.len() < points.len() + 2 {
        return Err("曲面に落としたエッジの節点の数が合いません".into());
    }
    Ok(Spline2 { knots, points })
}

/// カーネルはエッジを細かい区間に分けて落とすことがある。端がつながっていれば 1 本にする。
/// 閉じた曲面の継ぎ目をまたぐところは、1 周分（`period`）ずらして続ける。
fn joined(mut pieces: Vec<Spline2>, period: [f64; 2]) -> Result<Curve2, String> {
    if pieces.len() > 1 {
        pieces = pieces.into_iter().map(Spline2::cubic).collect();
    }
    pieces.sort_by(|a, b| a.knots[0].total_cmp(&b.knots[0]));
    let mut pieces = pieces.into_iter();
    let mut whole = pieces.next().ok_or("エッジを曲面に落とせません")?;
    for mut next in pieces {
        let degree = whole.degree();
        let end = whole.points[whole.points.len() - 1];
        for k in 0..2 {
            let turns = ((end[k] - next.points[0][k]) / period[k]).round();
            if turns != 0.0 && turns.is_finite() {
                next.points.iter_mut().for_each(|p| p[k] += turns * period[k]);
            }
        }
        let start = next.points[0];
        let (at, from) = (whole.knots[whole.knots.len() - 1], next.knots[0]);
        // 区間ごとの近似の誤差だけ離れていることがある
        let apart = (0..2).any(|k| (end[k] - start[k]).abs() > 1e-4 * period[k].abs());
        if next.degree() != degree || apart || (at - from).abs() > 1e-9 * at.abs().max(1.0) {
            return Err(format!(
                "エッジが曲面の継ぎ目で分かれます（{end:?} と {start:?}、次数 {degree} と {}、節点 {at} と {from}）", next.degree()
            ));
        }
        whole.knots.pop(); // つなぎ目の節点は次数の回数だけ重ねる
        whole.knots.extend(&next.knots[degree + 1..]);
        whole.points.extend(&next.points[1..]);
    }
    Ok(Curve2::Spline {
        knots: whole.knots,
        points: whole.points,
    })
}

fn plain(p: &[f64; 3]) -> CPoint {
    CPoint::new(p[0], p[1], p[2], NOW)
}

/// 重み付きの点（(wx, wy, wz, w)）。カーネルの持ち方と同じ。
fn weighted(p: &[f64; 4]) -> CPoint {
    CPoint::new(p[0], p[1], p[2], p[3])
}

fn kernel_surface(surface: &Surface) -> Result<KernelSurface, String> {
    let (u_knots, v_knots, net): (_, _, Vec<Vec<CPoint>>) = match surface {
        Surface::Spline {
            u_knots,
            v_knots,
            points,
        } => {
            let net = points.iter().map(|row| row.iter().map(plain).collect());
            (u_knots, v_knots, net.collect())
        }
        Surface::RationalSpline {
            u_knots,
            v_knots,
            homogeneous,
        } => {
            let net = homogeneous.iter().map(|row| row.iter().map(weighted).collect());
            (u_knots, v_knots, net.collect())
        }
        _ => return Err("この曲面の上のエッジには対応していません".into()),
    };
    let (rows, columns) = (net.len(), net.first().map_or(0, Vec::len));
    let degree = |knots: &[f64], count: usize| {
        (count > 0 && knots.len() > count + 1)
            .then(|| knots.len() - count - 1)
            .ok_or("曲面の節点の数が合いません")
    };
    let spline = BSplineSurface::from_data(
        rows.saturating_sub(1),
        columns.saturating_sub(1),
        degree(u_knots, rows)?,
        degree(v_knots, columns)?,
        u_knots.len() - 1,
        v_knots.len() - 1,
        &net,
        u_knots,
        v_knots,
    );
    Ok(KernelSurface::from(spline.map_err(|e| format!("曲面: {e}"))?))
}

fn kernel_curve(curve: &Curve) -> Result<KernelCurve, String> {
    let (knots, points): (Vec<f64>, Vec<CPoint>) = match curve {
        Curve::Spline { knots, points } => (knots.clone(), points.iter().map(plain).collect()),
        Curve::RationalSpline { knots, homogeneous } => {
            (knots.clone(), homogeneous.iter().map(weighted).collect())
        }
        Curve::Line { start, end } => (vec![0.0, 0.0, 1.0, 1.0], vec![plain(start), plain(end)]),
        _ => return Err("この種類のエッジを曲面に落とすことはできません".into()),
    };
    if knots.len() < points.len() + 2 {
        return Err("エッジの節点の数が合いません".into());
    }
    let degree = knots.len() - points.len() - 1;
    let spline = NurbCurve::new(points, degree, knots).map_err(|e| format!("エッジ: {e}"))?;
    Ok(KernelCurve::from(BSplineCurve::from_nurb(spline, 3, false)))
}
