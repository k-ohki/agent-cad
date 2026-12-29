//! 写真に合わせて形を作るための、写真の下絵（D181）。計算は別のクレート `agentcad_photo`。
//!
//! - 写真とモデルのつなぎ方（[`Fit`]）は 2 つ: 1 つの平面の上の 2 点か 4 点以上（[`Fit::Plane`]）と、
//!   2 枚以上に写った同じ点から求めたカメラ（[`Fit::Camera`]）
//! - どちらも、選んだ平面の上だけ、写真を真正面から見た形に直して下絵にできる
//! - 写真のファイルは CAD データの隣に写して保存する（[`Photos::store`]）。中身を読み書きするのは [`image`]、
//!   目盛や形を重ねた絵を作るのは [`look`]

pub mod image;
pub mod look;

use agentcad_photo::{Camera, Error as Trouble, Flat, Mark, Pair};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::curves2::P2;
use crate::error::{fail, Error, Result};
use crate::geom::{Plane, P3};
use crate::part::context::Context;
use crate::part::PlaneRef;
use crate::paths;

/// パートに付いている写真と、写真どうしで対応させた点。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Photos {
    pub items: Vec<Photo>,
    pub points: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    pub id: String,
    pub name: String,
    /// 開いている間は絶対パス、保存したファイルの中では相対パス。
    pub file: String,
    /// 幅と高さ（画素。正しい向きにしたとき）。
    pub size: [usize; 2],
    /// 焦点距離（画素）。分からなければ `None`。
    #[serde(default)]
    pub focal: Option<f64>,
    #[serde(default)]
    pub fit: Option<Fit>,
    #[serde(default)]
    pub underlay: Option<Underlay>,
}

/// 写真とモデルのつなぎ方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "lowercase")]
pub enum Fit {
    /// 平面 `plane`（法線の向きに `offset` だけ離れた所）の上の点と、写真の点。
    Plane {
        plane: PlaneRef,
        #[serde(default)]
        offset: f64,
        points: Vec<Pin>,
    },
    /// 点の対応から求めたカメラ（中身は [`Camera`] と同じ）。
    Camera {
        turn: [[f64; 3]; 3],
        shift: P3,
        focal: f64,
        center: P2,
    },
}

/// 写真の点 `px` と、平面の座標 `at`。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub px: P2,
    pub at: P2,
}

/// スケッチの下に敷く写真。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Underlay {
    pub plane: PlaneRef,
    pub offset: f64,
    pub opacity: f64,
    pub shown: bool,
    /// 出す範囲（平面の座標 [u0, v0, u1, v1]）。無ければ、合わせた点のまわり。
    #[serde(default, rename = "box")]
    pub area: Option<[f64; 4]>,
}

/// 写真どうしで対応させた点。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub name: String,
    /// 写真の ID → 写真の点。
    pub px: IndexMap<String, P2>,
    /// 分かっている座標（分からないものは `None`）。
    pub at: [Option<f64>; 3],
    /// 求めた位置。
    #[serde(default)]
    pub found: Option<Found>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub at: P3,
    /// 座標ごとの、ずれの見込み（±。標準偏差）。決まっていなければ `None`。
    pub deviation: [Option<f64>; 3],
    /// 写真の ID → 求めた位置を写真に写した点との差（画素）。
    pub errors: IndexMap<String, f64>,
    /// ほかの点と合わない（点の取り違えか、読み違い）。
    pub doubtful: bool,
}

/// 求めたあとに伝えること。
#[derive(Clone, Copy, Debug, Default)]
pub struct Outcome {
    /// 差の二乗平均（画素）。
    pub error: f64,
    /// 同じくらい合う別の答えがある。
    pub ambiguous: bool,
}

