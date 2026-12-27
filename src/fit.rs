//! Any sound made small enough for one of SLOOP's sample slots: one channel, some of its keys, a lower quality only
//! if it must, the middle repeating while a key is held. (slotfx.rs reads, plays and writes slots.)

use crate::slotfx::{crc32, encode_at, DATA, ZLEN, ZONES};
use std::path::PathBuf;

/// Sound data a slot holds (80 KiB less its header), at two samples a byte.
pub const ROOM: usize = 81_920 - DATA;
const BEST: f32 = 22_050.0;
const LOUD: f32 = 30_000.0 / 32_768.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Source { /** one of Big Screen's sounds, by id */ Sound(String), /** the Sampler's 16 pads */ Pads, /** a real bird, 1..27 */ Bird(u8), /** eight of them, a key each */ Birds, File(PathBuf) }

/// One recording at its own quality: its key, and for a pad the only key that plays it.
pub struct Take { pub x: Vec<f32>, pub rate: f32, pub key: u8 }

/// A sound as it came, before it's made to fit.
pub struct Whole { pub name: String, pub takes: Vec<Take>, /** each take on one key only */ pub kit: bool, /** every key the sound has */ pub keys: usize }

/// What's asked: 0 or None is "you choose".
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Want { pub keys: usize, pub rate: u32, pub holds: Option<bool> }

/// What was chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Made { pub raw: Vec<u8>, pub keys: usize, pub rate: u32, pub holds: bool, pub says: String }

pub fn trim(mut x: Vec<f32>, rate: f32) -> Vec<f32> {
    let top = x.iter().fold(0f32, |m, v| m.max(v.abs()));
    let on = |v: &f32| v.abs() > top * 0.01;
    let a = x.iter().position(on).unwrap_or(0).saturating_sub((rate * 0.004) as usize);
    let b = x.iter().rposition(on).map_or(x.len(), |b| (b + (rate * 0.03) as usize).min(x.len()));
    x.truncate(b);
    x.drain(..a.min(b));
    x
}

/// Reads or plays the sound, all of it (a second or two: on a thread of its own).
pub fn load(s: &Source) -> Result<Whole, String> {
    match s {
        Source::Sound(id) => {
            let (takes, keys) = crate::mellotron::takes(id).ok_or("This sound couldn't be played.")?;
            let takes: Vec<Take> = takes.into_iter().map(|(key, x, rate)| Take { x: trim(x, rate), rate, key }).filter(|t| t.x.len() > 2000).collect();
            if takes.is_empty() { return Err("This sound made nothing to record.".into()) }
            let name = id.strip_prefix("rich:").and_then(|p| crate::rich::GM.get(p.parse::<usize>().ok()?)).map_or_else(|| crate::mellotron::label_of(id), |n| n.to_string());
            Ok(Whole { name, takes, kit: false, keys })
        }
        Source::Pads => {
            let takes: Vec<Take> = crate::sampler::pads().into_iter().map(|(i, x, rate)| Take { x: trim(x, rate), rate, key: 48 + i as u8 }).filter(|t| t.x.len() > 64).collect();
            if takes.is_empty() { return Err("The Sampler's pads are empty.".into()) }
            Ok(Whole { name: "Pads".into(), keys: takes.len(), takes, kit: true })
        }
        Source::Bird(n) => {
            let (x, rate) = crate::birds::dir().and_then(|d| crate::birds::read_wav(&d.join(format!("{n:02}.wav")))).ok_or("This bird isn't on this computer.")?;
            Ok(Whole { name: bird_name(*n), takes: vec![Take { x: trim(x, rate as f32), rate: rate as f32, key: 60 }], kit: false, keys: 1 })
        }
        Source::Birds => {
            let d = crate::birds::dir().ok_or("The birds aren't on this computer.")?;
            let takes = EIGHT.iter().enumerate().map(|(i, n)| crate::birds::read_wav(&d.join(format!("{n:02}.wav"))).map(|(x, rate)| Take { x: trim(x, rate as f32), rate: rate as f32, key: 60 + i as u8 })).collect::<Option<Vec<_>>>().ok_or("The birds aren't on this computer.")?;
            Ok(Whole { name: "BIRDS".into(), takes, kit: true, keys: 8 })
        }
        Source::File(p) => {
            let (x, rate) = crate::analyze::mono(p)?;
            if x.iter().all(|v| v.abs() < 1e-4) { return Err("There's only silence in this file.".into()) }
            Ok(Whole { name: p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), takes: vec![Take { x: trim(x, rate as f32), rate: rate as f32, key: 60 }], kit: false, keys: 1 })
        }
    }
}

