//! Finds out which new videos a script makes, before any is made.
//! The lab undoes a script that ends with an error. So the first run of a script that makes new videos
//! ends with an error that names them, and only the second run, with a permit, is for real.
//! The real app can ask for the permit inside the program instead, right where a video is made.
use std::collections::HashMap;

use protocol::MOST_JOBS;
use serde::Deserialize;
use serde_json::json;

const GUARD: &str = include_str!("guard.js");

/// Names of paid clips, by project folder
pub type Known = HashMap<String, Vec<String>>;

#[derive(Debug, PartialEq, Deserialize)]
pub struct NewVideos {
    pub folder: String,
    pub names: Vec<String>,
}

pub fn guarded(code: &str, known: &Known, allowed: &[String]) -> String {
    // The names go in last, so a clip called "MOST" cannot confuse this.
    let guard = GUARD.replace("MOST", &MOST_JOBS.to_string()).replace("LINES", &GUARD.lines().count().to_string());
    let (before, rest) = guard.split_once("KNOWN").unwrap_or_default();
    let (between, after) = rest.split_once("ALLOWED").unwrap_or_default();
    let guard = format!("{before}{}{between}{}{after}", json!(known), json!(allowed));
    // Some write the whole script as one function. The lab would run that, so we do too.
    let whole = code.trim().trim_end_matches(';');
    let is_function = ["async () =>", "async ()=>", "async()=>", "() =>", "()=>", "async function"].iter().any(|s| whole.starts_with(s)) && whole.ends_with('}');
    let call = if is_function { format!("(\n{whole}\n)") } else { format!("(async () => {{\n{code}\n}})") };
    format!("{guard}const __answer = await {call}();\n__end();\nreturn __answer;")
}

/// The new videos, when a script was stopped because it has no permit for them.
pub fn new_videos(error: &str) -> Option<NewVideos> {
    let after = &error[error.rfind("@@NEW")? + 5..];
    serde_json::from_str(&after[..after.find("@@")?]).ok()
}

/// "Line 40" of the guarded script is "Line 11" of what Claude wrote.
pub fn fix_line_number(error: &str) -> String {
    let before = GUARD.lines().count() + 1;
    let mut lines: Vec<String> = error.lines().map(String::from).collect();
    for line in lines.iter_mut().rev() {
        let Some((number, text)) = line.strip_prefix("Line ").and_then(|l| l.split_once(": ")) else { continue };
        if let Some(number) = number.parse::<usize>().ok().filter(|n| *n > before) {
            *line = format!("Line {}: {text}", number - before);
        }
        break;
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_new_videos_out_of_the_error() {
        let error = "some note\n@@NEW{\"folder\":\"C:\\\\x\",\"names\":[\"a \\\"b\\\"\"]}@@\nNothing was changed.";
        assert_eq!(new_videos(error), Some(NewVideos { folder: "C:\\x".into(), names: vec!["a \"b\"".into()] }));
        assert_eq!(new_videos("Line 1: oops"), None);
        assert_eq!(new_videos("@@NEW{\"folder\":\"cut off"), None);
    }

    #[test]
    fn line_numbers_are_those_of_claude() {
        let code = guarded("first()\nsecond()", &Known::new(), &[]);
        let line = code.lines().position(|l| l == "second()").unwrap() + 1;
        assert_eq!(fix_line_number(&format!("Line {line}: second()\nsecond is not defined")), "Line 2: second()\nsecond is not defined");
    }
}
