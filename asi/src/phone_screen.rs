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
    Cover { x: f32, y: f32, w: f32, h: f32 },
}

/// The app's name.
pub fn app_name() -> String { format!("{} Radio", crate::player::get().name) }
const MORE: char = '\u{2026}'; // the three dots
/// No line on the phone has room for more characters: a longer text is not measured further.
const LONGEST: usize = 200;

const BACK: u32 = 0x10141AFF;
const PANEL: u32 = 0x1B222BFF;
const RECORD: u32 = 0x0A0D11FF;
const GROOVE: u32 = 0x222A34FF;
const ACCENT: u32 = 0xF2A65AFF;
const WHITE: u32 = 0xF4F6F8FF;
const GREY: u32 = 0xB3BDC9FF;
const DIM: u32 = 0x55606DFF;

// of the d-pad, and the round button there
const UP: u8 = 1;
const RIGHT: u8 = 2;
const DOWN: u8 = 4;
const LEFT: u8 = 8;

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

    /// Where on the controller it is: the d-pad, or the four round buttons, with the ones meant (UP, RIGHT, ..) lit.
    fn pad(&mut self, x: f32, y: f32, lit: u8, buttons: bool) {
        if !buttons { self.rect(x - 5.5, y - 5.5, 11.0, 11.0, DIM); }
        for (which, dx, dy) in [(UP, 0.0, -1.0), (RIGHT, 1.0, 0.0), (DOWN, 0.0, 1.0), (LEFT, -1.0, 0.0)] {
            let (x, y, rgba) = (x + 11.0 * dx, y + 11.0 * dy, if lit & which != 0 { ACCENT } else { DIM });
            if buttons { self.circle(x, y, 6.5, rgba); } else { self.rect(x - 5.5, y - 5.5, 11.0, 11.0, rgba); }
        }
    }

    /// Previous, play or pause, next.
    fn symbols(&mut self, y: f32, playing: bool) {
        for side in [-1.0, 1.0] {
            let x = MID + side * 124.0;
            self.poly(&[[x - side * 21.0, y - 21.0], [x - side * 21.0, y + 21.0], [x + side * 13.0, y]], WHITE);
            self.rect(x + side * 17.0 - 4.0, y - 21.0, 8.0, 42.0, WHITE);
        }
        self.circle(MID, y, 44.0, ACCENT);
        if playing {
            for x in [MID - 18.0, MID + 6.0] { self.rect(x, y - 19.0, 12.0, 38.0, BACK); }
        } else {
            self.poly(&[[MID - 13.0, y - 21.0], [MID - 13.0, y + 21.0], [MID + 22.0, y]], BACK);
        }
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

/// The app's screen. `cover`: there is one to draw; `sony`: PlayStation button names; `width(text, size)`: the text's
/// width as a fraction of the screen's width.
///
/// The text is large because not every ViceHook draws on the phone's own picture: VISE's lays the screen over the game,
/// about 336 x 524 pixels of a 1920 x 1080 window, the text half as high as here and the shapes a little wide.
pub fn screen(now: &Now, cover: bool, sony: bool, width: &dyn Fn(&str, f32) -> f32) -> Vec<Draw> {
    let title = clean(&now.title);
    let song = now.spotify && !title.is_empty();
    let fits = |size: f32| move |t: &str| measure(t, size / H, width) * W <= 448.0;

    let mut p = Page::default();
    p.rect(0.0, 0.0, W, H, BACK);
    p.text(&app_name(), MID, 22.0, 34.0, GREY, 1);

    // the cover, or a record
    let (y, side) = (76.0, 368.0);
    if cover && song {
        p.0.push(Draw::Cover { x: (MID - side / 2.0) / W, y: y / H, w: side / W, h: side / H });
    } else {
        p.rect(MID - side / 2.0, y, side, side, PANEL);
        for (r, rgba) in [(150.0, RECORD), (118.0, GROOVE), (114.0, RECORD), (86.0, GROOVE), (82.0, RECORD), (50.0, ACCENT), (9.0, PANEL)] {
            p.circle(MID, y + side / 2.0, r, rgba);
        }
    }

    // the song, in the middle of the room for a title of two lines and the artists
    let (lines, below) = if song { (two_lines(&title, &fits(44.0)), clean(&now.artists)) }
        else if now.spotify { (vec!["Nothing playing".into()], String::new()) }
        else { (vec![format!("{} is not running", crate::player::get().name)], "Start it on this PC".into()) };
    let (top, end) = (450.0, 632.0);
    let mut at = (top + end - lines.len() as f32 * 60.0 - if below.is_empty() { 0.0 } else { 46.0 }) / 2.0;
    for l in &lines {
        p.text(l, MID, at, 44.0, WHITE, 1);
        at += 60.0;
    }
    p.text(&fit(&below, &fits(34.0)), MID, at, 34.0, GREY, 1);

    // from the bottom up: what the buttons do, the volume, and the symbols in the room left
    let (a, b) = if sony { ("Cross", "Circle") } else { ("A", "B") };
    let mut keys = Vec::new();
    if now.spotify { keys.extend([(DOWN, true, a, "Play / pause"), (LEFT | RIGHT, false, "Left / right", "Previous / next")]); }
    if now.volume.is_some() { keys.push((UP | DOWN, false, "Up / down", "Volume")); }
    keys.push((RIGHT, true, b, "Back"));
    let mut low = H - 42.0 - 46.0 * keys.len() as f32;
    p.rect(0.0, low, W, H - low, PANEL);
    for (i, (which, buttons, key, does)) in keys.into_iter().enumerate() {
        let y = low + 14.0 + 46.0 * i as f32;
        p.pad(42.0, y + 24.0, which, buttons);
        p.text(key, 68.0, y, 33.0, WHITE, 0);
        p.text(does, 252.0, y, 33.0, GREY, 0);
    }
    if let Some(v) = &now.volume {
        low -= 52.0;
        p.text(&fit(&clean(v), &fits(34.0)), MID, low, 34.0, ACCENT, 1);
    }
    if now.spotify { p.symbols((end + low) / 2.0, now.playing); }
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

/// The cover for ViceHook: RGBA8 to premultiplied 0xAARRGGBB pixels.
pub fn cover_pixels(rgba: &[u8]) -> Vec<u32> {
    rgba.chunks_exact(4).map(|p| {
        let a = p[3] as u32;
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
    fn show(now: &Now) -> Vec<Draw> { screen(now, true, false, &estimate) }
    fn texts(d: &[Draw]) -> Vec<&str> { d.iter().filter_map(|d| if let Draw::Text { text, .. } = d { Some(text.as_str()) } else { None }).collect() }
    fn says(d: &[Draw], what: &str) -> bool { texts(d).iter().any(|t| t.contains(what)) }
    /// left, top, right, bottom; a text's line is 1.33 of its size high
    fn area(d: &Draw) -> [f32; 4] {
        match d {
            Draw::Rect { x, y, w, h, .. } | Draw::Cover { x, y, w, h } => [*x, *y, x + w, y + h],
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
            assert!(*size >= 0.032 && !text.is_empty() && !text.contains(char::is_control), "{what}: {d:?}");
            for (j, o) in all.iter().enumerate().filter(|(j, _)| *j != i) {
                let b = area(o);
                let around = matches!(o, Draw::Rect { .. } | Draw::Poly { .. }) && j < i && inside(a, b);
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
                    check(&screen(&n, on(4), on(2), width), &format!("{:.12} width {w} {bits:05b}", t));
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
        for t in ["A", "Play / pause", "Left / right", "Previous / next", "Up / down", "Volume", "B", "Back", "Volume +4 dB"] {
            assert!(texts(&d).contains(&t), "{t}");
        }
        // on foot there is no volume of ours
        let d = show(&Now { volume: None, ..now("No Idea") });
        assert!(!says(&d, "Volume") && !says(&d, "Up / down") && says(&d, "Left / right"));
        let d = screen(&now("No Idea"), true, true, &estimate);
        assert!(texts(&d).contains(&"Cross") && texts(&d).contains(&"Circle") && !texts(&d).contains(&"A") && !texts(&d).contains(&"B"));
    }

    /// The parts drawn on the round button in the middle: 0 = none there.
    fn on_button(d: &[Draw]) -> (usize, usize) {
        let Some(round) = d.iter().position(|d| matches!(d, Draw::Poly { xy, .. } if xy.len() > 8) && area(d)[1] > 0.5 && area(d)[3] - area(d)[1] > 0.05)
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
        assert!(!says(&d, "No Idea") && !says(&d, "Don Toliver") && !says(&d, "pause") && !says(&d, "next"));
        assert!(!d.iter().any(|d| matches!(d, Draw::Cover { .. })) && on_button(&d) == (0, 0));
        // the station can be on without Spotify: its volume still changes
        assert!(says(&show(&Now { spotify: false, ..now("") }), "Up / down"));
        for title in ["", " \r\n\u{1}"] {
            let d = show(&Now { playing: false, ..now(title) });
            assert!(says(&d, "Nothing playing") && !says(&d, "Don Toliver") && says(&d, "Play / pause") && on_button(&d) == (0, 1));
        }
    }

    #[test]
    fn the_cover_is_square_and_only_there_when_there_is_one() {
        let d = show(&now("No Idea"));
        let covers: Vec<[f32; 4]> = d.iter().filter(|d| matches!(d, Draw::Cover { .. })).map(area).collect();
        assert_eq!(covers.len(), 1);
        let c = covers[0];
        assert_eq!((c[2] - c[0]) * 512.0, (c[3] - c[1]) * 1024.0);
        assert!(c[2] - c[0] > 0.6);
        assert!(!screen(&now("No Idea"), false, false, &estimate).iter().any(|d| matches!(d, Draw::Cover { .. })));
    }

    #[test]
    fn the_cover_keeps_its_colours() {
        let px = cover_pixels(&[255, 0, 0, 255, 0, 0, 255, 255, 1, 2, 3, 255, 255, 100, 0, 128, 9, 9, 9, 0, 7, 7]);
        assert_eq!(px, [0xFFFF0000, 0xFF0000FF, 0xFF010203, 0x80803200, 0]);
        assert_eq!(cover_pixels(&vec![255; 256 * 256 * 4]).len(), 256 * 256);
        assert!(cover_pixels(&[]).is_empty());
    }

    #[test]
    fn the_name_is_under_the_tile_and_the_rest_stays_clear() {
        let d = name();
        assert_eq!(texts(&d), ["Spotify Radio"]);
        for a in d.iter().map(area) { assert!(a[1] > 0.84 && a[3] < 0.91 && (a[0] + a[2] - 1.0).abs() < 0.01, "{a:?}"); }
    }
}

/// The screens side by side as a picture to judge them by (the cover as a plain square, the text in Windows' fonts), on
/// the phone's own 512 x 1024 and below as small as VISE shows them:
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
        let mut out = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"3840\" height=\"1660\" font-family=\"Segoe UI\" font-weight=\"600\">\n\
                                    <rect width=\"100%\" height=\"100%\" fill=\"#777\"/>\n");
        for (at, y) in [((W, H), 32.0), ((336.0, 524.0), 1096.0)] {
            for i in 0..=shown.len() {
                let _ = writeln!(out, "<svg x=\"{}\" y=\"{y}\" width=\"{}\" height=\"{}\">", 32 + 544 * i, at.0, at.1);
                let all = match shown.get(i) {
                    Some((now, cover, sony)) => screen(now, *cover, *sony, &|t, size| width(t, size, at)),
                    None => { // under tiles, about as the phone has them
                        for k in 0..16 { svg(&mut out, &Draw::Rect { x: 0.125 + (k % 4) as f32 * 0.2, y: 0.13 + (k / 4) as f32 * 0.172, w: 0.15, h: 0.075, rgba: 0x99BBBBFF }, at); }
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
