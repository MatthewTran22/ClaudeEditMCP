//! Small parts that only the right side needs: the place of a menu, the frame of a window, the
//! questions that must be answered, and the copy button. When the shared kit grows the same parts,
//! these move there (see requests/panels-to-kit.md).

use editor_messages::{Reply, Request};
use editor_ui_state::{ask, editor};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use super::say;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Project,
    Claude,
    History,
}

/// A menu hangs under the button that opened it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenMenu {
    pub kind: MenuKind,
    pub x: f64,
    pub y: f64,
}

/// Windows that are only the right side's own. Export, History, RemoveMedia and Relink are `Dialog`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Connect,
    Shortcuts,
    Finished,
    Bin,
    /// The other edits of an old project that held several.
    Older,
    Rename,
}

/// "Do it anyway?" after a refusal: the words, the button and the request again with the yes in it.
pub type Question = (String, &'static str, Request);

#[derive(Clone, Copy)]
pub struct Local {
    pub menu: RwSignal<Option<OpenMenu>>,
    pub window: RwSignal<Option<Window>>,
    pub question: RwSignal<Option<Question>>,
    /// The preview fills the window.
    pub full: RwSignal<bool>,
}

impl Local {
    /// Made once, by the shell, before the parts that use it.
    pub fn provide() {
        provide_context(Local {
            menu: RwSignal::new(None),
            window: RwSignal::new(None),
            question: RwSignal::new(None),
            full: RwSignal::new(false),
        });
    }

    pub fn get() -> Local {
        expect_context::<Local>()
    }

    pub fn close_all(self) {
        self.menu.set(None);
        self.window.set(None);
        self.question.set(None);
        self.full.set(false);
        editor().dialog.set(None);
    }

    /// Open a menu under the button that was pressed.
    pub fn open_menu(self, kind: MenuKind, ev: &web_sys::MouseEvent) {
        if self.menu.get_untracked().map(|m| m.kind) == Some(kind) {
            self.menu.set(None);
            return;
        }
        let rect = ev
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .map(|el| el.get_bounding_client_rect());
        let (x, y) = rect.map_or((8.0, 36.0), |r| (r.left(), r.bottom() + 2.0));
        self.menu.set(Some(OpenMenu { kind, x, y }));
    }

    pub fn open_window(self, window: Window) {
        self.menu.set(None);
        self.window.set(Some(window));
    }
}

/// Send a request. When the engine asks for a yes first ("This also takes back 3 changes you made"),
/// keep the question for the person.
pub fn take_back(request: Request) {
    let e = editor();
    let question = Local::get().question;
    spawn_local(async move {
        match ask(request.clone()).await {
            Ok(_) => question.set(None),
            Err(problem) => match say::confirm_label(&problem.code) {
                Some(label) => {
                    question.set(Some((problem.message, label, say::confirmed(request))))
                }
                None => e.report(&problem.message),
            },
        }
    });
}

/// A window of the right side, in the kit's `Window`: a shade, a title, a way out, Esc and Tab kept
/// inside.
#[component]
pub fn Frame(
    #[prop(into)] title: String,
    close: impl Fn() + Copy + Send + Sync + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <editor_ui_kit::Window title=title on_close=Callback::new(move |_| close())>
            {children()}
        </editor_ui_kit::Window>
    }
}

/// Puts text on the clipboard. Asked of the page by name, because web-sys keeps this call behind a flag.
pub fn copy_text(text: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let write = js_sys::Reflect::get(&window, &"navigator".into())
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"clipboard".into()))
        .and_then(|clipboard| {
            let function = js_sys::Reflect::get(&clipboard, &"writeText".into())?;
            let function: js_sys::Function = function.into();
            function.call1(&clipboard, &text.into())
        });
    // A page that may not use the clipboard does nothing: the address can still be selected by hand.
    drop(write);
}

/// What the engine says to `Request::Finished`, asked again while a finished export is not in it yet.
pub async fn finished_now(into: RwSignal<Vec<editor_messages::FinishedVideo>>) {
    let e = editor();
    for wait in [0, 300, 600, 1000, 2000, 3000, 4000] {
        if wait > 0 {
            gloo_timers::future::TimeoutFuture::new(wait).await;
        }
        if let Ok(Reply::Finished(all)) = ask(Request::Finished).await {
            into.set(all);
        }
        let behind = e
            .jobs
            .with_untracked(|jobs| into.with_untracked(|f| say::finished_is_behind(jobs, f)));
        if !behind {
            return;
        }
    }
}
