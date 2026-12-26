//! Music on foot, started in the phone app (`phone_app`, phone.rs): with no radio on, Spotify plays as it does without
//! the game, at its own volume and not through the station. Only the rules are here; link.rs asks them at each tick and
//! does what they say.
//! - Play in the app starts it, pause ends it. The station takes it over while it is on and hands it back playing.
//! - It waits while the player's radio is on another station, unless it was started then.
//! - Paused somewhere else (in Spotify, with a media key), it is over: nothing here starts it again.
//! - With the station on, pause in the app holds the station's music until play is pressed or the station is left.
use std::time::{Duration, Instant};

/// The player's radio is on another station, or no more, once it says so this long (getting out of a car it says so for a moment).
const SETTLE: Duration = Duration::from_secs(1);
/// Spotify may still say "playing" this long after it was paused; playing after that, someone else started it.
const LAG: Duration = Duration::from_millis(1500);
/// Not playing for this long (it takes a moment between two songs), it was paused somewhere else.
const STOPPED: Duration = Duration::from_secs(3);
/// The station left this long: what was held there is over.
const AWAY: Duration = Duration::from_secs(5);

/// What link.rs sees at a tick: our station is on, the player's radio is on another one, Spotify plays, Spotify plays on
/// unheard after the station was left (link.rs GRACE), the game window is closing.
#[derive(Clone, Copy, Default, Debug)]
pub struct Look { pub station: bool, pub other: bool, pub playing: bool, pub grace: bool, pub closing: bool }
impl Look {
    /// Spotify's music reaches the player.
    pub fn heard(&self) -> bool { self.playing && (self.station || !self.grace) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Do { Nothing, Play, Pause }

#[derive(Default)]
pub struct Foot {
    on: bool,
    held: Option<Instant>,           // the station's music, paused in the app then
    waits: Option<Instant>,          // paused then for the radio's other station
    despite: bool,                   // started while the radio is on another station: plays over it
    other: Option<(bool, Instant)>,  // Look::other, and since when
    stopped: Option<Instant>,
    away: Option<Instant>,           // the station is off since then
}

impl Foot {
    /// Music on foot was started and not ended (it may be waiting, or the station has it).
    pub fn on(&self) -> bool { self.on }
    /// The station's music is paused by the player: link.rs does not start it.
    pub fn held(&self) -> bool { self.held.is_some() }
    /// Play / pause, or a skip while nothing plays (`Do::Play` then).
    pub fn toggle(&mut self, l: &Look, at: Instant) -> Do {
        let pause = l.heard();
        self.held = (pause && l.station).then_some(at);
        self.on = !pause && (self.on || !l.station);
        self.waits = None;
        self.stopped = None;
        self.despite = l.other;
        if pause { Do::Pause } else { Do::Play }
    }
    pub fn tick(&mut self, l: &Look, at: Instant) -> Do {
        let past = |t: Instant, d: Duration| at.saturating_duration_since(t) >= d;
        if self.other.map(|o| o.0) != Some(l.other) { self.other = Some((l.other, at)); }
        let other = self.other.filter(|o| past(o.1, SETTLE)).map(|o| o.0); // None: not settled yet
        if l.station {
            self.away = None;
            (self.waits, self.stopped, self.despite) = (None, None, false);
            if l.playing && self.held.is_some_and(|t| past(t, LAG)) { self.held = None; }
            return Do::Nothing;
        }
        if past(*self.away.get_or_insert(at), AWAY) { self.held = None; }
        if !self.on { return Do::Nothing; }
        if l.closing {
            self.end();
            return if l.playing { Do::Pause } else { Do::Nothing };
        }
        if l.grace { return Do::Nothing; } // link.rs hands it over first
        if other == Some(false) { self.despite = false; }
        if let Some(since) = self.waits {
            if other == Some(false) { self.waits = None; return Do::Play; }
            // playing all the same: the player started it, or it does not let itself be paused
            if l.playing && past(since, LAG) { self.waits = None; self.despite = true; }
            return Do::Nothing;
        }
        if l.playing {
            self.stopped = None;
            if other == Some(true) && !self.despite { self.waits = Some(at); return Do::Pause; }
        } else if past(*self.stopped.get_or_insert(at), STOPPED) {
            self.end();
        }
        Do::Nothing
    }
    /// Spotify is not there any more.
    pub fn end(&mut self) { *self = Foot::default(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Do::*;

    /// A game with a Spotify that does what it is told, unless `deaf`; ticks of 250 ms.
    struct Game { foot: Foot, look: Look, at: Instant, deaf: bool }
    impl Game {
        fn new() -> Game { Game { foot: Foot::default(), look: Look::default(), at: Instant::now(), deaf: false } }
        fn obey(&mut self, d: Do) -> Do {
            if !self.deaf { match d { Play => self.look.playing = true, Pause => self.look.playing = false, Nothing => {} } }
            d
        }
        fn press(&mut self) -> Do { let d = self.foot.toggle(&self.look, self.at); self.obey(d) }
        /// What was asked for in the next `ms`, without the ticks that asked for nothing.
        fn run(&mut self, ms: u64) -> Vec<Do> {
            (0..ms / 250).filter_map(|_| {
                self.at += Duration::from_millis(250);
                let d = self.foot.tick(&self.look, self.at);
                (self.obey(d) != Nothing).then_some(d)
            }).collect()
        }
    }

    #[test]
    fn nothing_happens_without_the_app() {
        let mut g = Game::new();
        for (station, other, playing) in [(false, false, false), (false, false, true), (false, true, true), (true, false, true), (true, false, false)] {
            g.look = Look { station, other, playing, ..Look::default() };
            assert_eq!(g.run(20_000), [], "{:?}", g.look);
            assert!(!g.foot.on() && !g.foot.held());
        }
        g.look = Look { playing: true, closing: true, ..Look::default() };
        assert_eq!(g.run(2_000), []);
    }

    #[test]
    fn play_and_pause_on_foot() {
        let mut g = Game::new();
        assert_eq!(g.press(), Play);
        assert!(g.foot.on());
        assert_eq!(g.run(60_000), []);
        assert_eq!(g.press(), Pause);
        assert!(!g.foot.on());
        assert_eq!(g.run(60_000), []);
        // music somebody else started on the PC can be paused, and is the app's once it is started again
        g.look.playing = true;
        assert_eq!((g.press(), g.foot.on(), g.press(), g.foot.on()), (Pause, false, Play, true));
    }

    #[test]
    fn paused_somewhere_else_it_is_over() {
        let mut g = Game::new();
        g.press();
        g.run(5_000);
        g.look.playing = false; // between two songs
        assert_eq!(g.run(1_500), []);
        g.look.playing = true;
        assert_eq!(g.run(1_000), []);
        g.look.playing = false; // for good
        assert_eq!(g.run(2_500), []);
        assert!(g.foot.on());
        assert_eq!(g.run(1_000), []);
        assert!(!g.foot.on());
        // a Spotify that never starts: given up, not asked for ever
        let mut g = Game::new();
        g.deaf = true;
        assert_eq!(g.press(), Play);
        assert_eq!(g.run(10_000), []);
        assert!(!g.foot.on());
    }

    #[test]
    fn it_waits_for_another_station_on_the_radio() {
        let mut g = Game::new();
        g.press();
        g.run(2_000);
        g.look.other = true; // into a car with its radio on
        assert_eq!(g.run(750), []);
        assert_eq!(g.run(30_000), [Pause]);
        assert!(g.foot.on() && !g.look.playing);
        g.look.other = false; // out again
        assert_eq!(g.run(750), []);
        assert_eq!(g.run(30_000), [Play]);
        // a moment of another station (getting out of a car) is none
        g.look.other = true;
        assert_eq!(g.run(500), []);
        g.look.other = false;
        assert_eq!(g.run(30_000), []);
    }

    #[test]
    fn started_over_another_station_it_plays_on() {
        let mut g = Game::new();
        g.look.other = true;
        g.run(5_000);
        assert_eq!(g.press(), Play);
        assert_eq!(g.run(30_000), []);
        g.look.other = false; // that was for this one time
        assert_eq!(g.run(5_000), []);
        g.look.other = true;
        assert_eq!(g.run(5_000), [Pause]);
        assert_eq!(g.press(), Play); // pressed while it waits
        assert_eq!(g.run(30_000), []);
        // started on the PC while it waits: the same, and never a fight over it
        g.look.other = false;
        g.run(5_000);
        g.look.other = true;
        assert_eq!(g.run(5_000), [Pause]);
        g.look.playing = true;
        assert_eq!(g.run(30_000), []);
        // nor with a Spotify that does not let itself be paused
        g.look.other = false;
        g.run(5_000);
        g.deaf = true;
        g.look.other = true;
        assert_eq!(g.run(30_000), [Pause]);
    }

    #[test]
    fn the_station_takes_it_over_and_gives_it_back() {
        let mut g = Game::new();
        g.press();
        g.run(2_000);
        g.look.station = true;
        assert_eq!(g.run(60_000), []);
        assert!(g.foot.on());
        g.look.station = false; // left: it plays on, first unheard
        g.look.grace = true;
        assert_eq!(g.run(2_000), []);
        g.look.grace = false;
        assert_eq!(g.run(60_000), []);
        assert!(g.foot.on());
        // waiting for another station, then tuned to ours: no longer waiting when that is left
        g.look.other = true;
        assert_eq!(g.run(5_000), [Pause]);
        g.look = Look { station: true, playing: true, ..Look::default() }; // link.rs plays it
        g.run(5_000);
        g.look.station = false;
        assert_eq!(g.run(5_000), []);
        assert!(g.foot.on());
    }

    #[test]
    fn pause_holds_the_stations_music() {
        let mut g = Game::new();
        g.look = Look { station: true, playing: true, ..Look::default() };
        g.run(5_000);
        assert_eq!(g.press(), Pause);
        assert!(g.foot.held() && !g.foot.on());
        assert_eq!(g.run(60_000), []);
        assert!(g.foot.held());
        g.look.station = false; // a short gap in the game's playing
        g.run(3_000);
        g.look.station = true;
        g.run(1_000);
        assert!(g.foot.held());
        assert_eq!(g.press(), Play);
        assert!(!g.foot.held() && !g.foot.on());
        g.press();
        g.look.station = false; // left for good: next time the station plays
        g.run(6_000);
        assert!(!g.foot.held());
        // music on foot, taken over by the station and paused there: over
        let mut g = Game::new();
        g.press();
        g.look.station = true;
        g.run(1_000);
        assert_eq!((g.press(), g.foot.on(), g.foot.held()), (Pause, false, true));
    }

    #[test]
    fn a_held_station_started_in_spotify_plays() {
        let mut g = Game::new();
        g.look = Look { station: true, playing: true, ..Look::default() };
        g.deaf = true; // it still says "playing" for a moment
        g.press();
        g.run(1_250);
        assert!(g.foot.held());
        g.look.playing = false;
        g.run(10_000);
        assert!(g.foot.held());
        g.look.playing = true;
        g.run(250);
        assert!(!g.foot.held());
    }

    #[test]
    fn play_right_after_the_station_was_left_is_heard() {
        let mut g = Game::new();
        g.look = Look { playing: true, grace: true, ..Look::default() }; // Spotify plays, but unheard
        assert!(!g.look.heard());
        assert_eq!(g.press(), Play);
        assert!(g.foot.on());
    }

    #[test]
    fn it_ends_with_the_game() {
        let mut g = Game::new();
        g.press();
        g.run(2_000);
        g.look.closing = true;
        assert_eq!(g.run(2_000), [Pause]);
        assert!(!g.foot.on());
        // on the station close.rs does it
        let mut g = Game::new();
        g.press();
        g.look.station = true;
        g.look.closing = true;
        assert_eq!(g.run(2_000), []);
    }
}
