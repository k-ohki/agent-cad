//! 図面のテスト: 板 60×40×10 の上面（z = 10）に、直径 10・高さ 15 の円柱を載せたパート。

use std::f64::consts::PI;

use super::document::{anchor_point, Anchor, Detail, DimKind, NewSection, NewView, Scale, Side, ViewChange};
use super::render::{flatten, Item, Layer, Rendered, ViewLook};
use super::view::{project, At, Form, Frame};
use super::*;
use crate::curves2::distance;
use crate::error::Result;
use crate::geom::OtherEnd;
use crate::history::Undoable;
use crate::kernel::Kernel;
use crate::part::features::{ExtrudeFeature, SketchFeature};
use crate::part::{Feature, PlaneRef};
use crate::quat;
use crate::workspace::{Document, Workspace};

fn plate(ws: &mut Workspace) -> String {
    let id = ws.new_part("Plate");
    let part = ws.part_mut(&id).unwrap();
    let mut f = SketchFeature::on(PlaneRef::Plane("Front".into()));
    let corners = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]].map(|p| f.sketch.point(p));
    for i in 0..4 {
        f.sketch.line(&corners[i], &corners[(i + 1) % 4], false);
    }
    let base = part.add(Feature::new(f));
    let extrude = |sketch: String, distance: f64| {
        Feature::new(ExtrudeFeature {
            sketch,
            distance,
            ..ExtrudeFeature::default()
        })
    };
    part.add(extrude(base, 10.0));
    part.regenerate();
    let mut f = SketchFeature::on(PlaneRef::Face("Extrude1/end".into()));
    f.sketch.circle([20.0, 20.0], 5.0, false);
    let pin = part.add(Feature::new(f));
    part.add(extrude(pin, 15.0));
    part.regenerate();
    for f in part.features() {
        let status = &part.status[&f.id];
        assert_ne!(status.state, "error", "{status:?}");
    }
    id
}

/// 図面を作り、標準 3 面図を置く。
fn drawing(ws: &mut Workspace, model: &str, scale: Scale) -> (String, Vec<String>) {
    let id = ws.new_drawing(model).unwrap();
    let d = ws.drawing(&id).unwrap();
    d.set_sheet(None, None, Some(scale)).unwrap();
    let views = d.standard_views(true).unwrap();
    (id, views)
}

const FULL: Scale = Scale(1.0, 1.0);

fn view<'a>(r: &'a Rendered, id: &str) -> &'a ViewLook {
    r.views.iter().find(|v| v.id == id).unwrap()
}

fn drawn(v: &ViewLook, layer: Layer) -> Vec<[f64; 4]> {
    let lines = v.drawn.items.iter().filter_map(|i| match i {
        Item::Lines { layer: l, segs } if *l == layer => Some(segs),
        _ => None,
    });
    lines.flatten().copied().collect()
}

fn total(segs: impl IntoIterator<Item = [f64; 4]>) -> f64 {
    segs.into_iter()
        .map(|[a, b, c, d]| distance([a, b], [c, d]))
        .sum()
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} ≠ {b}");
}

fn same_box(a: [f64; 4], b: [f64; 4]) {
    (0..4).for_each(|k| near(a[k], b[k], 1e-6));
}

/// 図の上の点 `p` にいちばん近い頂点のスナップ先。
fn corner(v: &ViewLook, p: P2) -> Anchor {
    let snaps = v.drawn.snaps.iter().filter(|s| s.kind == At::Vertex);
    let found = snaps
        .min_by(|a, b| distance(a.p, p).total_cmp(&distance(b.p, p)))
        .unwrap();
    Anchor {
        src: found.src.clone(),
        hint: Some(found.w),
        other: OtherEnd(None),
    }
}

