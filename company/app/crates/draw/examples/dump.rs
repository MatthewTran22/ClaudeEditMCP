//! Writes the native pixels of every case as raw RGBA files, for `tools/compare.mjs`.
//!   cargo run -p editor-draw --example dump -- <folder>
use editor_draw::samples;

fn main() {
    let dir = std::env::args().nth(1).expect("a folder");
    std::fs::create_dir_all(&dir).unwrap();
    for (i, name) in samples::case_names().iter().enumerate() {
        for size in [64_u32, 256] {
            let pix = samples::render_case(i, size).unwrap();
            std::fs::write(format!("{dir}/{i:03}-{name}-{size}.rgba"), pix.data()).unwrap();
        }
    }
}
