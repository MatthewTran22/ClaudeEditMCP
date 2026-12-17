//! A stand-in for whisper-cli, for tests of our own side: it reads the same arguments and writes the
//! same kind of file, with one word every two seconds, each heard 0.2 s late. It listens to nothing.

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let after = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_default()
    };
    let (wav, prefix) = (after("-f"), after("-of"));
    let size = std::fs::metadata(&wav).map(|m| m.len()).unwrap_or(44);
    let seconds = (size.saturating_sub(44)) as f64 / 32_000.0;
    let mut tokens = Vec::new();
    let mut k = 0.0;
    while k * 2.0 + 0.5 < seconds {
        let start = k * 2.0 + 0.2;
        tokens.push(format!(
            r#"{{"text":" word{}","offsets":{{"from":{},"to":{}}},"t_dtw":{}}}"#,
            k as u32,
            (start * 1000.0) as i64,
            ((start + 0.4) * 1000.0) as i64,
            (start * 100.0).round() as i64
        ));
        k += 1.0;
    }
    let json = format!(
        r#"{{"transcription":[{{"offsets":{{"from":0,"to":{}}},"text":"x","tokens":[{}]}}]}}"#,
        (seconds * 1000.0) as i64,
        tokens.join(",")
    );
    let mut out = std::fs::File::create(format!("{prefix}.json")).expect("write");
    out.write_all(json.as_bytes()).expect("write");
}
