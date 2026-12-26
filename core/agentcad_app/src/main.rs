//! AgentCAD をブラウザで使うためのサーバ。オプションは [`agentcad_app::launch`]。

use std::io::Read;
use std::process::{Command, ExitCode};

use agentcad_app::error::Result;
use agentcad_app::launch::Options;

fn open_browser(url: &str) {
    let started = if cfg!(windows) {
        Command::new("cmd").args(["/c", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if started.is_err() {
        println!("ブラウザで {url} を開いてください");
    }
}

fn serve(options: &Options) -> Result<()> {
    let server = options.start(None, Default::default())?;
    let url = format!("{}desk.html", server.url());
    println!("agentcad: {url}  （終了は Ctrl+C）");
    if options.exit_with_stdin {
        std::thread::spawn(|| {
            let _ = std::io::stdin().lock().read_to_end(&mut Vec::new());
            std::process::exit(0);
        });
    }
    if options.browser {
        open_browser(&url);
    }
    server.run();
    Ok(())
}

fn main() -> ExitCode {
    match Options::parse(std::env::args().skip(1)).and_then(|options| serve(&options)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