/// The most a slot holds at its lowest quality: a recording of the FM-1 stops by itself there.
pub const LONGEST: f32 = (ROOM * 2) as f32 / 11_025.0;

/// The FM-1 being recorded over USB: all its tracks together, as they sound (one slot for several tracks).
pub struct Rec { heard: std::sync::Arc<std::sync::Mutex<Vec<f32>>>, rate: f32, _s: crate::slotfx::Quiet }
impl Rec {
    pub fn start() -> Result<Rec, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let d = cpal::default_host().input_devices().ok().and_then(|mut d| d.find(|d| d.name().is_ok_and(|n| crate::scope::is_fm1(&n)))).ok_or("This FM-1 sends no sound to this computer over USB.")?;
        let c = d.default_input_config().map_err(|_| "Can't hear the FM-1's USB sound.")?;
        let (rate, ch) = (c.sample_rate().0 as f32, (c.channels() as usize).max(1));
        let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        // (it starts with the first sound, and never grows past what a slot holds)
        let most = (LONGEST * rate) as usize;
        let h = heard.clone();
        let mut put = move |f: f32| { let mut v = h.lock().unwrap(); if (!v.is_empty() || f.abs() > 0.004) && v.len() < most { v.push(f) } };
        let k = ch as f32;
        let s = match c.sample_format() {
            cpal::SampleFormat::F32 => d.build_input_stream(&c.config(), move |x: &[f32], _: &_| for f in x.chunks(ch) { put(f.iter().sum::<f32>() / k) }, |_| {}, None),
            cpal::SampleFormat::I16 => d.build_input_stream(&c.config(), move |x: &[i16], _: &_| for f in x.chunks(ch) { put(f.iter().map(|v| *v as f32 / 32768.0).sum::<f32>() / k) }, |_| {}, None),
            cpal::SampleFormat::I32 => d.build_input_stream(&c.config(), move |x: &[i32], _: &_| for f in x.chunks(ch) { put(f.iter().map(|v| *v as f32 / 2_147_483_648.0).sum::<f32>() / k) }, |_| {}, None),
            _ => return Err("The FM-1's USB sound is in a form this can't read.".into()),
        }.map_err(|_| "Can't hear the FM-1's USB sound (is the microphone allowed?).")?;
        s.play().map_err(|_| "Can't hear the FM-1's USB sound.")?;
        Ok(Rec { heard, rate, _s: crate::slotfx::Quiet(s) })
    }
    pub fn secs(&self) -> f32 { self.heard.lock().unwrap().len() as f32 / self.rate }
    pub fn full(&self) -> bool { self.secs() >= LONGEST - 0.05 }
    pub fn stop(self) -> Result<Whole, String> {
        let x = trim(std::mem::take(&mut *self.heard.lock().unwrap()), self.rate);
        if (x.len() as f32) < self.rate * 0.1 { return Err("The FM-1 made no sound.".into()) }
        Ok(Whole { name: "FM-1 mix".into(), takes: vec![Take { x, rate: self.rate, key: 60 }], kit: false, keys: 1 })
    }
}

/// Loon, Kokako, Cuckoo, Bellbird, Wood Thrush, Musician Wren, Nightingale, Cardinal (slots.rs names their keys)
const EIGHT: [u8; 8] = [14, 3, 26, 7, 4, 1, 5, 22];

