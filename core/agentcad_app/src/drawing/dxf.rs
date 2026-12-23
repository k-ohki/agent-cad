//! DXF の書き出し（D60）。R12 の DXF（どの CAD でも読める形）。
//!
//! 寸法は線・矢印（SOLID）・文字に分けて出す。全角の文字は Shift-JIS のまま書き（`$DWGCODEPAGE` = ANSI_932。日本語の CAD が
//! そのまま読める。`\U+XXXX` は R12 を読むソフトの多くが解さず文字化けした）、Shift-JIS に無い文字だけ `\U+XXXX`。Ø は `%%c`。
//! 文字のスタイルは MS ゴシック（全角が出るように）。

use std::fmt::Display;

use encoding_rs::SHIFT_JIS;

use super::render::{Align, Item, Layer};
use super::short;
use crate::curves2::P2;

/// (レイヤー, DXF のレイヤー名, 色番号, 線種)
const LAYERS: [(Layer, &str, u8, &str); 10] = [
    (Layer::Frame, "FRAME", 7, "CONTINUOUS"),
    (Layer::Title, "TITLE", 7, "CONTINUOUS"),
    (Layer::Visible, "VISIBLE", 7, "CONTINUOUS"),
    (Layer::Hidden, "HIDDEN", 2, "HIDDEN"),
    (Layer::Dim, "DIM", 3, "CONTINUOUS"),
    (Layer::Section, "SECTION", 7, "CONTINUOUS"),
    (Layer::Hatch, "HATCH", 8, "CONTINUOUS"),
    (Layer::Center, "CENTER", 4, "CENTER"),
    (Layer::Thin, "THIN", 7, "CONTINUOUS"),
    (Layer::Phantom, "PHANTOM", 6, "PHANTOM"),
];

fn n(v: f64) -> String {
    short(v, 6)
}

fn is_shift_jis(c: char) -> bool {
    !SHIFT_JIS.encode(c.encode_utf8(&mut [0; 4])).2
}

fn text(s: &str) -> String {
    let one = |c: char| match c {
        'Ø' => "%%c".into(),
        c if c.is_ascii() || is_shift_jis(c) => c.into(),
        c => format!("\\U+{:04X}", c as u32),
    };
    s.chars().map(one).collect::<String>()
}

/// グループコードと値の並び。
#[derive(Default)]
struct Groups(String);

impl Groups {
    fn add(&mut self, code: u16, value: impl Display) -> &mut Self {
        self.0 += &format!("{code}\n{value}\n");
        self
    }

    /// 点（`i` 番目の点のコード 10 + i, 20 + i, 30 + i）。
    fn point(&mut self, i: u16, p: P2) -> &mut Self {
        self.add(10 + i, n(p[0])).add(20 + i, n(p[1])).add(30 + i, 0)
    }

    fn entity(&mut self, kind: &str, layer: &str) -> &mut Self {
        self.add(0, kind).add(8, layer)
    }

    fn line(&mut self, layer: &str, a: P2, b: P2) {
        self.entity("LINE", layer).point(0, a).point(1, b);
    }

    fn polyline(&mut self, layer: &str, points: &[P2]) {
        self.entity("POLYLINE", layer)
            .add(66, 1)
            .point(0, [0.0; 2])
            .add(70, 0);
        for &p in points {
            self.entity("VERTEX", layer).point(0, p);
        }
        self.entity("SEQEND", layer);
    }

    fn line_type(&mut self, name: &str, description: &str, pattern: &[f64]) {
        let one = |v: f64| format!("{v:.1}");
        let length: f64 = pattern.iter().map(|v| v.abs()).sum();
        self.add(0, "LTYPE").add(2, name).add(70, 0).add(3, description);
        self.add(72, 65).add(73, pattern.len()).add(40, one(length));
        for &v in pattern {
            self.add(49, one(v));
        }
    }

    fn tables(&mut self) {
        self.add(0, "SECTION").add(2, "TABLES");
        self.add(0, "TABLE").add(2, "LTYPE").add(70, 4);
        self.line_type("CONTINUOUS", "Solid line", &[]);
        self.line_type("HIDDEN", "Hidden __ __ __", &[2.0, -1.0]);
        self.line_type("CENTER", "Center ____ _ ____", &[8.0, -1.5, 1.5, -1.5]);
        self.line_type(
            "PHANTOM",
            "Phantom ____ _ _ ____",
            &[8.0, -1.5, 1.5, -1.5, 1.5, -1.5],
        );
        self.add(0, "ENDTAB");
        self.add(0, "TABLE").add(2, "LAYER").add(70, LAYERS.len());
        for (_, name, color, line_type) in LAYERS {
            self.add(0, "LAYER")
                .add(2, name)
                .add(70, 0)
                .add(62, color)
                .add(6, line_type);
        }
        self.add(0, "ENDTAB");
        self.add(0, "TABLE").add(2, "STYLE").add(70, 1);
        self.add(0, "STYLE")
            .add(2, "STANDARD")
            .add(70, 0)
            .add(40, "0.0")
            .add(41, "1.0");
        self.add(50, "0.0")
            .add(71, 0)
            .add(42, "2.5")
            .add(3, "msgothic.ttc")
            .add(4, "");
        self.add(0, "ENDTAB").add(0, "ENDSEC");
    }

