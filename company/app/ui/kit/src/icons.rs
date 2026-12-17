//! Our own icons, lifted from the approved mock: 16 px grid, 1.3 px line, square ends. Do not mix in an
//! icon library: the weights will not match.

use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Undo,
    Redo,
    History,
    Down,
    Up,
    Play,
    Pause,
    PreviousJoin,
    NextJoin,
    Split,
    Delete,
    RemoveLeft,
    RemoveRight,
    Warning,
    Copy,
    Snap,
    Minus,
    Plus,
    Fit,
    Volume,
    Mute,
    FullWindow,
    Show,
    Hide,
    Search,
    Close,
    Check,
    BringBack,
    /// Six dots: a row that can be dragged.
    Grip,
}

impl Icon {
    fn drawing(self) -> &'static str {
        match self {
            Icon::Undo => r#"<path d="M6 3 2.5 6.5 6 10M3 6.5h6.5a4 3.5 0 0 1 0 7H6"/>"#,
            Icon::Redo => r#"<path d="m10 3 3.5 3.5L10 10m3-3.5H6.500a4 3.500 0 0 0 0 7H10"/>"#,
            Icon::History => {
                r#"<path d="M2.500 3v3.500H6M2.800 6.500A5.600 5.600 0 1 1 2.500 9.500M8 5v3.500h2.500"/>"#
            }
            Icon::Down => r#"<path d="m4.500 6.500 3.500 3.500 3.500-3.500"/>"#,
            Icon::Up => r#"<path d="m4.500 9.500 3.500-3.500 3.500 3.500"/>"#,
            Icon::Play => r#"<path class="f" d="M4.500 2.500v11l8.500-5.500z"/>"#,
            Icon::Pause => r#"<path class="f" d="M4 3h3v10H4zM9 3h3v10H9z"/>"#,
            Icon::PreviousJoin => {
                r#"<path d="M3.500 3.500v9"/><path class="f" d="M12.500 3.500v9L5.500 8z"/>"#
            }
            Icon::NextJoin => {
                r#"<path d="M12.500 3.500v9"/><path class="f" d="M3.500 3.500v9l7-4.500z"/>"#
            }
            Icon::Split => r#"<path d="M8 1.500v13M5.500 4.500h-4v7h4M10.500 4.500h4v7h-4"/>"#,
            Icon::Delete => {
                r#"<path d="M2.500 4.500h11M6 4.500v-2h4v2M4 4.500l.6 9h6.800l.6-9M6.800 7v4M9.200 7v4"/>"#
            }
            Icon::RemoveLeft => {
                r#"<path d="M8 1.500v13"/><path class="f" d="M10 4h5v8h-5z"/><path stroke-linecap="butt" stroke-dasharray="2 1.500" d="M6 4.600H1.600v6.800H6"/>"#
            }
            Icon::RemoveRight => {
                r#"<path d="M8 1.500v13"/><path class="f" d="M1 4h5v8H1z"/><path stroke-linecap="butt" stroke-dasharray="2 1.500" d="M10 4.600h4.400v6.800H10"/>"#
            }
            Icon::Warning => {
                r#"<path d="M8 2.500 14.300 13.500H1.700zM8 6.500v3"/><path class="f" d="M7.300 11h1.400v1.300H7.300z"/>"#
            }
            Icon::Copy => r#"<path d="M5.500 5.500h8v8h-8zM10.500 5V2.500h-8v8H5"/>"#,
            Icon::Snap => {
                r#"<path d="M3.500 2.500v5.500a4.500 4.500 0 0 0 9 0V2.500h-3V8a1.500 1.500 0 0 1-3 0V2.500zM3.500 5h3M9.500 5h3"/>"#
            }
            Icon::Minus => r#"<path d="M3.500 8h9"/>"#,
            Icon::Plus => r#"<path d="M3.500 8h9M8 3.500v9"/>"#,
            Icon::Fit => {
                r#"<path d="M1.500 3.500v9M14.500 3.500v9M4 8h8M6 5.800 3.800 8 6 10.200M10 5.800 12.200 8 10 10.200"/>"#
            }
            Icon::Volume => {
                r#"<path d="M2 6v4h2.500L8 13V3L4.500 6zM10.500 6a3 3 0 0 1 0 4M12.500 4a6 6 0 0 1 0 8"/>"#
            }
            Icon::Mute => {
                r#"<path d="M2 6v4h2.500L8 13V3L4.500 6zM10.800 6l3.700 4M14.500 6l-3.700 4"/>"#
            }
            Icon::FullWindow => {
                r#"<path d="M2.500 6V2.500H6M10 2.500h3.500V6M13.500 10v3.500H10M6 13.500H2.500V10"/>"#
            }
            Icon::Show => {
                r#"<path d="M1.500 8C3 5.300 5.300 4 8 4s5 1.300 6.500 4C13 10.700 10.700 12 8 12S3 10.700 1.500 8zM8 6.500v3M6.500 8h3"/>"#
            }
            Icon::Hide => {
                r#"<path d="M1.500 8C3 5.300 5.300 4 8 4s5 1.300 6.500 4C13 10.700 10.700 12 8 12S3 10.700 1.500 8zM3 13.500l10-11"/>"#
            }
            Icon::Search => {
                r#"<path d="M2.500 7a4.500 4.500 0 1 0 9 0 4.500 4.500 0 0 0-9 0zM10.500 10.500l3.500 3.500"/>"#
            }
            Icon::Close => r#"<path d="m4 4 8 8M12 4l-8 8"/>"#,
            Icon::Check => r#"<path d="m3 8.500 3.500 3.500L13 4.500"/>"#,
            Icon::BringBack => r#"<path d="M8 12.500v-9M4.500 7 8 3.500 11.500 7M2.500 14h11"/>"#,
            Icon::Grip => {
                r#"<path class="f" d="M5 3.500h2v2H5zM9 3.500h2v2H9zM5 7h2v2H5zM9 7h2v2H9zM5 10.500h2v2H5zM9 10.500h2v2H9z"/>"#
            }
        }
    }
}

/// `<Picture icon=Icon::Undo/>`
#[component]
pub fn Picture(#[prop(into)] icon: Signal<Icon>) -> impl IntoView {
    view! { <svg class="i" viewBox="0 0 16 16" aria-hidden="true" inner_html=move || icon.get().drawing()></svg> }
}
