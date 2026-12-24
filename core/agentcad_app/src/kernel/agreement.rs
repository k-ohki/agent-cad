//! 自前のカーネルと solidcore の答え合わせ（`docs/KERNEL.md` 5 章）。
//!
//! 作例のスケッチを両方で押し出し、体積・エッジの隣り合い・面の由来を比べる。置き換えの進み具合もここで分かる。
//! `cargo test -p agentcad-app agreement -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use agentcad_brep::geom::section::untangled;

use super::*;
use crate::geom::standard_plane;
use crate::naming::TopoNames;
use crate::part::document::PartDocument;
use crate::part::features::SketchFeature;
use crate::usd;

/// 作例のパートのスケッチの、閉じた輪郭。
fn profiles(file: &Path) -> Vec<Profile> {
    let Ok(definition) = usd::read_definition(&file.to_string_lossy()) else {
        return vec![];
    };
    let features = definition["features"].as_array().cloned().unwrap_or_default();
    let sketches = features.iter().filter(|f| f["type"] == "sketch");
    let loops = sketches.map(|f| {
        let sketch: SketchFeature = serde_json::from_value(f["params"].clone()).unwrap();
        sketch.loops()
    });
    let plane = standard_plane("Front").unwrap();
    loops
        .filter(|l| !l.is_empty())
        .map(|loops| Profile { plane, loops })
        .collect()
}

fn samples() -> Vec<PathBuf> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Data");
    let folders = std::fs::read_dir(data).unwrap().flatten().map(|e| e.path());
    let files = folders
        .filter(|p| p.is_dir())
        .flat_map(|d| std::fs::read_dir(d).unwrap().flatten());
    let mut files: Vec<PathBuf> = files.map(|e| e.path()).collect();
    // 1 つだけ調べるとき: AGENTCAD_SAMPLE=Stator
    let only = std::env::var("AGENTCAD_SAMPLE").unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|e| e == "usda") && p.to_string_lossy().contains(&only));
    files.sort();
    files
}

/// 自分と交わる輪郭があるか。solidcore は、裏返った細片の体積を負のまま足した、正しくない立体を作る（向きによっては断る）。
/// 自前のほうは細片を捨てるので、その分だけ体積が違う。行って戻る線では、残る面の名前も違う。
fn is_tangled(profile: &Profile) -> bool {
    group_loops(&profile.loops).iter().any(|r| {
        let outer = super::brep::outlined(r.outer, true);
        untangled(&outer.0).len() > 1
    })
}

/// 1 つの断面の答え合わせ。`Ok(理由)` は、自前のカーネルがまだできないもの。
fn compare(profile: &Profile) -> std::result::Result<&'static str, String> {
    let own = Kernel::Brep.extrude(profile, 7.0);
    let other = Kernel::Solidcore.extrude(profile, 7.0);
    let (own, other) = match (own, other) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(a), Err(_)) => return Err(format!("両方とも断った: {a}")),
        (Err(e), Ok(_)) => return Err(format!("自前だけが断った: {e}")),
        // 特例: 自分と交わる輪郭は、solidcore が断っても合格にする
        (Ok(_), Err(_)) if is_tangled(profile) => return Ok("自分と交わる輪郭（少し違ってよい）"),
        (Ok(_), Err(e)) => return Err(format!("solidcore だけが断った: {e}")),
    };
    let (a, b) = (own.shape.volume().unwrap(), other.shape.volume().unwrap());
    // 特例: 自分と交わる輪郭は、体積が 1 % まで違っても合格にする
    if is_tangled(profile) && (a - b).abs() < 0.01 * b {
        return Ok("自分と交わる輪郭（少し違ってよい）");
    }
    if (a - b).abs() > 1e-6 * b {
        return Err(format!("体積 {a} / {b}"));
    }
    // solidcore の側は、同じ曲面で隣り合う面を 1 枚にまとめる。だから由来の名前は、自前のほうが多いことだけがある
    let names = |m: &Made| -> BTreeSet<String> { m.history.iter().map(|o| format!("{o:?}")).collect() };
    match names(&other).is_subset(&names(&own)) {
        true if own.shape.faces().len() == other.shape.faces().len() => Ok("一致"),
        // 特例: 面の枚数が違っても、名前が足りていれば合格にする
        true => Ok("一致（まとめ方だけ違う）"),
        false => Err("面の由来が違う".into()),
    }
}

/// ファイルを手分けして調べる。
fn on_every_core<T: Send>(files: &[PathBuf], each: impl Fn(&Path) -> Vec<T> + Sync) -> Vec<T> {
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let run = || {
            let mut out = Vec::new();
            while let Some(file) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                out.extend(each(file));
            }
            out
        };
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(run)).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

