//! Band: a backing band for the Chords progression (as Mingus's Backing Track Generator and Virtual Drummer).
//! Drums and a base line play on the computer (the General MIDI synth with the GeneralUser GS SoundFont, rich.rs),
//! the chords on the FM-1 itself (or on the computer's piano), in a style: Rock, Pop, Funk, Swing, Bossa, Latin,
//! Reggae, Ballad, or My groove (a 16-step drum grid of your own). A sequencer thread keeps time, sending the FM-1's
//! notes when they're due and the synth's ahead, placed to the sample in the audio callback.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use midir::MidiOutputConnection;

use crate::chords::{Chord, Step};

pub const STYLES: &[&str] = &["Rock", "Pop", "Funk", "Swing", "Bossa", "Latin", "Reggae", "Ballad", "My groove", "Euclid"];

/// A drum line: GM note and 16 steps ('X' accent, 'x' hit, 'o' ghost, '.' rest).
type Drum = (u8, &'static str);
/// A base note: step, length in 16ths, and the tone: 'R' root, '5' fifth, '8' octave, '3' third, 'A' a step towards the
/// next chord's root, 'L' a note of the scale above the root.
type Bass = (u8, u8, char);

struct Style {
    drums: &'static [Drum],
    bass: &'static [Bass],
    /// the chord's hits: step and length (16ths)
    comp: &'static [(u8, u8)],
    /// held chords strike again on every chord change
    held: bool,
    swing: bool,
    bass_program: u8,
}

const KICK: u8 = 36;
const SNARE: u8 = 38;
const STICK: u8 = 37;
const CLAP: u8 = 39;
const HAT: u8 = 42;
const PEDAL: u8 = 44;
const OPEN: u8 = 46;
const RIDE: u8 = 51;
const SHAKER: u8 = 70;
const BELL: u8 = 56;
const CLAVE: u8 = 75;
const CONGA_HI: u8 = 62;
const CONGA_LO: u8 = 64;

static ROCK: Style = Style {
    drums: &[(KICK, "x.......x.x....."), (SNARE, "....X.......X..."), (HAT, "x.x.x.x.x.x.x.x.")],
    bass: &[(0, 2, 'R'), (2, 2, 'R'), (4, 2, 'R'), (6, 2, 'R'), (8, 2, 'R'), (10, 2, 'R'), (12, 2, '5'), (14, 2, 'A')],
    comp: &[(0, 7), (8, 7)], held: true, swing: false, bass_program: 33,
};
static POP: Style = Style {
    drums: &[(KICK, "x.....x...x....."), (SNARE, "....X.......X..."), (HAT, "xoxoxoxoxoxoxoxo")],
    bass: &[(0, 6, 'R'), (6, 2, 'R'), (8, 4, '5'), (12, 2, '8'), (14, 2, 'A')],
    comp: &[(0, 6), (6, 2), (8, 8)], held: true, swing: false, bass_program: 33,
};
static FUNK: Style = Style {
    drums: &[(KICK, "x..x..x...x..x.."), (SNARE, "....X..o.o..X..o"), (HAT, "xxxxxxxXxxxxxxxX"), (OPEN, "...............x")],
    bass: &[(0, 2, 'R'), (3, 1, 'R'), (6, 2, '8'), (7, 1, '5'), (10, 2, 'R'), (13, 1, '3'), (14, 2, 'A')],
    comp: &[(2, 1), (6, 1), (10, 1), (13, 1)], held: false, swing: false, bass_program: 36,
};
static SWING: Style = Style {
    drums: &[(RIDE, "x...x.x.x...x.x."), (PEDAL, "....x.......x..."), (KICK, "o...o...o...o...")],
    bass: &[(0, 4, 'R'), (4, 4, '3'), (8, 4, '5'), (12, 4, 'A')],
    comp: &[(0, 3), (6, 2)], held: false, swing: true, bass_program: 32,
};
static BOSSA: Style = Style {
    drums: &[(STICK, "x..x..x...x..x.."), (KICK, "x..xx..xx..xx..x"), (HAT, "o.o.o.o.o.o.o.o."), (SHAKER, "xoxoxoxoxoxoxoxo")],
    bass: &[(0, 3, 'R'), (3, 5, '5'), (8, 3, 'R'), (11, 5, '5')],
    comp: &[(0, 2), (3, 2), (6, 2), (10, 2), (13, 2)], held: false, swing: false, bass_program: 32,
};
static LATIN: Style = Style {
    drums: &[(BELL, "x...x...x...x..."), (CLAVE, "x..x..x...x.x..."), (CONGA_HI, "..x...xx..x...xx"), (CONGA_LO, "......x.......x."), (KICK, "......x.......x.")],
    bass: &[(6, 6, 'R'), (12, 4, '5')],
    comp: &[(0, 1), (2, 1), (5, 1), (7, 1), (8, 1), (10, 1), (13, 1), (15, 1)], held: false, swing: false, bass_program: 33,
};
static REGGAE: Style = Style {
    drums: &[(KICK, "........x......."), (STICK, "........x......."), (HAT, "..x...x...x...x.")],
    bass: &[(0, 4, 'R'), (6, 2, '8'), (10, 2, '5'), (12, 4, 'R')],
    comp: &[(4, 1), (12, 1)], held: false, swing: false, bass_program: 33,
};
static BALLAD: Style = Style {
    drums: &[(KICK, "o.......o......."), (STICK, "....x.......x..."), (HAT, "o.o.o.o.o.o.o.o.")],
    bass: &[(0, 8, 'R'), (8, 8, '5')],
    comp: &[(0, 16)], held: true, swing: false, bass_program: 32,
};

fn style(i: usize) -> &'static Style {
    [&ROCK, &POP, &FUNK, &SWING, &BOSSA, &LATIN, &REGGAE, &BALLAD, &ROCK, &POP][i.min(9)]
}

