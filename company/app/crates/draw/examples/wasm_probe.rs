//! Built for wasm32-unknown-unknown and loaded by `tools/compare.mjs`: draws the numbered cases and
//! hands their pixels over, so that they can be compared with the native drawing.
use editor_draw::samples;

static mut BUFFER: Vec<u8> = Vec::new();

#[unsafe(no_mangle)]
pub extern "C" fn case_count() -> u32 {
    samples::case_names().len() as u32
}

/// Draws case `index` at `size` pixels square and returns where its RGBA bytes are (size * size * 4).
#[unsafe(no_mangle)]
pub extern "C" fn render(index: u32, size: u32) -> *const u8 {
    let pix = samples::render_case(index as usize, size).expect("a case");
    // One caller, one thread: the buffer is only touched here.
    #[allow(static_mut_refs)]
    unsafe {
        BUFFER = pix.data().to_vec();
        BUFFER.as_ptr()
    }
}
