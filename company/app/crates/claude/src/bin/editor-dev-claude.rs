fn main() {
    if let Err(problem) = editor_engine::dev::run(editor_claude::start) {
        eprintln!("{}", problem.message);
        std::process::exit(1);
    }
}
