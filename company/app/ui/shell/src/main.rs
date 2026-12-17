//! The page. It only puts the parts side by side.

use editor_ui_panels::left::LeftPanel;
use editor_ui_panels::right::{
    Grip, Local, Overlays, Preview, RightPanel, Side, Sizes, TopBar, restore,
};
use editor_ui_timeline::TimelinePart;
use leptos::prelude::*;

#[component]
fn App() -> impl IntoView {
    editor_ui_state::start();
    Local::provide();
    let sizes = RwSignal::new(Sizes::default());
    restore(sizes);
    view! {
        <div id="app" style=move || sizes.get().css()>
            <TopBar/>
            <LeftPanel/>
            <Preview/>
            <RightPanel/>
            <Grip side=Side::Left sizes=sizes/>
            <Grip side=Side::Right sizes=sizes/>
            <div id="split"><Grip side=Side::Top sizes=sizes/></div>
            <TimelinePart/>
            <Overlays/>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
