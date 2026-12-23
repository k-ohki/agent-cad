//! 文字の輪郭（D105）: PC に入っているフォントから、スケッチの文字の形を作る。

use std::sync::OnceLock;

use fontdb::{Database, Family, Query, ID};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::curves2::{distance, P2};
use crate::error::{fail, Result};
use crate::sketch::{Align, Lettering};

/// 書体を指定しないときに使うもの（先にあるものから。日本語も書けるものを優先する）。
const USUAL: &[&str] = &[
    "Noto Sans JP",
    "Noto Sans CJK JP",
    "Yu Gothic",
    "Meiryo",
    "Hiragino Sans",
    "Hiragino Kaku Gothic ProN",
    "Arial",
    "Helvetica",
    "DejaVu Sans",
];

/// 1 行の長さの上限。長い文は輪郭が増えて、形の計算が終わらなくなる。
const MOST: usize = 200;

fn fonts() -> &'static Database {
    static FONTS: OnceLock<Database> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        db
    })
}

/// 使える書体の名前（名前の順）。
pub fn families() -> Vec<String> {
    let faces = fonts().faces().filter_map(|f| f.families.first());
    let mut names: Vec<String> = faces
        .map(|(name, _)| name.clone())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names.dedup();
    names
}

fn find(family: &str) -> Option<ID> {
    fonts().query(&Query {
        families: &[Family::Name(family)],
        ..Query::default()
    })
}

/// 文字の輪郭を作る。`font` が空なら、よくある書体の中から、全部の文字があるものを選ぶ。
pub fn letter(text: &str, font: &str, height: f64, angle: f64, align: Align) -> Result<Lettering> {
    if text.trim().is_empty() {
        fail!("文字を入力してください");
    }
    if text.chars().count() > MOST {
        fail!("文字が多すぎます（{MOST} 文字まで）");
    }
    if !(height.is_finite() && height > 0.0 && angle.is_finite()) {
        fail!("文字の高さは正の値にしてください");
    }
    let names: Vec<&str> = if font.is_empty() {
        USUAL.to_vec()
    } else {
        vec![font]
    };
    let mut lacking = None;
    for name in names {
        let Some(id) = find(name) else { continue };
        let drawn = fonts().with_face_data(id, |data, index| {
            let Ok(face) = Face::parse(data, index) else {
                fail!("書体 {name} が読めません");
            };
            Ok(
                match text
                    .chars()
                    .find(|&c| !c.is_control() && face.glyph_index(c).is_none())
                {
                    Some(missing) => Err(missing),
                    None => Ok(outline(&face, text, align)),
                },
            )
        });
        match drawn {
            Some(Ok(Ok(outline))) if outline.is_empty() => {
                fail!("書体 {name} に、この文字の輪郭がありません")
            }
            Some(Ok(Ok(outline))) => {
                return Ok(Lettering {
                    text: text.into(),
                    font: name.into(),
                    height,
                    angle,
                    align,
                    outline,
                })
            }
            Some(Ok(Err(missing))) => lacking = Some((name, missing)),
            Some(Err(e)) => return Err(e),
            None => {}
        }
    }
    match lacking {
        Some((name, c)) => fail!("書体 {name} に「{c}」がありません（別の書体を選んでください）"),
        None if font.is_empty() => fail!("使える書体が見つかりません（書体の名前を指定してください）"),
        None => fail!("書体 {font} がありません"),
    }
}

/// 高さ 1（大文字の高さ）の輪郭。
fn outline(face: &Face, text: &str, align: Align) -> Vec<Vec<Vec<P2>>> {
    let em = f64::from(face.units_per_em());
    let capital = face
        .glyph_index('H')
        .and_then(|g| face.glyph_bounding_box(g))
        .map_or(0.7 * em, |b| f64::from(b.y_max));
    let scale = 1.0 / capital.max(0.1 * em);
    let advance = |g: GlyphId| f64::from(face.glyph_hor_advance(g).unwrap_or(0));
    let line_height = 1.2 * em;
    let mut found = Vec::new();
    for (row, line) in text.lines().enumerate() {
        let glyphs: Vec<GlyphId> = line.chars().filter_map(|c| face.glyph_index(c)).collect();
        let width: f64 = glyphs.iter().map(|&g| advance(g)).sum();
        let mut x = match align {
            Align::Left => 0.0,
            Align::Center => -width / 2.0,
            Align::Right => -width,
        };
        for glyph in glyphs {
            let mut pen = Pen {
                shift: [x, -(row as f64) * line_height],
                scale,
                ..Pen::default()
            };
            face.outline_glyph(glyph, &mut pen);
            pen.close();
            found.append(&mut pen.loops);
            x += advance(glyph);
        }
    }
    found
}

