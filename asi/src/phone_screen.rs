//! What the phone app (`phone_app`, phone.rs) shows on the in-game phone: its name under the tile, and its screen with
//! the cover, the song, what is playing and what every button does. Only the drawing's parts are made here; whoever
//! shows them hands them to ViceHook's drawing calls one by one, in this order.
use crate::phone::Now;

/// One thing to draw, in fractions of the phone's screen (512 x 1024).
#[derive(Clone, PartialEq, Debug)]
pub enum Draw {
    Rect { x: f32, y: f32, w: f32, h: f32, rgba: u32 },
    Text { text: String, x: f32, y: f32, size: f32, rgba: u32, align: i32 },
    Poly { xy: Vec<[f32; 2]>, rgba: u32 },
    /// A box that fades from the top's colour to the bottom's; `r`: its round corners, a fraction of the screen's height.
    Fade { x: f32, y: f32, w: f32, h: f32, r: f32, from: u32, to: u32 },
    Cover { x: f32, y: f32, w: f32, h: f32 },
}

/// The app's name.
pub fn app_name() -> String { format!("{} Radio", crate::player::get().name) }
const MORE: char = '\u{2026}'; // the three dots
/// No line on the phone has room for more characters: a longer text is not measured further.
const LONGEST: usize = 200;

const BOTTOM: u32 = 0x0B0D11FF; // of the background, whatever the top's colour is
const RECORD: u32 = 0x07090CFF;
const GROOVE: u32 = 0x29313BFF;
const WHITE: u32 = 0xFFFFFFFF;
const GREY: u32 = 0xFFFFFFB4;
const KEY: u32 = 0xFFFFFF2E; // a button of the controller, not lit
const PANEL: u32 = 0xFFFFFF14;
const BODY: u32 = 0x050608FF; // the phone around the screen, and its edge
const RIM: u32 = 0x59616DFF;
/// The player's own colour, and the background's top while there is no cover.
fn colours() -> (u32, u32) { if crate::player::get().is_spotify() { (0x1ED760FF, 0x15402AFF) } else { (0xF2A65AFF, 0x46301DFF) } }

// of the d-pad, and the round button there
const UP: u8 = 1;
const RIGHT: u8 = 2;
const DOWN: u8 = 4;
const LEFT: u8 = 8;

/// How far the phone around it goes beyond the screen at most.
const MARGIN: f32 = 34.0;

