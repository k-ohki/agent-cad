//! 穴のある多角形を三角形に分ける（耳刈り法）。

use crate::math::*;

fn turn(a: P2, b: P2, c: P2) -> f64 {
    cross2(sub2(b, a), sub2(c, a))
}

/// `loops` は点の番号の輪で、先頭が外形（反時計回り）、残りが穴（時計回り）。分けられなければ `None`。
pub fn triangulate(points: &[P2], loops: &[Vec<usize>]) -> Option<Vec<[usize; 3]>> {
    let (outer, holes) = loops.split_first()?;
    let mut ring = outer.clone();
    let rightmost = |hole: &Vec<usize>| {
        let at = (0..hole.len()).max_by(|&i, &j| points[hole[i]][0].total_cmp(&points[hole[j]][0]));
        at.map(|i| [&hole[i..], &hole[..i]].concat())
    };
    // 右にある穴から順に、外形へ橋でつなぐ。残りの穴が橋の邪魔をしない
    let mut holes: Vec<Vec<usize>> = holes.iter().map(rightmost).collect::<Option<_>>()?;
    holes.sort_by(|a, b| points[b[0]][0].total_cmp(&points[a[0]][0]));
    for hole in holes {
        let at = bridge(points, &ring, points[hole[0]])?;
        // … 橋の端 → 穴を 1 周 → 穴の始まり → 橋の端 …
        let joined = [&ring[..=at], &hole[..], &hole[..1], &ring[at..]].concat();
        ring = joined;
    }
    clip_ears(points, ring)
}

