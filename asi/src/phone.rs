//! `phone_app = true` (off by default): a Spotify app on the in-game phone, with the song, its cover, play / pause and
//! skipping, and music on foot (foot.rs).
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Instant;

/// What was pressed in the app; link.rs acts on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press { PlayPause, Next, Previous, Louder, Quieter }

/// What the app shows of Spotify.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Now {
    pub spotify: bool,          // it is running
    pub title: String,
    pub artists: String,
    pub playing: bool,          // and heard
    pub volume: Option<String>, // the station's, while it is on
}

/// The app has the controller: it is open, or the B that closed it is not let go yet (vicehook.rs sets it).
pub static OPEN: AtomicBool = AtomicBool::new(false);

static PRESSES: Mutex<Vec<(Instant, Press)>> = Mutex::new(Vec::new());
static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn presses() -> std::sync::MutexGuard<'static, Vec<(Instant, Press)>> { PRESSES.lock().unwrap_or_else(|p| p.into_inner()) }
fn is_step(p: Press) -> bool { matches!(p, Press::Louder | Press::Quieter) }

/// vicehook.rs: pressed in the app.
pub fn press(p: Press) {
    let mut all = presses();
    all.retain(|(t, _)| crate::pad::fresh(*t)); // none taken (the link thread gone): no pile-up
    all.push((Instant::now(), p));
}

/// The presses waiting for link.rs, oldest first, each handed out once; the volume's are taken with take_volume_steps().
pub fn take() -> Vec<(Instant, Press)> {
    let mut all = presses();
    let (steps, rest) = all.drain(..).filter(|(t, _)| crate::pad::fresh(*t)).partition(|(_, p)| is_step(*p));
    *all = steps;
    rest
}
/// The volume presses, added up (louder positive).
pub fn take_volume_steps() -> i32 {
    let mut all = presses();
    let (steps, rest): (Vec<_>, Vec<_>) = all.drain(..).filter(|(t, _)| crate::pad::fresh(*t)).partition(|(_, p)| is_step(*p));
    *all = rest;
    steps.iter().map(|(_, p)| if *p == Press::Louder { 1 } else { -1 }).sum()
}
/// A press is waiting (link.rs then ticks at once).
pub fn pending() -> bool { presses().iter().any(|(t, _)| crate::pad::fresh(*t)) }

static COVER: Mutex<Option<(u64, Vec<u8>)>> = Mutex::new(None);
fn cover_now() -> std::sync::MutexGuard<'static, Option<(u64, Vec<u8>)>> { COVER.lock().unwrap_or_else(|p| p.into_inner()) }
/// art.rs: the song's cover from now on, 256x256 RGBA (None: it has none), with a number that tells covers apart.
pub fn show_cover(cover: Option<(u64, Vec<u8>)>) { *cover_now() = cover; }
pub fn cover_id() -> Option<u64> { cover_now().as_ref().map(|c| c.0) }
pub fn cover() -> Option<(u64, Vec<u8>)> { cover_now().clone() }

/// link.rs: what the app is to show from now on.
pub fn show(now: Now) {
    let mut n = NOW.lock().unwrap_or_else(|p| p.into_inner());
    if n.as_ref() != Some(&now) { *n = Some(now); }
}
/// vicehook.rs: what the app shows (nothing told yet: as without Spotify).
pub fn now() -> Now { NOW.lock().unwrap_or_else(|p| p.into_inner()).clone().unwrap_or_default() }

/// `phone_app` was switched off: nothing pressed counts any more.
pub fn clear() {
    presses().clear();
    *NOW.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_are_handed_out_once_and_in_order() {
        for p in [Press::Next, Press::Louder, Press::PlayPause, Press::Louder, Press::Quieter, Press::Louder] { press(p); }
        assert!(pending());
        assert_eq!(take().into_iter().map(|(_, p)| p).collect::<Vec<_>>(), [Press::Next, Press::PlayPause]);
        assert!(pending());
        assert_eq!(take_volume_steps(), 2);
        assert!(!pending());
        assert!(take().is_empty() && take_volume_steps() == 0);
        // too old: dropped
        if let Some(old) = Instant::now().checked_sub(std::time::Duration::from_secs(3)) {
            presses().push((old, Press::Next));
            assert!(!pending());
            press(Press::Previous);
            assert_eq!(take().len(), 1);
        }
        press(Press::PlayPause);
        press(Press::Louder);
        clear();
        assert!(!pending() && take().is_empty() && take_volume_steps() == 0);
    }
}