#[test]
fn lines_behind_the_part_are_hidden() {
    let mut ws = Workspace::new(Kernel::Prism);
    let id = plate(&mut ws);
    let mesh = ws.mesh(&id).unwrap();
    let owner = mesh.edge_of_segment.iter().map(|&e| i64::from(e));
    let shapes = agentcad_core::polyline::edge_shapes(owner.zip(mesh.edges.iter().copied()));
    let of = |name: &str| project(&mesh, Frame::by_name(name).unwrap(), &shapes, None);
    let length = |g: &view::ViewGeometry, hidden: bool| {
        total(g.lines.iter().filter(|l| l.hidden == hidden).map(|l| l.seg))
    };
    let front = of("front");
    same_box(front.bbox, [0.0, 0.0, 60.0, 40.0]);
    near(length(&front, false), 200.0 + 10.0 * PI, 1.0);
    let circle = front
        .edges
        .iter()
        .find(|e| matches!(e.form, Form::Circle { .. }))
        .unwrap();
    let Form::Circle { c, r } = circle.form else {
        unreachable!()
    };
    assert!(circle.whole && distance(c, [20.0, 20.0]) < 1e-6 && (r - 5.0).abs() < 1e-6);
    // 背面から見ると、円柱は板に隠れる
    let back = of("back");
    near(length(&back, true), 10.0 * PI, 0.6);
    near(length(&back, false), 200.0, 1.0);
    // 平面図: 輪郭線（円柱の両端の母線）が出る。上は奥
    let top = of("top");
    same_box(top.bbox, [0.0, -25.0, 60.0, 0.0]);
    near(length(&top, false), 180.0, 2.0);
}

#[test]
fn projected_views_stay_aligned() {
    let mut ws = Workspace::new(Kernel::Prism);
    let model = plate(&mut ws);
    let (id, views) = drawing(&mut ws, &model, FULL);
    let d = ws.drawing(&id).unwrap();
    assert_eq!(d.auto_scale().unwrap(), Scale(2.0, 1.0));
    let at = |d: &Drawing, i: usize| {
        let v = d.view(&views[i]).unwrap();
        [v.x, v.y]
    };
    let labels: Vec<_> = views.iter().map(|v| d.view(v).unwrap().frame.label()).collect();
    assert_eq!(labels, ["正面図", "平面図", "右側面図"]);
    let (f, t, r) = (at(d, 0), at(d, 1), at(d, 2));
    assert!(t[0] == f[0] && t[1] > f[1] && r[1] == f[1] && r[0] > f[0]);
    d.move_view(&views[1], t[0] + 30.0, t[1] + 7.0).unwrap();
    assert_eq!(at(d, 1), [f[0], t[1] + 7.0]);
    d.move_view(&views[0], f[0] + 10.0, f[1] - 5.0).unwrap();
    assert_eq!(
        (at(d, 1), at(d, 2)),
        ([f[0] + 10.0, t[1] + 7.0], [r[0], f[1] - 5.0])
    );
    let failed = d.transaction("削除", |d| d.delete(&[views[0].clone(), "nope".into()]));
    assert!(failed.is_err() && d.view(&views[0]).is_ok());
}

#[test]
fn dimensions_follow_the_model() {
    let mut ws = Workspace::new(Kernel::Prism);
    let model = plate(&mut ws);
    let (id, views) = drawing(&mut ws, &model, FULL);
    let d = ws.drawing(&id).unwrap();
    let front = view(&d.render("Plate", false), &views[0]).clone();
    let ends = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0]].map(|p| corner(&front, p));
    let [a, b, c] = &ends;
    let mut add =
        |a: &Anchor, b: Option<&Anchor>, pos| d.add_dim(&views[0], a.clone(), b.cloned(), pos, None).unwrap();
    let first = add(a, Some(b), [30.0, -10.0]);
    add(b, Some(c), [72.0, 20.0]);
    add(a, Some(c), [20.0, 25.0]);
    let depth = add(a, Some(b), [30.0, -20.0]);
    let circle = front.drawn.edges.iter().find_map(|e| match e {
        render::EdgeLook::Circle { name, .. } => Some(format!("edge:{name}")),
        _ => None,
    });
    let circle = Anchor {
        src: circle.unwrap(),
        hint: None,
        other: OtherEnd(None),
    };
    add(&circle, None, [35.0, 35.0]);
    let texts = |r: &Rendered| r.dims.iter().map(|d| d.text.clone()).collect::<Vec<_>>();
    assert_eq!(
        texts(&d.render("Plate", false)),
        ["60", "40", "72.11", "60", "Ø10"]
    );
    assert!(d.add_dim(&views[1], circle, None, [0.0; 2], None).is_err()); // 正面を向いていない円
    d.delete(&[depth]).unwrap();
    // 番号だけが変わったエッジには付け替える。位置も違えば、参照切れのまま（D80）
    let renumber = |d: &mut Drawing, hint: Option<[f64; 3]>| {
        let DimKind::Linear { a, .. } = &mut d.dim_mut(&first).unwrap().kind else {
            unreachable!()
        };
        a.src = a.src.replacen('|', "#3|", 1);
        a.hint = hint.or(a.hint);
        a.src.clone()
    };
    renumber(d, None);
    assert!(!d.render("Plate", false).dims[0].dangling);
    let DimKind::Linear { a: now, .. } = &d.dim_mut(&first).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(now, a);
    renumber(d, Some([1.0, 2.0, 3.0]));
    assert!(d.render("Plate", false).dims[0].dangling);
    // ビューを消すと、寸法も消える
    d.delete(&views[..1]).unwrap();
    assert!(d.definition.dims.is_empty() && d.view(&views[1]).unwrap().parent.is_none());
}

