//! Numbers in fields: how they are written, read and dragged. Apart from the drawing so it can be tested.

/// "1.25x", "37%", "6.2 s": as many decimals as the step needs, then the unit as the caller writes it.
pub fn show(value: f64, step: f64, unit: &str) -> String {
    let mut decimals = 0;
    let mut s = step.abs();
    while decimals < 4 && (s - s.round()).abs() > 1e-9 {
        s *= 10.0;
        decimals += 1;
    }
    format!("{value:.decimals$}{unit}")
}

/// What a person typed. The unit may be left out or written; a comma counts as a decimal point.
pub fn read(text: &str, unit: &str) -> Option<f64> {
    let text = text.trim();
    let text = text.strip_suffix(unit.trim()).unwrap_or(text).trim();
    let value: f64 = text.replace(',', ".").parse().ok()?;
    value.is_finite().then_some(value)
}

/// The nearest value that the field can have: inside the range, and a whole number of steps from its start.
pub fn snap(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let stepped = if step > 0.0 {
        min + ((value - min) / step).round() * step
    } else {
        value
    };
    // Rounding to the step may leave 0.30000000000000004: keep what can be written.
    let tidy = (stepped * 1e6).round() / 1e6;
    tidy.clamp(min, max)
}

/// A value after dragging `pixels` to the right from `start`. The whole range takes 200 pixels, and ten
/// times as many with `fine`, so that any value can be reached.
pub fn dragged(start: f64, pixels: f64, min: f64, max: f64, step: f64, fine: bool) -> f64 {
    let per_pixel = (max - min) / if fine { 2000.0 } else { 200.0 };
    snap(start + pixels * per_pixel, min, max, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_as_many_decimals_as_the_step_needs() {
        assert_eq!(show(80.0, 1.0, "%"), "80%");
        assert_eq!(show(1.25, 0.05, "x"), "1.25x");
        assert_eq!(show(2.0, 0.1, " s"), "2.0 s");
    }

    #[test]
    fn reads_what_people_type() {
        assert_eq!(read(" 80% ", "%"), Some(80.0));
        assert_eq!(read("1,5 x", "x"), Some(1.5));
        assert_eq!(read("2", " s"), Some(2.0));
        assert_eq!(read("two", "x"), None);
        assert_eq!(read("", "x"), None);
        assert_eq!(read("inf", ""), None);
    }

    #[test]
    fn snaps_into_range_and_to_the_step() {
        assert_eq!(snap(250.0, 0.0, 200.0, 1.0), 200.0);
        assert_eq!(snap(0.3, 0.25, 4.0, 0.05), 0.3);
        assert_eq!(snap(0.07, 0.0, 1.0, 0.05), 0.05);
        assert_eq!(snap(-3.0, 0.0, 1.0, 0.0), 0.0);
    }

    #[test]
    fn dragging_the_whole_range_takes_200_pixels_and_shift_makes_it_finer() {
        assert_eq!(dragged(100.0, 12.0, 0.0, 200.0, 1.0, false), 112.0);
        assert_eq!(dragged(100.0, 12.0, 0.0, 200.0, 1.0, true), 101.0);
        assert_eq!(dragged(100.0, 400.0, 0.0, 200.0, 1.0, false), 200.0);
        assert_eq!(dragged(1.0, -10.0, 0.25, 4.0, 0.05, false), 0.8);
    }
}
