//! The development server: the real engine and the real page in a normal browser.
//!
//! ```text
//! cargo run -p editor-engine -- [--port 4330] [--project <folder>] [--home <folder>] [--web <folder>] [--key dev]
//! ```

use std::path::PathBuf;
use std::sync::Arc;

use editor_core::Refused;
use editor_media::Tools;

use crate::{Engine, NoWindow, Options, serve};

/// Runs until Ctrl+C. `on_start` lets the Claude crate join in.
pub fn run(on_start: impl FnOnce(&Arc<Engine>) -> Result<(), Refused>) -> Result<(), Refused> {
    let runtime = tokio::runtime::Runtime::new()
        .map_err(|e| editor_core::refused("cannot_start", e.to_string()))?;
    let home =
        option("--home").map_or_else(|| std::env::temp_dir().join("editor-dev"), PathBuf::from);
    let project = option("--project").map(PathBuf::from);
    let engine = Engine::start(Options {
        home,
        project,
        window: Box::new(NoWindow),
        tools: Tools::find(),
    })?;
    let web = option("--web").map_or_else(built_page, PathBuf::from);
    let port = option("--port")
        .and_then(|p| p.parse().ok())
        .unwrap_or(4330);
    let key = option("--key").unwrap_or_else(|| "dev".into());
    let _inside = runtime.enter();
    on_start(&engine)?;
    runtime.block_on(async {
        let server = serve(engine.clone(), web, port, key).await?;
        println!("project  {}", engine.open().desk.folder().display());
        println!("open     {}", server.address);
        println!(
            "simple   {}",
            server.address.replacen("/?key=", "/simple/?key=", 1)
        );
        println!("process  {}", std::process::id());
        let _ = tokio::signal::ctrl_c().await;
        Ok(())
    })?;
    engine.close();
    Ok(())
}

/// Where Trunk puts the page while we are building. An installed app has it beside the program.
pub fn built_page() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("web")))
        .filter(|p| p.exists());
    beside.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/shell/dist"))
}

fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}
