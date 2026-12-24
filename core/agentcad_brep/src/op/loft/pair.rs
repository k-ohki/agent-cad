//! 段 2: 断面どうしの対応。どの断面も、同じ数の要素の、同じ所から始まる輪にする。

use super::Section;
use crate::error::{Error, Result};
use crate::geom::section::{Loop, Segment};
use crate::geom::Chain;
use crate::math::*;

/// 断面どうしの対応を付ける。
///
/// - 角のある輪どうし: 角の多いほうの断面にそろえる。角を順番どおりに結び、余った角の所では、相手の辺を割る（[`match_up`]）
/// - 角の無い輪（円・閉じたスプライン）: 相手に角があれば、角と同じ向きの所で分ける。どれにも角が無ければ、始まりを、
///   1 つ前の輪の始まりと同じ向きの所へ移す（いちばん近い所にすると、大きさの違う楕円どうしの間で面がねじれる）
pub fn pair_up(sections: &mut [Section]) -> Result<()> {
    let most = sections.iter().map(|s| s.outline.len()).max().unwrap_or(0);
    if most == 1 {
        for k in 1..sections.len() {
            let start = seen(&sections[k - 1])[0];
            let own = &mut sections[k];
            let t = toward(&own.outline[0], center(&own.outline), start).ok_or(HIDDEN)?;
            own.outline = vec![turned(&own.outline[0], t)];
        }
        return Ok(());
    }
    // 角のいちばん多い断面から、前と後ろへ順にそろえる
    let first = sections.iter().position(|s| s.outline.len() == most).unwrap_or(0);
    let order = (first + 1..sections.len()).map(|k| (k - 1, k));
    for (known, k) in order.chain((0..first).rev().map(|k| (k + 1, k))) {
        let corners = seen(&sections[known]);
        let lengths: Vec<f64> = sections[known].outline.iter().map(Segment::length).collect();
        let own = &mut sections[k];
        if own.outline.len() == 1 {
            divide(own, &corners)?;
        }
        match_up(&lengths, &corners, own);
    }
    Ok(())
}

/// `own` の角を、相手の角 `corners` と順番どおりに結び、相手と同じ数の要素にする。
///
/// 結び方は、離れの 2 乗の合計がいちばん小さくなるもの。結ばれずに余った相手の角の所では、`own` の辺を、相手の角の前後の長さ
/// （`lengths`）と同じ割合で割る。
fn match_up(lengths: &[f64], corners: &[P2], own: &mut Section) {
    let (n, m) = (corners.len(), own.outline.len());
    let (spare, mine) = (n - m, seen(own));
    let gap = |i: usize, k: usize| distance2(corners[k % n], mine[i]).powi(2);
    // own の i 番の角が、相手の first + i + e 番と結ばれる。e は 0 から余りの数まで、減らずに進む
    let matched = |first: usize| -> (f64, Vec<usize>) {
        let mut sums = vec![f64::INFINITY; spare + 1];
        sums[0] = gap(0, first);
        let mut from: Vec<Vec<usize>> = Vec::with_capacity(m);
        for i in 1..m {
            let mut best = 0;
            let mut row = Vec::with_capacity(spare + 1);
            let mut next = Vec::with_capacity(spare + 1);
            for e in 0..=spare {
                if sums[e] < sums[best] {
                    best = e;
                }
                row.push(best);
                next.push(sums[best] + gap(i, first + i + e));
            }
            sums = next;
            from.push(row);
        }
        let mut e = (0..=spare)
            .min_by(|&a, &b| sums[a].total_cmp(&sums[b]))
            .unwrap_or(0);
        let sum = sums[e];
        let mut at = vec![e];
        for row in from.iter().rev() {
            e = row[e];
            at.push(e);
        }
        at.reverse();
        (sum, at)
    };
    // 同じ近さなら、own を回す数の少ないほう
    let all = (0..n)
        .map(|turn| (n - turn) % n)
        .map(|first| (first, matched(first)));
    let Some((first, (_, extra))) = all.min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)) else {
        return;
    };
    let mut outline = Vec::with_capacity(n);
    let mut from = Vec::with_capacity(n);
    for i in 0..m {
        let last = extra.get(i + 1).copied().unwrap_or(spare);
        let across: Vec<f64> = (extra[i]..=last).map(|e| lengths[(first + i + e) % n]).collect();
        let whole: f64 = across.iter().sum();
        let (mut done, mut t) = (0.0, 0.0);
        for (k, width) in across.iter().enumerate() {
            done += width / whole;
            let to = if k == last - extra[i] {
                1.0
            } else {
                own.outline[i].share(done)
            };
            outline.push(match across.len() {
                1 => own.outline[i].clone(),
                _ => own.outline[i].part(t, to),
            });
            from.push(own.from[i]);
            t = to;
        }
    }
    outline.rotate_right(first);
    from.rotate_right(first);
    (own.outline, own.from) = (outline, from);
}

