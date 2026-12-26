//! 開発用: アセンブリをウォークスルーの画面にして、フォルダに書く（exe にせず、ブラウザで開いて確かめる）。
//!
//! `cargo run -p agentcad-walk --example unpack -- Data/Unit/Layout_asm.usda 出力フォルダ`

use agentcad_app::error::{Error, Result};
use agentcad_app::kernel::Kernel;
use agentcad_app::workspace::Workspace;
use agentcad_walk::{page, scene};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [model, folder] = &args[..] else {
        return Err(Error::new("使い方: unpack アセンブリ.usda 出力フォルダ"));
    };
    let mut ws = Workspace::new(Kernel::by_name("auto")?);
    let doc = ws.open(model)?;
    let made = scene::of_assembly(&mut ws, &doc)?;
    let failed = |e: std::io::Error| Error(format!("{folder} に書けません: {e}"));
    let folder_path = std::path::Path::new(folder);
    std::fs::create_dir_all(folder_path).map_err(failed)?;
    std::fs::write(folder_path.join(page::DATA), &made.bytes).map_err(failed)?;
    for (name, _, body) in page::FILES {
        std::fs::write(folder_path.join(name), body).map_err(failed)?;
    }
    println!("部品 {}・三角形 {}", made.objects, made.triangles);
    Ok(())
}
