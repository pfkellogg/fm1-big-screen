//! Effects on a SLOOP sample slot, where it lives (the debugger's Slots info): the slot is read from the FM-1, its
//! recordings play round and round on this computer while the knobs turn, and Save writes them back into the slot.
//! The effects always start from the original recording, kept on disk (settings/slots/) before anything is written.
use cpal::traits::{DeviceTrait, StreamTrait};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---- a slot: 512 bytes of header, then IMA ADPCM (firmware/src/eng_sample.c) -----------------------------------------

pub const DATA: usize = 512;
pub const ZONES: usize = 32;
pub const ZLEN: usize = 28;

fn u32_at(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }

pub fn crc32(b: &[u8]) -> u32 {
    !b.iter().fold(!0u32, |mut c, &x| {
        c ^= x as u32;
        for _ in 0..8 { c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 } }
        c
    })
}

const STEP: [i32; 89] = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282,
    1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442,
    11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767];
const NEXT: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// One 4-bit code taken: the predictor and the step moved on, as SLOOP does it.
fn turn(code: i32, p: &mut i32, i: &mut i32) {
    let s = STEP[*i as usize];
    let mut d = s >> 3;
    if code & 4 != 0 { d += s }
    if code & 2 != 0 { d += s >> 1 }
    if code & 1 != 0 { d += s >> 2 }
    *p = (if code & 8 != 0 { *p - d } else { *p + d }).clamp(-32768, 32767);
    *i = (*i + NEXT[(code & 7) as usize]).clamp(0, 88);
}

fn decode(b: &[u8], n: usize) -> Vec<f32> {
    let (mut p, mut i) = (0, 0);
    (0..n).map(|k| { turn((b[k / 2] >> (4 * (k & 1)) & 15) as i32, &mut p, &mut i); p as f32 / 32768.0 }).collect()
}

fn encode(x: &[f32]) -> Vec<u8> { encode_at(x, 0).0 }
/// Encoded, and where the decoder stands just before sample `ls` (the FM-1 goes back there each time a sound repeats).
pub fn encode_at(x: &[f32], ls: usize) -> (Vec<u8>, (i16, u8)) {
    let (mut p, mut i) = (0, 0);
    let mut at = (0i16, 0u8);
    let mut o = vec![0u8; x.len().div_ceil(2)];
    for (k, v) in x.iter().enumerate() {
        if k == ls { at = (p as i16, i as u8) }
        let s = STEP[i as usize];
        let mut d = (v * 32768.0).round().clamp(-32768.0, 32767.0) as i32 - p;
        let mut c = if d < 0 { d = -d; 8 } else { 0 };
        if d >= s { c |= 4; d -= s }
        if d >= s >> 1 { c |= 2; d -= s >> 1 }
        if d >= s >> 2 { c |= 1 }
        turn(c, &mut p, &mut i);
        o[k / 2] |= (c as u8) << (4 * (k & 1));
    }
    (o, at)
}

/// One recording of a slot: its place, its samples a second, and the part that repeats while a key is held (first and
/// last sample; what follows the last plays when the key is let go).
#[derive(Clone, Debug)]
struct Zone { off: usize, n: usize, rate: f32, root: i16, ring: Option<(usize, usize)>, keys: (u8, u8) }

/// A slot read and understood: its bytes, and its recordings as sound.
pub struct Slot { pub raw: Vec<u8>, zones: Vec<Zone>, pub pcm: Vec<Vec<f32>> }

impl Zone {
    /// Where it repeats, with these effects: a music style plays once.
    fn ring(&self, fx: &Fx) -> Option<(usize, usize)> { if fx.beat > 0 { None } else { self.ring } }
}

impl Slot {
    pub fn read(raw: Vec<u8>) -> Option<Slot> {
        if raw.len() < DATA || &raw[..4] != b"FSMP" || raw[4] != 1 { return None }
        let (nz, len) = (raw[6] as usize, u32_at(&raw, 16) as usize);
        if nz == 0 || nz > 16 || raw.len() != DATA + len || crc32(&raw[DATA..]) != u32_at(&raw, 20) { return None }
        let zones: Vec<Zone> = (0..nz).map(|i| {
            let z = &raw[ZONES + i * ZLEN..];
            Zone { off: u32_at(z, 0) as usize, n: u32_at(z, 4) as usize, rate: u32_at(z, 16) as f32 / 65536.0 * 44100.0,
                root: i16::from_le_bytes([z[20], z[21]]), ring: (z[27] != 0).then(|| (u32_at(z, 8) as usize, u32_at(z, 12) as usize)), keys: (z[25], z[26]) }
        }).collect();
        if zones.iter().any(|z| z.n < 64 || z.off + z.n.div_ceil(2) > len || z.ring.is_some_and(|(a, b)| a >= b || b >= z.n)) { return None }
        let pcm = zones.iter().map(|z| decode(&raw[DATA + z.off..], z.n)).collect();
        Some(Slot { raw, zones, pcm })
    }

    /// Its recordings play once (no part repeats while a key is held).
    pub fn once(&self) -> bool { self.zones.iter().all(|z| z.ring.is_none()) }
    /// The key a recording sits on, as "C4".
    pub fn note(&self, z: usize) -> String {
        let k = (self.zones[z].root as i32 + 8) / 16;
        format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][(k % 12) as usize], k / 12 - 1)
    }
    /// How a key held for two seconds and let go sounds (as it is, for one that plays once).
    pub fn held(&self, z: usize, x: Vec<f32>) -> Vec<f32> {
        let Some((a, b)) = self.zones[z].ring else { return x };
        let sr = self.zones[z].rate;
        let mut y = x[..=b].to_vec();
        while (y.len() as f32) < sr * 2.4 { y.extend_from_slice(&x[a..=b]) }
        y.truncate((sr * 2.4) as usize);
        let (n, f) = (y.len(), sr * 0.4);
        for (i, v) in y.iter_mut().enumerate() { *v *= ((n - i) as f32 / f).min(1.0) }
        y
    }
    /// Its recordings share the keyboard (not a kit, a key each): it can play a tune.
    pub fn tuneful(&self) -> bool { self.zones.len() > 1 && self.zones.iter().any(|z| z.keys.1 > z.keys.0) }
    /// A short tune, each note from the recording the FM-1 would take, with the effects in it; at 22,050 a second.
    fn tune(&self, fx: Option<&Fx>) -> Vec<f32> {
        const T: [(f32, f32, u8); 12] = [(0.0, 0.32, 57), (0.34, 0.32, 60), (0.68, 0.5, 62), (1.2, 0.2, 63), (1.42, 0.24, 62), (1.7, 0.24, 60), (1.96, 0.55, 57), (2.55, 0.28, 64), (2.85, 0.28, 67), (3.15, 1.4, 69), (3.15, 1.4, 57), (3.15, 1.4, 45)];
        let sr = 22_050.0;
        let mut out = vec![0f32; (sr * 4.7) as usize];
        let mut done: Vec<Option<Vec<f32>>> = vec![None; self.zones.len()];
        for (at, long, key) in T {
            let Some(i) = self.zones.iter().position(|z| (z.keys.0..=z.keys.1).contains(&key)) else { continue };
            let z = &self.zones[i];
            let x = done[i].get_or_insert_with(|| fx.map_or_else(|| self.pcm[i].clone(), |f| f.apply_ring(&self.pcm[i], z.rate, z.ring(f))));
            let ring = fx.map_or(z.ring, |f| z.ring(f));
            let up = key as f32 - z.root as f32 / 16.0 + fx.map_or(0, |f| f.v[PITCH]) as f32;
            let step = z.rate / sr * 2f32.powf(up / 12.0);
            let (mut p, from, off) = (0f32, (at * sr) as usize, (long * sr) as usize);
            for k in 0..off + (sr * 0.12) as usize {
                if let Some((a, b)) = ring { while p > b as f32 { p -= (b - a + 1) as f32 } }
                let j = p as usize;
                if j + 1 >= x.len() || from + k >= out.len() { break }
                let next = match ring { Some((a, b)) if j == b => x[a], _ => x[j + 1] };
                let env = if k < off { 1.0 } else { 1.0 - (k - off) as f32 / (sr * 0.12) };
                out[from + k] += (x[j] + (next - x[j]) * (p - j as f32)) * env;
                p += step;
            }
        }
        let top = out.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
        out.iter_mut().for_each(|v| *v *= 0.8 / top);
        out
    }
    fn rate(&self, z: usize) -> f32 { self.zones[z].rate }

    /// The slot with the effects in it: the same recordings, lengths and keys.
    pub fn with(&self, fx: &Fx) -> Vec<u8> {
        let mut raw = self.raw.clone();
        for (i, z) in self.zones.iter().enumerate() {
            let (b, at) = encode_at(&fx.apply_ring(&self.pcm[i], z.rate, z.ring(fx)), z.ring(fx).map_or(0, |r| r.0));
            raw[DATA + z.off..DATA + z.off + b.len()].copy_from_slice(&b);
            if fx.beat > 0 { raw[ZONES + i * ZLEN + 27] = 0 }
            if z.ring(fx).is_some() {
                raw[ZONES + i * ZLEN + 22..ZONES + i * ZLEN + 24].copy_from_slice(&at.0.to_le_bytes());
                raw[ZONES + i * ZLEN + 24] = at.1;
            }
            let root = (z.root - fx.v[PITCH] as i16 * 16).clamp(0, 127 * 16);
            raw[ZONES + i * ZLEN + 20..ZONES + i * ZLEN + 22].copy_from_slice(&root.to_le_bytes());
        }
        let crc = crc32(&raw[DATA..]);
        raw[20..24].copy_from_slice(&crc.to_le_bytes());
        raw
    }
}

// ---- the effects -----------------------------------------------------------------------------------------------------

