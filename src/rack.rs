//! The Studio Effects and the guitars on a slot's recording: the same engines as live, the same sliders, run over the
//! recording as fast as the computer goes (slotfx.rs calls it). A slot is mono, so left and right are mixed.

use crate::{double, guitar, juno, leslie, melancholy, shimmer, sieve, studio, tapeecho, tube};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// 1..=9; the guitars follow. 0: none.
pub const STUDIO: [&str; 9] = ["Double", "Shimmer", "Leslie", "Wright", "Tube", "Abbey", "Juno Chorus", "Melancholy", "Sieve"];
pub const LAST: u8 = (STUDIO.len() + guitar::KINDS) as u8;

pub fn name(kind: u8) -> &'static str {
    match kind as usize { 0 => "", k if k <= STUDIO.len() => STUDIO[k - 1], k => guitar::NAMES[k - STUDIO.len() - 1] }
}

/// A slider: its name, where it lives, its least and most, how many steps make 1, its unit.
pub struct Param { pub name: &'static str, pub at: &'static AtomicU32, pub min: f32, pub max: f32, pub scale: f32, pub unit: &'static str, start: u32 }

/// The sliders of an effect (without a Level where it would do nothing: a slot stays as loud as it was).
pub fn params(kind: u8) -> Vec<Param> {
    let p = |name, at, max: f32, start| Param { name, at, min: 0.0, max, scale: 1.0, unit: "%", start };
    let u = |name, at, min, max, scale, unit, start| Param { name, at, min, max, scale, unit, start };
    match kind {
        1 => vec![u("Delay", &double::DELAY, 5.0, 50.0, 10.0, " ms", double::DEFAULTS[0]), u("Drift", &double::DRIFT, 0.0, 5.0, 10.0, " ms", double::DEFAULTS[1]), p("Level", &double::LEVEL, 150.0, double::DEFAULTS[2])],
        2 => vec![u("Space", &shimmer::SPACE, 1.0, 15.0, 10.0, " s", shimmer::DEFAULTS[0]), p("Shimmer", &shimmer::SHIMMER, 100.0, shimmer::DEFAULTS[1]),
                  u("Echo", &shimmer::ECHO, 0.0, 900.0, 1.0, " ms", shimmer::DEFAULTS[2]), p("Level", &shimmer::LEVEL, 150.0, shimmer::DEFAULTS[3])],
        3 => vec![p("Drive", &leslie::DRIVE, 100.0, leslie::DEFAULTS[0])],
        4 => vec![p("Speed", &tapeecho::SPEED, 100.0, tapeecho::DEFAULTS[0]), p("Swell", &tapeecho::SWELL, 100.0, tapeecho::DEFAULTS[1]), p("Wear", &tapeecho::WEAR, 100.0, tapeecho::DEFAULTS[2]), p("Echo", &tapeecho::ECHO, 100.0, tapeecho::DEFAULTS[3])],
        5 => vec![p("Input", &tube::INPUT, 100.0, tube::DEFAULTS[0]), p("Recovery", &tube::RECOVERY, 100.0, tube::DEFAULTS[1]), p("Warmth", &tube::WARMTH, 100.0, tube::DEFAULTS[2]), p("Mix", &tube::MIX, 100.0, tube::DEFAULTS[3])],
        6 => vec![p("Tape", &studio::TAPE, 100.0, studio::DEFAULTS[0]), p("Compress", &studio::COMPRESS, 100.0, studio::DEFAULTS[1]), p("Chamber", &studio::CHAMBER, 100.0, studio::DEFAULTS[2]), p("Echo", &studio::ECHO, 100.0, studio::DEFAULTS[3])],
        7 => vec![p("Mix", &juno::MIX, 150.0, juno::DEFAULTS[1]), p("Dry", &juno::DRY, 100.0, juno::DEFAULTS[2])],
        8 => vec![p("Nostalgia", &melancholy::NOSTALGIA, 100.0, melancholy::DEFAULTS[0]), p("Fragile", &melancholy::FRAGILE, 100.0, melancholy::DEFAULTS[1]), p("Distance", &melancholy::DISTANCE, 100.0, melancholy::DEFAULTS[2]), p("Memory", &melancholy::MEMORY, 100.0, melancholy::DEFAULTS[3])],
        9 => ["Threshold", "Tilt", "Sharp", "Attack", "Release", "Low", "High", "Mix"].into_iter().zip([(&sieve::THRESHOLD, 0), (&sieve::TILT, 1), (&sieve::SHARP, 2), (&sieve::ATTACK, 3),
                  (&sieve::RELEASE, 4), (&sieve::LOW, 0), (&sieve::HIGH, 100), (&sieve::MIX, 100)]).enumerate().map(|(i, (n, (a, d)))| p(n, a, 100.0, if i < 5 { sieve::DEFAULTS[d] } else { d as u32 })).collect(),
        k if k > 9 && k <= LAST => { let g = k as usize - 10; (0..4).map(|i| Param { unit: "", ..p(crate::GUITAR_SLIDERS[g][i].0, &guitar::SLIDERS[g][i], 100.0, guitar::DEFAULTS[g][i]) }).collect() }
        _ => vec![],
    }
}

pub fn switches(kind: u8) -> Vec<(&'static str, &'static AtomicBool, bool)> {
    match kind {
        3 => vec![("Fast", &leslie::FAST, false)],
        4 => vec![("S", &tapeecho::HEADS[0], true), ("M", &tapeecho::HEADS[1], false), ("L", &tapeecho::HEADS[2], true)],
        9 => vec![("Auto", &sieve::AUTO, false), ("Delta", &sieve::DELTA, false)],
        _ => vec![],
    }
}

/// Back to where they start.
pub fn reset(kind: u8) {
    for p in params(kind) { p.at.store(p.start, Relaxed) }
    for (_, a, on) in switches(kind) { a.store(on, Relaxed) }
}

/// Where the sliders and switches stand now: a change of any is a change of the sound.
pub fn stand(kind: u8) -> [u32; 10] {
    let mut s = [0; 10];
    for (i, p) in params(kind).iter().enumerate() { s[i] = p.at.load(Relaxed) }
    for (i, (_, a, _)) in switches(kind).iter().enumerate() { s[9] |= (a.load(Relaxed) as u32) << i }
    if kind == 7 { s[9] = juno::MODE.load(Relaxed) }
    s
}

/// The recording through it, the same length. The engines run at twice the slot's 22 kHz: their filters are made for
/// the 44 kHz a computer plays at.
pub fn run(kind: u8, x: &[f32], sr: f32) -> Vec<f32> {
    let rate = sr * 2.0;
    let mid = |(l, r): (f32, f32)| (l + r) * 0.5;
    let mut late = 0;                                   // (samples the engine itself is behind)
    let mut f: Box<dyn FnMut(f32) -> f32> = match kind {
        1 => { let mut e = double::Adt::new(rate); Box::new(move |x| x + e.next(x) * double::LEVEL.load(Relaxed) as f32 / 100.0) }
        2 => { let mut e = shimmer::Engine::new(rate); Box::new(move |x| x + mid(e.next(x)) * shimmer::LEVEL.load(Relaxed) as f32 / 100.0) }
        3 => { let mut e = leslie::Cabinet::new(rate); Box::new(move |x| e.next(x).0) }          // (one microphone: the sweep is heard in mono)
        4 => { let mut e = tapeecho::Machine::new(rate); Box::new(move |x| mid(e.next(x))) }
        5 => { let mut e = tube::Desk::new(rate); Box::new(move |x| mid(e.next(x))) }
        6 => { let mut e = studio::Desk::new(rate); Box::new(move |x| mid(e.next(x))) }
        7 => { let mut e = juno::Chorus::new(rate); Box::new(move |x| e.next(x).0) }             // (left: dry + copy; mixed, the copy would cancel)
        8 => { let mut e = melancholy::Mood::new(rate); Box::new(move |x| mid(e.next(x))) }
        9 => { late = 2048; let mut e = sieve::Gate::new(rate); Box::new(move |x| e.next(x).0) }
        k if k > 9 && k <= LAST => { let mut e = guitar::Rig::new(k as usize - 10, rate); Box::new(move |x| mid(e.next(x))) }
        _ => return x.to_vec(),
    };
    let mut out = Vec::with_capacity(x.len() * 2 + late);
    for i in 0..x.len() + late / 2 {
        let at = |i: usize| x.get(i).copied().unwrap_or(0.0);
        out.push(f(at(i)));
        out.push(f((at(i) + at(i + 1)) * 0.5));
    }
    let o = &out[late..];
    // (down to the slot's speed: what it can't hold is softened first)
    let at = |i: usize| o[i.min(o.len() - 1)];
    (0..x.len()).map(|i| { let j = 2 * i; let v = 0.25 * at(j.max(1) - 1) + 0.5 * at(j) + 0.25 * at(j + 1); if v.is_finite() { v } else { 0.0 } }).collect()
}

/// How the Studio Effects follow each other, as on a pedal board: cleaned first, then (the guitars and) the tube, the
/// movement, the tape and desk, and the big spaces last.
const ORDER: [u8; 8] = [5, 1, 7, 3, 8, 6, 4, 2];

pub fn on(mask: u32, kind: u8) -> bool { mask >> kind & 1 == 1 }

/// Where the sliders of everything picked stand, in one number: any change of them changes it.
pub fn stand_all(mask: u32) -> u32 {
    (1..=LAST).filter(|k| on(mask, *k)).flat_map(|k| std::iter::once(k as u32).chain(stand(k))).fold(if mask == 0 { 0 } else { 0x811c_9dc5 }, |h, v| (h ^ v).wrapping_mul(0x0100_0193))
}

/// The recording through everything picked: the guitars side by side and mixed (as live), the rest one after another,
/// each fed as loud as the recording was.
pub fn run_all(mask: u32, x: &[f32], sr: f32) -> Vec<f32> {
    let peak = |y: &[f32]| y.iter().fold(0f32, |m, v| m.max(v.abs()));
    let was = peak(x);
    let fit = |mut y: Vec<f32>| { let p = peak(&y); if p > 1e-6 { y.iter_mut().for_each(|v| *v *= was / p) } y };
    let mut y = if on(mask, 9) { fit(run(9, x, sr)) } else { x.to_vec() };
    let g: Vec<u8> = (10..=LAST).filter(|k| on(mask, *k)).collect();
    if !g.is_empty() {
        let each: Vec<Vec<f32>> = std::thread::scope(|s| {
            let y = &y;
            let t: Vec<_> = g.iter().map(|&k| s.spawn(move || run(k, y, sr))).collect();
            t.into_iter().filter_map(|t| t.join().ok()).collect()
        });
        let mut sum = vec![0f32; y.len()];
        for e in each { sum.iter_mut().zip(e).for_each(|(a, b)| *a += b) }
        y = fit(sum);
    }
    for k in ORDER { if on(mask, k) { y = fit(run(k, &y, sr)) } }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The effects' own tests move the same sliders: one at a time, and every slider back where it starts.
    fn alone() -> [std::sync::MutexGuard<'static, ()>; 8] {
        let g = [&leslie::tests::TURN, &sieve::tests::TURN, &tube::tests::TURN, &tapeecho::tests::TURN, &shimmer::tests::ONE, &studio::tests::TURN, &melancholy::tests::TURN, &guitar::tests::TURN].map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
        for k in 1..=LAST { reset(k) }
        g
    }

    #[test]
    fn every_one_changes_the_sound_and_none_breaks_it() {
        let _g = alone();
        let sr = 22050.0;
        let x: Vec<f32> = (0..28000).map(|i| { let t = i as f32 / sr; (t * 2.0 * std::f32::consts::TAU).sin().abs() * 0.4 * (t * 1500.0 * std::f32::consts::TAU).sin() }).collect();
        for k in 1..=LAST {
            let t = std::time::Instant::now();
            let y = run(k, &x, sr);
            let (peak, diff) = (y.iter().fold(0f32, |m, v| m.max(v.abs())), x.iter().zip(&y).map(|(a, b)| (a - b).abs()).sum::<f32>() / x.len() as f32);
            println!("{:12} peak {peak:.2} change {diff:.3} in {:.0} ms", name(k), t.elapsed().as_secs_f32() * 1000.0);
            assert!(y.len() == x.len() && y.iter().all(|v| v.is_finite()), "{}", name(k));
            assert!(peak > 0.02 && diff > 0.002, "{}: peak {peak} change {diff}", name(k));
        }
        assert_eq!(params(10).len(), 4);
        assert_eq!(name(LAST), "Pete");
    }

    #[test]
    fn any_combination_is_heard_and_stays_whole() {
        let _g = alone();
        let sr = 22050.0;
        let x: Vec<f32> = (0..28000).map(|i| { let t = i as f32 / sr; (t * 2.0 * std::f32::consts::TAU).sin().abs() * 0.4 * (t * 1500.0 * std::f32::consts::TAU).sin()
            + 0.02 * ((i as u32).wrapping_mul(2_654_435_761).wrapping_mul(i as u32 ^ 0x5bd1) as f32 / u32::MAX as f32 - 0.5) }).collect();   // (a little hiss: Sieve's work)
        let peak = |y: &[f32]| y.iter().fold(0f32, |m, v| m.max(v.abs()));
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.len() as f32;
        // every pair: finite, as loud as before, and not the same as either alone
        let one: Vec<Vec<f32>> = (1..=LAST).map(|k| run_all(1 << k, &x, sr)).collect();
        for a in 1..=LAST { for b in a + 1..=LAST {
            let y = run_all(1 << a | 1 << b, &x, sr);
            assert!(y.len() == x.len() && y.iter().all(|v| v.is_finite()) && (peak(&y) - peak(&x)).abs() < 0.01, "{} + {}", name(a), name(b));
            assert!(diff(&y, &one[a as usize - 1]) > 0.001 && diff(&y, &one[b as usize - 1]) > 0.001, "{} + {}: one isn't heard", name(a), name(b));
        } }
        let t = std::time::Instant::now();
        let y = run_all((1 << (LAST + 1)) - 2, &x, sr);
        println!("ALL TOGETHER in {:.0} ms, peak {:.2}", t.elapsed().as_secs_f32() * 1000.0, peak(&y));
        assert!(y.iter().all(|v| v.is_finite()) && (peak(&y) - peak(&x)).abs() < 0.01);
        assert_eq!(stand_all(0), 0);
        assert_ne!(stand_all(2), stand_all(4));
    }
}
