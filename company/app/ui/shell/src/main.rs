//! The page. It only puts the parts side by side.

use editor_ui_panels::{LeftPanel, Preview, RightPanel, TopBar};
use editor_ui_timeline::TimelinePart;
use leptos::prelude::*;

#[component]
fn App() -> impl IntoView {
    editor_ui_state::start();
    view! {
        <div id="app">
            <TopBar/>
            <LeftPanel/>
            <Preview/>
            <RightPanel/>
            <div id="split"></div>
            <TimelinePart/>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
