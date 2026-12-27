//! The phone app's (`phone_app`, phone.rs) way onto the in-game phone: a tile on its home screen, the name under it, and
//! the app's screen (phone_screen.rs) with its buttons. All of it through ViceHook (https://github.com/0x000NULL/vicehook,
//! MIT), a plugin DLL that is in the game or not: it is never loaded or linked, only asked for its functions, and every
//! function, number and rule here is from its header (sdk/inc/main.h), its phone app example (src/plugin.cpp) or its
//! source. No address of the game is used.
//!
//! There are two of them, and this works with both: the original, and the one VISE brings (src/compat/vicehook there).
//! VISE's never sends the event `phone_select`, has no `phoneCall`, takes ViceHook's drawing off for whoever asks, and
//! draws ours over a fixed part of the window instead of on the phone's glass. With VISE the tile is its own (vise.rs),
//! which has our name and picture; ViceHook's is grey, and we write the name.
//!
//! ViceHook runs our script() between two frames on the game's own script thread, and the game stands still meanwhile:
//! nothing in here waits, reads a file or writes the log there (say() leaves the lines for poll()). lib.rs's start-up
//! thread looks for ViceHook (poll) and ends the script before an unload (stop).
use crate::phone::{Now, Press};
use crate::phone_screen::Draw;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HMODULE, RECT};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowThreadProcessId};

