//! Tube: the FM-1's sound through a tube compressor of our own, in the style of the RCA BA-6A (1951), the broadcast
//! "limiting amplifier" that AudioScape's ASA-6A and other modern copies are built on. It is a vari-mu compressor: a
//! remote-cutoff tube whose gain falls as the control voltage rises, so the more you push it the harder it squeezes
//! (the ratio grows with the level: soft at first, a limiter when hit hard), with a two-stage recovery (quick for a
//! note, slow for a whole phrase) and the tubes' and transformers' warmth on the way through.
//! You play it like the original: turn INPUT up into a fixed threshold, then OUTPUT back down (here: Level).
//! Any firmware: the FM-1's USB sound comes in (as Studio's) and comes out of this computer through the compressor.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// The sliders (percent): INPUT, RECOVERY, WARMTH, MIX, LEVEL.
pub static INPUT: AtomicU32 = AtomicU32::new(50);
pub static RECOVERY: AtomicU32 = AtomicU32::new(40);
pub static WARMTH: AtomicU32 = AtomicU32::new(40);
pub static MIX: AtomicU32 = AtomicU32::new(100);
pub static LEVEL: AtomicU32 = AtomicU32::new(100);
pub const DEFAULTS: [u32; 5] = [50, 40, 40, 100, 100];
/// How much the tube is pulling the sound down now, in tenths of a dB (for the meter).
pub static REDUCTION: AtomicU32 = AtomicU32::new(0);