pub const ECHO: usize = 0;
pub const TIME: usize = 1;
pub const ROOM: usize = 2;
pub const CHORUS: usize = 3;
pub const DRIVE: usize = 4;
pub const DARK: usize = 5;
pub const THIN: usize = 6;
pub const PITCH: usize = 7;
pub const LENGTH: usize = 8;
/// The knobs: name, lowest, highest, at rest, what it does.
pub const KNOBS: [(&str, i32, i32, i32, &str); 9] = [
    ("ECHO", 0, 100, 0, "The song repeats, softer each time"),
    ("ECHO TIME", 60, 600, 220, "How long until each echo, in thousandths of a second"),
    ("ROOM", 0, 100, 0, "A big hall around it"),
    ("CHORUS", 0, 100, 0, "Wider and wavy, as if two sang"),
    ("DRIVE", 0, 100, 0, "Louder and rougher"),
    ("DARKER", 0, 100, 0, "The high part taken off, as if far away or under water"),
    ("THINNER", 0, 100, 0, "The low part taken off, as on an old radio"),
    ("PITCH", -12, 12, 0, "Higher or lower, in piano keys: higher is also faster"),
    ("LENGTH", 30, 100, 100, "How much of each song is kept. Shorter leaves room for the echo and the hall to ring"),
];
/// Where the music styles start in READY.
pub const MUSIC: usize = 9;
pub const READY: [(&str, Fx); 26] = [
    ("Canyon", Fx { v: [55, 260, 25, 0, 0, 10, 0, 0, 55], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    ("Cathedral", Fx { v: [0, 220, 75, 0, 0, 15, 0, 0, 60], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    ("Taj Mahal", Fx { v: [0, 220, 85, 0, 0, 0, 0, 0, 45], back: false, taj: true, rack: 0, set: 0, beat: 0 }),
    ("Arena", Fx { v: [38, 390, 60, 0, 0, 14, 0, 0, 55], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    ("Small club", Fx { v: [16, 85, 30, 0, 4, 14, 0, 0, 90], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    // a field with half a million people: the towers far away answer late, the amplifiers are a little too loud
    ("Woodstock", Fx { v: [45, 480, 32, 14, 16, 10, 12, 0, 60], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    ("Under water", Fx { v: [15, 300, 35, 70, 0, 72, 0, -3, 85], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    ("Old radio", Fx { v: [0, 220, 0, 0, 45, 25, 60, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 0 }),
    ("Backwards", Fx { v: [0, 220, 35, 0, 0, 0, 0, 0, 85], back: true, taj: false, rack: 0, set: 0, beat: 0 }),
    // the music styles: the sound played in the style's own rhythm (BEATS), from one key
    ("Reggae", Fx { v: [65, 500, 12, 0, 0, 15, 25, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 13 }),
    ("Reggaeton", Fx { v: [0, 220, 6, 0, 0, 8, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 6 }),
    ("Salsa", Fx { v: [0, 220, 10, 0, 0, 0, 10, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 0 }),
    ("Tango", Fx { v: [0, 220, 25, 0, 0, 10, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 1 }),
    ("Bolero", Fx { v: [0, 220, 18, 0, 0, 0, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 15 }),
    ("Waltz", Fx { v: [0, 220, 22, 0, 0, 0, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 5 }),
    ("Disco", Fx { v: [0, 220, 8, 30, 0, 0, 10, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 3 }),
    ("Rap", Fx { v: [0, 220, 0, 0, 8, 12, 0, -3, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 2 }),
    ("R&B", Fx { v: [0, 220, 14, 28, 0, 15, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 10 }),
    ("Soul", Fx { v: [0, 220, 10, 40, 6, 8, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 16 }),
    ("Jazz", Fx { v: [0, 220, 18, 0, 0, 10, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 11 }),
    ("Country", Fx { v: [25, 110, 0, 0, 0, 0, 12, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 4 }),
    ("Honky-tonk", Fx { v: [0, 220, 8, 60, 0, 0, 18, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 12 }),
    ("Rockabilly", Fx { v: [40, 120, 0, 0, 0, 0, 10, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 8 }),
    ("Heavy metal", Fx { v: [0, 220, 10, 0, 50, 25, 12, -5, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 7 }),
    ("Chamber music", Fx { v: [0, 220, 35, 12, 0, 8, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 9 }),
    ("Opera", Fx { v: [0, 220, 65, 35, 0, 5, 0, 0, 100], back: false, taj: false, rack: 0, set: 0, beat: 1 << 14 }),
];

/// A style's rhythm: seconds a step, how long each hit sounds, and its hits (step, loudness, semitones up).
pub struct Beat { step: f32, chop: f32, /** each hit rings on over the next one (else the next stops it) */ ring: bool, hits: &'static [(u8, f32, i8)] }
/// Salsa: the son clave, three and two. Tango: the habanera, short and strong. Rap: a stutter, then chops off the beat.
/// Disco: octaves bouncing in eighths. Country: boom-chicka, the bass going root and fifth. Waltz: three-four, one low and two high.
/// R&B: laid back, warm sevenths ringing. Jazz: a line that swings, with its blue note. Honky-tonk: a saloon piano, a
/// little out of tune (its CHORUS), the left hand striding. Reggae: a chop, and a dub echo off the beat (three sixteenths
/// at 90 BPM). Opera: a voice climbing to its high note. Bolero: the Spanish drum, louder and louder. Soul: a gospel answer.
/// Rockabilly: a walking bass that swings. Chamber music: broken notes ringing over each other.
/// Reggaeton: the dembow, boom-ch-boom-chick. Heavy metal: a power chord, then its low string galloping.
pub const BEATS: [Beat; 17] = [
    Beat { step: 0.105, chop: 0.24, ring: false, hits: &[(0, 1.0, 0), (3, 0.9, 12), (6, 1.0, 0), (10, 0.9, 12), (12, 1.0, 0)] },
    Beat { step: 0.13, chop: 0.16, ring: false, hits: &[(0, 1.0, 0), (3, 0.7, 7), (4, 0.85, 0), (6, 0.85, 7), (8, 1.0, 0), (11, 0.7, 7), (12, 0.9, 0)] },
    Beat { step: 0.085, chop: 0.2, ring: false, hits: &[(0, 1.0, 0), (1, 0.7, 0), (2, 0.85, 0), (6, 1.0, 0), (9, 0.75, 0), (10, 0.9, 0), (14, 1.0, -5), (17, 0.85, 0)] },
    Beat { step: 0.25, chop: 0.21, ring: false, hits: &[(0, 1.0, 0), (1, 0.75, 12), (2, 1.0, 0), (3, 0.75, 12), (4, 1.0, 0), (5, 0.75, 12), (6, 1.0, 0), (7, 0.75, 12)] },
    Beat { step: 0.11, chop: 0.17, ring: false, hits: &[(0, 1.0, 0), (2, 0.6, 12), (3, 0.45, 12), (4, 1.0, -5), (6, 0.6, 12), (7, 0.45, 12), (8, 1.0, 0), (10, 0.6, 12), (11, 0.45, 12), (12, 1.0, -5), (14, 0.6, 12), (15, 0.45, 12)] },
    Beat { step: 0.28, chop: 0.26, ring: false, hits: &[(0, 1.0, 0), (1, 0.6, 12), (2, 0.55, 12), (3, 1.0, -5), (4, 0.6, 12), (5, 0.55, 12)] },
    Beat { step: 0.115, chop: 0.17, ring: false, hits: &[(0, 1.0, 0), (3, 0.75, 12), (4, 1.0, 0), (6, 0.8, 12), (8, 1.0, -5), (11, 0.75, 12), (12, 1.0, -5), (14, 0.8, 12)] },
    Beat { step: 0.1, chop: 0.36, ring: false, hits: &[(0, 0.8, 0), (0, 0.7, 7), (4, 0.9, 0), (6, 0.7, 0), (7, 0.7, 0), (8, 0.9, 0), (10, 0.7, 0), (11, 0.7, 0), (12, 0.8, 3), (12, 0.7, 10)] },
    Beat { step: 0.11, chop: 0.2, ring: false, hits: &[(0, 1.0, 0), (2, 0.5, 12), (3, 0.95, 4), (5, 0.5, 12), (6, 1.0, 7), (8, 0.5, 12), (9, 0.95, 9), (11, 0.5, 12), (12, 1.0, 7), (14, 0.5, 12)] },
    Beat { step: 0.19, chop: 0.62, ring: true, hits: &[(0, 0.8, 0), (1, 0.55, 7), (2, 0.6, 12), (3, 0.5, 19), (4, 0.6, 12), (5, 0.55, 7), (6, 0.7, 0)] },
    Beat { step: 0.135, chop: 0.5, ring: true, hits: &[(0, 0.9, 0), (3, 0.55, 7), (4, 0.6, 10), (7, 0.6, 12), (8, 0.8, 0), (10, 0.55, 10)] },
    Beat { step: 0.105, chop: 0.26, ring: false, hits: &[(0, 1.0, 0), (2, 0.6, 3), (3, 0.9, 5), (5, 0.6, 6), (6, 1.0, 7), (8, 0.6, 10), (9, 0.95, 12), (11, 0.6, 10), (12, 1.0, 7), (14, 0.6, 3)] },
    Beat { step: 0.115, chop: 0.2, ring: false, hits: &[(0, 1.0, 0), (2, 0.55, 12), (2, 0.5, 16), (4, 1.0, -5), (6, 0.55, 12), (6, 0.5, 16), (7, 0.45, 19), (8, 1.0, 0), (10, 0.55, 12), (10, 0.5, 16), (12, 1.0, -5), (14, 0.55, 12)] },
    Beat { step: 0.333, chop: 0.2, ring: false, hits: &[(0, 1.0, 0), (0, 0.6, 7), (2, 1.0, 0), (2, 0.6, 7)] },
    Beat { step: 0.2, chop: 1.1, ring: true, hits: &[(0, 0.6, 0), (2, 0.6, 7), (4, 0.95, 12)] },
    Beat { step: 0.1, chop: 0.14, ring: false, hits: &[(0, 0.5, 0), (3, 0.4, 0), (4, 0.4, 0), (5, 0.4, 0), (6, 0.65, 0), (9, 0.55, 0), (10, 0.6, 0), (11, 0.65, 0), (12, 0.95, 0), (15, 1.0, 0)] },
    Beat { step: 0.135, chop: 0.34, ring: false, hits: &[(0, 1.0, 0), (2, 0.75, 4), (3, 0.9, 7), (5, 0.75, 9), (6, 1.0, 12), (9, 0.8, 9), (10, 0.95, 7)] },
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fx { pub v: [i32; 9], pub back: bool, /** ROOM is the Taj Mahal's dome (taj.rs), not the hall */ pub taj: bool,
    /** the Studio Effects and guitars picked (rack.rs, a bit each), and where their sliders stand */ pub rack: u32, pub set: u32,
    /** the music styles picked (BEATS, a bit each) */ pub beat: u32 }
impl Default for Fx { fn default() -> Self { Fx { v: KNOBS.map(|k| k.3), back: false, taj: false, rack: 0, set: 0, beat: 0 } } }

impl Fx {
    /// Nothing turned that can be heard (ECHO TIME alone does nothing).
    pub fn none(&self) -> bool {
        let mut f = *self;
        f.v[TIME] = KNOBS[TIME].3;
        if f.v[ROOM] == 0 { f.taj = false }
        f == Fx::default()
    }

    /// Another ready-made one on top: the most of each knob, the shortest song.
    pub fn add(&mut self, o: &Fx) {
        for i in 0..self.v.len() {
            self.v[i] = match i {
                LENGTH => self.v[i].min(o.v[i]),
                TIME => if o.v[ECHO] > 0 { o.v[i] } else { self.v[i] },
                PITCH => (self.v[i] + o.v[i]).clamp(KNOBS[i].1, KNOBS[i].2),
                _ => self.v[i].max(o.v[i]),
            }
        }
        self.back |= o.back;
        self.taj |= o.taj;
        self.beat |= o.beat;
    }

    /// The recording with the effects, the same length: what rings past its end fades out there.
    pub fn apply(&self, x: &[f32], sr: f32) -> Vec<f32> { self.apply_ring(x, sr, None) }
    /// The same for a recording that repeats while its key is held: it's never shortened (its end is the repeat), and
    /// the repeat's end flows into its start, so no key held clicks.
    pub fn apply_ring(&self, x: &[f32], sr: f32, ring: Option<(usize, usize)>) -> Vec<f32> {
        if self.v.iter().enumerate().all(|(i, v)| i == TIME || i == PITCH || *v == KNOBS[i].3) && !self.back && self.rack == 0 && self.beat == 0 { return x.to_vec() }
        let n = x.len();
        let k = |i: usize| self.v[i] as f32 / 100.0;
        let peak = |y: &[f32]| y.iter().fold(0f32, |m, v| m.max(v.abs()));
        let was = peak(x).max(1e-6);
        let mut y = x.to_vec();
        if self.back { y.reverse() }
        if self.beat > 0 { y = self.dance(&y, sr) }
        let keep = if ring.is_some() { n } else { (n as f32 * k(LENGTH)) as usize };
        if keep < n {
            let f = (sr * 0.05) as usize;
            for (i, v) in y.iter_mut().enumerate() { *v *= ((keep as f32 - i as f32) / f as f32).clamp(0.0, 1.0) }
        }
        if self.rack > 0 { y = crate::rack::run_all(self.rack, &y, sr) }
        if k(DRIVE) > 0.0 {
            let g = 1.0 + 14.0 * k(DRIVE) * k(DRIVE);
            for v in &mut y { *v = (*v / was * g).tanh() / g.tanh() * was }
        }
        if k(THIN) > 0.0 { for _ in 0..2 { let l = low(&y, 60.0 * 40f32.powf(k(THIN)), sr); y.iter_mut().zip(l).for_each(|(v, l)| *v -= l) } }
        if k(DARK) > 0.0 { for _ in 0..2 { y = low(&y, (sr * 0.45).min(8000.0) * 0.045f32.powf(k(DARK)), sr) } }
        if k(CHORUS) > 0.0 {
            let d = y.clone();
            for (i, v) in y.iter_mut().enumerate() {
                let t = i as f32 / sr * std::f32::consts::TAU;
                let at = |ms: f32| {
                    let p = i as f32 - ms * sr / 1000.0;
                    if p < 0.0 { 0.0 } else { let j = p as usize; d[j] + (d[(j + 1).min(n - 1)] - d[j]) * (p - j as f32) }
                };
                *v += 0.7 * k(CHORUS) * (at(14.0 + 4.0 * (t * 0.9).sin()) + at(21.0 + 5.0 * (t * 0.6 + 2.0).sin()));
            }
        }
        if k(ECHO) > 0.0 {
            let d = (self.v[TIME] as f32 * sr / 1000.0) as usize;
            let mut wet = vec![0f32; n];
            for i in d..n { wet[i] = y[i - d] + 0.55 * wet[i - d] }
            y.iter_mut().zip(wet).for_each(|(v, w)| *v += 0.8 * k(ECHO) * w);
        }
        if k(ROOM) > 0.0 {
            let w = if self.taj { let mut d = crate::taj::Dome::new(sr); y.iter().map(|v| { let (l, r) = d.next(*v); (l + r) * 0.5 }).collect() } else { hall(&y, sr) };
            let g = peak(&y) / peak(&w).max(1e-6);
            y.iter_mut().zip(w).for_each(|(v, w)| *v = *v * (1.0 - 0.5 * k(ROOM)) + w * g * 0.8 * k(ROOM));
        }
        // as loud as it was at its loudest; the end fades out, so it never stops with a click
        let g = was / peak(&y).max(1e-6);
        let f = (sr * 0.09) as usize;
        if let Some((a, b)) = ring {
            for v in &mut y { *v *= g }
            let d = y.clone();
            let m = ((b - a) / 2).min(a);
            for i in 0..m { let w = (i + 1) as f32 / m as f32; y[b + 1 - m + i] = d[b + 1 - m + i] * (1.0 - w) + d[a - m + i] * w }
            let t = n - 1 - b;                                  // (what plays when the key is let go: it starts as the repeat does)
            let m = t.min((sr * 0.03) as usize);
            for i in 0..m { let w = i as f32 / m as f32; y[b + 1 + i] = d[a + i] * (1.0 - w) + d[b + 1 + i] * w }
            let f = t.min((sr * 0.06) as usize).max(1);
            for i in 0..t.min(f) { y[n - 1 - i] *= i as f32 / f as f32 }
            return y;
        }
        for (i, v) in y.iter_mut().enumerate() { *v *= g * ((n - 1 - i) as f32 / f as f32).min(1.0) }
        y
    }
}

impl Fx {
    /// The sound played in each picked style's rhythm: every hit starts it again, and stops the hit before.
    fn dance(&self, x: &[f32], sr: f32) -> Vec<f32> {
        let mut y = vec![0f32; x.len()];
        for b in BEATS.iter().enumerate().filter(|(k, _)| self.beat >> k & 1 == 1).map(|(_, b)| b) {
            for (h, (step, loud, up)) in b.hits.iter().enumerate() {
                let a = (*step as f32 * b.step * sr) as usize;
                let room = if b.ring { f32::MAX } else { b.hits[h..].iter().find(|n| n.0 > *step).map_or(f32::MAX, |n| (n.0 - step) as f32 * b.step) };
                let (len, rate, f) = ((b.chop.min(room) * sr) as usize, 2f32.powf(*up as f32 / 12.0), sr * 0.015);
                for i in 0..len {
                    let (p, o) = (i as f32 * rate, a + i);
                    let j = p as usize;
                    if o >= y.len() || j + 1 >= x.len() { break }
                    y[o] += loud * (x[j] + (x[j + 1] - x[j]) * (p - j as f32)) * ((len - i) as f32 / f).min(1.0) * (i as f32 / (sr * 0.002)).min(1.0);
                }
            }
        }
        y
    }
}

fn low(x: &[f32], hz: f32, sr: f32) -> Vec<f32> {
    let (a, mut s) = (1.0 - (-std::f32::consts::TAU * hz / sr).exp(), 0.0);
    x.iter().map(|v| { s += a * (v - s); s }).collect()
}

/// A hall: eight combs side by side, then four all-passes (Schroeder's and Moorer's way; Freeverb's lengths).
fn hall(x: &[f32], sr: f32) -> Vec<f32> {
    let len = |n: usize| (n as f32 * sr / 44100.0) as usize + 1;
    let mut o = vec![0f32; x.len()];
    for c in [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617] {
        let (mut b, mut i, mut s) = (vec![0f32; len(c)], 0, 0.0);
        for (v, o) in x.iter().zip(&mut o) {
            let y = b[i];
            s = y * 0.75 + s * 0.25;
            b[i] = v + s * 0.86;
            i = (i + 1) % b.len();
            *o += y;
        }
    }
    for a in [556, 441, 341, 225] {
        let (mut b, mut i) = (vec![0f32; len(a)], 0);
        for o in &mut o {
            let y = b[i];
            b[i] = *o + y * 0.5;
            i = (i + 1) % b.len();
            *o = y - *o;
        }
    }
    o
}

// ---- hearing it while the knobs turn ---------------------------------------------------------------------------------

/// What plays: a recording round and round. A turned knob swaps the sound under the player, at the same place.
struct Tape { now: Arc<Vec<f32>>, old: Arc<Vec<f32>>, mix: f32, step: f32, pos: f32 }
pub struct Player { tape: Arc<Mutex<Tape>>, _s: Quiet, out: f32 }

/// A stream that really stops when it's let go: on a Mac a dropped cpal stream goes on playing when the output isn't
/// the default one (cpal 0.15 keeps it alive itself).
pub struct Quiet(pub cpal::Stream);
impl Drop for Quiet { fn drop(&mut self) { let _ = self.0.pause(); } }

impl Tape {
    fn next(&mut self) -> f32 {
        let n = self.now.len() as f32;
        let gap = n * 1.12;                       // (a breath between two rounds)
        let get = |b: &[f32], p: f32| { let i = p as usize; if i + 1 < b.len() { b[i] + (b[i + 1] - b[i]) * (p - i as f32) } else { 0.0 } };
        let v = get(&self.now, self.pos) * self.mix + get(&self.old, self.pos) * (1.0 - self.mix);
        self.mix = (self.mix + 0.002).min(1.0);
        self.pos += self.step;
        if self.pos >= gap { self.pos = 0.0 }
        v
    }
}

impl Player {
    pub fn new(x: Vec<f32>, rate: f32) -> Option<Player> {
        let dev = crate::mellotron::output()?;
        let cfg = dev.default_output_config().ok()?;
        let (out, ch) = (cfg.sample_rate().0 as f32, (cfg.channels() as usize).max(1));
        let x = Arc::new(x);
        let tape = Arc::new(Mutex::new(Tape { now: x.clone(), old: x, mix: 1.0, step: rate / out, pos: 0.0 }));
        let t = tape.clone();
        let s = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&cfg.config(), move |d: &mut [f32], _: &_| {
                let mut t = t.lock().unwrap();
                for f in d.chunks_mut(ch) { let v = t.next() * 0.8; f.fill(v) }
            }, |_| {}, None).ok()?,
            cpal::SampleFormat::I16 => dev.build_output_stream(&cfg.config(), move |d: &mut [i16], _: &_| {
                let mut t = t.lock().unwrap();
                for f in d.chunks_mut(ch) { let v = (t.next() * 0.8 * 32767.0) as i16; f.fill(v) }
            }, |_| {}, None).ok()?,
            _ => return None,
        };
        s.play().ok()?;
        Some(Player { tape, _s: Quiet(s), out })
    }
    pub fn swap(&self, x: Vec<f32>, rate: f32) {
        let x = Arc::new(x);
        let mut t = self.tape.lock().unwrap();
        t.old = std::mem::replace(&mut t.now, x);
        (t.mix, t.step) = (0.0, rate / self.out);
    }
    /// Where it is, 0..1 (more: the breath between two rounds).
    pub fn at(&self) -> f32 { let t = self.tape.lock().unwrap(); t.pos / t.now.len() as f32 }
}

// ---- reading and writing the slot over SLOOP's protocol ---------------------------------------------------------------

/// SLOOP's answers the transfer needs (main.rs, the MIDI thread; only kept while one runs).
static IN: Mutex<Option<Vec<Vec<u8>>>> = Mutex::new(None);
pub fn heard(m: &[u8]) {
    if m.len() > 6 && m[..4] == [0xF0, 0x7D, b'F', b'L'] && matches!(m[4], 11..=14 | 34 | 35) {
        if let Some(v) = IN.lock().unwrap().as_mut() { v.push(m[4..m.len() - 1].to_vec()) }
    }
}

fn pack7(b: &[u8]) -> Vec<u8> {
    b.chunks(7).flat_map(|g| std::iter::once(g.iter().enumerate().fold(0, |t, (j, x)| t | (x >> 7) << j)).chain(g.iter().map(|x| x & 127))).collect()
}
fn unpack7(b: &[u8]) -> Vec<u8> {
    b.chunks(8).flat_map(|g| g[1..].iter().enumerate().map(|(j, x)| x | (g[0] >> j & 1) << 7).collect::<Vec<_>>()).collect()
}
fn five(v: u32) -> [u8; 5] { [0, 7, 14, 21, 28].map(|s| (v >> s & 127) as u8) }
fn of_five(b: &[u8]) -> u32 { (0..5).fold(0, |t, i| t | (b[i] as u32) << (7 * i)) }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step { List, Get, Begin, Write, End, Check, Erase, Gone }

/// A slot being read, or written and then checked: one message at a time, sent again if no answer comes.
pub struct Job { slot: u8, step: Step, raw: Vec<u8>, len: usize, crc: u32, off: usize, sent: Option<Instant>, tries: u32, redo: u32, pub writing: bool }

#[derive(PartialEq, Debug)]
pub enum Done { Read { raw: Vec<u8>, crc: u32 }, Empty, Written(u32), Erased, Failed(String) }

impl Job {
    pub fn read(slot: u8) -> Job {
        *IN.lock().unwrap() = Some(vec![]);
        Job { slot, step: Step::List, raw: vec![], len: 0, crc: 0, off: 0, sent: None, tries: 0, redo: 0, writing: false }
    }
    pub fn write(slot: u8, raw: Vec<u8>) -> Job {
        *IN.lock().unwrap() = Some(vec![]);
        Job { slot, step: Step::Begin, len: raw.len(), crc: crc32(&raw), raw, off: DATA, sent: None, tries: 0, redo: 0, writing: true }
    }
    /// The slot made empty again, as SLOOP comes.
    pub fn erase(slot: u8) -> Job { Job { step: Step::Erase, ..Job::write(slot, vec![]) } }
    /// The save's step now, in the FM-1's own words and in plain ones: the message sent, and what it says.
    pub fn saying(&self) -> (Vec<u8>, String) {
        let t = match self.step {
            Step::Begin => format!("Get slot {} ready.", self.slot + 1),
            Step::Write => format!("Here is the next piece: {} of {} KB.", self.off / 1024, self.len / 1024),
            Step::End => "That's all of it. Check it.".into(),
            Step::Check => "Do you have every bit?".into(),
            Step::Erase | Step::Gone => format!("Empty slot {}.", self.slot + 1),
            Step::List | Step::Get => format!("Send me slot {}: {} of {} KB.", self.slot + 1, self.off / 1024, self.len / 1024),
        };
        (self.message(), t)
    }
    pub fn part(&self) -> f32 {
        match self.step { Step::List | Step::Begin | Step::Erase => 0.0, Step::End | Step::Check | Step::Gone => 1.0, _ => self.off as f32 / self.len.max(1) as f32 }
    }

    fn message(&self) -> Vec<u8> {
        let s = self.slot;
        let b = match self.step {
            Step::List | Step::Check | Step::Gone => vec![34],
            Step::Erase => vec![14, s],
            Step::Get => { let n = (self.len - self.off).min(256); [&[35, 32 + s][..], &five(self.off as u32), &[(n & 127) as u8, (n >> 7) as u8]].concat() }
            Step::Begin => vec![11, s],
            Step::Write => {
                let o = self.off;
                [&[12, s, (o & 127) as u8, (o >> 7 & 127) as u8, (o >> 14 & 127) as u8][..], &pack7(&self.raw[o..(o + 256).min(self.len)])].concat()
            }
            Step::End => [&[13, s][..], &pack7(&self.raw[..480])].concat(),
        };
        [&[0xF0, 0x7D, b'F', b'L'][..], &b, &[0xF7]].concat()
    }

    fn go(&mut self, s: Step) { (self.step, self.sent, self.tries) = (s, None, 0) }

    /// An answer taken: Some when the job is over.
    fn take(&mut self, m: &[u8]) -> Option<Done> {
        let fail = |t: &str| Some(Done::Failed(t.into()));
        match (self.step, m[0]) {
            (Step::List | Step::Check | Step::Gone, 34) if m.len() > 2 => {
                if m[1] != 0 { return fail("The FM-1 can't read its memory now.") }
                let me = m[3..].chunks_exact(11).find(|c| c[0] == 32 + self.slot).map(|c| (of_five(&c[1..]) as usize, of_five(&c[6..])));
                let (len, crc) = me?;
                if self.step == Step::Gone { return if len < DATA { Some(Done::Erased) } else { fail("The slot isn't empty yet.") } }
                if self.step == Step::Check {
                    // (Wi-Fi: a message that came late or twice can spoil a save: written once more, whole)
                    if (len, crc) != (self.len, self.crc) && self.redo < 2 {
                        self.redo += 1;
                        self.off = DATA;
                        self.go(Step::Begin);
                        return None;
                    }
                    return if (len, crc) == (self.len, self.crc) { Some(Done::Written(crc)) } else { fail("The FM-1's copy isn't what was sent.") };
                }
                if len < DATA { return Some(Done::Empty) }
                (self.len, self.crc) = (len, crc);
                self.go(Step::Get);
            }
            (Step::Get, 35) if m.len() > 10 && m[1] == 32 + self.slot => {
                if m[2] != 0 { return fail("The FM-1 stopped sending the slot.") }
                let (off, n) = (of_five(&m[3..]) as usize, m[8] as usize | (m[9] as usize) << 7);
                let d = unpack7(&m[10..]);
                if off != self.off || n != d.len() || n != (self.len - off).min(256) { return None }
                self.raw.extend(d);
                self.off += n;
                self.go(Step::Get);
                if self.off == self.len {
                    let raw = std::mem::take(&mut self.raw);
                    return if crc32(&raw) == self.crc { Some(Done::Read { raw, crc: self.crc }) } else { fail("The slot didn't arrive whole.") };
                }
            }
            (Step::Erase, 14) if m[1] == self.slot => {
                if m[2] != 0 { return fail("The FM-1 couldn't clear the slot.") }
                self.go(Step::Gone);
            }
            (Step::Begin, 11) if m[1] == self.slot => {
                if m[2] != 0 { return fail("The FM-1 couldn't clear the slot.") }
                self.go(Step::Write);
            }
            (Step::Write, 12) if m.len() > 5 && m[1] == self.slot && (m[2] as usize | (m[3] as usize) << 7 | (m[4] as usize) << 14) == self.off => {
                if m[5] != 0 { return fail("The FM-1 couldn't write the slot.") }
                self.off += 256;
                self.go(if self.off >= self.len { Step::End } else { Step::Write });
            }
            // (sent again after a lost answer, END says 6, "already done": the check tells what's really there)
            (Step::End, 13) if m[1] == self.slot => self.go(Step::Check),
            _ => {}
        }
        None
    }

    /// Each frame: the answers taken, the next message out. Some: it's over.
    pub fn tick(&mut self, now: Instant, mut send: impl FnMut(&[u8])) -> Option<Done> {
        let got = IN.lock().unwrap().as_mut().map(std::mem::take).unwrap_or_default();
        for m in got {
            if m.len() > 2 {
                if let Some(d) = self.take(&m) { *IN.lock().unwrap() = None; return Some(d) }
            }
        }
        let wait = if matches!(self.step, Step::Get | Step::Write) { 700 } else { 2500 };
        if self.sent.is_none_or(|t| now.duration_since(t) > Duration::from_millis(wait)) {
            if self.tries == 8 {
                *IN.lock().unwrap() = None;
                return Some(Done::Failed("The FM-1 stopped answering.".into()));
            }
            (self.sent, self.tries) = (Some(now), self.tries + 1);
            send(&self.message());
        }
        None
    }
}

// ---- the originals, kept on disk ---------------------------------------------------------------------------------------

fn dir() -> Option<PathBuf> { Some(dirs::config_dir()?.join(crate::SETTINGS_DIR).join("slots")) }

/// Files of originals named by their checksum (none is ever written over), and for each slot a line "what we saved,
/// the original it came from".
pub struct Shelf(pub PathBuf);
impl Shelf {
    pub fn new() -> Option<Shelf> { dir().map(Shelf) }
    fn file(&self, crc: u32) -> PathBuf { self.0.join(format!("{crc:08x}.slot")) }
    fn note(&self, slot: u8) -> PathBuf { self.0.join(format!("USR{}.txt", slot + 1)) }
    fn noted(&self, slot: u8) -> Option<(u32, u32)> {
        let t = std::fs::read_to_string(self.note(slot)).ok()?;
        let mut w = t.split_whitespace().map(|h| u32::from_str_radix(h, 16).ok());
        Some((w.next()??, w.next()??))
    }
    fn get(&self, crc: u32) -> Option<Vec<u8>> { std::fs::read(self.file(crc)).ok().filter(|b| crc32(b) == crc) }

    /// The original of what the FM-1 holds: from the shelf if we changed it (or its last write broke off, crc None).
    pub fn original(&self, slot: u8, crc: Option<u32>) -> Option<Vec<u8>> {
        let (saved, orig) = self.noted(slot)?;
        if crc.is_none_or(|c| c == saved) { self.get(orig) } else { None }
    }
    /// Another sound put in the slot in place of the original, if the FM-1 has one of ours: what the effects start from.
    pub fn other(&self, slot: u8, crc: u32) -> Option<Vec<u8>> {
        let t = std::fs::read_to_string(self.note(slot)).ok()?;
        let w: Vec<u32> = t.split_whitespace().filter_map(|h| u32::from_str_radix(h, 16).ok()).collect();
        if w.first() == Some(&crc) { self.get(*w.get(2)?) } else { None }
    }
    /// The same, for a slot that gets another sound: that one is kept too.
    pub fn keep_other(&self, slot: u8, orig: &[u8], other: &[u8], new: u32) -> bool {
        let c = crc32(other);
        std::fs::create_dir_all(&self.0).is_ok()
            && (self.get(c).is_some() || std::fs::write(self.file(c), other).is_ok())
            && self.keep(slot, orig, new)
            && std::fs::write(self.note(slot), format!("{new:08x} {:08x} {c:08x}\n", crc32(orig))).is_ok()
    }
    /// The slot was empty before we filled it (noted as original 00000000), and still holds what we saved.
    pub fn was_empty(&self, slot: u8, crc: u32) -> bool { self.noted(slot) == Some((crc, 0)) }
    /// Before the first save in an empty slot: that it was empty, and the sound the effects start from.
    pub fn keep_empty(&self, slot: u8, other: &[u8], new: u32) -> bool {
        let c = crc32(other);
        std::fs::create_dir_all(&self.0).is_ok()
            && (self.get(c).is_some() || std::fs::write(self.file(c), other).is_ok())
            && std::fs::write(self.note(slot), format!("{new:08x} 00000000 {c:08x}\n")).is_ok()
    }
    /// The slot was empty: there's no original, and an older note must not offer one.
    pub fn forget(&self, slot: u8) -> bool { !self.note(slot).exists() || std::fs::remove_file(self.note(slot)).is_ok() }
    /// Before a write: the original on disk and read back, and the note of what will be in the slot.
    pub fn keep(&self, slot: u8, orig: &[u8], new: u32) -> bool {
        let crc = crc32(orig);
        std::fs::create_dir_all(&self.0).is_ok()
            && (self.get(crc).is_some() || (std::fs::write(self.file(crc), orig).is_ok() && self.get(crc).is_some()))
            && std::fs::write(self.note(slot), format!("{new:08x} {crc:08x}\n")).is_ok()
    }
}

/// The page's state: the slot open, its original, the knobs, what plays.
#[derive(Default)]
pub struct Bench {
    pub slot: Option<u8>,
    pub orig: Option<Slot>,
    pub fx: Fx,
    /// the knobs as they are in the FM-1's slot now, if known (None: changed in an earlier visit)
    pub saved: Option<Fx>,
    pub broken: bool,
    /// the slot was empty when it was opened: anything can go in, and Undo makes it empty again
    pub blank: bool,
    /// A slot that was empty, opened again with our sound in it: a new save keeps that sound as the original.
    was: Option<Slot>,
    /// the "Try one" buttons that are on (a bit each), and whose faders are shown (0: nobody's)
    pub ready: u32,
    pub look: u8,
    /// another sound put here in place of the original (fit.rs), as it was made to fit; and the one in the FM-1's slot
    pub other: Option<Slot>,
    in_slot: Option<Vec<u8>>,
    /// where that sound came from, whole, so another choice is made at once; and what's being read
    pub whole: Option<crate::fit::Whole>,
    pub want: crate::fit::Want,
    /// the FM-1 being recorded, to put here
    pub rec: Option<crate::fit::Rec>,
    pub made: Option<crate::fit::Made>,
    coming: Option<std::sync::mpsc::Receiver<Result<crate::fit::Whole, String>>>,
    pub job: Option<Job>,
    pub says: String,
    pub bad: bool,
    pub song: usize,
    /// Play plays a short tune over its keys, not one recording
    pub tune: bool,
    pub plain: bool,
    pub player: Option<Player>,
    writes: Option<(Fx, Option<Vec<u8>>)>,
    shown: Option<(usize, Fx, bool, Vec<f32>, f32)>,
}

impl Bench {
    pub fn open(&mut self, slot: u8) {
        *self = Bench { slot: Some(slot), job: Some(Job::read(slot)), ..Default::default() };
    }
    /// A Studio Effect or a guitar on or off, whatever else is on. Those that ring get room to.
    pub fn pick(&mut self, kind: u8) {
        const RING: u32 = 1 << 2 | 1 << 4;
        let had = self.fx.rack & RING != 0;
        self.fx.rack ^= 1 << kind;
        let on = |k: u8| crate::rack::on(self.fx.rack, k);
        self.look = if on(kind) { kind } else if on(self.look) { self.look } else { (1..=crate::rack::LAST).rev().find(|k| on(*k)).unwrap_or(0) };
        if self.fx.rack & RING != 0 { if self.fx.v[LENGTH] == 100 { self.fx.v[LENGTH] = 60 } }
        else if had && self.ready == 0 && self.fx.v[LENGTH] == 60 { self.fx.v[LENGTH] = 100 }
        self.fx.set = crate::rack::stand_all(self.fx.rack);
    }
    /// A "Try one" button on or off: on, it goes on top of what's there; off, the knobs are made again from those still on.
    pub fn try_one(&mut self, i: usize) {
        self.ready ^= 1 << i;
        // (its rhythm needs a second and a half: fewer keys, each longer, played once)
        if i >= MUSIC && self.ready >> i & 1 == 1 && self.made.as_ref().is_some_and(|m| m.holds) { self.want.holds = Some(false); self.fit() }
        if self.ready >> i & 1 == 1 { self.fx.add(&READY[i].1); return }
        let (rack, set) = (self.fx.rack, self.fx.set);
        self.fx = Fx { rack, set, ..Fx::default() };
        for (k, r) in READY.iter().enumerate() { if self.ready >> k & 1 == 1 { self.fx.add(&r.1) } }
        if rack & (1 << 2 | 1 << 4) != 0 && self.fx.v[LENGTH] == 100 { self.fx.v[LENGTH] = 60 }
    }
    pub fn clear(&mut self) { (self.fx, self.ready, self.look) = (Fx::default(), 0, 0) }
    /// What the effects start from: the sound put here, or the slot's original.
    pub fn base(&self) -> Option<&Slot> { self.other.as_ref().or(self.orig.as_ref()) }
    /// Reads or plays a sound to put here (on a thread of its own).
    pub fn bring(&mut self, s: crate::fit::Source) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(crate::fit::load(&s)); });
        (self.coming, self.says, self.bad) = (Some(rx), String::new(), false);
    }
    /// Records the FM-1, all its tracks together, until rec_stop (or the slot would be full).
    pub fn rec_start(&mut self) {
        self.player = None;                                     // (what plays here would only confuse)
        match crate::fit::Rec::start() {
            Ok(r) => (self.rec, self.says, self.bad) = (Some(r), String::new(), false),
            Err(e) => (self.says, self.bad) = (e, true),
        }
    }
    pub fn rec_stop(&mut self) {
        match self.rec.take().map(|r| r.stop()) {
            Some(Ok(w)) => { (self.whole, self.want, self.tune) = (Some(w), Default::default(), false); self.fit(); if self.player.is_none() { self.play() } }
            Some(Err(e)) => (self.says, self.bad) = (e, true),
            None => {}
        }
    }
    pub fn bringing(&self) -> bool { self.coming.is_some() }
    /// The sound asked for has come: made to fit, and heard.
    pub fn arrive(&mut self) {
        if self.rec.as_ref().is_some_and(|r| r.full()) { self.rec_stop() }
        let Some(rx) = &self.coming else { return };
        let r = match rx.try_recv() { Ok(r) => r, Err(std::sync::mpsc::TryRecvError::Empty) => return, Err(_) => Err("This sound couldn't be read.".into()) };
        self.coming = None;
        match r {
            Ok(w) => { (self.whole, self.want) = (Some(w), Default::default()); self.fit() }
            Err(e) => (self.says, self.bad) = (e, true),
        }
    }
    /// Made to fit again, as `want` says now.
    pub fn fit(&mut self) {
        let Some(w) = &self.whole else { return };
        let m = crate::fit::make(w, self.want);
        self.other = Slot::read(m.raw.clone());
        self.made = Some(m);
        self.fresh();
    }
    /// Back to what the slot had at first (nothing is written).
    pub fn put_away(&mut self) { (self.other, self.whole, self.made) = (None, None, None); self.fresh() }
    fn fresh(&mut self) {
        (self.shown, self.says, self.bad) = (None, String::new(), false);
        self.song = self.song.min(self.base().map_or(0, |b| b.pcm.len() - 1));
        if self.player.is_some() { self.play() }
    }
    /// The FM-1's slot has exactly this; and whether it has the original.
    pub fn is_saved(&self) -> bool { self.saved == Some(self.fx) && self.in_slot.as_ref() == self.other.as_ref().map(|o| &o.raw) }
    pub fn is_original(&self) -> bool { self.in_slot.is_none() && (self.blank || self.saved.is_some_and(|f| f.none())) }
    /// The song now: with the effects, or as it was; and its speed.
    pub fn sound(&mut self) -> Option<(&[f32], f32)> {
        let o = self.other.as_ref().or(self.orig.as_ref())?;
        let tune = self.tune && o.tuneful();
        let key = (if tune { usize::MAX } else { self.song }, self.fx, self.plain);
        if self.shown.as_ref().is_none_or(|s| (s.0, s.1, s.2) != key) {
            let (x, r) = if tune {
                (o.tune((!self.plain).then_some(&self.fx)), 22_050.0)
            } else {
                let z = self.song;
                let x = if self.plain { o.pcm[z].clone() } else { self.fx.apply_ring(&o.pcm[z], o.rate(z), o.zones[z].ring(&self.fx)) };
                (o.held(z, x), o.rate(z) * if self.plain { 1.0 } else { 2f32.powf(self.fx.v[PITCH] as f32 / 12.0) })
            };
            if let Some(p) = &self.player { p.swap(x.clone(), r) }
            self.shown = Some((key.0, key.1, key.2, x, r));
        }
        self.shown.as_ref().map(|s| (&s.3[..], s.4))
    }
    pub fn play(&mut self) {
        let Some((x, r)) = self.sound() else { return };
        let x = x.to_vec();
        self.player = Player::new(x, r);
        if self.player.is_none() { (self.says, self.bad) = ("This computer has no sound output to play on.".into(), true) }
    }
    /// Save (the knobs as they are): the original kept on disk first, then the write starts.
    pub fn save(&mut self, fx: Fx, shelf: Option<Shelf>) { let other = self.other.as_ref().map(|o| o.raw.clone()); self.write(fx, other, shelf) }
    /// Undo: the original back.
    pub fn undo(&mut self, shelf: Option<Shelf>) { self.write(Fx::default(), None, shelf) }
    fn write(&mut self, fx: Fx, other: Option<Vec<u8>>, shelf: Option<Shelf>) {
        if self.job.is_none() && self.blank && other.is_some() && self.was.is_some() { (self.orig, self.blank) = (self.was.take(), false) }
        if let (Some(slot), true, None) = (self.slot, self.blank, &self.job) {
            let raw = match (&other, &self.other) { (Some(_), Some(o)) => Some(if fx.none() { o.raw.clone() } else { o.with(&fx) }), _ => None };
            let noted = shelf.is_some_and(|s| match (&raw, &other) { (Some(r), Some(b)) => s.keep_empty(slot, b, crc32(r)), _ => s.forget(slot) });
            if !noted { (self.says, self.bad) = ("Nothing was written: this computer couldn't note it first.".into(), true); return }
            (self.says, self.bad) = (String::new(), false);
            self.job = Some(match raw { Some(r) => Job::write(slot, r), None => Job::erase(slot) });
            self.writes = Some((fx, other));
            return;
        }
        let (Some(slot), Some(o), None) = (self.slot, &self.orig, &self.job) else { return };
        let from = if other.is_some() { self.other.as_ref().unwrap_or(o) } else { o };
        let raw = if fx.none() { from.raw.clone() } else { from.with(&fx) };
        let new = crc32(&raw);
        if !shelf.is_some_and(|s| match &other { Some(b) => s.keep_other(slot, &o.raw, b, new), None => s.keep(slot, &o.raw, new) }) {
            (self.says, self.bad) = ("Nothing was written: the original couldn't be kept on this computer first.".into(), true);
            return;
        }
        (self.says, self.bad, self.writes) = (String::new(), false, Some((fx, other)));
        self.job = Some(Job::write(slot, raw));
    }
    pub fn over(&mut self, d: Done, shelf: Option<Shelf>) {
        let writing = self.job.take().is_some_and(|j| j.writing);
        let Some(slot) = self.slot else { return };
        self.bad = false;
        match d {
            Done::Read { raw, crc } => {
                let other = shelf.as_ref().and_then(|s| s.other(slot, crc));
                if shelf.as_ref().is_some_and(|s| s.was_empty(slot, crc)) {
                    // we filled this slot ourselves, and it was empty before: Undo empties it again
                    let b = other.unwrap_or_else(|| raw.clone());
                    self.was = Slot::read(raw.clone());
                    self.saved = if b == raw { Some(Fx::default()) } else { None };
                    (self.blank, self.broken, self.orig, self.in_slot) = (true, false, None, Some(b.clone()));
                    self.other = Slot::read(b);
                    if self.other.is_none() { (self.says, self.bad) = ("This slot isn't in a form I can read.".into(), true) }
                    return;
                }
                let kept = shelf.and_then(|s| s.original(slot, Some(crc)));
                if let Some(b) = other {
                    // another sound of ours is in the slot: it's what the effects start from
                    self.saved = if b == raw { Some(Fx::default()) } else { None };
                    self.in_slot = Some(b.clone());
                    self.other = Slot::read(b);
                    self.orig = kept.and_then(Slot::read);
                    if self.orig.is_none() { (self.says, self.bad) = ("The original isn't on this computer any more.".into(), true) }
                    return;
                }
                self.saved = if kept.is_none() || kept.as_ref() == Some(&raw) { Some(Fx::default()) } else { None };
                self.orig = Slot::read(kept.unwrap_or(raw));
                if self.orig.is_none() { (self.says, self.bad) = ("This slot isn't in a form I can read.".into(), true) }
            }
            Done::Empty => {
                self.orig = shelf.and_then(|s| s.original(slot, None)).and_then(Slot::read);
                (self.broken, self.blank) = (self.orig.is_some(), self.orig.is_none());
                (self.says, self.bad) = (if self.broken { "The last save didn't finish. Press Undo to put the original back." } else { "This slot is empty. Put any sound in it, or record the FM-1." }.into(), self.broken);
            }
            Done::Written(_) => {
                (self.saved, self.in_slot) = self.writes.take().map_or((None, None), |(f, b)| (Some(f), b));
                self.broken = false;
                self.says = if self.is_original() { "The original is back in the slot. Checked." } else { "Saved in the slot. Checked: the FM-1 has every bit of it." }.into();
            }
            Done::Erased => {
                (self.saved, self.in_slot, self.writes, self.broken, self.was) = (None, None, None, false, None);
                self.says = "The slot is empty again. Checked.".into();
            }
            Done::Failed(t) => {
                self.bad = true;
                self.broken |= writing;
                self.says = if writing && self.blank { format!("{t} It didn't finish. Press Save again, or Undo to make the slot empty.") } else if writing { format!("{t} The save didn't finish. Press Save again, or Undo: your original is safe on this computer.") } else { format!("{t} Close and open the slot to try again.") };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot() -> Vec<u8> {
        let mut raw = vec![0u8; DATA];
        raw[480..].fill(0xFF);
        raw[..4].copy_from_slice(b"FSMP");
        (raw[4], raw[6]) = (1, 2);
        raw[8..13].copy_from_slice(b"BIRDS");
        for i in 0..2usize {
            let x: Vec<f32> = (0..16000).map(|t| (t as f32 * (0.3 + i as f32 * 0.2)).sin() * 0.6 * (t as f32 / 300.0).min(1.0)).collect();
            let z = ZONES + i * ZLEN;
            for (k, v) in [i as u32 * 8000, 16000, 0, 15999, 23777].iter().enumerate() { raw[z + k * 4..z + k * 4 + 4].copy_from_slice(&v.to_le_bytes()) }
            raw[z + 20..z + 22].copy_from_slice(&((61 + 3 * i as i16) * 16).to_le_bytes());
            raw.extend(encode(&x));
        }
        raw[16..20].copy_from_slice(&16000u32.to_le_bytes());
        let c = crc32(&raw[DATA..]);
        raw[20..24].copy_from_slice(&c.to_le_bytes());
        raw
    }

    /// The FM-1's side (editor.c): a slot in flash, which can only clear bits until it's erased. Loses one message in `lose`.
    struct Fake { mem: Vec<u8>, open: bool, n: u32, lose: u32, dead_after: u32 }
    impl Fake {
        fn len(&self) -> usize { if &self.mem[..4] == b"FSMP" { DATA + u32_at(&self.mem, 16) as usize } else { 0 } }
        fn hear(&mut self, m: &[u8]) {
            self.n += 1;
            if self.n > self.dead_after || (self.lose > 0 && self.n % self.lose == 0) { return }
            let a = &m[5..m.len() - 1];
            let r = match m[4] {
                34 => { let l = self.len(); [&[34, 0, 2, 0][..], &five(9), &five(9), &[32], &five(l as u32), &five(crc32(&self.mem[..l]))].concat() }
                35 => { let (o, n) = (of_five(&a[1..]) as usize, a[6] as usize | (a[7] as usize) << 7); [&[35, a[0], 0][..], &a[1..8], &pack7(&self.mem[o..o + n])].concat() }
                11 => { self.mem[..4096].fill(255); self.open = true; vec![11, 0, 0] }
                14 => { self.mem.fill(255); self.open = false; vec![14, 0, 0] }
                12 => {
                    let o = a[1] as usize | (a[2] as usize) << 7 | (a[3] as usize) << 14;
                    let ok = self.open;
                    if ok {
                        if o & 0xFFF == 0 { self.mem[o..o + 4096].fill(255) }
                        for (i, b) in unpack7(&a[4..]).iter().enumerate() { self.mem[o + i] &= b }
                    }
                    [&[12][..], &a[..4], &[if ok { 0 } else { 4 }]].concat()
                }
                13 => {
                    let h = unpack7(&a[1..]);
                    let rc = if !self.open { 6 } else if crc32(&self.mem[DATA..DATA + u32_at(&h, 16) as usize]) != u32_at(&h, 20) { 3 } else { self.mem[..480].copy_from_slice(&h); self.open = false; 0 };
                    vec![13, 0, rc]
                }
                _ => return,
            };
            if self.lose > 0 && self.n % (self.lose + 2) == 0 { return }         // (the answer lost)
            heard(&[&[0xF0, 0x7D, b'F', b'L'][..], &r, &[0xF7]].concat());
        }
        fn run(&mut self, j: &mut Job) -> Done {
            let mut t = Instant::now();
            loop {
                if let Some(d) = j.tick(t, |m| self.hear(m)) { return d }
                t += Duration::from_millis(300);
            }
        }
    }
    static ONE: Mutex<()> = Mutex::new(());      // (the inbox is one for all)

    #[test]
    fn a_slot_is_read_changed_saved_and_put_back_though_messages_get_lost() {
        let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let orig = slot();
        for lose in [0, 7] {
            let mut mem = vec![255u8; 81920];
            mem[..orig.len()].copy_from_slice(&orig);
            let mut f = Fake { mem, open: false, n: 0, lose, dead_after: u32::MAX };
            let Done::Read { raw, .. } = f.run(&mut Job::read(0)) else { panic!("not read") };
            assert_eq!(raw, orig);
            let fx = READY[0].1;
            let new = Slot::read(raw).unwrap().with(&fx);
            assert_ne!(new, orig);
            assert_eq!(f.run(&mut Job::write(0, new.clone())), Done::Written(crc32(&new)));
            assert_eq!(f.mem[..new.len()], new);
            assert_eq!(f.run(&mut Job::write(0, orig.clone())), Done::Written(crc32(&orig)));
            assert_eq!(f.mem[..orig.len()], orig);
        }
    }

    /// Wi-Fi: one message in ten lost each way, some twice, some late, after the ones sent later.
    #[test]
    fn a_slot_is_saved_and_put_back_over_a_bad_wifi() {
        let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let orig = slot();
        let new = Slot::read(orig.clone()).unwrap().with(&READY[0].1);
        for seed in 1..=60u32 {
            let mut x = seed.wrapping_mul(0x9E37_79B9) | 1;
            let mut die = move |n: u32| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x % n };
            let mut mem = vec![255u8; 81920];
            mem[..orig.len()].copy_from_slice(&orig);
            let mut f = Fake { mem, open: false, n: 0, lose: 0, dead_after: u32::MAX };
            let mut late: Vec<(u32, Vec<u8>)> = vec![];
            let mut go = |f: &mut Fake, mut j: Job| {
                let mut t = Instant::now();
                loop {
                    let mut out = vec![];
                    if let Some(d) = j.tick(t, |m| out.push(m.to_vec())) { return d }
                    for m in out {
                        if die(10) == 0 { continue }
                        if die(60) == 0 { late.push((1 + die(6), m.clone())) }
                        f.hear(&m);
                        if die(10) == 0 { IN.lock().unwrap().as_mut().map(std::mem::take); }       // (the answer lost)
                    }
                    for l in &mut late { l.0 -= 1 }
                    for (_, m) in late.extract_if(.., |l| l.0 == 0) { f.hear(&m) }
                    t += Duration::from_millis(300);
                }
            };
            let Done::Read { raw, .. } = go(&mut f, Job::read(0)) else { panic!("not read, {seed}") };
            assert_eq!(raw, orig);
            assert_eq!(go(&mut f, Job::write(0, new.clone())), Done::Written(crc32(&new)), "seed {seed}");
            assert_eq!(f.mem[..new.len()], new);
            assert_eq!(go(&mut f, Job::write(0, orig.clone())), Done::Written(crc32(&orig)), "seed {seed}");
            assert_eq!(f.mem[..orig.len()], orig);
        }
    }

    #[test]
    fn a_cable_pulled_while_saving_leaves_the_original_on_this_computer() {
        let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let shelf = || Some(Shelf(std::env::temp_dir().join(format!("fm1-shelf-{}", std::process::id()))));
        let orig = slot();
        let mut mem = vec![255u8; 81920];
        mem[..orig.len()].copy_from_slice(&orig);
        let mut f = Fake { mem, open: false, n: 0, lose: 0, dead_after: 90 };
        let mut b = Bench::default();
        b.open(0);
        let d = f.run(b.job.as_mut().unwrap());
        b.over(d, shelf());
        b.fx = READY[1].1;
        b.save(b.fx, shelf());
        let d = f.run(b.job.as_mut().unwrap());
        b.over(d, shelf());
        assert!(b.broken && b.bad);
        // plugged in again: the slot is empty, the page offers the original, Undo puts it back
        f.dead_after = u32::MAX;
        b.open(0);
        let d = f.run(b.job.as_mut().unwrap());
        assert_eq!(d, Done::Empty);
        b.over(d, shelf());
        assert!(b.broken);
        b.save(Fx::default(), shelf());
        let d = f.run(b.job.as_mut().unwrap());
        b.over(d, shelf());
        assert!(!b.broken && !b.bad);
        assert_eq!(f.mem[..orig.len()], orig);
        // changed, then opened again another day: the effects start from the original, not from the changed copy
        b.save(READY[2].1, shelf());
        let d = f.run(b.job.as_mut().unwrap());
        b.over(d, shelf());
        b.open(0);
        let d = f.run(b.job.as_mut().unwrap());
        b.over(d, shelf());
        assert_eq!(b.orig.as_ref().unwrap().raw, orig);
        assert!(b.saved.is_none());
        let _ = std::fs::remove_dir_all(shelf().unwrap().0);
    }

    #[test]
    fn an_empty_slot_takes_a_sound_and_can_be_empty_again() {
        let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("fm1-blank-{}", std::process::id()));
        let shelf = || Some(Shelf(dir.clone()));
        for lose in [0, 7] {
            let _ = std::fs::remove_dir_all(&dir);
            let mut f = Fake { mem: vec![255u8; 81920], open: false, n: 0, lose, dead_after: u32::MAX };
            let mut b = Bench::default();
            let go = |b: &mut Bench, f: &mut Fake| { let d = f.run(b.job.as_mut().unwrap()); b.over(d, shelf()) };
            b.open(0);
            go(&mut b, &mut f);
            assert!(b.blank && !b.bad && b.is_original() && b.base().is_none());
            let tone = crate::fit::Take { x: (0..44_100).map(|i| (i as f32 * 0.06).sin() * 0.5).collect(), rate: 44_100.0, key: 60 };
            b.whole = Some(crate::fit::Whole { name: "Tone".into(), takes: vec![tone], kit: false, keys: 1 });
            b.fit();
            b.fx = READY[1].1;
            assert!(!b.is_saved());
            b.save(b.fx, shelf());
            go(&mut b, &mut f);
            assert!(b.is_saved() && !b.is_original() && !b.bad, "{}", b.says);
            let want = b.other.as_ref().unwrap().with(&READY[1].1);
            assert_eq!(f.mem[..want.len()], want);
            b.undo(shelf());
            go(&mut b, &mut f);
            assert!(b.is_original() && !b.is_saved() && !b.bad && f.len() == 0, "{}", b.says);
            // saved once more, then opened another day: Undo still makes it empty again
            b.save(READY[1].1, shelf());
            go(&mut b, &mut f);
            let (first, plain) = (f.mem[..want.len()].to_vec(), b.other.as_ref().unwrap().raw.clone());
            b.open(0);
            go(&mut b, &mut f);
            assert!(b.blank && !b.bad && !b.is_original() && b.base().is_some_and(|x| x.raw == plain), "{}", b.says);
            b.undo(shelf());
            go(&mut b, &mut f);
            assert!(b.is_original() && f.len() == 0 && !b.bad, "{}", b.says);
            // saved, opened another day and changed: now Undo brings back the sound it had that day
            b.open(0);
            go(&mut b, &mut f);
            assert!(b.blank && b.base().is_none());
            b.whole = Some(crate::fit::Whole { name: "Tone".into(), takes: vec![crate::fit::Take { x: (0..44_100).map(|i| (i as f32 * 0.06).sin() * 0.5).collect(), rate: 44_100.0, key: 60 }], kit: false, keys: 1 });
            b.fit();
            b.save(READY[1].1, shelf());
            go(&mut b, &mut f);
            assert_eq!(f.mem[..first.len()], first);
            b.open(0);
            go(&mut b, &mut f);
            b.save(READY[2].1, shelf());
            go(&mut b, &mut f);
            assert!(!b.blank && !b.is_original() && !b.bad && f.mem[..first.len()] != first, "{}", b.says);
            b.open(0);
            go(&mut b, &mut f);
            assert!(!b.blank && !b.is_original());
            b.undo(shelf());
            go(&mut b, &mut f);
            assert!(b.is_original() && !b.bad && f.mem[..first.len()] == first, "{}", b.says);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every button (places, music, Studio Effects, guitars) with every other: both stay on, it sounds, and off is off.
    #[test]
    fn any_two_buttons_play_together() {
        let sr = 16_000.0;
        let x: Vec<f32> = (0..16_000).map(|t| (t as f32 * 0.17).sin() * 0.6 * (-(t as f32) / 9000.0).exp()).collect();
        let all = READY.len() + crate::rack::LAST as usize;
        let press = |b: &mut Bench, i: usize| if i < READY.len() { b.try_one(i) } else { b.pick((i - READY.len() + 1) as u8) };
        let on = |b: &Bench, i: usize| if i < READY.len() { b.ready >> i & 1 == 1 } else { crate::rack::on(b.fx.rack, (i - READY.len() + 1) as u8) };
        for i in 0..all { for j in i + 1..all {
            let mut b = Bench::default();
            press(&mut b, i); press(&mut b, j);
            assert!(on(&b, i) && on(&b, j), "{i} and {j}");
            if i < READY.len() && j < READY.len() {
                let y = b.fx.apply(&x, sr);
                let top = y.iter().fold(0f32, |m, v| m.max(v.abs()));
                assert!(y.iter().all(|v| v.is_finite()) && top > 0.2 && top < 0.7, "{i} and {j}: {top}");
            }
            press(&mut b, i);
            assert!(!on(&b, i) && on(&b, j), "{i} off, {j} stays");
            press(&mut b, j);
            assert!(b.fx.none(), "{i} and {j} off");
        } }
        // and all of them at once
        let mut b = Bench::default();
        for i in 0..all { press(&mut b, i) }
        assert!((0..all).all(|i| on(&b, i)));
    }

    #[test]
    fn the_styles_keep_their_rhythm() {
        let sr = 16_000.0;
        let x: Vec<f32> = (0..27_000).map(|t| (t as f32 * 0.17).sin() * 0.6 * (-(t as f32) / 9000.0).exp()).collect();
        for (k, b) in BEATS.iter().enumerate() {
            let fx = Fx { beat: 1 << k, ..Fx::default() };
            let y = fx.apply(&x, sr);
            assert_eq!(y.len(), x.len());
            assert!(!fx.none() && y.iter().all(|v| v.abs() <= 0.62), "{k}");
            let loud = |t: f32| { let a = (t * sr) as usize; y[a.min(y.len() - 1)..(a + 480).min(y.len())].iter().fold(0f32, |m, v| m.max(v.abs())) };
            for (step, ..) in b.hits { let t = *step as f32 * b.step; if t < 1.55 { assert!(loud(t + 0.005) > 0.1, "style {k}, step {step}: {}", loud(t + 0.005)) } }
        }
        // a waltz: three beats a bar, the first the lowest
        assert_eq!(BEATS[5].hits.len() % 3, 0);
        assert!(BEATS[5].hits.chunks(3).all(|b| b[0].2 < b[1].2 && b[0].1 > b[1].1));
        // clicked off again: nothing left of it
        let mut b = Bench::default();
        for i in 0..READY.len() { b.try_one(i); assert!(!b.fx.none(), "{}", READY[i].0); b.try_one(i); assert!(b.fx.none(), "{}", READY[i].0) }
    }

    #[test]
    fn every_effect_is_heard_fits_and_never_clips() {
        let s = Slot::read(slot()).unwrap();
        assert_eq!(Fx::default().apply(&s.pcm[0], 16000.0), s.pcm[0]);
        for i in 0..9 {
            for v in [KNOBS[i].1, KNOBS[i].2] {
                let mut fx = Fx::default();
                fx.v[i] = v;
                if i == TIME { fx.v[ECHO] = 60 }
                let y = fx.apply(&s.pcm[0], 16000.0);
                assert_eq!(y.len(), s.pcm[0].len());
                assert!(y.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{}", KNOBS[i].0);
                if v != KNOBS[i].3 { assert_ne!(s.with(&fx), s.raw, "{}", KNOBS[i].0) }
                assert_eq!(s.with(&fx).len(), s.raw.len());
            }
        }
    }

    /// FM1_SLOT=in.slot FM1_OUT=dir: each ready-made effect as a WAV, to hear and look at.
    #[test]
    fn the_length_goes_back_after_an_effect_that_rings() {
        let mut f = Bench::default();
        f.pick(2); assert_eq!(f.fx.v[LENGTH], 60);
        f.pick(5); assert_eq!((f.fx.v[LENGTH], f.look, f.fx.rack), (60, 5, 1 << 2 | 1 << 5));
        f.pick(2); assert_eq!((f.fx.v[LENGTH], f.look), (100, 5));
        f.pick(5); assert!(f.fx.none() && f.look == 0);
    }

    #[test]
    fn the_ready_ones_add_up_and_come_off() {
        let mut f = Bench::default();
        f.pick(11); f.try_one(2); f.try_one(6); f.try_one(8);
        assert!(f.fx.taj && f.fx.back && f.fx.v[PITCH] == -3 && f.fx.v[ROOM] == 85 && f.fx.v[ECHO] == 15 && f.fx.v[LENGTH] == 45);
        f.try_one(2); f.try_one(8);
        assert_eq!(f.fx, Fx { rack: f.fx.rack, set: f.fx.set, ..READY[6].1 });
        f.try_one(6); f.pick(11);
        assert!(f.fx.none());
    }

    #[test]
    fn another_sound_in_the_slot_and_the_original_back() {
        let dir = std::env::temp_dir().join(format!("fm1-other-{}", std::process::id()));
        let shelf = || Some(Shelf(dir.clone()));
        let orig = slot();
        let read = |b: &mut Bench, raw: &[u8]| { *b = Bench { slot: Some(0), job: Some(Job::read(0)), ..Default::default() }; b.over(Done::Read { raw: raw.to_vec(), crc: crc32(raw) }, shelf()) };
        let mut b = Bench::default();
        read(&mut b, &orig);
        assert!(b.is_saved() && b.is_original());
        let tone = crate::fit::Take { x: (0..44_100).map(|i| (i as f32 * 0.06).sin() * 0.5).collect(), rate: 44_100.0, key: 60 };
        b.whole = Some(crate::fit::Whole { name: "Tone".into(), takes: vec![tone], kit: false, keys: 1 });
        b.fit();
        let new = b.other.as_ref().unwrap().raw.clone();
        assert!(!b.is_saved() && b.is_original() && new != orig);
        b.save(b.fx, shelf());
        assert_eq!(b.job.as_ref().unwrap().raw, new);
        b.over(Done::Written(0), shelf());
        assert!(b.is_saved() && !b.is_original());
        // opened again another day: the new sound is there, the original is kept
        read(&mut b, &new);
        assert!(b.is_saved() && !b.is_original() && b.orig.as_ref().unwrap().raw == orig && b.base().unwrap().raw == new);
        // effects on it, saved, opened again, then Undo
        b.fx = READY[1].1;
        b.save(b.fx, shelf());
        let with = b.job.as_ref().unwrap().raw.clone();
        b.over(Done::Written(0), shelf());
        read(&mut b, &with);
        assert!(b.base().unwrap().raw == new && !b.is_original());
        b.undo(shelf());
        assert_eq!(b.job.as_ref().unwrap().raw, orig);
        b.over(Done::Written(0), shelf());
        assert!(b.is_original());
        read(&mut b, &orig);
        assert!(b.is_original() && b.other.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real piano and Taj Mahal slots, with every ready-made effect and some of the rack: read again as the FM-1
    /// does, no held note jumps where it repeats. SLOT_FILES="a.slot b.slot" cargo test --release real_rings -- --ignored
    #[test]
    #[ignore]
    fn real_rings() {
        for f in std::env::var("SLOT_FILES").unwrap().split_whitespace() {
            let s = Slot::read(std::fs::read(f).unwrap()).unwrap();
            // the biggest step across the repeat, against the biggest step inside it
            let jump = |s: &Slot| (0..s.pcm.len()).map(|i| {
                let ((a, b), x, z) = (s.zones[i].ring.unwrap(), &s.pcm[i], &s.raw[ZONES + i * ZLEN..]);
                // the FM-1's way: the decoder goes back to the state kept in the header
                let (mut p, mut ix) = (i16::from_le_bytes([z[22], z[23]]) as i32, z[24] as i32);
                let d = &s.raw[DATA + s.zones[i].off..];
                let again: Vec<f32> = (a..a + 200).map(|k| { turn((d[k / 2] >> (4 * (k & 1)) & 15) as i32, &mut p, &mut ix); p as f32 / 32768.0 }).collect();
                assert!(again.iter().zip(&x[a..]).all(|(u, v)| (u - v).abs() < 1e-6), "the decoder's place at the repeat");
                let most = x[a..=b].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
                (x[a] - x[b]).abs() / most
            }).fold(0f32, f32::max);
            println!("{f}: as it is {:.2}", jump(&s));
            let mut b = Bench::default();
            for i in 0..READY.len() + 23 {
                b.clear();
                if i < READY.len() { b.try_one(i) } else { b.pick((i - READY.len() + 1) as u8) }
                let t = Slot::read(s.with(&b.fx)).unwrap();
                let j = jump(&t);
                println!("  {:12} {j:.2}", if i < READY.len() { READY[i].0 } else { crate::rack::name((i - READY.len() + 1) as u8) });
                assert!(j < 1.05, "a click where it repeats");
            }
        }
    }

    #[test]
    fn ready_made_effects_to_files() {
        let (Ok(i), Ok(o)) = (std::env::var("FM1_SLOT"), std::env::var("FM1_OUT")) else { return };
        let s = Slot::read(std::fs::read(i).unwrap()).unwrap();
        for (n, fx) in READY {
            let t = Instant::now();
            let new = Slot::read(s.with(&fx)).unwrap();
            println!("{n}: {:?} for all {}", t.elapsed(), new.pcm.len());
            let b: Vec<u8> = new.pcm.concat().iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(format!("{o}/{}.f32", n.replace(' ', "_")), b).unwrap();
        }
    }
}
