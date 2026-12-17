//! The Windows app. It starts the engine, serves the page to itself, and shows it in a window. The page
//! gets no powers from the window: everything it wants goes through the same address as in a browser.

use std::sync::Arc;

use editor_core::{Refused, refused};
use editor_engine::{Engine, NoWindow, Options, dev::built_page, serve};
use editor_media::Tools;
use tauri::{RunEvent, WebviewUrl, WebviewWindowBuilder};

/// Opens the window and stays until it is closed. `on_start` lets the Claude crate join in.
///
/// For the desktop engineer: file windows, the clipboard and dropped files (`NoWindow` stands in for
/// them now), and a log file.
pub fn run(on_start: impl FnOnce(&Arc<Engine>) -> Result<(), Refused>) -> Result<(), Refused> {
    let cannot = |e: String| refused("cannot_start", format!("The editor can't start: {e}"));
    let runtime = tokio::runtime::Runtime::new().map_err(|e| cannot(e.to_string()))?;
    let home = std::env::var_os("EDITOR_HOME").or_else(|| Some(std::path::Path::new(&std::env::var_os("USERPROFILE")?).join("Documents/Editor").into()));
    let home = home.ok_or_else(|| cannot("there is no user folder".into()))?.into();
    let engine = Engine::start(Options { home, project: None, window: Box::new(NoWindow), tools: Tools::find() })?;
    let _inside = runtime.enter();
    on_start(&engine)?;
    let server = runtime.block_on(serve(engine.clone(), built_page(), 0, random_key()))?;
    let page = server.address.parse().map_err(|_| cannot("bad address".into()))?;

    // Tests set another title, so that nobody takes their window for the real app.
    let title = std::env::var("EDITOR_TITLE").unwrap_or_else(|_| "Editor".into());
    let test = title.starts_with("TEST");
    let app = tauri::Builder::default()
        .setup(move |app| {
            let size = if test { (1100.0, 700.0) } else { (1440.0, 900.0) };
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(page)).title(title).inner_size(size.0, size.1).min_inner_size(1100.0, 700.0).build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|e| cannot(e.to_string()))?;
    app.run(move |_, event| {
        if let RunEvent::Exit = event {
            engine.close();
        }
    });
    Ok(())
}

/// Nobody can guess it: the standard library seeds this from the system's random numbers.
fn random_key() -> String {
    use std::hash::{BuildHasher, RandomState};
    (0..2).map(|_| format!("{:016x}", RandomState::new().hash_one(0))).collect()
}
