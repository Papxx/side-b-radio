//! Bass and treble for the station: two shelving filters on the block inject.rs builds for each mixer tick, before the
//! game mixes it. Other stations and Spotify on the desktop never pass through here.
//!
//! The filters are the low and high shelf of the "Audio EQ Cookbook" (Robert Bristow-Johnson) at 100 Hz and 8 kHz with
//! shelf slope S = 1, the steepest without a bump: no frequency is raised by more than the larger of the two gains
//! (boost_db), and 1 kHz stays within 0.01 dB. They run as transposed direct form II in f64: a 100 Hz filter at 48 kHz
//! has its poles so close to 1 that f32 would add noise.
//!
//! `apply` runs on the game's audio thread, once per block: no allocation, no log, no lock it could wait for. At 0/0 it
//! does not touch the samples at all, so the station then sounds bit for bit as it does without this module.
//!
//! Changes are ramped by at most STEP_DB per block (94 dB/s), and the coefficients slide across the block. Switching
//! them between two blocks is not enough: the memory of this filter form belongs to the old coefficients, and each
//! 0.5 dB of treble would tick, even under a pure bass note. For the same reason the last block of a ramp to 0/0 fades
//! from the filters' output to the untouched samples, instead of cutting off what the filters still hold.
use std::cell::UnsafeCell;
use std::f64::consts::{PI, SQRT_2};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const SR: f64 = 48000.0;
const LOW_HZ: f64 = 100.0;
const HIGH_HZ: f64 = 8000.0;
const STEP_DB: f32 = 0.5;             // the most a gain moves per block
/// Filter memory below this (-300 dBFS) is set to 0 after each block: a fading tail never gets down to denormal
/// numbers, which are slow to calculate with.
const TINY: f64 = 1e-15;
/// Bass and treble go from -RANGE_DB to +RANGE_DB.
pub const RANGE_DB: f32 = 12.0;

/// vi_radio.toml `eq_preset`: name, bass and treble (dB). Chosen by rule of thumb, not measured.
pub const PRESETS: [(&str, f32, f32); 7] = [("off", 0.0, 0.0), ("bass_boost", 6.0, 0.0), ("treble_boost", 0.0, 5.0), ("loudness", 5.0, 4.0),
                                            ("warm", 3.0, -3.0), ("voice", -6.0, 3.0), ("night", -6.0, -3.0)];

/// A preset's bass and treble; None: there is none of that name.
pub fn preset(name: &str) -> Option<(f32, f32)> {
    PRESETS.iter().find(|p| p.0 == name).map(|p| (p.1, p.2))
}

/// The gains asked for (dB, f32 bits), always finite and in range (set).
static BASS_DB: AtomicU32 = AtomicU32::new(0);
static TREBLE_DB: AtomicU32 = AtomicU32::new(0);

/// EQ is in use. Only ever tried, never waited for.
static BUSY: AtomicBool = AtomicBool::new(false);
struct Shared(UnsafeCell<Eq>);
unsafe impl Sync for Shared {} // only reached through with_eq
static EQ: Shared = Shared(UnsafeCell::new(Eq::new()));

/// Ask for these gains (dB), from any thread; the audio is there after 48 blocks at most, 0.26 s (apply).
pub fn set(bass_db: f32, treble_db: f32) {
    let clean = |db: f32| if db.is_finite() { db.clamp(-RANGE_DB, RANGE_DB) } else { 0.0 };
    BASS_DB.store(clean(bass_db).to_bits(), Ordering::Relaxed);
    TREBLE_DB.store(clean(treble_db).to_bits(), Ordering::Relaxed);
}

fn targets() -> (f32, f32) {
    (f32::from_bits(BASS_DB.load(Ordering::Relaxed)), f32::from_bits(TREBLE_DB.load(Ordering::Relaxed)))
}

/// The most any frequency is raised (dB, at least 0) once the gains asked for are reached: what the station's volume
/// has to leave room for.
pub fn boost_db() -> f32 {
    let (bass, treble) = targets();
    bass.max(treble).max(0.0)
}

/// The same for the gains applied right now, which ramp to those asked for (0 while someone else uses the equalizer).
pub fn boost_now() -> f32 {
    let mut boost = 0f32;
    with_eq(|e| boost = e.db[0].max(e.db[1]).max(0.0));
    boost
}