/// The drawing in the screen's pixels.
const W: f32 = 512.0;
const H: f32 = 1024.0;
const MID: f32 = W / 2.0;
#[derive(Default)]
struct Page(Vec<Draw>);
impl Page {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: u32) { self.0.push(Draw::Rect { x: x / W, y: y / H, w: w / W, h: h / H, rgba }); }
    fn poly(&mut self, points: &[[f32; 2]], rgba: u32) { self.0.push(Draw::Poly { xy: points.iter().map(|p| [p[0] / W, p[1] / H]).collect(), rgba }); }
    /// `align`: 0 starts at x, 1 is centred on it, 2 ends there. Nothing for an empty text.
    fn text(&mut self, text: &str, x: f32, y: f32, size: f32, rgba: u32, align: i32) {
        if !text.is_empty() { self.0.push(Draw::Text { text: text.into(), x: x / W, y: y / H, size: size / H, rgba, align }); }
    }
    /// A box with round corners (a circle, if they are as wide as it is).
    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, rgba: u32) {
        const N: usize = 16; // to a corner: ViceHook takes 64 points at most
        let corners = [(x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r), (x + w - r, y + r)];
        let points: Vec<[f32; 2]> = (0..4 * N).map(|i| {
            let (c, a) = (corners[i / N], ((i / N) as f32 + (i % N) as f32 / (N - 1) as f32) * std::f32::consts::FRAC_PI_2);
            [c.0 + r * a.cos(), c.1 + r * a.sin()]
        }).collect();
        self.poly(&points, rgba);
    }
    fn circle(&mut self, x: f32, y: f32, r: f32, rgba: u32) { self.round(x - r, y - r, 2.0 * r, 2.0 * r, r, rgba); }

    /// The d-pad, with the arms meant (UP, RIGHT, ..) lit.
    fn pad(&mut self, x: f32, y: f32, lit: u8) {
        const A: f32 = 12.0; // an arm's side
        self.rect(x - A / 2.0, y - A / 2.0, A, A, KEY);
        for (which, dx, dy) in [(UP, 0.0, -A), (RIGHT, A, 0.0), (DOWN, 0.0, A), (LEFT, -A, 0.0)] {
            self.rect(x + dx - A / 2.0, y + dy - A / 2.0, A, A, if lit & which != 0 { WHITE } else { KEY });
        }
    }
    /// One of the controller's round buttons: the Xbox pad's letter, or PlayStation's cross (for A) or circle (for B).
    fn button(&mut self, x: f32, y: f32, letter: &str, sony: bool) {
        self.circle(x, y, 20.0, KEY);
        if !sony {
            self.line(letter, x, y, 27.0, WHITE, 1);
        } else if letter == "A" {
            for s in [-1.0, 1.0] { self.poly(&[[x - 10.0, y - s * 7.5], [x - 7.5, y - s * 10.0], [x + 10.0, y + s * 7.5], [x + 7.5, y + s * 10.0]], WHITE); }
        } else {
            self.circle(x, y, 10.0, WHITE);
            self.circle(x, y, 6.5, 0x30343AFF);
        }
    }
    /// A text whose capitals have their middle at y (Segoe UI's letters stand 1.079 of the size below the line's top, and
    /// are 0.7 high).
    fn line(&mut self, text: &str, x: f32, y: f32, size: f32, rgba: u32, align: i32) { self.text(text, x, y - 0.729 * size, size, rgba, align); }

    /// Previous, play or pause, next, and under each the button for it.
    fn controls(&mut self, y: f32, playing: bool, sony: bool) {
        for (side, arm) in [(-1.0, LEFT), (1.0, RIGHT)] {
            let x = MID + side * 132.0;
            self.poly(&[[x - side * 19.0, y - 22.0], [x - side * 19.0, y + 22.0], [x + side * 14.0, y]], WHITE);
            self.rect(x + side * 17.0 - 3.5, y - 22.0, 7.0, 44.0, WHITE);
            self.pad(x, y + 82.0, arm);
        }
        self.circle(MID, y, 46.0, WHITE);
        if playing {
            for x in [MID - 18.0, MID + 6.0] { self.rect(x, y - 19.0, 12.0, 38.0, BOTTOM); }
        } else {
            self.poly(&[[MID - 13.0, y - 21.0], [MID - 13.0, y + 21.0], [MID + 22.0, y]], BOTTOM);
        }
        self.button(MID, y + 82.0, "A", sony);
    }

    fn record(&mut self, y: f32, label: u32) {
        for (r, rgba) in [(172.0, GROOVE), (170.0, RECORD), (142.0, GROOVE), (139.5, RECORD), (114.0, GROOVE), (111.5, RECORD),
                          (86.0, GROOVE), (83.5, RECORD), (58.0, label), (9.0, RECORD)] {
            self.circle(MID, y, r, rgba);
        }
    }

    /// The phone around the screen: where the picture lies over the game (Look::card) there is no other. Within MARGIN.
    fn phone(&mut self) {
        for (m, rgba) in [(MARGIN, 0x00000014), (28.0, 0x00000024), (22.0, 0x00000038)] { self.round(-m, -m, W + 2.0 * m, H + 2.0 * m, 48.0 + m, rgba); }
        for (y, h) in [(236.0, 62.0), (330.0, 104.0)] { self.round(W + 10.0, y, 9.0, h, 4.0, RIM); } // the keys on its side
        self.round(-16.0, -16.0, W + 32.0, H + 32.0, 64.0, RIM);
        self.round(-13.5, -13.5, W + 27.0, H + 27.0, 61.5, BODY);
    }
}