/// My groove's instruments (rows of the grid).
pub const GROOVE_ROWS: [(&str, u8); 6] = [("Kick", KICK), ("Snare", SNARE), ("Clap", CLAP), ("Hat", HAT), ("Open hat", OPEN), ("Ride", RIDE)];

/// Where the chords play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChordsOn { Fm1, Piano, Off }

/// What the band plays: the panel sets it every frame; the sequencer reads it on each 16th.
#[derive(Clone)]
pub struct Song {
    pub steps: Vec<Step>,
    pub bpm: u32,
    pub inversion: usize,
    pub octave: i8,
    pub style: usize,
    pub drums: bool,
    pub bass: bool,
    pub chords: ChordsOn,
    pub groove: [[u8; 16]; 6],
    /// milliseconds the FM-1's notes go out later (+) or earlier (-) than the computer's
    pub fm1_delay: i64,
    /// Euclid: for each of GROOVE_ROWS, the hits spread evenly over 16 steps, and how far the pattern is turned
    pub euclid: [(u8, u8); 6],
}

/// A Euclidean rhythm (Toussaint): `hits` spread as evenly as they go over 16 steps, turned `rotate` steps.
/// The drum hits on 16th `s` (note, velocity) for the song's style: its pattern, My groove's grid or Euclid's circles.
fn drum_hits(song: &Song, st: &Style, s: usize) -> Vec<(u8, u8)> {
    let mut out = vec![];
    if song.style == 8 {
        for (row, (_, note)) in GROOVE_ROWS.iter().enumerate() {
            let v = song.groove[row][s];
            if v > 0 { out.push((*note, v)); }
        }
    } else if song.style == 9 {
        for (row, (_, note)) in GROOVE_ROWS.iter().enumerate() {
            let (h, r) = song.euclid[row];
            let pat = euclid(h, r);
            // the first hit of the pattern a little louder, so its shape is heard
            let first = pat.iter().position(|&x| x);
            if pat[s] { out.push((*note, if first == Some(s) { 112 } else { 90 })); }
        }
    } else {
        for (note, pat) in st.drums {
            let v = vel(pat.as_bytes()[s] as char);
            if v > 0 { out.push((*note, v)); }
        }
    }
    out
}

pub fn euclid(hits: u8, rotate: u8) -> [bool; 16] {
    let k = hits.min(16) as usize;
    let mut a = [false; 16];
    for (i, x) in a.iter_mut().enumerate() { *x = k > 0 && ((i + rotate as usize) * k) % 16 < k; }
    a
}

pub fn default_euclid() -> [(u8, u8); 6] { [(5, 0), (2, 4), (0, 0), (11, 0), (3, 2), (0, 0)] }

