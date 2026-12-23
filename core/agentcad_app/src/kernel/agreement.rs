//! 自前のカーネルと solidcore の答え合わせ（`docs/KERNEL.md` 5 章）。
//!
//! 作例のスケッチを両方で押し出し、体積・エッジの隣り合い・面の由来を比べる。置き換えの進み具合もここで分かる。
//! `cargo test -p agentcad-app agreement -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::*;
use crate::geom::standard_plane;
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
    files.retain(|p| p.extension().is_some_and(|e| e == "usda"));
    files.sort();
    files
}

/// 1 つの断面の答え合わせ。`Ok(理由)` は、自前のカーネルがまだできないもの。
fn compare(profile: &Profile) -> std::result::Result<&'static str, String> {
    let own = Kernel::Brep.extrude(profile, 7.0);
    let other = Kernel::Solidcore.extrude(profile, 7.0);
    let (own, other) = match (own, other) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) if e.0.contains("スプライン") => return Ok("スプライン"),
        (Err(e), _) if e.0.contains("自分と交わる輪郭") => return Ok("自分と交わる輪郭"),
        (Err(e), _) if e.0.contains("接する輪郭") => return Ok("重なる輪郭・接する輪郭"),
        (Err(a), Err(_)) => return Err(format!("両方とも断った: {a}")),
        (Err(e), Ok(_)) => return Err(format!("自前だけが断った: {e}")),
        (Ok(_), Err(e)) => return Err(format!("solidcore だけが断った: {e}")),
    };
    let (a, b) = (own.shape.volume().unwrap(), other.shape.volume().unwrap());
    if (a - b).abs() > 1e-6 * b {
        return Err(format!("体積 {a} / {b}"));
    }
    // solidcore の側は、同じ曲面で隣り合う面を 1 枚にまとめる。だから由来の名前は、自前のほうが多いことだけがある
    let names = |m: &Made| -> BTreeSet<String> { m.history.iter().map(|o| format!("{o:?}")).collect() };
    match names(&other).is_subset(&names(&own)) {
        true if own.shape.faces().len() == other.shape.faces().len() => Ok("一致"),
        true => Ok("一致（まとめ方だけ違う）"),
        false => Err("面の由来が違う".into()),
    }
}

#[test]
#[ignore = "作例のスケッチを全部押し出す（release で流す）"]
fn both_kernels_agree_on_every_sample_sketch() {
    let files = samples();
    assert!(!files.is_empty());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let results: Vec<(PathBuf, usize, std::result::Result<&str, String>)> = std::thread::scope(|scope| {
        let run = |w: usize| {
            let mine = files.iter().skip(w).step_by(workers);
            let each = |f: &PathBuf| {
                let found = profiles(f).into_iter().enumerate();
                found
                    .map(|(i, p)| (f.clone(), i, compare(&p)))
                    .collect::<Vec<_>>()
            };
            mine.flat_map(each).collect::<Vec<_>>()
        };
        let handles: Vec<_> = (0..workers).map(|w| scope.spawn(move || run(w))).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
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
