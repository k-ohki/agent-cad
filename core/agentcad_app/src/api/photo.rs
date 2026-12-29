//! 写真の下絵（D181）の API。

use std::sync::Arc;
use std::time::SystemTime;

use agentcad_photo::{locate, Camera};
use base64::prelude::{Engine, BASE64_STANDARD};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::features::{reference, PLANE_KEYS};
use super::state::{sketch_rows, Axes, Reply};
use super::{Api, Item};
use crate::curves2::P2;
use crate::error::{fail, Result};
use crate::geom::{bounds, distance, P3};
use crate::history::Undoable;
use crate::part::{PartDocument, PlaneRef};
use crate::paths::{absolute_path, extension};
use crate::photo::image::{self, Picture};
use crate::photo::look::{draw, Eye, Over, Spot, View};
use crate::photo::{Fit, Photo, Pin, Point, Underlay};
use crate::usd::write_file;

/// 状態に載せる写真。
#[derive(Serialize)]
pub(super) struct PhotosState<'a> {
    list: Vec<PhotoRow<'a>>,
    points: &'a [Point],
    /// 対応させた点の、差の二乗平均（画素）。
    error: Option<f64>,
}

#[derive(Serialize)]
struct PhotoRow<'a> {
    #[serde(flatten)]
    photo: &'a Photo,
    /// 写真のファイルが見つからない。
    missing: bool,
    /// 下絵の置き方。
    laid: Option<Laid>,
    /// 下絵を出せない理由。
    error: Option<String>,
}

#[derive(Serialize)]
struct Laid {
    #[serde(flatten)]
    axes: Axes,
    /// 平面の座標 (u, v, 1) → 写真の画素（同次座標）。
    map: [[f64; 3]; 3],
    /// 出す範囲（平面の座標）。
    area: [f64; 4],
}

impl<'a> PhotosState<'a> {
    /// 写真が無ければ `None`。
    pub fn of(d: &'a PartDocument) -> Option<PhotosState<'a>> {
        let photos = &d.definition.photos;
        if photos.is_empty() {
            return None;
        }
        let ctx = d.context();
        let row = |photo: &'a Photo| {
            let laid = photo.underlay.as_ref().map(|u| -> Result<Laid> {
                let on = photo.flattened(&ctx, Some(&u.plane), Some(u.offset))?;
                let area = u.area.unwrap_or_else(|| photos.area(photo, &on));
                Ok(Laid {
                    axes: (&on.plane).into(),
                    map: on.flat.0,
                    area,
                })
            });
            let (laid, error) = match laid {
                Some(Ok(laid)) => (Some(laid), None),
                Some(Err(e)) => (None, Some(e.0)),
                None => (None, None),
            };
            PhotoRow {
                photo,
                missing: !std::path::Path::new(&photo.file).is_file(),
                laid,
                error,
            }
        };
        let errors = photos.points.iter().filter_map(|p| p.found.as_ref());
        let errors: Vec<f64> = errors.flat_map(|f| f.errors.values().copied()).collect();
        let squares: f64 = errors.iter().map(|e| e * e).sum();
        Some(PhotosState {
            list: photos.items.iter().map(row).collect(),
            points: &photos.points,
            error: (!errors.is_empty()).then(|| (squares / errors.len() as f64).sqrt()),
        })
    }
}

/// 最近使った写真の画素（1 枚で数十 MB になるので、少しだけ取っておく）。
#[derive(Default)]
pub(super) struct Pictures(Vec<(String, Option<SystemTime>, Arc<Picture>)>);

impl Pictures {
    const KEPT: usize = 3;