/// The game's hash of a name in lower case (joaat, as in ViceHook's example).
const fn joaat(name: &str) -> u32 {
    let (b, mut h, mut i) = (name.as_bytes(), 0u32, 0);
    while i < b.len() {
        h = h.wrapping_add(b[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}
/// Our app's number on the phone (main.h phoneAppAdd: the joaat of the mod's name).
const APP: u32 = joaat("sidebradio");
/// The game's grey placeholder, APP_ICON_DEFAULT (src/plugin.cpp kIcon).
const ICON: u64 = 0x7F76_BAFA_77B6_7264;
/// The item the phone names when the home screen's focused tile is chosen (src/plugin.cpp kLaunchFocusedApp).
const LAUNCH: u32 = 0xE15D_E0A1;

// VhPad.buttons, which are XINPUT_GAMEPAD's (main.h)
const DPAD_UP: u16 = crate::pad::DPAD_UP;
const DPAD_DOWN: u16 = crate::pad::DPAD_DOWN;
const DPAD_LEFT: u16 = crate::pad::DPAD_LEFT;
const DPAD_RIGHT: u16 = 0x0008;
const A: u16 = 0x1000;
const B: u16 = crate::pad::B;
/// What the open app keeps from the game. The rest stays the game's: the player may be walking or driving.
const HELD: u16 = DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT | A | B;

// ---- ViceHook's functions

type Bool = i32;
type Handler = extern "C" fn(*const c_char, *const c_char, *mut c_void);

/// main.h VhPad
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VhPad { buttons: u16, triggers: [u8; 2], sticks: [i16; 4] }
/// main.h VhPhoneCall
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VhPhoneCall { state: i32, contact: u32, direction: i32, end: i32, set: u32, conversation: u32, handle: i32, phase: i32, flags: u32, reserved: [i32; 4] }

macro_rules! exports {
    (needed { $($f:ident = $name:literal: fn($($a:ty),*) $(-> $r:ty)?;)* } optional { $($of:ident = $oname:literal: fn($($oa:ty),*) $(-> $or:ty)?;)* }) => {
        /// ViceHook's functions, by their names in main.h; the optional ones are missing in some.
        #[derive(Clone, Copy)]
        struct Api { $($f: unsafe extern "C" fn($($a),*) $(-> $r)?,)* $($of: Option<unsafe extern "C" fn($($oa),*) $(-> $or)?>,)* vise: bool }
        impl Api {
            /// `find` gives an export's address. Err: the needed ones that are not there.
            /// Safety: they are what main.h declares under these names.
            unsafe fn load(find: &dyn Fn(&str) -> Option<usize>) -> Result<Api, Vec<&'static str>> {
                let missing: Vec<&'static str> = [$($name),*].into_iter().filter(|n| find(n).is_none()).collect();
                if !missing.is_empty() { return Err(missing); }
                Ok(Api {
                    $($f: std::mem::transmute::<usize, unsafe extern "C" fn($($a),*) $(-> $r)?>(find($name).ok_or_else(|| vec![$name])?),)*
                    $($of: find($oname).map(|p| std::mem::transmute::<usize, unsafe extern "C" fn($($oa),*) $(-> $or)?>(p)),)*
                    vise: find(IS_VISE).is_some(),
                })
            }
        }
    };
}
exports! {
    needed {
        script_register = "scriptRegister": fn(HMODULE, extern "C" fn());
        script_unregister = "scriptUnregister": fn(HMODULE);
        script_wait = "scriptWait": fn(u32);
        phone_app_add = "phoneAppAdd": fn(u32, u64) -> Bool;
        phone_app_remove = "phoneAppRemove": fn(u32) -> Bool;
        phone_app_shown = "phoneAppShown": fn(u32) -> i32;
        phone_focused_app = "phoneFocusedApp": fn() -> u32;
        phone_screen_show = "phoneScreenShow": fn(i32) -> Bool;
        phone_screen_open = "phoneScreenOpen": fn() -> Bool;
        event_subscribe = "eventSubscribe": fn(HMODULE, *const c_char, Handler, *mut c_void) -> i32;
        event_unsubscribe = "eventUnsubscribe": fn(i32) -> Bool;
        layer_begin = "layerBegin": fn(i32) -> i32;
        layer_end = "layerEnd": fn();
        draw_rect = "drawRect": fn(f32, f32, f32, f32, u32);
        draw_gradient = "drawGradient": fn(f32, f32, f32, f32, u32, u32, i32, f32, f32);
        draw_text_font = "drawTextFont": fn(*const c_char, f32, f32, f32, u32, i32, i32);
        draw_poly = "drawPoly": fn(*const f32, i32, u32);
        draw_image = "drawImage": fn(i32, f32, f32, f32, f32, f32);
        create_texture_from_pixels = "createTextureFromPixels": fn(*const u32, i32, i32) -> i32;
        set_texture_pixels = "setTexturePixels": fn(i32, *const u32, i32, i32) -> Bool;
        get_pad_state = "getPadState": fn(*mut VhPad) -> Bool;
        get_pad_kind = "getPadKind": fn() -> i32;
        hold_game_pad = "holdGamePad": fn(HMODULE, *const c_char, u32) -> Bool;
    }
    optional {
        phone_call = "phoneCall": fn(*mut VhPhoneCall) -> i32;
        get_text_width = "getTextWidth": fn(*const c_char, f32) -> f32;
        get_text_width_font = "getTextWidthFont": fn(*const c_char, f32, i32) -> f32;
        get_hook_version = "getHookVersion": fn() -> u32;
    }
}
/// Only VISE's ViceHook.dll exports this (src/compat/vicehook/vicehook.def there).
const IS_VISE: &str = "vise_compat_vicehook_init";

// ---- the tile

/// What was chosen on the phone since the last look; for our tile, who told of it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Chosen { #[default] Nothing, Ours(&'static str), Other }
/// ViceHook's word for it.
const EVENT: &str = "the phone's event";

/// Why there is no tile yet: asked again in a second, or not any more.
enum Refused { Later, Never(String) }

/// The app's tile on the home screen, VISE's or ViceHook's: there is only ever one of them (Shell::keep_tile). Only the
/// script calls these.
trait Tile {
    /// Puts it there; it shows when the phone is opened next. Ok: what the log says of it.
    fn add(&mut self) -> Result<String, Refused>;
    /// What else there is for the log since the last call.
    fn said(&mut self) -> Vec<String> { Vec::new() }
    fn there(&mut self) -> bool;
    /// false: it is still there, and to be asked again in the next frame.
    fn remove(&mut self) -> bool;
    /// In every frame.
    fn chosen(&mut self) -> Chosen;
    /// It has the focus, or had it last: also true while the phone is closed.
    fn focused(&mut self) -> bool;
    /// It has our name (VISE's; which picture: own_icon).
    fn named(&self) -> bool;
    /// Which tile it is, for the log.
    fn which(&self) -> &'static str { if self.named() { "VISE's, with our name and picture" } else { "ViceHook's, a grey one" } }
    fn phone_open(&self) -> bool { true }
    /// Our app is over the home screen from now on, or no more: once each time.
    fn claim(&mut self, _on: bool) {}
}

/// VISE's (vise.rs), with our own picture or without it (own_icon).
struct ViseTile(crate::vise::Vise, bool);
impl Tile for ViseTile {
    fn add(&mut self) -> Result<String, Refused> {
        let (name, label) = (crate::vise::NAME, crate::phone_screen::app_name());
        let added = if self.1 {
            let Some(icon) = crate::vise::icon() else { return Err(Refused::Never("no picture".into())) };
            self.0.add(name, &label, icon)
        } else {
            self.0.add_stock(name, &label, ICON) // VISE refuses 0, "no picture"; a picture of the game's is allowed (docs/ui/phone.md)
        };
        match added {
            Ok(state) => Ok(format!("number {:#010x}, {}", self.0.number(), match state {
                crate::vise::State::Added => "taken while the phone is open",
                crate::vise::State::Queued => "it waits for the phone to open",
            })),
            Err(e) if e.later() => Err(Refused::Later),
            Err(e) => Err(Refused::Never(e.to_string())),
        }
    }
    fn said(&mut self) -> Vec<String> { std::mem::take(&mut self.0.said) }
    fn there(&mut self) -> bool { self.0.has_tile() }
    /// Refused for good is as good as gone: it cannot be asked again, and opens nothing without us.
    fn remove(&mut self) -> bool { !self.0.remove().is_err_and(|e| e.later()) }
    fn chosen(&mut self) -> Chosen { if self.0.opened() { Chosen::Ours("VISE's launch") } else { Chosen::Nothing } }
    fn focused(&mut self) -> bool { self.0.focused() }
    fn named(&self) -> bool { true }
    fn which(&self) -> &'static str { if self.1 { "VISE's, with our name and picture" } else { "VISE's, with our name and the game's grey picture" } }
    fn phone_open(&self) -> bool { self.0.phone_open() }
    fn claim(&mut self, on: bool) { self.0.claim(on); } // refused: the phone may turn a page under the app, no more
}

/// The tile of ViceHook's own calls: a grey one without a name.
struct HookTile {
    api: Api,
    event: i32,              // the subscription, 0: none
    chosen: &'static AtomicU8, // on_select() to chosen(): both on the script thread, one after the other
}
impl HookTile {
    /// Once for a script. The byte the event writes to is never freed: whatever becomes of the script, it can be called.
    fn new(api: Api) -> HookTile { HookTile { api, event: 0, chosen: Box::leak(Box::new(AtomicU8::new(0))) } }
    fn unsubscribe(&mut self) {
        if self.event > 0 { unsafe { (self.api.event_unsubscribe)(self.event); } }
        self.event = 0;
    }
}
impl Tile for HookTile {
    fn add(&mut self) -> Result<String, Refused> {
        if unsafe { (self.api.phone_app_add)(APP, ICON) } == 0 { return Err(Refused::Later); }
        // a reload of ViceHook's plugins, which took the tile, may have taken the subscription too, or not: a new one.
        // None (0) is no harm, and VISE's never calls it: the A press opens the app as well
        self.unsubscribe();
        self.chosen.store(0, Ordering::SeqCst);
        let to = std::ptr::from_ref(self.chosen).cast_mut().cast();
        self.event = unsafe { (self.api.event_subscribe)(crate::OUR_MODULE, c"phone_select".as_ptr(), on_select, to) };
        self.focused(); // the first call makes ViceHook watch the phone; the event comes only from then on
        Ok(format!("number {APP:#010x}"))
    }
    fn there(&mut self) -> bool { unsafe { (self.api.phone_app_shown)(APP) != -1 } }
    fn remove(&mut self) -> bool {
        self.unsubscribe();
        unsafe { (self.api.phone_app_remove)(APP) != 0 || !self.there() }
    }
    fn chosen(&mut self) -> Chosen {
        match self.chosen.swap(0, Ordering::SeqCst) { 1 => Chosen::Ours(EVENT), 2 => Chosen::Other, _ => Chosen::Nothing }
    }
    fn focused(&mut self) -> bool { unsafe { (self.api.phone_focused_app)() == APP } }
    fn named(&self) -> bool { false }
}

/// The event phone_select, on the script thread. Its texts are gone after the call, and no panic may leave it.
/// `to` is add()'s.
extern "C" fn on_select(_: *const c_char, json: *const c_char, to: *mut c_void) {
    if json.is_null() || to.is_null() { return; }
    let what = match catch_unwind(|| chosen(unsafe { CStr::from_ptr(json) }.to_bytes())) { Ok(Chosen::Ours(_)) => 1, Ok(Chosen::Other) => 2, _ => return };
    unsafe { &*to.cast::<AtomicU8>() }.store(what, Ordering::SeqCst);
}
/// `{"focused":ID,"item":N,"home":BOOL}` (main.h phoneFocusedApp): the player chose an item of the phone.
fn chosen(json: &[u8]) -> Chosen {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else { return Chosen::Nothing };
    let (Some(focused), Some(item), Some(home)) = (v["focused"].as_u64(), v["item"].as_u64(), v["home"].as_bool()) else { return Chosen::Nothing };
    if focused == APP as u64 && item == LAUNCH as u64 && home { Chosen::Ours(EVENT) } else { Chosen::Other }
}

// ---- the app: what is seen in one frame, and what is to be done then

#[derive(Clone, Copy, Default, Debug)]
struct Seen {
    phone: bool,      // it is open
    focused: bool,    // our tile
    chosen: Chosen,
    pad: Option<u16>, // the buttons down; None: nothing is known of them
    call: bool,       // somebody calls, or is called
}
/// What of ours is on the phone.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum View { #[default] Nothing, Name, App }
#[derive(Default, Debug)]
struct Todo {
    view: View,
    hold: bool, // keep HELD from the game in this frame
    presses: Vec<Press>,
    say: Option<String>,
}

/// Just after it opened no button counts: the event can be here before the pad is seen with its A down (VISE reads the
/// pad on a thread of its own).
const SETTLE: Duration = Duration::from_millis(150);
/// The volume while its button is held, as in pad.rs.
const HOLD: Duration = Duration::from_millis(400);
const REPEAT: Duration = Duration::from_millis(300);
/// After B the buttons are kept from the game until they are let go, or this long: VISE's gives a button that is still
/// down to the game at once, and the same B would close the phone too.
const LET_GO: Duration = Duration::from_secs(2);

#[derive(Default)]
struct State {
    open: Option<Open>,
    pad: Option<u16>,        // the last frame's
    let_go: Option<Instant>, // closed with B: the buttons are kept until then at the longest
}
struct Open {
    since: Instant,
    up: u16,                        // the buttons seen up since it opened: only those count
    repeat: Option<(u16, Instant)>, // the volume's button that is held, and when it counts again
    // for the log, to see in the first tests what the game still gets under the app:
    told: bool,  // not only the A press said that the tile was chosen
    again: bool, // it was chosen again
    moved: bool, // the focus went away
}

impl State {
    fn step(&mut self, s: &Seen, now: Instant) -> Todo {
        // down now and up in the frame before: a pad of which nothing was known starts anew
        let fresh = match (self.pad, s.pad) { (Some(was), Some(is)) => is & !was, _ => 0 };
        self.pad = s.pad;
        let mut todo = Todo::default();
        if self.let_go.is_some_and(|until| now >= until || s.pad.is_some_and(|p| p & HELD == 0)) { self.let_go = None; }

        if self.open.is_some() {
            let why = if !s.phone { Some("the phone was closed") }
                else if s.call { Some("a call") }
                else if s.chosen == Chosen::Other { Some("something else was chosen on the phone") }
                else if self.buttons(s, fresh, now, &mut todo) { self.let_go = Some(now + LET_GO); Some("B") }
                else { None };
            if let Some(why) = why { todo.say = self.close(why); }
        } else if s.phone && !s.call {
            // either tells of the same press; the other one then finds the app open
            let press = s.focused && fresh & A != 0 && self.let_go.is_none();
            let told = if let Chosen::Ours(who) = s.chosen { Some(who) } else { None };
            if told.is_some() || press {
                self.let_go = None;
                self.open = Some(Open { since: now, up: 0, repeat: None, told: told.is_some(), again: false, moved: false });
                todo.say = Some(format!("phone: the app was opened by {}", told.unwrap_or("A on its tile")));
            }
        }
        todo.hold = self.open.is_some() || self.let_go.is_some();
        // the focus stays known while the phone is closed or shows a call
        todo.view = if self.open.is_some() { View::App } else if s.phone && s.focused && !s.call { View::Name } else { View::Nothing };
        todo
    }

    /// The buttons in the open app; true = back.
    fn buttons(&mut self, s: &Seen, fresh: u16, now: Instant, todo: &mut Todo) -> bool {
        let Some(o) = &mut self.open else { return false };
        if matches!(s.chosen, Chosen::Ours(_)) { // the press that opened it; later the game still got an A: nothing to do
            if now.saturating_duration_since(o.since) < Duration::from_secs(1) { o.told = true; } else { o.again = true; }
        }
        o.moved |= !s.focused;
        let Some(down) = s.pad else { o.repeat = None; return false };
        let pressed = fresh & o.up;
        if now.saturating_duration_since(o.since) >= SETTLE { o.up |= !down; }
        if pressed & B != 0 { return true; }
        if pressed & A != 0 { todo.presses.push(Press::PlayPause); }
        // not while the volume is held: a thumb that rolls over the d-pad's edge skips no song
        if down & (DPAD_UP | DPAD_DOWN) == 0 {
            if pressed & DPAD_LEFT != 0 { todo.presses.push(Press::Previous); }
            if pressed & DPAD_RIGHT != 0 { todo.presses.push(Press::Next); }
        }
        let volume = |button: u16| if button == DPAD_UP { Press::Louder } else { Press::Quieter };
        o.repeat = o.repeat.filter(|(button, _)| down & button != 0);
        for button in [DPAD_UP, DPAD_DOWN] {
            if pressed & button != 0 { todo.presses.push(volume(button)); o.repeat = Some((button, now + HOLD)); }
        }
        if let Some((button, at)) = &mut o.repeat {
            if now >= *at { todo.presses.push(volume(*button)); *at = now + REPEAT; }
        }
        false
    }

    /// Closes it; the log's line.
    fn close(&mut self, why: &str) -> Option<String> {
        let o = self.open.take()?;
        Some(format!("phone: the app was closed ({why}){}{}{}", if o.told { "" } else { "; only the A press told that it was chosen" },
                     if o.again { "; its tile was chosen again under it: the game still gets A" } else { "" },
                     if o.moved { "; the focus moved under it: the game still gets the d-pad or the stick" } else { "" }))
    }
}

// ---- drawing

/// The cover's picture, on two textures in turn: ViceHook draws a layer again only when its calls changed, and of a
/// picture only the texture's number counts (src/overlay.cpp).
#[derive(Default)]
struct Covers {
    ids: [Option<i32>; 2],
    now: usize,      // the one with the last cover
    of: Option<u64>, // the last cover asked for
    ok: bool,        // and it is in there
}
impl Covers {
    /// The texture with cover `id` on it. `pixels` gives the cover's, `put` puts them on a texture (None: a new one) and
    /// gives its number.
    fn show(&mut self, id: Option<u64>, pixels: &dyn Fn() -> Option<Vec<u32>>, put: &dyn Fn(Option<i32>, &[u32]) -> Option<i32>) -> Option<i32> {
        let id = id?;
        if self.of != Some(id) {
            let next = 1 - self.now;
            let made = pixels().and_then(|px| put(self.ids[next], &px));
            if made.is_some() { (self.ids[next], self.now) = (made, next); }
            (self.of, self.ok) = (Some(id), made.is_some());
        }
        if self.ok { self.ids[self.now] } else { None }
    }
}

/// Text is measured at this size, a fraction of the window's height: large, as ViceHook makes no text smaller than 6 pixels.
const MEASURE: f32 = 0.1;
/// Where VISE draws the phone's layer: x, y, width and height as fractions of the window's
/// (src/core/include/vise/game_ui_runtime.hpp, phone_screen_x_bits and the next three).
const VISE_SCREEN: Place = Place { x: 0.775, y: 0.445, w: 0.175, h: 0.485 };
/// Where the app's screen is to be there: its right and lower edge, and its height. VISE cannot draw on the phone's glass
/// (docs/ui/phone.md), and its rectangle is wider than a phone and covers what the game writes at the bottom right about
/// the buttons.
const CARD: (f32, f32, f32) = (0.94, 0.815, 0.622);

/// Where the app's screen goes, in the units of the layer.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Place { x: f32, y: f32, w: f32, h: f32 }
/// The original's layer is the phone's own screen. VISE does not cut off what goes beyond its rectangle
/// (compat_overlay.cpp append_transformed), so ours is a phone's 512 x 1024 at its own place.
fn place(vise: bool, window: Option<(f32, f32)>) -> Place {
    if !vise { return Place { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }; }
    let (w, h) = window.filter(|(w, h)| *w > 0.0 && *h > 0.0).unwrap_or((1920.0, 1080.0));
    let (right, low, high) = CARD;
    let wide = high * 512.0 / 1024.0 * h / w;
    let v = VISE_SCREEN;
    Place { x: (right - wide - v.x) / v.w, y: (low - high - v.y) / v.h, w: wide / v.w, h: high / v.h }
}

/// What turns a width measured at MEASURE into the phone's, but for the text's size. None: the window's size is not known.
///
/// getTextWidth gives a text's width in pixels, at size * the window's height, as a fraction of the window's width
/// (src/overlay.cpp; VISE's vicehook_raster.cpp measure_text_width). On the phone it is to be a fraction of its screen's
/// width, with a size of its screen's height. A text's width goes with its height, so, all in pixels:
///   phone = measured / MEASURE * size * (window's width / height) * (screen's height / width)
/// The screen is 512 x 1024 on both (place).
fn per_measured(window: Option<(f32, f32)>) -> Option<f32> {
    let (w, h) = window.filter(|(w, h)| *w > 0.0 && *h > 0.0)?;
    Some(1024.0 / 512.0 * w / h / MEASURE)
}

/// Text widths, each text measured once (a measure lays the text out, and a song's title is asked for many times).
#[derive(Default)]
struct Widths { known: HashMap<String, f32> }
impl Widths {
    /// The text's width on the phone, a fraction of its screen's; `measure` is ViceHook's at MEASURE. 0 = not known, as
    /// before ViceHook has found the game's window: phone_screen.rs then goes by its own estimate.
    fn get(&mut self, text: &str, size: f32, per_measured: Option<f32>, measure: &dyn Fn(&str) -> f32) -> f32 {
        let Some(per) = per_measured else { return 0.0 };
        let measured = self.known.get(text).copied().unwrap_or_else(|| measure(text));
        if !measured.is_finite() || measured <= 0.0 { return 0.0; }
        if !self.known.contains_key(text) {
            if self.known.len() >= 500 { self.known.clear(); }
            self.known.insert(text.into(), measured);
        }
        measured * per * size
    }
}

/// The game window's size in pixels: the one in front, if it is this process's (while the phone is used it is).
fn window() -> Option<(f32, f32)> {
    unsafe {
        let w = GetForegroundWindow();
        let (mut pid, mut r) = (0u32, RECT { left: 0, top: 0, right: 0, bottom: 0 });
        if w.is_null() || GetWindowThreadProcessId(w, &mut pid) == 0 || pid != std::process::id() || GetClientRect(w, &mut r) == 0 { return None; }
        Some((r.right as f32, r.bottom as f32))
    }
}
fn c_text(text: &str) -> CString { CString::new(text.replace('\0', " ")).unwrap_or_default() }

// ---- the script

/// Where the original cannot draw on the phone, a look at it makes a new graphics device, and that again every 5 s
/// (src/present.cpp hookPhoneScreen): the game would stutter for ever.
#[derive(Default)]
struct Hooks { seen: bool, slow: u32, last: Option<Instant> }
impl Hooks {
    /// A look said `open` and took `took`. true = the third slow one in a row (the first always is: the hooks go in).
    fn hopeless(&mut self, open: bool, took: Duration, now: Instant) -> bool {
        self.seen |= open;
        if self.seen || took < Duration::from_millis(20) { return false; }
        let again = self.last.replace(now).is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(10));
        self.slow = if again { self.slow + 1 } else { 1 };
        self.slow >= 3
    }
}

/// The rest of the mod, as the app sees it.
struct Ours {
    press: fn(Press),
    now: fn() -> Now,
    cover_id: fn() -> Option<u64>,
    cover: fn() -> Option<(u64, Vec<u8>)>,
    open: fn(bool),
    vise: fn() -> Option<Box<dyn Tile>>, // VISE's way to a tile, None: not there (yet)
}

/// Waits (ms): nothing to do, the phone is closed, until the next frame.
const IDLE: u32 = 500;
const CLOSED: u32 = 100;
const FRAME: u32 = 0;
/// The tile is looked after this often.
const TILE_EVERY: Duration = Duration::from_secs(1);
/// How long VISE's own way to a tile is waited for, where the ViceHook is VISE's.
const VISE_WAIT: Duration = Duration::from_secs(30);
/// How long a tile that cannot be taken away just now is asked to go: less than vi_link_stop waits for us.
const REMOVE_WAIT: Duration = Duration::from_secs(2);
/// phoneCall can take 0.1 s now and then (main.h).
const CALL_EVERY: Duration = Duration::from_millis(400);
/// The open app is put up again this often: the phone has one layer for all plugins, the last one shown.
const SHOW_EVERY: Duration = Duration::from_millis(500);

/// Everything the script does, one look at a time (step).
struct Shell {
    api: Api,
    ours: Ours,
    tile: Box<dyn Tile>,
    vise: Option<Option<Instant>>, // Some: VISE's tile may still come, and is waited for since then
    removing: Option<Instant>,     // the tile is to go, since then
    state: State,
    said: Vec<String>,        // for the log
    off: bool,                // it cannot work here
    has_tile: bool,
    tile_due: Option<Instant>,
    refused: Option<Instant>, // the tile is not taken, since then
    told: [bool; 2],          // said once: that, and that the app cannot be shown
    hooks: Hooks,
    phone: bool,              // it was open at the last look
    call: bool,
    call_due: Option<Instant>,
    up: View,                 // what of ours is on the phone
    up_due: Option<Instant>,
    layers: [i32; 2],         // ViceHook's numbers of ours, the name's and the app's (0: none yet)
    drawn: Option<(Now, Option<i32>, bool, Place)>, // what is on the app's: the song, its cover's texture, PlayStation names
    tint: u32,                // the last cover's colour
    window: Option<(f32, f32)>, // the game's, as last seen: `widths` are measured for it
    covers: Covers,
    widths: Widths,
}

impl Shell {
    fn new(api: Api, ours: Ours) -> Shell {
        Shell { api, ours, tile: Box::new(HookTile::new(api)), vise: api.vise.then_some(None), removing: None,
                state: State::default(), said: Vec::new(), off: false, has_tile: false, tile_due: None, refused: None, told: [false; 2],
                hooks: Hooks::default(), phone: false, call: false, call_due: None, up: View::Nothing, up_due: None, layers: [0; 2], drawn: None, tint: 0, window: None,
                covers: Covers::default(), widths: Widths::default() }
    }

    /// One look, `on` = `phone_app`; how long to wait then (ms).
    fn step(&mut self, on: bool, now: Instant) -> u32 {
        if !on || self.off { return self.clear(now); }
        self.removing = None;
        if self.tile_due.is_none_or(|t| now >= t) { self.tile_due = Some(now + TILE_EVERY); self.keep_tile(now); }
        if !self.has_tile { self.show(View::Nothing, now); self.state = State::default(); self.hold(false); return CLOSED; }
        let t = Instant::now();
        let open = unsafe { (self.api.phone_screen_open)() } != 0;
        if self.hooks.hopeless(open, t.elapsed(), now) {
            self.off = true;
            self.said.push("phone: ViceHook cannot draw on the phone here (ViceHook.log says why): no app on it".into());
            return FRAME;
        }
        let phone = open && self.tile.phone_open();
        if std::mem::replace(&mut self.phone, phone) != phone { self.said.push(format!("phone: the phone was {}", if phone { "opened" } else { "closed" })); }
        let focused = phone && self.tile.focused();
        self.look_for_a_call(phone && (focused || self.state.open.is_some()), now);
        let pad = if phone || self.state.let_go.is_some() { self.pad() } else { None };
        let seen = Seen { phone, focused, chosen: self.tile.chosen(), pad, call: self.call };
        let todo = self.state.step(&seen, now);
        self.said.extend(todo.say);
        for p in todo.presses { (self.ours.press)(p); }
        let shown = self.show(todo.view, now);
        if !shown {
            // the player would press the buttons of an app that is not there
            self.said.extend(self.state.close("it cannot be shown"));
            if !std::mem::replace(&mut self.told[1], true) { self.said.push("phone: ViceHook cannot show the app on the phone (said once)".into()); }
        }
        self.hold(shown && todo.hold);
        if phone || todo.hold { FRAME } else { CLOSED }
    }

    /// The app has the pad, in this frame: HELD is kept from the game (which ends by itself), and pad.rs can know it.
    fn hold(&self, app: bool) {
        (self.ours.open)(app);
        if app { unsafe { (self.api.hold_game_pad)(crate::OUR_MODULE, c"Side B Radio".as_ptr(), HELD as u32); } }
    }

    /// Nothing of ours is on the phone any more; has_tile is false once the tile is gone too. How long to wait then (ms).
    fn clear(&mut self, now: Instant) -> u32 {
        self.hold(false);
        self.show(View::Nothing, now);
        self.state = State::default();
        (self.tile_due, self.refused, self.call_due, self.call) = (None, None, None, false);
        if !self.has_tile { return IDLE; }
        let gone = self.tile.remove();
        if !gone && now.saturating_duration_since(*self.removing.get_or_insert(now)) < REMOVE_WAIT { return FRAME; }
        (self.has_tile, self.removing) = (false, None);
        self.said.push(if gone { "phone: the app's tile is taken away" } else { "phone: the app's tile could not be taken away; it opens nothing now" }.into());
        IDLE
    }

    /// Adds the tile, and again when it is gone (a reload of ViceHook's plugins takes all of them, a new start of VISE's
    /// core too). VISE's own first, ViceHook's where that cannot be had.
    fn keep_tile(&mut self, now: Instant) {
        if self.has_tile && self.tile.there() { return; }
        let had = std::mem::take(&mut self.has_tile);
        if let Some(since) = &mut self.vise {
            if let Some(tile) = (self.ours.vise)() {
                self.tile = tile;
            } else if now.saturating_duration_since(*since.get_or_insert(now)) < VISE_WAIT {
                return;
            } else {
                self.said.push("phone: VISE has no tile with a name and a picture for us: ViceHook's grey one it is".into());
            }
            self.vise = None;
        }
        let added = self.tile.add();
        self.said.extend(self.tile.said());
        self.has_tile = added.is_ok();
        if self.refused.is_none() && matches!(added, Err(Refused::Later)) {
            self.said.push("phone: the app's tile was asked for and is not taken yet: asked again every second".into());
        }
        if let Err(Refused::Never(why)) = added {
            self.said.push(format!("phone: VISE refused our tile, {why}: ViceHook's grey one it is"));
            self.tile = Box::new(HookTile::new(self.api)); // in a second
        } else if let Ok(answer) = added {
            self.refused = None;
            let which = self.tile.which();
            let again = if had { " again" } else { "" };
            self.said.push(format!("phone: the app's tile is added{again} ({which}; {answer}): it is there when the phone is opened next"));
        } else if now.saturating_duration_since(*self.refused.get_or_insert(now)) >= Duration::from_secs(60) && !std::mem::replace(&mut self.told[0], true) {
            self.said.push("phone: ViceHook has not taken the app's tile for a minute (no room for one more, or not in this game); it is asked on".into());
        }
    }

    fn look_for_a_call(&mut self, wanted: bool, now: Instant) {
        let Some(ask) = self.api.phone_call.filter(|_| wanted) else { (self.call, self.call_due) = (false, None); return };
        if self.call_due.is_some_and(|t| now < t) { return; }
        self.call_due = Some(now + CALL_EVERY);
        let mut c = VhPhoneCall::default();
        self.call = unsafe { ask(&mut c) } == 1 && matches!(c.state, 1..=3); // ringing, dialing, talking (main.h)
    }

    /// FALSE is not "nothing pressed": there is no pad, VISE's has not read it yet, or another plugin has the input.
    fn pad(&self) -> Option<u16> {
        let mut p = VhPad::default();
        (unsafe { (self.api.get_pad_state)(&mut p) } != 0).then_some(p.buttons)
    }

    /// Puts that on the phone; false = the app cannot be shown, and nothing of ours is.
    fn show(&mut self, view: View, now: Instant) -> bool {
        let view = if view == View::Name && self.tile.named() { View::Nothing } else { view }; // the phone writes it
        if view == View::App { self.draw_app(); }
        // up_due: the app is put up again then, or a name that was refused is tried again
        let waits = self.up_due.is_some_and(|t| now < t);
        if view == self.up && (waits || self.up_due.is_none()) || view == View::Name && self.up == View::Nothing && waits { return true; }
        if view == View::Name && self.layers[0] == 0 { self.layers[0] = self.record(0, &crate::phone_screen::name(), None, place(false, None)); }
        let layer = match view { View::Nothing => 0, View::Name => self.layers[0], View::App => self.layers[1] };
        if layer != 0 && self.put(layer) {
            let was = std::mem::replace(&mut self.up, view);
            if was != view && view == View::App { self.tile.claim(true); }
            if was != view && was == View::App { self.tile.claim(false); }
            self.up_due = (view == View::App).then_some(now + SHOW_EVERY);
            return true;
        }
        // VISE's takes off whatever is there, also another plugin's: only while ours is up, and once
        let was = std::mem::take(&mut self.up);
        if was != View::Nothing { self.put(0); }
        if was == View::App { self.tile.claim(false); }
        self.up_due = (view == View::Name).then_some(now + SHOW_EVERY);
        view != View::App
    }

    /// ViceHook finds whose layer it is by the address this call returns to (main.h phoneScreenShow), so it must not
    /// become a jump: something is left to do after it.
    #[inline(never)]
    fn put(&self, layer: i32) -> bool { std::hint::black_box(unsafe { (self.api.phone_screen_show)(layer) }) != 0 }

    /// The app's screen, drawn again only when something on it changed.
    fn draw_app(&mut self) {
        let api = self.api;
        let tint = std::cell::Cell::new(self.tint);
        let told = std::cell::Cell::new(None); // for the log
        let cover = self.covers.show((self.ours.cover_id)(), &|| (self.ours.cover)().map(|c| {
            tint.set(crate::phone_screen::tint(&c.1));
            crate::phone_screen::cover_pixels(&c.1)
        }), &|old, px| {
            const SIDE: i32 = 256; // phone::cover
            if px.len() != (SIDE * SIDE) as usize { return None; }
            // refused: the number is not known any more (VISE's drops the oldest of many), so a new one
            let kept = old.filter(|&t| unsafe { (api.set_texture_pixels)(t, px.as_ptr(), SIDE, SIDE) } != 0);
            // the original counts from 0, VISE's from 1
            let t = kept.or_else(|| Some(unsafe { (api.create_texture_from_pixels)(px.as_ptr(), SIDE, SIDE) }).filter(|&t| t >= i32::from(api.vise)));
            told.set(Some(format!("phone: a cover for the app, {SIDE} x {SIDE}, BGRA8: {}", match (kept, t) {
                (Some(t), _) => format!("new pixels on texture {t}"),
                (None, Some(t)) => format!("new texture {t}"),
                (None, None) => "ViceHook gave no texture".into(),
            })));
            t
        });
        self.said.extend(told.take());
        let sony = unsafe { (api.get_pad_kind)() } == 2; // main.h VH_PAD_PLAYSTATION
        self.tint = tint.get();
        if let Some(w) = window().filter(|w| self.window != Some(*w)) { (self.window, self.widths) = (Some(w), Widths::default()); }
        let place = place(api.vise, self.window);
        let want = ((self.ours.now)(), cover, sony, place);
        if self.layers[1] != 0 && self.drawn.as_ref() == Some(&want) { return; }
        let per = per_measured(self.window);
        let measure = |text: &str| {
            let t = c_text(text);
            // font 0 is the one record() draws with, and the only one of getTextWidth
            if let Some(f) = api.get_text_width_font { return unsafe { f(t.as_ptr(), MEASURE, 0) }; }
            api.get_text_width.map_or(0.0, |f| unsafe { f(t.as_ptr(), MEASURE) })
        };
        let look = crate::phone_screen::Look { cover: cover.map(|_| self.tint), sony, card: api.vise };
        let widths = std::cell::RefCell::new(&mut self.widths);
        let all = crate::phone_screen::screen(&want.0, &look, &|text, size| widths.borrow_mut().get(text, size, per, &measure));
        self.layers[1] = self.record(self.layers[1], &all, cover, place);
        self.drawn = Some(want);
    }

    /// Records a layer (0: a new one) with the screen at `to`; its number, 0 when there is none.
    fn record(&self, layer: i32, all: &[Draw], cover: Option<i32>, to: Place) -> i32 {
        let api = &self.api;
        let (px, py) = (|x: &f32| to.x + x * to.w, |y: &f32| to.y + y * to.h);
        unsafe {
            let mut n = (api.layer_begin)(layer);
            if n < 1 && layer != 0 { n = (api.layer_begin)(0); } // the old one is gone
            if n < 1 { return 0; }
            for d in all {
                match d {
                    Draw::Rect { x, y, w, h, rgba } => (api.draw_rect)(px(x), py(y), w * to.w, h * to.h, *rgba),
                    Draw::Text { text, x, y, size, rgba, align } => (api.draw_text_font)(c_text(text).as_ptr(), px(x), py(y), size * to.h, *rgba, *align, 0),
                    Draw::Fade { x, y, w, h, r, from, to: down } => (api.draw_gradient)(px(x), py(y), w * to.w, h * to.h, *from, *down, 0, r * to.h, 0.0),
                    Draw::Poly { xy, rgba } => {
                        let xy: Vec<[f32; 2]> = xy.iter().map(|[x, y]| [px(x), py(y)]).collect();
                        (api.draw_poly)(xy.as_ptr().cast(), xy.len() as i32, *rgba)
                    }
                    Draw::Cover { x, y, w, h } => if let Some(t) = cover { (api.draw_image)(t, px(x), py(y), w * to.w, h * to.h, 1.0) },
                }
            }
            (api.layer_end)();
            n
        }
    }
}

// The way out before an unload. scriptUnregister alone is not enough: it only marks the script (src/core.cpp: dead = true),
// from any thread, while the script may be in the middle of our code or just about to be switched to (runScripts looks at
// the mark without the lock). VISE's cancels it at its next tick, and until then its scriptWait returns at once: a script
// that still loops would hang the game. So the script ends itself: told to stop, it takes the layer, the tile and the
// event away (VISE's removes a tile only for a script), and returns. Both allow that, though main.h says that a script
// loops for ever (src/core.cpp scriptEntry; VISE's vise.h vise_script_fn), and nothing of ours is on its stack then. The
// event's handler runs on the same thread, before the scripts: none is at work then, and none comes after it. Only now
// is the script unregistered, and the DLL may go. A tile that VISE does not give back at once is asked for again in the
// next frames, for 2 s at most (Shell::clear). While the game is paused there are no ticks, the script cannot end and
// the DLL has to stay: lib.rs's start-up thread waits in stop(), and vi_link_stop gives up on that thread after 10 s.

const NONE: u8 = 0;       // no script
const REGISTERED: u8 = 1; // ViceHook has it, and has not started it yet
const RUNNING: u8 = 2;
const GONE: u8 = 3;       // it has ended

struct Control { wanted: AtomicBool, stop: AtomicBool, script: AtomicU8 }
impl Control { const NEW: Control = Control { wanted: AtomicBool::new(false), stop: AtomicBool::new(false), script: AtomicU8::new(NONE) }; }
static CONTROL: Control = Control::NEW;
static API: OnceLock<Api> = OnceLock::new();

/// ViceHook calls it once, as a script on the game's script thread.
extern "C" fn script() {
    let Some(&api) = API.get() else { return };
    let ours = Ours { press: crate::phone::press, now: crate::phone::now, cover_id: crate::phone::cover_id, cover: crate::phone::cover,
                      open: |open| crate::phone::OPEN.store(open, Ordering::SeqCst),
                      vise: || crate::vise::connect().map(|v| Box::new(ViseTile(v, OWN_ICON.load(Ordering::SeqCst))) as Box<dyn Tile>) };
    run_script(&CONTROL, Shell::new(api, ours), &|ms| unsafe { (api.script_wait)(ms) }, &say);
}

/// Until it is told to stop. No lock and no catch_unwind is open over `wait`: ViceHook may go on on another thread.
fn run_script(c: &Control, mut shell: Shell, wait: &dyn Fn(u32), say: &dyn Fn(String)) {
    c.script.store(RUNNING, Ordering::SeqCst);
    let mut bugs = 0;
    loop {
        let stop = c.stop.load(Ordering::SeqCst);
        let on = !stop && bugs == 0 && c.wanted.load(Ordering::SeqCst);
        let mut ms = IDLE;
        if bugs < 2 {
            // a panic must not get into ViceHook, and the game goes on without the app (lib.rs log_panics has logged it):
            // it is taken away in the next frame, and if that fails too, nothing is done any more
            match catch_unwind(AssertUnwindSafe(|| shell.step(on, Instant::now()))) {
                Ok(next) => ms = next,
                Err(_) => {
                    (bugs, ms) = (bugs + 1, FRAME);
                    if bugs == 1 { say("phone: that was a bug in the phone app: it is taken away until the next game start".into()); }
                }
            }
        }
        for l in shell.said.drain(..) { say(l); }
        if stop && (!shell.has_tile || bugs > 1) { break; }
        wait(ms);
    }
    drop(shell);
    c.script.store(GONE, Ordering::SeqCst);
}

/// So long without the script's end, and the log says what is waited for.
const PATIENCE: Duration = Duration::from_secs(3);

fn stop_with(c: &Control, unregister: &dyn Fn(), say: &dyn Fn(String)) {
    c.stop.store(true, Ordering::SeqCst);
    let (t0, mut told) = (Instant::now(), false);
    loop {
        match c.script.load(Ordering::SeqCst) {
            NONE => return,
            RUNNING => {}
            was => { // GONE, or never started: then this is its end, unless ViceHook starts it right now
                unregister();
                std::thread::sleep(Duration::from_millis(100)); // its last instructions after GONE, as in vi_link_stop
                if c.script.load(Ordering::SeqCst) == was { return; }
            }
        }
        if t0.elapsed() > PATIENCE && !std::mem::replace(&mut told, true) {
            say("phone: the app's script has not ended yet (is the game paused?): the DLL has to stay until it has".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// lib.rs, at the unload: returns once none of our code can run on the game's script thread any more.
pub fn stop() {
    stop_with(&CONTROL, &|| if let Some(api) = API.get() { unsafe { (api.script_unregister)(crate::OUR_MODULE) } }, &|l| crate::log(&l));
    write_log();
}

// ---- finding ViceHook

/// link.rs: `phone_app`, at the start and whenever it changes. While it was never on, ViceHook is not looked for.
pub fn configure(on: bool) { CONTROL.wanted.store(on, Ordering::SeqCst); }

/// link.rs, at the start: `phone_app_icon`. false: VISE's tile gets the game's grey picture, as ViceHook's always has.
pub fn own_icon(on: bool) { OWN_ICON.store(on, Ordering::SeqCst); }
static OWN_ICON: AtomicBool = AtomicBool::new(true);

/// The script's log lines, each with its time: poll() writes them, so that the game does not wait for the file.
static SAID: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
fn said() -> std::sync::MutexGuard<'static, Vec<(String, String)>> { SAID.lock().unwrap_or_else(|p| p.into_inner()) }
fn say(line: String) { let at = crate::stamp(); said().push((at, line)); }
fn write_log() {
    let lines = std::mem::take(&mut *said());
    for (at, l) in lines { crate::log_at(&at, &l); }
}

/// When ViceHook.dll is looked for, as it may come after us: every second for a minute, then hardly ever.
struct Finder { since: Option<Instant>, next: Option<Instant>, told: bool, done: bool }
impl Finder {
    const NEW: Finder = Finder { since: None, next: None, told: false, done: false };
    fn due(&mut self, now: Instant) -> bool {
        if self.done || self.next.is_some_and(|t| now < t) { return false; }
        self.next = Some(now + Duration::from_secs(if self.told { 30 } else { 1 }));
        true
    }
    /// It is not there; what to log about that, once.
    fn none(&mut self, now: Instant) -> Option<&'static str> {
        if self.told || now.saturating_duration_since(*self.since.get_or_insert(now)) < Duration::from_secs(60) { return None; }
        self.told = true;
        Some("phone: phone_app = true needs ViceHook (VISE brings it), and there is none in this game: no app on the phone")
    }
}
static FINDER: Mutex<Finder> = Mutex::new(Finder::NEW);

/// lib.rs's start-up thread, 10 times a second: finds ViceHook once the app is wanted, and writes the script's log lines.
pub fn poll() {
    write_log();
    if !CONTROL.wanted.load(Ordering::SeqCst) { return; }
    let mut f = FINDER.lock().unwrap_or_else(|p| p.into_inner());
    let now = Instant::now();
    if !f.due(now) { return; }
    let name: Vec<u16> = "ViceHook.dll".encode_utf16().chain(Some(0)).collect();
    let m = unsafe { GetModuleHandleW(name.as_ptr()) };
    if m.is_null() {
        if let Some(l) = f.none(now) { crate::log(l); }
        return;
    }
    f.done = true;
    let find = |name: &str| unsafe { GetProcAddress(m, c_text(name).as_ptr().cast()) }.map(|p| p as usize);
    match unsafe { Api::load(&find) } {
        Err(missing) => crate::log(&format!("phone: ViceHook 0.31 or newer is needed, this one has no {}: no app on the phone", missing.join(", "))),
        Ok(api) => {
            let v = api.get_hook_version.map_or(0, |f| unsafe { f() }); // 0xMMmmpp
            crate::log(&format!("phone: ViceHook {}.{}.{}{} found", v >> 16, v >> 8 & 0xFF, v & 0xFF, if api.vise { " (VISE's)" } else { "" }));
            if api.vise && OWN_ICON.load(Ordering::SeqCst) { crate::vise::prepare(); } // the tile's picture is decoded here: that waits, and the script must not
            let _ = API.set(api);
            CONTROL.script.store(REGISTERED, Ordering::SeqCst);
            unsafe { (api.script_register)(crate::OUR_MODULE, script); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_games_hash_of_a_name() {
        // pairs from ViceHook's wiki (cpp-phone-and-hud.md) and VISE's docs/ui/phone.md
        for (name, hash) in [("blip_location_bank", 0x8A71_66BC), ("input_context_b", 0x3B24_C470), ("cellphone", 0xC44A_10D7)] {
            assert_eq!(joaat(name), hash, "{name}");
        }
        assert_ne!(APP, 0);
    }

    #[test]
    fn the_structs_are_as_vicehook_has_them() {
        assert_eq!(std::mem::size_of::<VhPad>(), 12); // main.h asserts it
        assert_eq!(std::mem::size_of::<VhPhoneCall>(), 52);
        assert_eq!(std::mem::offset_of!(VhPad, buttons), 0);
        assert_eq!(std::mem::offset_of!(VhPhoneCall, state), 0);
    }

    #[test]
    fn the_events_text_says_whether_it_was_our_tile() {
        let event = |focused: u32, item: u32, home: bool| format!("{{\"focused\":{focused},\"item\":{item},\"home\":{home}}}");
        assert_eq!(chosen(event(APP, LAUNCH, true).as_bytes()), Chosen::Ours(EVENT));
        assert_eq!(chosen(event(0x1234, LAUNCH, true).as_bytes()), Chosen::Other);
        assert_eq!(chosen(event(APP, LAUNCH, false).as_bytes()), Chosen::Other);
        assert_eq!(chosen(event(APP, 0xDE4D_21CB, true).as_bytes()), Chosen::Other); // the phone closes
        let deep = "[".repeat(100_000);
        for broken in ["", "null", "{}", "{\"focused\":", "[1,2]", "{\"focused\":\"x\",\"item\":-1,\"home\":3}", "\u{0}\u{1}", &deep] {
            assert_eq!(chosen(broken.as_bytes()), Chosen::Nothing, "{broken:.20}");
        }
        assert_eq!(chosen(&[0xFF, 0xFE, b'{']), Chosen::Nothing);
    }

    // ---- the exports

    extern "C" fn nothing() {}
    /// Addresses that are never called.
    fn all_but<'a>(gone: &'a [&'a str]) -> impl Fn(&str) -> Option<usize> + 'a {
        move |name| (!gone.contains(&name)).then_some(nothing as extern "C" fn() as usize)
    }

    #[test]
    fn a_missing_function_is_named_and_an_optional_one_is_not_needed() {
        let missing = |gone: &[&str]| unsafe { Api::load(&all_but(gone)) }.err().unwrap_or_default();
        assert_eq!(missing(&["holdGamePad"]), ["holdGamePad"]);
        assert_eq!(missing(&["phoneAppAdd", "setTexturePixels"]), ["phoneAppAdd", "setTexturePixels"]);
        assert!(missing(&["phoneCall", "getTextWidth", "getTextWidthFont", "getHookVersion", IS_VISE]).is_empty());
        let old = unsafe { Api::load(&all_but(&["phoneCall", "getTextWidthFont", IS_VISE])) }.ok().unwrap();
        assert!(old.phone_call.is_none() && old.get_text_width_font.is_none() && old.get_text_width.is_some() && !old.vise);
        assert!(unsafe { Api::load(&all_but(&[])) }.ok().unwrap().vise);
    }

    #[test]
    fn vicehook_is_looked_for_a_while_and_its_absence_is_said_once() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut f = Finder::NEW;
        let (mut looks, mut said) = (0, Vec::new());
        for tenth in 0..6000u64 { // ten minutes
            let now = t0 + Duration::from_millis(100 * tenth);
            if !f.due(now) { continue; }
            looks += 1;
            if let Some(l) = f.none(now) { said.push((tenth / 10, l)); }
        }
        assert_eq!(said.len(), 1, "{said:?}");
        assert!((60..=62).contains(&said[0].0) && said[0].1.starts_with("phone: "), "{said:?}");
        assert!((60..=90).contains(&looks), "{looks}");
        f.done = true;
        assert!(!f.due(at(100_000)));
    }

    #[test]
    fn a_vicehook_that_cannot_reach_the_phones_picture_is_given_up() {
        // upstream then makes a graphics device again and again, on the game's thread (hookPhoneScreen, every 5 s)
        let t0 = Instant::now();
        let (slow, quick) = (Duration::from_millis(80), Duration::from_micros(3));
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut h = Hooks::default();
        let mut gave_up = None;
        for k in 0..600u64 {
            let took = if k % 50 == 0 { slow } else { quick };
            if h.hopeless(false, took, at(100 * k)) { gave_up = Some(k); break; }
        }
        assert_eq!(gave_up, Some(100)); // the third
        // the first look is always slow (the hooks go in), and the game may stutter now and then
        let mut h = Hooks::default();
        for k in 0..60_000u64 { assert!(!h.hopeless(false, if k % 600 == 0 { slow } else { quick }, at(100 * k)), "{k}"); }
        // it was seen open: it works
        let mut h = Hooks::default();
        assert!(!h.hopeless(true, slow, at(0)));
        for k in 0..100u64 { assert!(!h.hopeless(false, slow, at(100 * k))); }
    }

    // ---- the app

    /// The app and a player, one frame after the other.
    struct Play { app: State, now: Instant }
    const FRAME: Duration = Duration::from_millis(16);
    impl Play {
        fn new() -> Play { Play { app: State::default(), now: Instant::now() } }
        fn frame(&mut self, seen: Seen) -> Todo { self.now += FRAME; self.app.step(&seen, self.now) }
        /// The same for `ms`; what the frames asked for: the presses, and whether all of them held the buttons.
        fn hold(&mut self, seen: Seen, ms: u64) -> (Vec<Press>, bool) {
            let (mut presses, mut held) = (Vec::new(), true);
            for _ in 0..ms / 16 { let t = self.frame(seen); presses.extend(t.presses); held &= t.hold; }
            (presses, held)
        }
        /// Opened by the A press, and A let go.
        fn opened() -> Play {
            let mut p = Play::new();
            p.frame(ON_TILE);
            assert_eq!(p.frame(pad(A)).view, View::App);
            assert_eq!(p.hold(pad(A), 200), (vec![], true));
            assert_eq!(p.hold(ON_TILE, 200), (vec![], true));
            p
        }
    }
    /// The phone is open, our tile has the focus, a pad with nothing pressed.
    const ON_TILE: Seen = Seen { phone: true, focused: true, chosen: Chosen::Nothing, pad: Some(0), call: false };
    fn pad(buttons: u16) -> Seen { Seen { pad: Some(buttons), ..ON_TILE } }
    const OURS: Seen = Seen { chosen: Chosen::Ours(EVENT), ..ON_TILE };
    const OTHER: Seen = Seen { chosen: Chosen::Other, ..ON_TILE };

    #[test]
    fn the_name_shows_while_the_tile_has_the_focus() {
        let mut p = Play::new();
        let t = p.frame(ON_TILE);
        assert_eq!((t.view, t.hold, t.presses.len()), (View::Name, false, 0));
        assert_eq!(p.frame(Seen { focused: false, ..ON_TILE }).view, View::Nothing);
        assert_eq!(p.frame(Seen { phone: false, ..ON_TILE }).view, View::Nothing); // the focus stays known after it closed
        assert_eq!(p.frame(Seen { call: true, ..ON_TILE }).view, View::Nothing); // the call's screen is there now
    }

    #[test]
    fn the_a_press_on_the_tile_opens_it_and_is_no_play_or_pause() {
        let mut p = Play::new();
        p.frame(ON_TILE);
        let t = p.frame(pad(A));
        assert_eq!((t.view, t.hold, t.presses.clone()), (View::App, true, vec![]));
        assert!(t.say.as_deref().is_some_and(|l| l.contains("by A on")), "{:?}", t.say);
        // the event for the same press comes a frame later: nothing happens twice
        let t = p.frame(Seen { chosen: Chosen::Ours(EVENT), ..pad(A) });
        assert_eq!((t.view, t.hold, t.presses.len(), t.say), (View::App, true, 0, None));
        assert_eq!(p.hold(pad(A), 1000), (vec![], true));
        assert_eq!(p.hold(ON_TILE, 100), (vec![], true));
        // and the next one counts, once
        assert_eq!(p.hold(pad(A), 1000), (vec![Press::PlayPause], true));
    }

    #[test]
    fn the_event_opens_it_too_also_when_the_pad_is_read_a_moment_later() {
        for late in 0..6 {
            let mut p = Play::new();
            p.frame(ON_TILE);
            let t = p.frame(OURS);
            assert_eq!((t.view, t.hold), (View::App, true));
            assert!(t.say.as_deref().is_some_and(|l| l.contains("event")), "{:?}", t.say);
            for _ in 0..late { assert!(p.frame(ON_TILE).presses.is_empty()); }
            assert_eq!(p.hold(pad(A), 300), (vec![], true), "{late}");
            assert_eq!(p.hold(ON_TILE, 100), (vec![], true));
            assert_eq!(p.hold(pad(A), 100), (vec![Press::PlayPause], true));
        }
        // no pad that can be read: the event alone does it
        let mut p = Play::new();
        assert_eq!(p.frame(Seen { pad: None, ..OURS }).view, View::App);
    }

    #[test]
    fn only_a_new_press_on_our_tile_opens_it() {
        // held since before the phone, the focus or the pad was there
        let mut p = Play::new();
        assert_eq!(p.hold(pad(A), 100).0, []);
        assert_eq!(p.frame(pad(A)).view, View::Name);
        let mut p = Play::new();
        p.frame(ON_TILE);
        p.frame(Seen { pad: None, ..ON_TILE }); // nothing known, which is not "nothing pressed"
        assert_eq!(p.frame(pad(A)).view, View::Name);
        for not in [Seen { focused: false, ..pad(A) }, Seen { phone: false, ..pad(A) }, Seen { call: true, ..pad(A) }, pad(DPAD_LEFT), pad(X_BUTTON)] {
            let mut p = Play::new();
            p.frame(ON_TILE);
            let t = p.frame(not);
            assert!(t.view != View::App && !t.hold && t.say.is_none(), "{not:?}");
        }
        let mut p = Play::new();
        assert_eq!(p.frame(OTHER).view, View::Name);
        assert_eq!(p.frame(Seen { phone: false, ..OURS }).view, View::Nothing);
    }
    const X_BUTTON: u16 = 0x4000;

    #[test]
    fn the_buttons_do_what_the_app_says() {
        let mut p = Play::opened();
        for (button, press) in [(A, Press::PlayPause), (DPAD_LEFT, Press::Previous), (DPAD_RIGHT, Press::Next), (DPAD_UP, Press::Louder), (DPAD_DOWN, Press::Quieter)] {
            assert_eq!(p.hold(pad(button), 200), (vec![press], true), "{press:?}");
            assert_eq!(p.hold(ON_TILE, 60), (vec![], true));
        }
        // the player may be driving: the rest is the game's, and does nothing here
        assert_eq!(p.hold(pad(!HELD), 500), (vec![], true));
        assert_eq!(HELD, 0x300F);
        // the thumb rolls over the d-pad's edge while it holds the volume: no song is skipped
        assert_eq!(p.hold(pad(DPAD_UP), 100).0, [Press::Louder]);
        assert_eq!(p.hold(pad(DPAD_UP | DPAD_LEFT), 100).0, []);
    }

    #[test]
    fn the_volume_repeats_while_it_is_held() {
        let mut p = Play::opened();
        let mut at = Vec::new();
        for k in 0..100u64 { if p.frame(pad(DPAD_UP)).presses == [Press::Louder] { at.push(k * 16); } }
        assert_eq!(at.len(), 5, "{at:?}"); // 0, 0.4, 0.7, 1.0 and 1.3 s, of 1.6
        for (is, want) in at.iter().zip([0u64, 400, 700, 1000, 1300]) { assert!((want..want + 40).contains(is), "{at:?}"); }
        assert_eq!(p.hold(ON_TILE, 500).0, []);
        assert_eq!(p.hold(pad(DPAD_DOWN), 500).0, [Press::Quieter; 2]);
        // a skip does not repeat
        assert_eq!(p.hold(ON_TILE, 60).0, []);
        assert_eq!(p.hold(pad(DPAD_RIGHT), 2000).0, [Press::Next]);
        // nor does the volume while nothing is known of the pad; what is down after that is no new press
        assert_eq!(p.hold(ON_TILE, 60).0, []);
        assert_eq!(p.hold(pad(DPAD_UP), 60).0, [Press::Louder]);
        assert_eq!(p.hold(Seen { pad: None, ..ON_TILE }, 2000), (vec![], true));
        assert_eq!(p.hold(pad(DPAD_UP), 2000).0, []);
    }

    #[test]
    fn b_goes_back_and_the_game_does_not_get_that_press() {
        let mut p = Play::opened();
        let t = p.frame(pad(B));
        assert_eq!((t.view, t.hold, t.presses.len()), (View::Name, true, 0));
        assert!(t.say.is_some());
        assert_eq!(p.hold(pad(B), 500), (vec![], true)); // still down: still kept from the game
        let t = p.frame(pad(A)); // rolled over to A: that is not let go yet, and opens nothing
        assert_eq!((t.view, t.hold), (View::Name, true));
        assert!(!p.frame(ON_TILE).hold); // all up: the game has its buttons back
        assert_eq!(p.frame(pad(A)).view, View::App); // and it opens again
        // held for ever, or a pad that is gone: two seconds
        for stuck in [pad(B), Seen { pad: None, ..ON_TILE }] {
            let mut p = Play::opened();
            p.frame(pad(B));
            assert!(p.hold(stuck, 1900).1);
            p.hold(stuck, 200);
            assert!(!p.frame(stuck).hold);
        }
    }

    #[test]
    fn it_closes_with_the_phone_for_a_call_and_for_another_app() {
        for (why, seen) in [("phone", Seen { phone: false, ..ON_TILE }), ("call", Seen { call: true, ..ON_TILE }), ("something else", OTHER)] {
            let mut p = Play::opened();
            let t = p.frame(seen);
            assert!(t.view != View::App && !t.hold, "{why}");
            assert!(t.say.as_deref().is_some_and(|l| l.contains(why)), "{why}: {:?}", t.say);
            let t = p.frame(ON_TILE);
            assert!(t.view == View::Name && !t.hold && t.say.is_none(), "{why}");
        }
    }

    #[test]
    fn the_stick_under_the_app_does_not_close_it_and_the_log_says_so() {
        let mut p = Play::opened();
        let away = Seen { focused: false, ..ON_TILE };
        assert_eq!(p.hold(away, 1000), (vec![], true));
        assert_eq!(p.frame(away).view, View::App);
        assert_eq!(p.frame(Seen { focused: false, ..pad(A) }).presses, [Press::PlayPause]);
        let t = p.frame(Seen { focused: false, ..pad(B) });
        assert_eq!((t.view, t.hold), (View::Nothing, true));
        let moved = t.say.unwrap();
        let mut p = Play::opened();
        p.frame(OURS); // the event for our own tile again: nothing
        assert_eq!(p.frame(ON_TILE).view, View::App);
        let stayed = p.frame(pad(B)).say.unwrap();
        assert!(moved.contains("focus moved") && !stayed.contains("focus moved"), "{moved} / {stayed}");
        assert!(moved.contains("only the A press") && !stayed.contains("only the A press"), "{moved} / {stayed}");
        // long after it opened: that was the A of play / pause, which the game got too
        let mut p = Play::opened();
        p.hold(ON_TILE, 2000);
        assert_eq!(p.frame(OURS).view, View::App);
        let again = p.frame(pad(B)).say.unwrap();
        assert!(again.contains("only the A press") && again.contains("chosen again") && !stayed.contains("chosen again"), "{again} / {stayed}");
    }

    // ---- drawing

    #[test]
    fn covers_take_turns_on_two_textures() {
        let made = RefCell::new(Vec::new());
        let put = |old: Option<i32>, _: &[u32]| -> Option<i32> {
            made.borrow_mut().push(old);
            Some(old.unwrap_or(made.borrow().iter().filter(|m| m.is_none()).count() as i32 - 1)) // ids 0, 1, ..: 0 is a good one
        };
        let mut c = Covers::default();
        let px = || Some(vec![0u32; 4]);
        let mut last = None;
        for (id, want) in [(7, 0), (8, 1), (9, 0), (10, 1)] {
            assert_eq!(c.show(Some(id), &px, &put), Some(want));
            assert_eq!(c.show(Some(id), &px, &put), Some(want)); // the same cover: nothing is sent
            assert_ne!(Some(want), last);
            last = Some(want);
        }
        assert_eq!(*made.borrow(), [None, None, Some(0), Some(1)]);
        assert_eq!(c.show(None, &px, &put), None);
        assert_eq!(c.show(Some(10), &px, &put), Some(1)); // still in there
        assert_eq!(made.borrow().len(), 4);
        // it takes no pixels: no picture, asked once for this cover
        let refused = RefCell::new(0);
        let no = |_: Option<i32>, _: &[u32]| { *refused.borrow_mut() += 1; None };
        assert_eq!((c.show(Some(11), &px, &no), c.show(Some(11), &px, &no)), (None, None));
        assert_eq!(*refused.borrow(), 1);
        assert_eq!(c.show(Some(12), &|| None, &put), None); // gone meanwhile
        assert!(c.show(Some(13), &px, &put).is_some());
    }

    #[test]
    fn over_the_game_it_has_a_phones_shape_and_leaves_the_games_hints_free() {
        assert_eq!(place(false, Some((1920.0, 1080.0))), Place { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }); // the phone's own picture
        assert_eq!(place(true, None), place(true, Some((1920.0, 1080.0))));
        for (w, h) in [(1920.0, 1080.0), (3840.0, 2160.0), (2560.0, 1600.0), (3440.0, 1440.0), (5120.0, 1440.0), (1280.0, 1024.0)] {
            let p = place(true, Some((w, h)));
            // VISE's rectangle in the window: x 0.775, y 0.445, 0.175 wide, 0.485 high
            let (l, t) = ((0.775 + p.x * 0.175) * w, (0.445 + p.y * 0.485) * h);
            let (pw, ph) = (p.w * 0.175 * w, p.h * 0.485 * h);
            assert!((pw * 2.0 - ph).abs() < 0.5, "{w} {h}: {pw} x {ph}"); // 512 x 1024
            assert!(ph > 0.6 * h, "{ph}");
            // the phone drawn around it too: in the window, and above the buttons the game shows at the bottom right
            let margin = 34.0 / 1024.0 * ph;
            assert!(l - margin > w / 2.0 && l + pw + margin < 0.97 * w && t - margin > 0.0 && t + ph + margin < 0.85 * h, "{w} {h}: {l} {t}");
        }
    }

    #[test]
    fn a_width_measured_for_the_window_is_the_phones() {
        // a font whose letters are 0.6 of its height wide, measured as ViceHook does: pixels at that size / the window's width
        let measured = |n: f32, win: (f32, f32)| n * 0.6 * MEASURE * win.1 / win.0;
        for win in [(1920.0, 1080.0), (3440.0, 1440.0), (1280.0, 1024.0)] {
            // upstream: the phone's picture, 512 x 1024
            // VISE: a part of the window in the same shape
            let w = measured(10.0, win) * per_measured(Some(win)).unwrap() * 0.04;
            assert!((w - 10.0 * 0.6 * 0.04 * 1024.0 / 512.0).abs() < 1e-4, "{win:?} {w}");
        }
        assert_eq!(per_measured(None), None);
        assert_eq!(per_measured(Some((0.0, 1080.0))), None);
        assert_eq!(c_text("No\0Idea").as_c_str(), c"No Idea");
    }

    #[test]
    fn a_text_is_measured_once_and_no_width_is_0() {
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let mut w = Widths::default();
            assert_eq!(w.get("No Idea", 0.04, Some(3.0), &|_| bad), 0.0, "{bad}");
            assert!(w.get("No Idea", 0.04, Some(3.0), &|_| 0.05) > 0.0, "{bad}"); // asked again: the window is there now
            assert_eq!(w.get("No Idea", 0.04, None, &|_| 0.05), 0.0);
        }
        let asked = RefCell::new(0);
        let measure = |_: &str| { *asked.borrow_mut() += 1; 0.05 };
        let mut w = Widths::default();
        let one = w.get("No Idea", 0.04, Some(3.0), &measure);
        assert!((one - 0.05 * 3.0 * 0.04).abs() < 1e-6);
        assert!((w.get("No Idea", 0.08, Some(3.0), &measure) - 2.0 * one).abs() < 1e-6);
        assert_eq!(*asked.borrow(), 1);
        for k in 0..5000 { w.get(&k.to_string(), 0.04, Some(3.0), &measure); }
        assert!(w.known.len() <= 500);
    }

    // ---- all of it, on a ViceHook of our own

    #[derive(Default)]
    struct Hook {
        calls: Vec<String>, tiles: Vec<u32>, room: bool, focused: u32, open: bool, pad: Option<u16>, call: i32, holds: u32,
        layers: i32, recording: i32, screen: i32, shows: bool, textures: i32, subscribed: i32, pressed: Vec<Press>, now: Now, cover: Option<u64>, bug: bool, has_pad: bool,
        event: Option<(Handler, *mut c_void)>, vise: Vise, fades: Vec<[f32; 5]>,
    }
    /// And a VISE with its own tile: what it answers, and what it was asked.
    #[derive(Default)]
    struct Vise { here: bool, asked: u32, refuses: Vec<Refused>, tile: bool, launches: u32, focused: bool, keeps: u32 }
    struct FakeVise;
    impl Tile for FakeVise {
        fn add(&mut self) -> Result<String, Refused> {
            hook(|h| { h.calls.push("vise add".into()); if h.vise.refuses.is_empty() { h.vise.tile = true; Ok("number 0x9".into()) } else { Err(h.vise.refuses.remove(0)) } })
        }
        fn there(&mut self) -> bool { hook(|h| h.vise.tile) }
        fn remove(&mut self) -> bool {
            hook(|h| { h.calls.push("vise remove".into()); if h.vise.keeps > 0 { h.vise.keeps -= 1; false } else { h.vise.tile = false; true } })
        }
        fn chosen(&mut self) -> Chosen { hook(|h| if std::mem::take(&mut h.vise.launches) > 0 { Chosen::Ours("VISE's launch") } else { Chosen::Nothing }) }
        fn focused(&mut self) -> bool { hook(|h| h.vise.focused) }
        fn named(&self) -> bool { true }
        fn phone_open(&self) -> bool { hook(|h| h.open) }
        fn claim(&mut self, on: bool) { hook(|h| h.calls.push(format!("claim {on}"))) }
    }
    thread_local! { static HOOK: RefCell<Hook> = RefCell::new(Hook { room: true, shows: true, pad: Some(0), ..Hook::default() }); }
    fn hook<T>(f: impl FnOnce(&mut Hook) -> T) -> T { HOOK.with(|h| f(&mut h.borrow_mut())) }
    fn count(call: &str) -> usize { hook(|h| h.calls.iter().filter(|c| c.starts_with(call)).count()) }

    fn fake() -> Api {
        extern "C" fn register(_: HMODULE, _: extern "C" fn()) {}
        extern "C" fn unregister(_: HMODULE) {}
        extern "C" fn wait(_: u32) {}
        extern "C" fn add(id: u32, icon: u64) -> Bool {
            assert_eq!(icon, ICON);
            hook(|h| { h.calls.push("add".into()); if h.room && !h.tiles.contains(&id) { h.tiles.push(id); } h.room.into() })
        }
        extern "C" fn remove(id: u32) -> Bool { hook(|h| { h.calls.push("remove".into()); h.tiles.retain(|t| *t != id); 1 }) }
        extern "C" fn shown(id: u32) -> i32 { hook(|h| if h.tiles.contains(&id) { 0 } else { -1 }) }
        extern "C" fn focused() -> u32 { hook(|h| h.focused) }
        extern "C" fn show(layer: i32) -> Bool { hook(|h| { h.calls.push(format!("show {layer}")); if h.shows { h.screen = layer; } h.shows.into() }) }
        extern "C" fn open() -> Bool { hook(|h| h.open.into()) }
        extern "C" fn subscribe(_: HMODULE, name: *const c_char, handler: Handler, to: *mut c_void) -> i32 {
            assert_eq!(unsafe { CStr::from_ptr(name) }, c"phone_select");
            hook(|h| { h.event = Some((handler, to)); h.subscribed += 1; h.calls.push(format!("subscribe {}", h.subscribed)); h.subscribed })
        }
        extern "C" fn unsubscribe(id: i32) -> Bool { hook(|h| { h.calls.push(format!("unsubscribe {id}")); 1 }) }
        extern "C" fn begin(layer: i32) -> i32 {
            hook(|h| { assert_eq!(h.recording, 0); if layer == 0 { h.layers += 1; } h.recording = if layer == 0 { h.layers } else { layer };
                       let n = h.recording; h.calls.push(format!("layer {n}")); n })
        }
        extern "C" fn end() { hook(|h| { assert_ne!(h.recording, 0); h.recording = 0 }) }
        extern "C" fn rect(_: f32, _: f32, _: f32, _: f32, _: u32) { hook(|h| assert_ne!(h.recording, 0)) }
        extern "C" fn gradient(x: f32, y: f32, w: f32, h: f32, _: u32, _: u32, across: i32, r: f32, line: f32) {
            assert_eq!((across, line), (0, 0.0));
            hook(|h_| { assert_ne!(h_.recording, 0); h_.fades.push([x, y, w, h, r]) })
        }
        extern "C" fn text(t: *const c_char, _: f32, _: f32, _: f32, _: u32, _: i32, font: i32) {
            assert_eq!(font, 0);
            hook(|h| { assert_ne!(h.recording, 0); h.calls.push(format!("text {}", unsafe { CStr::from_ptr(t) }.to_str().unwrap())) })
        }
        extern "C" fn poly(xy: *const f32, n: i32, _: u32) {
            assert!((3..=64).contains(&n)); // main.h
            let xy = unsafe { std::slice::from_raw_parts(xy, 2 * n as usize) };
            assert!(hook(|h| h.vise.here) || xy.iter().all(|v| (0.0..=1.0).contains(v)), "{xy:?}");
            hook(|h| h.calls.push("poly".into()))
        }
        extern "C" fn image(t: i32, _: f32, _: f32, _: f32, _: f32, _: f32) { hook(|h| h.calls.push(format!("image {t}"))) }
        extern "C" fn texture(_: *const u32, w: i32, h: i32) -> i32 { assert_eq!((w, h), (256, 256)); hook(|h| { h.textures += 1; h.textures - 1 }) }
        extern "C" fn pixels(_: i32, _: *const u32, _: i32, _: i32) -> Bool { 1 }
        extern "C" fn pad(out: *mut VhPad) -> Bool {
            hook(|h| { unsafe { *out = VhPad { buttons: h.pad.unwrap_or(0), ..VhPad::default() } }; h.pad.is_some().into() })
        }
        extern "C" fn kind() -> i32 { 1 }
        extern "C" fn hold(_: HMODULE, _: *const c_char, mask: u32) -> Bool { assert_eq!(mask, 0x300F); hook(|h| h.holds += 1); 1 }
        extern "C" fn call(out: *mut VhPhoneCall) -> i32 {
            hook(|h| { h.calls.push("call".into()); unsafe { (*out).state = h.call }; (h.call != 0).into() })
        }
        Api { script_register: register, script_unregister: unregister, script_wait: wait, phone_app_add: add, phone_app_remove: remove, phone_app_shown: shown,
              phone_focused_app: focused, phone_screen_show: show, phone_screen_open: open, event_subscribe: subscribe, event_unsubscribe: unsubscribe,
              layer_begin: begin, layer_end: end, draw_rect: rect, draw_gradient: gradient, draw_text_font: text, draw_poly: poly, draw_image: image,
              create_texture_from_pixels: texture, set_texture_pixels: pixels, get_pad_state: pad, get_pad_kind: kind, hold_game_pad: hold,
              phone_call: Some(call), get_text_width: None, get_text_width_font: None, get_hook_version: None, vise: false }
    }
    fn shell() -> Shell {
        Shell::new(fake(), Ours {
            press: |p| hook(|h| h.pressed.push(p)),
            now: || hook(|h| { assert!(!h.bug, "a bug, as the test wants it"); h.now.clone() }),
            cover_id: || hook(|h| h.cover),
            cover: || hook(|h| h.cover.map(|id| (id, vec![0; 256 * 256 * 4]))),
            open: |o| hook(|h| h.has_pad = o),
            vise: || hook(|h| { h.vise.asked += 1; h.vise.here.then(|| Box::new(FakeVise) as Box<dyn Tile>) }),
        })
    }
    /// The same on VISE's ViceHook.
    fn shell_on_vise() -> Shell { let s = shell(); Shell::new(Api { vise: true, ..s.api }, s.ours) }
    /// The script and its clock.
    struct Run { shell: Shell, now: Instant }
    impl Run {
        fn new() -> Run { Run { shell: shell(), now: Instant::now() } }
        fn on_vise() -> Run { Run { shell: shell_on_vise(), now: Instant::now() } }
        fn seconds(&mut self, n: u64) { for _ in 0..10 * n { self.now += Duration::from_millis(100); self.shell.step(true, self.now); } }
        /// One look; how long it waits then.
        fn step(&mut self) -> u32 { self.now += FRAME; self.shell.step(true, self.now) }
        fn on_tile() -> Run {
            let mut r = Run::new();
            r.step();
            hook(|h| (h.open, h.focused) = (true, APP));
            r.now += Duration::from_secs(1);
            r.step();
            r
        }
        fn press(&mut self, buttons: u16) { hook(|h| h.pad = Some(buttons)); self.step(); }
        fn opened() -> Run {
            let mut r = Run::on_tile();
            r.press(A);
            r.press(0);
            r.now += Duration::from_secs(1);
            r.step();
            r
        }
    }

    #[test]
    fn the_app_from_its_tile_to_the_way_back() {
        let mut r = Run::on_tile();
        assert_eq!(hook(|h| h.tiles.clone()), [APP]);
        assert_eq!((count("show 1"), hook(|h| h.screen)), (1, 1)); // its name
        for _ in 0..200 { r.step(); }
        assert_eq!((count("show"), count("layer")), (1, 1)); // drawn and put up once
        hook(|h| { h.now = Now { spotify: true, title: "No\0Idea".into(), ..Now::default() }; h.cover = Some(5); });
        assert!(!hook(|h| h.has_pad));
        r.press(A);
        assert_eq!((hook(|h| h.screen), hook(|h| h.holds)), (2, 1));
        assert_eq!((count("text No Idea"), count("text Cross"), count("image 0")), (1, 0, 1));
        assert!(count("poly") > 0);
        for _ in 0..20 { r.press(0); }
        assert!(hook(|h| h.has_pad));
        assert_eq!((count("layer 2"), hook(|h| h.holds)), (1, 21)); // nothing new: not drawn again; held in every frame
        r.press(A);
        assert_eq!(hook(|h| h.pressed.clone()), [Press::PlayPause]);
        hook(|h| h.now.playing = true);
        r.step();
        hook(|h| h.cover = Some(6));
        r.step();
        assert_eq!((count("layer 2"), count("image 0"), count("image 1")), (3, 2, 1));
        r.press(B);
        assert_eq!(hook(|h| (h.screen, h.has_pad)), (1, true)); // B is still down
        r.press(0);
        let holds = hook(|h| h.holds);
        r.step();
        assert_eq!(hook(|h| (h.holds, h.has_pad)), (holds, false));
        // the focus goes on to the next tile: our layer comes off, once
        hook(|h| h.focused = 77);
        for _ in 0..50 { r.step(); }
        assert_eq!((count("show 0"), hook(|h| h.screen)), (1, 0));
        let said = std::mem::take(&mut r.shell.said);
        assert_eq!(said.iter().filter(|l| l.contains("cover")).count(), 2, "{said:?}");
        assert_eq!(said.len(), 3 + 1 + 2, "{said:?}"); // the tile, opened, closed; the phone opened; the covers
        assert!(said.iter().all(|l| l.starts_with("phone: ")), "{said:?}");
    }

    #[test]
    fn the_phones_event_opens_it_and_another_apps_closes_it() {
        let mut r = Run::on_tile();
        let event = |json: Option<&str>| {
            let (handler, to) = hook(|h| h.event.unwrap());
            let json = json.map(c_text);
            handler(c"phone_select".as_ptr(), json.as_ref().map_or(std::ptr::null(), |j| j.as_ptr()), to);
        };
        for nothing in [None, Some(""), Some("{\"focused\":")] { event(nothing); r.step(); assert_eq!(hook(|h| h.screen), 1); }
        hook(|h| h.pad = None); // a keyboard
        event(Some(&format!("{{\"focused\":{APP},\"item\":{LAUNCH},\"home\":true}}")));
        for _ in 0..50 { r.step(); }
        assert_eq!(hook(|h| (h.screen, h.has_pad)), (2, true));
        event(Some(&format!("{{\"focused\":77,\"item\":{LAUNCH},\"home\":true}}")));
        r.step();
        assert_eq!(hook(|h| (h.screen, h.has_pad)), (1, false));
    }

    #[test]
    fn a_b_that_closes_the_phone_too_keeps_nothing_after_it_is_let_go() {
        let mut r = Run::opened();
        r.press(B);
        hook(|h| h.open = false); // the game got it as well
        r.step();
        assert!(hook(|h| h.has_pad)); // still down
        r.press(0);
        let holds = hook(|h| h.holds);
        for _ in 0..10 { r.step(); }
        assert_eq!(hook(|h| (h.holds, h.has_pad, h.screen)), (holds, false, 0));
    }

    #[test]
    fn another_ones_layer_is_left_alone() {
        let mut r = Run::new();
        hook(|h| h.open = true);
        for _ in 0..200 { r.step(); }
        assert_eq!(count("show"), 0);
        r.shell.step(false, r.now);
        assert_eq!(count("show"), 0);
        // over the open app it does not stay: the app has the buttons
        let mut r = Run::opened();
        hook(|h| h.screen = 99);
        r.now += Duration::from_secs(1);
        r.step();
        assert_eq!(hook(|h| h.screen), 2);
    }

    #[test]
    fn switched_off_while_it_is_open_everything_is_taken_away() {
        let mut r = Run::opened();
        let holds = hook(|h| h.holds);
        assert!(r.shell.step(false, r.now) >= 100);
        assert_eq!(hook(|h| (h.tiles.len(), h.screen, h.holds, h.has_pad)), (0, 0, holds, false));
        assert_eq!((count("unsubscribe 1"), count("remove"), count("show 0")), (1, 1, 1));
        for _ in 0..50 { r.shell.step(false, r.now); }
        assert_eq!((count("unsubscribe"), count("remove"), count("show 0")), (1, 1, 1));
        r.now += Duration::from_secs(2);
        r.press(0);
        assert_eq!(hook(|h| (h.tiles.clone(), h.screen)), (vec![APP], 1)); // on again: its name, not the app
        assert_eq!(r.shell.said.len(), 5, "{:?}", r.shell.said); // added, the phone opened, opened, taken away, added
    }

    #[test]
    fn a_tile_that_is_gone_is_added_again_and_a_refusal_is_said_once() {
        let mut r = Run::on_tile();
        hook(|h| h.tiles.clear()); // ViceHook loaded its plugins again
        r.now += Duration::from_secs(2);
        r.step();
        assert_eq!(hook(|h| h.tiles.clone()), [APP]);
        assert_eq!((count("unsubscribe 1"), count("subscribe 2")), (1, 1));
        assert_eq!(r.shell.said.len(), 3, "{:?}", r.shell.said); // the phone opened in between
        assert!(r.shell.said[0].contains("the app's tile is added (ViceHook's, a grey one; number 0x"), "{:?}", r.shell.said);
        assert!(r.shell.said[2].contains("the app's tile is added again (ViceHook's, a grey one; number 0x"), "{:?}", r.shell.said);

        hook(|h| { h.tiles.clear(); h.room = false; h.calls.clear(); });
        let mut r = Run::new();
        for tenth in 0..3000 {
            r.now += Duration::from_millis(100);
            assert!(r.shell.step(true, r.now) > 0);
            assert_eq!(r.shell.said.len(), 1 + usize::from(tenth >= 600), "{tenth}: {:?}", r.shell.said); // at once, and after a minute
        }
        assert!((290..=310).contains(&count("add")), "{}", count("add"));
        hook(|h| h.room = true);
        r.now += Duration::from_secs(1);
        r.step();
        assert!(r.shell.said[0].contains("not taken yet"), "{:?}", r.shell.said);
        assert_eq!((r.shell.said.len(), hook(|h| h.tiles.len())), (4, 1), "{:?}", r.shell.said); // added, and the phone is open
    }

    #[test]
    fn a_call_is_asked_for_seldom_and_gives_the_buttons_back() {
        let mut r = Run::opened();
        hook(|h| h.calls.clear());
        for _ in 0..125 { r.step(); } // two seconds
        assert!((4..=8).contains(&count("call")), "{}", count("call"));
        hook(|h| h.call = 1); // it rings
        for _ in 0..40 { r.step(); }
        let holds = hook(|h| h.holds);
        r.press(A); // the player answers
        assert_eq!(hook(|h| (h.screen, h.holds, h.pressed.len())), (0, holds, 0));
        hook(|h| h.call = 4); // over
        for _ in 0..40 { r.press(0); }
        assert_eq!(hook(|h| h.screen), 1);
        // the phone is closed: not asked at all
        hook(|h| { h.open = false; h.calls.clear(); });
        for _ in 0..200 { assert!(r.step() > 0); }
        assert_eq!(count("call"), 0);
    }

    #[test]
    fn an_app_that_cannot_be_shown_keeps_no_buttons() {
        let mut r = Run::on_tile();
        hook(|h| h.shows = false);
        r.press(A);
        for _ in 0..125 { r.press(0); } // two seconds
        assert!((4..=8).contains(&count("show 1")), "{}", count("show 1")); // nor is the name tried in every frame
        r.press(A);
        for _ in 0..10 { r.press(0); }
        assert_eq!(hook(|h| (h.holds, h.has_pad, h.screen)), (0, false, 1)); // 1: this ViceHook took nothing off either
        assert_eq!(r.shell.said.iter().filter(|l| l.contains("said once")).count(), 1, "{:?}", r.shell.said);
        hook(|h| h.shows = true);
        r.now += Duration::from_secs(1);
        r.press(A);
        assert_eq!(hook(|h| (h.holds, h.screen)), (1, 2));
    }

    // ---- what the log says, for the search for the game's crashes

    #[test]
    fn a_line_has_the_time_it_was_said_and_not_the_one_it_is_written_at() {
        say("phone: one".into());
        std::thread::sleep(Duration::from_millis(5));
        say("phone: two".into());
        std::thread::sleep(Duration::from_millis(5));
        let lines = std::mem::take(&mut *said()); // no other test says anything this way
        assert_eq!(lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["phone: one", "phone: two"]);
        let now = crate::stamp();
        assert!(lines.iter().all(|l| l.0.len() == now.len()), "{lines:?}");
        assert!(lines[0].0 != lines[1].0 && lines[1].0 != now, "{lines:?} {now}");
    }

    #[test]
    fn the_phone_is_said_once_when_it_opens_and_once_when_it_closes() {
        let mut r = Run::new();
        let phone = |r: &Run| r.shell.said.iter().filter(|l| l.starts_with("phone: the phone was ")).cloned().collect::<Vec<_>>();
        for _ in 0..50 { r.step(); }
        assert!(phone(&r).is_empty());
        hook(|h| h.open = true);
        for _ in 0..50 { r.step(); }
        assert_eq!(phone(&r), ["phone: the phone was opened"]);
        hook(|h| h.open = false);
        for _ in 0..50 { r.step(); }
        assert_eq!(phone(&r), ["phone: the phone was opened", "phone: the phone was closed"]);
    }

    #[test]
    fn each_cover_that_gets_a_texture_is_said_once() {
        let mut r = Run::on_tile();
        hook(|h| h.now = Now { spotify: true, title: "No Idea".into(), ..Now::default() });
        r.press(A);
        for id in [5, 6, 7] {
            hook(|h| h.cover = Some(id));
            for _ in 0..20 { r.press(0); }
        }
        let covers: Vec<_> = r.shell.said.iter().filter(|l| l.contains("cover")).cloned().collect();
        assert_eq!(covers, ["phone: a cover for the app, 256 x 256, BGRA8: new texture 0", "phone: a cover for the app, 256 x 256, BGRA8: new texture 1",
                            "phone: a cover for the app, 256 x 256, BGRA8: new pixels on texture 0"]);
        // none is given
        hook(|h| { h.textures = -5; h.cover = Some(8); });
        let mut r = Run::opened();
        for _ in 0..20 { r.press(0); }
        let covers: Vec<_> = r.shell.said.iter().filter(|l| l.contains("cover")).cloned().collect();
        assert_eq!(covers, ["phone: a cover for the app, 256 x 256, BGRA8: ViceHook gave no texture"]);
    }

    #[test]
    fn vises_answer_to_the_tile_is_told_with_its_number() {
        use crate::vise::tests::{vise, Fake};
        assert!(crate::vise::prepare());
        let mut f = Fake::default();
        (f.add, f.id) = (7, 0x5649_0001); // UNAVAILABLE with a number: the phone is closed
        let p = &mut f as *mut Fake;
        let mut t = ViseTile(vise(p), true);
        assert_eq!(t.add().ok().as_deref(), Some("number 0x56490001, it waits for the phone to open"));
        let said = t.said();
        assert!(said.len() == 1 && said[0].contains("the tile's picture is made"), "{said:?}");
        unsafe { (*p).add = 0; }
        assert_eq!(t.add().ok().as_deref(), Some("number 0x56490001, taken while the phone is open"));
        assert!(t.said().is_empty());
        assert_eq!(t.which(), "VISE's, with our name and picture");
    }

    #[test]
    fn without_our_own_picture_vise_is_never_given_one() {
        use crate::vise::tests::{vise, Fake};
        assert!(crate::vise::prepare()); // even if there is one
        let mut f = Fake::default();
        (f.add, f.id) = (7, 0x5649_0001);
        let p = &mut f as *mut Fake;
        let mut t = ViseTile(vise(p), false);
        assert_eq!(t.add().ok().as_deref(), Some("number 0x56490001, it waits for the phone to open"));
        // the tile, with our name and the game's own placeholder: no picture before it
        let add = format!("add side-b-radio | {} | {ICON:#x}", crate::phone_screen::app_name());
        assert_eq!(unsafe { &(*p).calls }, &[add]);
        assert!(t.said().is_empty());
        assert!(t.named());
        assert_eq!(t.which(), "VISE's, with our name and the game's grey picture");
    }

    // ---- with VISE's own tile

    #[test]
    fn vises_own_tile_comes_first_and_alone() {
        hook(|h| h.vise.refuses = vec![Refused::Later, Refused::Later]);
        let mut r = Run::on_vise();
        r.seconds(5); // VISE is not ready yet
        assert_eq!((count("add"), count("vise add")), (0, 0));
        hook(|h| h.vise.here = true);
        r.seconds(5);
        assert_eq!((count("add"), count("vise add"), hook(|h| h.vise.tile)), (0, 3, true)); // not now, not now, taken
        assert_eq!(r.shell.said.len(), 2, "{:?}", r.shell.said); // asked for, taken
        assert!(r.shell.said[0].contains("not taken yet") && r.shell.said[1].contains("picture; number 0x9)"), "{:?}", r.shell.said);
        // VISE writes the name under it: we put up none
        hook(|h| (h.open, h.vise.focused) = (true, true));
        r.seconds(3);
        assert_eq!((count("show"), count("layer"), count("claim")), (0, 0, 0));
        // it started again and has forgotten the tile
        hook(|h| h.vise.tile = false);
        r.seconds(2);
        assert_eq!((count("add"), count("vise add"), hook(|h| h.vise.tile)), (0, 4, true));
        assert_eq!(r.shell.said.len(), 4, "{:?}", r.shell.said); // the phone opened, added again
        assert!(r.shell.said[3].contains("is added again (VISE's"), "{:?}", r.shell.said);
    }

    #[test]
    fn on_vise_the_app_is_a_card_in_its_place_and_on_the_original_the_whole_screen() {
        hook(|h| { h.vise.here = true; (h.open, h.vise.focused) = (true, true); });
        let mut r = Run::on_vise();
        r.step();
        r.press(A);
        let p = place(true, None);
        let f = hook(|h| std::mem::take(&mut h.fades));
        let whole = f.iter().find(|f| (f[2] - p.w).abs() < 1e-3).unwrap_or_else(|| panic!("{f:?} {p:?}"));
        assert!((whole[0] - p.x).abs() < 1e-3 && (whole[1] - p.y).abs() < 1e-3 && (whole[3] - p.h).abs() < 1e-3 && whole[4] > 0.0, "{whole:?} {p:?}");
        hook(|h| { h.vise = Vise::default(); h.pad = Some(0); });
        Run::opened();
        assert_eq!(hook(|h| h.fades[0]), [0.0, 0.0, 1.0, 1.0, 0.0]);
    }

    #[test]
    fn vicehooks_tile_where_vise_has_none_for_us() {
        // refused for good
        hook(|h| { h.vise.here = true; h.vise.refuses = vec![Refused::Never("3 (not supported)".into())] });
        let mut r = Run::on_vise();
        r.seconds(300);
        assert_eq!((count("vise add"), count("add"), hook(|h| (h.tiles.clone(), h.vise.tile, h.vise.asked))), (1, 1, (vec![APP], false, 1)));
        assert_eq!(r.shell.said.len(), 2, "{:?}", r.shell.said);
        assert!(r.shell.said[0].contains("3 (not supported)"), "{:?}", r.shell.said);
        // it never comes
        hook(|h| { h.vise = Vise::default(); h.tiles.clear(); h.calls.clear() });
        let mut r = Run::on_vise();
        r.seconds(29);
        assert_eq!(count("add"), 0);
        r.seconds(300);
        assert_eq!((count("vise add"), count("add")), (0, 1));
        assert!(hook(|h| h.vise.asked) <= 32);
        assert_eq!(r.shell.said.len(), 2, "{:?}", r.shell.said);
        // the original ViceHook: its own tile at once
        hook(|h| { h.vise = Vise { here: true, ..Vise::default() }; h.tiles.clear(); h.calls.clear() });
        let mut r = Run::new();
        r.step();
        assert_eq!((count("vise add"), count("add"), hook(|h| h.vise.asked)), (0, 1, 0));
    }

    #[test]
    fn vises_tile_opens_the_app_every_time_with_or_without_its_launch() {
        hook(|h| h.vise.here = true);
        let mut r = Run::on_vise();
        r.step();
        for (time, launch) in [(1, true), (2, false), (3, false), (4, true)] {
            hook(|h| { (h.open, h.vise.focused) = (true, true); h.calls.clear(); });
            r.press(0);
            if launch { hook(|h| h.vise.launches = 1); }
            r.press(A);
            if launch { hook(|h| h.vise.launches = 2); } // the same press told again, and again
            for _ in 0..20 { r.press(0); }
            assert_eq!(hook(|h| (h.screen > 0, h.has_pad)), (true, true), "{time}");
            let order = |h: &mut Hook| h.calls.iter().filter(|c| c.starts_with("show") || c.starts_with("claim")).cloned().collect::<Vec<_>>();
            assert_eq!(hook(order), ["show 1", "claim true"], "{time}");
            r.press(B);
            r.press(0);
            assert_eq!(hook(order), ["show 1", "claim true", "show 0", "claim false"], "{time}");
            hook(|h| (h.open, h.vise.focused) = (false, false));
            for _ in 0..10 { r.step(); }
            assert!(!hook(|h| h.has_pad), "{time}");
        }
        assert!(hook(|h| h.pressed.is_empty()));
        let opened: Vec<_> = r.shell.said.iter().filter(|l| l.contains("the app was opened")).map(|l| l.contains("VISE's launch")).collect();
        assert_eq!(opened, [true, false, false, true], "{:?}", r.shell.said);
    }

    #[test]
    fn the_app_is_closed_and_vises_tile_gone_before_the_script_ends() {
        hook(|h| { h.vise = Vise { here: true, focused: true, keeps: 3, ..Vise::default() }; h.open = true; });
        let c = Control::NEW;
        c.wanted.store(true, Ordering::SeqCst);
        let rounds = RefCell::new(0);
        run_script(&c, shell_on_vise(), &|_| {
            let mut n = rounds.borrow_mut();
            *n += 1;
            match *n {
                5 => hook(|h| h.vise.launches = 1),
                8 => { assert!(hook(|h| h.has_pad)); c.stop.store(true, Ordering::SeqCst); }
                _ => {}
            }
        }, &|_| {});
        assert_eq!(*rounds.borrow(), 11); // three times it was still there
        assert_eq!(hook(|h| (h.vise.tile, h.screen, h.has_pad)), (false, 0, false));
        assert_eq!(count("claim false"), 1);

        // one that VISE never gives back: the script ends all the same, and says so
        hook(|h| { h.vise = Vise { here: true, keeps: u32::MAX, ..Vise::default() }; });
        let c = Control::NEW;
        c.wanted.store(true, Ordering::SeqCst);
        let (t0, out) = (Instant::now(), RefCell::new(Vec::new()));
        run_script(&c, shell_on_vise(), &|_| { c.stop.store(true, Ordering::SeqCst); std::thread::sleep(Duration::from_millis(5)); }, &|l| out.borrow_mut().push(l));
        assert!((1500..5000).contains(&t0.elapsed().as_millis()), "{:?}", t0.elapsed());
        assert_eq!(out.borrow().iter().filter(|l| l.contains("could not be taken away")).count(), 1, "{out:?}");
    }

    // ---- its script

    #[test]
    fn the_script_ends_itself_before_the_dll_may_go() {
        static C: Control = Control::NEW;
        static OUT: Mutex<Vec<String>> = Mutex::new(Vec::new());
        C.wanted.store(true, Ordering::SeqCst);
        C.script.store(REGISTERED, Ordering::SeqCst);
        let script = std::thread::spawn(|| {
            hook(|h| (h.open, h.focused) = (true, APP));
            run_script(&C, shell(), &|ms| std::thread::sleep(Duration::from_millis(ms.min(5).into())), &|l| OUT.lock().unwrap().push(l));
            hook(|h| (h.tiles.len(), h.screen, h.has_pad))
        });
        while OUT.lock().unwrap().is_empty() { std::thread::sleep(Duration::from_millis(1)); }
        std::thread::sleep(Duration::from_millis(50));
        let gone = Mutex::new(0);
        stop_with(&C, &|| { assert_eq!(C.script.load(Ordering::SeqCst), GONE); *gone.lock().unwrap() += 1 }, &|l| panic!("{l}"));
        assert_eq!(*gone.lock().unwrap(), 1);
        assert_eq!(script.join().unwrap(), (0, 0, false));
    }

    #[test]
    fn a_script_that_never_began_is_only_unregistered() {
        let c = Control::NEW;
        stop_with(&c, &|| panic!("nothing was registered"), &|l| panic!("{l}"));
        c.script.store(REGISTERED, Ordering::SeqCst);
        let gone = Mutex::new(0);
        stop_with(&c, &|| *gone.lock().unwrap() += 1, &|l| panic!("{l}"));
        assert_eq!(*gone.lock().unwrap(), 1);
    }

    #[test]
    fn a_paused_game_makes_the_unload_wait_and_that_is_said_once() {
        static C: Control = Control::NEW;
        static OUT: Mutex<Vec<String>> = Mutex::new(Vec::new());
        C.script.store(RUNNING, Ordering::SeqCst);
        let stop = std::thread::spawn(|| stop_with(&C, &|| assert_eq!(C.script.load(Ordering::SeqCst), GONE), &|l| OUT.lock().unwrap().push(l)));
        std::thread::sleep(PATIENCE + Duration::from_millis(700));
        assert!(!stop.is_finished());
        assert_eq!(OUT.lock().unwrap().len(), 1);
        C.script.store(GONE, Ordering::SeqCst); // the game goes on
        stop.join().unwrap();
        assert_eq!(OUT.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_bug_of_ours_takes_the_app_away_and_not_the_game() {
        let c = Control::NEW;
        c.wanted.store(true, Ordering::SeqCst);
        hook(|h| (h.open, h.focused) = (true, APP));
        let (rounds, out) = (RefCell::new(0), RefCell::new(Vec::new()));
        run_script(&c, shell(), &|ms| {
            let mut n = rounds.borrow_mut();
            *n += 1;
            match *n {
                5 => hook(|h| { h.bug = true; h.pad = Some(A) }), // the app opens and asks what to show
                7 => assert_eq!(hook(|h| (h.tiles.len(), h.screen, h.has_pad, ms >= 100)), (0, 0, false, true)),
                50 => c.stop.store(true, Ordering::SeqCst),
                _ => {}
            }
        }, &|l| out.borrow_mut().push(l));
        assert_eq!(*rounds.borrow(), 50);
        assert_eq!(c.script.load(Ordering::SeqCst), GONE);
        let out = out.into_inner();
        assert_eq!(out.iter().filter(|l| l.contains("bug")).count(), 1, "{out:?}");
    }
}