/// The app's name under its tile while the tile has focus: in the place and colour of the game's own names there
/// (ViceHook's phone app example has them).
pub fn name() -> Vec<Draw> {
    let mut p = Page::default();
    let w = estimate(&app_name(), 33.0 / H) * W + 40.0;
    p.round((W - w) / 2.0, 866.0, w, 60.0, 12.0, 0x2A5CAADC);
    p.text(&app_name(), MID, 873.0, 33.0, 0xFFFFFFFF, 1);
    p.0
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Look {
    pub cover: Option<u32>, // there is one to draw, and its colour (tint)
    pub sony: bool,         // PlayStation button names
    pub card: bool,         // it lies over the game and not on the phone's glass: it draws a phone around itself
}
/// A cover's own colour, dark enough for white text on it: the average of its pixels, the colourful ones first.
pub fn tint(rgba: &[u8]) -> u32 {
    let (mut sum, mut all) = ([0.0f32; 3], 0.0);
    for p in rgba.chunks_exact(4).step_by(7) {
        let (max, min) = (p[0].max(p[1]).max(p[2]) as f32, p[0].min(p[1]).min(p[2]) as f32);
        let weight = 0.02 + (max - min) / 255.0;
        for (s, c) in sum.iter_mut().zip(p) { *s += weight * *c as f32; }
        all += weight;
    }
    if all > 0.0 { sum = sum.map(|c| c / all); }
    let max = sum.iter().fold(0.0f32, |a, c| a.max(*c));
    if max < 28.0 { return 0x1C2027FF; } // black: a dark grey
    let [r, g, b] = sum.map(|c| (c * (112.0 / max).min(1.0)) as u32);
    r << 24 | g << 16 | b << 8 | 0xFF
}

/// The app's screen; `width(text, size)`: the text's width as a fraction of the screen's width.
///
/// The text is large because VISE's ViceHook lays the screen over the game, 336 x 672 pixels of a window of 1920 x 1080
/// (vicehook.rs place).
pub fn screen(now: &Now, look: &Look, width: &dyn Fn(&str, f32) -> f32) -> Vec<Draw> {
    let title = clean(&now.title);
    let song = now.spotify && !title.is_empty();
    let fits = |size: f32, room: f32| move |t: &str| measure(t, size / H, width) * W <= room;
    let (own, top) = colours();
    const EDGE: f32 = 44.0; // the texts' and the cover's distance to the sides
    const SIDE: f32 = W - 2.0 * EDGE;

    let mut p = Page::default();
    if look.card { p.phone(); }
    let cover = look.cover.filter(|_| song);
    p.0.push(Draw::Fade { x: 0.0, y: 0.0, w: 1.0, h: 1.0, r: if look.card { 48.0 / H } else { 0.0 }, from: cover.unwrap_or(top), to: BOTTOM });
    if look.card { p.circle(MID, 28.0, 8.0, BODY); } // its camera
    p.line(&app_name(), MID, 72.0, 28.0, GREY, 1);

    // the cover, or a record
    let y = 112.0;
    if cover.is_some() {
        p.0.push(Draw::Cover { x: EDGE / W, y: y / H, w: SIDE / W, h: SIDE / H });
    } else {
        if song { p.round(EDGE, y, SIDE, SIDE, 20.0, PANEL); }
        p.record(if now.spotify { y + SIDE / 2.0 } else { 390.0 }, own);
    }

    // the song, or why there is none
    if song {
        let (lines, below) = (two_lines(&title, &fits(40.0, SIDE)), fit(&clean(&now.artists), &fits(30.0, SIDE)));
        let mut at = if lines.len() > 1 { 550.0 } else { 576.0 };
        for l in &lines {
            p.text(l, EDGE, at, 40.0, WHITE, 0);
            at += 54.0;
        }
        p.text(&below, EDGE, at + 2.0, 30.0, GREY, 0);
    } else if now.spotify {
        p.text("Nothing playing", MID, 584.0, 42.0, WHITE, 1);
    } else {
        p.text(&format!("{} is not running", crate::player::get().name), MID, 612.0, 42.0, WHITE, 1);
        p.text("Start it on this PC", MID, 674.0, 30.0, GREY, 1);
    }
    if now.spotify { p.controls(768.0, now.playing, look.sony); }

    // the volume and the way back
    let y = 948.0;
    if let Some(v) = &now.volume {
        let v = clean(v);
        p.pad(EDGE + 18.0, y, UP | DOWN);
        let x = EDGE + 54.0; // a loudspeaker
        p.rect(x, y - 6.0, 8.0, 12.0, own);
        p.poly(&[[x + 8.0, y - 6.0], [x + 20.0, y - 15.0], [x + 20.0, y + 15.0], [x + 8.0, y + 6.0]], own);
        p.line(&fit(v.strip_prefix("Volume ").unwrap_or(&v), &fits(27.0, 216.0)), x + 30.0, y, 27.0, WHITE, 0);
    }
    p.line("Back", W - EDGE, y, 28.0, GREY, 2);
    p.button(W - EDGE - 94.0, y, "B", look.sony);
    p.0
}

/// A text as one line: control characters and line breaks are spaces, and there is one space at a time.
fn clean(text: &str) -> String {
    text.replace(char::is_control, " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ViceHook's measure, or ours where it has none (it says 0 until it has found the game's window).
fn measure(text: &str, size: f32, width: &dyn Fn(&str, f32) -> f32) -> f32 {
    let w = width(text, size);
    if w.is_finite() && w > 0.0 { w } else { estimate(text, size) }
}

/// About how wide Segoe UI SemiBold and the fonts Windows takes for other scripts draw it; rather too wide than too narrow.
fn estimate(text: &str, size: f32) -> f32 {
    let em = |c: char| match c {
        ' ' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | 'i' | 'j' | 'l' | 'I' => 0.3,
        'f' | 'r' | 't' | '(' | ')' | '-' | '/' => 0.42,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.97,
        'A'..='Z' => 0.76,
        'a' | 'c' | 'e' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 0.55,
        '\0'..='\u{10FF}' => 0.61,
        '\u{1100}'..='\u{FFFF}' => 1.0,
        _ => 1.4, // emoji
    };
    text.chars().map(em).sum::<f32>() * size * H / W
}

/// The places a text may be cut at (and its end): not inside what shows as one character, as an accent and its letter,
/// an emoji of several parts or a flag. The first LONGEST of them.
fn cuts(text: &str) -> Vec<usize> {
    let flag = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c); // two of these letters make one
    let adds = |c: char| matches!(c, '\u{300}'..='\u{36F}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5C7}' | '\u{610}'..='\u{61A}'
        | '\u{64B}'..='\u{65F}' | '\u{670}' | '\u{6D6}'..='\u{6ED}' | '\u{900}'..='\u{903}' | '\u{93A}'..='\u{94F}' | '\u{E31}'
        | '\u{E34}'..='\u{E3A}' | '\u{E47}'..='\u{E4E}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{200D}'
        | '\u{20D0}'..='\u{20FF}' | '\u{3099}' | '\u{309A}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}'
        | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}' | '\u{E0100}'..='\u{E01EF}');
    let (mut before, mut flags) = (None, 0);
    let mut out = Vec::new();
    for (i, c) in text.char_indices() {
        let half = flag(c) && flags % 2 == 1;
        if before.is_some_and(|b| b != '\u{200D}') && !adds(c) && !half { out.push(i); }
        if out.len() == LONGEST { return out; }
        flags = if flag(c) { flags + 1 } else { 0 };
        before = Some(c);
    }
    out.push(text.len());
    out
}

/// The most of 0..=n for which `fits` holds (0 always counts as fitting).
fn most(n: usize, fits: &dyn Fn(usize) -> bool) -> usize {
    let (mut yes, mut no) = (0, n + 1);
    while no - yes > 1 {
        let mid = (yes + no) / 2;
        if fits(mid) { yes = mid } else { no = mid }
    }
    yes
}

/// The text, or as much of its start as fits, with "..." for the rest.
fn fit(text: &str, fits: &dyn Fn(&str) -> bool) -> String {
    if fits(text) { return text.into(); }
    let at = cuts(text);
    let part = |n: usize| format!("{}{MORE}", if n == 0 { "" } else { text[..at[n - 1]].trim_end_matches([' ', ',']) });
    part(most(at.len(), &|n| fits(&part(n))))
}

/// The text on one or two lines, broken between two words if that leaves no short first line.
fn two_lines(text: &str, fits: &dyn Fn(&str) -> bool) -> Vec<String> {
    if fits(text) { return vec![text.into()]; }
    let at = cuts(text);
    let n = most(at.len(), &|n| fits(text[..at[n - 1]].trim_end()));
    if n == 0 { return vec![fit(text, fits)]; }
    let mut cut = at[n - 1];
    if !text[cut..].starts_with(' ') {
        if let Some(space) = text[..cut].rfind(' ').filter(|s| s * 2 >= cut) { cut = space; }
    }
    let rest = text[cut..].trim_start();
    if rest.is_empty() { return vec![fit(text, fits)]; }
    vec![text[..cut].trim_end().into(), fit(rest, fits)]
}

/// The cover for ViceHook: RGBA8 to premultiplied 0xAARRGGBB pixels, with round corners.
pub fn cover_pixels(rgba: &[u8]) -> Vec<u32> {
    let side = crate::icon::W;
    let picture = rgba.len() == crate::icon::PIXELS;
    const R: f32 = 12.0;
    // how much of the pixel is inside: only near a corner less than all
    let inside = |i: usize| {
        let to_edge = |v: usize| R - (v.min(side - 1 - v) as f32 + 0.5);
        let (x, y) = (to_edge(i % side), to_edge(i / side));
        if !picture || x <= 0.0 || y <= 0.0 { 1.0 } else { (R + 0.5 - x.hypot(y)).clamp(0.0, 1.0) }
    };
    rgba.chunks_exact(4).enumerate().map(|(i, p)| {
        let a = (p[3] as f32 * inside(i)).round() as u32;
        let c = |v: u8| (v as u32 * a + 127) / 255;
        a << 24 | c(p[0]) << 16 | c(p[1]) << 8 | c(p[2])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::Now;

    const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"; // one character on screen
    const FLAG: &str = "\u{1F1E9}\u{1F1EA}";
    const ACCENT: &str = "e\u{301}";

    fn now(title: &str) -> Now {
        Now { spotify: true, title: title.into(), artists: "Don Toliver".into(), playing: true, volume: Some("Volume +4 dB".into()) }
    }
    const PLAIN: Look = Look { cover: Some(0x402030FF), sony: false, card: false };
    fn show(now: &Now) -> Vec<Draw> { screen(now, &PLAIN, &estimate) }
    fn texts(d: &[Draw]) -> Vec<&str> { d.iter().filter_map(|d| if let Draw::Text { text, .. } = d { Some(text.as_str()) } else { None }).collect() }
    fn says(d: &[Draw], what: &str) -> bool { texts(d).iter().any(|t| t.contains(what)) }
    /// left, top, right, bottom; a text's line is 1.33 of its size high
    fn area(d: &Draw) -> [f32; 4] {
        match d {
            Draw::Rect { x, y, w, h, .. } | Draw::Fade { x, y, w, h, .. } | Draw::Cover { x, y, w, h } => [*x, *y, x + w, y + h],
            Draw::Text { text, x, y, size, align, .. } => {
                let w = estimate(text, *size);
                let l = x - w * *align as f32 / 2.0;
                [l, *y, l + w, y + size * 1.33]
            }
            Draw::Poly { xy, .. } => xy.iter().fold([2.0, 2.0, -1.0, -1.0], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].max(p[0]), a[3].max(p[1])]),
        }
    }
    fn meet(a: [f32; 4], b: [f32; 4]) -> bool { a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] }
    fn inside(a: [f32; 4], b: [f32; 4]) -> bool { a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3] }

    /// On the screen, readable, drawable by ViceHook, and no text over anything but a box around it.
    fn check(all: &[Draw], what: &str) {
        assert!(!all.is_empty(), "{what}: nothing drawn");
        for (i, d) in all.iter().enumerate() {
            let a = area(d);
            assert!(inside(a, [0.0, 0.0, 1.0, 1.0]), "{what}: off the screen: {d:?}");
            if let Draw::Poly { xy, .. } = d { assert!((3..=64).contains(&xy.len()) && a[2] > a[0] && a[3] > a[1], "{what}: {d:?}"); }
            let Draw::Text { text, size, .. } = d else { continue };
            assert!(*size >= 0.026 && !text.is_empty() && !text.contains(char::is_control), "{what}: {d:?}");
            for (j, o) in all.iter().enumerate().filter(|(j, _)| *j != i) {
                let b = area(o);
                let around = matches!(o, Draw::Rect { .. } | Draw::Poly { .. } | Draw::Fade { .. }) && j < i && inside(a, b);
                assert!(!meet(a, b) || around, "{what}: {d:?} over {o:?}");
            }
        }
    }

    #[test]
    fn everything_stays_on_the_screen_and_apart() {
        let titles = ["".to_string(), "No Idea".into(), "\n\t\0".into(), "a b ".repeat(2000), "Donaudampfschifffahrt".repeat(9),
                      "\u{6771}\u{4EAC}\u{4E8B}\u{5909}".repeat(12), "\u{645}\u{631}\u{62D}\u{628}\u{627} ".repeat(20), FAMILY.repeat(40),
                      FLAG.repeat(40), ACCENT.repeat(80), "W".repeat(300), "\u{301}\u{200D}\u{FE0F}".repeat(50)];
        let widths: [(&str, &dyn Fn(&str, f32) -> f32); 6] = [("real", &estimate), ("0", &|_, _| 0.0), ("NaN", &|_, _| f32::NAN),
            ("infinite", &|_, _| f32::INFINITY), ("below 0", &|_, _| -1.0), ("huge", &|_, _| 1e30)];
        for t in &titles {
            for (w, width) in widths {
                for bits in 0..32 {
                    let on = |b: i32| bits >> b & 1 == 1;
                    let n = Now { spotify: on(0), title: t.clone(), artists: if on(1) { t.clone() } else { "Don Toliver".into() }, playing: on(2),
                                  volume: on(3).then(|| if on(1) { t.clone() } else { "Volume -12.5 dB (max)".into() }) };
                    check(&screen(&n, &Look { cover: on(4).then_some(0x112233FF), sony: on(2), card: false }, width), &format!("{:.12} width {w} {bits:05b}", t));
                }
            }
        }
        check(&name(), "name");
    }

    #[test]
    fn a_long_title_takes_two_lines_and_says_that_it_goes_on() {
        let d = show(&now("No Idea"));
        assert!(texts(&d).contains(&"No Idea") && texts(&d).contains(&"Don Toliver"));
        // two lines are enough: broken between words, nothing lost
        let d = show(&now("Private Landing (feat. Justin Bieber)"));
        let i = texts(&d).iter().position(|t| t.starts_with("Private")).unwrap();
        assert_eq!(texts(&d)[i..i + 2].join(" "), "Private Landing (feat. Justin Bieber)");
        let long = "Several Species of Small Furry Animals Gathered Together in a Cave and Grooving with a Pict";
        let d = show(&Now { artists: "Many Artists, ".repeat(9), ..now(long) });
        let i = texts(&d).iter().position(|t| t.starts_with("Several")).unwrap();
        let (two, artists) = (texts(&d)[i..i + 2].join(" "), texts(&d)[i + 2]);
        assert!(two.ends_with('\u{2026}') && long.starts_with(two.trim_end_matches('\u{2026}')), "{two}");
        assert!(artists.starts_with("Many Artists") && artists.ends_with('\u{2026}'), "{artists}");
        // no comma left before the dots
        for n in 1..30 {
            let d = show(&Now { artists: format!("{}, ", "a".repeat(n)).repeat(40), ..now("No Idea") });
            assert!(says(&d, "a\u{2026}") && !says(&d, ",\u{2026}"), "{:?}", texts(&d));
        }
    }

    #[test]
    fn a_character_is_never_cut() {
        for c in [FAMILY, FLAG, ACCENT, "\u{1F44D}\u{1F3FD}", "\u{2764}\u{FE0F}", "\u{E01}\u{E34}", "\u{304B}\u{3099}"] {
            let d = show(&now(&c.repeat(60)));
            let mut lines = 0;
            for t in texts(&d).iter().filter(|t| t.contains(c)) {
                let kept = t.trim_end_matches('\u{2026}');
                assert_eq!(kept, c.repeat(kept.len() / c.len()), "{c}");
                lines += 1;
            }
            assert_eq!(lines, 2, "{c}");
        }
    }

    #[test]
    fn every_button_is_named_and_only_those_that_do_something() {
        let d = show(&now("No Idea"));
        for t in ["A", "B", "Back", "+4 dB"] { assert!(texts(&d).contains(&t), "{t}: {:?}", texts(&d)); }
        // on foot there is no volume of ours
        assert!(!says(&show(&Now { volume: None, ..now("No Idea") }), "dB"));
        let d = screen(&now("No Idea"), &Look { sony: true, ..PLAIN }, &estimate);
        assert!(says(&d, "Back") && !texts(&d).contains(&"A") && !texts(&d).contains(&"B"));
    }

    #[test]
    fn the_volume_is_never_cut() {
        for v in ["+10 dB (max)", "-12.5 dB (min)", "0 dB"] {
            assert!(texts(&show(&Now { volume: Some(format!("Volume {v}")), ..now("No Idea") })).contains(&v), "{v}");
        }
    }

    #[test]
    fn over_the_game_it_draws_a_phone_around_itself() {
        let glass = show(&now("No Idea"));
        assert_eq!(area(&glass[0]), [0.0, 0.0, 1.0, 1.0]); // on the phone's own picture: all of it, up to the corners
        assert!(matches!(glass[0], Draw::Fade { r: 0.0, .. }));
        let card = screen(&now("No Idea"), &Look { card: true, ..PLAIN }, &estimate);
        assert_eq!(texts(&card), texts(&glass));
        let around: Vec<[f32; 4]> = card.iter().map(area).filter(|a| !inside(*a, [0.0, 0.0, 1.0, 1.0])).collect();
        let edge = [-MARGIN / W, -MARGIN / H, 1.0 + MARGIN / W, 1.0 + MARGIN / H];
        assert!(!around.is_empty() && around.iter().all(|a| inside(*a, edge)), "{around:?}");
        // no square corner anywhere: whatever covers one is round there
        for d in &card {
            let a = area(d);
            if a[0] > 0.01 || a[1] > 0.01 || a[2] < 0.99 { continue; }
            assert!(matches!(d, Draw::Poly { xy, .. } if xy.len() > 8) || matches!(d, Draw::Fade { r, .. } if *r > 0.03), "{d:?}");
        }
    }

    #[test]
    fn what_is_round_is_round() {
        for now in [Now::default(), now("No Idea")] {
            for d in screen(&now, &Look::default(), &estimate).iter().filter(|d| matches!(d, Draw::Poly { xy, .. } if xy.len() > 8)) {
                let a = area(d);
                assert!(((a[2] - a[0]) * W - (a[3] - a[1]) * H).abs() < 0.1, "{a:?}");
            }
        }
    }

    #[test]
    fn a_covers_colour_is_behind_the_song_and_the_text_stays_readable() {
        let plain = |c: [u8; 3]| tint(&[c[0], c[1], c[2], 255].repeat(256 * 256));
        let parts = |c: u32| [c >> 24, c >> 16 & 255, c >> 8 & 255];
        let light = |c: u32| parts(c).iter().zip([0.2126, 0.7152, 0.0722]).map(|(v, k)| {
            let v = *v as f64 / 255.0;
            k * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        }).sum::<f64>();
        for c in [[255, 255, 255], [0, 0, 0], [255, 0, 0], [0, 255, 0], [255, 255, 0], [30, 215, 96], [128, 128, 128], [3, 0, 9]] {
            let t = plain(c);
            assert_eq!(t & 255, 255, "{c:?}");
            assert!(1.05 / (light(t) + 0.05) >= 4.5, "{c:?} {t:08X}"); // WCAG's contrast to white
            assert!(parts(t).iter().max().unwrap() >= &0x18, "{c:?} {t:08X}"); // not simply black
        }
        let [r, g, b] = parts(plain([255, 0, 0]));
        assert!(r > 2 * g && r > 2 * b);
        // a little colour in much grey is the cover's colour
        let mut px = [90u8, 90, 90, 255].repeat(256 * 256);
        for p in px.chunks_exact_mut(4).step_by(5) { p.copy_from_slice(&[20, 40, 230, 255]); }
        let [r, _, b] = parts(tint(&px));
        assert!(b * 2 > r * 3, "{r} {b}");
        tint(&[]);
        tint(&[1, 2]);
        let top = |cover| match &screen(&now("No Idea"), &Look { cover, ..PLAIN }, &estimate)[0] { Draw::Fade { from, .. } => *from, d => panic!("{d:?}") };
        assert_eq!(top(Some(0x402030FF)), 0x402030FF);
        assert_ne!(top(None), 0x402030FF);
    }

    /// The parts drawn on the round button in the middle: 0 = none there.
    fn on_button(d: &[Draw]) -> (usize, usize) {
        let Some(round) = d.iter().position(|d| matches!(d, Draw::Poly { xy, .. } if xy.len() > 8) && area(d)[1] > 0.6 && area(d)[3] - area(d)[1] > 0.05)
            else { return (0, 0) };
        let b = area(&d[round]);
        let on: Vec<&Draw> = d[round + 1..].iter().filter(|d| inside(area(d), b)).collect();
        (on.iter().filter(|d| matches!(d, Draw::Rect { .. })).count(), on.iter().filter(|d| matches!(d, Draw::Poly { .. })).count())
    }

    #[test]
    fn the_button_shows_pause_while_playing_and_play_while_not() {
        assert_eq!(on_button(&show(&now("No Idea"))), (2, 0)); // two bars
        assert_eq!(on_button(&show(&Now { playing: false, ..now("No Idea") })), (0, 1)); // a triangle
    }

    #[test]
    fn it_says_when_there_is_nothing_to_show() {
        let d = show(&Now { spotify: false, volume: None, ..now("No Idea") });
        assert!(says(&d, "Spotify is not running") && says(&d, "Back"));
        assert!(!says(&d, "No Idea") && !says(&d, "Don Toliver") && !texts(&d).contains(&"A"));
        assert!(!d.iter().any(|d| matches!(d, Draw::Cover { .. })) && on_button(&d) == (0, 0));
        // the station can be on without Spotify: its volume still changes
        assert!(says(&show(&Now { spotify: false, ..now("") }), "+4 dB"));
        for title in ["", " \r\n\u{1}"] {
            let d = show(&Now { playing: false, ..now(title) });
            assert!(says(&d, "Nothing playing") && !says(&d, "Don Toliver") && texts(&d).contains(&"A") && on_button(&d) == (0, 1));
        }
    }

    #[test]
    fn the_cover_is_square_and_only_there_when_there_is_one() {
        let d = show(&now("No Idea"));
        let covers: Vec<[f32; 4]> = d.iter().filter(|d| matches!(d, Draw::Cover { .. })).map(area).collect();
        assert_eq!(covers.len(), 1);
        let c = covers[0];
        assert!(((c[2] - c[0]) * 512.0 - (c[3] - c[1]) * 1024.0).abs() < 0.01);
        assert!(c[2] - c[0] > 0.6);
        assert!(!screen(&now("No Idea"), &Look::default(), &estimate).iter().any(|d| matches!(d, Draw::Cover { .. })));
    }

    #[test]
    fn the_cover_keeps_its_colours() {
        let px = cover_pixels(&[255, 0, 0, 255, 0, 0, 255, 255, 1, 2, 3, 255, 255, 100, 0, 128, 9, 9, 9, 0, 7, 7]);
        assert_eq!(px, [0xFFFF0000, 0xFF0000FF, 0xFF010203, 0x80803200, 0]);
        assert_eq!(cover_pixels(&vec![255; 256 * 256 * 4]).len(), 256 * 256);
        assert!(cover_pixels(&[]).is_empty());
    }

    #[test]
    fn the_covers_corners_are_round() {
        let px = cover_pixels(&vec![255; 256 * 256 * 4]);
        let alpha = |x: usize, y: usize| px[y * 256 + x] >> 24;
        for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 255)] { assert_eq!(alpha(x, y), 0, "{x} {y}"); }
        for (x, y) in [(128, 0), (0, 128), (255, 128), (128, 255), (128, 128), (20, 20)] { assert_eq!(px[y * 256 + x], 0xFFFFFFFF, "{x} {y}"); }
        assert!(px.iter().any(|p| (1..255).contains(&(p >> 24)))); // smooth
        assert!(px.iter().all(|p| p >> 24 == p >> 16 & 255 && p >> 24 == p & 255)); // still multiplied by it
    }

    #[test]
    fn the_name_is_under_the_tile_and_the_rest_stays_clear() {
        let d = name();
        assert_eq!(texts(&d), ["Spotify Radio"]);
        for a in d.iter().map(area) { assert!(a[1] > 0.84 && a[3] < 0.91 && (a[0] + a[2] - 1.0).abs() < 0.01, "{a:?}"); }
    }
}