    fn get(&mut self, path: &str) -> Result<Arc<Picture>> {
        let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let known = self.0.iter().position(|(p, t, _)| p == path && *t == changed);
        let found = match known {
            Some(i) => self.0.remove(i),
            None => (
                path.into(),
                changed,
                Arc::new(image::decode(&image::read(path)?)?),
            ),
        };
        let picture = found.2.clone();
        self.0.retain(|(p, ..)| p != path);
        self.0.push(found);
        if self.0.len() > Self::KEPT {
            self.0.remove(0);
        }
        Ok(picture)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Add {
    doc: String,
    path: Option<String>,
    name: Option<String>,
    focal35: Option<f64>,
    from: Option<String>,
}

#[derive(Serialize)]
pub(super) struct PhotoData {
    mime: &'static str,
    data: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Align {
    doc: String,
    id: String,
    plane: Option<Value>,
    #[serde(default)]
    offset: f64,
    points: Vec<Pin>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seen {
    name: String,
    px: IndexMap<String, P2>,
    at: Option<[Option<f64>; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Match {
    doc: String,
    points: Vec<Seen>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetUnderlay {
    doc: String,
    id: String,
    shown: Option<bool>,
    plane: Option<Value>,
    offset: Option<f64>,
    opacity: Option<f64>,
    /// `null` で自動に戻す。
    #[serde(default, rename = "box", deserialize_with = "given")]
    area: Option<Option<[f64; 4]>>,
}

/// 省いたのと `null` を区別する。
fn given<'de, D, T>(from: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(from).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Locate {
    doc: String,
    points: Vec<IndexMap<String, P2>>,
    plane: Option<Value>,
    offset: Option<f64>,
}

#[derive(Serialize)]
pub(super) struct Located {
    at: P3,
    /// 平面の座標（1 枚の写真と平面から求めたとき）。
    #[serde(skip_serializing_if = "Option::is_none")]
    uv: Option<P2>,
    /// 光どうしのすき間（2 枚以上から求めたとき）。
    #[serde(skip_serializing_if = "Option::is_none")]
    gap: Option<f64>,
}

fn yes() -> bool {
    true
}

fn size() -> f64 {
    1000.0
}

fn plain() -> f64 {
    1.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Look {
    doc: String,
    id: String,
    plane: Option<Value>,
    offset: Option<f64>,
    #[serde(default)]
    flat: bool,
    #[serde(rename = "box")]
    area: Option<[f64; 4]>,
    #[serde(default = "size")]
    size: f64,
    #[serde(default = "yes")]
    grid: bool,
    #[serde(default = "yes")]
    marks: bool,
    #[serde(default)]
    show: Vec<P2>,
    model: Option<String>,
    #[serde(default = "plain")]
    bright: f64,
    path: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Looked {
    /// PNG（base64）。ファイルに書いたら省く。
    #[serde(skip_serializing_if = "Option::is_none")]
    png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    width: usize,
    height: usize,
    /// 見せている範囲（写真の画素か、平面の座標。[左, 上, 右, 下]）
    #[serde(rename = "box")]
    area: [f64; 4],
    /// 座標 1 あたりの、絵の画素
    zoom: f64,
    /// 目盛の間隔
    step: f64,
    marks: Vec<MarkRow>,
}

#[derive(Serialize)]
struct MarkRow {
    n: usize,
    name: String,
    /// 絵の目盛での位置
    at: P2,
}

fn plane_of(value: Option<&Value>) -> Result<Option<PlaneRef>> {
    value.map(|v| reference(v, PLANE_KEYS)).transpose()
}

fn finite(points: impl IntoIterator<Item = f64>) -> Result<()> {
    if points.into_iter().any(|v| !v.is_finite() || v.abs() > 1e7) {
        fail!("座標の値が大きすぎます");
    }
    Ok(())
}

impl Api {
    pub(super) fn photo_add(&mut self, p: Add) -> Result<Reply<'_>> {
        let ids = match (p.path, p.from) {
            (Some(path), None) => {
                let add = |d: &mut PartDocument| {
                    d.definition.photos.add(&path, p.name.as_deref(), p.focal35)
                };
                vec![self.ws.part_mut(&p.doc)?.transaction("写真を追加", add)?]
            }
            (None, Some(from)) => {
                let mut photos = self.ws.part(&from)?.definition.photos.clone();
                for photo in &mut photos.items {
                    // 面・参照平面は、その CAD データの中だけのもの
                    let own = |p: &PlaneRef| !matches!(p, PlaneRef::Plane(_));
                    if photo.underlay.as_ref().is_some_and(|u| own(&u.plane)) {
                        photo.underlay = None;
                    }
                    if matches!(&photo.fit, Some(Fit::Plane { plane, .. }) if own(plane)) {
                        photo.fit = None;
                    }
                }
                let ids = photos.items.iter().map(|p| p.id.clone()).collect();
                let d = self.ws.part_mut(&p.doc)?;
                if !d.definition.photos.is_empty() {
                    fail!("この CAD データには、もう写真があります（from は、写真の無い CAD データにだけ使えます）");
                }
                d.transaction("写真を追加", |d| {
                    d.definition.photos = photos;
                    Ok(())
                })?;
                ids
            }
            _ => fail!("path（写真のファイル）か from（写真を写してくる CAD データ）の、どちらか 1 つを指定してください"),
        };
        Ok(self.state(&p.doc)?.created(ids))
    }

    pub(super) fn photo_delete(&mut self, p: Item) -> Result<Reply<'_>> {
        let delete = |d: &mut PartDocument| d.definition.photos.delete(&p.id);
        self.ws.part_mut(&p.doc)?.transaction("写真を削除", delete)?;
        self.state(&p.doc)
    }

    /// 画面に出すための、写真のファイルの中身（位置情報などは除く）。
    pub(super) fn photo_data(&mut self, p: Item) -> Result<PhotoData> {
        let photo = self.ws.part(&p.doc)?.definition.photos.get(&p.id)?;
        let bytes = image::without_shooting_info(&image::read(&photo.file)?)?;
        Ok(PhotoData {
            mime: if image::is_png(&bytes) {
                "image/png"
            } else {
                "image/jpeg"
            },
            data: BASE64_STANDARD.encode(bytes),
        })
    }

    pub(super) fn photo_align(&mut self, p: Align) -> Result<Reply<'_>> {
        let plane = plane_of(p.plane.as_ref())?.unwrap_or_else(|| PlaneRef::Plane("Front".into()));
        finite(p.points.iter().flat_map(|p| [p.px[0], p.px[1], p.at[0], p.at[1]]))?;
        self.ws
            .part_mut(&p.doc)?
            .transaction("写真を平面に合わせる", |d| {
                let mut photos = std::mem::take(&mut d.definition.photos);
                let done = photos.align(&d.context(), &p.id, plane, p.offset, p.points);
                d.definition.photos = photos;
                done
            })?;
        self.state(&p.doc)
    }

    pub(super) fn photo_match(&mut self, p: Match) -> Result<Reply<'_>> {
        let point = |s: Seen| Point {
            name: s.name,
            px: s.px,
            at: s.at.unwrap_or_default(),
            found: None,
        };
        let points: Vec<Point> = p.points.into_iter().map(point).collect();
        let all = points
            .iter()
            .flat_map(|p| p.px.values().flatten().chain(p.at.iter().flatten()));
        finite(all.copied())?;
        let run = |d: &mut PartDocument| d.definition.photos.match_points(points);
        let outcome = self
            .ws
            .part_mut(&p.doc)?
            .transaction("写真の点を対応させる", run)?;
        let mut notes = Vec::new();
        let photos = &self.ws.part(&p.doc)?.definition.photos;
        let doubtful = photos
            .points
            .iter()
            .filter(|p| p.found.as_ref().is_some_and(|f| f.doubtful));
        let doubtful: Vec<&str> = doubtful.map(|p| p.name.as_str()).collect();
        if !doubtful.is_empty() {
            notes.push(format!(
                "ほかの点と合わない点があります: {}。写真の上の位置と、取り違えを確かめてください",
                doubtful.join("、")
            ));
        }
        // ± が、全体の大きさに比べて大きい点（形を作るのに使えない）
        let found = photos
            .points
            .iter()
            .filter_map(|p| Some((&p.name, p.found.as_ref()?)));
        let (low, high) = bounds(found.clone().map(|f| f.1.at));
        let far = 0.2 * distance(low, high);
        let vague = found.filter(|(_, f)| f.deviation.iter().any(|d| d.is_none_or(|d| d > far)));
        let vague: Vec<&str> = vague.map(|f| f.0.as_str()).collect();
        if !vague.is_empty() {
            notes.push(format!(
                "位置がはっきりしない点があります（± が大きい）: {}。もっと違う向きから撮った写真か、対応させる点を足してください",
                vague.join("、")
            ));
        }
        if photos.points.iter().any(|p| p.found.is_none()) {
            notes.push("1 枚にしか写っていない点などは、位置を求めていません".into());
        }
        if outcome.ambiguous {
            notes.push(
                "同じくらい合う別の答えがあります。写真を足すか、座標の分かっている点・平面から離れた点を増やしてください"
                    .into(),
            );
        }
        Ok(self.state(&p.doc)?.warned(notes))
    }

    pub(super) fn photo_underlay(&mut self, p: SetUnderlay) -> Result<Reply<'_>> {
        let plane = plane_of(p.plane.as_ref())?;
        finite(p.offset.into_iter().chain(p.area.flatten().into_iter().flatten()))?;
        self.ws.part_mut(&p.doc)?.transaction("下絵", |d| {
            let photo = d.definition.photos.get(&p.id)?;
            let mut u = photo.underlay.clone().unwrap_or_else(|| {
                let (plane, offset) = match &photo.fit {
                    Some(Fit::Plane { plane, offset, .. }) => (plane.clone(), *offset),
                    _ => (PlaneRef::Plane("Front".into()), 0.0),
                };
                Underlay {
                    plane,
                    offset,
                    opacity: 0.6,
                    shown: true,
                    area: None,
                }
            });
            u.shown = p.shown.unwrap_or(true);
            u.opacity = p.opacity.unwrap_or(u.opacity).clamp(0.0, 1.0);
            u.offset = p.offset.unwrap_or(u.offset);
            u.plane = plane.unwrap_or(u.plane);
            u.area = p.area.unwrap_or(u.area);
            if let Some([a, b, c, e]) = u.area {
                u.area = Some([a.min(c), b.min(e), a.max(c), b.max(e)]);
            }
            photo.flattened(&d.context(), Some(&u.plane), Some(u.offset))?;
            d.definition.photos.get_mut(&p.id)?.underlay = Some(u);
            Ok(())
        })?;
        self.state(&p.doc)
    }

    /// 写真の点 → モデルの座標。1 枚なら平面の上、2 枚以上なら光の交わる所。
    pub(super) fn photo_locate(&mut self, p: Locate) -> Result<Vec<Located>> {
        let plane = plane_of(p.plane.as_ref())?;
        let d = self.ws.part(&p.doc)?;
        let (photos, ctx) = (&d.definition.photos, d.context());
        let one = |point: &IndexMap<String, P2>| -> Result<Located> {
            if let [(id, px)] = point.iter().collect::<Vec<_>>()[..] {
                let on = photos.get(id)?.flattened(&ctx, plane.as_ref(), p.offset)?;
                let Some(uv) = on.flat.inverse().and_then(|f| f.apply(*px)) else {
                    fail!("写真 {id} の点 {px:?} は、この平面の上にありません（地平線の向こう）");
                };
                return Ok(Located {
                    at: on.plane.to_world(uv),
                    uv: Some(uv),
                    gap: None,
                });
            }
            let ray = |(id, px): (&String, &P2)| -> Result<(Camera, P2)> {
                match photos.get(id)?.camera() {
                    Some(camera) => Ok((camera, *px)),
                    None => fail!("写真 {id} のカメラが、まだ分かりません（photo.match）"),
                }
            };
            let rays = point.iter().map(ray).collect::<Result<Vec<_>>>()?;
            match locate(&rays) {
                Some((at, gap)) => Ok(Located {
                    at,
                    uv: None,
                    gap: Some(gap),
                }),
                None => fail!("写真の撮った向きがほとんど同じなので、位置が決まりません"),
            }
        };
        p.points.iter().map(one).collect()
    }

    pub(super) fn photo_look(&mut self, p: Look) -> Result<Looked> {
        if let Some(path) = p.path.as_deref().filter(|path| extension(path) != "png") {
            fail!("書き出す絵の拡張子は .png にしてください: {path}");
        }
        finite(
            p.area
                .into_iter()
                .flatten()
                .chain(p.show.iter().flatten().copied()),
        )?;
        let model = match &p.model {
            Some(model) => self.ws.mesh(model),
            None => None,
        };
        let d = self.ws.part(&p.doc)?;
        let (photos, ctx) = (&d.definition.photos, d.context());
        let photo = photos.get(&p.id)?;
        let plane = plane_of(p.plane.as_ref())?;
        let rectified = p.flat || plane.is_some();
        let on = match rectified || photo.fit.is_some() && photo.camera().is_none() {
            true => Some(photo.flattened(&ctx, plane.as_ref(), p.offset)?),
            false => None,
        };
        let whole = [0.0, 0.0, photo.size[0] as f64, photo.size[1] as f64];
        let area = p.area.unwrap_or_else(|| match &on {
            Some(on) if rectified => photos.area(photo, on),
            _ => whole,
        });
        if (area[0] - area[2]).abs() < 1e-6 || (area[1] - area[3]).abs() < 1e-6 {
            fail!("見せる範囲（box）に広さがありません");
        }
        let flat = on.as_ref().filter(|_| rectified).map(|on| on.flat);
        let view = View::new(area, p.size.clamp(100.0, 3000.0), flat);
        let eye = || match (&on, photo.camera()) {
            (Some(on), _) if rectified => Some(Eye::Front(on.plane)),
            (_, Some(camera)) => Some(Eye::Camera(camera)),
            (Some(on), None) => Some(Eye::Through(on.plane, on.flat)),
            _ => None,
        };

        let mut rows = Vec::new();
        let mut found = Vec::new();
        if p.marks {
            match &photo.fit {
                Some(Fit::Plane { points, .. }) => {
                    let row = |(i, pin): (usize, &Pin)| {
                        let at = if rectified { pin.at } else { pin.px };
                        (format!("合わせた点 {}（平面の座標 {:?}）", i + 1, pin.at), at)
                    };
                    rows.extend(points.iter().enumerate().map(row));
                }
                _ => {
                    for point in &photos.points {
                        let Some(px) = point.px.get(&photo.id) else {
                            continue;
                        };
                        let place = point.found.as_ref().map(|f| f.at);
                        match (rectified, place, &on) {
                            // 平面から離れた点は、直した写真では合わない所に写る
                            (true, Some(at), Some(on)) if on.plane.height(at).abs() < 0.02 * view.step() => {
                                rows.push((point.name.clone(), on.plane.to_local(at)));
                            }
                            (true, ..) => {}
                            (false, ..) => {
                                rows.push((point.name.clone(), *px));
                                found.extend(place.and_then(|at| photo.camera()?.project(at)));
                            }
                        }
                    }
                }
            }
        }
        rows.extend(
            p.show
                .iter()
                .enumerate()
                .map(|(i, at)| (format!("show {}", i + 1), *at)),
        );
        let marks: Vec<MarkRow> = rows
            .into_iter()
            .enumerate()
            .map(|(i, (name, at))| MarkRow { n: i + 1, name, at })
            .collect();

        // 重ねる相手のスケッチ（相手がパートなら）
        let mut lines = Vec::new();
        if let Some(model) = &p.model {
            if eye().is_none() {
                fail!(
                    "写真 {} をまだモデルに合わせていないので、形を重ねられません",
                    photo.id
                );
            }
            if let Ok(d) = self.ws.part(model) {
                let shown = sketch_rows(d).into_iter().filter(|s| s.shown);
                lines = shown.flat_map(|s| s.curves).map(|c| c.pts).collect();
            }
        }
        let over = Over {
            grid: p.grid,
            bright: p.bright.clamp(0.2, 5.0),
            marks: marks
                .iter()
                .map(|m| Spot {
                    at: m.at,
                    number: m.n,
                })
                .collect(),
            found,
            model: model.as_deref().zip(eye()),
            lines,
            lines_eye: eye(),
        };
        let picture = self.pictures.get(&photo.file)?;
        let png = image::png(view.width, view.height, &draw(&picture, &view, &over))?;
        let path = p.path.map(|path| absolute_path(&path));
        let text = match &path {
            Some(path) => {
                write_file(path, &png)?;
                None
            }
            None => Some(BASE64_STANDARD.encode(&png)),
        };
        Ok(Looked {
            png: text,
            path,
            width: view.width,
            height: view.height,
            area: view.area,
            zoom: view.zoom,
            step: view.step(),
            marks,
        })
    }
}
