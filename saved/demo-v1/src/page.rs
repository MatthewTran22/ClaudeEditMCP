// A plain page to watch the clips on. The real look comes from the design team later.
use axum::extract::State;
use maud::{DOCTYPE, Html, html};

use crate::{Shared, project::clock};

const STYLE: &str = "body{margin:0;background:#151515;color:#eee;font:16px/1.5 Segoe UI,sans-serif}main{max-width:1200px;margin:auto;padding:20px}h1{font-size:24px;margin:0;overflow-wrap:anywhere}h2{font-size:18px;margin:10px 0 2px}p{margin:4px 0}section{display:grid;grid-template-columns:repeat(auto-fill,minmax(300px,1fr));gap:22px;margin-top:20px}video{width:100%;max-height:420px;background:#000;border-radius:6px}a{color:#ffb35c}.dim{color:#aaa}";
// Refresh by itself, but never once something has been played.
const REFRESH: &str = "setInterval(()=>{if([...document.querySelectorAll('video')].every(v=>v.paused&&!v.currentTime))location.reload()},4000)";

pub async fn page(State(desk): State<Shared>) -> Html {
    let Ok(d) = desk.lock() else { return html! { "The editor hit a problem. Restart it." } };
    let folder = d.folder.file_name().unwrap_or_default().to_string_lossy().to_string();
    let title = d.project.source.file_name().unwrap_or_default().to_string_lossy().to_string();
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width";
                title { "Video editor" }
                style { (Html::from_already_escaped(STYLE.to_string())) }
            }
            body {
                main {
                    h1 { @if d.project.length > 0.0 { (title) ", " (clock(d.project.length)) } @else { "No video open yet" } }
                    p .dim {
                        @if let Some(w) = &d.working { "Working: " (w) }
                        @else if d.project.length > 0.0 { (d.project.clips.len()) " clips" }
                        @else { "Ask Claude to open one." }
                    }
                    @if let Some(p) = &d.problem { p { (p) } }
                    section {
                        @for c in &d.project.clips {
                            article {
                                @if let Some(f) = &c.file { video controls preload="metadata" src=(format!("/library/{folder}/{f}")) {} }
                                @else { p .dim { "Being made…" } }
                                h2 { (c.name) }
                                p .dim { (format!("{:.0}", c.length())) " seconds, from " (clock(c.pieces[0].start)) " in the original" }
                                p { (c.why) }
                                @if let Some(f) = &c.file { a href=(format!("/library/{folder}/{f}")) download { "Download" } }
                            }
                        }
                    }
                }
                script { (Html::from_already_escaped(REFRESH.to_string())) }
            }
        }
    }
}