enum Ev { On(u8, u8, u8), Off(u8, u8), Volume(u8, u8), Program(u8, u8) }

struct Shared {
    song: Mutex<Song>,
    queue: Mutex<VecDeque<(Instant, Ev)>>,
    fm1: Mutex<Option<(Arc<Mutex<MidiOutputConnection>>, bool)>>,
    playing: AtomicBool,
    /// the progression step sounding now (for the panel), usize::MAX when stopped
    at: AtomicUsize,
    volumes: [AtomicI64; 3],
}

pub struct Band {
    shared: Arc<Shared>,
    _stream: Option<cpal::Stream>,
    pub error: Option<String>,
}

fn sixteenths(steps: &[Step]) -> u32 { steps.iter().map(|s| s.beats * 4).sum() }

/// The chord at 16th `k` (looping), its index, and the next chord.
fn chord_at(steps: &[Step], k: u64) -> Option<(usize, &Chord, &Chord, bool)> {
    let total = sixteenths(steps) as u64;
    if total == 0 { return None; }
    let mut kk = k % total;
    for (i, s) in steps.iter().enumerate() {
        let len = s.beats as u64 * 4;
        if kk < len { return Some((i, &s.chord, &steps[(i + 1) % steps.len()].chord, kk == 0)); }
        kk -= len;
    }
    None
}

/// The base note for a tone of the chord (E1..D#2 for the root).
pub fn bass_note(c: &Chord, next: &Chord, tone: char) -> u8 {
    let r = 28 + (c.root as i32 + 12 - 4) % 12;
    let n = match tone {
        '5' => r + c.tones.iter().find(|&&t| t == 7 || t == 6 || t == 8).copied().unwrap_or(7) as i32,
        '8' => r + 12,
        '3' => r + c.tones.get(1).copied().unwrap_or(4) as i32,
        'L' => r + 2,
        'A' => { let nr = 28 + (next.root as i32 + 12 - 4) % 12; if nr == r { r + 7 } else if nr > r { nr - 1 } else { nr + 1 } }
        _ => r,
    };
    n.clamp(24, 60) as u8
}

impl Band {
    pub fn new() -> Band {
        let song = Song { steps: vec![], bpm: 90, inversion: 0, octave: 0, style: 0, drums: true, bass: true, chords: ChordsOn::Fm1, groove: default_groove(), fm1_delay: 0, euclid: default_euclid() };
        let shared = Arc::new(Shared {
            song: Mutex::new(song), queue: Mutex::new(VecDeque::new()), fm1: Mutex::new(None), playing: AtomicBool::new(false),
            at: AtomicUsize::new(usize::MAX), volumes: [AtomicI64::new(100), AtomicI64::new(100), AtomicI64::new(90)],
        });
        Band { shared, _stream: None, error: None }
    }

    pub fn playing(&self) -> bool { self.shared.playing.load(Ordering::Relaxed) }
    pub fn at(&self) -> Option<usize> { let a = self.shared.at.load(Ordering::Relaxed); (a != usize::MAX).then_some(a) }
    pub fn set_fm1(&self, out: Option<(Arc<Mutex<MidiOutputConnection>>, bool)>) { *self.shared.fm1.lock().unwrap() = out; }
    pub fn set_song(&self, s: Song) { *self.shared.song.lock().unwrap() = s; }
    pub fn song(&self) -> Song { self.shared.song.lock().unwrap().clone() }
    /// 0..=127 for drums, base, piano
    pub fn volume(&self, i: usize) -> i64 { self.shared.volumes[i].load(Ordering::Relaxed) }
    pub fn set_volume(&self, i: usize, v: i64) {
        self.shared.volumes[i].store(v, Ordering::Relaxed);
        let ch = [9u8, 1, 0][i];
        self.shared.queue.lock().unwrap().push_back((Instant::now(), Ev::Volume(ch, v as u8)));
    }