pub fn bird_name(n: u8) -> String {
    static N: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let v = N.get_or_init(|| crate::birds::dir().and_then(|d| std::fs::read(d.join("names.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    v[n.to_string()]["en"].as_str().map_or(format!("Bird {n}"), |s| s.to_string())
}

/// At another quality: what the new one can't hold is taken off first (a windowed sinc).
fn resample(x: &[f32], from: f32, to: f32, most: usize) -> Vec<f32> {
    if (from - to).abs() < 0.5 { return x[..x.len().min(most)].to_vec() }
    let step = from as f64 / to as f64;
    let cut = (1.0 / step).min(1.0) * 0.94;
    let half = (14.0 / cut).ceil();
    let n = ((x.len() as f64 / step) as usize).min(most);
    (0..n).map(|i| {
        let c = i as f64 * step;
        let (a, b) = ((c - half).ceil().max(0.0) as usize, ((c + half) as usize).min(x.len() - 1));
        (a..=b).map(|j| {
            let d = j as f64 - c;
            let t = std::f64::consts::PI * d;
            let s = if d.abs() < 1e-9 { cut } else { (t * cut).sin() / t };
            x[j] as f64 * s * (0.5 + 0.5 * (t / half).cos())
        }).sum::<f64>() as f32
    }).collect()
}

/// Dies away while its key is held (a piano, a bell), so repeating would be wrong.
fn dies(t: &Take) -> bool {
    let at = |a: f32, b: f32| { let r = |s: f32| ((s * t.rate) as usize).min(t.x.len()); let y = &t.x[r(a)..r(b)]; if y.is_empty() { 0.0 } else { (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt() } };
    at(1.5, 1.8) < 0.6 * at(0.15, 0.45)
}

/// The part to repeat in the first `n` samples: its end is where the sound looks most like it does before the start.
fn ring(x: &[f32], n: usize, rate: f32) -> (usize, usize) {
    let tail = (rate * 0.05) as usize;
    let a = (n as f32 * 0.32) as usize;
    let m = ((rate * 0.03) as usize).min(a);
    let last = n - tail - 1;
    let from = a + (last - a) * 3 / 4;
    let p = &x[a - m..a];
    let pp: f32 = p.iter().map(|v| v * v).sum::<f32>() + 1e-9;
    let mut best = (f32::MIN, last);
    for b in from..=last {
        let q = &x[b + 1 - m..=b];
        let (pq, qq) = p.iter().zip(q).fold((0f32, 1e-9f32), |s, (u, v)| (s.0 + u * v, s.1 + v * v));
        let r = pq / (pp * qq).sqrt();
        if r > best.0 { best = (r, b) }
    }
    (a, best.1)
}

/// The sound made to fit one slot.
pub fn make(w: &Whole, want: Want) -> Made {
    let holds = !w.kit && w.takes.len() > 1 && want.holds.unwrap_or_else(|| w.takes.iter().filter(|t| dies(t)).count() * 2 < w.takes.len());
    // its keys, spread over what it has
    let many = if w.kit || w.takes.len() == 1 { w.takes.len() } else { match want.keys { 0 => if holds { 8 } else { 6 }, k => k } }.min(w.takes.len()).min(16);
    let picked: Vec<&Take> = if many == w.takes.len() { w.takes.iter().collect() } else { (0..many).map(|i| &w.takes[(i * (w.takes.len() - 1) + (many - 1) / 2) / (many - 1).max(1)]).collect() };
    let room = ROOM * 2 - 2 * many;                                     // (samples; each recording may waste half a byte)
    let secs: f32 = picked.iter().map(|t| t.x.len() as f32 / t.rate).sum();
    let own = picked.iter().map(|t| t.rate).fold(0f32, f32::max).min(BEST);
    // the best quality it all fits at, down to 11 kHz; below that it's cut instead
    let rate = if want.rate > 0 { (want.rate as f32).min(own) }
        else if holds { own }
        else if many > 1 && !w.kit { own.min(16_000.0) }
        else { [BEST, 17_640.0, 14_700.0, 11_025.0].into_iter().filter(|r| *r <= own).find(|r| secs * r <= room as f32).unwrap_or(own.min(11_025.0)) };
    // how long each may be: the short ones whole, the long ones cut alike
    let long: Vec<usize> = picked.iter().map(|t| (t.x.len() as f32 / t.rate * rate) as usize).collect();
    let cap = {
        let mut s = long.clone();
        s.sort_unstable();
        let (mut left, mut cap) = (room, usize::MAX);
        for (i, n) in s.iter().enumerate() { let share = left / (s.len() - i); if *n > share { cap = share; break } left -= n }
        cap
    };
    let mut cut = false;
    let mut made: Vec<(u8, Vec<f32>, Option<(usize, usize)>)> = picked.iter().map(|t| {
        let mut x = resample(&t.x, t.rate, rate, cap & !1);
        let n = x.len();
        if holds && n as f32 > rate * 0.3 {
            let (a, b) = ring(&x, n, rate);
            x.truncate((b + 1 + (rate * 0.05) as usize).min(n));
            let d = x.clone();
            let m = ((rate * 0.035) as usize).min((b - a) / 2).min(a);
            for i in 0..m { let u = (i + 1) as f32 / m as f32; x[b + 1 - m + i] = d[b + 1 - m + i] * (1.0 - u) + d[a - m + i] * u }
            let end = x.len() - 1 - b;
            for i in 0..end { x[b + 1 + i] = d[a + i] * (1.0 - i as f32 / end as f32) }
            (0, x, Some((a, b)))
        } else {
            let whole = n as f32 + 4.0 >= t.x.len() as f32 / t.rate * rate;
            cut |= !whole;
            let f = ((rate * if whole { 0.01 } else { 0.25 }) as usize).min(n);
            for i in 0..f { x[n - 1 - i] *= i as f32 / f as f32 }
            (0, x, None)
        }
    }).collect();
    for (m, t) in made.iter_mut().zip(&picked) { m.0 = t.key }
    let top = made.iter().flat_map(|m| m.1.iter()).fold(1e-6f32, |m, v| m.max(v.abs()));
    let mut raw = vec![0u8; DATA];
    raw[480..].fill(0xFF);
    raw[..4].copy_from_slice(b"FSMP");
    (raw[4], raw[6]) = (1, made.len() as u8);
    // (eight letters fit: a longer name goes without its spaces, AIKGRAND rather than AIK GRAN)
    let name: Vec<u8> = w.name.to_uppercase().bytes().filter(|c| c.is_ascii_alphanumeric() || *c == b' ' || *c == b'-').collect();
    for (i, c) in name.iter().filter(|c| name.len() <= 8 || **c != b' ').take(8).enumerate() { raw[8 + i] = *c }
    if raw[8] == 0 { raw[8..13].copy_from_slice(b"SOUND") }
    for i in 0..made.len() {
        let (key, x, r) = &made[i];
        let x: Vec<f32> = x.iter().map(|v| v / top * LOUD).collect();
        let (b, at) = encode_at(&x, r.map_or(0, |r| r.0));
        let mid = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
        let (lo, hi) = if w.kit { (*key, *key) } else { (if i == 0 { 0 } else { mid(made[i - 1].0, *key) + 1 }, if i + 1 == made.len() { 127 } else { mid(*key, made[i + 1].0) }) };
        let z = ZONES + i * ZLEN;
        let (a, e) = r.unwrap_or((0, x.len() - 1));
        for (k, v) in [(raw.len() - DATA) as u32, x.len() as u32, a as u32, e as u32, (rate / 44_100.0 * 65_536.0).round() as u32].iter().enumerate() { raw[z + k * 4..z + k * 4 + 4].copy_from_slice(&v.to_le_bytes()) }
        raw[z + 20..z + 22].copy_from_slice(&(*key as i16 * 16).to_le_bytes());
        raw[z + 22..z + 24].copy_from_slice(&at.0.to_le_bytes());
        (raw[z + 24], raw[z + 25], raw[z + 26], raw[z + 27]) = (at.1, lo, hi, if r.is_some() { 2 } else { 0 });
        raw.extend(b);
    }
    let n = (raw.len() - DATA) as u32;
    raw[16..20].copy_from_slice(&n.to_le_bytes());
    let c = crc32(&raw[DATA..]);
    raw[20..24].copy_from_slice(&c.to_le_bytes());
    // what was done, in plain words
    let mut p = vec![];
    if many < w.keys { p.push(format!("{many} of its {} keys (the others are played from the nearest)", w.keys)) }
    if rate + 1.0 < picked.iter().map(|t| t.rate).fold(0f32, f32::max) { p.push(format!("{:.0} kHz", rate / 1000.0)) }
    if holds { p.push("the middle repeats while a key is held".into()) }
    if cut { let s = made.iter().map(|m| m.1.len()).max().unwrap_or(0) as f32 / rate; p.push(format!("cut to {s:.1} seconds")) }
    let says = if p.is_empty() { "It fits as it is.".into() } else { format!("Made to fit: {}.", p.join(", ")) };
    Made { raw, keys: many, rate: rate as u32, holds, says }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slotfx::Slot;
    fn tone(key: u8, secs: f32, fall: f32) -> Take {
        let hz = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
        Take { x: (0..(secs * 44_100.0) as usize).map(|i| { let t = i as f32 / 44_100.0; (t * 60.0).min(1.0) * (-t * fall).exp() * 0.5 * ((hz * t * std::f32::consts::TAU).sin() + 0.4 * (2.0 * hz * t * std::f32::consts::TAU).sin()) }).collect(), rate: 44_100.0, key }
    }
    fn whole(n: u8, secs: f32, fall: f32) -> Whole { Whole { name: "Test tone".into(), takes: (0..n).map(|i| tone(43 + i * 2, secs, fall)).collect(), kit: false, keys: 35 } }

    #[test]
    fn whatever_is_asked_fits_and_reads_back() {
        for (n, fall) in [(16u8, 0.0), (16, 3.0), (1, 0.0)] { for keys in [0, 4, 8, 12, 16] { for rate in [0, 11_025, 16_000, 22_050] { for holds in [None, Some(true), Some(false)] {
            let m = make(&whole(n, 4.0, fall), Want { keys, rate, holds });
            assert!(m.raw.len() <= 81_920, "{} bytes", m.raw.len());
            let s = Slot::read(m.raw).expect("SLOOP's form");
            assert_eq!(s.pcm.len(), m.keys);
            assert_eq!(s.once(), !m.holds);
            assert!(s.pcm.iter().all(|p| p.iter().any(|v| v.abs() > 0.05)));
        } } } }
        let m = make(&whole(16, 4.0, 0.0), Want::default());
        assert!(m.holds && m.keys == 8, "a steady sound repeats");
        assert!(!make(&whole(16, 4.0, 3.0), Want::default()).holds, "one that dies away doesn't");
    }

    #[test]
    fn a_short_sound_is_left_alone_and_pads_get_a_key_each() {
        let mut w = whole(1, 1.0, 0.0);
        w.keys = 1;
        assert_eq!(make(&w, Want::default()).rate, 22_050);
        let k = Whole { name: "Pads".into(), takes: (0..16).map(|i| Take { key: 48 + i, ..tone(60, if i < 14 { 0.2 } else { 6.0 }, 0.0) }).collect(), kit: true, keys: 16 };
        let m = make(&k, Want::default());
        assert!(m.raw.len() <= 81_920 && m.keys == 16);
        for i in 0..16 { let z = &m.raw[ZONES + i * ZLEN..]; assert_eq!((z[25], z[26]), (48 + i as u8, 48 + i as u8)) }
        let n = |i: usize| u32::from_le_bytes(m.raw[ZONES + i * ZLEN + 4..ZONES + i * ZLEN + 8].try_into().unwrap());
        assert!(n(0) as f32 > 0.19 * m.rate as f32, "the short pads stay whole");
        assert!(n(15) > n(0) * 2);
    }

    /// The pitch stays: a 440 Hz key is 440 Hz after the change of quality, and where it repeats.
    #[test]
    fn the_pitch_is_kept() {
        let w = Whole { name: "A".into(), takes: vec![tone(69, 3.0, 0.0), tone(72, 3.0, 0.0)], kit: false, keys: 2 };
        let m = make(&w, Want { rate: 11_025, ..Default::default() });
        let s = Slot::read(m.raw).unwrap();
        let y = s.held(0, s.pcm[0].clone());
        let up = y[2000..22_000].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (20_000.0 / 11_025.0);
        assert!((up - 440.0).abs() < 3.0, "{up} Hz");
    }

    /// Every sound on this computer: cargo test --release every_sound_here -- --ignored --nocapture
    #[test]
    #[ignore]
    fn every_sound_here() {
        let mut all: Vec<Source> = crate::mellotron::installed().into_iter().map(Source::Sound).collect();
        all.push(Source::Pads);
        all.extend((1..=27).map(Source::Bird));
        for s in all {
            let t = std::time::Instant::now();
            match load(&s) {
                Ok(w) => { let m = make(&w, Want::default()); let ok = m.raw.len() <= 81_920 && Slot::read(m.raw.clone()).is_some(); println!("{:18} {:5} B {} {:.1} s  {}", w.name, m.raw.len(), if ok { "ok" } else { "BAD" }, t.elapsed().as_secs_f32(), m.says); assert!(ok) }
                Err(e) => println!("{s:?}: {e}"),
            }
        }
    }
}
