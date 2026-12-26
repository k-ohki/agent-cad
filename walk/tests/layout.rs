//! ウォークスルーで保存した配置を、アセンブリに読み込む。姿勢は、動かした量から計算した値と比べる。

use agentcad_app::api::{Api, Extras};
use agentcad_app::kernel::Kernel;
use agentcad_app::workspace::Workspace;
use agentcad_walk::layout;
use serde_json::{json, Value};

struct Room {
    api: Api,
    doc: String,
    file: std::path::PathBuf,
}

impl Room {
    /// 固定の床と、椅子・机・ランプ（台に傘がロックの合致で付く）・花瓶。
    fn new(name: &str) -> Room {
        let mut api = Api::new(Workspace::new(Kernel::by_name("brep").unwrap()));
        api.extras = Extras {
            exporters: vec![],
            importers: vec![(layout::EXTENSION, layout::import)],
        };
        let file = std::env::temp_dir().join(format!("agentcad-{name}-{}.layout", std::process::id()));
        let mut room = Room {
            api,
            doc: String::new(),
            file,
        };
        let part = room.call("doc.demo", json!({}))["doc"].clone();
        room.doc = room.text("asm.new", json!({"name": "部屋"}), "doc");
        for (name, x) in [
            ("床", 0.0),
            ("椅子", 1000.0),
            ("机", 2000.0),
            ("台", 3000.0),
            ("傘", 3000.0),
            ("花瓶", 4000.0),
        ] {
            let y = if name == "傘" { 500.0 } else { 0.0 };
            let at = json!({"doc": room.doc, "part": part, "name": name, "position": [x, y, 0.0], "fixed": name == "床"});
            room.call("asm.add", at);
        }
        let refs = json!([["台<1>", "Origin"], ["傘<1>", "Origin"]]);
        let doc = room.doc.clone();
        room.call(
            "asm.mate",
            json!({"doc": doc, "type": "lock", "a": refs[0], "b": refs[1]}),
        );
        room
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        serde_json::from_str(&self.api.call(method, params).unwrap()).unwrap()
    }

    fn text(&mut self, method: &str, params: Value, key: &str) -> String {
        self.call(method, params)[key].as_str().unwrap().to_owned()
    }

    fn import(&mut self, parts: Value, removed: Value) -> Result<Value, String> {
        let file =
            json!({"format": "agentcad.layout/1", "title": "部屋", "parts": parts, "removed": removed});
        self.import_text(&file.to_string())
    }

