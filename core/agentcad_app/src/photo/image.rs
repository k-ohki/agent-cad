//! 写真のファイル（JPEG・PNG）を読む・位置情報などを除いて写す・PNG を書く。
//!
//! 除くのは、撮影の情報（EXIF・XMP・IPTC）と、JPEG の終わりより後ろに付くもの（スマートフォンの補助の画像など）。
//! 色の情報と、写真の向きは残す。

use png::{BitDepth, ColorType, Transformations};
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

use crate::error::{fail, Error, Result};
use crate::paths::file_name;

const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n";
/// 縦横それぞれの上限。
const LARGEST: usize = 20_000;

/// 正しい向きに直した写真の画素（RGB）。
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl Picture {
    pub fn at(&self, x: usize, y: usize) -> [f64; 3] {
        let i = 3 * (y.min(self.height - 1) * self.width + x.min(self.width - 1));
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]].map(f64::from)
    }

    /// 画素の間をなめらかにつないだ色。写真の外なら `None`。
    pub fn sample(&self, [x, y]: [f64; 2]) -> Option<[f64; 3]> {
        let inside = |v: f64, n: usize| v >= 0.0 && v <= n as f64;
        if !inside(x, self.width) || !inside(y, self.height) {
            return None;
        }
        // 画素の色は、画素の真ん中のもの
        let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
        let (i, j) = (x as usize, y as usize);
        let (s, t) = (x - i as f64, y - j as f64);
        let (a, b) = (self.at(i, j), self.at(i + 1, j));
        let (c, d) = (self.at(i, j + 1), self.at(i + 1, j + 1));
        Some(std::array::from_fn(|k| {
            (a[k] * (1.0 - s) + b[k] * s) * (1.0 - t) + (c[k] * (1.0 - s) + d[k] * s) * t
        }))
    }
}

/// 写真のファイルから分かること。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts {
    /// 正しい向きにしたときの幅と高さ。
    pub size: [usize; 2],
    /// 焦点距離（画素）。
    pub focal: Option<f64>,
}

pub fn read(path: &str) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| Error(format!("写真 {} を読めません: {e}", file_name(path))))
}

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_HEAD)
}

fn check_kind(bytes: &[u8]) -> Result<()> {
    if is_png(bytes) || bytes.starts_with(&[0xFF, 0xD8]) {
        return Ok(());
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        fail!("HEIC の写真は使えません。JPEG か PNG に変えてください（iPhone の「互換性優先」、macOS の「プレビュー」の書き出しなど）");
    }
    fail!("使える写真は JPEG と PNG です");
}

pub fn facts(bytes: &[u8]) -> Result<Facts> {
    check_kind(bytes)?;
    if is_png(bytes) {
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = decoder.read_info().map_err(broken)?;
        let info = reader.info();
        return sized([info.width as usize, info.height as usize], None, 1);
    }
    let mut decoder = JpegDecoder::new(ZCursor::new(bytes));
    decoder.decode_headers().map_err(broken)?;
    let Some((width, height)) = decoder.dimensions() else {
        fail!("写真の大きさが分かりません");
    };
    let shot = Shot::of(bytes);
    sized([width, height], shot.focal35, shot.turn)
}

fn broken(e: impl std::fmt::Display) -> Error {
    Error(format!("写真を読めません: {e}"))
}

fn sized([w, h]: [usize; 2], focal35: Option<f64>, turn: u8) -> Result<Facts> {
    if w == 0 || h == 0 || w > LARGEST || h > LARGEST {
        fail!("写真の大きさ {w} × {h} は使えません（{LARGEST} まで）");
    }
    Ok(Facts {
        size: if turn >= 5 { [h, w] } else { [w, h] },
        focal: focal35.map(|f| focal_pixels(f, [w as f64, h as f64])),
    })
}

/// 35 mm 判に直した焦点距離（mm）→ 画素。対角線の画角が同じになる値。
pub fn focal_pixels(focal35: f64, [w, h]: [f64; 2]) -> f64 {
    focal35 / 36f64.hypot(24.0) * w.hypot(h)
}

