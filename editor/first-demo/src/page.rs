// The editor the person sees beside the chat. HTML is made here in Rust; a little JavaScript plays the edit.
use maud::{DOCTYPE, Html, html};

// Our own CSS and JavaScript files, passed through as they are.
fn raw(text: &str) -> Html { Html::from_already_escaped(text.to_string()) }

pub async fn page() -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width";
                title { "Video editor" }
                link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Outfit:wght@600;700;800&family=Inter:wght@400;600&display=swap";
                style { (raw(include_str!("page.css"))) }
            }
            body {
                main {
                    section #screen {
                        div #stage { video #v src="/raw.mp4" playsinline preload="auto" {} p #cap {} }
                        div #controls { button #play { "Play the edit" } span #time {} a #save href="/finished.mp4" download="finished.mp4" hidden { "Download" } }
                    }
                    section #side {
                        h1 #headline { "Raw footage" }
                        p #note { "Ask Claude to edit it. You’ll see every cut here." }
                        div #bar { div #head {} }
                        p .hint { "Orange stays, gray is cut. Click a line to put it back or take it out." }
                        ol #lines {}
                        p #err hidden {}
                    }
                }
                script { (raw(include_str!("page.js"))) }
            }
        }
    }
}
