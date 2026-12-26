//! Controller skip: hold d-pad left (the radio wheel) and press B for Spotify's next song, X to go back (Circle and
//! Square on a DualSense or DualShock 4). Read straight from the controller, only while the game window is in front:
//! through XInput (as larp reads it), or, for those two, which are not XInput devices and which vodka reads over HID, from their HID
//! reports (hidpad.rs). link.rs acts on a press only while the game plays our station. `controller_skip = false` in
//! vi_radio.toml turns it off. The game sees the buttons too (with the wheel open X and B do nothing there).
//! Volume, in the same way (`controller_volume`, off by default): `hold`: B held down makes the station louder and X
//! quieter, and a short press skips as before, but once it is let go. Or `up_down`: the d-pad rolled from left to up-left
//! or down-left. The other buttons are the wheel's own: LB and RB change the station, A turns the radio off, the right
//! stick changes the list and its click the car's page (docs/images/screenshot-1.png, and a try in the game, 2026-12-26).

use crate::log;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

// XINPUT_GAMEPAD wButtons (hidpad.rs reports a DualSense or DualShock 4 in the same layout)
pub(crate) const DPAD_LEFT: u16 = 0x0004;
pub(crate) const DPAD_UP: u16 = 0x0001;
pub(crate) const DPAD_DOWN: u16 = 0x0002;
pub(crate) const B: u16 = 0x2000;
pub(crate) const X: u16 = 0x4000;
/// A press waits this long for link.rs (a busy tick can take a moment); older ones are dropped, never acted on late.
const FRESH: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(10);
/// An empty controller slot is slow to ask (XInput); empty ones are looked at this often.
const SCAN: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skip { Next, Previous }

/// `hold`: B or X is held once it is down this long; from then on it is a volume step every REPEAT.
const HOLD: Duration = Duration::from_millis(400);
const REPEAT: Duration = Duration::from_millis(300);

/// What changes the station's volume: B and X held down, or the d-pad's up and down with left (louder first).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VolumeButtons { Off, Hold, UpDown }
impl VolumeButtons {
    /// The setting's value (lowercase, without spaces), also in quotes; None = not one of them.
    pub fn parse(v: &str) -> Option<VolumeButtons> {
        match ['"', '\''].iter().find_map(|&q| v.strip_prefix(q)?.strip_suffix(q)).unwrap_or(v) {
            "off" | "false" => Some(VolumeButtons::Off),
            "hold" | "true" => Some(VolumeButtons::Hold),
            "up_down" => Some(VolumeButtons::UpDown),
            _ => None,
        }
    }
}

static STOP: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static PRESSES: Mutex<Vec<(Instant, Skip)>> = Mutex::new(Vec::new());
/// The volume presses: 1 = louder, -1 = quieter.
static STEPS: Mutex<Vec<(Instant, i32)>> = Mutex::new(Vec::new());
/// What configure() was last given, in one atomic so that the thread never sees half a change: bit 0 = skip, the bits
/// above it = the VolumeButtons. 0 = both off, no thread.
static CONFIG: AtomicU8 = AtomicU8::new(0);

/// XINPUT_STATE
#[repr(C)]
#[derive(Default)]
struct State { packet: u32, buttons: u16, lt: u8, rt: u8, lx: i16, ly: i16, rx: i16, ry: i16 }
type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

fn presses() -> std::sync::MutexGuard<'static, Vec<(Instant, Skip)>> { PRESSES.lock().unwrap_or_else(|p| p.into_inner()) }
fn steps() -> std::sync::MutexGuard<'static, Vec<(Instant, i32)>> { STEPS.lock().unwrap_or_else(|p| p.into_inner()) }

fn packed(skip: bool, volume: VolumeButtons) -> u8 { u8::from(skip) | (volume as u8) << 1 }
fn config() -> (bool, VolumeButtons) {
    let c = CONFIG.load(Ordering::SeqCst);
    (c & 1 != 0, match c >> 1 { 0 => VolumeButtons::Off, 1 => VolumeButtons::Hold, _ => VolumeButtons::UpDown })
}

