//! Band: a backing band for the Chords progression (as Mingus's Backing Track Generator and Virtual Drummer).
//! Drums and a base line play on the computer (the General MIDI synth with the GeneralUser GS SoundFont, rich.rs),
//! the chords on the FM-1 itself, in a style: Rock, Pop, Funk, Swing, Bossa, Latin, Reggae, Ballad, or My groove (a
//! 16-step drum grid of your own), with a bass line and a melody of your own (line.rs). Each part plays on the
//! computer, the FM-1 or any other MIDI gear plugged in, on the channel you pick ("Plays on"). A sequencer thread keeps time, sending the FM-1's
//! notes when they're due and the synth's ahead, placed to the sample in the audio callback.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, StreamTrait};

use midir::{MidiOutput, MidiOutputConnection};

use crate::chords::{Chord, Key, Step};
use crate::line::{pitch, Line};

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

/// The band's parts, in the order of `Song::parts`.
pub const PARTS: [&str; 4] = ["Drums", "Bass", "Chords", "Melody"];
pub const DRUMS: usize = 0;
pub const BASS: usize = 1;
pub const CHORDS: usize = 2;
pub const MELODY: usize = 3;
/// The computer synth's channel for each part; also other gear's, until one is picked.
const CHANNEL: [u8; 4] = [9, 1, 0, 2];
/// The lowest root of a drawn bass line and melody (line.rs).
pub const LOW: [i32; 4] = [0, 28, 0, 55];
/// The melody's sounds on the computer (General MIDI).
pub const MELODY_SOUNDS: [(&str, u8); 6] = [("Electric piano", 4), ("Vibraphone", 11), ("Flute", 73), ("Sax", 65), ("Strings", 48), ("Synth", 80)];

/// Where a part plays. Gear: a MIDI output by its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place { Computer, Fm1, Gear(String) }

/// A part: on or off, where it plays, and its channel (1 to 16; 0 picks the usual one).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part { pub on: bool, pub place: Place, pub channel: u8 }

pub fn default_parts() -> [Part; 4] {
    let p = |on, place| Part { on, place, channel: 0 };
    [p(true, Place::Computer), p(true, Place::Computer), p(true, Place::Fm1), p(false, Place::Computer)]
}

/// The MIDI channel (0 to 15) a part goes out on. On the FM-1 with nothing picked: as the screen's keys do
/// (main.rs screen_key_msg), the drums on 10.
pub fn channel(part: usize, p: &Part, felucca: bool) -> u8 {
    match (&p.place, p.channel) {
        (Place::Computer, _) => CHANNEL[part],
        (_, c @ 1..=16) => c - 1,
        (Place::Fm1, _) => if part == DRUMS { 9 } else if felucca { 15 } else { 0 },
        (Place::Gear(_), _) => CHANNEL[part],
    }
}

/// What the band plays: the panel sets it every frame; the sequencer reads it on each 16th.
#[derive(Clone)]
pub struct Song {
    pub steps: Vec<Step>,
    pub bpm: u32,
    pub inversion: usize,
    pub octave: i8,
    pub style: usize,
    pub parts: [Part; 4],
    /// your own bass line in place of the style's
    pub bass_line: Option<Line>,
    pub melody: Line,
    pub melody_sound: u8,
    pub key: Key,
    pub groove: [[u8; 16]; 6],
    /// milliseconds the FM-1's and other gear's notes go out later (+) or earlier (-) than the computer's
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
    fm1: Mutex<Option<(Arc<Mutex<crate::wifi::Out>>, bool)>>,
    playing: AtomicBool,
    /// the progression step sounding now (for the panel), usize::MAX when stopped
    at: AtomicUsize,
    volumes: [AtomicI64; 4],
    /// the 16th sounding now, from the song's start (for the grids), usize::MAX when stopped
    step: AtomicUsize,
    /// the sequencer's thread hasn't finished letting go of its notes
    running: AtomicBool,
    /// the computer's synth is open (else nothing is queued for it)
    synth: AtomicBool,
    /// other gear, open, by name
    gear: Mutex<HashMap<String, MidiOutputConnection>>,
}

