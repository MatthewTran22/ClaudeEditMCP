//! The Windows app. It starts the engine, serves the page to itself, and shows it in a window. The page
//! gets no powers from the window: everything it wants goes through the same address as in a browser.
//!
//! Closing the window only hides it. The program goes on for Claude, with an icon by the clock, until
//! someone chooses Quit there.

mod clipboard;
mod drop;
mod tray;
mod window;

use std::path::PathBuf;
use std::sync::Arc;

use editor_core::{Refused, refused};
use editor_engine::{Engine, Options, dev::built_page, serve};
use editor_media::Tools;
use tauri::{AppHandle, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub use window::DesktopWindow;

/// What is remembered about the window between runs.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Geometry {
    /// Size in logical pixels, position in physical ones, as the window reports them.
    width: f64,
    height: f64,
    x: i32,
    y: i32,
    maximized: bool,
}

/// Opens the window and stays until Quit. `on_start` lets the Claude crate join in.
pub fn run(on_start: impl FnOnce(&Arc<Engine>) -> Result<(), Refused>) -> Result<(), Refused> {
    let cannot = |e: String| refused("cannot_start", format!("The editor can't start: {e}"));
    // Tests set another title, so that nobody takes their window for the real app.
    let title = std::env::var("EDITOR_TITLE").unwrap_or_else(|_| "Editor".into());
    let test = title.starts_with("TEST");

    // The program is made first. A second copy finds the first one here, tells it to show its window,
    // and ends, before it can touch the project that the first one has open.
    let mut builder = tauri::Builder::default();
    if !test {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _folder| {
            window::bring_to_front(app)
        }));
    }
    let app = builder
        .build(tauri::generate_context!())
        .map_err(|e| cannot(e.to_string()))?;

    let runtime = tokio::runtime::Runtime::new().map_err(|e| cannot(e.to_string()))?;
    let home = std::env::var_os("EDITOR_HOME").or_else(|| {
        Some(
            std::path::Path::new(&std::env::var_os("USERPROFILE")?)
                .join("Documents/Editor")
                .into(),
        )
    });
    let home: PathBuf = home
        .ok_or_else(|| cannot("there is no user folder".into()))?
        .into();
    let project = std::env::var_os("EDITOR_PROJECT").map(PathBuf::from);
    let desktop_window = DesktopWindow::default();
    let engine = Engine::start(Options {
        home,
        project,
        window: Box::new(desktop_window.clone()),
        tools: Tools::find(),
    })?;
    let _inside = runtime.enter();
    on_start(&engine)?;
    let port = std::env::var("EDITOR_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let server = runtime.block_on(serve(engine.clone(), built_page(), port, random_key()))?;
    // Not `?` on the address: this is the one place that knows what it looks like.
    let address = page_address(
        &server.address,
        std::env::var("EDITOR_PAGE").ok().as_deref(),
    );
    let page = address.parse().map_err(|_| cannot("bad address".into()))?;

    desktop_window.attach(app.handle().clone());
    make_window(app.handle(), &engine, page, &title)?;
    tray::install(app.handle(), &engine)?;
    engine.log("window", "info", "started");

    let for_exit = engine.clone();
    app.run(move |_, event| match event {
        // Without a window the program still works for Claude. Only Quit ends it (`app.exit` has a code).
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => {
            for_exit.log("window", "info", "stopped");
            for_exit.close();
        }
        _ => {}
    });
    Ok(())
}