fn told(trouble: Trouble) -> Error {
    Error::new(match trouble {
        Trouble::Count => {
            "点が足りません。1 枚を平面に合わせるなら 2 点（正面からの写真）か 4 点以上、\
             写真どうしなら、同じ点を 6 点以上（8 点以上を勧めます）写した 2 枚が要ります"
        }
        Trouble::Same => "同じ点が 2 つあります",
        Trouble::Known => {
            "座標の分かっている点が足りません。例: 原点にする点 [0, 0, 0]、そこからの距離の分かっている点 [50, 0, 0]、\
             同じ平面の上の 3 つめの点 [null, null, 0]（合わせて 7 つ以上の座標。\
             1 枚にしか写っていない点は 1 つ少なく数える）"
        }
        Trouble::Shape => {
            "うまく合う答えがありません。点の取り違え、一直線に並んだ点、同じ平面の上だけの点、\
             ほとんど同じ場所から撮った写真でないかを確かめてください"
        }
    })
}

fn camera_of(fit: &Fit) -> Option<Camera> {
    match *fit {
        Fit::Camera {
            turn,
            shift,
            focal,
            center,
        } => Some(Camera {
            turn,
            shift,
            focal,
            center,
        }),
        Fit::Plane { .. } => None,
    }
}

/// 平面と写真の対応。
pub struct Flattened {
    pub plane: Plane,
    /// 平面の座標 → 写真の画素。
    pub flat: Flat,
}

impl Photo {
    pub fn camera(&self) -> Option<Camera> {
        self.fit.as_ref().and_then(camera_of)
    }

    fn wide(&self) -> P2 {
        self.size.map(|v| v as f64)
    }

    /// 平面と写真の対応。`plane` を省くと、写真を合わせた平面（カメラなら正面）。
    pub fn flattened(
        &self,
        ctx: &Context,
        plane: Option<&PlaneRef>,
        offset: Option<f64>,
    ) -> Result<Flattened> {
        let front = PlaneRef::Plane("Front".into());
        match &self.fit {
            None => fail!(
                "写真 {} は、まだモデルに合わせていません（photo.align か photo.match）",
                self.id
            ),
            Some(Fit::Plane {
                plane: own,
                offset: height,
                points,
            }) => {
                let same = plane.is_none_or(|p| p == own) && offset.is_none_or(|o| (o - height).abs() < 1e-9);
                if !same {
                    fail!(
                        "写真 {} は、合わせた平面の上でしか正しくありません。ほかの平面で使うには、\
                         2 枚以上の写真で点を対応させてください（photo.match）",
                        self.id
                    );
                }
                let pairs: Vec<Pair> = points
                    .iter()
                    .map(|p| Pair {
                        plane: p.at,
                        photo: p.px,
                    })
                    .collect();
                Ok(Flattened {
                    plane: ctx.plane(own)?.raised(*height),
                    flat: Flat::fit(&pairs).map_err(told)?,
                })
            }
            Some(fit @ Fit::Camera { .. }) => {
                let plane = ctx.plane(plane.unwrap_or(&front))?.raised(offset.unwrap_or(0.0));
                let Some(camera) = camera_of(fit) else {
                    fail!("カメラがありません");
                };
                let flat = camera.flat(plane.origin, plane.x_dir, plane.y_dir());
                match flat.inverse() {
                    Some(_) => Ok(Flattened { plane, flat }),
                    None => fail!("この平面は、写真では真横から見えています"),
                }
            }
        }
    }
}