/// The screens side by side as a picture to judge them by (the cover as a plain square, the text in Windows' fonts), on
/// the phone's own 512 x 1024 and below as large as VISE shows them in a window of 1920 x 1080:
/// PHONE_PREVIEW=<file.svg> cargo test --lib phone_screen::preview -- --ignored --nocapture
#[cfg(test)]
mod preview {
    use super::*;
    use std::fmt::Write as _;

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: isize) -> isize;
        fn CreateFontW(h: i32, w: i32, esc: i32, turn: i32, weight: i32, italic: u32, under: u32, strike: u32, set: u32, out: u32,
                       clip: u32, quality: u32, pitch: u32, face: *const u16) -> isize;
        fn SelectObject(dc: isize, what: isize) -> isize;
        fn GetTextExtentPoint32W(dc: isize, text: *const u16, len: i32, size: *mut [i32; 2]) -> i32;
    }
    /// A text's width as Windows draws it, measured large (a fraction of the width of a screen of w x h).
    fn width(text: &str, size: f32, (w, h): (f32, f32)) -> f32 {
        thread_local!(static DC: isize = unsafe {
            let dc = CreateCompatibleDC(0);
            let face: Vec<u16> = "Segoe UI Semibold\0".encode_utf16().collect();
            SelectObject(dc, CreateFontW(-1000, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr()));
            dc
        });
        let (t, mut wh): (Vec<u16>, _) = (text.encode_utf16().collect(), [0; 2]);
        DC.with(|dc| unsafe { GetTextExtentPoint32W(*dc, t.as_ptr(), t.len() as i32, &mut wh) });
        wh[0] as f32 / 1000.0 * size * h / w
    }

    fn svg(out: &mut String, d: &Draw, (sw, sh): (f32, f32)) {
        let fill = |c: u32| format!("fill=\"#{:06x}\" fill-opacity=\"{:.3}\"", c >> 8, (c & 255) as f32 / 255.0);
        let _ = match d {
            Draw::Rect { x, y, w, h, rgba } => writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" {}/>", x * sw, y * sh, w * sw, h * sh, fill(*rgba)),
            Draw::Cover { x, y, w, h } => writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#6d5a8c\"/>", x * sw, y * sh, w * sw, h * sh),
            Draw::Fade { x, y, w, h, r, from, to } => {
                let id = out.len();
                let stop = |c: &u32| format!("stop-color=\"#{:06x}\" stop-opacity=\"{:.3}\"", c >> 8, (c & 255) as f32 / 255.0);
                let _ = writeln!(out, "<linearGradient id=\"g{id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" {}/><stop offset=\"1\" {}/></linearGradient>", stop(from), stop(to));
                writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"url(#g{id})\"/>", x * sw, y * sh, w * sw, h * sh, r * sh)
            }
            Draw::Poly { xy, rgba } => {
                let points: Vec<String> = xy.iter().map(|p| format!("{},{}", p[0] * sw, p[1] * sh)).collect();
                writeln!(out, "<polygon points=\"{}\" {}/>", points.join(" "), fill(*rgba))
            }
            Draw::Text { text, x, y, size, rgba, align } => {
                let text = text.replace('&', "&amp;").replace('<', "&lt;");
                // y is the top of the line: Segoe UI's letters stand 1.079 of the size below it
                writeln!(out, "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"{}\" {}>{text}</text>", x * sw, (y + size * 1.079) * sh, size * sh,
                         ["start", "middle", "end"][*align as usize], fill(*rgba))
            }
        };
    }

    #[test]
    #[ignore]
    fn preview() {
        let Ok(path) = std::env::var("PHONE_PREVIEW") else { println!("PHONE_PREVIEW is not set"); return };
        let now = |title: &str, artists: &str, playing, volume: Option<&str>| Now {
            spotify: true, title: title.into(), artists: artists.into(), playing, volume: volume.map(Into::into) };
        let long = "Several Species of Small Furry Animals Gathered Together in a Cave and Grooving with a Pict";
        let shown = [
            (now("No Idea", "Don Toliver", true, Some("Volume +4 dB")), true, false),
            (now("Private Landing (feat. Justin Bieber & Future)", "Don Toliver, Justin Bieber, Future", false, None), false, false),
            (now(long, "Pink Floyd, Roger Waters, David Gilmour, Richard Wright", true, Some("Volume +10 dB (max)")), true, true),
            (now("\u{591C}\u{306B}\u{99C6}\u{3051}\u{308B} \u{1F30A} \u{645}\u{631}\u{62D}\u{628}\u{627}", "YOASOBI", true, None), true, true),
            (Now::default(), false, false),
            (now("", "", false, None), false, false),
        ];
        let mut out = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4340\" height=\"1880\" font-family=\"Segoe UI\" font-weight=\"600\">\n\
                                    <rect width=\"100%\" height=\"100%\" fill=\"#8a7f73\"/>\n");
        for (at, y) in [((W, H), 48.0), ((336.0, 672.0), 1150.0)] {
            for i in 0..=shown.len() {
                let _ = writeln!(out, "<svg x=\"{}\" y=\"{y}\" width=\"{}\" height=\"{}\" overflow=\"visible\">", 48 + 616 * i, at.0, at.1);
                let all = match shown.get(i) {
                    Some((now, cover, sony)) => screen(now, &Look { cover: cover.then(|| tint(&[109, 90, 140, 255].repeat(256))), sony: *sony, card: true }, &|t, size| width(t, size, at)),
                    None => { // our tile, and the name (the original's ViceHook) under tiles about as the phone has them
                        assert!(crate::vise::prepare());
                        let (tile, side) = (crate::vise::icon().unwrap(), at.0 / 3.0);
                        for (i, p) in tile.chunks_exact(4).enumerate().filter(|(i, p)| i % 2 == 0 && i / 256 % 2 == 0 && p[3] > 0) {
                            let (x, y, dot) = ((i % 256) as f32 / 256.0 * side, (i / 256) as f32 / 256.0 * side, side / 126.0);
                            let _ = writeln!(out, "<rect x=\"{x}\" y=\"{}\" width=\"{dot}\" height=\"{dot}\" fill=\"rgb({},{},{})\" fill-opacity=\"{}\"/>",
                                             y + at.1 * 0.66, p[0], p[1], p[2], p[3] as f32 / 255.0);
                        }
                        for k in 0..12 { svg(&mut out, &Draw::Rect { x: 0.125 + (k % 4) as f32 * 0.2, y: 0.13 + (k / 4) as f32 * 0.172, w: 0.15, h: 0.075, rgba: 0x99BBBBFF }, at); }
                        name()
                    }
                };
                for d in &all {
                    svg(&mut out, d, at);
                    if let (Draw::Text { text, size, .. }, true) = (d, at.0 == W) { // our own estimate is never far too narrow
                        let (real, ours) = (width(text, *size, at), estimate(text, *size));
                        println!("{real:.3} {ours:.3} {text}");
                        assert!(ours > real * 0.97, "{text}");
                    }
                }
                out.push_str("</svg>\n");
            }
        }
        out.push_str("</svg>\n");
        std::fs::write(path, out).unwrap();
    }
}