/// The presses waiting for link.rs, oldest first, with when each was made; each is handed out once.
pub fn take() -> Vec<(Instant, Skip)> {
    presses().drain(..).filter(|(t, _)| fresh(*t)).collect()
}

/// The volume presses waiting for link.rs, added up (louder positive); each is handed out once.
pub fn take_volume_steps() -> i32 { steps().drain(..).filter(|(t, _)| fresh(*t)).map(|(_, s)| s).sum() }

/// A press made at `t` may still be acted on (link.rs checks again right before it skips).
pub fn fresh(t: Instant) -> bool { t.elapsed() < FRESH }

/// A press is waiting (link.rs then ticks at once).
pub fn pending() -> bool { presses().iter().any(|(t, _)| fresh(*t)) || steps().iter().any(|(t, _)| fresh(*t)) }

/// Which presses count, from now on: the thread runs while there are any. For the link thread, at any time: a running
/// thread goes on and only looks for other buttons; the same values again change nothing.
pub fn configure(skip: bool, volume: VolumeButtons) { configure_with(skip, volume, &crate::QUIT, run) }

/// configure(), with the unload flag and the thread's work given, so that the tests can run it without either.
fn configure_with(skip: bool, volume: VolumeButtons, quit: &AtomicBool, body: fn()) {
    let was = CONFIG.swap(packed(skip, volume), Ordering::SeqCst);
    // what waits for something now off is dropped (note() looks at CONFIG under the same locks: none comes after this)
    if !skip { presses().clear(); }
    if volume == VolumeButtons::Off { steps().clear(); }
    if skip || volume != VolumeButtons::Off { start(quit, body); }
    else if was != 0 && stop() { log("pad: the controller is not read any more (skip and volume are both off)"); }
}

/// Starts the thread, unless it is running.
fn start(quit: &AtomicBool, body: fn()) {
    let mut t = match THREAD.lock() { Ok(t) => t, Err(_) => return };
    // an unload has begun (vi_link_stop): nothing new starts (checked under the lock stop() takes)
    if quit.load(Ordering::SeqCst) { return; }
    STOP.store(false, Ordering::SeqCst); // also for one that stop() gave up waiting for: it goes on
    if let Some(h) = t.take_if(|h| h.is_finished()) { let _ = h.join(); } // it ended by itself: a new one
    if t.is_some() { return; }
    match std::thread::Builder::new().name("vi_radio pad".into()).spawn(body) {
        Ok(h) => { *t = Some(h); }
        Err(e) => log(&format!("pad: thread spawn failed: {e}")),
    }
}

/// Stop the thread and wait for it (up to 5 s). true = gone.
pub fn stop() -> bool {
    let t = THREAD.lock();
    // under the lock: a start() at work on the link thread (it saw no QUIT yet) would clear a STOP set meanwhile, and
    // leave a thread nobody has told to stop
    STOP.store(true, Ordering::SeqCst);
    let h = match t { Ok(mut t) => t.take(), Err(_) => return false };
    let Some(h) = h else { return true };
    use std::os::windows::io::AsRawHandle;
    if unsafe { WaitForSingleObject(h.as_raw_handle() as _, 5000) } != WAIT_OBJECT_0 {
        log("pad: thread did not stop within 5 s");
        if let Ok(mut t) = THREAD.lock() { *t = Some(h); }
        return false;
    }
    let _ = h.join();
    true
}

/// XInput, loaded here (no import of ours, so no load failure where it is missing); run() frees it when it ends.
fn xinput() -> Option<(HMODULE, GetState)> {
    for name in ["xinput1_4.dll", "xinput9_1_0.dll"] {
        let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let m = LoadLibraryW(w.as_ptr());
            if m.is_null() { continue; }
            if let Some(f) = GetProcAddress(m, b"XInputGetState\0".as_ptr()) {
                return Some((m, std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(f)));
            }
            FreeLibrary(m);
        }
    }
    None
}

/// The foreground window belongs to this process (the game), so a press meant for another window is not taken.
fn game_in_front() -> bool {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() { return false; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        pid == std::process::id()
    }
}

