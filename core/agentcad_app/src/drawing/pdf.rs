//! PDF の書き出し（D60）。PDF 1.4 を直接書く。1 ページ = 用紙、座標は mm（実寸で印刷できる）。
//!
//! 文字: 半角は Helvetica（標準フォント）、全角は埋め込まない日本語フォント（HeiseiKakuGo-W5 / UniJIS-UTF16-H。表示する側が
//! 持っている日本語フォントで代わりに描かれる）。

use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::render::{Align, Item, Layer};
use super::{plus, short};
use crate::curves2::P2;

const MM: f64 = 72.0 / 25.4;
/// Helvetica の大文字の高さ / フォントサイズ。
const CAP: f64 = 0.718;

/// 線の太さ（mm）と破線。
fn style(layer: Layer) -> (f64, &'static [f64]) {
    match layer {
        Layer::Frame | Layer::Section => (0.5, &[]),
        Layer::Title | Layer::Dim => (0.18, &[]),
        Layer::Visible => (0.35, &[]),
        Layer::Hidden => (0.18, &[2.0, 1.0]),
        Layer::Hatch => (0.1, &[]),
        Layer::Center => (0.13, &[8.0, 1.5, 1.5, 1.5]),
        Layer::Thin => (0.18, &[]),
        Layer::Phantom => (0.18, &[8.0, 1.5, 1.5, 1.5, 1.5, 1.5]),
    }
}

/// Helvetica の文字の幅（em の 1/1000）。
fn width(c: char) -> f64 {
    match c {
        ' ' | '.' | ',' | ':' | '/' => 278.0,
        '-' | '(' | ')' => 333.0,
        'Ø' => 778.0,
        '°' => 400.0,
        '_' => 556.0,
        c if c.is_numeric() => 556.0,
        c if c.is_uppercase() => 690.0,
        _ => 520.0,
    }
}

fn is_wide(c: char) -> bool {
    c > '\u{FF}'
}

fn n(v: f64) -> String {
    short(v, 3)
}

fn utf16_hex(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{u:04X}")).collect()
}

/// 半角の文字列を、cp1252 の文字リテラルの中身にする。
fn latin(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in s.chars() {
        match c {
            '\\' | '(' | ')' => out.extend([b'\\', c as u8]),
            '\u{80}'..='\u{9F}' => out.push(b'?'),
            c => out.push(c as u8),
        }
    }
    out
}

/// 文字列の幅（mm）。`h` は大文字の高さ。
pub(super) fn length(s: &str, h: f64) -> f64 {
    let wide = |c: char| if is_wide(c) { 1000.0 } else { width(c) };
    s.chars().map(wide).sum::<f64>() * h / CAP / 1000.0
}

