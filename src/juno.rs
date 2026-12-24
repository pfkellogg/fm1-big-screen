//! Juno Chorus: the FM-1's sound through the stereo chorus of the Roland Juno-60 (1982), the most loved synth chorus
//! there is, with its three buttons: I, II and I+II. One bucket-brigade delay (the MN3009), swept by a triangle:
//! I slowly (0.513 Hz), II faster (0.863 Hz), both between 1.66 and 5.35 ms; I+II a fast, shallow shimmer (9.75 Hz,
//! 3.3 to 3.7 ms). The left side is the dry sound plus the swept copy, the right side the dry sound minus it: that is
//! why it's so wide, and why it folds back to the dry sound in mono. The copy is darkened as the chip's filters do.
//! Any firmware: the FM-1's USB sound comes in (as Double's), the chorus plays on this computer's sound.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// The button pressed: 1 = I, 2 = II, 3 = I+II.
pub static MODE: AtomicU32 = AtomicU32::new(1);
/// MIX how loud the swept copy is, DRY how loud the plain sound is (percent): DRY 0 when the FM-1's own output is
/// heard as well (it brings the plain sound).
pub static MIX: AtomicU32 = AtomicU32::new(100);
pub static DRY: AtomicU32 = AtomicU32::new(100);
pub const DEFAULTS: [u32; 3] = [1, 100, 100];

/// (rate in Hz, shortest delay ms, longest delay ms) for each button.
pub fn mode_shape(mode: u32) -> (f32, f32, f32) {
    match mode {
        2 => (0.863, 1.66, 5.35),
        3 => (9.75, 3.3, 3.7),
        _ => (0.513, 1.66, 5.35),
    }
}

/// The button's name, as on the Juno's panel.
pub fn mode_name(mode: u32) -> &'static str {
    match mode {
        2 => "II",
        3 => "I+II",
        _ => "I",
    }
}

const MOST_MS: f32 = 8.0;
/// The chip's filters: two one-pole lowpasses on the copy (the Juno's are near 9 kHz; a little lower sounds closer).
const DARK_HZ: f32 = 8000.0;

/// The chorus as it is made (at the FM-1's rate).
pub struct Chorus {
    rate: f32,
    line: Vec<f32>,
    at: usize,
    phase: f32,
    lp1: f32,
    lp2: f32,
    k: f32,
    /// the delay heard now, eased toward the button's sweep (a button press glides instead of clicking)
    lo: f32,
    hi: f32,
}

impl Chorus {
    pub fn new(rate: f32) -> Chorus {
        let n = (MOST_MS * rate / 1000.0) as usize + 4;
        let (_, lo, hi) = mode_shape(MODE.load(Ordering::Relaxed));
        Chorus { rate, line: vec![0.0; n], at: 0, phase: 0.0, lp1: 0.0, lp2: 0.0, k: 1.0 - (-std::f32::consts::TAU * DARK_HZ / rate).exp(), lo, hi }
    }

    /// The triangle, 0..1..0 once a cycle.
    fn tri(p: f32) -> f32 {
        if p < 0.5 { p * 2.0 } else { 2.0 - p * 2.0 }
    }

    /// One sample in (mono), the swept copy out (before MIX), with the button pressed now.
    pub fn wet(&mut self, x: f32) -> f32 {
        self.wet_as(x, MODE.load(Ordering::Relaxed), true)
    }

    /// The copy with button `mode`; `sweep` false holds the sweep where it is (for the tests).
    fn wet_as(&mut self, x: f32, mode: u32, sweep: bool) -> f32 {
        let n = self.line.len();
        self.line[self.at] = x;
        let (hz, lo, hi) = mode_shape(mode);
        let g = 1.0 / (0.05 * self.rate);   // ~50 ms to glide to a new button's sweep
        self.lo += (lo - self.lo) * g;
        self.hi += (hi - self.hi) * g;
        if sweep {
            self.phase = (self.phase + hz / self.rate) % 1.0;
        }
        let ms = self.lo + (self.hi - self.lo) * Self::tri(self.phase);
        let back = ms * self.rate / 1000.0;
        let pos = self.at as f32 + n as f32 - back;
        let i = pos.floor() as usize;
        let f = pos - pos.floor();
        let y = self.line[i % n] + (self.line[(i + 1) % n] - self.line[i % n]) * f;
        self.at = (self.at + 1) % n;
        // the chip: a little soft at the top, and darker
        let y = (y * 1.2).tanh() / 1.2;
        self.lp1 += (y - self.lp1) * self.k;
        self.lp2 += (self.lp1 - self.lp2) * self.k;
        self.lp2
    }

    /// One sample in (mono), left and right out: dry + copy, dry - copy (the Juno-60's way).
    pub fn next(&mut self, x: f32) -> (f32, f32) {
        let w = self.wet(x) * MIX.load(Ordering::Relaxed) as f32 / 100.0;
        let d = x * DRY.load(Ordering::Relaxed) as f32 / 100.0;
        (0.7 * (d + w), 0.7 * (d - w))
    }
}