/// Run `f` on the shared equalizer, or return at once if someone else is using it.
fn with_eq(f: impl FnOnce(&mut Eq)) {
    if BUSY.swap(true, Ordering::Acquire) { return; }
    f(unsafe { &mut *EQ.0.get() }); // the only reference there is: BUSY was free and is ours now
    BUSY.store(false, Ordering::Release);
}

/// Bass and treble on one block, in place (`l` and `r`: the channels; the shorter length counts). Safe to call from
/// anywhere: if the equalizer is in use, the block stays as it is.
pub fn apply(l: &mut [f32], r: &mut [f32]) {
    let (bass, treble) = targets();
    with_eq(|e| e.process(l, r, bass, treble));
}

/// Nothing is playing: forget the sound so far and take on the gains asked for, there is no ramp to hear.
pub fn reset() {
    let (bass, treble) = targets();
    with_eq(|e| e.jump(bass, treble));
}

/// Tests that use the shared equalizer (tests run in parallel).
#[cfg(test)]
pub static SHARED_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A second-order filter's coefficients, divided by a0: b0, b1, b2, a1, a2.
type Coef = [f64; 5];
/// One channel's filter memory: the low shelf's two values, then the high shelf's.
type State = [[f64; 2]; 2];

/// What both shelves have in common, from the cookbook: A, cos(w0) and 2 sqrt(A) alpha. At S = 1 its alpha is
/// sin(w0) / 2 * sqrt(2), whatever the gain.
fn shelf(hz: f64, db: f32) -> (f64, f64, f64) {
    let a = 10f64.powf(db as f64 / 40.0);
    let (sin, cos) = (2.0 * PI * hz / SR).sin_cos();
    (a, cos, a.sqrt() * sin * SQRT_2)
}

/// The two shelves for these gains. At 0 dB a shelf's b equals its a, so it passes every sample unchanged; its poles
/// stay where they are, which is why sliding to and from 0 dB is as smooth as between any other two gains.
fn shelves(db: [f32; 2]) -> [Coef; 2] {
    let [bass, treble] = db;
    let (a, cos, q) = shelf(LOW_HZ, bass);
    let (p, m) = (a + 1.0, a - 1.0);
    let a0 = p + m * cos + q;
    let low = [a * (p - m * cos + q) / a0, 2.0 * a * (m - p * cos) / a0, a * (p - m * cos - q) / a0,
               -2.0 * (m + p * cos) / a0, (p + m * cos - q) / a0];
    let (a, cos, q) = shelf(HIGH_HZ, treble);
    let (p, m) = (a + 1.0, a - 1.0);
    let a0 = p - m * cos + q;
    let high = [a * (p + m * cos + q) / a0, -2.0 * a * (m + p * cos) / a0, a * (p + m * cos - q) / a0,
                2.0 * (m - p * cos) / a0, (p - m * cos - q) / a0];
    [low, high]
}

/// From one set of coefficients to another, `t` = 0..1. Every filter on the way is stable: for a second-order filter
/// the stable (a1, a2) form a triangle, and a straight line between two points of it stays inside.
#[inline]
fn slide(from: &[Coef; 2], to: &[Coef; 2], t: f64) -> [Coef; 2] {
    let mut c = *from;
    for (c, to) in c.iter_mut().flatten().zip(to.iter().flatten()) { *c += (to - *c) * t; }
    c
}

/// One sample of one channel through both shelves; `wet` = how much of the result to take, the rest is the sample as it
/// came. If the result is not a finite number (a bad sample came in, or one too large for f32), it is silence and the
/// channel starts over: a NaN kept in the memory would silence the station for good.
#[inline]
fn run(coef: &[Coef; 2], state: &mut State, x: f32, wet: f64) -> f32 {
    let dry = x as f64;
    let mut y = dry;
    for ([b0, b1, b2, a1, a2], [s1, s2]) in coef.iter().zip(state.iter_mut()) {
        let x = y;
        y = b0 * x + *s1;
        *s1 = b1 * x - a1 * y + *s2;
        *s2 = b2 * x - a2 * y;
    }
    let out = (dry + (y - dry) * wet) as f32;
    if out.is_finite() { return out; }
    *state = [[0.0; 2]; 2];
    0.0
}

struct Eq {
    /// The gains applied now, bass and treble (dB): where the ramps are.
    db: [f32; 2],
    /// The shelves for `db`; not valid while both are 0 (nothing uses them then).
    coef: [Coef; 2],
    left: State,
    right: State,
}