/// 要素の始まりの、断面の真ん中から見た位置。
fn seen(section: &Section) -> Vec<P2> {
    let middle = center(&section.outline);
    let start = |s: &Segment| sub2(s.point(0.0), middle);
    section.outline.iter().map(start).collect()
}

/// 1 周する要素の上で、`to` にいちばん近い所（0〜1）。
fn nearest(ring: &Segment, to: P2) -> f64 {
    match ring {
        &Segment::Arc {
            center, start, sweep, ..
        } => {
            let d = sub2(to, center);
            ((d[1].atan2(d[0]) - start) / sweep).rem_euclid(1.0)
        }
        Segment::Spline(chain) => chain.parameter(to) / chain.span(),
        Segment::Line { .. } => 0.0,
    }
}

/// 始まりを t の所へ移した、1 周する要素。
fn turned(ring: &Segment, t: f64) -> Segment {
    match ring {
        &Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => Segment::Arc {
            center,
            radius,
            start: start + sweep * t,
            sweep,
        },
        Segment::Spline(chain)
            if t * chain.length() > TOLERANCE && (1.0 - t) * chain.length() > TOLERANCE =>
        {
            let at = t * chain.span();
            let mut points = chain.part(at, chain.span()).points().to_vec();
            points.extend(&chain.part(0.0, at).points()[1..]);
            // 移した始まりと終わりを、ぴったり同じ点にする
            points[0] = points[points.len() - 1];
            Segment::Spline(Chain::new(points))
        }
        _ => ring.clone(),
    }
}

const HIDDEN: Error = Error::Unsupported("真ん中から見通せない断面のロフト");

/// 1 周する要素の上で、`middle` から見て `d` の向きにある所（0〜1）。
fn toward(ring: &Segment, middle: P2, d: P2) -> Option<f64> {
    const STEPS: usize = 256;
    let side = |t: f64| cross2(d, sub2(ring.point(t), middle));
    let ahead = |t: f64| dot2(d, sub2(ring.point(t), middle)) > 0.0;
    let step = |k: usize| k as f64 / STEPS as f64;
    // 終わりは始まりと同じ点なので、同じ値を使う。別々に計算すると、丸めで符号が食い違い、始まりにある所を見落とす
    let next = |k: usize| side(step((k + 1) % STEPS));
    let k = (0..STEPS).find(|&k| side(step(k)) <= 0.0 && next(k) > 0.0 && ahead(step(k)))?;
    Some(bisect(side, step(k), step(k + 1), true))
}

/// 1 周する輪を、真ん中から見て `corners` と同じ向きの所で分ける。
fn divide(section: &mut Section, corners: &[P2]) -> Result<()> {
    let ring = section.outline[0].clone();
    let middle = center(&section.outline);
    let stops: Option<Vec<f64>> = corners.iter().map(|&c| toward(&ring, middle, c)).collect();
    let stops = stops.ok_or(HIDDEN)?;
    let n = stops.len();
    let part = |i: usize| -> Result<Segment> {
        let width = (stops[(i + 1) % n] - stops[i]).rem_euclid(1.0);
        if width < 1e-6 {
            return Err(Error::Unsupported("角の近すぎる断面のロフト"));
        }
        Ok(match turned(&ring, stops[i]) {
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => Segment::Arc {
                center,
                radius,
                start,
                sweep: sweep * width,
            },
            Segment::Spline(chain) => {
                // 分けた所からの割合は、始まりを移したあとの列で測り直す
                let end = nearest(&Segment::Spline(chain.clone()), ring.point(stops[(i + 1) % n]));
                Segment::Spline(chain.part(0.0, end * chain.span()))
            }
            line => line,
        })
    };
    let outline: Vec<Segment> = (0..n).map(part).collect::<Result<_>>()?;
    section.outline = outline;
    section.from = vec![section.from[0]; n];
    Ok(())
}

/// 輪の真ん中（長さで重みを付けた平均）。
pub fn center(outline: &Loop) -> P2 {
    const PARTS: usize = 32;
    let on = |s: &Segment| -> Vec<P2> { (0..=PARTS).map(|k| s.point(k as f64 / PARTS as f64)).collect() };
    let (mut sum, mut length) = ([0.0; 2], 0.0);
    for w in outline
        .iter()
        .map(on)
        .flat_map(|p| p.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>())
    {
        let d = distance2(w[0], w[1]);
        sum = along2(along2(sum, w[0], d / 2.0), w[1], d / 2.0);
        length += d;
    }
    sum.map(|v| v / length)
}