/// The skips a controller's new reading asks for: X / B pressed since the last one (`last`), with d-pad left held.
fn skips(last: u16, now: u16) -> impl Iterator<Item = Skip> {
    let down = now & !last;
    let held = now & DPAD_LEFT != 0;
    [(B, Skip::Next), (X, Skip::Previous)].into_iter().filter(move |&(bit, _)| held && down & bit != 0).map(|(_, s)| s)
}

/// The volume step a controller's new reading asks for, by the same rule: 1 = louder, -1 = quieter, 0 = none (or both).
fn volume_step(buttons: VolumeButtons, last: u16, now: u16) -> i32 {
    let (up, down) = match buttons {
        VolumeButtons::Off | VolumeButtons::Hold => return 0, // Hold: see Press
        VolumeButtons::UpDown => (DPAD_UP, DPAD_DOWN),
    };
    let pressed = |bit: u16| i32::from(now & DPAD_LEFT != 0 && now & !last & bit != 0);
    pressed(up) - pressed(down)
}

/// What a button that is pressed short or held asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Did { Nothing, Tap, Step }

/// One button in `hold`: since when it is down, and how many steps that has made.
#[derive(Clone, Copy, Default, Debug)]
struct Press { since: Option<Instant>, steps: u32 }
impl Press {
    /// A reading at `at`: `down` = the button is down with d-pad left, `new` = pressed since the last reading.
    fn look(&mut self, down: bool, new: bool, at: Instant) -> Did {
        if new { *self = Press { since: Some(at), steps: 0 }; return Did::Nothing; }
        let Some(since) = self.since else { return Did::Nothing };
        let due = at.saturating_duration_since(since).checked_sub(HOLD).map_or(0, |t| 1 + (t.as_millis() / REPEAT.as_millis()) as u32);
        if !down {
            self.since = None;
            return if due == 0 { Did::Tap } else { Did::Nothing };
        }
        if due <= self.steps { return Did::Nothing; }
        self.steps = due; // more than one due (a late reading): the missed ones are not made up for
        Did::Step
    }
}
/// B's and X's, for one controller.
type Presses = [Press; 2];

/// Queues the skips and volume steps a reading asks for (only while the game window is in front). `last`: the reading
/// before it, `held`: this controller's B and X in `hold`.
fn note(last: u16, now: u16, front: bool, held: &mut Presses, at: Instant) {
    if !front { *held = Presses::default(); return; }
    let volume = config().1;
    if volume != VolumeButtons::Hold {
        *held = Presses::default();
        queue_step(volume_step(volume, last, now));
        for s in skips(last, now) { queue_skip(s); }
        return;
    }
    let left = now & DPAD_LEFT != 0;
    for (p, (bit, skip, step)) in held.iter_mut().zip([(B, Skip::Next, 1), (X, Skip::Previous, -1)]) {
        match p.look(left && now & bit != 0, left && now & !last & bit != 0, at) {
            Did::Tap => queue_skip(skip),
            Did::Step => queue_step(step),
            Did::Nothing => {}
        }
    }
}

fn queue_skip(s: Skip) {
    let mut p = presses();
    if !config().0 { return; } // asked under the lock, see configure()
    p.retain(|(t, _)| t.elapsed() < FRESH); // none taken (the link thread gone): no pile-up
    p.push((Instant::now(), s));
}

fn queue_step(step: i32) {
    if step == 0 { return; }
    let mut s = steps();
    if config().1 == VolumeButtons::Off { return; } // asked under the lock, see configure()
    s.retain(|(t, _)| fresh(*t)); // no pile-up, as above
    s.push((Instant::now(), step));
}

/// The wheel is held open with a controller (bit 0), a DualSense or DualShock 4 read over HID (bit 1): for the wheel's hint.
static WHEEL: AtomicU8 = AtomicU8::new(0);
/// What the buttons do, while the wheel is held open with the controller.
pub fn hint() -> Option<String> {
    let w = WHEEL.load(Ordering::Relaxed);
    let (skip, volume) = config();
    (w & 1 != 0).then(|| crate::hints::buttons(skip, volume, w & 2 != 0))
}

