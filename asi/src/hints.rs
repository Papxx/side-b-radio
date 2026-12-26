//! `wheel_hints = true` (off by default): what the controller's buttons do, on the radio wheel. The wheel has three lines
//! of text for a station (its name, the title, the artists) and we fill them already; the hint goes behind the artists
//! while the wheel is held open with the controller, and the volume takes their place for a moment after it was changed.
//! link.rs puts the line up the way it does a new song's (songs::set_song).
use crate::pad::VolumeButtons;
use std::time::Duration;

/// The volume stays up this long after its last change.
pub const VOLUME_FOR: Duration = Duration::from_secs(2);

/// What the buttons do with the wheel open ("" = nothing). `sony`: a DualSense or DualShock 4 is in use.
pub fn buttons(skip: bool, volume: VolumeButtons, sony: bool) -> String {
    let b = if sony { "Square/Circle" } else { "X/B" };
    match (skip, volume) {
        (true, VolumeButtons::Off) => format!("{b}: Song"),
        (true, VolumeButtons::Hold) => format!("{b}: Song, hold: Volume"),
        (true, VolumeButtons::UpDown) => format!("{b}: Song, Up/Down: Volume"),
        (false, VolumeButtons::Off) => String::new(),
        (false, VolumeButtons::Hold) => format!("Hold {b}: Volume"),
        (false, VolumeButtons::UpDown) => "Up/Down: Volume".into(),
    }
}

/// The volume, with a word at either end of its range.
pub fn volume(db: f32, min: f32, max: f32) -> String {
    let sign = if db > 0.0 { "+" } else { "" };
    let end = if db >= max { " (max)" } else if db <= min { " (min)" } else { "" };
    format!("Volume {sign}{db} dB{end}")
}

/// The wheel's third line: the volume while it is up, or the artists with the hint behind them.
pub fn line(artists: &str, hint: &str, volume: Option<&str>) -> String {
    match volume {
        Some(v) => v.into(),
        None if hint.is_empty() => artists.into(),
        None if artists.is_empty() => hint.into(),
        None => format!("{artists} | {hint}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use VolumeButtons::{Hold, Off, UpDown};

    #[test]
    fn the_hint_names_only_what_is_on() {
        let xbox = |skip, volume| buttons(skip, volume, false);
        assert_eq!(xbox(true, Hold), "X/B: Song, hold: Volume");
        assert_eq!(xbox(true, UpDown), "X/B: Song, Up/Down: Volume");
        assert_eq!(xbox(true, Off), "X/B: Song");
        assert_eq!(xbox(false, Hold), "Hold X/B: Volume");
        assert_eq!(xbox(false, UpDown), "Up/Down: Volume");
        assert_eq!(xbox(false, Off), "");
        assert_eq!(buttons(true, Hold, true), "Square/Circle: Song, hold: Volume");
    }

    #[test]
    fn the_volume_says_where_it_ends() {
        assert_eq!(volume(4.0, -20.0, 10.0), "Volume +4 dB");
        assert_eq!(volume(-2.5, -20.0, 10.0), "Volume -2.5 dB");
        assert_eq!(volume(0.0, -20.0, 10.0), "Volume 0 dB");
        assert_eq!(volume(10.0, -20.0, 10.0), "Volume +10 dB (max)");
        assert_eq!(volume(4.0, -20.0, 4.0), "Volume +4 dB (max)");
        assert_eq!(volume(-20.0, -20.0, 10.0), "Volume -20 dB (min)");
    }

    #[test]
    fn the_line_keeps_the_artists() {
        assert_eq!(line("Don Toliver", "", None), "Don Toliver");
        assert_eq!(line("Don Toliver", "X/B: Song", None), "Don Toliver | X/B: Song");
        assert_eq!(line("", "X/B: Song", None), "X/B: Song");
        assert_eq!(line("Don Toliver", "X/B: Song", Some("Volume +4 dB")), "Volume +4 dB");
        assert_eq!(line("Don Toliver", "", Some("Volume +4 dB")), "Volume +4 dB");
    }
}