/// フォントの輪郭を、線（2 点）と、なめらかにつながったベジェの列にして集める。
#[derive(Default)]
struct Pen {
    shift: P2,
    scale: f64,
    loops: Vec<Vec<Vec<P2>>>,
    current: Vec<Vec<P2>>,
    here: P2,
}

/// 隣の曲線と、向きの違いがこれ（rad）以下なら 1 本につなぐ。
const SMOOTH: f64 = 0.02;

impl Pen {
    fn place(&self, x: f32, y: f32) -> P2 {
        let on = |v: f32, k: usize| ((f64::from(v) + self.shift[k]) * self.scale * 1e6).round() / 1e6;
        [on(x, 0), on(y, 1)]
    }

    fn curve(&mut self, a: P2, b: P2, to: P2) {
        let from = std::mem::replace(&mut self.here, to);
        if [a, b, to].iter().all(|&p| distance(p, from) < 1e-6) {
            return;
        }
        let added = vec![from, a, b, to];
        match self.current.last_mut() {
            Some(last) if last.len() > 2 && smooth(last, &added) => last.extend(&added[1..]),
            _ => self.current.push(added),
        }
    }
}

/// 端での進行方向（制御点が端に重なっていれば、その次の点から）。
fn heading(points: impl Iterator<Item = P2> + Clone) -> P2 {
    let first = points.clone().next().unwrap_or_default();
    let mut points = points;
    let next = points.find(|&p| distance(p, first) > 1e-7).unwrap_or(first);
    [next[0] - first[0], next[1] - first[1]]
}

fn smooth(a: &[P2], b: &[P2]) -> bool {
    // 制御点が端に重なっている曲線は、つなぐと面が作れない
    let bare = |p: P2, q: P2| distance(p, q) < 1e-6;
    if bare(a[a.len() - 1], a[a.len() - 2]) || bare(b[0], b[1]) {
        return false;
    }
    let back = heading(a.iter().rev().copied());
    let (u, v) = ([-back[0], -back[1]], heading(b.iter().copied()));
    (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs() < SMOOTH
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.here = self.place(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.place(x, y);
        let from = std::mem::replace(&mut self.here, to);
        if distance(from, to) >= 1e-6 {
            self.current.push(vec![from, to]);
        }
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (from, middle, to) = (self.here, self.place(x1, y1), self.place(x, y));
        let toward = |end: P2| -> P2 { std::array::from_fn(|k| end[k] + (middle[k] - end[k]) * 2.0 / 3.0) };
        self.curve(toward(from), toward(to), to);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (self.place(x1, y1), self.place(x2, y2), self.place(x, y));
        self.curve(a, b, to);
    }

    fn close(&mut self) {
        let mut done = std::mem::take(&mut self.current);
        let (Some(first), Some(last)) = (done.first(), done.last()) else {
            return;
        };
        let start = first[0];
        if distance(last[last.len() - 1], start) >= 1e-6 {
            done.push(vec![last[last.len() - 1], start]);
        }
        // 始点が曲線の途中なら、最後の曲線からつなげる
        if done.len() > 1 {
            let (first, last) = (&done[0], &done[done.len() - 1]);
            if first.len() > 2 && last.len() > 2 && smooth(last, first) {
                let first = done.remove(0);
                if let Some(last) = done.last_mut() {
                    last.extend(&first[1..]);
                }
            }
        }
        // 面積の無い輪は捨てる
        let flat: Vec<P2> = done.iter().flatten().copied().collect();
        let twice: f64 = (0..flat.len())
            .map(|i| (flat[i], flat[(i + 1) % flat.len()]))
            .map(|(p, q)| p[0] * q[1] - p[1] * q[0])
            .sum();
        if twice.abs() > 1e-6 {
            self.loops.push(done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_become_closed_loops() {
        let Ok(found) = letter("ABo", "", 5.0, 0.0, Align::Left) else {
            return; // フォントの無い環境
        };
        // A: 外と穴、B: 外と穴 2 つ、o: 外と穴
        assert_eq!(found.outline.len(), 7);
        for l in &found.outline {
            for (a, b) in l.iter().zip(l.iter().cycle().skip(1)) {
                assert_eq!(a[a.len() - 1], b[0]);
                assert!(a.len() == 2 || a.len() % 3 == 1);
            }
        }
        let tops = found.outline[0].iter().flatten().map(|p| p[1]);
        assert!((tops.fold(0.0, f64::max) - 1.0).abs() < 0.05, "大文字の高さが 1");
        let centered = letter("ABo", "", 5.0, 0.0, Align::Center).unwrap();
        assert!(centered.outline[0][0][0][0] < 0.0);
        assert!(letter(" ", "", 5.0, 0.0, Align::Left).is_err());
        assert!(letter("A", "そんな書体は無い", 5.0, 0.0, Align::Left).is_err());
    }
}