/// 短いエッジが自分の長さより大きく動いても、寸法は同じ側の端に付いたまま。
#[test]
fn a_dimension_stays_at_its_end_of_a_short_edge() {
    let at = |x: f64| [x, 0.0, 0.0];
    let (hint, other) = (at(100.0), OtherEnd(Some(at(95.0))));
    for points in [[at(115.0), at(120.0)], [at(120.0), at(115.0)]] {
        let (p, far) = anchor_point(&points, At::Vertex, hint, other).unwrap();
        assert_eq!((p, far.0), (at(120.0), Some(at(115.0))));
    }
    // 反対の端を覚えていない、以前のファイルでは近いほう
    let (p, _) = anchor_point(&[at(95.0), at(100.0)], At::Vertex, hint, OtherEnd(None)).unwrap();
    assert_eq!(p, at(100.0));
}

fn sectioned(d: &mut Drawing, parent: &str, side: Side, line: [P2; 2], uncut: &[&str]) -> Result<String> {
    d.add_view(NewView {
        parent: Some(parent.into()),
        side: Some(side),
        section: Some(NewSection {
            line,
            uncut: Some(uncut.iter().map(|s| s.to_string()).collect()),
            hatch: Some(2.0),
        }),
        ..NewView::default()
    })
}

#[test]
fn a_section_shows_the_cut_face() {
    let mut ws = Workspace::new(Kernel::Prism);
    let model = plate(&mut ws);
    let (id, views) = drawing(&mut ws, &model, FULL);
    let d = ws.drawing(&id).unwrap();
    let line = [[20.0, -5.0], [20.0, 45.0]]; // 円柱の中心を通る縦の線
    assert!(sectioned(d, &views[0], Side::Up, line, &[])
        .unwrap_err()
        .0
        .contains("平行"));
    let cut = sectioned(d, &views[0], Side::Right, line, &[]).unwrap();
    let r = d.render("Plate", false);
    let v = view(&r, &cut);
    assert_eq!((v.label.as_str(), v.y), ("断面 A-A", view(&r, &views[0]).y));
    // 切り口 = 板 10×40 + 円柱 15×10。ハッチングの長さの合計 × 間隔 ≒ 面積
    near(total(drawn(v, Layer::Hatch)) * 2.0, 550.0, 17.0);
    let xs: Vec<f64> = drawn(v, Layer::Section)
        .iter()
        .flat_map(|s| [s[0], s[2]])
        .collect();
    near(xs.iter().copied().fold(f64::INFINITY, f64::min), -25.0, 1e-6);
    assert!(total(drawn(view(&r, &views[0]), Layer::Center)) >= 50.0); // 切断線
    let moved = ViewChange {
        plane: Some(50.0),
        ..ViewChange::default()
    };
    d.transaction("ビューを変更", |d| d.set_view(&cut, moved))
        .unwrap();
    let section = d.view(&cut).unwrap().section.clone().unwrap();
    near(section.line[0][0], 50.0, 1e-9);
    near(
        total(drawn(view(&d.render("Plate", false), &cut), Layer::Section)),
        100.0,
        1e-6,
    );
    d.undo();
    near(d.view(&cut).unwrap().section.as_ref().unwrap().plane, 20.0, 1e-9);
    // 斜めの切断線: 切り口は実長で、親とそろえない
    let oblique = sectioned(d, &views[0], Side::Up, [[0.0, 0.0], [60.0, 40.0]], &[]).unwrap();
    assert!(d.view(&oblique).unwrap().side.is_none());
    let r = d.render("Plate", false);
    let [x0, _, x1, _] = view(&r, &oblique).drawn.bbox;
    near(x1 - x0, 60f64.hypot(40.0), 1e-3);
}