#[derive(Default)]
struct Pipe {
    q: VecDeque<(f32, f32)>,
    pos: f32,
}

/// Running while kept: both streams stop when it's dropped.
pub struct Juno {
    _input: cpal::Stream,
    _output: cpal::Stream,
}

static ON: AtomicBool = AtomicBool::new(false);

/// Juno Chorus is playing now (the spyglass says so).
pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// "Juno I" / "Juno II" / "Juno I+II", for the spyglass's top line.
pub fn label() -> String {
    format!("Juno {}", mode_name(MODE.load(Ordering::Relaxed)))
}

impl Drop for Juno {
    fn drop(&mut self) {
        // (stopped by hand, as Double: on a Mac a dropped cpal stream can go on playing)
        let _ = StreamTrait::pause(&self._input);
        let _ = StreamTrait::pause(&self._output);
        ON.store(false, Ordering::Relaxed);
    }
}

fn take<T: Copy>(ch: &Mutex<Chorus>, pipe: &Mutex<Pipe>, data: &[T], channels: usize, s: impl Fn(T) -> f32) {
    let (Ok(mut c), Ok(mut p)) = (ch.lock(), pipe.lock()) else { return };
    for frame in data.chunks(channels.max(1)) {
        let mono = frame.iter().map(|&v| s(v)).sum::<f32>() / frame.len() as f32;
        p.q.push_back(c.next(mono));
    }
    let most = (c.rate * 0.2) as usize;
    while p.q.len() > most {
        p.q.pop_front();
    }
}

