//! VISE's table for native plugins, for our tile on the in-game phone (phone_app): with it the tile has our name and our
//! picture. Used only where VISE is already loaded; it is never loaded or linked by us, and without it connect() is None.
//!
//! What is relied on is VISE's documented C interface (https://github.com/letilav0/VISE, v1.0.1, MIT):
//! core/include/vise/game_ui.hpp (the table and the phone's state), core/include/vise/core_runtime.h (the export that
//! hands the table out), sdk/include/vise.h (the status codes), docs/ui/c-abi.md, phone.md and pictures.md. Only the
//! interface is described here, nothing is copied.
//!
//! **Every call belongs on the game's script thread, inside a script (vicehook.rs's fiber).** VISE refuses to add or
//! remove a tile and to make a picture anywhere else (UNAVAILABLE). A Vise is therefore not Send. The one exception is
//! prepare(): it waits for a decoder, so it runs on a thread of ours.
//!
//! No call waits, and VISE keeps no pointer of ours: names and pixels are copied during the call, and none of these
//! entries takes a callback. What does stay behind is the tile itself, which nobody removes for us: remove() has to run
//! on the script before our DLL goes. A tile left behind opens nothing.
//!
//! VISE forgets every tile when its core starts again, and counts their numbers from the start, so an old number can
//! then be another mod's tile. opened() notices (the number is unknown, or the phone's change counter went back) and
//! drops ours; has_tile() is false then, and add() makes it anew.
use std::ffi::{c_char, c_void, CString};
use std::sync::OnceLock;

/// Our tile's internal name (the same name again is the same tile). The text under it is phone_screen.rs's app_name().
pub const NAME: &str = "side-b-radio";

/// A status code of VISE's (sdk/include/vise.h, vise_status_t).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status(pub i32);
impl Status {
    pub const OK: Status = Status(0);
    pub const INVALID_ARG: Status = Status(1);
    pub const NOT_FOUND: Status = Status(6);
    pub const UNAVAILABLE: Status = Status(7);
    pub const INTERNAL: Status = Status(8);
    /// Not now, but maybe later. Any other failure stays for this session.
    pub fn later(self) -> bool { self == Status::UNAVAILABLE }
}
impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let what = match self.0 {
            0 => "ok", 1 => "invalid argument", 2 => "abi mismatch", 3 => "not supported", 4 => "already registered",
            5 => "no room", 6 => "not found", 7 => "unavailable", 8 => "internal error",
            n => return write!(f, "{n}"),
        };
        write!(f, "{} ({what})", self.0)
    }
}

/// The tile is known to VISE: with the phone open, or waiting for the phone to open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { Added, Queued }

type AddFn = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, u64, *mut u32) -> i32;
type RemoveFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type IsOpenFn = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type PollFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type RgbaFn = unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32, *const u8, usize, *mut u64) -> i32;
type StateFn = unsafe extern "C" fn(*mut c_void, *mut PhoneState) -> i32;
type OverlayFn = unsafe extern "C" fn(*mut c_void, u32, i32, *const c_char) -> i32;

/// vise_gameui_api_v1 as of v1.0.1: 96 entries after the header; the ones we do not use are only counted.
#[repr(C)]
#[derive(Clone, Copy)]
struct Api {
    size: u32,
    version: u32,
    available: u32,
    reserved: u32,
    ctx: *mut c_void,
    _status: [usize; 15],
    phone_app_add: Option<AddFn>,
    phone_app_remove: Option<RemoveFn>,
    _phone_reminder_add: [usize; 22],
    phone_is_open: Option<IsOpenFn>,
    _phone_screen_rect: [usize; 5],
    phone_app_poll: Option<PollFn>,
    _mission_flag_get: [usize; 25],
    picture_rgba: Option<RgbaFn>,
    _phone_grid_snapshot: [usize; 4],
    phone_screen_state: Option<StateFn>,
    phone_overlay_set: Option<OverlayFn>,
    _phone_contact_callable_add: [usize; 18],
}

/// vise_gameui_phone_state_v1.
#[repr(C)]
#[derive(Clone, Copy)]
struct PhoneState {
    size: u32,
    home_active: u32,
    home_fill_active: u32,
    native_overlay_busy: u32,
    focused_app_id: u32,
    focused_app_kind: u32,
    focused_tile_id: u32,
    focused_slot: i32,
    home_fill_generation: u64,
    home_clear_generation: u64,
    home_change_generation: u64,
    overlay_token: u32,
    reserved: u32,
    overlay_label: [u8; 64],
}