/// 穴の右端の点 m から見える、輪の頂点（輪の中の位置）。
fn bridge(points: &[P2], ring: &[usize], m: P2) -> Option<usize> {
    let n = ring.len();
    let at = |i: usize| points[ring[i % n]];
    // m から右へ進んで最初に当たる辺。輪の内側を左に見る、上向きの辺だけ
    let mut hit: Option<(f64, usize)> = None;
    for i in 0..n {
        let (a, b) = (at(i), at(i + 1));
        if a[1] <= m[1] && m[1] <= b[1] && a[1] < b[1] {
            let x = a[0] + (m[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x >= m[0] && hit.is_none_or(|(best, _)| x < best) {
                hit = Some((x, i));
            }
        }
    }
    let (x, i) = hit?;
    let end = if at(i)[0] > at(i + 1)[0] { i } else { (i + 1) % n };
    let (p, q) = (at(end), [x, m[1]]);
    // 三角形 m-q-p の中に輪の角が入り込んでいれば、p は隠れている。m から見ていちばん水平に近い角を選ぶ
    let (a, b, c) = if p[1] < m[1] { (m, p, q) } else { (m, q, p) };
    let inside = |r: P2| turn(a, b, r) >= 0.0 && turn(b, c, r) >= 0.0 && turn(c, a, r) >= 0.0;
    let open = |k: usize| {
        // 同じ点が橋で 2 回現れるので、m の側に開いているほうを選ぶ
        let (before, r, after) = (at(k + n - 1), at(k), at(k + 1));
        match turn(before, r, after) >= 0.0 {
            true => turn(before, r, m) >= 0.0 && turn(r, after, m) >= 0.0,
            false => turn(before, r, m) >= 0.0 || turn(r, after, m) >= 0.0,
        }
    };
    let slope = |r: P2| ((r[1] - m[1]).abs() / (r[0] - m[0]).max(1e-300), distance2(r, m));
    (0..n)
        .filter(|&k| at(k) == p || (at(k)[0] > m[0] && inside(at(k))))
        .filter(|&k| open(k))
        .min_by(|&j, &k| {
            let ((s, d), (t, e)) = (slope(at(j)), slope(at(k)));
            s.total_cmp(&t).then(d.total_cmp(&e))
        })
        .or(Some(end))
}

/// 出っ張った角のうち、ほかの角を含まない三角形（耳）を順に切り落とす。縁が自分と交差していて、裏返った三角形が要るなら `None`。
fn clip_ears(points: &[P2], mut ring: Vec<usize>) -> Option<Vec<[usize; 3]>> {
    // 面積（の 2 倍）が、丸めの誤差で説明できるほど 0 に近いか
    let is_flat = |t: [usize; 3]| {
        let [a, b, c] = t.map(|i| points[i]);
        let longest = distance2(a, b).max(distance2(b, c)).max(distance2(c, a));
        turn(a, b, c).abs() <= TOLERANCE * longest
    };
    let mut out = Vec::with_capacity(ring.len());
    let mut k = 0;
    while ring.len() > 3 {
        let n = ring.len();
        let corner = |k: usize| [ring[(k + n - 1) % n], ring[k % n], ring[(k + 1) % n]];
        let area = |k: usize| {
            let [a, b, c] = corner(k).map(|i| points[i]);
            turn(a, b, c)
        };
        let is_ear = |k: usize, margin: f64| {
            let t = corner(k);
            let [a, b, c] = t.map(|i| points[i]);
            let covers =
                |p: P2| turn(a, b, p) >= margin && turn(b, c, p) >= margin && turn(c, a, p) >= margin;
            let blocks = |j: usize| area(j) <= 0.0 && !t.contains(&ring[j]) && covers(points[ring[j]]);
            area(k) > 0.0 && !(0..n).any(blocks)
        };
        // 前に切った所の両隣から探す（同じ角を調べ直さない）。どちらも切れるなら、切り口の短いほう。
        // 片側だけを選び続けると、1 点に細長い三角形が集まる
        let cut = |k: usize| {
            let [a, _, c] = corner(k).map(|i| points[i]);
            distance2(a, c)
        };
        let first = [k % n, (k + n - 1) % n];
        let first = if cut(first[0]) <= cut(first[1]) {
            first
        } else {
            [first[1], first[0]]
        };
        let order = |i: usize| if i < 2 { first[i] } else { (k + i - 1) % n };
        let from = |test: &dyn Fn(usize) -> bool| (0..n).map(order).find(|&i| test(i));
        // 縁に触れるだけの角は許す → それも無ければ、まっすぐな角（面積 0）を落とす
        let found = from(&|i| is_ear(i, 0.0))
            .or_else(|| from(&|i| is_ear(i, f64::MIN_POSITIVE)))
            .or_else(|| (0..n).find(|&i| is_flat(corner(i))))?;
        out.push(corner(found));
        ring.remove(found);
        k = found;
    }
    if let [a, b, c] = ring[..] {
        if turn(points[a], points[b], points[c]) < 0.0 && !is_flat([a, b, c]) {
            return None;
        }
        out.push([a, b, c]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 高さのそろった細長い穴が並ぶ板。先の橋に使った角が輪に 2 回現れ、次の穴からは片方だけが見える。
    #[test]
    fn holes_in_a_row_are_joined_through_the_open_side() {
        let mut points = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]];
        let mut loops = vec![vec![0, 1, 2, 3]];
        let mut hole = |[x, y]: P2, [w, h]: P2| {
            let n = points.len();
            points.extend([[x + w, y], [x, y], [x, y + h], [x + w, y + h]]);
            loops.push((n..n + 4).collect());
        };
        for k in 0..6 {
            let x = 10.0 + 14.0 * f64::from(k);
            hole([x, 5.0], [1.0, 50.0]);
            hole([x + 5.0, 8.0], [4.0, 2.0]);
        }
        let area = |[a, b, c]: [usize; 3]| turn(points[a], points[b], points[c]) / 2.0;
        let triangles = triangulate(&points, &loops).unwrap();
        assert!(triangles.iter().all(|&t| area(t) >= 0.0));
        let total: f64 = triangles.into_iter().map(area).sum();
        assert!((total - (6000.0 - 6.0 * 58.0)).abs() < 1e-9, "{total}");
    }
}
