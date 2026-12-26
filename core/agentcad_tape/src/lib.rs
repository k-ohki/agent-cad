//! プーリーに掛けたテープ（D168）。リールからリールへ送る薄いテープの、経路の計算と形づくり。
//!
//! 本体（CAD データ・画面）を知らない。軸・半径・幅を受け取り、三角形と、長さや巻き付き角を返す。使い方は README.md。

pub mod path;
pub mod run;
mod strip;
pub mod vec3;

use std::f64::consts::PI;

use path::taut;
use strip::{add_roll, Strip};
use vec3::V3;

/// テープを掛ける円筒。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulley {
    /// 軸の上の、幅の中央の点。
    pub center: V3,
    pub axis: V3,
    pub radius: f64,
    /// 円筒の幅。
    pub width: f64,
}

/// テープの通り道の 1 か所。最初と最後はリール。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub pulley: Pulley,
    /// 回る向き（軸のまわりに +1 / -1）。
    pub side: f64,
    /// 余分に巻く回数（らせん）。リールでは使わない。
    pub turns: u32,
    /// 手前で裏返す（90° ひねるなら、逆の向きにひねる）。
    pub flip: bool,
    /// リールに巻いてある長さ（mm）。間のプーリーでは使わない。
    pub wound: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<V3>,
    pub triangles: Vec<[usize; 3]>,
}

/// 通り道の 1 か所での、テープの様子（角度はすべて度）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passed {
    /// 巻き付き角。リールでは 0。
    pub wrap: f64,
    /// 軸に垂直な向きからの傾き。
    pub lean: f64,
    /// 幅の中央からのずれ（触れ始める所・離れる所）。
    pub offset: [f64; 2],
    /// 手前の直線でのひねり。
    pub twist: f64,
    /// テープの外側の半径（リールなら巻き径の半分）。
    pub radius: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tape {
    pub mesh: Mesh,
    /// テープの両側の線（厚さの中央）。
    pub rails: [Vec<V3>; 2],
    /// リールの間の長さ（中心線）。
    pub length: f64,
    pub stops: Vec<Passed>,
    /// 形はできたが、確かめたほうがよいこと。
    pub notes: Vec<String>,
}

/// 半径 `core` の芯に、厚さ `thickness` のテープを `length` だけ巻いた外側の半径。1 巻きより短くても、1 枚の厚さはある。
pub fn roll_radius(core: f64, thickness: f64, length: f64) -> f64 {
    (core * core + length * thickness / PI)
        .sqrt()
        .max(core + thickness)
}

/// テープを掛ける。掛からない形は、理由を返す。
pub fn thread(stops: &[Stop], width: f64, thickness: f64) -> Result<Tape, String> {
    lay(stops, width, thickness).map(|(tape, _)| tape)
}

fn lay(stops: &[Stop], width: f64, thickness: f64) -> Result<(Tape, Strip), String> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if stops.len() < 2 {
        return Err("円筒の面を 2 つ以上選んでください（最初と最後がリール）".into());
    }
    if !positive(width) || !positive(thickness) || thickness > width {
        return Err("テープの幅と厚さは、0 より大きい数にしてください（厚さは幅以下）".into());
    }
    if stops
        .iter()
        .any(|s| !positive(s.pulley.radius) || !(s.wound.is_finite() && s.wound >= 0.0))
    {
        return Err("プーリーの半径か、リールに巻いた長さが正しくありません".into());
    }
    let last = stops.len() - 1;
    let is_reel = |i: usize| i == 0 || i == last;
    let outer = |i: usize| match is_reel(i) {
        true => roll_radius(stops[i].pulley.radius, thickness, stops[i].wound),
        false => stops[i].pulley.radius + thickness,
    };
    let radii: Vec<f64> = (0..=last).map(|i| outer(i) - thickness / 2.0).collect();
    let mut contacts = taut(stops, &radii)?;
    let solved = contacts.clone();
    // 斜めに離れるリールでは、離れる線がテープの幅に対して斜めになる。その分だけ、巻いた所から始める
    for i in [0, last] {
        let c = &mut contacts[i];
        c.wrap = width * c.lean.sin().abs() / c.radius;
        if i == 0 {
            c.start[0] -= c.side * c.wrap;
            c.start[1] -= c.radius * c.wrap * c.lean.tan();
        }
    }
    let flips: Vec<bool> = stops.iter().map(|s| s.flip).collect();
    let strip = Strip::new(contacts.clone(), &flips, width, thickness)?;
    let mut mesh = strip.mesh();
    for i in [0, last] {
        add_roll(&mut mesh, &solved[i], stops[i].pulley.radius, outer(i), width);
    }
    let twists = strip.twists();
    let passed = solved.iter().enumerate().map(|(i, c)| Passed {
        wrap: c.wrap.to_degrees(),
        lean: c.lean.to_degrees(),
        offset: [c.start[1], c.end()[1]],
        twist: twists[i].to_degrees(),
        radius: outer(i),
    });
    let passed: Vec<Passed> = passed.collect();
    let tape = Tape {
        mesh,
        rails: strip.rails(),
        length: strip.length() - contacts[0].length() - contacts[last].length(),
        notes: notes(stops, &solved, width),
        stops: passed,
    };
    Ok((tape, strip))
}