/// vise_core_get_gameui_api(out, size of out): 1 when it has filled `out`, 0 before the table is published.
type GetApi = unsafe extern "C" fn(*mut c_void, u32) -> i32;

/// The table's version we know (VISE_GAMEUI_API_VERSION), and how long it must be: up to the last entry we use. New
/// entries go on its end, so a longer table is as good.
const VERSION: u32 = 1;
const NEEDED: usize = std::mem::offset_of!(Api, phone_overlay_set) + 8;
/// Names tried for the picture, and launches taken in one go (opened()).
const PICTURE_NAMES: usize = 8;
const LAUNCHES: usize = 8;

/// VISE's table, and our tile on the phone. `id` 0: no tile; `key` 0: no picture made; `changes`: the phone's change
/// counter as last seen; `refused`: the last answer to the picture, if it was no; `said`: for the log, vicehook.rs takes it.
pub struct Vise { api: Api, id: u32, key: u64, label: CString, changes: u64, refused: Option<Status>, pub said: Vec<String> }

/// VISE's table, if VISE is in this process, has published it, and it has all we use. None may only mean "not yet" (VISE
/// publishes it while the game starts): ask again now and then, not every frame.
/// The copy we keep stays good: its functions are VISE's own code, and the script that calls them runs only while VISE
/// does.
pub fn connect() -> Option<Vise> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let mut api: Api = unsafe { std::mem::zeroed() }; // numbers, null pointers and None
    unsafe {
        let module = GetModuleHandleW(windows_sys::w!("vise_core.dll"));
        if module.is_null() { return None; }
        let get = GetProcAddress(module, c"vise_core_get_gameui_api".as_ptr() as *const u8)?;
        let get: GetApi = std::mem::transmute(get);
        if get(&mut api as *mut Api as *mut c_void, std::mem::size_of::<Api>() as u32) != 1 { return None; }
    }
    Vise::from_table(api)
}

static ICON: OnceLock<Option<Vec<u8>>> = OnceLock::new();
/// Our station picture for add(): decoded once. Waits for the decoder: on a thread of ours, never the game's.
pub fn prepare() -> bool {
    ICON.get_or_init(|| match crate::art::decode_icon(crate::player::get().icon()) {
        Ok(Some(px)) if px.len() == crate::icon::PIXELS => Some(round(&px, crate::player::get().disc)),
        Ok(_) => { crate::log("vise: the built-in picture is not usable"); None }
        Err(e) => { crate::log(&format!("vise: the built-in picture: {e}")); None }
    }).is_some()
}
/// The picture prepare() made; None before that, or where it could not be decoded. Never waits.
pub fn icon() -> Option<&'static [u8]> { ICON.get()?.as_deref() }

