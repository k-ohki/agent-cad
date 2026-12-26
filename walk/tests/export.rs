//! exe の後ろに付けるデータと、部屋のデータの作り方。

use agentcad_app::api::Api;
use agentcad_app::kernel::Kernel;
use agentcad_app::workspace::Workspace;
use agentcad_walk::{pack, page, scene};
use serde_json::{json, Value};

fn call(api: &mut Api, method: &str, params: Value) -> Value {
    serde_json::from_str(&api.call(method, params).unwrap()).unwrap()
}

/// 直方体のパート。
fn block(api: &mut Api, name: &str, size: [f64; 3]) -> String {
    let doc = call(api, "doc.new", json!({"name": name}))["doc"]
        .as_str()
        .unwrap()
        .to_owned();
    call(api, "sketch.new", json!({"doc": doc, "plane": {"plane": "Top"}}));
    let points = [[0.0, 0.0], [size[0], size[2]]];
    call(
        api,
        "sketch.add",
        json!({"doc": doc, "kind": "rect", "points": points}),
    );
    let extrude = json!({"doc": doc, "type": "extrude", "sketch": "Sketch1", "distance": size[1]});
    call(api, "feature.add", extrude);
    doc
}

fn header(bytes: &[u8]) -> Value {
    let size = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[4..4 + size]).unwrap()
}

#[test]
fn data_behind_the_exe_comes_back() {
    let folder = std::env::temp_dir().join(format!("agentcad-walk-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let exe = folder.join("部屋.exe");
    let data: Vec<u8> = (0..100_000u32).flat_map(|i| (i / 7).to_le_bytes()).collect();
    let made = pack::attached(b"MZ shell", &data).unwrap();
    assert!(made.starts_with(b"MZ shell") && made.len() < data.len());
    std::fs::write(&exe, &made).unwrap();
    assert_eq!(pack::read(&exe).unwrap(), Some(data.clone()));
    // 書き出した exe を土台にはしない
    assert!(pack::attached(&made, &data).is_err());
    // 何も付いていない exe、途中で切れた exe
    std::fs::write(&exe, b"MZ shell").unwrap();
    assert_eq!(pack::read(&exe).unwrap(), None);
    std::fs::write(&exe, &made[made.len() - 30..]).unwrap();
    assert!(pack::read(&exe).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_room_has_fixed_parts_and_furniture() {
    let mut api = Api::new(Workspace::new(Kernel::by_name("brep").unwrap()));
    let floor = block(&mut api, "床", [4000.0, 100.0, 3000.0]);
    let shelf = block(&mut api, "棚", [600.0, 800.0, 400.0]);
    let room = call(&mut api, "asm.new", json!({"name": "部屋"}))["doc"]
        .as_str()
        .unwrap()
        .to_owned();
    call(&mut api, "asm.add", json!({"doc": room, "part": floor}));
    for _ in 0..2 {
        call(&mut api, "asm.add", json!({"doc": room, "part": shelf}));
    }
    let made = scene::of_assembly(&mut api.ws, &room).unwrap();
    assert_eq!((made.objects, made.triangles), (3, 3 * 12));
    let head = header(&made.bytes);
    // 同じパートの形は 1 つだけ持つ。直方体は 6 面 × 4 頂点
    assert_eq!(head["parts"].as_array().unwrap().len(), 2);
    assert_eq!(head["vertices"], 48);
    let groups: Vec<_> = head["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["group"])
        .collect();
    assert!(groups[0].is_null() && groups[1].is_u64() && groups[2].is_u64() && groups[1] != groups[2]);
    let size = u32::from_le_bytes(made.bytes[..4].try_into().unwrap()) as usize;
    let points: u64 = head["light"]["size"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap())
        .product();
    // 光は、点ごとに 4 バイトの近さと、6 方向 × RGBA × 2 バイトの明るさ
    let light = points as usize * (4 + 6 * 4 * 2);
    assert_eq!(made.bytes.len(), 4 + size + 48 * 16 + 2 * 36 * 4 + light);
    // 同じ内容なら同じ番号（家具の配置を覚える名前になる）
    assert_eq!(scene::of_assembly(&mut api.ws, &room).unwrap().bytes, made.bytes);

    // パートと、部屋の大きさのないアセンブリは断る
    assert!(scene::of_assembly(&mut api.ws, &floor).is_err());
    let small = call(&mut api, "asm.new", json!({"name": "小物"}))["doc"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(scene::of_assembly(&mut api.ws, &small).is_err());
    call(&mut api, "asm.add", json!({"doc": small, "part": shelf}));
    assert!(scene::of_assembly(&mut api.ws, &small).is_err());
}

/// `web/` のファイルは、どれも exe に入る。
#[test]
fn every_page_file_is_inside() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    for entry in std::fs::read_dir(folder).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        assert!(page::file(&format!("/{name}"), b"").is_some(), "{name}");
    }
    assert_eq!(page::file("/", b"").unwrap().0, "text/html; charset=utf-8");
    assert_eq!(page::file("/room.bin", b"abc").unwrap().1, b"abc");
    assert!(page::file("/../Cargo.toml", b"").is_none());
}
