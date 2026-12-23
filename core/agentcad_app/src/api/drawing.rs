//! 図面（D60）: シート・ビュー・寸法・注記の編集と、PDF・DXF への書き出し。

use serde::{Deserialize, Deserializer, Serialize};

use super::sketch::SketchState;
use super::state::{Header, Reply};
use super::{one_of, Api, Written};
use crate::curves2::P2;
use crate::drawing::document::{
    Anchor, Detail, Direction, NewSection, NewView, Scale, Sheet, Side, TitleBlock, ViewChange, SCALES,
    SHEETS,
};
use crate::drawing::dxf::dxf_bytes;
use crate::drawing::pdf::pdf_bytes;
use crate::drawing::render::{flatten, DimLook, Item, ViewLook};
use crate::drawing::view::{Frame, ORIENTS};
use crate::drawing::Drawing;
use crate::error::{fail, Result};
use crate::history::Undoable;
use crate::paths::{absolute_path, extension};
use crate::usd::write_file;
use crate::workspace::Document;

#[derive(Serialize)]
pub(super) struct DrawingState<'a> {
    #[serde(flatten)]
    header: Header<'a>,
    model: Model<'a>,
    sheet: SheetRow<'a>,
    /// 選べる用紙・縮尺・向き。
    sizes: Vec<&'static str>,
    scales: Vec<String>,
    orients: &'static [(&'static str, &'static str)],
    views: Vec<ViewLook>,
    dims: Vec<DimLook>,
    /// 用紙に描いた線（D115）: 編集する中身と、紙に出るもの。
    sketch: SketchState<'a>,
    draft: DraftRow,
    /// 断面図で切る部品を選ぶための、部品の ID。
    components: &'a [String],
    error: Option<String>,
}

#[derive(Serialize)]
struct DraftRow {
    origin: P2,
    k: f64,
    items: Vec<Item>,
    marks: Option<Item>,
    centers: bool,
}

#[derive(Serialize)]
struct Model<'a> {
    doc: &'a str,
    // 開いていなければ `None`
    name: Option<&'a str>,
    kind: Option<&'static str>,
}

#[derive(Serialize)]
struct SheetRow<'a> {
    #[serde(flatten)]
    sheet: &'a Sheet,
    scale_text: String,
    title: &'a str,
    block: &'a TitleBlock,
    width: f64,
    height: f64,
    /// 図枠と表題欄。
    items: Vec<Item>,
}

