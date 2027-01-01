//! Each instrument's sounds and effects, as icons (tiles): several at once, each on or off with its own volume, in the
//! order dragged to. Every tile is a live sound of its own: a change is heard at once, also in the middle of a note.

use crate::band::{drum_row, Sound, Voice, CHORDS, DRUMS};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq, Debug)]
pub enum Frame { /** the style's own */ Usual, /** General MIDI */ Own(u8), File(String), /** an instrument plug-in */ Plug { id: String, name: String }, Fx(u8) }

#[derive(Clone, PartialEq, Debug)]
pub struct Tile { pub id: u64, pub what: Frame, /** one drum only (a file) */ pub drum: Option<usize>, pub on: bool, /** 0..=100 */ pub vol: u8, pub octave: i8, /** a plug-in's settings */ pub state: String }
impl Tile {
    pub fn new(what: Frame, drum: Option<usize>) -> Tile {
        static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Tile { id: ID.fetch_add(1, Ordering::Relaxed), what, drum, on: true, vol: 80, octave: 0, state: String::new() }
    }
    pub fn json(&self) -> serde_json::Value {
        let (kind, n, text, name) = match &self.what { Frame::Usual => ("usual", 0, "", ""), Frame::Own(n) => ("own", *n, "", ""), Frame::File(f) => ("file", 0, f.as_str(), ""), Frame::Plug { id, name } => ("plug", 0, id.as_str(), name.as_str()), Frame::Fx(n) => ("fx", *n, "", "") };
        serde_json::json!({ "kind": kind, "n": n, "text": text, "name": name, "drum": self.drum, "on": self.on, "vol": self.vol, "octave": self.octave, "state": self.state })
    }
    pub fn read(v: &serde_json::Value) -> Option<Tile> {
        let n = v["n"].as_u64().unwrap_or(0).min(127) as u8;
        let text = v["text"].as_str().unwrap_or("").to_string();
        let what = match v["kind"].as_str()? { "usual" => Frame::Usual, "own" => Frame::Own(n), "file" if !text.is_empty() => Frame::File(text), "plug" if !text.is_empty() => Frame::Plug { id: text, name: v["name"].as_str().unwrap_or("Instrument").into() }, "fx" if (n as usize) < EFFECTS => Frame::Fx(n), _ => return None };
        Some(Tile { on: v["on"].as_bool().unwrap_or(true), vol: v["vol"].as_u64().unwrap_or(80).min(100) as u8, octave: v["octave"].as_i64().unwrap_or(0).clamp(-3, 3) as i8, state: v["state"].as_str().unwrap_or("").into(), ..Tile::new(what, v["drum"].as_u64().filter(|d| *d < 6).map(|d| d as usize)) })
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Row { pub sounds: Vec<Tile>, pub effects: Vec<Tile> }
impl Row {
    pub fn usual() -> Row { Row { sounds: vec![Tile::new(Frame::Usual, None)], effects: vec![] } }
    /// With a sound or an effect more: the first sound chosen takes the place of the style's own.
    pub fn with(&self, t: Tile) -> Row {
        let mut r = self.clone();
        if matches!(t.what, Frame::Fx(_)) { r.effects.retain(|e| e.what != t.what); r.effects.push(t); return r; }
        if t.drum.is_some() { r.sounds.retain(|s| s.drum != t.drum); } else if matches!(r.sounds.iter().filter(|s| s.drum.is_none()).collect::<Vec<_>>()[..], [Tile { what: Frame::Usual, .. }]) { r.sounds.retain(|s| s.drum.is_some()); }
        r.sounds.push(t);
        r
    }
}

pub const PLAYERS: usize = crate::guitar::KINDS;
const OTHERS: [&str; 8] = ["Studio", "Tube", "Tape echo", "Juno chorus", "Leslie", "Shimmer hall", "Taj Mahal", "Throb"];
/// The band's beat, for Throb: one more on each beat heard, and the tempo.
pub static BEAT: AtomicU32 = AtomicU32::new(0);
pub static TEMPO: AtomicU32 = AtomicU32::new(90);
pub const EFFECTS: usize = PLAYERS + OTHERS.len();
pub fn effect_name(n: u8) -> String { let n = n as usize; if n < PLAYERS { format!("{}'s guitar", crate::guitar::NAMES[n]) } else { OTHERS.get(n - PLAYERS).copied().unwrap_or("Effect").into() } }

type Run = Box<dyn FnMut(f32) -> (f32, f32) + Send>;
/// An effect of the app's, one of its own for this row; true: a room (it's added to the sound, not in its place).
fn make_effect(n: u8, rate: f32) -> (Run, bool) {
    let n = n as usize;
    if n < PLAYERS { let mut g = crate::guitar::Rig::new(n, rate); return (Box::new(move |x| g.next(x)), false); }
    match n - PLAYERS {
        0 => { let mut d = crate::studio::Desk::new(rate); (Box::new(move |x| d.next(x)), false) }
        1 => { let mut d = crate::tube::Desk::new(rate); (Box::new(move |x| d.next(x)), false) }
        2 => { let mut d = crate::tapeecho::Machine::new(rate); (Box::new(move |x| d.next(x)), false) }
        3 => { let mut d = crate::juno::Chorus::new(rate); (Box::new(move |x| d.next(x)), false) }
        4 => { let mut d = crate::leslie::Cabinet::new(rate); (Box::new(move |x| d.next(x)), false) }
        5 => { let mut d = crate::shimmer::Engine::new(rate); (Box::new(move |x| d.next(x)), true) }
        7 => {
            // pumps with the beat: pressed down on it, and swelling back before the next
            let (mut seen, mut at, mut g) = (BEAT.load(Ordering::Relaxed), 0.0f32, 1.0f32);
            (Box::new(move |x| {
                let b = BEAT.load(Ordering::Relaxed);
                if b != seen { seen = b; at = 0.0; }
                at += TEMPO.load(Ordering::Relaxed) as f32 / 60.0 / rate;
                let t = (at.fract() / 0.72).min(1.0);
                g += (0.04 + 0.96 * t * t * (3.0 - 2.0 * t) - g) * 0.01;
                (x * g, x * g)
            }), false)
        }
        _ => { let mut d = crate::taj::Dome::new(rate); (Box::new(move |x| d.next_live(x)), true) }
    }
}

pub enum Source {
    Synth(Box<rustysynth::Synthesizer>, i32),
    File(Arc<Sound>, Vec<Voice>),
    #[cfg(target_os = "macos")]
    Plug(crate::au::Unit, u8),
}
struct Inner { src: Source, now: f32, l: Vec<f32>, r: Vec<f32> }

/// A sound playing.
pub struct Live { pub id: u64, pub key: String, part: usize, pub drum: Option<usize>, octave: i8, gain: AtomicU32, inner: Mutex<Inner>, /** a plug-in, for its window and its settings */ pub raw: usize }
impl Live {
    pub fn new(id: u64, key: String, part: usize, drum: Option<usize>, octave: i8, src: Source) -> Live {
        let raw = match &src { #[cfg(target_os = "macos")] Source::Plug(u, _) => u.raw() as usize, _ => 0 };
        Live { id, key, part, drum, octave, gain: AtomicU32::new(0), raw, inner: Mutex::new(Inner { src, now: 0.0, l: vec![], r: vec![] }) }
    }
    pub fn set_gain(&self, g: f32) { self.gain.store(g.to_bits(), Ordering::Relaxed); }
    pub fn gain(&self) -> f32 { f32::from_bits(self.gain.load(Ordering::Relaxed)) }
    /// `taken`: the drums that have a sound of their own.
    pub fn on(&self, note: u8, vel: u8, rate: f32, taken: &[bool; 6]) {
        let row = if self.part == DRUMS { drum_row(note) } else { None };
        let n = if self.part == DRUMS { note } else { (note as i32 + self.octave as i32 * 12).clamp(0, 127) as u8 };
        let mut i = self.inner.lock().unwrap();
        if let Source::File(s, voices) = &mut i.src {
            // one at a time in a bass, a melody or a drum; a closed hat stops the open one
            if self.part == DRUMS && row == Some(3) && self.drum == Some(4) { for v in voices.iter_mut() { v.off = true; } }
            if self.part == DRUMS && self.drum != row { return; }
            for v in voices.iter_mut() { if self.part != CHORDS || v.note == n { v.off = true; } }
            if voices.len() >= 24 { voices.remove(0); }
            voices.push(Voice::new(s.clone(), if self.part == DRUMS { 10 } else { self.part }, n, vel, rate));
            return;
        }
        if row.is_some_and(|r| taken[r]) { return; }
        match &mut i.src {
            Source::Synth(s, ch) => s.note_on(*ch, n as i32, vel as i32),
            #[cfg(target_os = "macos")]
            Source::Plug(u, ch) => u.midi(0x90 | *ch, n, vel),
            Source::File(..) => {}
        }
    }
    pub fn off(&self, note: u8) {
        let n = if self.part == DRUMS { note } else { (note as i32 + self.octave as i32 * 12).clamp(0, 127) as u8 };
        match &mut self.inner.lock().unwrap().src {
            Source::Synth(s, ch) => s.note_off(*ch, n as i32),
            Source::File(_, v) => for v in v { if v.note == n && self.part != DRUMS { v.off = true; } },
            #[cfg(target_os = "macos")]
            Source::Plug(u, ch) => u.midi(0x80 | *ch, n, 0),
        }
    }
    pub fn add(&self, l: &mut [f32], r: &mut [f32], rate: f32) {
        let n = l.len();
        let want = self.gain();
        let mut i = self.inner.lock().unwrap();
        let Inner { src, now, l: il, r: ir } = &mut *i;
        if il.len() < n { il.resize(n, 0.0); ir.resize(n, 0.0); }
        let (il, ir) = (&mut il[..n], &mut ir[..n]);
        let up = match src {
            Source::Synth(s, _) => { s.render(il, ir); 3.0 }
            Source::File(_, v) => { il.fill(0.0); ir.fill(0.0); v.retain_mut(|v| v.add(il, ir, rate)); 1.0 }
            #[cfg(target_os = "macos")]
            Source::Plug(u, _) => { u.render(il, ir); 1.0 }
        };
        for k in 0..n { *now += (want - *now) * 0.003; l[k] += il[k] * up * *now; r[k] += ir[k] * up * *now; }
    }
}

/// An effect working on a row.
pub struct LiveFx { pub id: u64, pub kind: u8, amount: AtomicU32, inner: Mutex<(Run, bool, f32)> }
impl LiveFx {
    pub fn new(id: u64, kind: u8, rate: f32) -> LiveFx { let (f, room) = make_effect(kind, rate); LiveFx { id, kind, amount: AtomicU32::new(0), inner: Mutex::new((f, room, 0.0)) } }
    pub fn set(&self, a: f32) { self.amount.store(a.to_bits(), Ordering::Relaxed); }
    pub fn run(&self, l: &mut [f32], r: &mut [f32]) {
        let want = f32::from_bits(self.amount.load(Ordering::Relaxed));
        let (f, room, now) = &mut *self.inner.lock().unwrap();
        if want == 0.0 && *now < 1e-4 { *now = 0.0; return; }
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            *now += (want - *now) * 0.002;
            let (x, y) = f((*a + *b) * 0.5);
            let (x, y) = (if x.is_finite() { x } else { 0.0 }, if y.is_finite() { y } else { 0.0 });
            let dry = if *room { 1.0 } else { 1.0 - *now };
            *a = *a * dry + x * *now; *b = *b * dry + y * *now;
        }
    }
}

#[derive(Default, Clone)]
pub struct Set { pub sounds: [Vec<Arc<Live>>; 4], pub effects: [Vec<Arc<LiveFx>>; 4] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_effect_works_on_a_row() {
        let tone: Vec<f32> = (0..24_000).map(|i| (i as f32 / 48_000.0 * 220.0 * std::f32::consts::TAU).sin() * 0.3).collect();
        for n in 0..EFFECTS as u8 {
            let fx = LiveFx::new(1, n, 48_000.0);
            let (mut l, mut r) = (tone.clone(), tone.clone());
            fx.run(&mut l, &mut r); assert_eq!(l, tone, "{}", effect_name(n));        // (off: nothing changed)
            fx.set(1.0); fx.run(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 3.0), "{}", effect_name(n));
            assert!(l[12_000..].iter().zip(&tone[12_000..]).any(|(a, b)| (a - b).abs() > 0.01), "{}", effect_name(n));
        }
    }
    #[test]
    fn tiles_are_kept_and_added() {
        let r = Row::usual().with(Tile::new(Frame::Own(33), None));
        assert_eq!(r.sounds.len(), 1);                                              // in place of the style's own
        let r = r.with(Tile::new(Frame::Plug { id: "a:b".into(), name: "Analog Lab V".into() }, None)).with(Tile::new(Frame::Fx(2), None)).with(Tile::new(Frame::Fx(2), None));
        assert_eq!((r.sounds.len(), r.effects.len()), (2, 1));
        let d = Row::usual().with(Tile::new(Frame::File("/k.wav".into()), Some(0)));
        assert_eq!(d.sounds.len(), 2);                                              // (the other drums stay)
        for t in r.sounds.iter().chain(&r.effects).chain(&d.sounds) { let b = Tile::read(&t.json()).unwrap(); assert_eq!(Tile { id: t.id, ..b }, *t); }
        assert!(Tile::read(&serde_json::json!({ "kind": "fx", "n": 99 })).is_none() && Tile::read(&serde_json::json!(3)).is_none());
    }
}