/// 画素を取り出し、正しい向きに直す。
pub fn decode(bytes: &[u8]) -> Result<Picture> {
    let Facts { size, .. } = facts(bytes)?; // 大きすぎるものを、先に断る
    if is_png(bytes) {
        return decode_png(bytes);
    }
    let options = DecoderOptions::default()
        .set_max_width(LARGEST)
        .set_max_height(LARGEST)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let rgb = decoder.decode().map_err(broken)?;
    let turn = Shot::of(bytes).turn;
    let [w, h] = if turn >= 5 { [size[1], size[0]] } else { size };
    if rgb.len() != 3 * w * h {
        fail!("この JPEG の色の形式には対応していません");
    }
    Ok(turned(
        Picture {
            width: w,
            height: h,
            rgb,
        },
        turn,
    ))
}

fn decode_png(bytes: &[u8]) -> Result<Picture> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(broken)?;
    let mut data = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| Error::new("写真が大きすぎます"))?
    ];
    let info = reader.next_frame(&mut data).map_err(broken)?;
    data.truncate(info.buffer_size());
    // 透けている所は、白い紙の上に置いたようにする
    let over = |c: u8, a: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
    let rgb = match info.color_type {
        ColorType::Rgb => data,
        ColorType::Rgba => data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [over(p[0], p[3]), over(p[1], p[3]), over(p[2], p[3])])
            .collect(),
        ColorType::Grayscale => data.iter().flat_map(|&g| [g; 3]).collect(),
        ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [over(p[0], p[1]); 3])
            .collect(),
        ColorType::Indexed => fail!("この PNG の色の形式には対応していません"),
    };
    Ok(Picture {
        width: info.width as usize,
        height: info.height as usize,
        rgb,
    })
}

/// EXIF の向き（1〜8）に従って、画素を並べ直す。
fn turned(p: Picture, turn: u8) -> Picture {
    if !(2..=8).contains(&turn) {
        return p;
    }
    let (w, h) = (p.width, p.height);
    let (width, height) = if turn >= 5 { (h, w) } else { (w, h) };
    let mut rgb = Vec::with_capacity(p.rgb.len());
    for y in 0..height {
        for x in 0..width {
            let (a, b) = match turn {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let i = 3 * (b * w + a);
            rgb.extend_from_slice(&p.rgb[i..i + 3]);
        }
    }
    Picture { width, height, rgb }
}

/// 撮影の情報のうち、使うもの。
struct Shot {
    /// 写真の向き（1 = そのまま）。
    turn: u8,
    /// 35 mm 判に直した焦点距離。
    focal35: Option<f64>,
}

impl Shot {
    fn of(jpeg: &[u8]) -> Shot {
        let mut shot = Shot {
            turn: 1,
            focal35: None,
        };
        let exif = segments(jpeg).into_iter().find_map(|s| match s.marker {
            0xE1 => s.body(jpeg).strip_prefix(b"Exif\0\0"),
            _ => None,
        });
        let Some(tiff) = exif else {
            return shot;
        };
        let little = tiff.starts_with(b"II");
        let short = |at: usize| -> Option<u32> {
            let b: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
            Some(u32::from(if little {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }))
        };
        let long = |at: usize| -> Option<u32> {
            let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
            Some(if little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            })
        };
        // 表 `ifd` の、番号 `tag` の値の場所
        let entry = |ifd: usize, tag: u32| -> Option<usize> {
            let entries = (0..short(ifd)? as usize).map(|i| ifd + 2 + 12 * i);
            entries
                .into_iter()
                .find(|&at| short(at) == Some(tag))
                .map(|at| at + 8)
        };
        let Some(first) = long(4).map(|v| v as usize) else {
            return shot;
        };
        if let Some(turn @ 1..=8) = entry(first, 0x0112).and_then(short) {
            shot.turn = turn as u8;
        }
        let inner = entry(first, 0x8769).and_then(long);
        let focal = inner.and_then(|i| entry(i as usize, 0xA405)).and_then(short);
        shot.focal35 = focal.filter(|f| (5..2000).contains(f)).map(f64::from);
        shot
    }
}