fn make_window(
    app: &AppHandle,
    engine: &Arc<Engine>,
    page: tauri::Url,
    title: &str,
) -> Result<(), Refused> {
    let cannot = |e: tauri::Error| refused("cannot_start", format!("The window can't open: {e}"));
    let saved: Option<Geometry> = engine
        .recall("window")
        .and_then(|text| serde_json::from_str(&text).ok());
    let (width, height) = saved
        .as_ref()
        .map_or((1440.0, 900.0), |g| (g.width, g.height));
    let mut builder = WebviewWindowBuilder::new(app, window::MAIN, WebviewUrl::External(page))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(1100.0, 700.0);
    if let Some(g) = saved.as_ref().filter(|g| on_some_screen(app, g)) {
        builder = builder.position(f64::from(g.x), f64::from(g.y));
    }
    // EDITOR_QUIET=1: for tests, the window opens without taking the keyboard from anyone.
    if std::env::var("EDITOR_QUIET").is_ok_and(|v| v == "1") {
        builder = builder.focused(false);
    }
    let main = builder.build().map_err(cannot)?;
    if saved.as_ref().is_some_and(|g| g.maximized) {
        let _ = main.maximize();
    }
    let (engine, dragging, handle) = (engine.clone(), drop::Dragging::new(), main.clone());
    main.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            // Closing only hides the window, so the program can go on for Claude.
            api.prevent_close();
            if engine.export_running() && !tray::confirm("Close the window?", "A video is being exported. The export goes on, and you can open the window again from the icon by the clock.") {
                return;
            }
            save_geometry(&engine, &handle);
            let _ = handle.hide();
            engine.log("window", "info", "window closed, still running");
        }
        WindowEvent::DragDrop(over) => {
            let scale = handle.scale_factor().unwrap_or(1.0);
            if let Some(told) = dragging.event(over, scale) {
                // Nobody listening is fine: the window is the only one that would have been.
                let _ = engine.events().send(told);
            }
        }
        _ => {}
    });
    Ok(())
}

fn save_geometry(engine: &Engine, window: &tauri::WebviewWindow) {
    let maximized = window.is_maximized().unwrap_or(false);
    let (Ok(size), Ok(at), Ok(scale)) = (
        window.inner_size(),
        window.outer_position(),
        window.scale_factor(),
    ) else {
        return;
    };
    // A maximized window keeps the size it had before, which the next start needs for "restore".
    let old: Option<Geometry> = engine
        .recall("window")
        .and_then(|text| serde_json::from_str(&text).ok());
    let geometry = match old.filter(|_| maximized) {
        Some(old) => Geometry { maximized, ..old },
        None => Geometry {
            width: f64::from(size.width) / scale,
            height: f64::from(size.height) / scale,
            x: at.x,
            y: at.y,
            maximized,
        },
    };
    if let Ok(text) = serde_json::to_string(&geometry) {
        let _ = engine.remember("window", &text);
    }
}

/// A window left on a screen that was unplugged would never be seen again.
fn on_some_screen(app: &AppHandle, g: &Geometry) -> bool {
    let Ok(screens) = app.available_monitors() else {
        return false;
    };
    screens.iter().any(|s| {
        let (p, size) = (s.position(), s.size());
        g.x >= p.x - 20
            && g.y >= p.y - 20
            && g.x < p.x + size.width as i32 - 100
            && g.y < p.y + size.height as i32 - 100
    })
}

/// Nobody can guess it: the standard library seeds this from the system's random numbers.
fn random_key() -> String {
    use std::hash::{BuildHasher, RandomState};
    (0..2)
        .map(|_| format!("{:016x}", RandomState::new().hash_one(0)))
        .collect()
}

/// The window opens the full editor. EDITOR_PAGE=simple opens the simple page instead, until the full
/// one can do everything the simple one can.
fn page_address(address: &str, page: Option<&str>) -> String {
    match page {
        Some("simple") => address.replacen("/?key=", "/simple/?key=", 1),
        _ => address.to_string(),
    }
}

/// The name of the window, for tests that look for it.
pub const WINDOW_NAME: &str = window::MAIN;

#[cfg(test)]
mod tests {
    use super::page_address;

    #[test]
    fn the_window_opens_the_full_editor_unless_asked_for_the_simple_page() {
        let address = "http://127.0.0.1:4370/?key=abc";
        assert_eq!(page_address(address, None), address);
        assert_eq!(page_address(address, Some("full")), address);
        assert_eq!(
            page_address(address, Some("simple")),
            "http://127.0.0.1:4370/simple/?key=abc"
        );
    }
}
