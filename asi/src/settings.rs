//! The settings of vi_radio.toml the link thread uses, and `live_settings = true` (off by default): a change saved in the
//! file is taken over while the game runs, instead of at the next game start.
//!
//! Only the link thread looks at the file (LOOK_EVERY), never the game's audio thread. A changed text counts once two
//! looks in a row read the same (a save caught half written is not taken), and a file that is missing or unreadable at
//! the moment (editors save by replacing it) changes nothing. The mod never writes vi_radio.toml.
use crate::eq::{preset, PRESETS, RANGE_DB};
use crate::link::{toml_bool, toml_num, toml_value, volume_db, VOLUME_DB};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LOOK_EVERY: Duration = Duration::from_millis(500);
/// Read once at the game's start (link.rs run: Loud; update.rs): a change waits for the next one, and the log says so.
const AT_START: [&str; 4] = ["normalize_local_files", "local_files_lufs", "auto_update", "auto_update_rc"];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub volume_db: f32,
    pub eq_preset: String,
    pub bass_db: f32,   // the preset's, unless the file has its own
    pub treble_db: f32,
    pub album_art: bool,
    pub pause_on_start: bool,
    pub continuous_playback: bool,
    pub controller_skip: bool,
    pub world_radios: bool,
    pub live_settings: bool,
    at_start: [Option<String>; 4], // the values of AT_START as written
}

impl Settings {
    pub fn parse(toml: &str) -> Settings {
        let on = |key: &str, default: bool| toml_bool(toml, key).unwrap_or(default);
        let name = toml_value(toml, "eq_preset").unwrap_or_default().replace(['"', '\''], "");
        let eq_preset = if matches!(name.as_str(), "" | "false") { "off".to_string() } else { name };
        let (bass, treble) = preset(&eq_preset).unwrap_or((0.0, 0.0));
        let tone = |key: &str, preset: f32| toml_num(toml, key).map_or(preset, |v| (v as f32).clamp(-RANGE_DB, RANGE_DB));
        Settings {
            volume_db: volume_db(toml).unwrap_or(0.0),
            eq_preset,
            bass_db: tone("bass_db", bass),
            treble_db: tone("treble_db", treble),
            album_art: on("album_art", false),
            pause_on_start: on("pause_on_start", true),
            continuous_playback: on("continuous_playback", false),
            controller_skip: on("controller_skip", true),
            world_radios: on("world_radios", false),
            live_settings: on("live_settings", false),
            at_start: AT_START.map(|key| toml_value(toml, key)),
        }
    }

    /// What to log about an `eq_preset` that does not exist.
    pub fn unknown_preset(&self) -> Option<String> {
        if preset(&self.eq_preset).is_some() { return None; }
        Some(format!("eq_preset = {} does not exist, so it changes nothing. There are: {}", self.eq_preset, PRESETS.map(|p| p.0).join(", ")))
    }

    /// What is different in `new`: `key = value` for each setting taken over now, and the keys that wait for the next
    /// game start.
    pub fn changes(&self, new: &Settings) -> (Vec<String>, Vec<&'static str>) {
        let mut now = Vec::new();
        if new.eq_preset != self.eq_preset { now.push(format!("eq_preset = {}", new.eq_preset)); }
        for (key, was, is) in [("volume_db", self.volume_db, new.volume_db), ("bass_db", self.bass_db, new.bass_db),
                               ("treble_db", self.treble_db, new.treble_db)] {
            if was != is { now.push(format!("{key} = {is}")); }
        }
        for (key, was, is) in [("album_art", self.album_art, new.album_art), ("pause_on_start", self.pause_on_start, new.pause_on_start),
                               ("continuous_playback", self.continuous_playback, new.continuous_playback),
                               ("controller_skip", self.controller_skip, new.controller_skip),
                               ("world_radios", self.world_radios, new.world_radios), ("live_settings", self.live_settings, new.live_settings)] {
            if was != is { now.push(format!("{key} = {is}")); }
        }
        let later = AT_START.into_iter().enumerate().filter(|&(i, _)| self.at_start[i] != new.at_start[i]).map(|(_, key)| key).collect();
        (now, later)
    }
}

/// The volume (dB) to give the station when it is asked to play at `volume` and the equalizer raises something by `boost`.
/// From about VOLUME_DB's top on, the loudest songs clip (link.rs); that room is for both together, so past it the volume
/// gives way.
pub fn station_db(volume: f32, boost: f32) -> f32 { volume.min(VOLUME_DB.1 as f32 - boost) }