    /// The synth and the audio output, the first time the band plays (the SoundFont read: ~1 s).
    fn open(&mut self) -> bool {
        if self._stream.is_some() { return true; }
        let Some(font) = crate::rich::font() else { self.error = Some("The drums and base need the Rich sounds (GeneralUser GS): Sound menu > Rich > Download.".into()); return false };
        let Some(device) = crate::mellotron::output() else { self.error = Some("No sound output found".into()); return false };
        let Ok(config) = device.default_output_config() else { self.error = Some("The sound output can't be opened".into()); return false };
        let rate = config.sample_rate().0;
        let channels = config.channels() as usize;
        let mut settings = rustysynth::SynthesizerSettings::new(rate as i32);
        settings.maximum_polyphony = 64;
        let Ok(mut synth) = rustysynth::Synthesizer::new(&font, &settings) else { self.error = Some("The synth didn't start".into()); return false };
        for (ch, v) in [(9, 0usize), (1, 1), (0, 2)] { synth.process_midi_message(ch, 0xB0, 7, self.volume(v) as i32); }
        let shared = self.shared.clone();
        let (mut l, mut r) = (vec![0f32; 4096], vec![0f32; 4096]);
        let mut render = move |out: &mut [f32]| {
            let frames = out.len() / channels;
            if l.len() < frames { l.resize(frames, 0.0); r.resize(frames, 0.0); }
            let now = Instant::now();
            let mut done = 0usize;
            loop {
                // the next event due in this buffer, at its sample
                let next = {
                    let mut q = shared.queue.lock().unwrap();
                    match q.front() {
                        Some((t, _)) => {
                            let off = t.saturating_duration_since(now).as_secs_f64() * rate as f64;
                            if (off as usize) < frames { q.pop_front().map(|(_, e)| (off as usize, e)) } else { None }
                        }
                        None => None,
                    }
                };
                let upto = next.as_ref().map_or(frames, |(o, _)| (*o).max(done).min(frames));
                if upto > done { synth.render(&mut l[done..upto], &mut r[done..upto]); done = upto; }
                match next {
                    Some((_, Ev::On(ch, n, v))) => synth.note_on(ch as i32, n as i32, v as i32),
                    Some((_, Ev::Off(ch, n))) => synth.note_off(ch as i32, n as i32),
                    Some((_, Ev::Volume(ch, v))) => synth.process_midi_message(ch as i32, 0xB0, 7, v as i32),
                    Some((_, Ev::Program(ch, p))) => synth.process_midi_message(ch as i32, 0xC0, p as i32, 0),
                    None => break,
                }
            }
            for (i, f) in out.chunks_mut(channels).enumerate() {
                let (a, b) = (l[i] * 3.0, r[i] * 3.0);
                for (c, s) in f.iter_mut().enumerate() { *s = if c == 0 { a } else if c == 1 { b } else { (a + b) * 0.5 }; }
            }
        };
        let sc: cpal::StreamConfig = config.clone().into();
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(&sc, move |d: &mut [f32], _: &_| render(d), |_| {}, None),
            _ => { self.error = Some("This sound output isn't supported".into()); return false }
        };
        match stream {
            Ok(s) => { let _ = s.play(); self._stream = Some(s); true }
            Err(e) => { self.error = Some(format!("Sound output: {e}")); false }
        }
    }

    pub fn start(&mut self, count_in: bool) {
        if self.playing() { return; }
        let wants_synth = { let s = self.shared.song.lock().unwrap(); s.drums || s.bass || s.chords == ChordsOn::Piano };
        if wants_synth && !self.open() { return; }
        self.error = None;
        self.shared.playing.store(true, Ordering::Relaxed);
        let shared = self.shared.clone();
        std::thread::spawn(move || sequencer(shared, count_in));
    }

    pub fn stop(&self) { self.shared.playing.store(false, Ordering::Relaxed); }
}

pub fn default_groove() -> [[u8; 16]; 6] {
    let row = |s: &str| { let mut a = [0u8; 16]; for (i, c) in s.chars().enumerate().take(16) { a[i] = vel(c); } a };
    [row("x.....x...x....."), row("....X.......X..."), row("................"), row("x.x.x.x.x.x.x.x."), row("..............x."), row("................")]
}

fn vel(c: char) -> u8 { match c { 'X' => 118, 'x' => 96, 'o' => 52, _ => 0 } }