/// The round picture inside the icon `px` (its radius there: `disc`) as large as the tile and nothing around it, like the
/// game's own tiles.
fn round(px: &[u8], disc: f32) -> Vec<u8> {
    const N: usize = crate::icon::W;
    let mid = N as f32 / 2.0;
    // where the icon lets something through, its dark ground is behind it
    let at = |x: usize, y: usize, c: usize| {
        let (p, a) = (&px[(y.min(N - 1) * N + x.min(N - 1)) * 4..][..4], px[(y.min(N - 1) * N + x.min(N - 1)) * 4 + 3] as f32 / 255.0);
        p[c] as f32 * a + [27.0, 20.0, 19.0][c] * (1.0 - a)
    };
    let mut out = Vec::with_capacity(px.len());
    for i in 0..N * N {
        let (dx, dy) = ((i % N) as f32 + 0.5 - mid, (i / N) as f32 + 0.5 - mid);
        // the four pixels around the place it comes from
        let from = |d: f32| (mid + d * disc / mid - 0.5).clamp(0.0, (N - 1) as f32);
        let (x, y) = (from(dx), from(dy));
        let (l, t, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
        for c in 0..3 {
            let row = |y: usize| at(l, y, c) * (1.0 - fx) + at(l + 1, y, c) * fx;
            out.push((row(t) * (1.0 - fy) + row(t + 1) * fy).round() as u8);
        }
        out.push(((mid - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    out
}

impl Vise {
    /// Only a table with every entry we use is taken, so no call below has to ask. `available` is one flag for the whole
    /// table (1: VISE found at least one of the game's surfaces); what the phone can do, each call's status says.
    fn from_table(api: Api) -> Option<Vise> {
        let whole = api.version == VERSION && api.available != 0 && api.size as usize >= NEEDED && !api.ctx.is_null()
            && api.phone_app_add.is_some() && api.phone_app_remove.is_some() && api.phone_is_open.is_some()
            && api.phone_app_poll.is_some() && api.picture_rgba.is_some() && api.phone_screen_state.is_some()
            && api.phone_overlay_set.is_some();
        whole.then(|| Vise { api, id: 0, key: 0, label: CString::default(), changes: 0, refused: None, said: Vec::new() })
    }

    /// Our tile on the phone's home screen, with the picture `icon` (icon(): 256x256, RGBA, rows from the top), which is
    /// handed over once. While the phone is closed the tile waits for it to open (Queued): also a success. The same name
    /// again is the same tile. After a failure: again a while later if later(), else not in this session.
    pub fn add(&mut self, name: &str, label: &str, icon: &[u8]) -> Result<State, Status> {
        let c = |s: &str| CString::new(s).map_err(|_| Status::INVALID_ARG);
        let (name_c, label_c) = (c(name)?, c(label)?);
        if self.key == 0 {
            let made = self.picture(name, icon);
            self.tell(made);
            self.key = made?;
        }
        let add = self.api.phone_app_add.ok_or(Status::INTERNAL)?;
        let mut id = 0;
        let s = Status(unsafe { add(self.api.ctx, name_c.as_ptr(), label_c.as_ptr(), self.key, &mut id) });
        // UNAVAILABLE comes with a number when the tile is only waiting, and without one when it was not taken
        let state = match s {
            Status::OK if id != 0 => State::Added,
            Status::UNAVAILABLE if id != 0 => State::Queued,
            Status::OK => return Err(Status::INTERNAL),
            s => return Err(s),
        };
        (self.id, self.label) = (id, label_c);
        Ok(state)
    }

    /// add() with a picture the game has itself, by its key: none of ours is made or handed over.
    pub fn add_stock(&mut self, name: &str, label: &str, key: u64) -> Result<State, Status> {
        self.key = key;
        self.add(name, label, &[])
    }

    /// For the log: the picture was made, or was not (asked again every second: once for each answer).
    fn tell(&mut self, made: Result<u64, Status>) {
        let was = std::mem::replace(&mut self.refused, made.err());
        let size = format!("{} x {}, RGBA8", crate::icon::W, crate::icon::H);
        match made {
            // one mip: docs/ui/pictures.md, "Texture creation"
            Ok(key) => self.said.push(format!("phone: the tile's picture is made: {size}, 1 mip, VISE's key {key:#x}")),
            Err(e) if was != Some(e) => self.said.push(format!("phone: the tile's picture is not made, {size}: {e}")),
            Err(_) => {}
        }
    }

    /// The picture's key. A name the game still has from before VISE's core started again is refused as INVALID_ARG (the
    /// rest of what we pass is known to be good): the next name then.
    fn picture(&self, name: &str, icon: &[u8]) -> Result<u64, Status> {
        if icon.len() != crate::icon::PIXELS { return Err(Status::INVALID_ARG); }
        let rgba = self.api.picture_rgba.ok_or(Status::INTERNAL)?;
        let (w, h) = (crate::icon::W as u32, crate::icon::H as u32);
        for n in 1..=PICTURE_NAMES {
            let name = if n == 1 { name.to_string() } else { format!("{name}-{n}") };
            let name = CString::new(name).map_err(|_| Status::INVALID_ARG)?;
            let mut key = 0;
            match Status(unsafe { rgba(self.api.ctx, name.as_ptr(), w, h, icon.as_ptr(), icon.len(), &mut key) }) {
                Status::OK if key != 0 => return Ok(key),
                Status::OK => return Err(Status::INTERNAL),
                Status::INVALID_ARG => {}
                s => return Err(s),
            }
        }
        Err(Status::INVALID_ARG)
    }

    /// Its number, as in vise.log; 0: none.
    pub fn number(&self) -> u32 { self.id }

    /// VISE has our tile, as far as we know (opened() finds out). false: add() it.
    pub fn has_tile(&self) -> bool { self.id != 0 }

    /// Our tile was pressed since the last call. Every frame, also while our app is up: a press on the tile then waits
    /// too, and would open the app again right after it was closed. All that wait are taken as one.
    pub fn opened(&mut self) -> bool {
        if self.id == 0 { return false; }
        if let Some(s) = self.state() {
            // it only ever goes up, except when VISE starts again
            if s.home_change_generation < self.changes { self.forget(); return false; }
            self.changes = s.home_change_generation;
        }
        let Some(poll) = self.api.phone_app_poll else { return false };
        let mut pressed = false;
        for _ in 0..LAUNCHES {
            let mut which = 0;
            match Status(unsafe { poll(self.api.ctx, self.id, &mut which) }) {
                Status::OK if which == self.id => pressed = true,
                Status::NOT_FOUND => { self.forget(); return false; }
                _ => break,
            }
        }
        pressed
    }
    /// VISE no longer knows our tile, nor our picture.
    fn forget(&mut self) { (self.id, self.key, self.changes) = (0, 0, 0); }

    /// The phone's home screen is up, and the highlight is on our tile. Also while our own claim() is on.
    pub fn focused(&self) -> bool {
        self.id != 0 && self.state().is_some_and(|s| s.home_active != 0 && s.focused_tile_id == self.id)
    }

    /// The phone is out.
    pub fn phone_open(&self) -> bool {
        let mut open = 0;
        self.api.phone_is_open.is_some_and(|f| unsafe { f(self.api.ctx, &mut open) } == Status::OK.0) && open != 0
    }

    fn state(&self) -> Option<PhoneState> {
        let mut s: PhoneState = unsafe { std::mem::zeroed() }; // numbers only
        s.size = std::mem::size_of::<PhoneState>() as u32;
        (unsafe { self.api.phone_screen_state?(self.api.ctx, &mut s) } == Status::OK.0).then_some(s)
    }

    /// Our app's screen is over the home screen (true), so the phone turns no pages under it, or it is gone (false).
    /// Claimed under our tile's number, which also ends the page hold VISE sets when a tile is opened. A later claim by
    /// another mod takes over, and is not ended by ours. VISE drops a claim itself when the phone closes. false: refused
    /// (the phone is closed, another mod's claim is on), or we have no tile.
    pub fn claim(&self, on: bool) -> bool {
        // number 0 would end whatever claim is on
        let (Some(set), true) = (self.api.phone_overlay_set, self.id != 0) else { return false };
        let label = if on { self.label.as_ptr() } else { std::ptr::null() };
        unsafe { set(self.api.ctx, self.id, on as i32, label) == Status::OK.0 }
    }

    /// Our tile off the phone; before our DLL goes, on the script like every call (there is no Drop: that could run
    /// anywhere). Err: still there; if later(), again in the next frame. The picture stays with VISE for a next add().
    pub fn remove(&mut self) -> Result<(), Status> {
        if self.id == 0 { return Ok(()); }
        self.claim(false);
        let remove = self.api.phone_app_remove.ok_or(Status::INTERNAL)?;
        match Status(unsafe { remove(self.api.ctx, self.id) }) {
            Status::OK | Status::NOT_FOUND => { self.id = 0; Ok(()) }
            s => Err(s),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::ffi::CStr;
    use std::mem::{offset_of, size_of};

    const LABEL: &str = "Spotify Radio";

    /// A VISE of our own behind the table: it answers as told and writes down every call. Its address is the table's
    /// ctx, so each test has its own.
    #[derive(Default)]
    pub(crate) struct Fake {
        pub calls: Vec<String>,
        pub add: i32,        // status, and the number given out with it
        pub id: u32,
        launches: u32,
        poll: i32,
        remove: i32,
        rgba: Vec<i32>,      // the next answers; none left: OK
        open: bool,
        overlay: i32,
        state: Option<PhoneState>,
    }
    unsafe fn fake<'a>(ctx: *mut c_void) -> &'a mut Fake { &mut *(ctx as *mut Fake) }
    unsafe fn text<'a>(p: *const c_char) -> &'a str { if p.is_null() { "-" } else { CStr::from_ptr(p).to_str().unwrap() } }
    unsafe extern "C" fn f_add(ctx: *mut c_void, name: *const c_char, label: *const c_char, key: u64, out: *mut u32) -> i32 {
        let f = fake(ctx);
        f.calls.push(format!("add {} | {} | {key:#x}", text(name), text(label)));
        *out = f.id;
        f.add
    }
    unsafe extern "C" fn f_remove(ctx: *mut c_void, id: u32) -> i32 { let f = fake(ctx); f.calls.push(format!("remove {id}")); f.remove }
    unsafe extern "C" fn f_is_open(ctx: *mut c_void, out: *mut i32) -> i32 { *out = fake(ctx).open as i32; 0 }
    unsafe extern "C" fn f_poll(ctx: *mut c_void, id: u32, out: *mut u32) -> i32 {
        let f = fake(ctx);
        f.calls.push(format!("poll {id}"));
        *out = 0;
        if f.poll == 0 && f.launches > 0 { f.launches -= 1; *out = id; }
        f.poll
    }
    unsafe extern "C" fn f_rgba(ctx: *mut c_void, name: *const c_char, w: u32, h: u32, px: *const u8, len: usize, out: *mut u64) -> i32 {
        let f = fake(ctx);
        f.calls.push(format!("picture {} {w}x{h} {len} first {}", text(name), *px));
        let s = if f.rgba.is_empty() { 0 } else { f.rgba.remove(0) };
        *out = if s == 0 { 0x1000 + text(name).len() as u64 } else { 0 };
        s
    }
    unsafe extern "C" fn f_state(ctx: *mut c_void, out: *mut PhoneState) -> i32 {
        if (*out).size < 128 { return 1; }
        match fake(ctx).state { Some(s) => { *out = s; 0 } None => 7 }
    }
    unsafe extern "C" fn f_overlay(ctx: *mut c_void, token: u32, active: i32, label: *const c_char) -> i32 {
        let f = fake(ctx);
        f.calls.push(format!("overlay {token} {active} {}", text(label)));
        f.overlay
    }

    fn table(f: &mut Fake) -> Api {
        let mut a: Api = unsafe { std::mem::zeroed() };
        (a.size, a.version, a.available, a.ctx) = (792, 1, 1, f as *mut Fake as *mut c_void);
        a.phone_app_add = Some(f_add); a.phone_app_remove = Some(f_remove); a.phone_is_open = Some(f_is_open);
        a.phone_app_poll = Some(f_poll); a.picture_rgba = Some(f_rgba); a.phone_screen_state = Some(f_state);
        a.phone_overlay_set = Some(f_overlay);
        a
    }
    fn state(changes: u64, open: bool, tile: u32) -> Option<PhoneState> {
        let mut s: PhoneState = unsafe { std::mem::zeroed() };
        (s.size, s.home_active, s.focused_tile_id, s.home_change_generation) = (128, open as u32, tile, changes);
        Some(s)
    }
    fn icon_of(first: u8) -> Vec<u8> { let mut v = vec![0; 256 * 256 * 4]; v[0] = first; v }
    fn calls(f: *mut Fake) -> Vec<String> { std::mem::take(unsafe { &mut (*f).calls }) }
    /// Ours on that VISE, for vicehook.rs's tests.
    pub(crate) fn vise(f: *mut Fake) -> Vise { Vise::from_table(table(unsafe { &mut *f })).unwrap() }
    /// A fake VISE with our tile on it as number 9.
    fn with_tile(f: &mut Fake) -> (Vise, *mut Fake) {
        f.id = 9;
        let p = f as *mut Fake;
        let mut v = Vise::from_table(table(unsafe { &mut *p })).unwrap();
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Added));
        calls(p);
        (v, p)
    }

    /// Offsets counted from core/include/vise/game_ui.hpp, and the ones the installed vise_core.dll 1.0.1 fills in.
    #[test]
    fn the_table_is_laid_out_as_vises() {
        assert_eq!((offset_of!(Api, version), offset_of!(Api, available), offset_of!(Api, ctx)), (4, 8, 0x10));
        assert_eq!((offset_of!(Api, phone_app_add), offset_of!(Api, phone_app_remove)), (0x90, 0x98));
        assert_eq!((offset_of!(Api, phone_is_open), offset_of!(Api, phone_app_poll)), (0x150, 0x180));
        assert_eq!(offset_of!(Api, picture_rgba), 0x250);
        assert_eq!((offset_of!(Api, phone_screen_state), offset_of!(Api, phone_overlay_set)), (0x278, 0x280));
        assert_eq!(size_of::<Api>(), 792);
        assert_eq!((offset_of!(PhoneState, home_active), offset_of!(PhoneState, focused_tile_id)), (4, 0x18));
        assert_eq!((offset_of!(PhoneState, home_change_generation), offset_of!(PhoneState, overlay_label)), (0x30, 0x40));
        assert_eq!(size_of::<PhoneState>(), 128);
    }

    #[test]
    fn a_table_without_what_we_use_is_refused() {
        let mut f = Fake::default();
        let good = table(&mut f);
        let ok = |change: fn(&mut Api)| { let mut a = good; change(&mut a); Vise::from_table(a).is_some() };
        assert!(ok(|_| {}));
        assert!(ok(|a| a.size = 0x288));       // up to our last entry
        assert!(ok(|a| a.size = 4000));        // a later VISE's, longer
        assert!(!ok(|a| a.size = 0x287));      // shorter: what lies past its size is not VISE's
        assert!(!ok(|a| a.size = 0));
        assert!(!ok(|a| a.version = 2));
        assert!(!ok(|a| a.available = 0));     // nothing of the game's was found
        assert!(!ok(|a| a.ctx = std::ptr::null_mut()));
        assert!(!ok(|a| a.phone_app_add = None));
        assert!(!ok(|a| a.phone_app_remove = None));
        assert!(!ok(|a| a.phone_is_open = None));
        assert!(!ok(|a| a.phone_app_poll = None));
        assert!(!ok(|a| a.picture_rgba = None));
        assert!(!ok(|a| a.phone_screen_state = None));
        assert!(!ok(|a| a.phone_overlay_set = None));
    }

    #[test]
    fn without_vise_there_is_no_table() { assert!(connect().is_none()); }

    #[test]
    fn the_picture_comes_first_and_is_made_once() {
        let mut f = Fake { add: 7, id: 5, ..Default::default() }; // UNAVAILABLE with a number: the phone is closed
        let p = &mut f as *mut Fake;
        let mut v = Vise::from_table(table(unsafe { &mut *p })).unwrap();
        assert!(!v.has_tile());
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Queued));
        assert!(v.has_tile());
        assert_eq!(calls(p), ["picture side-b-radio 256x256 262144 first 7", "add side-b-radio | Spotify Radio | 0x100c"]);
        unsafe { (*p).add = 0; }
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Added));
        assert_eq!(calls(p), ["add side-b-radio | Spotify Radio | 0x100c"]);
    }

    #[test]
    fn the_log_says_when_the_picture_is_made_and_a_refusal_once() {
        let mut f = Fake { id: 9, ..Default::default() };
        let p = &mut f as *mut Fake;
        let mut v = vise(p);
        for _ in 0..3 { v.add(NAME, LABEL, &icon_of(7)).unwrap(); } // made once
        let made = "phone: the tile's picture is made: 256 x 256, RGBA8, 1 mip, VISE's key 0x100c";
        assert_eq!(v.said, [made]);
        v.forget(); // VISE started again: a new one, with the same key
        v.add(NAME, LABEL, &icon_of(7)).unwrap();
        assert_eq!(v.said, [made, made]);
        // asked again every second: only another answer is news
        let mut v = vise(p);
        unsafe { (*p).rgba = vec![7, 7, 7, 3, 3]; }
        for _ in 0..5 { v.add(NAME, LABEL, &icon_of(7)).unwrap_err(); }
        v.add(NAME, LABEL, &icon_of(7)).unwrap();
        assert_eq!(v.said, ["phone: the tile's picture is not made, 256 x 256, RGBA8: 7 (unavailable)",
                            "phone: the tile's picture is not made, 256 x 256, RGBA8: 3 (not supported)", made]);
    }

    #[test]
    fn a_failed_add_says_why() {
        let mut f = Fake::default();
        let p = &mut f as *mut Fake;
        let mut v = Vise::from_table(table(unsafe { &mut *p })).unwrap();
        // no number: not queued (the phone's hooks are not in, or this is not the script thread)
        for (status, later) in [(7, true), (3, false), (5, false)] {
            unsafe { (*p).add = status; }
            let e = v.add(NAME, LABEL, &icon_of(7)).unwrap_err();
            assert_eq!((e, e.later()), (Status(status), later));
            assert!(!v.has_tile());
        }
        unsafe { (*p).add = 0; }
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Err(Status::INTERNAL)); // "OK" without a number
        calls(p);
        // the picture is refused: no tile is asked for
        let mut v = Vise::from_table(table(unsafe { &mut *p })).unwrap();
        unsafe { (*p).rgba = vec![3]; (*p).id = 5; }
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Err(Status(3)));
        assert_eq!(calls(p).len(), 1);
        // never handed on: a picture of another size, a text with a NUL
        assert_eq!(v.add(NAME, LABEL, &[0; 16]), Err(Status::INVALID_ARG));
        assert_eq!(v.add("a\0b", LABEL, &icon_of(7)), Err(Status::INVALID_ARG));
        assert_eq!(v.add(NAME, "a\0b", &icon_of(7)), Err(Status::INVALID_ARG));
        assert!(calls(p).is_empty());
    }

    /// After VISE's core started again the game still has the picture under the old name, and VISE refuses that name.
    #[test]
    fn a_picture_name_that_is_taken_gets_a_number() {
        let mut f = Fake { id: 5, rgba: vec![1, 1], ..Default::default() };
        let p = &mut f as *mut Fake;
        let mut v = Vise::from_table(table(unsafe { &mut *p })).unwrap();
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Added));
        let c = calls(p);
        assert!(c[0].starts_with("picture side-b-radio 256") && c[1].starts_with("picture side-b-radio-2 ")
                && c[2].starts_with("picture side-b-radio-3 "), "{c:?}");
        assert_eq!(c[3], "add side-b-radio | Spotify Radio | 0x100e");
        // every name taken: an end to it
        let mut v = Vise::from_table(table(unsafe { &mut *p })).unwrap();
        unsafe { (*p).rgba = vec![1; 100]; }
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Err(Status::INVALID_ARG));
        assert_eq!(calls(p).len(), PICTURE_NAMES);
    }

    #[test]
    fn a_launch_counts_once() {
        let mut f = Fake::default();
        let mut v = Vise::from_table(table(&mut f)).unwrap();
        assert!(!v.opened()); // no tile: nothing to ask for
        assert!(f.calls.is_empty());
        let mut f = Fake::default();
        let (mut v, p) = with_tile(&mut f);
        assert!(!v.opened());
        unsafe { (*p).launches = 1; }
        assert!(v.opened());
        assert!(!v.opened());
        unsafe { (*p).launches = 3; } // pressed again while the app was up: one opening, none left over
        assert!(v.opened());
        assert!(!v.opened());
        calls(p);
        unsafe { (*p).launches = 1_000_000; } // never an endless loop on the game's thread
        assert!(v.opened());
        assert!(calls(p).len() <= 10);
        unsafe { (*p).poll = 7; }
        assert!(!v.opened());
        assert!(v.has_tile()); // only not now
    }

    #[test]
    fn a_tile_vise_forgot_is_made_anew() {
        let mut f = Fake::default();
        let (mut v, p) = with_tile(&mut f);
        unsafe { (*p).poll = 6; }
        assert!(!v.opened());
        assert!(!v.has_tile());
        calls(p);
        unsafe { (*p).poll = 0; }
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Added));
        assert!(calls(p)[0].starts_with("picture ")); // its picture is gone with it
        // the counter went back: VISE started again, and our number may be another mod's by now
        unsafe { (*p).state = state(40, true, 0); }
        assert!(!v.opened());
        unsafe { (*p).state = state(41, true, 0); }
        assert!(!v.opened());
        assert!(v.has_tile());
        calls(p);
        unsafe { (*p).state = state(2, true, 0); (*p).launches = 1; }
        assert!(!v.opened());
        assert!(!v.has_tile());
        assert!(calls(p).is_empty()); // the other mod's launch is left alone
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Added));
        unsafe { (*p).launches = 1; }
        assert!(v.opened());
    }

    #[test]
    fn what_the_phone_shows() {
        let mut f = Fake::default();
        let (v, p) = with_tile(&mut f);
        assert!(!v.focused() && !v.phone_open());
        unsafe { (*p).open = true; (*p).state = state(1, true, 9); }
        assert!(v.focused() && v.phone_open());
        unsafe { (*p).state = state(1, true, 8); }
        assert!(!v.focused());
        unsafe { (*p).state = state(1, false, 9); } // closed: what it says about tiles is old
        assert!(!v.focused());
        let mut none = Fake { state: state(1, true, 0), ..Default::default() };
        assert!(!Vise::from_table(table(&mut none)).unwrap().focused()); // no tile, none focused: not the same
    }

    #[test]
    fn the_screen_is_claimed_under_our_number_and_let_go() {
        let mut f = Fake::default();
        let (mut v, p) = with_tile(&mut f);
        assert!(v.claim(true) && v.claim(false));
        assert_eq!(calls(p), ["overlay 9 1 Spotify Radio", "overlay 9 0 -"]);
        unsafe { (*p).overlay = 7; } // the phone is closed
        assert!(!v.claim(true));
        unsafe { (*p).overlay = 0; }
        calls(p);
        // not now: the tile is still ours to remove
        unsafe { (*p).remove = 7; }
        assert_eq!(v.remove(), Err(Status::UNAVAILABLE));
        assert!(v.has_tile());
        unsafe { (*p).remove = 0; }
        assert_eq!(v.remove(), Ok(()));
        assert!(!v.has_tile());
        assert_eq!(calls(p), ["overlay 9 0 -", "remove 9", "overlay 9 0 -", "remove 9"]);
        // nothing there: nothing asked (a release under number 0 would end any mod's claim)
        assert!(!v.claim(true) && !v.claim(false));
        assert_eq!(v.remove(), Ok(()));
        assert!(calls(p).is_empty());
        // the same picture serves the next tile
        assert_eq!(v.add(NAME, LABEL, &icon_of(7)), Ok(State::Added));
        assert_eq!(calls(p).len(), 1);
        unsafe { (*p).remove = 6; } // VISE forgot it before us
        assert_eq!(v.remove(), Ok(()));
        assert!(!v.has_tile());
    }

    /// VISE wants rows from the top, 4 bytes a pixel, red first, colour not multiplied by alpha; at most 512x512 on a tile.
    #[test]
    fn our_picture_fits_a_tile() {
        assert!(prepare());
        let px = icon().unwrap();
        let (w, h) = (crate::icon::W, crate::icon::H);
        assert!(w <= 512 && h <= 512);
        assert_eq!(px.len(), w as usize * h as usize * 4);
        let at = |x: usize, y: usize| { let i = (y * w as usize + x) * 4; [px[i], px[i + 1], px[i + 2], px[i + 3]] };
        let green = |p: [u8; 4]| p[1] > 180 && p[0] < 60 && p[2] < 130;
        assert!(green(at(128, 40)) && green(at(128, 3)) && green(at(3, 128)), "{:?}", at(128, 3)); // up to its edge
        assert!(at(128, 85)[1] < 60, "{:?}", at(128, 85)); // one of the waves
    }

    /// The game's own tiles are round, as large as the tile.
    #[test]
    fn every_players_tile_is_a_full_circle() {
        for p in [&crate::player::SPOTIFY, &crate::player::DEEZER] {
            let px = round(&crate::art::decode_icon(p.icon()).unwrap().unwrap(), p.disc);
            assert_eq!(px.len(), crate::icon::PIXELS);
            let mut smooth = 0;
            for (i, c) in px.chunks_exact(4).enumerate() {
                let (x, y) = ((i % crate::icon::W) as f32 - 127.5, (i / crate::icon::W) as f32 - 127.5);
                let r = x.hypot(y);
                if r > 129.0 { assert_eq!(c[3], 0, "{} {x} {y}", p.name); }
                if r < 126.5 { assert_eq!(c[3], 255, "{} {x} {y}", p.name); }
                smooth += usize::from((1..255).contains(&c[3]));
            }
            assert!(smooth > 300, "{}: {smooth}", p.name);
        }
    }

    #[test]
    fn names_vise_takes() {
        // docs/ui/phone.md: UTF-8 without control characters, up to 255 bytes; a claim's label up to 63
        assert_eq!(crate::phone_screen::app_name(), LABEL);
        for s in [NAME, LABEL] { assert!(!s.is_empty() && s.len() <= 63 && !s.chars().any(|c| c.is_control())); }
    }

    #[test]
    fn a_status_reads_as_text() {
        assert_eq!(Status(7).to_string(), "7 (unavailable)");
        assert_eq!(Status(3).to_string(), "3 (not supported)");
        assert_eq!(Status(99).to_string(), "99");
    }
}