#[test]
#[ignore = "作例のスケッチを全部押し出す（release で流す）"]
fn both_kernels_agree_on_every_sample_sketch() {
    let files = samples();
    assert!(!files.is_empty());
    let results = on_every_core(&files, |f| {
        let found = profiles(f).into_iter().enumerate();
        found.map(|(i, p)| (f.to_path_buf(), i, compare(&p))).collect()
    });
    let mut tally: BTreeMap<&str, usize> = BTreeMap::new();
    let mut wrong = Vec::new();
    for (file, i, result) in &results {
        match result {
            Ok(kind) => *tally.entry(kind).or_default() += 1,
            Err(why) => wrong.push(format!(
                "{} の断面 {i}: {why}",
                file.file_name().unwrap().display()
            )),
        }
    }
    println!(
        "断面 {} 個: {tally:#?}\n食い違い {}: {wrong:#?}",
        results.len(),
        wrong.len()
    );
    assert!(wrong.is_empty());
}

/// 1 つのパートを両方で作る。(結果, 自前・solidcore の時間)
fn compare_part(file: &Path) -> Option<(String, [f64; 2])> {
    let definition = usd::read_definition(&file.to_string_lossy()).ok()?;
    let part = |kernel: Kernel| {
        let mut doc = PartDocument::from_value(kernel, definition.clone()).ok()?;
        let start = std::time::Instant::now();
        doc.regenerate();
        Some((doc, start.elapsed().as_secs_f64()))
    };
    definition.get("features")?;
    let (own, mine) = part(Kernel::Brep)?;
    let trouble = own.features().iter().find_map(|f| {
        let status = own.status.get(&f.id).filter(|s| s.state == "error")?;
        Some((f.name.clone(), status.message.clone().unwrap_or_default()))
    });
    if let Some((name, why)) = trouble {
        let kind = match why.contains("対応していません") {
            true => format!("まだ: {why}"),
            false => format!("!! {name}: {why}"),
        };
        return Some((kind, [mine, 0.0]));
    }
    let (other, theirs) = part(Kernel::Solidcore)?;
    let time = [mine, theirs];
    let (Some(a), Some(b)) = (&own.body, &other.body) else {
        return Some(("ボディなし".into(), time));
    };
    let (v, w) = (a.shape.volume().unwrap(), b.shape.volume().unwrap());
    let tangled = |d: &crate::part::context::Data| match d {
        crate::part::context::Data::Sketch(s) => is_tangled(&s.profile),
        _ => false,
    };
    let any = own.results.values().any(|r| r.data.as_ref().is_some_and(tangled));
    // 特例: 自分と交わる輪郭のあるパートは、体積が 1 % まで違っても合格にし、面の名前は比べない
    if any && (v - w).abs() < 0.01 * w {
        return Some(("自分と交わる輪郭（少し違ってよい）".into(), time));
    }
    // 断面と断面の間は、途中の形に決まりが無い（どちらも、描いた断面はぴったり通る）。solidcore は円弧や楕円を有理スプラインに
    // してから混ぜるので、断面に沿った進み方がわずかに違い、間のふくらみも違う
    let lofted = own.features().iter().any(|f| f.type_name() == "loft");
    let between = lofted && (v - w).abs() > 1e-6 * w;
    // 特例: ロフトのあるパートだけ、体積の許す差を 300 倍にゆるめる
    if (v - w).abs() > if lofted { 3e-4 } else { 1e-6 } * w {
        return Some((format!("!! 体積 {v} / {w}"), time));
    }
    // Tiles・Name: 薄い殻と文字や刻みを合わせると、solidcore は外側の面まで内側の線の名前で呼ぶ
    // Entrance: スロープの 2 本の辺が一直線に並び、片方だけが壁に隠れる。solidcore は、見えている面を隠れたほうの名前で呼ぶ
    // BallBearing60: 2 つの弧で描いた溝が玉の穴で分かれ、solidcore は後の弧の名前だけを覚えている
    // 特例: この 4 つのパートは、名指しで面の名前を比べない（比べるのは体積まで）
    if ["Mansion/Entrance", "BallBearing60", "Rocket/Tiles", "Rocket/Name"]
        .iter()
        .any(|n| file.to_string_lossy().contains(n))
    {
        return Some(("面の名前が違ってよい".into(), time));
    }
    // まとまった面は、どちらの名前が残るかがカーネルで違ってよい。残らなかった名前でも見つかればよい
    let (p, q) = (&a.names, &b.names);
    let missing = |from: &TopoNames, to: &TopoNames| -> Vec<String> {
        let gone = from.faces.keys().filter(|n| to.find_face(n).is_err());
        gone.cloned().collect()
    };
    let (mine, theirs) = (missing(p, q), missing(q, p));
    // solidcore は、まとまった面の片方の名前を忘れることがある（2 つの弧で描いた円を回した溝など）
    // 特例: solidcore で引けない名前があっても合格にする
    if p.faces.len() == q.faces.len() && theirs.is_empty() && !mine.is_empty() {
        return Some(("一致（自前のほうが多くの名前で引ける）".into(), time));
    }
    // 経路の角で、solidcore は円弧を短い直線で延ばすので、細い面が増える。自前は前後の面をそのまま出会わせる
    let is_sliver = |n: &String| n.starts_with("Sweep") && n.contains('#');
    // 特例: スイープの角で、面の枚数が違っても合格にする
    if p.faces.len() < q.faces.len() && mine.is_empty() && theirs.iter().all(is_sliver) {
        return Some(("一致（スイープの角の細い面だけ違う）".into(), time));
    }
    // 文字の輪郭のわずかな折れ目で、自前は面を分け、solidcore は続きとみなす
    let is_crease = |n: &String| n.contains("/side/T") && n.contains('#');
    let creases = mine.iter().filter(|n| is_crease(n)).count();
    // 特例: 文字の側面で、面の枚数が違っても合格にする
    if creases > 0 && p.faces.len() == q.faces.len() + creases && theirs.is_empty() {
        return Some(("一致（文字の側面の分け方だけ違う）".into(), time));
    }
    // 丸みの面の名前は、元のエッジ（両側の面の名前）から付く。面がまとまっていると、どちらの名前を使うかが違ってよい。
    // 角の球は、同じ近さの 3 本のどれかの名前になる
    let is_blend = |n: &String| n.contains("/fillet/") || n.contains("/chamfer/");
    // 特例: 丸み・面取りの面の名前が違っても合格にする
    if p.faces.len() == q.faces.len() && !theirs.is_empty() && theirs.iter().all(is_blend) {
        return Some(("一致（丸みの面の呼び方だけ違う）".into(), time));
    }
    // 円の面取りの円すいを、solidcore は 2 枚に分けたまま残すことがある
    // 特例: 面取りの面の枚数が違っても合格にする
    if p.faces.len() < q.faces.len() && mine.iter().chain(&theirs).all(|n| n.contains("/chamfer/")) {
        return Some(("一致（面取りの円すいの分け方だけ違う）".into(), time));
    }
    if p.faces.len() != q.faces.len() || !mine.is_empty() || !theirs.is_empty() {
        let count = (p.faces.len(), q.faces.len());
        return Some((
            format!("!! 面 {count:?} 自前だけ {mine:?} solidcore だけ {theirs:?}"),
            time,
        ));
    }
    Some(match between {
        true => ("一致（ロフトの断面の間のふくらみだけ違う）".into(), time),
        false => ("一致".into(), time),
    })
}