impl Photos {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.points.is_empty()
    }

    pub fn get(&self, id: &str) -> Result<&Photo> {
        match self.items.iter().find(|p| p.id == id) {
            Some(photo) => Ok(photo),
            None => fail!("写真 {id} はありません"),
        }
    }

    pub fn get_mut(&mut self, id: &str) -> Result<&mut Photo> {
        match self.items.iter_mut().find(|p| p.id == id) {
            Some(photo) => Ok(photo),
            None => fail!("写真 {id} はありません"),
        }
    }

    pub fn add(&mut self, path: &str, name: Option<&str>, focal35: Option<f64>) -> Result<String> {
        let facts = image::facts(&image::read(path)?)?;
        let used = |n: usize| self.items.iter().any(|p| p.id == format!("Photo{n}"));
        let id = format!("Photo{}", (1..).find(|&n| !used(n)).unwrap_or(1));
        if focal35.is_some_and(|f| !(5.0..2000.0).contains(&f)) {
            fail!("焦点距離は、35 mm 判に直した値（mm）で指定してください");
        }
        self.items.push(Photo {
            id: id.clone(),
            name: name.unwrap_or(paths::stem(path)).into(),
            file: paths::absolute_path(path),
            size: facts.size,
            focal: focal35
                .map(|f| image::focal_pixels(f, facts.size.map(|v| v as f64)))
                .or(facts.focal),
            fit: None,
            underlay: None,
        });
        Ok(id)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.get(id)?;
        self.items.retain(|p| p.id != id);
        for point in &mut self.points {
            point.px.shift_remove(id);
            if let Some(found) = &mut point.found {
                found.errors.shift_remove(id);
            }
        }
        self.points.retain(|p| !p.px.is_empty());
        Ok(())
    }

    /// 写真を、平面の上の点に合わせ、そこの下絵にする。
    pub fn align(
        &mut self,
        ctx: &Context,
        id: &str,
        plane: PlaneRef,
        offset: f64,
        points: Vec<Pin>,
    ) -> Result<()> {
        let photo = self.get_mut(id)?;
        photo.fit = Some(Fit::Plane {
            plane: plane.clone(),
            offset,
            points,
        });
        photo.flattened(ctx, None, None)?;
        let before = photo.underlay.take();
        photo.underlay = Some(Underlay {
            plane,
            offset,
            opacity: before.map_or(0.6, |u| u.opacity),
            shown: true,
            area: None,
        });
        // 写真どうしの対応からは外れる
        for point in &mut self.points {
            point.px.shift_remove(id);
        }
        self.points.retain(|p| !p.px.is_empty());
        Ok(())
    }

    /// 同じ点を写した写真から、カメラと点の位置を求める。前の対応は置き換える。
    pub fn match_points(&mut self, points: Vec<Point>) -> Result<Outcome> {
        let mut used: Vec<String> = Vec::new();
        for (i, point) in points.iter().enumerate() {
            if points[..i].iter().any(|p| p.name == point.name) {
                fail!("点の名前 {} が 2 つあります", point.name);
            }
            for id in point.px.keys() {
                self.get(id)?;
                if !used.contains(id) {
                    used.push(id.clone());
                }
            }
        }
        let shots: Vec<agentcad_photo::Photo> = used
            .iter()
            .map(|id| {
                let photo = self.get(id)?;
                Ok(agentcad_photo::Photo {
                    size: photo.wide(),
                    focal: photo.focal,
                })
            })
            .collect::<Result<_>>()?;
        let place = |id: &String| used.iter().position(|u| u == id);
        let marks: Vec<Mark> = points
            .iter()
            .map(|p| Mark {
                seen: p
                    .px
                    .iter()
                    .filter_map(|(id, px)| Some((place(id)?, *px)))
                    .collect(),
                known: p.at,
            })
            .collect();
        let solved = agentcad_photo::solve(&shots, &marks).map_err(told)?;
        for photo in &mut self.items {
            match used.iter().position(|id| *id == photo.id) {
                Some(n) => {
                    let Camera {
                        turn,
                        shift,
                        focal,
                        center,
                    } = solved.cameras[n];
                    if matches!(photo.fit, Some(Fit::Plane { .. })) {
                        photo.underlay = None;
                    }
                    photo.fit = Some(Fit::Camera {
                        turn,
                        shift,
                        focal,
                        center,
                    });
                }
                // 前の対応で求めたカメラは、もう座標が合わない
                None if photo.camera().is_some() => {
                    (photo.fit, photo.underlay) = (None, None);
                }
                None => {}
            }
        }
        self.points = points;
        for (point, placed) in self.points.iter_mut().zip(solved.marks) {
            point.found = placed.map(|m| Found {
                at: m.at,
                deviation: m.deviation.map(|d| Some(d).filter(|d| d.is_finite())),
                errors: point.px.keys().cloned().zip(m.errors).collect(),
                doubtful: m.doubtful,
            });
        }
        Ok(Outcome {
            error: solved.error,
            ambiguous: solved.ambiguous,
        })
    }

    /// 下絵や、直した写真を出す範囲の既定値（平面の座標）。写真に写っていて、合わせた点のまわり。
    pub fn area(&self, photo: &Photo, on: &Flattened) -> [f64; 4] {
        let around = |points: &[P2]| -> Option<[f64; 4]> {
            let ends = |k: usize| {
                let values = points.iter().map(|p| p[k]);
                values.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
            };
            let ((u0, u1), (v0, v1)) = (ends(0), ends(1));
            (!points.is_empty()).then_some([u0, v0, u1, v1])
        };
        let [w, h] = photo.wide();
        let back = on.flat.inverse();
        let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
        let corners: Vec<P2> = corners.iter().filter_map(|c| back?.apply(*c)).collect();
        // 4 隅のどれかが地平線の向こうなら、写っている範囲に限りは無い
        let seen = (corners.len() == 4).then(|| around(&corners)).flatten();
        let points: Vec<P2> = match &photo.fit {
            Some(Fit::Plane { points, .. }) if points.len() == 2 => vec![],
            Some(Fit::Plane { points, .. }) => points.iter().map(|p| p.at).collect(),
            _ => {
                let own = self.points.iter().filter(|p| p.px.contains_key(&photo.id));
                own.filter_map(|p| Some(on.plane.to_local(p.found.as_ref()?.at)))
                    .collect()
            }
        };
        let near = around(&points).map(|[u0, v0, u1, v1]| {
            let more = 0.6 * (u1 - u0).max(v1 - v0).max(1e-3);
            [u0 - more, v0 - more, u1 + more, v1 + more]
        });
        match (near, seen) {
            (Some(n), Some(s)) => {
                let both = [n[0].max(s[0]), n[1].max(s[1]), n[2].min(s[2]), n[3].min(s[3])];
                if both[0] < both[2] && both[1] < both[3] {
                    both
                } else {
                    n
                }
            }
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => [-50.0, -50.0, 50.0, 50.0],
        }
    }

    /// 写真を、CAD データ `path` の隣のフォルダ（`<名前>_photos`）に写す。位置情報などは除く。もうそこにあるものは、そのまま。
    /// 元の写真が見つからなければ、場所だけ覚えておく。
    pub fn store(&mut self, path: &str) -> Result<()> {
        let folder = format!("{}_photos", paths::without_extension(path));
        for photo in &mut self.items {
            if paths::is_same(&paths::folder(&photo.file), &folder) {
                continue;
            }
            let Ok(bytes) = image::read(&photo.file) else {
                continue;
            };
            let clean = image::without_shooting_info(&bytes)?;
            std::fs::create_dir_all(&folder)
                .map_err(|e| Error(format!("写真のフォルダを作れません: {folder}（{e}）")))?;
            let ext = if image::is_png(&bytes) { "png" } else { "jpg" };
            let name = |n: usize| match n {
                1 => format!("{}.{ext}", photo.id),
                n => format!("{}_{n}.{ext}", photo.id),
            };
            // 別の写真のファイルがもうあれば、上書きせずに名前を変える
            let mut n = 1;
            let file = loop {
                let file = paths::join(&folder, &name(n));
                match std::fs::read(&file) {
                    Ok(there) if there != clean => n += 1,
                    Ok(_) => break file,
                    Err(_) => {
                        crate::usd::write_file(&file, &clean)?;
                        break file;
                    }
                }
            };
            photo.file = file;
        }
        Ok(())
    }

    /// 保存するときの形（CAD データのフォルダからの相対パス）。
    pub fn relative_to(&self, folder: &str) -> Photos {
        let mut photos = self.clone();
        for photo in &mut photos.items {
            photo.file = paths::relative(&photo.file, folder);
        }
        photos
    }

    pub fn absolute_from(&mut self, folder: &str) {
        for photo in &mut self.items {
            photo.file = paths::join(folder, &photo.file);
        }
    }
}
