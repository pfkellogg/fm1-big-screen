//! Taj Mahal: the FM-1's sound under the marble dome, with any firmware. The room of BIG SCREEN CLASSICAL's TAJ MAHAL
//! (fm1-classical/app/engine.c), ported line for line: eight long echo lines, each feeding all the others, 52 ms before the
//! marble answers, the highs fading first, a note hanging about 20 s. After the sound of Paul Horn's flute there in 1968;
//! none of the recording is used. Live beside Shimmer (over the same sound path), and in the slots' effects (slotfx.rs).
use crate::shimmer::Shimmer;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The sliders: HANG how long a note hangs (tenths of a second), MARBLE how bright the dome is (percent), LEVEL (percent).
pub static HANG: AtomicU32 = AtomicU32::new(200);
pub static MARBLE: AtomicU32 = AtomicU32::new(50);
pub static LEVEL: AtomicU32 = AtomicU32::new(80);
pub const DEFAULTS: [u32; 3] = [200, 50, 80];
static ON: AtomicBool = AtomicBool::new(false);
pub fn is_on() -> bool { ON.load(Ordering::Relaxed) }

const BASE: [f32; 8] = [1427.0, 1637.0, 1871.0, 2063.0, 2287.0, 2531.0, 2803.0, 3109.0];
const SIZE: f32 = 1.8;
const PRE_S: f32 = 0.052;

pub struct Dome { rate: f32, lines: Vec<Vec<f32>>, at: [usize; 8], lp: [f32; 8], g: [f32; 8], damp: f32, set: (u32, u32), pre: Vec<f32>, w: usize }

impl Dome {
    pub fn new(rate: f32) -> Dome {
        let k = rate / 44100.0;
        let lines = BASE.iter().map(|b| vec![0f32; (b * SIZE * k) as usize]).collect();
        let mut d = Dome { rate, lines, at: [0; 8], lp: [0.0; 8], g: [0.0; 8], damp: 1.0, set: (0, 0), pre: vec![0.0; (PRE_S * rate) as usize + 1], w: 0 };
        d.tune(DEFAULTS[0], DEFAULTS[1]);
        d
    }
    /// HANG is what a clock says (a note 60 dB down, measured in the tests): the damping takes part of what the lines alone
    /// would give. The firmware as it is measures 25 s. Its 4200 Hz is MARBLE 50.
    fn tune(&mut self, hang: u32, marble: u32) {
        self.set = (hang, marble);
        let rt = 1.0 / (10.0 / hang.clamp(10, 300) as f32 - 1.0 / 110.0);      // (the damping alone: 110 s at A4)
        for (g, l) in self.g.iter_mut().zip(&self.lines) { *g = 2f32.powf(-9.966 * l.len() as f32 / (rt * self.rate)) }
        self.damp = 1.0 - (-std::f32::consts::TAU * 4200.0 * 4f32.powf(marble.min(100) as f32 / 50.0 - 1.0) / self.rate).exp();
    }
    /// The sliders, live.
    pub fn next_live(&mut self, x: f32) -> (f32, f32) {
        let s = (HANG.load(Ordering::Relaxed), MARBLE.load(Ordering::Relaxed));
        if s != self.set { self.tune(s.0, s.1) }
        let (l, r) = self.next(x);
        (l.tanh(), r.tanh())             // (a held chord piles up under a 20 s dome: rounded, never harsh)
    }
    pub fn next(&mut self, x: f32) -> (f32, f32) {
        let into = std::mem::replace(&mut self.pre[self.w], x);
        self.w = (self.w + 1) % self.pre.len();
        let mut y = [0f32; 8];
        for k in 0..8 {
            self.lp[k] += (self.lines[k][self.at[k]] - self.lp[k]) * self.damp;
            y[k] = self.lp[k];
        }
        let out = ((y[0] + y[2] + y[4] + y[6]) * 0.5, (y[1] + y[3] + y[5] + y[7]) * 0.5);
        for h in [1, 2, 4] {
            for i in (0..8).filter(|i| i & h == 0) { (y[i], y[i + h]) = (y[i] + y[i + h], y[i] - y[i + h]) }
        }
        for k in 0..8 {
            let v = y[k] * 0.353_553_4 * self.g[k] + into * if k & 1 == 1 { -0.5 } else { 0.5 };
            self.lines[k][self.at[k]] = if v.abs() < 1e-15 { 0.0 } else { v };
            self.at[k] = (self.at[k] + 1) % self.lines[k].len();
        }
        out
    }
}

pub fn start() -> Result<Shimmer, &'static str> {
    Shimmer::with(|rate| { let mut d = Dome::new(rate); Box::new(move |x| d.next_live(x)) }, &LEVEL, &ON)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A burst, then silence: how long until the dome is 60 dB under its loudest.
    #[test]
    fn a_note_hangs_about_twenty_seconds_and_dies() {
        for (hang, from, to) in [(200, 18.5, 21.5), (50, 4.5, 6.0), (300, 27.0, 32.0)] {
            let mut d = Dome::new(48000.0);
            d.tune(hang, 50);
            let block = 4800;
            let mut lev = vec![];
            for b in 0..400 {
                let mut e = 0.0;
                for i in 0..block {
                    let t = (b * block + i) as f32 / 48000.0;
                    let (l, r) = d.next(if t < 0.3 { (t * 440.0 * std::f32::consts::TAU).sin() * 0.3 } else { 0.0 });
                    e += l * l + r * r;
                }
                lev.push(e);
            }
            let top = lev.iter().cloned().fold(0.0, f32::max);
            let at = lev.iter().rposition(|e| *e > top * 1e-6).unwrap() as f32 / 10.0 - 0.3;
            println!("HANG {hang}: {at:.1} s");
            assert!(at > from && at < to, "HANG {hang}: {at} s");
        }
    }

    #[test]
    fn the_marble_answers_after_a_moment_and_never_runs_away() {
        let mut d = Dome::new(48000.0);
        let first = (0..48000).position(|i| d.next(if i == 0 { 1.0 } else { 0.0 }).0.abs() > 1e-6).unwrap() as f32 / 48.0;
        assert!(first > 52.0 && first < 130.0, "{first} ms");
        let mut d = Dome::new(48000.0);
        for i in 0..48000 * 40 {
            let (l, r) = d.next_live((i as f32 * 0.05).sin() * 0.9);
            assert!(l.is_finite() && l.abs() <= 1.0 && r.abs() <= 1.0);
        }
    }
}