    fn item(&mut self, item: &Item) {
        let layer = LAYERS
            .iter()
            .find(|l| l.0 == item.layer())
            .map_or("VISIBLE", |l| l.1);
        match item {
            // 隠線: つながった線分は POLYLINE に（破線が途切れない）
            Item::Lines { segs, .. } if matches!(item.layer(), Layer::Hidden | Layer::Phantom) => {
                let mut chains: Vec<Vec<P2>> = Vec::new();
                for &[a, b, c, d] in segs {
                    let joined = |p: &P2| (p[0] - a).abs() < 1e-6 && (p[1] - b).abs() < 1e-6;
                    match chains.last_mut().filter(|c| c.last().is_some_and(joined)) {
                        Some(chain) => chain.push([c, d]),
                        None => chains.push(vec![[a, b], [c, d]]),
                    }
                }
                for chain in chains {
                    if let [a, b] = chain[..] {
                        self.line(layer, a, b);
                        continue;
                    }
                    self.polyline(layer, &chain);
                }
            }
            Item::Lines { segs, .. } => {
                for &[a, b, c, d] in segs {
                    self.line(layer, [a, b], [c, d]);
                }
            }
            Item::Circle { c, r, .. } => {
                self.entity("CIRCLE", layer).point(0, *c).add(40, n(*r));
            }
            Item::Arc { c, r, a0, a1, .. } => {
                self.entity("ARC", layer).point(0, *c).add(40, n(*r));
                self.add(50, n(a0.rem_euclid(360.0)))
                    .add(51, n(a1.rem_euclid(360.0)));
            }
            Item::Path { pts, .. } => self.polyline(layer, pts),
            Item::Poly { pts: [a, b, c], .. } => {
                self.entity("SOLID", layer);
                for (i, &p) in [a, b, c, c].into_iter().enumerate() {
                    self.point(i as u16, p);
                }
            }
            Item::Text {
                p,
                h,
                s,
                align,
                angle,
                ..
            } => {
                self.entity("TEXT", layer).point(0, *p).add(40, n(*h));
                self.add(1, text(s)).add(50, n(*angle));
                match align {
                    Align::Left => {}
                    Align::Center => drop(self.add(72, 1).point(1, *p)),
                    Align::Right => drop(self.add(72, 2).point(1, *p)),
                }
            }
        }
    }
}

/// 要素の一覧 → DXF（Shift-JIS）。`line_scale` は線種（破線）の倍率（実寸出力では 1 / 縮尺）。
pub fn dxf_bytes(items: &[Item], line_scale: f64) -> Vec<u8> {
    let mut out = Groups::default();
    out.add(0, "SECTION").add(2, "HEADER");
    out.add(9, "$ACADVER").add(1, "AC1009");
    out.add(9, "$DWGCODEPAGE").add(3, "ANSI_932");
    out.add(9, "$LTSCALE").add(40, n(line_scale));
    out.add(0, "ENDSEC");
    out.tables();
    out.add(0, "SECTION").add(2, "ENTITIES");
    items.iter().for_each(|item| out.item(item));
    out.add(0, "ENDSEC").add(0, "EOF");
    SHIFT_JIS.encode(&out.0).0.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_uses_shift_jis_where_it_can() {
        assert_eq!(text("Ø10 縮尺 𠮷"), "%%c10 縮尺 \\U+20BB7");
    }

    #[test]
    fn hidden_lines_are_joined() {
        let segs = vec![[0.0, 0.0, 1.0, 0.0], [1.0, 0.0, 1.0, 2.0], [5.0, 5.0, 6.0, 5.0]];
        let hidden = Item::Lines {
            layer: Layer::Hidden,
            segs,
        };
        let text = String::from_utf8(dxf_bytes(&[hidden], 1.0)).unwrap();
        let count = |what: &str| text.lines().filter(|l| *l == what).count();
        assert_eq!((count("POLYLINE"), count("VERTEX"), count("LINE")), (1, 3, 1));
        assert!(text.ends_with("0\nEOF\n"));
    }
}