/// JPEG の区切り 1 つ（`from..to`。先頭の印も含む）。画素のデータは、その前の区切り（SOS）に含める。
struct Segment {
    marker: u8,
    from: usize,
    to: usize,
}

impl Segment {
    /// 印と長さを除いた中身。
    fn body<'a>(&self, jpeg: &'a [u8]) -> &'a [u8] {
        jpeg.get(self.from + 4..self.to).unwrap_or_default()
    }
}

/// 始まりの印の次から、終わりの印の前まで。
fn segments(jpeg: &[u8]) -> Vec<Segment> {
    let mut found = Vec::new();
    let mut at = 2;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF {
        let marker = jpeg[at + 1];
        if marker == 0xFF {
            at += 1; // 詰め物
            continue;
        }
        if marker == 0xD9 {
            break;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let mut to = (at + 2 + length.max(2)).min(jpeg.len());
        if marker == 0xDA {
            // 画素のデータの中の FF は、次が 00（ただの値）か D0〜D7（区切り直し）
            while to < jpeg.len()
                && !(jpeg[to] == 0xFF && !matches!(jpeg.get(to + 1), Some(0 | 0xD0..=0xD7 | 0xFF)))
            {
                to += 1;
            }
        }
        found.push(Segment { marker, from: at, to });
        at = to;
    }
    found
}

/// 位置情報などの撮影の情報を除いた写し。画素のデータには触れない。
pub fn without_shooting_info(bytes: &[u8]) -> Result<Vec<u8>> {
    check_kind(bytes)?;
    if is_png(bytes) {
        return Ok(clean_png(bytes));
    }
    let mut out = vec![0xFF, 0xD8];
    let turn = Shot::of(bytes).turn;
    let mut turn_left = (turn != 1).then(|| turn_segment(turn));
    for s in segments(bytes) {
        let body = s.body(bytes);
        let keep = match s.marker {
            0xE0 | 0xEE => true, // JFIF と、色の決まり
            0xE2 => body.starts_with(b"ICC_PROFILE\0"),
            0xE1..=0xEF | 0xFE => false,
            _ => true,
        };
        if s.marker != 0xE0 {
            out.extend(turn_left.take().into_iter().flatten());
        }
        if keep {
            out.extend_from_slice(&bytes[s.from..s.to]);
        }
    }
    out.extend([0xFF, 0xD9]);
    Ok(out)
}

/// 写真の向きだけを書いた EXIF。
fn turn_segment(turn: u8) -> Vec<u8> {
    let mut tiff = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    tiff.extend([turn, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = vec![0xFF, 0xE1];
    out.extend(((tiff.len() + 2) as u16).to_be_bytes());
    out.extend(tiff);
    out
}

fn clean_png(bytes: &[u8]) -> Vec<u8> {
    const KEPT: [&[u8]; 11] = [
        b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"gAMA", b"cHRM", b"sRGB", b"iCCP", b"sBIT", b"pHYs",
    ];
    let mut out = PNG_HEAD.to_vec();
    let mut at = PNG_HEAD.len();
    while let Some(head) = bytes.get(at..at + 8) {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let to = at.saturating_add(length).saturating_add(12);
        let Some(chunk) = bytes.get(at..to) else {
            break;
        };
        if KEPT.contains(&&head[4..8]) {
            out.extend_from_slice(chunk);
        }
        if &head[4..8] == b"IEND" {
            break;
        }
        at = to;
    }
    out
}

pub fn png(width: usize, height: usize, rgb: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let failed = |e: png::EncodingError| Error(format!("画像を作れません: {e}"));
    let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(rgb).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 中身の無い JPEG の骨組み（位置情報の代わりの文字と、終わりの後ろの余分も付ける）。
    fn skeleton(turn: u8) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        let mut tiff = b"Exif\0\0MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        tiff.extend([turn, 0, 0]);
        tiff.extend(b"\x87\x69\0\x04\0\0\0\x01\0\0\0\x26\0\0\0\0");
        tiff.extend(b"\0\x01\xA4\x05\0\x03\0\0\0\x01\0\x1D\0\0\0\0\0\0SECRET-PLACE");
        jpeg.extend([0xFF, 0xE1]);
        jpeg.extend((tiff.len() as u16 + 2).to_be_bytes());
        jpeg.extend(tiff);
        jpeg.extend(b"\xFF\xFE\x00\x08SECRET");
        jpeg.extend(b"\xFF\xDB\x00\x05abc");
        jpeg.extend(b"\xFF\xDA\x00\x03x\x11\xFF\x00\x22\xFF\xD0\x33");
        jpeg.extend(b"\xFF\xD9\xFF\xD8SECRET-SECOND-PICTURE\xFF\xD9");
        jpeg
    }

    fn holds(bytes: &[u8], text: &[u8]) -> bool {
        bytes.windows(text.len()).any(|w| w == text)
    }

    #[test]
    fn the_shooting_info_is_read_and_removed() {
        for turn in [1, 6] {
            let jpeg = skeleton(turn);
            let shot = Shot::of(&jpeg);
            assert_eq!((shot.turn, shot.focal35), (turn, Some(29.0)));
            let clean = without_shooting_info(&jpeg).unwrap();
            assert!(!holds(&clean, b"SECRET"));
            assert!(holds(
                &clean,
                b"\xFF\xDA\x00\x03x\x11\xFF\x00\x22\xFF\xD0\x33\xFF\xD9"
            ));
            let shot = Shot::of(&clean);
            assert_eq!((shot.turn, shot.focal35), (turn, None)); // 向きは残る
            assert_eq!(without_shooting_info(&clean).unwrap(), clean);
        }
    }

    #[test]
    fn the_focal_length_is_turned_into_pixels() {
        // 対角線の画角: 2 atan(43.27 / 2 / 29)
        let f = focal_pixels(29.0, [3024.0, 4032.0]);
        assert!((5040.0 / 2.0 / f - 43.2666153 / 2.0 / 29.0).abs() < 1e-8);
    }

    #[test]
    fn a_png_comes_back_and_loses_its_notes() {
        let rgb: Vec<u8> = (0..4 * 3 * 3).map(|v| v as u8 * 5).collect();
        let made = png(4, 3, &rgb).unwrap();
        let mut noted = made[..33].to_vec(); // 先頭の印と IHDR
        noted.extend(b"\0\0\0\x06tEXtSECRET\0\0\0\0");
        noted.extend(&made[33..]);
        let clean = without_shooting_info(&noted).unwrap();
        assert_eq!(clean, made);
        let p = decode(&clean).unwrap();
        assert_eq!((p.width, p.height, p.rgb), (4, 3, rgb));
    }

    #[test]
    fn every_turn_puts_the_corners_in_place() {
        // 左上から 1 2 3 / 4 5 6。向きごとに、正しく見たときの左上と右下の画素
        let corners = [(1, 6), (3, 4), (6, 1), (4, 3), (1, 6), (4, 3), (6, 1), (3, 4)];
        for (i, (first, last)) in corners.into_iter().enumerate() {
            let rgb = (1..=6).flat_map(|v| [v; 3]).collect();
            let p = turned(
                Picture {
                    width: 3,
                    height: 2,
                    rgb,
                },
                i as u8 + 1,
            );
            assert_eq!((p.width, p.height), if i < 4 { (3, 2) } else { (2, 3) });
            assert_eq!((p.rgb[0], p.rgb[17]), (first, last), "{}", i + 1);
        }
    }

    #[test]
    fn other_kinds_are_refused_with_a_way_out() {
        assert!(facts(b"\0\0\0\x18ftypheic").unwrap_err().0.contains("HEIC"));
        assert!(facts(b"GIF89a").is_err());
        assert!(facts(&[0xFF, 0xD8, 0xFF]).is_err());
    }
}
