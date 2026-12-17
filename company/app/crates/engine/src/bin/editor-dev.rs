fn main() {
    if let Err(problem) = editor_engine::dev::run(|_| Ok(())) {
        eprintln!("{}", problem.message);
        std::process::exit(1);
    }
}