#[test]
fn a_detail_is_twice_as_large() {
    let mut ws = Workspace::new(Kernel::Prism);
    let model = plate(&mut ws);
    let (id, views) = drawing(&mut ws, &model, FULL);
    let d = ws.drawing(&id).unwrap();
    let detail = d.add_view(NewView {
        parent: Some(views[0].clone()),
        detail: Some(Detail {
            center: [0.0, 0.0],
            r: 10.0,
        }),
        ..NewView::default()
    });
    let detail = detail.unwrap();
    let r = d.render("Plate", false);
    let v = view(&r, &detail);
    assert_eq!((v.label.as_str(), v.scale), ("詳細 A", Some(Scale(2.0, 1.0))));
    near(total(drawn(v, Layer::Visible)), 40.0, 1e-6);
    same_box(v.drawn.bbox, [-20.0, -20.0, 20.0, 20.0]);
}

#[test]
fn an_assembly_is_cut_part_by_part_and_saved_with_its_parts() {
    let dir = std::env::temp_dir().join(format!("agentcad-drawing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut ws = Workspace::new(Kernel::Prism);
    let part = plate(&mut ws);
    let pair = ws.new_assembly("Pair");
    let a = ws.assembly(&pair).unwrap();
    for (name, x) in [("板<1>", 0.0), ("板<2>", 70.0)] {
        a.add(name, &part, [x, 0.0, 0.0], quat::IDENTITY, None);
    }
    let (id, views) = drawing(&mut ws, &pair, FULL);
    let d = ws.drawing(&id).unwrap();
    assert_eq!(d.components(), ["板<1>", "板<2>"]);
    let line = [[-5.0, 20.0], [140.0, 20.0]];
    let cut = sectioned(d, &views[0], Side::Up, line, &[]).unwrap();
    let r = d.render("Pair", false);
    for s in drawn(view(&r, &cut), Layer::Hatch) {
        assert_eq!((s[2] - s[0]) * (s[3] - s[1]) > 0.0, s[0] < 65.0); // 部品ごとに向きが違う
    }
    let spared = sectioned(d, &views[0], Side::Up, line, &["板<2>"]).unwrap();
    let r = d.render("Pair", false);
    assert!(drawn(view(&r, &spared), Layer::Hatch).iter().all(|s| s[0] < 65.0));
    near(view(&r, &spared).drawn.bbox[2], 130.0, 1e-3);
    assert!(sectioned(d, &views[0], Side::Up, line, &["nope"]).is_err());

    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    assert!(ws.save(&id, Some(&path("Pair"))).is_err()); // モデルと同じ名前
    let saved = ws.save(&id, Some(&path("Pair_drw"))).unwrap();
    assert_eq!(saved.saved.len(), 3);
    let mut again = Workspace::new(Kernel::Prism);
    let copy = again.open(&saved.path).unwrap();
    assert!(!again.entry(&copy).unwrap().is_modified());
    let reopened = again.drawing(&copy).unwrap().render("Pair", true);
    let fresh = ws.drawing(&id).unwrap().render("Pair", true);
    assert_eq!(flatten(&reopened, 1.0, true), flatten(&fresh, 1.0, true));
    // モデルを閉じると、図枠だけになる
    let Document::Drawing(d) = &again.entry(&copy).unwrap().doc else {
        unreachable!()
    };
    let model = d.definition.model.clone();
    again.close(&model);
    let r = again.drawing(&copy).unwrap().render("Pair", false);
    assert!(r.error.is_some() && r.views.is_empty() && !r.sheet.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}
