//! How times are written on screen.

use editor_core::{Frames, Rate};

/// "1:02:03" or "2:03".
pub fn clock(at: Frames, rate: Rate) -> String {
    let s = at.seconds(rate).max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "0:12:04.50", for the time under the preview.
pub fn exact(at: Frames, rate: Rate) -> String {
    // Whole hundredths first, so that 59.999 never shows as 60.00.
    let hundredths = (at.seconds(rate).max(0.0) * 100.0 + 1e-6) as i64;
    let s = hundredths / 100;
    format!(
        "{}:{:02}:{:02}.{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        hundredths % 100
    )
}

/// "4.2 s"
pub fn length(of: Frames, rate: Rate) -> String {
    format!("{:.1} s", of.seconds(rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_times() {
        assert_eq!(clock(Frames(30 * 3723), Rate::THIRTY), "1:02:03");
        assert_eq!(clock(Frames(30 * 63), Rate::THIRTY), "1:03");
        assert_eq!(exact(Frames(30 * 724 + 15), Rate::THIRTY), "0:12:04.50");
    }
}
