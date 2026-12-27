//! The music app the station plays, `player` in vi_radio.toml: Spotify (the default) or the Deezer desktop app. Read once,
//! at the game's start.
//!
//! Both are desktop apps whose own processes play the sound and which show up in Windows' media controls, so the station
//! works the same way with each: link.rs finds the media session by its app id, beat.rs the sound and inject.rs the volume
//! by the program's name. What only Spotify has stays off for the other: every artist and the volume slider from its
//! window (artists.rs, diag.rs), and the loudness of its local files (loud.rs, files.rs).
//! Deezer's ids and that it works this way are from SrCapuchino's pull request for the original
//! (c4k3ss/GTA-VI-Spotify-Radio#16), where it was tried in the game; this fork has not tried it.
use std::sync::OnceLock;

#[derive(PartialEq, Debug)]
pub struct Player {
    /// The value of `player`.
    key: &'static str,
    /// The station's name on the wheel, and the app's.
    pub name: &'static str,
    /// The program; the first process of that name whose parent is not one too has the sound.
    exe: &'static str,
    /// In the media session's app id (SourceAppUserModelId), in lowercase.
    id: &'static str,
    /// The radius of the round picture inside its icon (256 x 256), for the phone's round tile.
    pub disc: f32,
}

pub static SPOTIFY: Player = Player { key: "spotify", name: "Spotify", exe: "Spotify.exe", id: "spotify", disc: 100.0 };
pub static DEEZER: Player = Player { key: "deezer", name: "Deezer", exe: "Deezer.exe", id: "deezer", disc: 119.0 };
static ALL: [&Player; 2] = [&SPOTIFY, &DEEZER];

static CHOSEN: OnceLock<&'static Player> = OnceLock::new();

/// The player of this run.
pub fn get() -> &'static Player {
    CHOSEN.get_or_init(|| {
        let toml = crate::settings::read(&crate::our_dir().join("vi_radio.toml")).unwrap_or_default();
        let (player, unknown) = chosen(&toml);
        if let Some(v) = unknown { crate::log(&format!("player: player = {v} does not exist and counts as spotify. There are: spotify, deezer")); }
        player
    })
}

/// The player `vi_radio.toml` asks for, and the value if there is none of that name.
fn chosen(toml: &str) -> (&'static Player, Option<String>) {
    let v = crate::link::toml_value(toml, "player").unwrap_or_default().replace(['"', '\''], "");
    if v.is_empty() { return (&SPOTIFY, None); }
    ALL.iter().find(|p| p.key == v).map_or((&SPOTIFY, Some(v)), |p| (p, None))
}

impl Player {
    pub fn is_spotify(&self) -> bool { self.key == SPOTIFY.key }
    /// The media session's app id is this app's.
    pub fn is_session(&self, app_id: &str) -> bool { app_id.to_lowercase().contains(self.id) }
    /// The program's name is this app's.
    pub fn is_exe(&self, name: &str) -> bool { name.eq_ignore_ascii_case(self.exe) }
    /// The station's built-in icon: the original's for Spotify, a record for any other.
    pub fn icon(&self) -> &'static [u8] {
        if self.is_spotify() { include_bytes!("../../assets/icon.png") } else { include_bytes!("../../assets/icon_record.png") }
    }
    /// A file of ours about this app: each has its own, so that one app never gets the other's volume.
    pub fn file(&self, what: &str) -> String { format!("vi_radio_{}_{what}.txt", self.key) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_unless_another_is_asked_for() {
        assert_eq!(chosen(""), (&SPOTIFY, None));
        assert_eq!(chosen("player = spotify"), (&SPOTIFY, None));
        assert_eq!(chosen("player = deezer"), (&DEEZER, None));
        assert_eq!(chosen("Player = \"Deezer\"  # mine"), (&DEEZER, None));
        assert_eq!(chosen("player = 'deezer'\nplayer = spotify"), (&SPOTIFY, None)); // the last one counts, as elsewhere
        assert_eq!(chosen("player = tidal"), (&SPOTIFY, Some("tidal".into())));
        assert_eq!(chosen("player ="), (&SPOTIFY, None));
    }

    #[test]
    fn each_is_found_by_its_own_ids_only() {
        let sessions = [(&SPOTIFY, "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), (&SPOTIFY, "Spotify.exe"), (&DEEZER, "deezer"),
                        (&DEEZER, "Deezer.62021768415AF_q7m17pa7q8kj0!Deezer.Music")];
        for (whose, id) in sessions {
            for p in ALL { assert_eq!(p.is_session(id), p == whose, "{} {id}", p.name); }
        }
        for p in ALL {
            assert!(!p.is_session("chrome.exe") && !p.is_session(""));
            assert!(p.is_exe(p.exe) && p.is_exe(&p.exe.to_uppercase()) && !p.is_exe("explorer.exe"));
        }
        assert!(!SPOTIFY.is_exe("Deezer.exe") && !DEEZER.is_exe("Spotify.exe"));
    }

    #[test]
    fn spotifys_files_keep_their_names_and_the_others_have_their_own() {
        assert_eq!(SPOTIFY.file("volume"), "vi_radio_spotify_volume.txt"); // the original's
        assert_eq!(SPOTIFY.file("devices"), "vi_radio_spotify_devices.txt");
        assert_eq!(DEEZER.file("volume"), "vi_radio_deezer_volume.txt");
    }

    #[test]
    fn each_has_an_icon_the_wheel_can_show() {
        for p in ALL { assert_eq!(crate::art::decode_icon(p.icon()).unwrap().unwrap().len(), crate::icon::PIXELS, "{}", p.name); }
    }

    #[test]
    fn the_tests_play_spotify() { assert!(get().is_spotify() && !DEEZER.is_spotify()); }
}