    fn import_text(&mut self, text: &str) -> Result<Value, String> {
        std::fs::write(&self.file, text).unwrap();
        let params = json!({"doc": self.doc, "path": self.file});
        let answer = self.api.call("doc.import", params).map_err(|e| e.0)?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// 部品の名前と位置。
    fn places(&mut self) -> Vec<(String, [f64; 3])> {
        let doc = self.doc.clone();
        let a = self.api.ws.assembly(&doc).unwrap();
        let places = a.definition.components.values();
        places.map(|c| (c.id.clone(), c.position)).collect()
    }

    fn mates(&mut self) -> usize {
        let doc = self.doc.clone();
        self.api.ws.assembly(&doc).unwrap().definition.mates.len()
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

const STILL: [f64; 4] = [1.0, 0.0, 0.0, 0.0];

#[test]
fn a_layout_moves_copies_and_removes_in_one_step() {
    let mut room = Room::new("all");
    let before = room.places();
    let half = std::f64::consts::FRAC_1_SQRT_2; // 90° の半分の sin・cos
    let turned = [half, 0.0, half, 0.0];
    let parts = json!([
        {"name": "椅子<1>", "copy": 0, "position": [1500.0, 0.0, 700.0], "rotation": turned},
        {"name": "椅子<1>", "copy": 1, "position": [1800.0, 0.0, 700.0], "rotation": STILL},
        {"name": "机<1>", "copy": 0, "position": [2000.0, 0.0, 0.0], "rotation": STILL},
        {"name": "台<1>", "copy": 0, "position": [3000.0, 0.0, 0.0], "rotation": STILL},
        {"name": "傘<1>", "copy": 0, "position": [3000.0, 500.0, 0.0], "rotation": STILL},
        {"name": "台<1>", "copy": 1, "position": [3000.0, 0.0, 900.0], "rotation": STILL},
        {"name": "傘<1>", "copy": 1, "position": [3000.0, 500.0, 900.0], "rotation": STILL},
    ]);
    let answer = room.import(parts.clone(), json!(["花瓶<1>"])).unwrap();
    assert_eq!(answer["summary"], "動かした部品 1・複製 3・片付けた部品 1");
    assert_eq!(answer["notes"], json!([]));
    let expected = [
        ("床<1>", [0.0, 0.0, 0.0]),
        ("椅子<1>", [1500.0, 0.0, 700.0]),
        ("机<1>", [2000.0, 0.0, 0.0]),
        ("台<1>", [3000.0, 0.0, 0.0]),
        ("傘<1>", [3000.0, 500.0, 0.0]),
        ("椅子<2>", [1800.0, 0.0, 700.0]),
        ("台<2>", [3000.0, 0.0, 900.0]),
        ("傘<2>", [3000.0, 500.0, 900.0]),
    ];
    let expected = expected.map(|(id, at)| (id.to_owned(), at)).to_vec();
    assert_eq!(room.places(), expected);
    // 複製した台と傘も、元と同じ合致でつながる
    assert_eq!(room.mates(), 2);
    let doc = room.doc.clone();
    let together = room.call("asm.group", json!({"doc": doc, "comp": "傘<2>"}))["comps"].clone();
    assert_eq!(together, json!(["傘<2>", "台<2>"]));

    // もう一度読み込んでも、複製は増えない
    let again = room.import(parts, json!([])).unwrap();
    assert_eq!(again["summary"], "今の配置と同じです");
    assert_eq!(room.places().len(), 8);

    // 元に戻す 1 回で、全部戻る
    room.call("edit.undo", json!({"doc": doc}));
    assert_eq!(room.places(), before);
    assert_eq!(room.mates(), 1);
}

#[test]
fn what_cannot_be_applied_is_told() {
    let mut room = Room::new("notes");
    let at = |name: &str| json!({"name": name, "copy": 0, "position": [10.0, 0.0, 0.0], "rotation": STILL});
    let answer = room
        .import(json!([at("床<1>"), at("本棚<1>"), at("椅子<1>")]), json!([]))
        .unwrap();
    assert_eq!(answer["summary"], "動かした部品 1・複製 0・片付けた部品 0");
    let notes = answer["notes"].to_string();
    assert!(
        notes.contains("無い部品: 本棚<1>")
            && notes.contains("固定されているので、そのままにした部品: 床<1>"),
        "{notes}"
    );
    assert_eq!(room.places()[0].1, [0.0; 3]);

    // ほかのアセンブリの配置、知らない形式、壊れたファイルは断り、何も変えない
    let before = room.places();
    assert!(room
        .import(json!([at("本棚<1>")]), json!([]))
        .unwrap_err()
        .contains("1 つもありません"));
    let bad = json!({"format": "agentcad.layout/9", "title": "", "parts": [], "removed": []});
    assert!(room
        .import_text(&bad.to_string())
        .unwrap_err()
        .contains("知らない形式"));
    assert!(room.import_text("solid x").is_err());
    let zero = json!([{"name": "椅子<1>", "copy": 0, "position": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0, 0.0]}]);
    assert!(room.import(zero, json!([])).unwrap_err().contains("壊れています"));
    assert_eq!(room.places(), before);
}

/// ダイアログを出せない環境では、exe の隣に置く。名前に使えない文字は置き換える。
#[test]
fn a_layout_is_saved_beside_the_exe_without_a_dialog() {
    std::env::set_var("AGENTCAD_NO_DIALOG", "1");
    let folder = std::env::temp_dir().join(format!("agentcad-save-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let text = json!({"format": "agentcad.layout/1", "title": "A/B", "parts": [], "removed": ["椅子<1>"]});
    let path = layout::save(text.to_string().as_bytes(), "A/B 案1", &folder)
        .unwrap()
        .unwrap();
    assert!(path.ends_with("A_B 案1.layout"), "{path}");
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, text);
    assert!(layout::save(b"{}", "x", &folder).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}
