//! Looks at the result by eye, and measures it. Run with `cargo test -p editor-playback --release --test look -- --ignored --nocapture`.
use editor_core::TextLook;
use editor_core::layers::Highlight;
use editor_messages::TextPicture;
use editor_playback::text::{draw, to_png};

#[test]
#[ignore]
fn draw_a_few_to_look_at() {
    let Ok(folder) = std::env::var("LOOK_DIR") else {
        return;
    };
    let cases = [
        (
            "title",
            TextPicture {
                text: "THE HANDBRAKE\nWAIT FOR IT".into(),
                look: TextLook {
                    size: 0.1,
                    ..TextLook::default()
                },
                highlight: None,
                widest: 0.8,
                frame_width: 1280,
                frame_height: 720,
                lead: None,
                one_line: false,
                round: 0.0,
            },
        ),
        (
            "caption",
            TextPicture {
                text: "so I said not a single one".into(),
                look: TextLook {
                    size: 0.06,
                    outline: None,
                    background: Some("#000000cc".into()),
                    ..TextLook::default()
                },
                highlight: Some(Highlight {
                    word: 3,
                    colour: "#ffe14d".into(),
                }),
                widest: 0.84,
                frame_width: 1280,
                frame_height: 720,
                lead: None,
                one_line: false,
                round: 0.0,
            },
        ),
    ];
    for (name, case) in cases {
        let start = std::time::Instant::now();
        let picture = draw(&case).expect("draws");
        println!(
            "{name}: {}x{} in {:?}",
            picture.width,
            picture.height,
            start.elapsed()
        );
        std::fs::write(
            format!("{folder}/{name}.png"),
            to_png(&picture).expect("png"),
        )
        .expect("write");
    }
}