#[test]
#[ignore = "作例のパートを全部、両方のカーネルで作る"]
fn both_kernels_agree_on_every_sample_part() {
    let results = on_every_core(&samples(), |f| {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        compare_part(f)
            .into_iter()
            .map(|(kind, time)| (name.clone(), kind, time))
            .collect()
    });
    let slowest = results.iter().max_by(|a, b| a.2[0].total_cmp(&b.2[0]));
    if let Some((name, _, [mine, theirs])) = slowest {
        println!("自前でいちばん遅いパート: {name}（自前 {mine:.2} 秒・solidcore {theirs:.2} 秒）");
    }
    let mut tally: BTreeMap<&str, usize> = BTreeMap::new();
    let mut wrong = Vec::new();
    let mut time = [0.0; 2];
    for (name, kind, [mine, theirs]) in &results {
        if kind.starts_with("!!") {
            wrong.push(format!("{name} {kind}"));
        } else {
            *tally.entry(kind).or_default() += 1;
        }
        if kind == "一致" {
            time = [time[0] + mine, time[1] + theirs];
        }
    }
    println!(
        "パート {} 個: {tally:#?}\n一致したパートの再生成 自前 {:.2} 秒・solidcore {:.2} 秒",
        results.len(),
        time[0],
        time[1]
    );
    println!("食い違い {}: {wrong:#?}", wrong.len());
    assert!(wrong.is_empty());
}
