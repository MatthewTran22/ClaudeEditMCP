//! What may reach Claude from a failure that somebody else wrote (a program we start, the system, a
//! library): never a place on the disk, never what a program printed. Every error and every answer goes
//! through here on its way out (`sandbox.rs` for what a script sees, `door.rs` for what leaves), so a new
//! kind of failure is cleaned without anybody remembering to.

use crate::host::without_paths;

/// What we say instead of what a program printed.
const TOOL_FAILED: &str = "A program the editor uses could not read one of the files. A file may be missing or damaged: project() marks missing ones, and the person must find them again in the editor. Nothing was changed.";

/// Whether this is the voice of ffmpeg and its kin rather than ours.
fn looks_like_program_output(text: &str) -> bool {
    let lower = text.to_lowercase();
    // `[in#0 @ 000001f2a3]`, `[mjpeg @ 0x55]`: the program's own prefix.
    let prefixed = text.match_indices('[').any(|(i, _)| {
        text[i..]
            .find(']')
            .is_some_and(|end| text[i..i + end].contains(" @ "))
    });
    prefixed
        || [
            "error opening input",
            "no such file or directory",
            "invalid data found when processing input",
            "whisper-cli",
            "moov atom not found",
            "conversion failed",
            "the system cannot find",
            "os error",
        ]
        .iter()
        .any(|s| lower.contains(s))
}

/// A word that is a place on the disk even without a drive letter: `proj\pasted\lake.jpg`.
fn is_relative_path(word: &str) -> bool {
    let word = word.trim_matches(|c: char| "\"'()[]<>,;".contains(c));
    let mut parts = word.split('\\');
    let first = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    !first.is_empty()
        && !rest.is_empty()
        && rest.iter().all(|p| !p.is_empty())
        && (rest.len() >= 2 || rest.last().is_some_and(|p| p.contains('.')))
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || "\\._-~ ".contains(c))
        && !word.contains(' ')
}

/// A failure's text, in words for Claude. `code` is the refusal's code.
pub fn for_claude(code: &str, message: &str) -> String {
    if code == "tool_failed" || looks_like_program_output(message) {
        return TOOL_FAILED.into();
    }
    let text = without_paths(message);
    text.split(' ')
        .map(|w| {
            if is_relative_path(w) {
                "(a place on this computer)"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A failure that ends a script. What a script threw is Claude's own code and the commands' answers (cleaned
/// as they came in), so only the net applies; anything else is cleaned like a command's failure.
pub fn failure_for_claude(code: &str, message: &str) -> String {
    match code {
        "script_failed" | "not_defined" | "too_much_memory" => answer_for_claude(message),
        _ => for_claude(code, message),
    }
}

/// The whole answer, as the last net. Lines are only dropped or shortened when they are plainly a
/// program's voice or a place on the disk, so words from a recording are left as they are.
pub fn answer_for_claude(text: &str) -> String {
    let mut out = Vec::new();
    for line in text.lines() {
        out.push(net_line(line));
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn net_line(line: &str) -> String {
    if has_drive_path(line) || has_program_prefix(line) {
        // What comes before the place is ours; from the place on, nothing is kept.
        let kept = line_before_place(line);
        let lead = if kept.trim().is_empty() || has_program_prefix(line) {
            "A file could not be read. A file may be missing: project() marks missing ones, and the person must find them again in the editor."
                .to_string()
        } else {
            format!("{kept}(a place on this computer).")
        };
        return lead;
    }
    line.split(' ')
        .map(|w| {
            if is_relative_path(w) {
                "(a place on this computer)"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_program_prefix(line: &str) -> bool {
    line.match_indices('[').any(|(i, _)| {
        line[i..]
            .find(']')
            .is_some_and(|end| line[i..i + end].contains(" @ "))
    }) || line.to_lowercase().contains("error opening input")
}

fn has_drive_path(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len()).any(|i| {
        (i == 0 || !chars[i - 1].is_alphanumeric())
            && chars[i].is_ascii_alphabetic()
            && chars.get(i + 1) == Some(&':')
            && chars.get(i + 2).is_some_and(|c| *c == '\\' || *c == '/')
            && chars
                .get(i + 3)
                .is_some_and(|c| c.is_alphanumeric() || *c == '.')
    })
}

fn line_before_place(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let at = (0..chars.len()).find(|&i| {
        (i == 0 || !chars[i - 1].is_alphanumeric())
            && chars[i].is_ascii_alphabetic()
            && chars.get(i + 1) == Some(&':')
            && chars.get(i + 2).is_some_and(|c| *c == '\\' || *c == '/')
    });
    at.map_or(String::new(), |i| chars[..i].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_program_printed_is_never_passed_on() {
        let raw = "[in#0 @ 000001d] Error opening input: No such file or directory | Error opening input file proj\\pasted\\lake-sunrise.jpg.";
        let said = for_claude("tool_failed", raw);
        assert!(!said.contains("pasted") && !said.contains("in#0") && !said.contains("lake"));
        let said = for_claude("whatever", raw);
        assert!(!said.contains("in#0") && !said.contains("pasted"), "{said}");
    }

    #[test]
    fn places_are_cut_out_of_failures_and_answers() {
        assert_eq!(
            for_claude("x", "Cannot read C:\\Users\\Me Name\\folder\\a.mp4 now"),
            "Cannot read (a place on this computer)."
        );
        assert!(!for_claude("x", "gone: proj\\pasted\\a.jpg ok").contains("pasted"));
        assert!(
            !answer_for_claude("fine\nlost in C:\\Users\\Me Name\\x.png today\n").contains("Users")
        );
        // Words from a recording stay as they are.
        let words = "[1:02] he said and/or /gamble then c:3 and a\\b";
        assert_eq!(answer_for_claude(words), words);
    }
}