impl Eq {
    const fn new() -> Self { Eq { db: [0.0; 2], coef: [[0.0; 5]; 2], left: [[0.0; 2]; 2], right: [[0.0; 2]; 2] } }

    fn clear(&mut self) {
        self.left = [[0.0; 2]; 2];
        self.right = [[0.0; 2]; 2];
    }

    /// Take on these gains at once, with an empty memory.
    fn jump(&mut self, bass: f32, treble: f32) {
        self.clear();
        if self.db != [bass, treble] {
            self.db = [bass, treble];
            self.coef = shelves(self.db);
        }
    }

    /// One block in place, the gains one step closer to these targets (dB, finite).
    fn process(&mut self, l: &mut [f32], r: &mut [f32], bass: f32, treble: f32) {
        const FLAT: [f32; 2] = [0.0; 2];
        if self.db == FLAT && [bass, treble] == FLAT { return self.clear(); }
        let n = l.len().min(r.len());
        if n == 0 { return; }
        let step = |db: f32, want: f32| if want > db { (db + STEP_DB).min(want) } else { (db - STEP_DB).max(want) };
        let [b, t] = self.db;
        let next = [step(b, bass), step(t, treble)];
        let frames = l.iter_mut().zip(r.iter_mut());
        if next == self.db {
            for (x, y) in frames {
                *x = run(&self.coef, &mut self.left, *x, 1.0);
                *y = run(&self.coef, &mut self.right, *y, 1.0);
            }
        } else {
            let (from, to) = (shelves(self.db), shelves(next));
            for (k, (x, y)) in frames.enumerate() {
                let t = (k + 1) as f64 / n as f64;
                let coef = slide(&from, &to, t);
                let wet = if next == FLAT { 1.0 - t } else { 1.0 };
                *x = run(&coef, &mut self.left, *x, wet);
                *y = run(&coef, &mut self.right, *y, wet);
            }
            self.db = next;
            self.coef = to;
        }
        if next == FLAT { return self.clear(); }
        for s in self.left.iter_mut().chain(&mut self.right).flatten() {
            if !(TINY..f64::INFINITY).contains(&s.abs()) { *s = 0.0; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const N: usize = 256; // the game's block
    const ZERO: State = [[0.0; 2]; 2];

    fn sine(hz: f64, amp: f64, frames: usize) -> Vec<f32> {
        (0..frames).map(|i| (amp * (2.0 * PI * hz * i as f64 / SR).sin()) as f32).collect()
    }

    /// The filter's gain in dB at `hz`, from the cookbook's analog prototypes at S = 1 and not from the coefficients
    /// under test. With W = the frequency over the corner's (both warped by the bilinear transform) and A = 10^(dB/40):
    /// low shelf |H|^2 = A^2 (A^2 + W^4) / (1 + A^2 W^4); the high shelf is the same with 1/W.
    fn formula(hz: f64, bass: f32, treble: f32) -> f64 {
        let w = |corner: f64| (PI * hz / SR).tan() / (PI * corner / SR).tan();
        let shelf = |db: f32, w4: f64| {
            let a2 = 10f64.powf(db as f64 / 20.0);
            10.0 * (a2 * (a2 + w4) / (1.0 + a2 * w4)).log10()
        };
        shelf(bass, w(LOW_HZ).powi(4)) + shelf(treble, w(HIGH_HZ).powi(-4))
    }

    /// The gain in dB a sine really gets: ramped up block by block, half a second to settle, then a second measured by
    /// correlation at that frequency (a whole number of periods, so nothing leaks in).
    fn measured(hz: f64, bass: f32, treble: f32) -> f64 {
        let mut e = Eq::new();
        let mut l = sine(hz, 0.25, 94 * N + SR as usize);
        let mut r = l.clone();
        for (a, b) in l.chunks_mut(N).zip(r.chunks_mut(N)) { e.process(a, b, bass, treble); }
        assert_eq!(e.db, [bass, treble]);
        assert_eq!(l, r);
        let (mut s, mut c) = (0.0, 0.0);
        for (i, y) in l.iter().enumerate().skip(94 * N) {
            let p = 2.0 * PI * hz * i as f64 / SR;
            s += *y as f64 * p.sin();
            c += *y as f64 * p.cos();
        }
        20.0 * (s.hypot(c) * 2.0 / SR / 0.25).log10()
    }

    #[test]
    fn presets_are_found_by_name_and_need_no_clamping() {
        assert_eq!(preset("off"), Some((0.0, 0.0)));
        assert_eq!(preset("bass_boost"), Some((6.0, 0.0)));
        assert_eq!(preset("night"), Some((-6.0, -3.0)));
        assert_eq!((preset("rock"), preset("")), (None, None));
        for (name, bass, treble) in PRESETS {
            assert_eq!(preset(name), Some((bass, treble)), "{name}"); // no name twice
            assert!(bass.abs() <= RANGE_DB && treble.abs() <= RANGE_DB, "{name}");
            assert_eq!(name, name.to_ascii_lowercase()); // the settings are read in lower case
        }
    }

    #[test]
    fn neutral_leaves_every_bit() {
        // quiet and signalling NaNs with a payload, denormals, both zeros, infinities, and ordinary samples
        let odd = [0x7fc0_1234, 0x7f80_0001, 0xffa5_5a5a, 1, 0x8000_0001, 0x007f_ffff, 0, 0x8000_0000, 0x7f80_0000,
                   0xff80_0000, 0x3f80_0001, 0xbe99_999a, 0x7f7f_ffff];
        let bits: Vec<u32> = odd.iter().copied().cycle().take(N).collect();
        let mut e = Eq::new();
        e.left = [[1.0; 2]; 2];
        e.right = [[f64::NAN; 2]; 2];
        let mut l: Vec<f32> = bits.iter().map(|b| f32::from_bits(*b)).collect();
        let mut r: Vec<f32> = bits.iter().rev().map(|b| f32::from_bits(*b)).collect();
        e.process(&mut l, &mut r, 0.0, 0.0);
        assert!(l.iter().map(|x| x.to_bits()).eq(bits.iter().copied()));
        assert!(r.iter().map(|x| x.to_bits()).eq(bits.iter().rev().copied()));
        assert_eq!((e.left, e.right), (ZERO, ZERO)); // and nothing is left over for the next change
    }

    #[test]
    fn gains_match_the_formulas() {
        let settings = [(12.0, 0.0), (-12.0, 0.0), (0.0, 12.0), (0.0, -12.0), (4.0, -2.0), (12.0, 12.0), (-12.0, -12.0),
                        (-7.5, 9.25)];
        for (bass, treble) in settings {
            let at = [30.0, 100.0, 1000.0, 8000.0, 16000.0]
                .map(|hz| (hz, measured(hz, bass, treble), formula(hz, bass, treble)));
            println!("bass {bass:+} treble {treble:+}: {}", at.map(|(hz, m, _)| format!("{hz} Hz {m:+.3}")).join(", "));
            for (hz, m, f) in at {
                assert!((m - f).abs() < 0.001, "{bass}/{treble} at {hz} Hz: {m} dB, the formula says {f}");
            }
            // what that means for the listener. The formula is off the knob's value the most at +-12 dB: 0.13 dB at
            // 30 Hz, 0.195 at 16 kHz, up to 0.004 at 1 kHz (where nothing should happen). At its corner it has half
            let [low, bass_corner, mid, treble_corner, high] = at.map(|(_, m, _)| m);
            assert!((low - bass as f64).abs() < 0.15, "{bass}/{treble}: {low} dB at 30 Hz");
            assert!((high - treble as f64).abs() < 0.2, "{bass}/{treble}: {high} dB at 16 kHz");
            assert!(mid.abs() < 0.01, "{bass}/{treble}: {mid} dB at 1 kHz");
            assert!((bass_corner - bass as f64 / 2.0).abs() < 0.01, "{bass}/{treble}: {bass_corner} dB at 100 Hz");
            assert!((treble_corner - treble as f64 / 2.0).abs() < 0.01, "{bass}/{treble}: {treble_corner} dB at 8 kHz");
        }
    }

    #[test]
    fn channels_are_independent() {
        // the right channel comes out the same whatever the left one plays, and silence stays silence
        let run = |left: Vec<f32>| {
            let (mut e, mut l, mut r) = (Eq::new(), left, sine(3000.0, 0.5, 40 * N));
            for (a, b) in l.chunks_mut(N).zip(r.chunks_mut(N)) { e.process(a, b, 9.0, -6.0); }
            (l, r)
        };
        let (quiet, alone) = run(vec![0.0; 40 * N]);
        let (loud, beside) = run(sine(50.0, 0.9, 40 * N));
        assert!(quiet.iter().all(|x| *x == 0.0));
        assert!(loud.iter().any(|x| *x > 1.0) && alone.iter().any(|x| *x > 0.4));
        assert_eq!(alone, beside);
    }

    #[test]
    fn gains_move_half_a_db_per_block() {
        let mut e = Eq::new();
        let block = |e: &mut Eq, bass, treble| { e.process(&mut [0.1; N], &mut [0.1; N], bass, treble); e.db };
        assert_eq!(block(&mut e, 1.25, -0.75), [0.5, -0.5]);
        assert_eq!(block(&mut e, 1.25, -0.75), [1.0, -0.75]);
        assert_eq!(block(&mut e, 1.25, -0.75), [1.25, -0.75]);
        assert_eq!(block(&mut e, 1.25, -0.75), [1.25, -0.75]);
        // back to exactly 0, from values that steps of 0.5 do not divide
        for want in [[0.75, -0.25], [0.25, 0.0], [0.0, 0.0]] { assert_eq!(block(&mut e, 0.0, 0.0), want); }
        // the whole way: never more than 0.5 a block, there after 48 of them
        e.jump(-12.0, 12.0);
        for k in 1..=48 {
            let was = e.db;
            let now = block(&mut e, 12.0, -12.0);
            for (a, b) in was.iter().zip(&now) { assert!((a - b).abs() <= STEP_DB); }
            assert_eq!(now == [12.0, -12.0], k == 48);
        }
    }

    #[test]
    fn changes_make_no_clicks() {
        // A steady full-scale sine through every kind of change: 0 to 12 dB, across to -12, back to 0. A gain that
        // stepped by 0.5 dB between two blocks would jump by up to 5.9% of the signal. Two bounds on the output:
        // - from sample to sample it moves no more than the steady sine does at the loudest gain on the way, plus the
        //   change itself, spread over its block (0.5 dB of the louder end = 5.6% of it, in 256 steps)
        // - its bend (second difference), where even a small jump stands out, stays within the steady sine's own at that
        //   gain plus twice the change per sample (a ramp that turns round)
        let steps = [(12.0, 0.0), (-12.0, 0.0), (0.0, 0.0), (0.0, 12.0), (0.0, -12.0), (0.0, 0.0), (12.0, 12.0),
                     (0.0, 0.0)];
        for hz in [40.0, 60.0, 440.0] {
            let mut e = Eq::new();
            let mut l = sine(hz, 1.0, steps.len() * 60 * N);
            let mut r = l.clone();
            for (k, (a, b)) in l.chunks_mut(N).zip(r.chunks_mut(N)).enumerate() {
                let (bass, treble) = steps[k / 60];
                e.process(a, b, bass, treble);
            }
            let w = 2.0 * PI * hz / SR;
            let (mut jump, mut bend) = (0f64, 0f64);
            for (k, part) in l.windows(3 * N).step_by(N).enumerate() {
                // the loudest this sine gets around here (the blocks' own gains, from the output's peak over a period)
                let near = &l[(k * N).saturating_sub(6 * N)..(k * N + 9 * N).min(l.len())];
                let top = near.iter().fold(0f64, |m, x| m.max(x.abs() as f64));
                let change = top * (1.0 - 10f64.powf(-STEP_DB as f64 / 20.0)) / N as f64;
                for y in part.windows(3) {
                    let [a, b, c] = [y[0] as f64, y[1] as f64, y[2] as f64];
                    jump = jump.max((c - b).abs() / (top * w + change));
                    bend = bend.max((c - 2.0 * b + a).abs() / (top * w * w + 2.0 * change));
                }
            }
            println!("{hz} Hz: largest jump {jump:.3} and bend {bend:.3} of what is allowed");
            assert!(jump <= 1.0, "{hz} Hz: a jump {jump} times as large as allowed");
            assert!(bend <= 1.0, "{hz} Hz: a bend {bend} times as large as allowed");
        }
    }

    #[test]
    fn bad_samples_do_not_last() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN] {
            for at in [0, 100, N - 1] {
                let mut e = Eq::new();
                e.jump(12.0, 12.0);
                let clean = sine(1000.0, 0.5, 40 * N);
                let (mut l, mut r) = (clean.clone(), clean);
                l[at] = bad;
                for (a, b) in l.chunks_mut(N).zip(r.chunks_mut(N)) {
                    e.process(a, b, 12.0, 12.0);
                    assert!(a.iter().chain(b.iter()).all(|x| x.is_finite()), "{bad} at {at}");
                    assert!(e.left.iter().chain(&e.right).flatten().all(|s| s.is_finite()), "{bad} at {at}");
                }
                assert_eq!(l[at], 0.0);
                assert!(l[N..2 * N].iter().any(|x| x.abs() > 0.4)); // music again in the next block
                // and before long as if nothing had been
                assert!(l[20 * N..].iter().zip(&r[20 * N..]).all(|(a, b)| (a - b).abs() < 1e-6));
            }
        }
        // also in the block that fades out to neutral
        let mut e = Eq::new();
        e.jump(0.5, 0.0);
        let (mut l, mut r) = ([0.5; N], [0.5; N]);
        l[N - 1] = f32::NAN;
        r[3] = f32::INFINITY;
        e.process(&mut l, &mut r, 0.0, 0.0);
        assert!(l.iter().chain(&r).all(|x| x.is_finite()));
    }

    #[test]
    fn odd_lengths_are_safe() {
        let mut e = Eq::new();
        e.jump(6.0, 6.0);
        e.process(&mut [], &mut [], 6.0, 6.0);
        e.process(&mut [0.5; 4], &mut [], 6.0, 6.0);
        assert_eq!((e.left, e.right), (ZERO, ZERO));
        // the shorter length is processed, the rest of the longer one left alone; a single sample works too
        let (mut l, mut r) = ([0.5; 7], [0.5; 3]);
        e.process(&mut l, &mut r, 6.0, 6.0);
        assert!(l[..3].iter().chain(&r).all(|x| *x != 0.5));
        assert_eq!(l[3..], [0.5; 4]);
        for want in [0.0, 6.0, 0.0] { for _ in 0..14 { e.process(&mut [0.5], &mut [0.5], want, want); } }
        assert_eq!(e.db, [0.0; 2]);
        assert_eq!((e.left, e.right), (ZERO, ZERO));
    }

    #[test]
    fn silence_empties_the_memory() {
        let mut e = Eq::new();
        e.jump(12.0, -12.0);
        for b in sine(50.0, 1.0, 20 * N).chunks_mut(N) { let mut r = b.to_vec(); e.process(b, &mut r, 12.0, -12.0); }
        assert!(e.left[0][0] != 0.0 && e.right[1][0] != 0.0);
        let mut l = [0.0; N];
        for _ in 0..40 { l = [0.0; N]; e.process(&mut l, &mut [0.0; N], 12.0, -12.0); }
        assert_eq!((e.left, e.right), (ZERO, ZERO));
        assert_eq!(l, [0.0; N]);
    }

    /// On the shared instance; it leaves the module as it found it.
    #[test]
    fn the_shared_equalizer() {
        let _alone = SHARED_TEST.lock().unwrap_or_else(|p| p.into_inner());
        let boosts = [((3.0, -2.0), 3.0), ((-3.0, 5.5), 5.5), ((-3.0, -4.0), 0.0), ((99.0, 0.0), RANGE_DB),
                      ((0.0, -99.0), 0.0), ((f32::NAN, 1.0), 1.0), ((f32::INFINITY, f32::NEG_INFINITY), 0.0),
                      ((0.0, 0.0), 0.0)];
        for ((bass, treble), boost) in boosts {
            set(bass, treble);
            assert_eq!(boost_db(), boost, "{bass}/{treble}");
        }
        let applied = || unsafe { (*EQ.0.get()).db };
        let (mut l, mut r) = ([0.5; N], [0.5; N]);
        apply(&mut l, &mut r);
        assert_eq!((l, r), ([0.5; N], [0.5; N]));
        // apply ramps, reset jumps; both to the clamped targets
        set(-99.0, 20.0);
        apply(&mut l, &mut r);
        assert_eq!(applied(), [-0.5, 0.5]);
        assert_ne!(l, [0.5; N]);
        reset();
        assert_eq!(applied(), [-RANGE_DB, RANGE_DB]);
        assert_eq!(unsafe { (*EQ.0.get()).left }, ZERO);
        // someone else is in there: nothing waits, nothing changes
        set(0.0, f32::NAN);
        BUSY.store(true, Ordering::SeqCst);
        let (mut l, mut r) = ([0.5; N], [0.5; N]);
        apply(&mut l, &mut r);
        reset();
        assert_eq!((l, r), ([0.5; N], [0.5; N]));
        assert_eq!(applied(), [-RANGE_DB, RANGE_DB]);
        BUSY.store(false, Ordering::SeqCst);
        reset();
        assert_eq!(applied(), [0.0; 2]);
    }
}