pub fn sliders() -> [&'static AtomicU32; 5] { [&INPUT, &RECOVERY, &WARMTH, &MIX, &LEVEL] }
fn pc(a: &AtomicU32) -> f32 { a.load(Ordering::Relaxed).min(100) as f32 / 100.0 }
fn level() -> f32 { LEVEL.load(Ordering::Relaxed).min(150) as f32 / 100.0 }

/// One-pole filter coefficient for a corner frequency.
fn coef(hz: f32, rate: f32) -> f32 { 1.0 - (-TAU * hz / rate).exp() }
/// The same, for a time constant in seconds.
fn tc(secs: f32, rate: f32) -> f32 { 1.0 - (-1.0 / (secs * rate)).exp() }

/// The threshold the input is pushed into (linear peak), as on the original: fixed, INPUT does the work.
const THRESHOLD: f32 = 0.12;

/// A vari-mu tube's gain for a control level `over` (the level against the threshold): no knee at all, the ratio
/// rising smoothly from 1:1 through about 3:1 to a limiter's 10:1 and more as the tube is driven harder.
pub fn varimu(over: f32) -> f32 {
    let o = over.max(0.0);
    // gain = 1 / (1 + o^2)^(k/2), with k (1 - 1/ratio) growing with o: soft near the threshold, steep far above it
    let k = 0.55 + 0.4 * (o / (o + 3.0));
    (1.0 + o * o).powf(-0.5 * k)
}

/// The tube in and out of the compressor: a 6386/6BC8-style stage, a touch asymmetric (the second harmonic), and the
/// output transformer's soft lows.
fn tube(x: f32, warmth: f32) -> f32 {
    let d = 1.0 + 2.5 * warmth;
    let bias = 0.18 * warmth;
    let t = bias.tanh();
    // unity for small signals (the slope at 0 is d (1 - t^2)), rounder and lopsided as it grows
    ((x * d + bias).tanh() - t) / (d * (1.0 - t * t))
}

/// The whole compressor at the FM-1's rate: one mono sample in, (left, right) out.
pub struct Desk {
    rate: f32,
    fast: f32,
    slow: f32,
    gain: f32,
    dc: f32,
    lows: f32,
    meter_at: u32,
}

impl Desk {
    pub fn new(rate: f32) -> Desk { Desk { rate, fast: 0.0, slow: 0.0, gain: 1.0, dc: 0.0, lows: 0.0, meter_at: 0 } }

    pub fn next(&mut self, x: f32) -> (f32, f32) {
        let (input, rec, warmth, mix) = (pc(&INPUT), pc(&RECOVERY), pc(&WARMTH), pc(&MIX));
        let r = self.rate;
        // INPUT: from -6 dB to +24 dB into the tube
        let drive = 10f32.powf((-6.0 + 30.0 * input) / 20.0);
        let mut y = tube(x * drive, warmth * 0.6);
        // the side chain: a fast detector (a note) and a slow one (a phrase), the slow one charged only by what lasts;
        // RECOVERY from quick (0.15 s / 0.8 s) to slow (1.2 s / 4 s), as the original's recovery switch
        let lvl = y.abs();
        let (fr, sr) = (0.15 + 1.05 * rec, 0.8 + 3.2 * rec);
        let fa = if lvl > self.fast { tc(0.004, r) } else { tc(fr, r) };
        self.fast += fa * (lvl - self.fast);
        let sa = if self.fast > self.slow { tc(0.25, r) } else { tc(sr, r) };
        self.slow += sa * (self.fast * 0.4 - self.slow);
        let ctl = self.fast.max(self.slow);
        let want = varimu(ctl / THRESHOLD);
        // the tube's grid doesn't follow at once: a little smoothing, faster going down than coming back
        let g = if want < self.gain { tc(0.002, r) } else { tc(0.02, r) };
        self.gain += g * (want - self.gain);
        y *= self.gain;
        // make-up: as the original's OUTPUT set once: a usual FM-1 level (0.25) comes back out at the same level, so
        // louder notes come out held down and quieter ones lifted, whatever INPUT is
        y *= 1.0 / (drive * varimu(0.25 * drive / THRESHOLD));
        // the output stage: the tube again, and the transformer's warm lows (a gentle 100 Hz lift with warmth)
        y = tube(y, warmth);
        self.lows += coef(120.0, r) * (y - self.lows);
        y += self.lows * 0.25 * warmth;
        self.dc += coef(8.0, r) * (y - self.dc);
        y -= self.dc;
        let out = x * (1.0 - mix) + y * mix;
        self.meter_at += 1;
        if self.meter_at >= (r / 30.0) as u32 {
            self.meter_at = 0;
            REDUCTION.store((-20.0 * self.gain.max(1e-4).log10() * 10.0) as u32, Ordering::Relaxed);
        }
        (out, out)
    }
}

#[derive(Default)]
struct Pipe {
    q: VecDeque<(f32, f32)>,
    pos: f32,
}

/// Running while kept: both streams stop when it's dropped.
pub struct Tube {
    _input: cpal::Stream,
    _output: cpal::Stream,
}

static ON: AtomicBool = AtomicBool::new(false);

/// Tube is playing now.
pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

impl Drop for Tube {
    fn drop(&mut self) {
        // (stopped by hand: on a Mac a dropped cpal stream can go on playing, and switching on and off piled them up)
        let _ = cpal::traits::StreamTrait::pause(&self._input);
        let _ = cpal::traits::StreamTrait::pause(&self._output);
        ON.store(false, Ordering::Relaxed);
    }
}

fn take<T: Copy>(cab: &Mutex<Desk>, pipe: &Mutex<Pipe>, data: &[T], channels: usize, s: impl Fn(T) -> f32) {
    let (Ok(mut c), Ok(mut p)) = (cab.lock(), pipe.lock()) else { return };
    for frame in data.chunks(channels.max(1)) {
        let mono = frame.iter().map(|&v| s(v)).sum::<f32>() / frame.len() as f32;
        p.q.push_back(c.next(mono));
    }
    // never more than ~200 ms behind (the output stopped or runs slow): drop the oldest
    let most = (c.rate * 0.2) as usize;
    while p.q.len() > most {
        p.q.pop_front();
    }
}

impl Tube {
    /// Starts Tube; none (with why) when the FM-1 sends no sound to this computer or there's nowhere
    /// to play.
    pub fn start() -> Result<Tube, &'static str> {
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
        let cab = Arc::new(Mutex::new(Desk::new(in_rate)));
        let pipe = Arc::new(Mutex::new(Pipe::default()));
        let (c, p) = (cab.clone(), pipe.clone());
        let icfg = ic.config();
        let input = match ic.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(&icfg, move |d: &[f32], _: &_| take(&c, &p, d, in_ch, |s| s), |_| {}, None),
            cpal::SampleFormat::I16 => device.build_input_stream(&icfg, move |d: &[i16], _: &_| take(&c, &p, d, in_ch, |s| s as f32 / 32768.0), |_| {}, None),
            cpal::SampleFormat::I32 => device.build_input_stream(&icfg, move |d: &[i32], _: &_| take(&c, &p, d, in_ch, |s| s as f32 / 2147483648.0), |_| {}, None),
            _ => return Err("The FM-1's USB sound is in a format this can't read"),
        }
        .map_err(|_| "Can't hear the FM-1's USB sound (is the microphone allowed?)")?;
        // the output reads the pairs at the FM-1's rate (linear), ~10 ms in hand so the clocks' drift never runs it dry
        let step = in_rate / out_rate;
        let hand = in_rate * 0.010;
        let p = pipe.clone();
        let fill = move |frames: usize, put: &mut dyn FnMut(usize, f32, f32)| {
            let Ok(mut p) = p.lock() else { return };
            let lv = level();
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
                    ((a.0 + (b.0 - a.0) * f) * lv, (a.1 + (b.1 - a.1) * f) * lv)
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
        Ok(Tube { _input: input, _output: output })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) static TURN: Mutex<()> = Mutex::new(());

    fn set(v: [u32; 4]) {
        for (a, x) in [&INPUT, &RECOVERY, &WARMTH, &MIX].iter().zip(v) {
            a.store(x, Ordering::Relaxed);
        }
    }
    fn tone(d: &mut Desk, hz: f32, amp: f32, secs: f32) -> Vec<(f32, f32)> {
        let n = (d.rate * secs) as usize;
        (0..n).map(|i| d.next(amp * (TAU * hz * i as f32 / d.rate).sin())).collect()
    }
    fn rms(v: &[(f32, f32)]) -> f32 { (v.iter().map(|(l, _)| l * l).sum::<f32>() / v.len() as f32).sqrt() }
    fn db(a: f32, b: f32) -> f32 { 20.0 * (a / b).log10() }

    #[test]
    fn the_ratio_grows_with_the_level() {
        // vari-mu: each 6 dB more above the threshold comes out as less and less more
        let out = |o: f32| 20.0 * (o * varimu(o)).log10();
        let (a, b, c) = (out(1.0) - out(0.5), out(4.0) - out(2.0), out(32.0) - out(16.0));
        assert!(a > b && b > c, "{a} {b} {c}");
        assert!(c < 1.5, "hit hard it limits: {c}");
        assert!(varimu(0.1) > 0.99, "quiet passes: {}", varimu(0.1));
    }

    #[test]
    fn more_input_squeezes_loud_and_quiet_closer() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let spread = |i| {
            set([i, 40, 0, 100]);
            let loud = rms(&tone(&mut Desk::new(48000.0), 220.0, 0.6, 2.0)[48000..]);
            let quiet = rms(&tone(&mut Desk::new(48000.0), 220.0, 0.06, 2.0)[48000..]);
            db(loud, quiet)
        };
        let (low, high) = (spread(0), spread(100));
        assert!(low > 12.0 && high < low - 8.0, "input 0: {low} dB, input 100: {high} dB");
        set([50, 40, 40, 100]);
    }

    #[test]
    fn warmth_adds_the_second_harmonic() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let h2 = |w| {
            set([30, 40, w, 100]);
            let v: Vec<f32> = tone(&mut Desk::new(48000.0), 500.0, 0.3, 1.0)[24000..].iter().map(|(l, _)| *l).collect();
            let mag = |hz: f32| {
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for (i, x) in v.iter().enumerate() {
                    let ph = TAU * hz * i as f32 / 48000.0;
                    re += x * ph.cos();
                    im += x * ph.sin();
                }
                (re * re + im * im).sqrt()
            };
            mag(1000.0) / mag(500.0)
        };
        let (clean, warm) = (h2(0), h2(100));
        assert!(warm > clean * 3.0 && warm > 0.01, "clean {clean} warm {warm}");
        set([50, 40, 40, 100]);
    }

    #[test]
    fn recovery_sets_how_fast_it_lets_go() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let back = |rec| {
            set([40, rec, 0, 100]);
            let mut d = Desk::new(48000.0);
            tone(&mut d, 220.0, 0.6, 1.0);
            tone(&mut d, 220.0, 0.0, 1.0);
            d.gain
        };
        let (quick, slow) = (back(0), back(100));
        assert!(quick > slow + 0.1, "half a second after: quick {quick}, slow {slow}");
        set([50, 40, 40, 100]);
    }

    #[test]
    fn it_stays_about_as_loud_as_the_fm1() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        for v in [[0, 0, 0, 100], [50, 40, 40, 100], [100, 100, 100, 100], [100, 0, 100, 50]] {
            set(v);
            let out = tone(&mut Desk::new(48000.0), 220.0, 0.3, 2.0);
            let peak = out[48000..].iter().fold(0.0f32, |m, (l, _)| m.max(l.abs()));
            assert!(peak > 0.08 && peak < 0.95, "{v:?}: {peak}");
            assert!(out.iter().all(|(l, r)| l.is_finite() && r.is_finite()));
        }
        set([50, 40, 40, 100]);
    }
}

#[cfg(test)]
mod offline {
    /// TUBE_IN raw f32le mono 48 kHz through the same Desk as the button, to TUBE_OUT f32le stereo.
    /// TUBE_SET "input recovery warmth mix" (percent). cargo test --release offline_tube -- --ignored
    #[test]
    #[ignore]
    fn offline_tube() {
        use std::sync::atomic::Ordering;
        let (i, o) = (std::env::var("TUBE_IN").unwrap(), std::env::var("TUBE_OUT").unwrap());
        let set: Vec<u32> = std::env::var("TUBE_SET").unwrap().split_whitespace().filter_map(|x| x.parse().ok()).collect();
        for (a, x) in [&super::INPUT, &super::RECOVERY, &super::WARMTH, &super::MIX].iter().zip(set) {
            a.store(x, Ordering::Relaxed);
        }
        let raw = std::fs::read(i).unwrap();
        let mut d = super::Desk::new(48000.0);
        let mut out = Vec::with_capacity(raw.len() * 2);
        for b in raw.chunks_exact(4) {
            let (l, r) = d.next(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        std::fs::write(o, out).unwrap();
    }
}