impl Shared {
    fn felucca(&self) -> bool { self.fm1.lock().unwrap().as_ref().is_some_and(|f| f.1) }
    fn send(&self, to: &Place, m: [u8; 3]) {
        match to {
            Place::Fm1 => if let Some((o, _)) = self.fm1.lock().unwrap().clone() { let _ = o.lock().unwrap().send(&m); },
            Place::Gear(n) => if let Some(o) = self.gear.lock().unwrap().get_mut(n) { let _ = o.send(&m); },
            Place::Computer => {}
        }
    }
}

/// The MIDI outputs by name; a second one of the same name is "name (2)".
fn named(o: &MidiOutput) -> Vec<(String, midir::MidiOutputPort)> {
    let mut seen: HashMap<String, u32> = HashMap::new();
    o.ports().into_iter().filter_map(|p| {
        let n = o.port_name(&p).ok()?;
        let k = seen.entry(n.clone()).or_insert(0); *k += 1;
        Some((if *k > 1 { format!("{n} ({k})") } else { n }, p))
    }).collect()
}

pub struct Band {
    shared: Arc<Shared>,
    _stream: Option<cpal::Stream>,
    pub error: Option<String>,
    /// other gear plugged in, looked for once a second
    pub outputs: Vec<String>,
    scanner: Option<MidiOutput>,
    looked: Option<Instant>,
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
        let song = Song { steps: vec![], bpm: 90, inversion: 0, octave: 0, style: 0, parts: default_parts(), bass_line: None, melody: Line::new(false), melody_sound: 4, key: Key { root: 0, mode: 0 }, groove: default_groove(), fm1_delay: 0, euclid: default_euclid() };
        let shared = Arc::new(Shared {
            song: Mutex::new(song), queue: Mutex::new(VecDeque::new()), fm1: Mutex::new(None), playing: AtomicBool::new(false),
            at: AtomicUsize::new(usize::MAX), volumes: [AtomicI64::new(100), AtomicI64::new(100), AtomicI64::new(90), AtomicI64::new(100)],
            step: AtomicUsize::new(usize::MAX), running: AtomicBool::new(false), synth: AtomicBool::new(false), gear: Mutex::new(HashMap::new()),
        });
        Band { shared, _stream: None, error: None, outputs: vec![], scanner: None, looked: None }
    }

    pub fn playing(&self) -> bool { self.shared.playing.load(Ordering::Relaxed) }
    pub fn at(&self) -> Option<usize> { let a = self.shared.at.load(Ordering::Relaxed); (a != usize::MAX).then_some(a) }
    pub fn set_fm1(&self, out: Option<(Arc<Mutex<crate::wifi::Out>>, bool)>) { *self.shared.fm1.lock().unwrap() = out; }
    pub fn set_song(&self, s: Song) { *self.shared.song.lock().unwrap() = s; }
    pub fn song(&self) -> Song { self.shared.song.lock().unwrap().clone() }
    /// The 16th of the song sounding now (for the grids).
    pub fn step(&self) -> Option<usize> { let a = self.shared.step.load(Ordering::Relaxed); (a != usize::MAX).then_some(a) }

    /// Once a second: what other gear is plugged in (`fm1`: the FM-1's own port, left out), and the gear the parts
    /// play on opened, or let go when nothing plays on it any more.
    pub fn look(&mut self, fm1: Option<&str>, parts: &[Part; 4]) {
        let now = Instant::now();
        let want: Vec<&String> = parts.iter().filter_map(|p| if let Place::Gear(n) = &p.place { Some(n) } else { None }).collect();
        let waiting = { let g = self.shared.gear.lock().unwrap(); want.iter().any(|n| self.outputs.contains(n) && !g.contains_key(*n)) };
        if !waiting && self.looked.is_some_and(|t| now - t < Duration::from_secs(1)) { return; }
        self.looked = Some(now);
        if self.scanner.is_none() { self.scanner = MidiOutput::new(crate::APP_NAME).ok(); }
        let Some(o) = &self.scanner else { return };
        let all = named(o);
        self.outputs = all.iter().map(|(n, _)| n.clone()).filter(|n| Some(n.as_str()) != fm1).collect();
        let mut gear = self.shared.gear.lock().unwrap();
        let playing = self.shared.running.load(Ordering::Relaxed);
        gear.retain(|n, _| all.iter().any(|(a, _)| a == n) && (playing || want.contains(&n)));
        for n in want {
            if gear.contains_key(n) { continue; }
            let Some((_, p)) = all.iter().find(|(a, _)| a == n) else { continue };
            if let Ok(c) = MidiOutput::new(crate::APP_NAME).map_err(|_| ()).and_then(|m| m.connect(p, "FM-1 Big Screen band").map_err(|_| ())) { gear.insert(n.clone(), c); }
        }
    }

    /// Stops, and waits (a moment) until every note is let go: the app is closing.
    pub fn finish(&self) {
        self.stop();
        for _ in 0..100 { if !self.shared.running.load(Ordering::Relaxed) { break; } std::thread::sleep(Duration::from_millis(1)); }
    }

    /// A note of a drawn line heard as it's put, where its part plays (not while the band plays).
    pub fn preview(&mut self, part: usize, note: u8) {
        if self.playing() { return; }
        let song = self.song();
        let (p, ch) = (&song.parts[part], channel(part, &song.parts[part], self.shared.felucca()));
        if p.place == Place::Computer {
            if !self.open() { return; }
            let now = Instant::now();
            let mut q = self.shared.queue.lock().unwrap();
            q.push_back((now, Ev::Program(ch, if part == BASS { style(song.style).bass_program } else { song.melody_sound })));
            q.push_back((now, Ev::On(ch, note, 96)));
            q.push_back((now + Duration::from_millis(260), Ev::Off(ch, note)));
            q.make_contiguous().sort_by_key(|e| e.0);
        } else {
            let (shared, place) = (self.shared.clone(), p.place.clone());
            std::thread::spawn(move || { shared.send(&place, [0x90 | ch, note, 96]); std::thread::sleep(Duration::from_millis(260)); shared.send(&place, [0x80 | ch, note, 0]); });
        }
    }

    /// 0..=127 for drums, base, chords, melody
    pub fn volume(&self, i: usize) -> i64 { self.shared.volumes[i].load(Ordering::Relaxed) }
    pub fn set_volume(&self, i: usize, v: i64) {
        self.shared.volumes[i].store(v, Ordering::Relaxed);
        let ch = CHANNEL[i];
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
        for (v, ch) in CHANNEL.iter().enumerate() { synth.process_midi_message(*ch as i32, 0xB0, 7, self.volume(v) as i32); }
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
            Ok(s) => { self.shared.queue.lock().unwrap().clear(); let _ = s.play(); self._stream = Some(s); self.shared.synth.store(true, Ordering::Relaxed); true }
            Err(e) => { self.error = Some(format!("Sound output: {e}")); false }
        }
    }

    fn wants_synth(&self) -> bool { self.shared.song.lock().unwrap().parts.iter().any(|p| p.on && p.place == Place::Computer) }

    /// Every frame while it plays: a part moved to the computer opens its synth.
    pub fn keep(&mut self) { if self.playing() && self._stream.is_none() && self.error.is_none() && self.wants_synth() { self.open(); } }

    pub fn start(&mut self, count_in: bool) {
        if self.playing() { return; }
        self.finish();          // (the last one's thread, still letting go)
        self.error = None;
        if self.wants_synth() && !self.open() { return; }
        self.shared.playing.store(true, Ordering::Relaxed);
        self.shared.running.store(true, Ordering::Relaxed);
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

/// A note sounding: the 16th it ends, its part, where it went and on which channel (its end goes the same way, also
/// when the part has been moved since).
struct Held { end: u64, part: usize, to: Place, ch: u8, note: u8 }

fn sequencer(shared: Arc<Shared>, count_in: bool) {
    let ahead = Duration::from_millis(60);
    let start = Instant::now() + Duration::from_millis(120);
    let mut out_q: Vec<(Instant, Place, [u8; 3])> = Vec::new();     // the FM-1's and other gear's, sent when due
    let mut held: Vec<Held> = Vec::new();
    let mut programs = None;
    let lead: u64 = if count_in { 16 } else { 0 };
    let mut k: u64 = 0;           // the next 16th to schedule
    let mut song = shared.song.lock().unwrap().clone();
    let mut t_k = start;          // its time without swing
    while shared.playing.load(Ordering::Relaxed) {
        let now = Instant::now();
        // the FM-1's and other gear's notes, when due
        out_q.sort_by_key(|e| e.0);
        while out_q.first().is_some_and(|e| e.0 <= now) { let (_, to, m) = out_q.remove(0); shared.send(&to, m); }
        if t_k > now + ahead { std::thread::sleep(Duration::from_millis(1)); continue; }
        if k % 4 == 0 { song = shared.song.lock().unwrap().clone(); }   // tempo and choices take effect on the beat
        let felucca = shared.felucca();
        let sixteenth = Duration::from_secs_f64(60.0 / song.bpm.max(20) as f64 / 4.0);
        let st = style(song.style);
        let s = (k % 16) as u8;
        let swing_off = if st.swing && s % 4 == 2 { sixteenth.mul_f64(0.66) } else { Duration::ZERO };
        let at = t_k + swing_off;
        let out_at = if song.fm1_delay >= 0 { at + Duration::from_millis(song.fm1_delay as u64) } else { at.checked_sub(Duration::from_millis((-song.fm1_delay) as u64)).unwrap_or(at) };
        let synth = shared.synth.load(Ordering::Relaxed);
        let mut q = shared.queue.lock().unwrap();
        let end = |q: &mut VecDeque<(Instant, Ev)>, out_q: &mut Vec<(Instant, Place, [u8; 3])>, h: &Held| {
            if h.to == Place::Computer { if synth { q.push_back((at, Ev::Off(h.ch, h.note))); } } else { out_q.push((out_at, h.to.clone(), [0x80 | h.ch, h.note, 0])); }
        };
        // notes ending now
        held.retain(|h| if h.end <= k { end(&mut q, &mut out_q, h); false } else { true });
        // what starts on this 16th: (part, note, loudness, length)
        let mut hits: Vec<(usize, u8, u8, u64)> = vec![];
        if k < lead {
            if k % 4 == 0 { hits.push((DRUMS, STICK, if k == 0 { 110 } else { 80 }, 1)); }
        } else {
            let kk = k - lead;
            shared.step.store(kk as usize, Ordering::Relaxed);
            let here = chord_at(&song.steps, kk);
            if let Some((idx, ..)) = here { shared.at.store(idx, Ordering::Relaxed); }
            for (note, v) in drum_hits(&song, st, s as usize) { hits.push((DRUMS, note, v, 1)); }
            // (with no progression, a line of your own plays over the home key's first chord)
            let home = song.key.stacked(0, 3);
            let chord = here.map_or(&home, |h| h.1);
            if let Some(l) = &song.bass_line {
                if let Some(n) = l.starts(kk) { hits.push((BASS, pitch(n.row, l, &song.key, chord, LOW[BASS]), if n.at % 16 == 0 { 104 } else { 92 }, n.len as u64)); }
            } else if let Some((_, chord, next, _)) = here {
                for &(bs, len, tone) in st.bass { if bs == s { hits.push((BASS, bass_note(chord, next, tone), if bs == 0 { 104 } else { 90 }, len as u64)); } }
            }
            if let Some(n) = song.melody.starts(kk) { hits.push((MELODY, pitch(n.row, &song.melody, &song.key, chord, LOW[MELODY]), if n.at % 4 == 0 { 100 } else { 88 }, n.len as u64)); }
            if let Some((_, chord, _, change)) = here {
                let hit = st.comp.iter().find(|c| c.0 == s).map(|c| c.1).or(if change && st.held { Some(8) } else { None });
                if let Some(len) = hit {
                    // a chord's notes never outlast the chord
                    let left = {
                        let mut kk = kk % (sixteenths(&song.steps) as u64).max(1);
                        let mut rem = 0u64;
                        for st2 in &song.steps { let l = st2.beats as u64 * 4; if kk < l { rem = l - kk; break; } kk -= l; }
                        rem
                    };
                    for n in chord.voicing(song.inversion, song.octave, false) { hits.push((CHORDS, n, 92, (len as u64).min(left.max(1)))); }
                }
            }
        }
        // the computer's sounds
        let want = (st.bass_program, song.melody_sound);
        if synth && programs != Some(want) {
            programs = Some(want);
            q.push_back((at, Ev::Program(CHANNEL[BASS], want.0)));
            q.push_back((at, Ev::Program(CHANNEL[CHORDS], 0)));
            q.push_back((at, Ev::Program(CHANNEL[MELODY], want.1)));
        }
        // a chord or a melody note: what's still sounding of its part stops first
        for part in [CHORDS, MELODY] {
            if hits.iter().any(|h| h.0 == part) { held.retain(|h| if h.part == part { end(&mut q, &mut out_q, h); false } else { true }); }
        }
        for (part, note, v, len) in hits {
            let p = &song.parts[part];
            if !p.on { continue; }
            let ch = channel(part, p, felucca);
            if p.place == Place::Computer {
                if !synth { continue; }
                q.push_back((at, Ev::On(ch, note, if part == CHORDS { 84 } else { v })));
                if part == DRUMS { continue; }                  // (the synth's drums ring by themselves)
            } else {
                // the same note still held there (two parts on one channel, or a drum again): ended first
                held.retain(|h| if h.to == p.place && h.ch == ch && h.note == note { end(&mut q, &mut out_q, h); false } else { true });
                out_q.push((out_at, p.place.clone(), [0x90 | ch, note, v]));
            }
            held.push(Held { end: k + len.max(1), part, to: p.place.clone(), ch, note });
        }
        // keep the queue in time order (swing puts some events later than the next 16th's)
        q.make_contiguous().sort_by_key(|e| e.0);
        drop(q);
        k += 1;
        t_k += sixteenth;
    }
    // stopped: let go of everything
    let now = Instant::now();
    for (_, to, m) in out_q.drain(..) { if m[0] & 0xF0 == 0x80 { shared.send(&to, m); } }
    for h in held.drain(..) {
        if h.to == Place::Computer { shared.queue.lock().unwrap().push_back((now, Ev::Off(h.ch, h.note))); } else { shared.send(&h.to, [0x80 | h.ch, h.note, 0]); }
    }
    shared.at.store(usize::MAX, Ordering::Relaxed);
    shared.step.store(usize::MAX, Ordering::Relaxed);
    shared.running.store(false, Ordering::Relaxed);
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
            let song = Song { style: i, ..Band::new().song() };
            let hits: usize = (0..16).map(|s| drum_hits(&song, style(i), s).len()).sum();
            assert!(hits > 0, "{} is silent", STYLES[i]);
        }
    }
    #[test]
    fn channels() {
        let mut p = default_parts();
        assert_eq!(channel(CHORDS, &p[CHORDS], true), 15);      // the track picked on the FM-1, as before
        assert_eq!(channel(CHORDS, &p[CHORDS], false), 0);
        p[DRUMS].place = Place::Fm1; assert_eq!(channel(DRUMS, &p[DRUMS], true), 9);
        p[BASS] = Part { on: true, place: Place::Gear("x".into()), channel: 16 }; assert_eq!(channel(BASS, &p[BASS], true), 15);
        p[BASS].place = Place::Computer; assert_eq!(channel(BASS, &p[BASS], true), 1);
    }
    /// The real sequencer playing a pretend synth (a MIDI port made here): every part on its channel, a part moved
    /// while it plays, and not one note left on.
    #[cfg(unix)]
    #[test]
    fn plays_other_gear() {
        use midir::os::unix::VirtualInput;
        let name = format!("Pretend synth {}", std::process::id());
        let got: Arc<Mutex<Vec<(Instant, Vec<u8>)>>> = Arc::default();
        let g = got.clone();
        let Ok(input) = midir::MidiInput::new("Band test") else { return };
        let Ok(_port) = input.create_virtual(&name, move |_, m, _| g.lock().unwrap().push((Instant::now(), m.to_vec())), ()) else { eprintln!("no MIDI on this computer"); return };
        std::thread::sleep(Duration::from_millis(300));
        let mut b = Band::new();
        let mut song = b.song();
        let c = |root| Step { chord: Chord { root, tones: vec![0, 4, 7] }, beats: 2 };
        song.steps = vec![c(0), c(7)];
        song.bpm = 200;
        for p in &mut song.parts { *p = Part { on: true, place: Place::Gear(name.clone()), channel: 0 }; }
        song.parts[CHORDS].channel = 5;
        let mut l = Line::new(true); l.put(crate::line::Note { at: 0, len: 3, row: 0 }); l.put(crate::line::Note { at: 8, len: 8, row: 4 });
        song.bass_line = Some(l);
        song.melody.put(crate::line::Note { at: 4, len: 2, row: 7 });
        b.set_song(song.clone());
        b.look(None, &song.parts);
        assert!(b.outputs.contains(&name), "{:?}", b.outputs);
        b.start(true);
        assert!(b.error.is_none());                              // (no sounds to download when all of it is other gear's)
        std::thread::sleep(Duration::from_millis(1200 + 2400));  // the count-in, then two bars
        song.parts[CHORDS].channel = 7;                          // moved while it plays
        b.set_song(song);
        std::thread::sleep(Duration::from_millis(900));
        b.finish();
        std::thread::sleep(Duration::from_millis(100));
        let got = got.lock().unwrap().clone();
        let mut on = std::collections::HashMap::new();
        for (_, m) in &got { let e = on.entry((m[0] & 15, m[1])).or_insert(0); if m[0] & 0xF0 == 0x90 { *e += 1; assert!(*e == 1, "struck twice {m:?}"); } else { *e = 0; } }
        assert!(on.values().all(|&v| v == 0), "left on: {on:?}");
        let chans: std::collections::BTreeSet<u8> = got.iter().map(|(_, m)| (m[0] & 15) + 1).collect();
        assert_eq!(chans.into_iter().collect::<Vec<_>>(), [2, 3, 5, 7, 10]);
        let first = |ch: u8| got.iter().find(|(_, m)| m[0] == 0x90 | (ch - 1)).unwrap().clone();
        assert_eq!(first(10).1, [0x99, STICK, 110]);             // the count-in goes where the drums play
        assert_eq!(first(2).1[1], 36);                           // my bass: the root of C, then the fifth of G
        assert_eq!(got.iter().filter(|(_, m)| m[0] == 0x91).nth(1).unwrap().1[1], 38);
        assert_eq!(first(3).1[1], 72);
        let gap = first(2).0 - first(10).0;
        assert!((1150..1260).contains(&(gap.as_millis() as i32)), "the count-in took {gap:?}");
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