/// The log lines that say which buttons do what: an XInput controller's (if there is XInput), then the HID pads'.
fn active(skip: bool, volume: VolumeButtons, xinput: bool) -> Vec<String> {
    let skips = skip.then_some(("B = next song, X = previous", "Circle = next song, Square = previous"));
    let volume = match volume {
        VolumeButtons::Off => None,
        VolumeButtons::Hold => Some(("B held down = louder, X held down = quieter", "Circle held down = louder, Square held down = quieter")),
        VolumeButtons::UpDown => Some(("up as well = louder, down as well = quieter", "up as well = louder, down as well = quieter")),
    };
    let (xbox, sony): (Vec<_>, Vec<_>) = skips.into_iter().chain(volume).unzip();
    if xbox.is_empty() { return Vec::new(); }
    let mut lines = vec![format!("pad: a DualSense or DualShock 4: hold d-pad left and press {}", sony.join(", "))];
    if xinput { lines.insert(0, format!("pad: hold d-pad left (radio wheel) and press {}", xbox.join(", "))); }
    lines
}

fn run() {
    let xi = xinput();
    if xi.is_none() { log("pad: XInput not found (a DualSense or DualShock 4 is still read over HID)"); }
    let mut told = config();
    for l in active(told.0, told.1, xi.is_some()) { log(&l); }
    let mut last = [0u16; 4];
    let mut held = [Presses::default(); 5]; // hold: each XInput controller's B and X, then the HID pad's
    let mut connected = [false; 4];
    // a DualSense or DualShock 4 is not an XInput device and vodka reads it over HID (hidpad.rs); read here only
    // while no XInput pad is connected, or a pad seen both ways would skip twice for one press
    let mut hid: Option<crate::hidpad::Hid> = None;
    let mut hid_last: Option<u16> = None; // None: the first reading is the baseline
    let mut hid_err = String::new();
    let mut next_scan = Instant::now();
    while !STOP.load(Ordering::SeqCst) {
        // the setting was changed: only the log needs telling. `last` and `hid_last` hold every button, also those not
        // in use, so one that is held while it comes into use is not a new press
        let conf = config();
        if conf != told {
            told = conf;
            held = Default::default();
            let lines = active(told.0, told.1, xi.is_some());
            if !lines.is_empty() { log("pad: the buttons were changed, now:"); } // none: about to be stopped
            for l in lines { log(&l); }
        }
        let scan = Instant::now() >= next_scan;
        if scan { next_scan = Instant::now() + SCAN; }
        let front = game_in_front() && !crate::phone::OPEN.load(Ordering::SeqCst); // the phone app has the same buttons
        if let Some((_, get)) = xi {
            for i in 0..4 {
                if !connected[i] && !scan { continue; }
                let mut s = State::default();
                let ok = unsafe { get(i as u32, &mut s) } == 0;
                let now = if ok { s.buttons } else { 0 };
                if ok != connected[i] {
                    log(&format!("pad: controller {} {}", i + 1, if ok { "connected" } else { "gone" }));
                    connected[i] = ok;
                    // the first reading is the baseline: buttons already down then (held through a reconnect, or at
                    // start) are not new presses
                    last[i] = now;
                    held[i] = Presses::default();
                    continue;
                }
                note(last[i], now, front, &mut held[i], Instant::now());
                last[i] = now;
            }
        }
        if connected.iter().any(|&c| c) {
            if let Some(h) = hid.take() { log(&format!("pad: an XInput controller is connected; the {} is no longer read over HID", h.name())); }
        } else {
            if hid.is_none() && scan {
                match crate::hidpad::Hid::open() {
                    Ok(Some(h)) => { hid = Some(h); hid_last = None; held[4] = Presses::default(); hid_err.clear(); }
                    Ok(None) => hid_err.clear(),
                    Err(e) => if e != hid_err { log(&format!("pad: controller found but not readable: {e}")); hid_err = e; },
                }
            }
            if let Some(h) = hid.as_mut() {
                match h.poll() {
                    Ok(Some(now)) => {
                        if let Some(prev) = hid_last { note(prev, now, front, &mut held[4], Instant::now()); }
                        hid_last = Some(now);
                    }
                    // no news: a button held down goes on being held
                    Ok(None) => if let Some(prev) = hid_last { note(prev, prev, front, &mut held[4], Instant::now()); },
                    Err(()) => { log(&format!("pad: the {} is gone", h.name())); hid = None; }
                }
            }
        }
        let sony = hid.is_some();
        let left = if sony { hid_last.unwrap_or(0) } else { last.iter().fold(0, |a, b| a | b) } & DPAD_LEFT != 0;
        WHEEL.store(u8::from(front && left) | u8::from(sony) << 1, Ordering::Relaxed);
        std::thread::sleep(POLL);
    }
    WHEEL.store(0, Ordering::Relaxed);
    drop(hid); // cancels its pending read and closes the device before the DLL can be unloaded
    if let Some((module, _)) = xi { unsafe { FreeLibrary(module); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::VolumeButtons::{Hold, Off, UpDown};
    use std::sync::atomic::AtomicU32;

    #[test]
    fn x_and_b_skip_only_with_dpad_left_held() {
        let v = |last, now| skips(last, now).collect::<Vec<_>>();
        assert_eq!(v(0, X), vec![]);                                   // X alone: the game's
        assert_eq!(v(DPAD_LEFT, DPAD_LEFT | X), vec![Skip::Previous]);
        assert_eq!(v(DPAD_LEFT, DPAD_LEFT | B), vec![Skip::Next]);
        assert_eq!(v(0, DPAD_LEFT | X), vec![Skip::Previous]);             // both in the same poll
        assert_eq!(v(DPAD_LEFT | X, DPAD_LEFT | X), vec![]);           // held: once, not every poll
        assert_eq!(v(X, DPAD_LEFT | X), vec![]);                       // X first, then the wheel: not a new press
        assert_eq!(v(DPAD_LEFT, DPAD_LEFT | X | B), vec![Skip::Next, Skip::Previous]);
    }

    #[test]
    fn up_and_down_change_the_volume_only_with_left_held() {
        let v = |last, now| volume_step(UpDown, last, now);
        let (up, down) = (DPAD_LEFT | DPAD_UP, DPAD_LEFT | DPAD_DOWN);
        assert_eq!((v(0, DPAD_UP), v(0, DPAD_DOWN)), (0, 0));                // alone: the game's
        assert_eq!((v(DPAD_LEFT, up), v(DPAD_LEFT, down)), (1, -1));
        assert_eq!((v(up, up), v(up, DPAD_LEFT)), (0, 0));                   // once, not every poll
        assert_eq!(v(DPAD_UP, up), 0);                                       // up first, then left
        assert_eq!(v(up, down), -1);
        assert_eq!(v(DPAD_LEFT, DPAD_LEFT | B | X), 0);                      // the skip's
        for off in [Off, Hold] { assert_eq!(volume_step(off, DPAD_LEFT, up), 0); }
    }

    /// Readings of B or X in `hold`, `ms` after the first: what each asks for.
    fn looks(readings: &[(u64, bool)]) -> Vec<Did> {
        let (mut p, t, mut was) = (Press::default(), Instant::now(), false);
        readings.iter().map(|&(ms, down)| {
            let new = down && !was;
            was = down;
            p.look(down, new, t + Duration::from_millis(ms))
        }).collect()
    }

    #[test]
    fn a_short_press_is_a_tap_once_let_go() {
        use Did::*;
        assert_eq!(looks(&[(0, true), (10, true), (390, true), (395, false), (405, false)]), [Nothing, Nothing, Nothing, Tap, Nothing]);
        assert_eq!(looks(&[(0, true), (10, false), (20, true), (30, false)]), [Nothing, Tap, Nothing, Tap]);
        assert_eq!(looks(&[(0, false), (10, false)]), [Nothing, Nothing]);
    }

    #[test]
    fn a_held_button_steps_and_is_no_tap() {
        use Did::*;
        assert_eq!(looks(&[(0, true), (399, true), (400, true), (410, true), (699, true), (700, true), (1000, true), (1010, false)]),
                   [Nothing, Nothing, Step, Nothing, Nothing, Step, Step, Nothing]);
        // a reading that comes late: one step, not the ones missed; and let go past the limit unseen: neither
        assert_eq!(looks(&[(0, true), (2000, true), (2010, true), (2200, true)]), [Nothing, Step, Nothing, Step]);
        assert_eq!(looks(&[(0, true), (500, false)]), [Nothing, Nothing]);
    }

    #[test]
    fn reads_the_volume_setting() {
        for (v, want) in [("off", Off), ("false", Off), ("hold", Hold), ("true", Hold), ("up_down", UpDown)] {
            assert_eq!(VolumeButtons::parse(v), Some(want), "{v}");
            assert_eq!(VolumeButtons::parse(&format!("\"{v}\"")), Some(want), "{v}");
            assert_eq!(VolumeButtons::parse(&format!("'{v}'")), Some(want), "{v}");
        }
        for v in ["", "on", "lb_rb", "y_a", "\"", "'", "\"\"", "\"hold", "hold'", "'hold\"", "\"\"hold\"\"", "1"] {
            assert_eq!(VolumeButtons::parse(v), None, "{v}");
        }
    }

    #[test]
    fn the_log_names_the_active_buttons() {
        // the skip alone: the lines of before there was a volume setting
        assert_eq!(active(true, Off, true), ["pad: hold d-pad left (radio wheel) and press B = next song, X = previous",
            "pad: a DualSense or DualShock 4: hold d-pad left and press Circle = next song, Square = previous"]);
        assert_eq!(active(true, Hold, true), [
            "pad: hold d-pad left (radio wheel) and press B = next song, X = previous, B held down = louder, X held down = quieter",
            "pad: a DualSense or DualShock 4: hold d-pad left and press Circle = next song, Square = previous, \
             Circle held down = louder, Square held down = quieter"]);
        // no XInput: only the pads read over HID
        assert_eq!(active(false, UpDown, false), [
            "pad: a DualSense or DualShock 4: hold d-pad left and press up as well = louder, down as well = quieter"]);
        assert_eq!(active(false, UpDown, true)[0], "pad: hold d-pad left (radio wheel) and press up as well = louder, down as well = quieter");
        assert!(active(false, Off, true).is_empty());
    }

    /// The tests below use the module's statics: one at a time, each from a clean start.
    static STATICS: Mutex<()> = Mutex::new(());
    fn statics() -> std::sync::MutexGuard<'static, ()> {
        let g = STATICS.lock().unwrap_or_else(|p| p.into_inner());
        assert!(stop());
        set(false, Off);
        presses().clear();
        steps().clear();
        g
    }
    /// The setting alone, with no thread started.
    fn set(skip: bool, volume: VolumeButtons) { CONFIG.store(packed(skip, volume), Ordering::SeqCst); }
    fn kinds() -> Vec<Skip> { take().into_iter().map(|(_, s)| s).collect() }

    /// note() as run() calls it, for a controller whose B and X are not held.
    fn note(last: u16, now: u16, front: bool) { super::note(last, now, front, &mut Presses::default(), Instant::now()); }

    #[test]
    fn volume_presses_are_counted_and_handed_out_once() {
        let _g = statics();
        set(false, UpDown);
        let (up, down) = (DPAD_LEFT | DPAD_UP, DPAD_LEFT | DPAD_DOWN);
        assert!(!pending());
        for _ in 0..3 { note(DPAD_LEFT, up, true); note(up, DPAD_LEFT, true); }
        note(DPAD_LEFT, down, true);
        assert!(pending());
        assert_eq!(take_volume_steps(), 2);
        assert!(!pending());
        assert_eq!(take_volume_steps(), 0);
        note(DPAD_LEFT, up, false); // another window is in front
        assert!(!pending());
        assert_eq!(take_volume_steps(), 0);
        // one nobody asked for in time is dropped, and does not take a fresh one with it
        steps().push((Instant::now().checked_sub(FRESH).unwrap(), 1));
        assert!(!pending());
        note(DPAD_LEFT, down, true);
        assert_eq!(steps().len(), 1); // no pile-up
        steps().insert(0, (Instant::now().checked_sub(FRESH).unwrap(), 1));
        assert_eq!(take_volume_steps(), -1);
    }

    #[test]
    fn only_what_is_on_is_queued() {
        let _g = statics();
        let all = DPAD_LEFT | B | DPAD_UP;
        for (skip, volume, want) in [(true, Off, (vec![Skip::Next], 0)), (false, UpDown, (vec![], 1)), (true, UpDown, (vec![Skip::Next], 1)),
                                     (false, Off, (vec![], 0)), (true, Hold, (vec![], 0))] {
            set(skip, volume);
            note(DPAD_LEFT, all, true);
            assert_eq!((kinds(), take_volume_steps()), want, "{skip} {volume:?}");
        }
    }

    #[test]
    fn in_hold_a_tap_skips_and_a_held_button_changes_the_volume() {
        let _g = statics();
        let t = Instant::now();
        let mut held = Presses::default();
        let mut last = DPAD_LEFT;
        let mut at = |ms: u64, now: u16, front: bool| {
            super::note(last, now, front, &mut held, t + Duration::from_millis(ms));
            last = now;
            (kinds(), take_volume_steps())
        };
        let (b, x) = (DPAD_LEFT | B, DPAD_LEFT | X);
        set(true, Hold);
        assert_eq!(at(0, b, true), (vec![], 0));
        assert_eq!(at(100, DPAD_LEFT, true), (vec![Skip::Next], 0));
        assert_eq!(at(200, x, true), (vec![], 0));
        assert_eq!(at(300, 0, true), (vec![Skip::Previous], 0));         // both let go at once
        assert_eq!(at(1000, x, true), (vec![], 0));
        assert_eq!(at(1400, x, true), (vec![], -1));
        assert_eq!(at(1700, x, true), (vec![], -1));
        assert_eq!(at(1710, DPAD_LEFT, true), (vec![], 0));              // no skip after it
        assert_eq!(at(3000, B, true), (vec![], 0));                      // without d-pad left: the game's
        assert_eq!(at(3500, b, true), (vec![], 0));                      // left only comes later: not a press
        assert_eq!(at(4500, DPAD_LEFT, true), (vec![], 0));
        assert_eq!(at(5000, b, true), (vec![], 0));
        assert_eq!(at(5010, b, false), (vec![], 0));                     // another window came to the front: forgotten
        assert_eq!(at(6000, b, true), (vec![], 0));
        assert_eq!(at(6010, DPAD_LEFT, true), (vec![], 0));
        set(false, Hold);                                                // no skipping: a tap does nothing
        assert_eq!(at(7000, b, true), (vec![], 0));
        assert_eq!(at(7100, DPAD_LEFT, true), (vec![], 0));
        assert_eq!(at(8000, b, true), (vec![], 0));
        assert_eq!(at(8400, b, true), (vec![], 1));
    }

    #[test]
    fn a_change_while_the_buttons_are_held_is_no_press() {
        let _g = statics();
        let held = DPAD_LEFT | DPAD_UP | B;
        for (skip, volume) in [(true, Off), (true, UpDown), (false, Hold), (true, Hold), (false, UpDown)] {
            set(skip, volume);
            note(held, held, true);
            assert!(!pending(), "{skip} {volume:?}");
        }
        note(held, DPAD_LEFT, true);
        note(DPAD_LEFT, held, true); // let go and pressed again: now it is one
        assert_eq!(take_volume_steps(), 1);
    }

    #[test]
    fn the_hint_shows_while_the_wheel_is_held_open() {
        let _g = statics();
        set(true, Hold);
        for (wheel, want) in [(0, None), (2, None), (1, Some("X/B: Song, hold: Volume")), (3, Some("Square/Circle: Song, hold: Volume"))] {
            WHEEL.store(wheel, Ordering::Relaxed);
            assert_eq!(hint().as_deref(), want);
        }
        WHEEL.store(0, Ordering::Relaxed);
    }

    // stands in for the real thread (run), which would look for controllers
    static STARTED: AtomicU32 = AtomicU32::new(0);
    static ALIVE: AtomicU32 = AtomicU32::new(0);
    fn stand_in() {
        ALIVE.fetch_add(1, Ordering::SeqCst);
        STARTED.fetch_add(1, Ordering::SeqCst);
        while !STOP.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(1)); }
        ALIVE.fetch_sub(1, Ordering::SeqCst);
    }
    fn wait_started(n: u32) {
        let t0 = Instant::now();
        while STARTED.load(Ordering::SeqCst) < n && t0.elapsed() < Duration::from_secs(5) { std::thread::sleep(POLL); }
        assert_eq!(STARTED.load(Ordering::SeqCst), n);
    }

    #[test]
    fn configure_starts_and_stops_the_thread() {
        let _g = statics();
        STARTED.store(0, Ordering::SeqCst);
        let quit = AtomicBool::new(false);
        let conf = |skip, volume| configure_with(skip, volume, &quit, stand_in);
        let alive = || ALIVE.load(Ordering::SeqCst);
        conf(false, Off);
        assert!(THREAD.lock().unwrap().is_none()); // nothing to read a controller for
        conf(true, Off);
        wait_started(1);
        assert_eq!(config(), (true, Off));
        let id = || THREAD.lock().unwrap().as_ref().map(|h| h.thread().id());
        let first = id();
        for (skip, volume) in [(true, Off), (true, Hold), (true, Hold), (false, UpDown)] {
            conf(skip, volume);
            assert_eq!(config(), (skip, volume));
            assert_eq!((id(), alive()), (first, 1)); // the same thread goes on
        }
        // turned off: what still waits for it is dropped, the rest is not
        conf(true, UpDown);
        note(DPAD_LEFT, DPAD_LEFT | B | DPAD_UP, true);
        conf(true, UpDown);
        assert_eq!((presses().len(), steps().len()), (1, 1)); // unchanged: nothing is lost
        conf(false, UpDown);
        assert_eq!((presses().len(), steps().len()), (0, 1));
        conf(false, Off);
        assert!(!pending());
        assert_eq!(alive(), 0);
        conf(false, Off);
        conf(false, Hold); // and on again
        wait_started(2);
        // a thread that ended by itself (a panic) makes way for a new one
        STOP.store(true, Ordering::SeqCst);
        while !THREAD.lock().unwrap().as_ref().unwrap().is_finished() { std::thread::sleep(Duration::from_millis(1)); }
        conf(false, Hold);
        wait_started(3);
        // an unload: stopped, and nothing starts again
        quit.store(true, Ordering::SeqCst);
        assert!(stop());
        for (skip, volume) in [(false, Hold), (true, UpDown), (false, Off), (true, Off)] {
            conf(skip, volume);
            assert!(THREAD.lock().unwrap().is_none());
        }
        assert_eq!((STARTED.load(Ordering::SeqCst), alive()), (3, 0));
    }

    /// STOP changes only under THREAD's lock: a start() at work must not clear the STOP of a stop() that comes then.
    #[test]
    fn stop_waits_for_a_start_under_way() {
        let _g = statics();
        STOP.store(false, Ordering::SeqCst);
        let starting = THREAD.lock().unwrap();
        let s = std::thread::spawn(stop);
        std::thread::sleep(Duration::from_millis(100));
        let early = STOP.load(Ordering::SeqCst);
        drop(starting);
        assert!(s.join().unwrap());
        assert!(!early);
        assert!(STOP.load(Ordering::SeqCst));
    }

    /// The setting switched on and off (link thread) while vi_link_stop stops everything: no thread is left behind.
    #[test]
    fn an_unload_during_changes_leaves_no_thread() {
        let _g = statics();
        for i in 0..100u64 {
            static QUIT: AtomicBool = AtomicBool::new(false);
            QUIT.store(false, Ordering::SeqCst);
            let link = std::thread::spawn(|| for k in 0..20 {
                configure_with(k % 3 != 2, if k % 2 == 0 { Off } else { UpDown }, &QUIT, stand_in);
            });
            std::thread::sleep(Duration::from_micros(i * 10));
            QUIT.store(true, Ordering::SeqCst); // as vi_link_stop: QUIT, stop, the link thread gone, stop again
            let t0 = Instant::now();
            assert!(stop());
            link.join().unwrap();
            assert!(stop());
            assert!(t0.elapsed() < Duration::from_secs(4), "a thread was not told to stop");
            assert_eq!(ALIVE.load(Ordering::SeqCst), 0);
            configure_with(true, Hold, &QUIT, stand_in);
            assert!(THREAD.lock().unwrap().is_none());
        }
        assert!(STARTED.load(Ordering::SeqCst) > 0);
    }
}