/// 省いたことと `null` を区別する（省く = 変えない、`null` = シートの縮尺に戻す）。
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct New {
    /// 図面にするパートかアセンブリ。省くと、用紙に直接描くだけの図面（D115）。
    model: Option<String>,
    size: Option<String>,
    landscape: Option<bool>,
    /// 省くと、標準 3 面図が用紙に入る、いちばん大きい縮尺。
    scale: Option<Scale>,
    /// 標準 3 面図（正面・平面・右側面。第三角法）を置くか。
    standard: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetSheet {
    doc: String,
    size: Option<String>,
    landscape: Option<bool>,
    scale: Option<Scale>,
    title: Option<String>,
    /// 表題欄の図番・材質・作成者
    number: Option<String>,
    material: Option<String>,
    author: Option<String>,
    /// 用紙に描いた円に、中心マークを描くか
    centers: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetDimText {
    doc: String,
    id: String,
    prefix: Option<String>,
    suffix: Option<String>,
    /// [上の許容差, 下の許容差]。空の配列で消す。
    tolerance: Option<Vec<f64>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddView {
    doc: String,
    /// モデルのビューの向き
    orient: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    /// 投影図・断面図・詳細図の元のビューと、置く側
    parent: Option<String>,
    side: Option<Side>,
    /// 標準 3 面図
    standard: Option<bool>,
    section: Option<NewSection>,
    detail: Option<Detail>,
    /// 中心線・中心マーク（省くと、パートの図面なら描く）
    centers: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetView {
    doc: String,
    id: String,
    x: Option<f64>,
    y: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    scale: Option<Option<Scale>>,
    hidden: Option<bool>,
    centers: Option<bool>,
    // 断面図: 切る位置・切らない部品・ハッチングの間隔
    plane: Option<f64>,
    uncut: Option<Vec<String>>,
    hatch: Option<f64>,
    // 詳細図: 円の半径
    radius: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddDim {
    doc: String,
    view: String,
    a: Anchor,
    b: Option<Anchor>,
    pos: Option<P2>,
    /// h / v / aligned（省くと、文字の位置から決める）
    dir: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MoveDim {
    doc: String,
    id: String,
    pos: P2,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddNote {
    doc: String,
    /// 省くと用紙に付ける。
    view: Option<String>,
    text: String,
    pos: Option<P2>,
    h: Option<f64>,
    /// 引出線の先（`pos` と同じ座標）
    leader: Option<P2>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetNote {
    doc: String,
    id: String,
    text: Option<String>,
    h: Option<f64>,
    /// 引出線の先（`null` で引出線を消す）
    #[serde(default, deserialize_with = "given")]
    leader: Option<Option<P2>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Delete {
    doc: String,
    ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Export {
    doc: String,
    /// pdf / dxf
    format: String,
    path: String,
    /// DXF だけ: sheet = 用紙どおり、model = 実寸（図枠は出さない）
    scale: Option<String>,
}

impl Api {
    pub(super) fn drawing_state(&mut self, doc: &str) -> Result<DrawingState<'_>> {
        let name = self.ws.entry(doc)?.name.clone();
        let d = self.ws.drawing(doc)?;
        let (mut drawn, solved) = (d.render(&name, false), d.solved()?);
        if self.no_mesh {
            for v in &mut drawn.views {
                (v.drawn.items, v.drawn.snaps, v.drawn.edges) = Default::default();
            }
        }
        let ws = &self.ws;
        let entry = ws.entry(doc)?;
        let Document::Drawing(d) = &entry.doc else {
            fail!("図面ではありません");
        };
        let sheet = &d.definition.sheet;
        let model = ws.entry(&d.definition.model).ok();
        Ok(DrawingState {
            header: Header::of(doc, entry, ws.kernel.name()),
            model: Model {
                doc: &d.definition.model,
                name: model.map(|e| e.name.as_str()),
                kind: model.map(|e| e.doc.kind()),
            },
            sheet: SheetRow {
                sheet,
                scale_text: sheet.scale.to_string(),
                title: &d.definition.title,
                block: &d.definition.block,
                width: drawn.size[0],
                height: drawn.size[1],
                items: drawn.sheet,
            },
            sizes: SHEETS.iter().map(|(name, _)| *name).collect(),
            scales: SCALES.iter().map(Scale::to_string).collect(),
            orients: &ORIENTS,
            views: drawn.views,
            dims: drawn.dims,
            sketch: SketchState::of_drawing(d, &drawn.draft, solved),
            draft: DraftRow {
                origin: drawn.draft.origin,
                k: drawn.draft.k,
                items: drawn.draft.items,
                marks: drawn.draft.marks,
                centers: d.definition.draft.centers,
            },
            components: if drawn.error.is_some() {
                &[]
            } else {
                d.components()
            },
            error: drawn.error,
        })
    }

    fn change_drawing(
        &mut self,
        doc: &str,
        label: &str,
        change: impl FnOnce(&mut Drawing) -> Result<Vec<String>>,
    ) -> Result<Reply<'_>> {
        let made = self.ws.drawing(doc)?.transaction(label, change)?;
        let state = self.state(doc)?;
        Ok(if made.is_empty() {
            state
        } else {
            state.created(made)
        })
    }

    /// 中心線・中心マークの既定: パートの図面なら描く。
    fn draws_centers(&self, model: &str) -> bool {
        self.ws.part(model).is_ok()
    }

    pub(super) fn drw_new(&mut self, p: New) -> Result<Reply<'_>> {
        let Some(model) = &p.model else {
            return self.new_blank(p);
        };
        let centers = self.draws_centers(model);
        let doc = self.ws.new_drawing(model)?;
        let set_up = |d: &mut Drawing| {
            let size = p.size.as_deref().unwrap_or("A3");
            d.set_sheet(Some(size), Some(p.landscape.unwrap_or(true)), None)?;
            let scale = match p.scale {
                Some(scale) => scale,
                None => d.auto_scale()?,
            };
            d.set_sheet(None, None, Some(scale))?;
            if p.standard.unwrap_or(true) {
                d.standard_views(centers)?;
            }
            Ok(())
        };
        if let Err(e) = self.ws.drawing(&doc).and_then(set_up) {
            self.ws.close(&doc);
            return Err(e);
        }
        self.state(&doc)
    }

    /// モデルの無い図面。
    fn new_blank(&mut self, p: New) -> Result<Reply<'_>> {
        let doc = self.ws.new_blank_drawing();
        let size = p.size.as_deref().unwrap_or("A3");
        let set_up = |d: &mut Drawing| d.set_sheet(Some(size), Some(p.landscape.unwrap_or(true)), p.scale);
        if let Err(e) = self.ws.drawing(&doc).and_then(set_up) {
            self.ws.close(&doc);
            return Err(e);
        }
        self.state(&doc)
    }

    /// 寸法の値の前後の文字と公差（渡したものだけが変わる）。`id` はビューの寸法か、作図の寸法。
    pub(super) fn drw_dim_text(&mut self, p: SetDimText) -> Result<Reply<'_>> {
        self.change_drawing(&p.doc, "寸法の文字を変更", |d| {
            let definition = &d.definition;
            let own = definition.dims.get(&p.id).map(|dim| &dim.mark);
            let mut mark = own
                .or(definition.draft.texts.get(&p.id))
                .cloned()
                .unwrap_or_default();
            if let Some(prefix) = p.prefix {
                mark.prefix = prefix;
            }
            if let Some(suffix) = p.suffix {
                mark.suffix = suffix;
            }
            match p.tolerance.as_deref() {
                None => {}
                Some([]) => mark.tolerance = None,
                Some(&[upper, lower]) => mark.tolerance = Some([upper, lower]),
                Some(_) => fail!("公差は [上の許容差, 下の許容差] にしてください"),
            }
            d.set_mark(&p.id, mark)?;
            Ok(vec![])
        })
    }

    pub(super) fn drw_sheet(&mut self, p: SetSheet) -> Result<Reply<'_>> {
        self.change_drawing(&p.doc, "シートを変更", |d| {
            d.set_sheet(p.size.as_deref(), p.landscape, p.scale)?;
            if let Some(title) = &p.title {
                d.definition.title = title.trim().into();
            }
            let block = &mut d.definition.block;
            let fields = [&mut block.number, &mut block.material, &mut block.author];
            for (field, new) in fields.into_iter().zip([p.number, p.material, p.author]) {
                if let Some(new) = new {
                    *field = new.trim().into();
                }
            }
            if let Some(centers) = p.centers {
                d.definition.draft.centers = centers;
            }
            Ok(vec![])
        })
    }

    /// ビューを置く: モデルの向き `orient`、`parent` の `side` に投影図・断面図・詳細図、または標準 3 面図。
    /// 断面図・詳細図の座標は、親の図の座標（モデルの mm）。
    pub(super) fn drw_view_add(&mut self, p: AddView) -> Result<Reply<'_>> {
        let model = self.ws.drawing(&p.doc)?.definition.model.clone();
        let centers = p.centers.unwrap_or_else(|| self.draws_centers(&model));
        if p.standard.unwrap_or(false) {
            return self.change_drawing(&p.doc, "標準 3 面図", |d| d.standard_views(centers));
        }
        let frame = p.orient.as_deref().and_then(Frame::by_name);
        let what = match (&p.section, &p.detail, &p.parent) {
            (Some(_), ..) => "断面図",
            (_, Some(_), _) => "詳細図",
            (.., Some(_)) => "投影図",
            _ => frame.map_or("ビュー", |f| f.label()),
        };
        let view = NewView {
            orient: p.orient,
            x: p.x,
            y: p.y,
            parent: p.parent,
            side: p.side,
            section: p.section,
            detail: p.detail,
            centers,
        };
        self.change_drawing(&p.doc, &format!("{what}を追加"), |d| {
            Ok(vec![d.add_view(view)?])
        })
    }

    /// ビューの位置（投影図は、親とそろう方向へは動かない）・縮尺・表示。
    pub(super) fn drw_view_set(&mut self, p: SetView) -> Result<Reply<'_>> {
        let label = match p.x {
            Some(_) => "ビューを移動",
            None => "ビューを変更",
        };
        self.change_drawing(&p.doc, label, |d| {
            if let Some((x, y)) = p.x.zip(p.y) {
                d.move_view(&p.id, x, y)?;
            }
            let change = ViewChange {
                scale: p.scale,
                hidden: p.hidden,
                centers: p.centers,
                plane: p.plane,
                uncut: p.uncut,
                hatch: p.hatch,
                radius: p.radius,
            };
            d.set_view(&p.id, change)?;
            Ok(vec![])
        })
    }

    pub(super) fn drw_dim_add(&mut self, p: AddDim) -> Result<Reply<'_>> {
        let direction: Option<Direction> = match &p.dir {
            Some(name) => Some(one_of("寸法の向き", name)?),
            None => None,
        };
        self.change_drawing(&p.doc, "寸法を追加", |d| {
            let pos = p.pos.unwrap_or_default();
            Ok(vec![d.add_dim(&p.view, p.a, p.b, pos, direction)?])
        })
    }

    /// 寸法・注記の文字の位置を動かす。
    pub(super) fn drw_dim_set(&mut self, p: MoveDim) -> Result<Reply<'_>> {
        self.change_drawing(&p.doc, "寸法を移動", |d| {
            d.dim_mut(&p.id)?.pos = p.pos;
            Ok(vec![])
        })
    }

    pub(super) fn drw_note_add(&mut self, p: AddNote) -> Result<Reply<'_>> {
        self.change_drawing(&p.doc, "注記を追加", |d| {
            let (pos, h) = (p.pos.unwrap_or_default(), p.h.unwrap_or(3.5));
            Ok(vec![d.add_note(
                p.view.as_deref().unwrap_or_default(),
                &p.text,
                pos,
                h,
                p.leader,
            )?])
        })
    }

    pub(super) fn drw_note_set(&mut self, p: SetNote) -> Result<Reply<'_>> {
        self.change_drawing(&p.doc, "注記を変更", |d| {
            d.set_note(&p.id, p.text.as_deref(), p.h, p.leader)?;
            Ok(vec![])
        })
    }

    pub(super) fn drw_delete(&mut self, p: Delete) -> Result<Reply<'_>> {
        self.change_drawing(&p.doc, "削除", |d| {
            d.delete(&p.ids)?;
            Ok(vec![])
        })
    }

    pub(super) fn drw_export(&mut self, p: Export) -> Result<Written> {
        let is_dxf = match p.format.as_str() {
            "pdf" => false,
            "dxf" => true,
            other => fail!("未知の形式: {other}"),
        };
        let path = match extension(&p.path) == p.format {
            true => absolute_path(&p.path),
            false => absolute_path(&format!("{}.{}", p.path, p.format)),
        };
        let name = self.ws.entry(&p.doc)?.name.clone();
        let d = self.ws.drawing(&p.doc)?;
        let drawn = d.render(&name, true);
        if let Some(e) = drawn.error {
            fail!("{e}");
        }
        let bytes = if is_dxf {
            let real_size = p.scale.as_deref() == Some("model");
            let k = if real_size {
                1.0 / d.definition.sheet.scale.ratio()
            } else {
                1.0
            };
            dxf_bytes(&flatten(&drawn, k, !real_size), k)
        } else {
            let title = match d.definition.title.as_str() {
                "" => &name,
                title => title,
            };
            pdf_bytes(&flatten(&drawn, 1.0, true), d.size(), title)
        };
        write_file(&path, bytes)?;
        Ok(Written { path })
    }
}
