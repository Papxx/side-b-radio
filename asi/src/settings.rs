//! The settings of vi_radio.toml the link thread uses, and `live_settings = true` (off by default): a change saved in the
//! file is taken over while the game runs, instead of at the next game start.
//!
//! Only the link thread looks at the file (LOOK_EVERY), never the game's audio thread. A changed text counts once two
//! looks in a row read the same (a save caught half written is not taken), and a file that is missing, empty or
//! unreadable at the moment (editors save by replacing it) changes nothing. The mod never writes vi_radio.toml.
use crate::eq::{preset, PRESETS, RANGE_DB};
use crate::link::{toml_bool, toml_num, toml_value, volume_db, VOLUME_DB};
use crate::pad::VolumeButtons;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LOOK_EVERY: Duration = Duration::from_millis(500);
/// Read once at the game's start (link.rs run: Loud; update.rs; player.rs): a change waits for the next one, and the log says so.
const AT_START: [&str; 6] = ["normalize_local_files", "local_files_lufs", "auto_update", "auto_update_rc", "player", "phone_app_icon"];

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
    pub controller_volume: String,
    pub wheel_hints: bool,
    pub phone_app: bool,
    pub phone_app_icon: bool,
    pub world_radios: bool,
    pub live_settings: bool,
    at_start: [Option<String>; 6], // the values of AT_START as written
}