/// 回る向きの決まっていない所（`free`）を決めて掛ける。掛からない形なら、初めの案の理由を返す。
///
/// 間のプーリーは、線が押す側（[`path::sides`]）。前後の線がほぼまっすぐで決められない所と、おすすめでは掛からない両端は、
/// 両方を試して、気になる点（[`Tape::notes`]）が少なく、端を変えずに済み、短いものを選ぶ。
pub fn thread_choosing(
    stops: &mut [Stop],
    free: &[bool],
    width: f64,
    thickness: f64,
) -> Result<Tape, String> {
    /// 両方を試すプーリーの数の上限。
    const MOST: usize = 5;
    /// 小さいほどよい: 気になる点の数、おすすめから変えた両端の数、長さ。
    type Rank = (usize, usize, f64);
    let pulleys: Vec<Pulley> = stops.iter().map(|s| s.pulley).collect();
    let (guess, sure) = path::sides(&pulleys);
    for (i, s) in stops.iter_mut().enumerate().filter(|(i, _)| free[*i]) {
        s.side = guess[i];
    }
    let last = stops.len().saturating_sub(1);
    let is_end = |i: usize| i == 0 || i == last;
    let ends = [0, last].into_iter().filter(|&i| i < stops.len() && free[i]);
    let unsure = (1..last).filter(|&i| free[i] && !sure[i]).take(MOST);
    let tried: Vec<usize> = ends.chain(unsure).collect();
    let mut first = None;
    let mut best: Option<(Rank, Vec<f64>, Tape)> = None;
    for bits in 0..1usize << tried.len() {
        let mut now = stops.to_vec();
        let turned: Vec<usize> = (0..tried.len())
            .filter(|k| bits >> k & 1 == 1)
            .map(|k| tried[k])
            .collect();
        turned.iter().for_each(|&i| now[i].side *= -1.0);
        match thread(&now, width, thickness) {
            Ok(tape) => {
                let ends = turned.iter().filter(|&&i| is_end(i)).count();
                let rank = (tape.notes.len(), ends, tape.length);
                if best.as_ref().is_none_or(|(before, ..)| rank < *before) {
                    best = Some((rank, now.iter().map(|s| s.side).collect(), tape));
                }
            }
            Err(e) => first = first.or(Some(e)),
        }
    }
    match best {
        Some((_, sides, tape)) => {
            stops.iter_mut().zip(sides).for_each(|(s, side)| s.side = side);
            Ok(tape)
        }
        None => Err(first.unwrap_or_default()),
    }
}

fn notes(stops: &[Stop], contacts: &[path::Contact], width: f64) -> Vec<String> {
    let mut out = Vec::new();
    for (i, (s, c)) in stops.iter().zip(contacts).enumerate() {
        let far = c.start[1].abs().max(c.end()[1].abs());
        let over = far + width / 2.0 * c.lean.cos() - s.pulley.width / 2.0;
        if over > 1e-6 {
            out.push(format!(
                "{} 番目: テープがプーリーの幅から {over:.1} mm はみ出します",
                i + 1
            ));
        }
        let pitch = 2.0 * PI * c.radius * c.lean.sin().abs();
        if c.wrap > 2.0 * PI - 1e-6 && pitch < width {
            out.push(format!(
                "{} 番目: らせんの 1 周の進みが {pitch:.1} mm で、幅より小さいので、テープどうしが重なります",
                i + 1
            ));
        }
    }
    out
}