fn sequencer(shared: Arc<Shared>, count_in: bool) {
    let send_fm1 = |m: [u8; 3]| {
        if let Some((o, felucca)) = shared.fm1.lock().unwrap().clone() {
            let mut v = m;
            if felucca && v[0] >= 0x80 && v[0] < 0xF0 { v[0] = (v[0] & 0xF0) | 15; }
            let _ = o.lock().unwrap().send(&v);
        }
    };
    let ahead = Duration::from_millis(60);
    let start = Instant::now() + Duration::from_millis(120);
    let mut fm1_q: Vec<(Instant, [u8; 3])> = Vec::new();
    let mut offs: Vec<(u64, u8, u8, bool)> = Vec::new();   // (16th it ends, channel, note, on the FM-1)
    let mut prog_set = (255u8, 255u8);
    let lead: u64 = if count_in { 16 } else { 0 };
    let mut k: u64 = 0;           // the next 16th to schedule
    let mut song = shared.song.lock().unwrap().clone();
    let mut t_k = start;          // its time without swing
    while shared.playing.load(Ordering::Relaxed) {
        let now = Instant::now();
        // the FM-1's notes, when due
        fm1_q.sort_by_key(|e| e.0);
        while fm1_q.first().is_some_and(|e| e.0 <= now) { send_fm1(fm1_q.remove(0).1); }
        if t_k > now + ahead { std::thread::sleep(Duration::from_millis(1)); continue; }
        if k % 4 == 0 { song = shared.song.lock().unwrap().clone(); }   // tempo and choices take effect on the beat
        let sixteenth = Duration::from_secs_f64(60.0 / song.bpm.max(20) as f64 / 4.0);
        let st = style(song.style);
        let s = (k % 16) as u8;
        let swing_off = if st.swing && s % 4 == 2 { sixteenth.mul_f64(0.66) } else { Duration::ZERO };
        let at = t_k + swing_off;
        let fm1_at = |t: Instant| if song.fm1_delay >= 0 { t + Duration::from_millis(song.fm1_delay as u64) } else { t.checked_sub(Duration::from_millis((-song.fm1_delay) as u64)).unwrap_or(t) };
        let mut q = shared.queue.lock().unwrap();
        // notes ending now
        offs.retain(|&(end, ch, n, fm1)| {
            if end <= k {
                if fm1 { fm1_q.push((fm1_at(at), [0x80, n, 0])); } else { q.push_back((at, Ev::Off(ch, n))); }
                false
            } else { true }
        });
        if k < lead {
            if k % 4 == 0 { q.push_back((at, Ev::On(9, STICK, if k == 0 { 110 } else { 80 }))); }
        } else if let Some((idx, chord, next, change)) = chord_at(&song.steps, k - lead) {
            shared.at.store(idx, Ordering::Relaxed);
            if prog_set != (st.bass_program, 0) {
                prog_set = (st.bass_program, 0);
                q.push_back((at, Ev::Program(1, st.bass_program)));
                q.push_back((at, Ev::Program(0, 0)));
            }
            if song.drums {
                for (note, v) in drum_hits(&song, st, s as usize) { q.push_back((at, Ev::On(9, note, v))); }
            }
            if song.bass {
                for &(bs, len, tone) in st.bass {
                    if bs == s {
                        let n = bass_note(chord, next, tone);
                        q.push_back((at, Ev::On(1, n, if bs == 0 { 104 } else { 90 })));
                        offs.push((k + len as u64, 1, n, false));
                    }
                }
            }
            if song.chords != ChordsOn::Off {
                let hit = st.comp.iter().find(|c| c.0 == s).map(|c| c.1).or(if change && st.held { Some(8) } else { None });
                if let Some(len) = hit {
                    // a chord's notes never outlast the chord
                    let left = {
                        let total = sixteenths(&song.steps) as u64;
                        let mut kk = (k - lead) % total.max(1);
                        let mut rem = 0u64;
                        for st2 in &song.steps { let l = st2.beats as u64 * 4; if kk < l { rem = l - kk; break; } kk -= l; }
                        rem
                    };
                    let len = (len as u64).min(left.max(1));
                    // what's still sounding from the last chord stops first
                    offs.retain(|&(_, ch, n, fm1)| {
                        if ch == 0 { if fm1 { fm1_q.push((fm1_at(at), [0x80, n, 0])); } else { q.push_back((at, Ev::Off(0, n))); } false } else { true }
                    });
                    for n in chord.voicing(song.inversion, song.octave, false) {
                        match song.chords {
                            ChordsOn::Fm1 => { fm1_q.push((fm1_at(at), [0x90, n, 92])); offs.push((k + len, 0, n, true)); }
                            ChordsOn::Piano => { q.push_back((at, Ev::On(0, n, 84))); offs.push((k + len, 0, n, false)); }
                            ChordsOn::Off => {}
                        }
                    }
                }
            }
        } else {
            // no progression: the drums alone
            // (every style, My groove and Euclid too: they were silent here before 1.4.12)
            if song.drums {
                for (note, v) in drum_hits(&song, st, s as usize) { q.push_back((at, Ev::On(9, note, v))); }
            }
        }
        // keep the queue in time order (swing puts some events later than the next 16th's)
        q.make_contiguous().sort_by_key(|e| e.0);
        drop(q);
        k += 1;
        t_k += sixteenth;
    }
    // stopped: let go of everything
    let now = Instant::now();
    let mut q = shared.queue.lock().unwrap();
    for (_, ch, n, fm1) in offs.drain(..) {
        if fm1 { send_fm1([0x80, n, 0]); } else { q.push_back((now, Ev::Off(ch, n))); }
    }
    for (_, m) in fm1_q.drain(..) { if m[0] & 0xF0 == 0x80 { send_fm1(m); } }
    shared.at.store(usize::MAX, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styles_are_sixteen_steps() {
        for i in 0..STYLES.len() {
            let s = style(i);
            for (_, p) in s.drums { assert_eq!(p.len(), 16, "{} drums", STYLES[i]); }
            for &(st, len, _) in s.bass { assert!(st < 16 && len > 0); }
            for &(st, len) in s.comp { assert!(st < 16 && len > 0); }
        }
    }
    #[test]
    fn drums_alone_in_every_style() {
        // no progression: My groove and Euclid play too (they were silent before 1.4.12)
        for i in 0..STYLES.len() {
            let song = Song { steps: vec![], bpm: 90, inversion: 0, octave: 0, style: i, drums: true, bass: true, chords: ChordsOn::Fm1, groove: default_groove(), fm1_delay: 0, euclid: default_euclid() };
            let hits: usize = (0..16).map(|s| drum_hits(&song, style(i), s).len()).sum();
            assert!(hits > 0, "{} is silent", STYLES[i]);
        }
    }
    #[test]
    fn euclidean() {
        let p = |h, r| euclid(h, r).iter().map(|&x| if x { 'x' } else { '.' }).collect::<String>();
        assert_eq!(p(4, 0), "x...x...x...x...");
        assert_eq!(euclid(5, 0).iter().filter(|&&x| x).count(), 5);
        assert_eq!(euclid(16, 3).iter().filter(|&&x| x).count(), 16);
        assert_eq!(p(0, 5), "................");
        assert_eq!(p(4, 1), "...x...x...x...x");          // turned one step
    }
    #[test]
    fn base_notes() {
        let c = Chord { root: 0, tones: vec![0, 4, 7] };
        let g = Chord { root: 7, tones: vec![0, 4, 7] };
        assert_eq!(bass_note(&c, &g, 'R'), 36);       // C2
        assert_eq!(bass_note(&c, &g, '5'), 43);
        assert_eq!(bass_note(&c, &g, '3'), 40);
        assert_eq!(bass_note(&c, &g, 'A'), 32);       // down towards G1 (31): from G#1, a half step above
        let e = Chord { root: 4, tones: vec![0, 3, 7] };
        assert_eq!(bass_note(&e, &c, 'R'), 28);       // E1, the lowest root
    }
    #[test]
    fn chord_positions() {
        let st = vec![Step { chord: Chord { root: 0, tones: vec![0, 4, 7] }, beats: 4 }, Step { chord: Chord { root: 7, tones: vec![0, 4, 7] }, beats: 2 }];
        assert_eq!(chord_at(&st, 0).unwrap().0, 0);
        assert!(chord_at(&st, 0).unwrap().3);
        assert_eq!(chord_at(&st, 15).unwrap().0, 0);
        assert_eq!(chord_at(&st, 16).unwrap().0, 1);
        assert!(chord_at(&st, 16).unwrap().3);
        assert_eq!(chord_at(&st, 24).unwrap().0, 0);   // looped
        assert!(chord_at(&[], 3).is_none());
    }
}
