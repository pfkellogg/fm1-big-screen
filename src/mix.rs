//! Bandleader's sound on this computer: each instrument on a path of its own (synth and samples, loudness, one effect,
//! how much of it goes to the room), and the room they share.

use std::f32::consts::{PI, TAU};

/// What each instrument's Effects slider does: drums, bass, chords, melody.
pub const EFFECTS: [&str; 4] = ["Punch", "Warm drive", "Chorus", "Echo"];

/// One instrument's effect. `part`: as EFFECTS.
pub struct Fx { part: usize, l: Vec<f32>, r: Vec<f32>, at: usize, low: [f32; 2], swing: f32, now: f32, gain: f32 }
impl Fx {
    pub fn new(part: usize, rate: f32) -> Fx { let n = (rate * 2.0) as usize; Fx { part, l: vec![0.0; n], r: vec![0.0; n], at: 0, low: [0.0; 2], swing: 0.0, now: 0.0, gain: 0.0 } }
    /// `amount`, `gain` 0..1 (they glide: no clicks while a slider moves).
    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], rate: f32, bpm: f32, amount: f32, gain: f32) {
        let n = self.l.len();
        let k = 1.0 - (-TAU * 2800.0 / rate).exp();
        let echo = ((45.0 / bpm.max(20.0) * rate) as usize).clamp(1, n - 1);        // three 16ths
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.now += (amount - self.now) * 0.002;
            self.gain += (gain - self.gain) * 0.002;
            let x = self.now;
            let (il, ir) = (*a * self.gain, *b * self.gain);
            let (ol, or) = match self.part {
                0 | 1 => {
                    let g = 1.0 + x * if self.part == 0 { 5.0 } else { 8.0 };
                    let up = g.powf(0.45) / g;
                    let mut d = [(il * g).tanh() * up, (ir * g).tanh() * up];
                    if self.part == 1 { for (d, lo) in d.iter_mut().zip(&mut self.low) { *lo += k * (*d - *lo); *d = *lo; } }
                    (il + (d[0] - il) * x.min(0.25) * 4.0, ir + (d[1] - ir) * x.min(0.25) * 4.0)
                }
                2 => {
                    self.l[self.at] = il; self.r[self.at] = ir;
                    self.swing = (self.swing + 0.7 / rate).fract();
                    let s = (self.swing * TAU).sin();
                    let tap = |v: &[f32], ms: f32| { let d = ms * rate / 1000.0; let i = d as usize; let f = d - i as f32; let g = |i: usize| v[(self.at + n - i) % n]; g(i) * (1.0 - f) + g(i + 1) * f };
                    let (wl, wr) = (tap(&self.l, 13.0 + 4.5 * s), tap(&self.r, 13.0 - 4.5 * s));
                    let back = 1.0 / (1.0 + 0.4 * x);
                    ((il + wl * x * 0.9) * back, (ir + wr * x * 0.9) * back)
                }
                _ => {
                    let at = (self.at + n - echo) % n;
                    let (wl, wr) = (self.l[at], self.r[at]);
                    let keep = x.min(0.1) * 10.0 * (0.25 + 0.35 * x);
                    self.l[self.at] = il + wr * keep; self.r[self.at] = ir + wl * keep;     // (side to side)
                    (il + wl * x * 0.6, ir + wr * x * 0.6)
                }
            };
            self.at = (self.at + 1) % n;
            *a = ol; *b = or;
        }
    }
}

/// The room: eight echoes each side, blurred (Schroeder's, with Moorer's damping).
pub struct Room { combs: [Vec<(Vec<f32>, usize, f32)>; 2], blur: [Vec<(Vec<f32>, usize)>; 2] }
impl Room {
    pub fn new(rate: f32) -> Room {
        let n = |x: usize, side: usize| ((x + side * 23) as f32 * rate / 44_100.0) as usize;
        let c = |s| [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617].iter().map(|x| (vec![0.0; n(*x, s)], 0, 0.0)).collect();
        let b = |s| [556, 441, 341, 225].iter().map(|x| (vec![0.0; n(*x, s)], 0)).collect();
        Room { combs: [c(0), c(1)], blur: [b(0), b(1)] }
    }
    pub fn add(&mut self, send: &[f32], l: &mut [f32], r: &mut [f32]) {
        for (i, x) in send.iter().enumerate() {
            let mut o = [0f32; 2];
            for s in 0..2 {
                for (v, at, lo) in &mut self.combs[s] {
                    let y = v[*at];
                    *lo = y * 0.72 + *lo * 0.28 + 1e-20;
                    v[*at] = x * 0.03 + *lo * 0.86;
                    *at = (*at + 1) % v.len();
                    o[s] += y;
                }
                for (v, at) in &mut self.blur[s] { let y = v[*at]; v[*at] = o[s] + y * 0.5; *at = (*at + 1) % v.len(); o[s] = y - o[s]; }
            }
            l[i] += o[0] * 3.0; r[i] += o[1] * 3.0;
        }
    }
}

/// Loud peaks are rounded off, never cut.
pub fn soft(x: f32) -> f32 { if x.abs() <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) * 5.0).tanh()) } }

/// The shape of a sound for its picture: `n` heights, 0..1.
pub fn picture(x: &[f32], n: usize) -> Vec<f32> {
    if x.is_empty() { return vec![0.0; n]; }
    let v: Vec<f32> = (0..n).map(|i| { let (a, b) = (i * x.len() / n, ((i + 1) * x.len() / n).max(i * x.len() / n + 1).min(x.len())); x[a.min(b - 1)..b].iter().fold(0f32, |m, v| m.max(v.abs())) }).collect();
    let top = v.iter().fold(1e-6f32, |m, v| m.max(*v));
    v.iter().map(|h| h / top).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone() -> Vec<f32> { (0..48_000).map(|i| (i as f32 / 48_000.0 * 220.0 * 2.0 * PI).sin() * 0.3).collect() }
    #[test]
    fn effects_change_the_sound_and_zero_does_not() {
        for part in 0..4 {
            for amount in [0.0, 0.5, 1.0] {
                let dry = tone();
                let (mut l, mut r) = (dry.clone(), dry.clone());
                let mut f = Fx::new(part, 48_000.0); f.gain = 1.0;
                f.run(&mut l, &mut r, 48_000.0, 90.0, amount, 1.0);
                let far = l[30_000..].iter().zip(&dry[30_000..]).fold(0f32, |m, (a, b)| m.max((a - b).abs()));
                assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 1.2), "{part} {amount}");
                if amount == 0.0 { assert!(far < 1e-6, "{part}: {far}"); } else { assert!(far > 0.02, "{part}: {far}"); }
            }
        }
    }
    #[test]
    fn the_room_rings_then_dies_away() {
        let mut room = Room::new(48_000.0);
        let mut send = vec![0f32; 48_000 * 6]; send[..4800].copy_from_slice(&tone()[..4800]);
        let (mut l, mut r) = (vec![0f32; send.len()], vec![0f32; send.len()]);
        room.add(&send, &mut l, &mut r);
        let top = |a: usize, b: usize| l[a..b].iter().chain(&r[a..b]).fold(0f32, |m, v| m.max(v.abs()));
        assert!(top(9_600, 14_400) > 0.005 && top(0, 48_000) < 1.0, "{} {}", top(9_600, 14_400), top(0, 48_000));
        assert!(top(48_000 * 5, 48_000 * 6) < 0.001);
    }
}