fn text(out: &mut Vec<u8>, p: P2, h: f64, s: &str, align: Align, angle: f64) {
    let size = h / CAP;
    let mut x = match align {
        Align::Left => 0.0,
        Align::Center => -length(s, h) / 2.0,
        Align::Right => -length(s, h),
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let turn = [cos, sin, -sin, cos, p[0], p[1]].map(n).join(" ");
    out.extend(format!("q {turn} cm BT\n").bytes());
    let mut rest = s;
    while let Some(first) = rest.chars().next() {
        let end = rest.find(|c| is_wide(c) != is_wide(first)).unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        let font = if is_wide(first) { "F2" } else { "F1" };
        out.extend(format!("/{font} {} Tf 1 0 0 1 {} 0 Tm ", n(size), n(x)).bytes());
        if is_wide(first) {
            out.extend(format!("<{}> Tj\n", utf16_hex(run)).bytes());
        } else {
            out.push(b'(');
            out.extend(latin(run));
            out.extend(b") Tj\n");
        }
        x += length(run, h);
        rest = after;
    }
    out.extend(b"ET Q");
}

fn path(points: impl Iterator<Item = P2>) -> String {
    let step = |(i, p): (usize, P2)| format!("{} {} {}", n(p[0]), n(p[1]), if i == 0 { "m" } else { "l" });
    points.enumerate().map(step).collect::<Vec<_>>().join(" ")
}

/// 円弧を、45° 以下ごとの 3 次ベジェで描く。
fn arc(c: P2, r: f64, start: f64, sweep: f64) -> String {
    let count = (sweep / 45.0).ceil().max(1.0) as usize;
    let step = sweep.to_radians() / count as f64;
    let handle = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let at = |i: usize| {
        let (sin, cos) = (start.to_radians() + step * i as f64).sin_cos();
        (plus(c, [cos, sin], r), [-sin, cos])
    };
    let mut out = path(std::iter::once(at(0).0));
    for i in 0..count {
        let ((p, u), (q, v)) = (at(i), at(i + 1));
        for p in [plus(p, u, handle), plus(q, v, -handle), q] {
            out += &format!(" {} {}", n(p[0]), n(p[1]));
        }
        out += " c";
    }
    out + if sweep >= 360.0 { " s" } else { " S" }
}

fn content(items: &[Item]) -> Vec<u8> {
    let mut out = format!("{0} 0 0 {0} 0 0 cm\n1 J 1 j 0 G 0 g", n(MM)).into_bytes();
    let mut layer = None;
    for item in items {
        if layer != Some(item.layer()) {
            layer = Some(item.layer());
            let (width, dash) = style(item.layer());
            let dash: Vec<String> = dash.iter().map(|&d| n(d)).collect();
            out.extend(format!("\n{} w [{}] 0 d", n(width), dash.join(" ")).bytes());
        }
        let drawn = match item {
            Item::Lines { segs, .. } if segs.is_empty() => continue,
            Item::Lines { segs, .. } => {
                let mut parts = Vec::new();
                let mut end: Option<P2> = None; // 前の線分の終点から続くなら 1 本の線にする（破線が途切れない）
                for &[a, b, c, d] in segs {
                    if !end.is_some_and(|e| (a - e[0]).abs() <= 1e-6 && (b - e[1]).abs() <= 1e-6) {
                        parts.push(format!("{} {} m", n(a), n(b)));
                    }
                    parts.push(format!("{} {} l", n(c), n(d)));
                    end = Some([c, d]);
                }
                parts.push("S".into());
                parts.join(" ")
            }
            Item::Circle { c, r, .. } => arc(*c, *r, 0.0, 360.0),
            Item::Arc { c, r, a0, a1, .. } => {
                let sweep = (a1 - a0).rem_euclid(360.0);
                arc(*c, *r, *a0, if sweep == 0.0 { 360.0 } else { sweep })
            }
            Item::Path { pts, .. } => path(pts.iter().copied()) + " S",
            Item::Poly { pts, .. } => path(pts.iter().copied()) + " h f",
            Item::Text {
                p,
                h,
                s,
                align,
                angle,
                ..
            } => {
                out.push(b'\n');
                text(&mut out, *p, *h, s, *align, *angle);
                continue;
            }
        };
        out.push(b'\n');
        out.extend(drawn.bytes());
    }
    out
}

fn deflated(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    // メモリへの書き込みは失敗しない
    encoder
        .write_all(bytes)
        .and_then(|()| encoder.finish())
        .unwrap_or_default()
}

/// 要素の一覧（用紙の mm）→ PDF。`size` は用紙の幅・高さ。
pub fn pdf_bytes(items: &[Item], size: P2, title: &str) -> Vec<u8> {
    let stream = deflated(&content(items));
    let mut body = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", stream.len()).into_bytes();
    body.extend(stream);
    body.extend(b"\nendstream");
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>",
        n(size[0] * MM),
        n(size[1] * MM)
    );
    let info = format!("<< /Title <FEFF{}> /Creator (AgentCAD) >>", utf16_hex(title));
    let objects: [&[u8]; 9] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        page.as_bytes(),
        &body,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        b"<< /Type /Font /Subtype /Type0 /BaseFont /HeiseiKakuGo-W5 /Encoding /UniJIS-UTF16-H \
          /DescendantFonts [7 0 R] >>",
        b"<< /Type /Font /Subtype /CIDFontType0 /BaseFont /HeiseiKakuGo-W5 /CIDSystemInfo << /Registry (Adobe) \
          /Ordering (Japan1) /Supplement 2 >> /FontDescriptor 8 0 R /DW 1000 >>",
        b"<< /Type /FontDescriptor /FontName /HeiseiKakuGo-W5 /Flags 4 /FontBBox [0 -137 1000 863] /ItalicAngle 0 \
          /Ascent 752 /Descent -221 /CapHeight 737 /StemV 114 >>",
        info.as_bytes(),
    ];
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = String::new();
    for (i, object) in objects.iter().enumerate() {
        offsets += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(*object);
        out.extend(b"\nendobj\n");
    }
    let (start, count) = (out.len(), objects.len());
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n{offsets}", count + 1).bytes());
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R /Info {count} 0 R >>\nstartxref\n{start}\n%%EOF\n",
        count + 1
    );
    out.extend(trailer.bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_split_by_font_and_escaped() {
        let mut out = Vec::new();
        text(&mut out, [1.0, 2.0], 3.5, "Ø5(a)縮尺", Align::Left, 0.0);
        let shown: String = out.iter().map(|&b| b as char).collect();
        assert!(shown.starts_with("q 1 0 0 1 1 2 cm BT\n/F1 "), "{shown}");
        assert!(
            shown.contains("(\u{d8}5\\(a\\)) Tj") && shown.contains("<7E2E5C3A> Tj"),
            "{shown}"
        );
    }

    #[test]
    fn the_cross_reference_points_at_the_objects() {
        let line = Item::Lines {
            layer: Layer::Visible,
            segs: vec![[0.0, 0.0, 10.0, 0.0], [10.0, 0.0, 10.0, 5.0]],
        };
        assert!(content(std::slice::from_ref(&line)).ends_with(b"0 0 m 10 0 l 10 5 l S"));
        let pdf = pdf_bytes(&[line], [420.0, 297.0], "図");
        let text: String = pdf.iter().map(|&b| b as char).collect();
        assert!(text.contains("/MediaBox [0 0 1190.551 841.89]"));
        let start: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(&text[text.char_indices().nth(start).unwrap().0..][..4], "xref");
    }
}