impl Juno {
    /// Starts the chorus; none (with why) when the FM-1 sends no sound to this computer or there's nowhere to play.
    pub fn start() -> Result<Juno, &'static str> {
        let host = cpal::default_host();
        let device = host
            .input_devices()
            .ok()
            .and_then(|mut d| d.find(|d| d.name().is_ok_and(|n| crate::scope::is_fm1(&n))))
            .ok_or("This FM-1 sends no sound to this computer over USB")?;
        let out = crate::mellotron::output().ok_or("No sound output on this computer")?;
        let ic = device.default_input_config().map_err(|_| "Can't hear the FM-1's USB sound")?;
        let oc = out.default_output_config().map_err(|_| "Can't open this computer's sound")?;
        let (in_rate, in_ch) = (ic.sample_rate().0 as f32, ic.channels() as usize);
        let (out_rate, out_ch) = (oc.sample_rate().0 as f32, oc.channels() as usize);
        let chorus = Arc::new(Mutex::new(Chorus::new(in_rate)));
        let pipe = Arc::new(Mutex::new(Pipe::default()));
        let (c, p) = (chorus.clone(), pipe.clone());
        let icfg = ic.config();
        let input = match ic.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(&icfg, move |d: &[f32], _: &_| take(&c, &p, d, in_ch, |s| s), |_| {}, None),
            cpal::SampleFormat::I16 => device.build_input_stream(&icfg, move |d: &[i16], _: &_| take(&c, &p, d, in_ch, |s| s as f32 / 32768.0), |_| {}, None),
            cpal::SampleFormat::I32 => device.build_input_stream(&icfg, move |d: &[i32], _: &_| take(&c, &p, d, in_ch, |s| s as f32 / 2147483648.0), |_| {}, None),
            _ => return Err("The FM-1's USB sound is in a format this can't read"),
        }
        .map_err(|_| "Can't hear the FM-1's USB sound (is the microphone allowed?)")?;
        // the output reads at the FM-1's rate (linear), ~10 ms in hand so the clocks' drift never runs it dry (as Double)
        let step = in_rate / out_rate;
        let hand = in_rate * 0.010;
        let p = pipe.clone();
        let fill = move |frames: usize, put: &mut dyn FnMut(usize, f32, f32)| {
            let Ok(mut p) = p.lock() else { return };
            for i in 0..frames {
                let have = p.q.len() as f32 - p.pos;
                let (l, r) = if have < 2.0 {
                    (0.0, 0.0)
                } else {
                    let speed = step * (1.0 + ((have - hand) / hand * 0.002).clamp(-0.005, 0.005));
                    let j = p.pos.floor() as usize;
                    let f = p.pos - p.pos.floor();
                    let (a, b) = (p.q[j], p.q[j + 1]);
                    p.pos += speed;
                    let gone = (p.pos.floor() as usize).min(p.q.len());
                    p.q.drain(..gone);
                    p.pos -= gone as f32;
                    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
                };
                put(i, l, r);
            }
        };
        let ocfg = oc.config();
        let output = match oc.sample_format() {
            cpal::SampleFormat::F32 => out.build_output_stream(
                &ocfg,
                move |d: &mut [f32], _: &_| {
                    let n = d.len() / out_ch.max(1);
                    fill(n, &mut |i, l, r| {
                        for c in 0..out_ch {
                            d[i * out_ch + c] = if out_ch == 1 { (l + r) * 0.5 } else if c % 2 == 0 { l } else { r };
                        }
                    });
                },
                |_| {},
                None,
            ),
            cpal::SampleFormat::I16 => out.build_output_stream(
                &ocfg,
                move |d: &mut [i16], _: &_| {
                    let n = d.len() / out_ch.max(1);
                    fill(n, &mut |i, l, r| {
                        for c in 0..out_ch {
                            let v = if out_ch == 1 { (l + r) * 0.5 } else if c % 2 == 0 { l } else { r };
                            d[i * out_ch + c] = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
                        }
                    });
                },
                |_| {},
                None,
            ),
            _ => return Err("This computer's sound is in a format this can't write"),
        }
        .map_err(|_| "Can't open this computer's sound")?;
        input.play().map_err(|_| "Can't hear the FM-1's USB sound")?;
        output.play().map_err(|_| "Can't open this computer's sound")?;
        ON.store(true, Ordering::Relaxed);
        Ok(Juno { _input: input, _output: output })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where an impulse comes out of the copy, in ms, with button `mode` and the sweep held at `phase`.
    fn delay_at(mode: u32, phase: f32) -> f32 {
        let rate = 48000.0;
        let mut c = Chorus::new(rate);
        let (_, lo, hi) = mode_shape(mode);
        (c.lo, c.hi, c.phase) = (lo, hi, phase);
        let out: Vec<f32> = (0..960).map(|i| c.wet_as(if i == 10 { 1.0 } else { 0.0 }, mode, false)).collect();
        // the filters smear the impulse: its centre of mass
        let sum: f32 = out.iter().sum();
        let at: f32 = out.iter().enumerate().map(|(i, v)| i as f32 * v).sum::<f32>() / sum;
        (at - 10.0) / rate * 1000.0
    }

    #[test]
    fn modes_i_and_ii_sweep_between_1_66_and_5_35_ms() {
        for mode in [1, 2] {
            let short = delay_at(mode, 0.0);
            let long = delay_at(mode, 0.5);
            // (the filters add ~0.04 ms)
            assert!((short - 1.66).abs() < 0.12, "mode {mode}: {short}");
            assert!((long - 5.35).abs() < 0.12, "mode {mode}: {long}");
        }
    }

    #[test]
    fn i_plus_ii_is_fast_and_shallow() {
        let (hz, lo, hi) = mode_shape(3);
        assert!(hz > 9.0 && hi - lo < 0.5);
        assert!((delay_at(3, 0.0) - 3.3).abs() < 0.12);
        assert!((delay_at(3, 0.5) - 3.7).abs() < 0.12);
        assert!(mode_shape(2).0 > mode_shape(1).0);
    }

    #[test]
    fn left_is_dry_plus_copy_right_is_dry_minus_copy_so_mono_is_dry() {
        let mut c = Chorus::new(48000.0);
        let mut seed = 7u32;
        for _ in 0..4800 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (seed >> 8) as f32 / 16_777_216.0 - 0.5;
            let (l, r) = c.next(x);
            assert!(((l + r) / 2.0 - 0.7 * x * DRY.load(Ordering::Relaxed) as f32 / 100.0).abs() < 1e-5);
        }
    }

    #[test]
    fn the_copy_is_darker_than_the_sound() {
        // a 15 kHz tone comes out of the copy much weaker than a 500 Hz one
        let level = |hz: f32| {
            let mut c = Chorus::new(48000.0);
            let mut peak = 0.0f32;
            for i in 0..9600 {
                let y = c.wet((std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.5);
                if i > 4800 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        assert!(level(15000.0) < level(500.0) * 0.5);
    }
}

#[cfg(test)]
mod offline {
    /// A recording through the chorus, as the button makes it: JUNO_IN raw f32le mono 48 kHz -> JUNO_OUT f32le stereo.
    /// JUNO_MODE 0 = dry only (for comparing), 1 / 2 / 3 = I / II / I+II.
    /// JUNO_IN=a.f32 JUNO_OUT=b.f32 JUNO_MODE=1 cargo test --release offline_juno -- --ignored
    #[test]
    #[ignore]
    fn offline_juno() {
        let (i, o) = (std::env::var("JUNO_IN").unwrap(), std::env::var("JUNO_OUT").unwrap());
        let mode: u32 = std::env::var("JUNO_MODE").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
        let raw = std::fs::read(i).unwrap();
        let mut c = super::Chorus::new(48000.0);
        let mut out = Vec::with_capacity(raw.len() * 2);
        for b in raw.chunks_exact(4) {
            let x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let (l, r) = if mode == 0 {
                (0.7 * x, 0.7 * x)
            } else {
                let w = c.wet_as(x, mode, true);
                (0.7 * (x + w), 0.7 * (x - w))
            };
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        std::fs::write(o, out).unwrap();
    }
}