impl Settings {
    pub fn parse(toml: &str) -> Settings {
        let on = |key: &str, default: bool| toml_bool(toml, key).unwrap_or(default);
        let name = |key: &str| match toml_value(toml, key).unwrap_or_default().replace(['"', '\''], "") {
            v if matches!(v.as_str(), "" | "false") => "off".to_string(),
            v => v,
        };
        let eq_preset = name("eq_preset");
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
            controller_volume: name("controller_volume"),
            wheel_hints: on("wheel_hints", false),
            phone_app: on("phone_app", false),
            phone_app_icon: on("phone_app_icon", true),
            world_radios: on("world_radios", false),
            live_settings: on("live_settings", false),
            at_start: AT_START.map(|key| toml_value(toml, key)),
        }
    }

    /// The controller's volume buttons.
    pub fn volume_buttons(&self) -> VolumeButtons { VolumeButtons::parse(&self.controller_volume).unwrap_or(VolumeButtons::Off) }

    /// What to log about names that do not exist.
    pub fn unknown(&self) -> Vec<String> {
        let mut names = Vec::new();
        if preset(&self.eq_preset).is_none() { names.push(("eq_preset", &self.eq_preset, PRESETS.map(|p| p.0).join(", "))); }
        if VolumeButtons::parse(&self.controller_volume).is_none() {
            names.push(("controller_volume", &self.controller_volume, "off, hold, up_down".into()));
        }
        names.iter().map(|(key, is, all)| format!("{key} = {is} does not exist and counts as off. There are: {all}")).collect()
    }

    /// What is different in `new`: `key = value` for each setting taken over now, and the keys that wait for the next
    /// game start.
    pub fn changes(&self, new: &Settings) -> (Vec<String>, Vec<&'static str>) {
        let mut now = Vec::new();
        for (key, was, is) in [("eq_preset", &self.eq_preset, &new.eq_preset), ("controller_volume", &self.controller_volume, &new.controller_volume)] {
            if was != is { now.push(format!("{key} = {is}")); }
        }
        for (key, was, is) in [("volume_db", self.volume_db, new.volume_db), ("bass_db", self.bass_db, new.bass_db),
                               ("treble_db", self.treble_db, new.treble_db)] {
            if was != is { now.push(format!("{key} = {is}")); }
        }
        for (key, was, is) in [("album_art", self.album_art, new.album_art), ("pause_on_start", self.pause_on_start, new.pause_on_start),
                               ("continuous_playback", self.continuous_playback, new.continuous_playback),
                               ("controller_skip", self.controller_skip, new.controller_skip), ("wheel_hints", self.wheel_hints, new.wheel_hints),
                               ("phone_app", self.phone_app, new.phone_app),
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

/// One press of the controller's volume buttons (dB).
const PRESS_DB: f32 = 2.0;
/// The lowest and the highest volume the presses reach.
pub fn press_range(boost: f32) -> (f32, f32) { (VOLUME_DB.0 as f32, VOLUME_DB.1 as f32 - boost) }
/// The station's volume (dB) after `presses` of them (louder positive), from the volume it really plays at now.
pub fn pressed_db(volume: f32, boost: f32, presses: i32) -> f32 {
    let (min, max) = press_range(boost);
    (station_db(volume, boost) + PRESS_DB * presses as f32).clamp(min, max)
}

/// vi_radio.toml's text, without the mark some editors put in front of UTF-8 (the first line would not be understood).
pub fn read(path: &std::path::Path) -> std::io::Result<String> {
    std::fs::read_to_string(path).map(|t| t.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(t))
}

/// Looks at vi_radio.toml for `live_settings`.
pub struct Watch {
    path: PathBuf,
    next: Instant,
    taken: String,         // the text the settings in use came from
    seen: Option<String>,  // another text, read once so far
    not_text: bool,        // the file is there, but not as UTF-8 (logged once)
}

impl Watch {
    pub fn new(path: PathBuf, taken: String) -> Watch { Watch { path, next: Instant::now() + LOOK_EVERY, taken, seen: None, not_text: false } }

    /// The file's new text, once, when it changed.
    pub fn poll(&mut self) -> Option<String> {
        if Instant::now() < self.next { return None; }
        self.next = Instant::now() + LOOK_EVERY;
        let read = read(&self.path);
        let not_text = matches!(&read, Err(e) if e.kind() == std::io::ErrorKind::InvalidData);
        if not_text && !self.not_text { crate::log("link: vi_radio.toml is not saved as UTF-8 text, so the settings stay as they were (Notepad: Save as, Encoding: UTF-8)"); }
        self.not_text = not_text;
        self.look(read.ok())
    }

    fn look(&mut self, read: Option<String>) -> Option<String> {
        let before = self.seen.take();
        let text = read.filter(|t| !t.trim().is_empty() && *t != self.taken)?;
        if before.as_ref() == Some(&text) { self.taken = text.clone(); return Some(text); }
        self.seen = Some(text);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_player_waits_for_the_next_start() {
        let was = Settings::parse("volume_db = 2");
        assert_eq!(was.changes(&Settings::parse("volume_db = 2\nplayer = deezer")), (vec![], vec!["player"]));
    }

    #[test]
    fn the_phone_app_is_off_and_its_own_picture_on_unless_the_file_says_otherwise() {
        for toml in ["", "# phone_app = true\n# phone_app_icon = false", "phone_app = maybe\nphone_app_icon = maybe", "phone_ap = true\nphone_app_icons = false"] {
            let s = Settings::parse(toml);
            assert_eq!((s.phone_app, s.phone_app_icon), (false, true), "{toml}");
        }
        let s = Settings::parse("phone_app = true\nphone_app_icon = false");
        assert_eq!((s.phone_app, s.phone_app_icon), (true, false));
        // a picture that was made stays with VISE until the game ends
        assert_eq!(Settings::parse("phone_app = true").changes(&s), (vec![], vec!["phone_app_icon"]));
    }

    #[test]
    fn defaults_are_the_originals() {
        let s = Settings::parse("");
        assert_eq!(s, Settings { volume_db: 0.0, eq_preset: "off".into(), bass_db: 0.0, treble_db: 0.0, album_art: false, pause_on_start: true, continuous_playback: false,
                                 controller_skip: true, controller_volume: "off".into(), wheel_hints: false, phone_app: false, phone_app_icon: true, world_radios: false, live_settings: false, at_start: [const { None }; 6] });
        assert_eq!(Settings::parse("volume_db = loud\nbass_db = much\nalbum_art = maybe\n# live_settings = true"), s); // not understood: the default
    }

    #[test]
    fn every_setting_is_read() {
        let s = Settings::parse("volume_db = -3.5\nbass_db = 4\ntreble_db = -2.5\nalbum_art = true\npause_on_start = false\ncontinuous_playback = true\n\
                                 controller_skip = false\nworld_radios = true\nlive_settings = true\nauto_update = ask");
        assert_eq!(s, Settings { volume_db: -3.5, eq_preset: "off".into(), bass_db: 4.0, treble_db: -2.5, album_art: true,
                                 pause_on_start: false, continuous_playback: true, controller_skip: false,
                                 controller_volume: "off".into(), wheel_hints: false, phone_app: false, phone_app_icon: true, world_radios: true, live_settings: true, at_start: [None, None, Some("ask".into()), None, None, None] });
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
        for known in ["", "eq_preset = off", "eq_preset = voice"] { assert!(Settings::parse(known).unknown().is_empty()); }
        assert_eq!(Settings::parse("eq_preset = rock").unknown(),
                   ["eq_preset = rock does not exist and counts as off. There are: off, bass_boost, treble_boost, loudness, warm, voice, night"]);
    }

    #[test]
    fn a_changed_preset_is_noticed() {
        let (off, warm) = (Settings::parse(""), Settings::parse("eq_preset = warm"));
        assert_eq!(off.changes(&warm).0, ["eq_preset = warm", "bass_db = 3", "treble_db = -3"]);
        assert_eq!(warm.changes(&off).0, ["eq_preset = off", "bass_db = 0", "treble_db = 0"]);
        assert_eq!(off.changes(&Settings::parse("eq_preset = rock")).0, ["eq_preset = rock"]);
    }

    #[test]
    fn the_controllers_volume_buttons_are_off_unless_chosen() {
        let read = |toml: &str| { let s = Settings::parse(toml); (s.volume_buttons(), s.unknown()) };
        for off in ["", "controller_volume = off", "controller_volume = false", "controller_volume ="] {
            assert_eq!(read(off), (VolumeButtons::Off, vec![]), "{off}");
        }
        assert_eq!(read("controller_volume = HOLD"), (VolumeButtons::Hold, vec![]));
        assert_eq!(read("controller_volume = \"up_down\""), (VolumeButtons::UpDown, vec![]));
        assert_eq!(read("controller_volume = lb_rb"), (VolumeButtons::Off,
                   vec!["controller_volume = lb_rb does not exist and counts as off. There are: off, hold, up_down".to_string()]));
        assert_eq!(Settings::parse("").changes(&Settings::parse("controller_volume = hold\nwheel_hints = true\nphone_app = true")).0,
                   ["controller_volume = hold", "wheel_hints = true", "phone_app = true"]);
    }

    #[test]
    fn each_press_is_2_db_within_the_range() {
        assert_eq!(pressed_db(0.0, 0.0, 1), 2.0);
        assert_eq!(pressed_db(-3.0, 0.0, -2), -7.0);
        assert_eq!(pressed_db(9.0, 0.0, 1), 10.0);
        assert_eq!(pressed_db(-19.0, 0.0, -3), -20.0);
        // the equalizer takes from the room at the top (station_db): no presses into the void there
        assert_eq!(pressed_db(0.0, 6.0, 3), 4.0);
        assert_eq!(pressed_db(10.0, 6.0, -1), 2.0); // it played at 4, not at 10
        assert_eq!(pressed_db(10.0, 6.0, 1), 4.0);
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
        assert_eq!((w.look(t("")), w.look(t("")), w.look(t(" \r\n")), w.look(t(" \r\n"))), (None, None, None, None)); // emptied: too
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
        // Notepad's other encodings: with a BOM the first line counts too, UTF-16 changes nothing and is told once
        let mut save = |bytes: &[u8]| {
            std::fs::write(dir.join("vi_radio.toml"), bytes).unwrap();
            let mut got = None;
            for _ in 0..2 { w.next = Instant::now(); got = w.poll(); }
            (got, w.not_text)
        };
        assert_eq!(save(b"\xef\xbb\xbflive_settings = true"), (Some("live_settings = true".to_string()), false));
        assert_eq!(save(b"\xff\xfea\0"), (None, true));
        assert_eq!(save(b"album_art = false"), (Some("album_art = false".to_string()), false));
        let _ = std::fs::remove_dir_all(dir);
    }
}