/// Looks at vi_radio.toml for `live_settings`.
pub struct Watch {
    path: PathBuf,
    next: Instant,
    taken: String,         // the text the settings in use came from
    seen: Option<String>,  // another text, read once so far
}

impl Watch {
    pub fn new(path: PathBuf, taken: String) -> Watch { Watch { path, next: Instant::now() + LOOK_EVERY, taken, seen: None } }

    /// The file's new text, once, when it changed.
    pub fn poll(&mut self) -> Option<String> {
        if Instant::now() < self.next { return None; }
        self.next = Instant::now() + LOOK_EVERY;
        let read = std::fs::read_to_string(&self.path).ok();
        self.look(read)
    }

    fn look(&mut self, read: Option<String>) -> Option<String> {
        let before = self.seen.take();
        let text = read.filter(|t| *t != self.taken)?;
        if before.as_ref() == Some(&text) { self.taken = text.clone(); return Some(text); }
        self.seen = Some(text);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_originals() {
        let s = Settings::parse("");
        assert_eq!(s, Settings { volume_db: 0.0, eq_preset: "off".into(), bass_db: 0.0, treble_db: 0.0, album_art: false, pause_on_start: true, continuous_playback: false,
                                 controller_skip: true, world_radios: false, live_settings: false, at_start: [const { None }; 4] });
        assert_eq!(Settings::parse("volume_db = loud\nbass_db = much\nalbum_art = maybe\n# live_settings = true"), s); // not understood: the default
    }

    #[test]
    fn every_setting_is_read() {
        let s = Settings::parse("volume_db = -3.5\nbass_db = 4\ntreble_db = -2.5\nalbum_art = true\npause_on_start = false\ncontinuous_playback = true\n\
                                 controller_skip = false\nworld_radios = true\nlive_settings = true\nauto_update = ask");
        assert_eq!(s, Settings { volume_db: -3.5, eq_preset: "off".into(), bass_db: 4.0, treble_db: -2.5, album_art: true,
                                 pause_on_start: false, continuous_playback: true, controller_skip: false,
                                 world_radios: true, live_settings: true, at_start: [None, None, Some("ask".into()), None] });
    }

    #[test]
    fn changes_name_what_is_different() {
        let a = Settings::parse("volume_db = 4\nlocal_files_lufs = -14\nlive_settings = true");
        assert_eq!(a.changes(&a), (vec![], vec![]));
        // a line taken out goes back to the default; a value written differently but meaning the same is no change
        let b = Settings::parse("live_settings = true\nvolume_db = 4.0\nalbum_art = true\nlocal_files_lufs = -14");
        assert_eq!(a.changes(&b), (vec!["album_art = true".to_string()], vec![]));
        assert_eq!(b.changes(&a), (vec!["album_art = false".to_string()], vec![]));
        let c = Settings::parse("live_settings = false\nvolume_db = -2\nlocal_files_lufs = -11\nauto_update = on\npause_on_start = false\n\
                                 continuous_playback = true\ncontroller_skip = false\nworld_radios = true");
        assert_eq!(a.changes(&c), (["volume_db = -2", "pause_on_start = false", "continuous_playback = true", "controller_skip = false",
                                    "world_radios = true", "live_settings = false"].map(String::from).to_vec(),
                                   vec!["local_files_lufs", "auto_update"]));
    }

    #[test]
    fn bass_and_treble_are_held_to_their_range_and_noticed() {
        let s = Settings::parse("bass_db = 40\ntreble_db = -40");
        assert_eq!((s.bass_db, s.treble_db), (crate::eq::RANGE_DB, -crate::eq::RANGE_DB));
        assert_eq!(Settings::parse("").changes(&s), (vec!["bass_db = 12".to_string(), "treble_db = -12".to_string()], vec![]));
    }

    #[test]
    fn a_preset_sets_what_the_file_does_not() {
        let sound = |toml: &str| { let s = Settings::parse(toml); (s.eq_preset, s.bass_db, s.treble_db) };
        assert_eq!(sound("eq_preset = warm"), ("warm".into(), 3.0, -3.0));
        assert_eq!(sound("EQ_Preset = \"Bass_Boost\"  # more"), ("bass_boost".into(), 6.0, 0.0));
        assert_eq!(sound("eq_preset = 'night'"), ("night".into(), -6.0, -3.0));
        // the file's own values win, wherever they stand, 0 too; one that is not a number does not
        assert_eq!(sound("bass_db = 1\neq_preset = loudness"), ("loudness".into(), 1.0, 4.0));
        assert_eq!(sound("eq_preset = loudness\ntreble_db = 0"), ("loudness".into(), 5.0, 0.0));
        assert_eq!(sound("eq_preset = loudness\ntreble_db = high"), ("loudness".into(), 5.0, 4.0));
        assert_eq!(sound("eq_preset = off\nbass_db = 2"), ("off".into(), 2.0, 0.0));
        assert_eq!(sound("eq_preset = false"), ("off".into(), 0.0, 0.0));
        assert_eq!(sound("eq_preset ="), ("off".into(), 0.0, 0.0));
        assert_eq!(sound("eq_preset = rock"), ("rock".into(), 0.0, 0.0));
    }

    #[test]
    fn an_unknown_preset_is_named_with_the_ones_there_are() {
        for known in ["", "eq_preset = off", "eq_preset = voice"] { assert_eq!(Settings::parse(known).unknown_preset(), None); }
        assert_eq!(Settings::parse("eq_preset = rock").unknown_preset().as_deref(),
                   Some("eq_preset = rock does not exist, so it changes nothing. There are: off, bass_boost, treble_boost, loudness, warm, voice, night"));
    }

    #[test]
    fn a_changed_preset_is_noticed() {
        let (off, warm) = (Settings::parse(""), Settings::parse("eq_preset = warm"));
        assert_eq!(off.changes(&warm).0, ["eq_preset = warm", "bass_db = 3", "treble_db = -3"]);
        assert_eq!(warm.changes(&off).0, ["eq_preset = off", "bass_db = 0", "treble_db = 0"]);
        assert_eq!(off.changes(&Settings::parse("eq_preset = rock")).0, ["eq_preset = rock"]);
    }

    #[test]
    fn volume_and_equalizer_share_the_room_before_clipping() {
        assert_eq!(station_db(4.0, 0.0), 4.0);     // no equalizer: as asked
        assert_eq!(station_db(10.0, 0.0), 10.0);
        assert_eq!(station_db(0.0, 6.0), 0.0);     // room enough
        assert_eq!(station_db(4.0, 6.0), 4.0);
        assert_eq!(station_db(4.0, 9.0), 1.0);     // over it: the volume gives way
        assert_eq!(station_db(10.0, 12.0), -2.0);
        assert_eq!(station_db(-20.0, 12.0), -20.0);
    }

    #[test]
    fn a_change_counts_once_it_reads_the_same_twice() {
        let t = |s: &str| Some(s.to_string());
        let mut w = Watch::new(PathBuf::new(), "volume_db = 1".into());
        assert_eq!(w.look(t("volume_db = 1")), None);
        assert_eq!(w.look(t("volume_db = ")), None);     // a save caught half written
        assert_eq!(w.look(t("volume_db = 5")), None);
        assert_eq!(w.look(t("volume_db = 5")), t("volume_db = 5"));
        assert_eq!(w.look(t("volume_db = 5")), None);    // once
        assert_eq!(w.look(None), None);                  // replaced by an editor just now, or deleted: as it was
        assert_eq!(w.look(None), None);
        assert_eq!(w.look(t("volume_db = 6")), None);
        assert_eq!(w.look(None), None);                  // gone in between: the two looks must follow each other
        assert_eq!(w.look(t("volume_db = 6")), None);
        assert_eq!(w.look(t("volume_db = 5")), None);    // changed back before it counted
        assert_eq!(w.look(t("volume_db = 6")), None);
        assert_eq!(w.look(t("volume_db = 6")), t("volume_db = 6"));
    }

    #[test]
    fn the_file_is_read_at_most_every_half_second() {
        let dir = std::env::temp_dir().join(format!("vi_radio_settings_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("vi_radio.toml");
        std::fs::write(&p, "album_art = true").unwrap();
        let mut w = Watch::new(p, String::new());
        assert_eq!(w.poll(), None);                      // not due yet
        w.next = Instant::now();
        assert_eq!(w.poll(), None);                      // first look
        assert_eq!(w.poll(), None);                      // not due yet
        w.next = Instant::now();
        assert_eq!(w.poll().as_deref(), Some("album_art = true"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
