// No black console window behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(problem) = editor_desktop::run(editor_claude::start) {
        eprintln!("{}", problem.message);
        std::process::exit(1);
    }
}
