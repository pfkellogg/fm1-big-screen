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
/// How much room each part starts with.
const ROOMS: [i64; 4] = [12, 0, 25, 30];
const CHANNEL: [u8; 4] = [9, 1, 0, 2];
/// The lowest root of a drawn bass line and melody (line.rs).
pub const LOW: [i32; 4] = [0, 28, 0, 55];
/// The melody's sounds on the computer (General MIDI).
pub const MELODY_SOUNDS: [(&str, u8); 6] = [("Electric piano", 4), ("Vibraphone", 11), ("Flute", 73), ("Sax", 65), ("Strings", 48), ("Synth", 80)];

/// Where a part plays. Gear: a MIDI output by its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place { Computer, Fm1, Gear(String), /** a sound file on this computer, by its path */ Sample(String) }
impl Place { fn inside(&self) -> bool { matches!(self, Place::Computer | Place::Sample(_)) } }

/// A part: on or off, where it plays, and its channel (1 to 16; 0 picks the usual one).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part { pub on: bool, pub place: Place, pub channel: u8, /** its sample played this many octaves up or down */ pub octave: i8, /** its sound on this computer; None: the usual */ pub program: Option<u8> }

pub fn default_parts() -> [Part; 4] {
    let p = |on, place| Part { on, place, channel: 0, octave: 0, program: None };
    [p(true, Place::Computer), p(true, Place::Computer), p(true, Place::Fm1), p(false, Place::Computer)]
}

/// The MIDI channel (0 to 15) a part goes out on. On the FM-1 with nothing picked: as the screen's keys do
/// (main.rs screen_key_msg), the drums on 10.
pub fn channel(part: usize, p: &Part, felucca: bool) -> u8 {
    match (&p.place, p.channel) {
        (Place::Computer | Place::Sample(_), _) => CHANNEL[part],
        (_, c @ 1..=16) => c - 1,
        (Place::Fm1, _) => if part == DRUMS { 9 } else if felucca { 15 } else { 0 },
        (Place::Gear(_), _) => CHANNEL[part],
    }
}

pub type Groove = [[u8; 64]; 6];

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
    /// plays like people: no two bars quite the same, small differences in timing and loudness, an ending
    pub people: bool,
    /// a drum fill in the last bar of every 4 or 8 (0: none)
    pub fills: u8,
    /// each chord goes to the nearest notes of the next
    pub smooth: bool,
    /// My groove: 16 steps a bar, one to four bars
    pub groove: Groove,
    pub groove_bars: u8,
    /// your own sounds for My groove's six drums
    pub kit: [Option<String>; 6],
    /// just played in, and heard as it was played: (part, drum note or 0, 16th of the song) not played again there
    pub quiet: Vec<(usize, u8, u64)>,
    /// a stick on each beat, and no other drums
    pub click: bool,
    /// milliseconds the FM-1's and other gear's notes go out later (+) or earlier (-) than the computer's
    pub fm1_delay: i64,
    /// Euclid: for each of GROOVE_ROWS, the hits spread evenly over 16 steps, and how far the pattern is turned
    pub euclid: [(u8, u8); 6],
}

/// A Euclidean rhythm (Toussaint): `hits` spread as evenly as they go over 16 steps, turned `rotate` steps.
/// The drum hits on 16th `s` (note, velocity) for the song's style: its pattern, My groove's grid or Euclid's circles.
fn drum_hits(song: &Song, st: &Style, kk: usize) -> Vec<(u8, u8)> {
    let mut out = vec![];
    let s = kk % 16;
    if song.style == 8 {
        let s = kk % (song.groove_bars.clamp(1, 4) as usize * 16);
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

enum Ev { On(u8, u8, u8), Off(u8, u8), Program(u8, u8), /** a sample: its part (the drums': 10 + the drum), the note, how loud */ Play(Arc<Sound>, usize, u8, u8), Stop(usize, u8) }

/// A sound file, ready to play: one channel, its rate, and the pitch it was heard at (Hz).
pub struct Sound { /** its picture */ pub shape: Vec<f32>, x: Vec<f32>, rate: f32, pub hz: f32, /** false: no clear pitch, taken as middle C */ pub tuned: bool }

/// A connected file: being read, ready, or why not.
#[derive(Clone)]
pub enum File { Reading, Ready(Arc<Sound>), Bad(String) }

const LONGEST: f32 = 30.0;      // seconds kept of a file

impl Sound {
    fn new(mut x: Vec<f32>, rate: f32) -> Result<Sound, String> {
        let top = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        if top < 1e-4 || !top.is_finite() || rate < 1000.0 { return Err("There's only silence in this file".into()); }
        // it starts with the sound itself, so it's on the beat
        let a = x.iter().position(|v| v.abs() > top * 0.02).unwrap_or(0).saturating_sub((rate * 0.002) as usize);
        x.drain(..a);
        x.truncate((rate * LONGEST) as usize);
        for v in &mut x { *v *= 0.9 / top; }
        // its pitch: the middle one of what's heard over its first two seconds, after the attack
        let mut heard: Vec<f32> = (0..24).filter_map(|i| { let a = (rate * (0.05 + i as f32 * 0.08)) as usize; x.get(a..a + 4096).and_then(|w| crate::pitch::detect(w, rate)) }).collect();
        heard.sort_by(|a, b| a.total_cmp(b));
        let hz = heard.get(heard.len() / 2).copied();
        Ok(Sound { shape: crate::mix::picture(&x, 40), x, rate, hz: hz.unwrap_or(261.63), tuned: hz.is_some() })
    }
    /// "C3", as the note rows call them (middle C is C4).
    pub fn note(&self) -> String {
        let n = (69.0 + 12.0 * (self.hz / 440.0).log2()).round() as i32;
        format!("{}{}", crate::chords::NOTE_NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
    }
}

/// A sample sounding.
struct Voice { s: Arc<Sound>, who: usize, note: u8, pos: f64, step: f64, gain: f32, /** let go: fades */ off: bool, fade: f32 }
impl Voice {
    fn new(s: Arc<Sound>, who: usize, note: u8, vel: u8, rate: f32) -> Voice {
        let up = if who >= 10 { 1.0 } else { 440.0 * 2f64.powf((note as f64 - 69.0) / 12.0) / s.hz as f64 };
        let gain = (vel as f32 / 127.0).powf(1.4) * if who == CHORDS { 0.38 } else { 0.7 };
        Voice { step: up * s.rate as f64 / rate as f64, s, who, note, pos: 0.0, gain, off: false, fade: 1.0 }
    }
    /// Adds itself; false when it's over.
    fn add(&mut self, l: &mut [f32], r: &mut [f32], rate: f32) -> bool {
        let down = 1.0 / (rate * 0.06);
        for (a, b) in l.iter_mut().zip(r) {
            let i = self.pos as usize;
            if i + 1 >= self.s.x.len() || self.fade <= 0.0 { return false; }
            let f = (self.pos - i as f64) as f32;
            let v = (self.s.x[i] + (self.s.x[i + 1] - self.s.x[i]) * f) * self.gain * self.fade;
            *a += v; *b += v;
            self.pos += self.step;
            if self.off { self.fade -= down; }
        }
        true
    }
}

/// The band's sound on this computer: a synth, samples, loudness, effect and room for each part.
struct Mixer { rate: f32, synths: Vec<Option<rustysynth::Synthesizer>>, voices: [Vec<Voice>; 4], fx: [crate::mix::Fx; 4], room: crate::mix::Room, l: Vec<f32>, r: Vec<f32>, send: Vec<f32> }
impl Mixer {
    fn new(font: Option<&Arc<rustysynth::SoundFont>>, rate: u32) -> Option<Mixer> {
        let mut settings = rustysynth::SynthesizerSettings::new(rate as i32);
        settings.maximum_polyphony = 48;
        settings.enable_reverb_and_chorus = false;      // (the room is ours)
        let mut synths = vec![];
        for ch in CHANNEL {
            synths.push(match font { Some(f) => { let mut s = rustysynth::Synthesizer::new(f, &settings).ok()?; s.process_midi_message(ch as i32, 0xB0, 7, 127); Some(s) } None => None });
        }
        let r = rate as f32;
        Some(Mixer { rate: r, synths, voices: Default::default(), fx: std::array::from_fn(|i| crate::mix::Fx::new(i, r)), room: crate::mix::Room::new(r), l: vec![], r: vec![], send: vec![] })
    }
    fn event(&mut self, e: Ev) {
        let part = |ch: u8| CHANNEL.iter().position(|c| *c == ch).unwrap_or(0);
        match e {
            Ev::Play(s, who, n, v) => {
                // one at a time in a bass, a melody or a drum; a closed hat stops the open one
                let all = &mut self.voices[if who >= 10 { DRUMS } else { who }];
                for o in all.iter_mut() { if o.who == who && (who != CHORDS || o.note == n) || who == 13 && o.who == 14 { o.off = true; } }
                if all.len() >= 24 { all.remove(0); }
                all.push(Voice::new(s, who, n, v, self.rate));
            }
            Ev::Stop(who, n) => for o in &mut self.voices[if who >= 10 { DRUMS } else { who }] { if o.who == who && o.note == n { o.off = true; } },
            Ev::On(ch, n, v) => if let Some(s) = &mut self.synths[part(ch)] { s.note_on(ch as i32, n as i32, v as i32) },
            Ev::Off(ch, n) => if let Some(s) = &mut self.synths[part(ch)] { s.note_off(ch as i32, n as i32) },
            Ev::Program(ch, p) => if let Some(s) = &mut self.synths[part(ch)] { s.process_midi_message(ch as i32, 0xC0, p as i32, 0) },
        }
    }
    fn render(&mut self, l: &mut [f32], r: &mut [f32], shared: &Shared) {
        let n = l.len();
        for v in [&mut self.l, &mut self.r, &mut self.send] { if v.len() < n { v.resize(n, 0.0); } }
        l.fill(0.0); r.fill(0.0); self.send[..n].fill(0.0);
        let bpm = shared.bpm.load(Ordering::Relaxed) as f32;
        for p in 0..4 {
            let (bl, br) = (&mut self.l[..n], &mut self.r[..n]);
            match &mut self.synths[p] { Some(s) => s.render(bl, br), None => { bl.fill(0.0); br.fill(0.0); } }
            for x in bl.iter_mut().chain(br.iter_mut()) { *x *= 3.0; }
            let rate = self.rate;
            self.voices[p].retain_mut(|v| v.add(bl, br, rate));
            let gain = (shared.volumes[p].load(Ordering::Relaxed) as f32 / 127.0).powi(2);
            self.fx[p].run(bl, br, rate, bpm, shared.effects[p].load(Ordering::Relaxed) as f32 / 100.0, gain);
            let send = (shared.room[p].load(Ordering::Relaxed) as f32 / 100.0).powf(1.5) * 0.5;
            for i in 0..n { l[i] += bl[i]; r[i] += br[i]; self.send[i] += (bl[i] + br[i]) * send; }
        }
        self.room.add(&self.send[..n], l, r);
    }
}

/// The sound each part uses on this computer's synth.
fn programs_of(song: &Song) -> [u8; 4] {
    let usual = [0, style(song.style).bass_program, 0, song.melody_sound];
    std::array::from_fn(|i| song.parts[i].program.unwrap_or(usual[i]))
}

/// My groove's row for a drum note, for your own sounds (toms, crash and the Latin drums stay the synth's).
fn drum_row(note: u8) -> Option<usize> {
    Some(match note { KICK | 35 => 0, SNARE | STICK | 40 => 1, CLAP => 2, HAT | PEDAL | SHAKER => 3, OPEN => 4, RIDE | 59 | 53 => 5, _ => return None })
}
/// The row for a drum played on the keys: a drum pad's or the FM-1's drum track's own note (channel 10), else by the
/// white keys: C kick, D snare, E clap, F hat, G open hat, A ride.
pub fn drum_key(note: u8, channel: u8) -> Option<usize> {
    if channel == 9 { return drum_row(note).or(match note { 41 | 43 | 45 | 47 | 48 | 50 => Some(1), 49 | 57 | 55 => Some(5), _ => None }); }
    match note % 12 { 0 => Some(0), 2 => Some(1), 4 => Some(2), 5 => Some(3), 7 => Some(4), 9 => Some(5), _ => None }
}

struct Shared {
    song: Mutex<Song>,
    queue: Mutex<VecDeque<(Instant, Ev)>>,
    fm1: Mutex<Option<(Arc<Mutex<crate::wifi::Out>>, bool)>>,
    playing: AtomicBool,
    /// the progression step sounding now (for the panel), usize::MAX when stopped
    at: AtomicUsize,
    volumes: [AtomicI64; 4],
    /// the Effects and Room sliders, 0..=100
    effects: [AtomicI64; 4],
    room: [AtomicI64; 4],
    bpm: AtomicI64,
    /// the 16th sounding now, from the song's start (for the grids), usize::MAX when stopped
    step: AtomicUsize,
    /// Stop was pressed: the band plays to the end of the bar, one last chord, and stops by itself
    ending: AtomicBool,
    /// the sequencer's thread hasn't finished letting go of its notes
    running: AtomicBool,
    /// the computer's synth is open (else nothing is queued for it)
    synth: AtomicBool,
    /// the sound files connected, by path
    files: Mutex<HashMap<String, File>>,
    /// where the song was: the time of a 16th, which one (the count-in's are below 0), how long it is, and swing
    clock: Mutex<Option<(Instant, i64, Duration, bool)>>,
    /// notes sent to the FM-1 lately: one it sends back isn't somebody playing
    sent: Mutex<VecDeque<(Instant, u8)>>,
    /// other gear, open, by name
    gear: Mutex<HashMap<String, MidiOutputConnection>>,
}

impl Shared {
    fn felucca(&self) -> bool { self.fm1.lock().unwrap().as_ref().is_some_and(|f| f.1) }
    fn send(&self, to: &Place, m: [u8; 3]) {
        match to {
            Place::Fm1 => if let Some((o, _)) = self.fm1.lock().unwrap().clone() {
                { let mut s = self.sent.lock().unwrap(); s.push_back((Instant::now(), m[1])); if s.len() > 64 { s.pop_front(); } }
                let _ = o.lock().unwrap().send(&m);
            },
            Place::Gear(n) => if let Some(o) = self.gear.lock().unwrap().get_mut(n) { let _ = o.send(&m); },
            Place::Computer | Place::Sample(_) => {}
        }
    }
    fn sound(&self, path: &str) -> Option<Arc<Sound>> { match self.files.lock().unwrap().get(path) { Some(File::Ready(s)) => Some(s.clone()), _ => None } }
    /// What plays a note inside this computer: a sample (and who its voice is), or nothing: the synth does.
    fn sample(&self, song: &Song, part: usize, note: u8) -> Option<(Arc<Sound>, usize, u8)> {
        if part == DRUMS { let row = drum_row(note)?; return Some((self.sound(song.kit[row].as_deref()?)?, 10 + row, note)); }
        let p = &song.parts[part];
        let Place::Sample(f) = &p.place else { return None };
        Some((self.sound(f)?, part, (note as i32 + p.octave as i32 * 12).clamp(0, 127) as u8))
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
    /// the synth has its sounds (not needed when only samples play)
    font: bool,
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
        let song = Song { steps: vec![], bpm: 90, inversion: 0, octave: 0, style: 0, parts: default_parts(), bass_line: None, melody: Line::new(false), melody_sound: 4, key: Key { root: 0, mode: 0 }, people: true, fills: 4, smooth: true, groove: default_groove(), groove_bars: 1, kit: Default::default(), quiet: vec![], click: false, fm1_delay: 0, euclid: default_euclid() };
        let shared = Arc::new(Shared {
            song: Mutex::new(song), queue: Mutex::new(VecDeque::new()), fm1: Mutex::new(None), playing: AtomicBool::new(false),
            at: AtomicUsize::new(usize::MAX), volumes: [AtomicI64::new(100), AtomicI64::new(100), AtomicI64::new(90), AtomicI64::new(100)],
            effects: [0; 4].map(AtomicI64::new), room: ROOMS.map(AtomicI64::new), bpm: AtomicI64::new(90),
            step: AtomicUsize::new(usize::MAX), ending: AtomicBool::new(false), running: AtomicBool::new(false), synth: AtomicBool::new(false), files: Mutex::new(HashMap::new()), clock: Mutex::new(None), sent: Mutex::new(VecDeque::new()), gear: Mutex::new(HashMap::new()),
        });
        Band { shared, _stream: None, error: None, outputs: vec![], font: false, scanner: None, looked: None }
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

    /// A note heard at once, where its part plays: a drawn one, or one played in.
    pub fn sound(&mut self, song: &Song, part: usize, note: u8, vel: u8) {
        let p = &song.parts[part];
        if p.place.inside() { self.notes(song, part, &[(0, note, 260)], vel); } else {
            let ch = channel(part, p, self.shared.felucca());
            let (shared, place) = (self.shared.clone(), p.place.clone());
            std::thread::spawn(move || { shared.send(&place, [0x90 | ch, note, vel]); std::thread::sleep(Duration::from_millis(260)); shared.send(&place, [0x80 | ch, note, 0]); });
        }
    }
    /// A few notes heard on this computer: (when in ms, note, how long in ms).
    pub fn phrase(&mut self, song: &Song, part: usize, notes: &[(u64, u8, u64)]) { self.notes(song, part, notes, 100); }
    fn notes(&mut self, song: &Song, part: usize, notes: &[(u64, u8, u64)], vel: u8) {
        let p = &song.parts[part];
        let ch = channel(part, p, self.shared.felucca());
        if !self.open(matches!(p.place, Place::Computer) && !(part == DRUMS && song.kit.iter().any(|k| k.is_some()))) { return; }
        let now = Instant::now();
        let mut q = self.shared.queue.lock().unwrap();
        q.push_back((now, Ev::Program(ch, programs_of(song)[part])));
        for (at, note, len) in notes {
            let (on, off) = (now + Duration::from_millis(*at), now + Duration::from_millis(at + len));
            if let Some((s, who, n)) = self.shared.sample(song, part, *note) {
                q.push_back((on, Ev::Play(s, who, n, vel)));
                if part != DRUMS { q.push_back((off, Ev::Stop(who, n))); }
            } else {
                q.push_back((on, Ev::On(ch, *note, vel)));
                if part != DRUMS { q.push_back((off, Ev::Off(ch, *note))); }
            }
        }
        q.make_contiguous().sort_by_key(|e| e.0);
    }

    /// Reads the sound files a song uses that aren't read yet, each on a thread of its own.
    pub fn read(&self, paths: &[String]) {
        for p in paths {
            let mut f = self.shared.files.lock().unwrap();
            if f.contains_key(p) { continue; }
            f.insert(p.clone(), File::Reading);
            let (shared, p) = (self.shared.clone(), p.clone());
            std::thread::spawn(move || {
                let got = crate::analyze::mono(std::path::Path::new(&p)).and_then(|(x, rate)| Sound::new(x, rate as f32));
                let f = match got { Ok(s) => File::Ready(Arc::new(s)), Err(e) => File::Bad(e) };
                shared.files.lock().unwrap().insert(p, f);
            });
        }
    }
    pub fn file(&self, path: &str) -> Option<File> { self.shared.files.lock().unwrap().get(path).cloned() }
    /// Lets go of the files read that aren't among these.
    pub fn only(&self, paths: &[String]) { self.shared.files.lock().unwrap().retain(|p, f| matches!(f, File::Reading) || paths.contains(p)); }
    /// Read again the next time it's asked for (the file picked once more, perhaps changed).
    pub fn forget(&self, path: &str) { self.shared.files.lock().unwrap().remove(path); }

    /// Which 16th of the song a key was played on, to the nearest (swing and the FM-1's timing allowed for), and how
    /// long a 16th is. None: not playing, or still in the count-in.
    pub fn when(&self, at: Instant) -> Option<(u64, Duration)> {
        let (t, k, len, swing) = (*self.shared.clock.lock().unwrap())?;
        let late = self.shared.song.lock().unwrap().fm1_delay.max(0) as f64 / 1000.0;
        let d = if at >= t { (at - t).as_secs_f64() } else { -(t - at).as_secs_f64() } - late;
        nearest_step(k as f64 + d / len.as_secs_f64(), swing).map(|s| (s, len))
    }
    /// A note the FM-1 sends back, not one played on its keys.
    pub fn echo(&self, note: u8, at: Instant) -> bool { self.shared.sent.lock().unwrap().iter().any(|(t, n)| *n == note && at >= *t && at - *t < Duration::from_millis(40)) }

    /// 0..=127 for drums, base, chords, melody
    pub fn volume(&self, i: usize) -> i64 { self.shared.volumes[i].load(Ordering::Relaxed) }
    pub fn set_volume(&self, i: usize, v: i64) { self.shared.volumes[i].store(v.clamp(0, 127), Ordering::Relaxed); }
    /// The Effects and Room sliders, 0..=100
    pub fn effect(&self, i: usize) -> i64 { self.shared.effects[i].load(Ordering::Relaxed) }
    pub fn set_effect(&self, i: usize, v: i64) { self.shared.effects[i].store(v.clamp(0, 100), Ordering::Relaxed); }
    pub fn room(&self, i: usize) -> i64 { self.shared.room[i].load(Ordering::Relaxed) }
    pub fn set_room(&self, i: usize, v: i64) { self.shared.room[i].store(v.clamp(0, 100), Ordering::Relaxed); }

    /// The synth and the audio output, the first time the band plays (the SoundFont read: ~1 s).
    /// `synth`: with the General MIDI synth, not only for samples.
    fn open(&mut self, synth: bool) -> bool {
        if self._stream.is_some() && (self.font || !synth) { return true; }
        let font = crate::rich::font();
        if font.is_none() && synth { self.error = Some("The band's own sounds need the Rich sounds (GeneralUser GS): Sound menu > Rich > Download. Or connect your own.".into()); return false; }
        self._stream = None;
        self.font = font.is_some();
        let Some(device) = crate::mellotron::output() else { self.error = Some("No sound output found".into()); return false };
        let Ok(config) = device.default_output_config() else { self.error = Some("The sound output can't be opened".into()); return false };
        let rate = config.sample_rate().0;
        let channels = config.channels() as usize;
        let Some(mut mixer) = Mixer::new(font.as_ref(), rate) else { self.error = Some("The synth didn't start".into()); return false };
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
                if upto > done {
                    mixer.render(&mut l[done..upto], &mut r[done..upto], &shared);
                    done = upto;
                }
                match next { Some((_, e)) => mixer.event(e), None => break }
            }
            for (i, f) in out.chunks_mut(channels).enumerate() {
                let (a, b) = (crate::mix::soft(l[i]), crate::mix::soft(r[i]));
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

    /// What the song needs of this computer: nothing, its samples, or its synth too.
    fn wants(&self) -> (bool, bool) {
        let s = self.shared.song.lock().unwrap();
        let on = |i: usize, p: &Part| p.on || i == DRUMS && s.click;
        // (with a drum sound of your own, the drums can play without the synth)
        (s.parts.iter().enumerate().any(|(i, p)| on(i, p) && p.place.inside()), s.parts.iter().enumerate().any(|(i, p)| on(i, p) && p.place == Place::Computer && !(i == DRUMS && s.kit.iter().any(|k| k.is_some()))))
    }

    /// Every frame while it plays: a part moved to the computer opens its sound.
    pub fn keep(&mut self) {
        let (any, synth) = self.wants();
        if self.playing() && any && (self._stream.is_none() || synth && !self.font) && self.error.is_none() { self.open(synth); }
    }

    pub fn start(&mut self, count_in: bool) {
        if self.playing() { return; }
        self.finish();          // (the last one's thread, still letting go)
        self.error = None;
        let (any, synth) = self.wants();
        if any && !self.open(synth) { return; }
        self.shared.ending.store(false, Ordering::Relaxed);
        self.shared.playing.store(true, Ordering::Relaxed);
        self.shared.running.store(true, Ordering::Relaxed);
        let shared = self.shared.clone();
        std::thread::spawn(move || sequencer(shared, count_in));
    }

    /// A real ending, when it plays like people: a second call stops at once.
    pub fn end(&self) {
        if !self.shared.song.lock().unwrap().people || self.shared.ending.swap(true, Ordering::Relaxed) { self.stop(); }
    }
    pub fn ending(&self) -> bool { self.playing() && self.shared.ending.load(Ordering::Relaxed) }
    pub fn stop(&self) { self.shared.playing.store(false, Ordering::Relaxed); }
}

pub fn default_groove() -> Groove {
    // (the same in all four bars)
    let row = |s: &str| { let mut a = [0u8; 64]; for (i, x) in a.iter_mut().enumerate() { *x = vel(s.as_bytes()[i % 16] as char); } a };
    [row("x.....x...x....."), row("....X.......X..."), row("................"), row("x.x.x.x.x.x.x.x."), row("..............x."), row("................")]
}

fn vel(c: char) -> u8 { match c { 'X' => 118, 'x' => 96, 'o' => 52, _ => 0 } }

/// The 16th nearest to a place in the song (a swung one is later than it's written); before the first: the first, if
/// it's near.
fn nearest_step(pos: f64, swing: bool) -> Option<u64> {
    let at = |k: i64| k as f64 + if swing && k.rem_euclid(4) == 2 { 0.66 } else { 0.0 };
    let near = pos.round() as i64;
    let k = (near - 1..=near + 1).min_by(|a, b| (at(*a) - pos).abs().total_cmp(&(at(*b) - pos).abs()))?;
    (pos > -0.75).then_some(k.max(0) as u64)
}

/// What starts on a 16th: the part, the note, how loud, how long (16ths), and how late (microseconds).
#[derive(Clone, PartialEq, Debug)]
struct Hit { part: usize, note: u8, vel: u8, len: u64, late: u64 }

/// Chance, the same for the same place in the same song: 0 up to (not with) 1.
fn chance(seed: u64, k: u64, what: u64) -> f64 {
    let mut z = seed.wrapping_add(k.wrapping_mul(0x9E3779B97F4A7C15)).wrapping_add(what.wrapping_mul(0xD1B54A32D192ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

const CRASH: u8 = 49;
const TOM_HI: u8 = 48;
const TOM_MID: u8 = 45;
const TOM_LO: u8 = 41;
const TIMBALE_HI: u8 = 65;
const TIMBALE_LO: u8 = 66;
/// Drum fills over the last two beats: s a soft snare, S a loud one, h m l the toms high to low, t T the timbales.
const FILLS_BIG: [&str; 6] = ["S.SSh.ml", "SSSShhll", "..SSmmll", "S..S..Sl", "shSmshSl", "....SSSS"];
const FILLS_LIGHT: [&str; 4] = ["......ss", "....s.ss", "..s..s.S", "....h.ml"];
const FILLS_LATIN: [&str; 4] = ["t.tt.tT.", "....ttTT", "t..t..TT", "..tt.tTt"];

/// The drums on 16th `kk` of the song: the style's pattern, a little different from bar to bar (your own groove stays
/// as you drew it), and the fills.
fn drummer(song: &Song, st: &Style, kk: u64, seed: u64, ending: bool) -> Vec<(u8, u8)> {
    let (s, bar) = ((kk % 16) as usize, kk / 16);
    let mut out = drum_hits(song, st, kk as usize);
    let big = matches!(song.style, 0..=2 | 8 | 9);
    let latin = matches!(song.style, 5 | 6);
    let every = song.fills as u64;
    let fill = ending || (every > 0 && bar % every == every - 1);
    if song.people && song.style < 8 && !(fill && s >= 8) {
        let c = |what| chance(seed, kk, what);
        if s % 4 != 0 { out.retain(|&(n, v)| v >= 110 || !matches!(n, HAT | SHAKER | SNARE) || c(n as u64) > 0.05); }      // one left out
        if big && s % 2 == 1 && !out.iter().any(|h| h.0 == SNARE) && c(1) < 0.10 { out.push((SNARE, 34)); }                // a ghost note
        if big && matches!(s, 7 | 10) && bar % 2 == 1 && !out.iter().any(|h| h.0 == KICK) && c(2) < 0.35 { out.push((KICK, 84)); }
        if big && s == 14 && bar % 2 == 1 && c(3) < 0.3 { for h in &mut out { if h.0 == HAT { h.0 = OPEN; } } }
    }
    if fill && s >= 8 {
        let set: &[&str] = if latin { &FILLS_LATIN } else if big { &FILLS_BIG } else { &FILLS_LIGHT };
        let f = set[(chance(seed, bar, 4) * set.len() as f64) as usize].as_bytes()[s - 8];
        out.retain(|h| !matches!(h.0, SNARE | CLAP | HAT | OPEN | STICK));
        let (note, v) = match f { b's' => (SNARE, 62), b'S' => (SNARE, 108), b'h' => (TOM_HI, 100), b'm' => (TOM_MID, 102), b'l' => (TOM_LO, 108), b't' => (TIMBALE_HI, 92), b'T' => (TIMBALE_LO, 104), _ => (0, 0) };
        if v > 0 { out.push((note, v - if big || latin { 0 } else { v / 6 } + s as u8 - 8)); }        // (growing towards the next bar)
    }
    if s == 0 && bar > 0 && every > 0 && bar % every == 0 { out.push((CRASH, if big { 100 } else { 58 })); }
    out
}

/// The voicing of `chord` nearest to the last one: each finger moves as little as it can. `middle`: where the hand
/// stays, so it never wanders off.
fn nearest(last: &[u8], chord: &Chord, middle: f64) -> Vec<u8> {
    let away = |n: u8, of: &[u8]| of.iter().map(|&m| (n as i32 - m as i32).abs()).min().unwrap_or(0) as f64;
    let mut best: Option<(f64, Vec<u8>)> = None;
    for inversion in 0..chord.tones.len().max(1) {
        for octave in -2i8..=2 {
            let mut v = chord.voicing(inversion, octave, false);
            if v.is_empty() { continue; }
            v.sort();
            let mid = v.iter().map(|&n| n as f64).sum::<f64>() / v.len() as f64;
            let cost = v.iter().map(|&n| away(n, last)).sum::<f64>() + last.iter().map(|&n| away(n, &v)).sum::<f64>() + (mid - middle).powi(2) * 0.06;
            if best.as_ref().is_none_or(|b| cost < b.0 - 1e-9) { best = Some((cost, v)); }
        }
    }
    best.map(|b| b.1).unwrap_or_default()
}

/// The hand of the chord player: the step it's on, and its notes.
#[derive(Default)]
struct Hand { on: Option<usize>, notes: Vec<u8> }
impl Hand {
    fn to(&mut self, song: &Song, idx: usize, chord: &Chord) -> &[u8] {
        let plain = chord.voicing(song.inversion, song.octave, false);
        if !song.smooth { self.notes = plain; self.on = None; return &self.notes; }
        if self.on != Some(idx) {
            // (the first chord as you set it: its inversion and octave; the hand stays about there)
            let first = song.steps.first().map(|s| s.chord.voicing(song.inversion, song.octave, false)).unwrap_or_default();
            let middle = first.iter().map(|&n| n as f64).sum::<f64>() / first.len().max(1) as f64;
            self.notes = if self.notes.is_empty() { plain } else { nearest(&self.notes, chord, middle) };
            self.on = Some(idx);
        }
        &self.notes
    }
}

fn moved(n: u8, by: i8) -> u8 { (n as i32 + by as i32).clamp(0, 127) as u8 }

/// The chord on 16th `kk`, for a line played in (the home key's first chord when there's no progression).
pub fn chord_on(steps: &[Step], key: &Key, kk: u64) -> Chord { chord_at(steps, kk).map_or_else(|| key.stacked(0, 3), |h| h.1.clone()) }

/// Everything that starts on 16th `kk` of the song.
fn play(song: &Song, kk: u64, seed: u64, hand: &mut Hand, ending: bool) -> Vec<Hit> {
    let st = style(song.style);
    let s = (kk % 16) as u8;
    let mut hits: Vec<Hit> = vec![];
    let hit = |part, note, vel, len| Hit { part, note, vel, len, late: 0 };
    let here = chord_at(&song.steps, kk);
    // (with no progression, a line of your own plays over the home key's first chord)
    let home = song.key.stacked(0, 3);
    if song.click { if s % 4 == 0 { hits.push(hit(DRUMS, STICK, if s == 0 { 100 } else { 70 }, 1)); } }
    else { for (note, v) in drummer(song, st, kk, seed, ending) { hits.push(hit(DRUMS, note, v, 1)); } }
    let chord = here.map_or(&home, |h| h.1);
    if let Some(l) = &song.bass_line {
        if let Some(n) = l.starts(kk) { hits.push(hit(BASS, moved(pitch(n.row, l, &song.key, chord, LOW[BASS]), n.off), if n.vel > 0 { n.vel } else if n.at % 16 == 0 { 104 } else { 92 }, n.len as u64)); }
    } else if let Some((_, chord, next, _)) = here {
        for &(bs, len, tone) in st.bass {
            if bs != s { continue; }
            // now and then the octave above, off the beat
            let up = song.people && tone == 'R' && bs % 4 != 0 && chance(seed, kk, 5) < 0.18;
            hits.push(hit(BASS, bass_note(chord, next, if up { '8' } else { tone }), if bs == 0 { 104 } else { 90 }, len as u64));
        }
    }
    if let Some(n) = song.melody.starts(kk) { hits.push(hit(MELODY, moved(pitch(n.row, &song.melody, &song.key, chord, LOW[MELODY]), n.off), if n.vel > 0 { n.vel } else if n.at % 4 == 0 { 100 } else { 88 }, n.len as u64)); }
    if let Some((idx, chord, _, change)) = here {
        let c = st.comp.iter().find(|c| c.0 == s).map(|c| c.1).or(if change && st.held { Some(8) } else { None });
        let rest = song.people && !change && s != 0 && st.comp.len() > 2 && chance(seed, kk, 6) < 0.12;       // a hit left out
        if let (Some(len), false) = (c, rest) {
            // a chord's notes never outlast the chord
            let mut k = kk % (sixteenths(&song.steps) as u64).max(1);
            let mut left = 0u64;
            for st2 in &song.steps { let l = st2.beats as u64 * 4; if k < l { left = l - k; break; } k -= l; }
            for &n in hand.to(song, idx, chord) { hits.push(hit(CHORDS, n, 92, (len as u64).min(left.max(1)))); }
        }
    }
    if !song.quiet.is_empty() { hits.retain(|h| !song.quiet.contains(&(h.part, if h.part == DRUMS { h.note } else { 0 }, kk))); }
    if song.people { hands(&mut hits, kk, seed); }
    hits
}

/// Real hands: a little louder or softer, a few milliseconds late (never early, so a note's end stays before the next
/// one's start), a chord's notes one just after the other.
fn hands(hits: &mut [Hit], kk: u64, seed: u64) {
    let mut finger = 0u64;
    let chord = chance(seed, kk, 7);
    for (i, h) in hits.iter_mut().enumerate() {
        let (a, b) = (chance(seed, kk, 20 + i as u64), chance(seed, kk, 60 + i as u64));
        let wide = match h.part { CHORDS => { finger += 1; h.late = (chord * 5000.0) as u64 + (finger - 1) * 3500; 8.0 } DRUMS if h.note == KICK => { h.late = (b * 4000.0) as u64; 8.0 } DRUMS => { h.late = (b * 8000.0) as u64; 14.0 } _ => { h.late = 2000 + (b * 7000.0) as u64; 10.0 } };
        h.vel = (h.vel as f64 + (a - 0.5) * 2.0 * wide).round().clamp(18.0, 127.0) as u8;
    }
}

/// The ending: the home chord (the progression's own, if it has one) held, with the bass's root, the kick and a crash.
fn last_hits(song: &Song, hand: &mut Hand, seed: u64) -> Vec<Hit> {
    let hit = |part, note, vel, len| Hit { part, note, vel, len, late: 0 };
    let soft = !matches!(song.style, 0..=2 | 8 | 9);
    let mut out = vec![hit(DRUMS, CRASH, if soft { 66 } else { 108 }, 1), hit(DRUMS, KICK, if soft { 76 } else { 110 }, 1)];
    let home = song.key.stacked(0, 3);
    let c = song.steps.iter().find(|s| s.chord.root == song.key.root).or(song.steps.first()).map(|s| s.chord.clone());
    if c.is_some() || song.bass_line.is_some() { let c = c.as_ref().unwrap_or(&home); out.push(hit(BASS, bass_note(c, c, 'R'), 104, 14)); }
    if let Some(c) = &c { for &n in hand.to(song, usize::MAX, c) { out.push(hit(CHORDS, n, 96, 14)); } }
    hands(&mut out, 0, seed);
    out
}

/// A note sounding: the 16th it ends, its part, where it went and on which channel (its end goes the same way, also
/// when the part has been moved since).
struct Held { end: u64, part: usize, to: Place, ch: u8, note: u8 }

fn sequencer(shared: Arc<Shared>, count_in: bool) {
    let ahead = Duration::from_millis(60);
    let start = Instant::now() + Duration::from_millis(120);
    let mut out_q: Vec<(Instant, Place, [u8; 3])> = Vec::new();     // the FM-1's and other gear's, sent when due
    let mut held: Vec<Held> = Vec::new();
    let mut programs = None;
    let mut hand = Hand::default();
    let mut over: Option<u64> = None;       // the ending's last chord is sounding: the 16th it's over
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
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
        shared.bpm.store(song.bpm as i64, Ordering::Relaxed);
        let st = style(song.style);
        let s = (k % 16) as u8;             // (the count-in is a whole bar: the song's 16ths fall the same)
        let swing_off = if st.swing && s % 4 == 2 { sixteenth.mul_f64(0.66) } else { Duration::ZERO };
        let at = t_k + swing_off;
        let out_at = if song.fm1_delay >= 0 { at + Duration::from_millis(song.fm1_delay as u64) } else { at.checked_sub(Duration::from_millis((-song.fm1_delay) as u64)).unwrap_or(at) };
        let synth = shared.synth.load(Ordering::Relaxed);
        let mut q = shared.queue.lock().unwrap();
        let end = |q: &mut VecDeque<(Instant, Ev)>, out_q: &mut Vec<(Instant, Place, [u8; 3])>, h: &Held| {
            if let Place::Sample(_) = h.to { if synth { q.push_back((at, Ev::Stop(h.ch as usize, h.note))); } } else if h.to == Place::Computer { if synth { q.push_back((at, Ev::Off(h.ch, h.note))); } } else { out_q.push((out_at, h.to.clone(), [0x80 | h.ch, h.note, 0])); }
        };
        // notes ending now
        held.retain(|h| if h.end <= k { end(&mut q, &mut out_q, h); false } else { true });
        *shared.clock.lock().unwrap() = Some((t_k, k as i64 - lead as i64, sixteenth, st.swing));
        let ending = shared.ending.load(Ordering::Relaxed);
        if over.is_some_and(|o| k >= o) || (ending && k < lead) { shared.playing.store(false, Ordering::Relaxed); }
        let hits = if k < lead {
            if k % 4 == 0 { vec![Hit { part: DRUMS, note: STICK, vel: if k == 0 { 110 } else { 80 }, len: 1, late: 0 }] } else { vec![] }
        } else if over.is_some() {
            vec![]
        } else {
            let kk = k - lead;
            shared.step.store(kk as usize, Ordering::Relaxed);
            if let Some((idx, ..)) = chord_at(&song.steps, kk) { shared.at.store(idx, Ordering::Relaxed); }
            if ending && s == 0 { over = Some(k + 16); last_hits(&song, &mut hand, seed) } else { play(&song, kk, seed, &mut hand, ending) }
        };
        // the computer's sounds
        let want = programs_of(&song);
        if synth && programs != Some(want) {
            programs = Some(want);
            for i in 0..4 { q.push_back((at, Ev::Program(CHANNEL[i], want[i]))); }
        }
        // a chord or a melody note: what's still sounding of its part stops first
        for part in [CHORDS, MELODY] {
            if hits.iter().any(|h| h.part == part) { held.retain(|h| if h.part == part { end(&mut q, &mut out_q, h); false } else { true }); }
        }
        for Hit { part, note, vel: v, len, late } in hits {
            let late = Duration::from_micros(late);
            let p = &song.parts[part];
            if !p.on && !(song.click && part == DRUMS) { continue; }
            let ch = channel(part, p, felucca);
            if p.place.inside() {
                if !synth { continue; }
                if let Some((snd, who, n)) = shared.sample(&song, part, note) {
                    q.push_back((at + late, Ev::Play(snd, who, n, v)));
                    if part != DRUMS { held.push(Held { end: k + len.max(1), part, to: Place::Sample(String::new()), ch: who as u8, note: n }); }
                    continue;
                }
                q.push_back((at + late, Ev::On(ch, note, if part == CHORDS { (v as u32 * 84 / 92) as u8 } else { v })));
                if part == DRUMS { continue; }                  // (the synth's drums ring by themselves)
            } else {
                // the same note still held there (two parts on one channel, or a drum again): ended first
                held.retain(|h| if h.to == p.place && h.ch == ch && h.note == note { end(&mut q, &mut out_q, h); false } else { true });
                out_q.push((out_at + late, p.place.clone(), [0x90 | ch, note, v]));
            }
            held.push(Held { end: k + len.max(1), part, to: if p.place.inside() { Place::Computer } else { p.place.clone() }, ch, note });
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
        if let Place::Sample(_) = h.to { shared.queue.lock().unwrap().push_back((now, Ev::Stop(h.ch as usize, h.note))); } else if h.to == Place::Computer { shared.queue.lock().unwrap().push_back((now, Ev::Off(h.ch, h.note))); } else { shared.send(&h.to, [0x80 | h.ch, h.note, 0]); }
    }
    shared.at.store(usize::MAX, Ordering::Relaxed);
    shared.step.store(usize::MAX, Ordering::Relaxed);
    *shared.clock.lock().unwrap() = None;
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
    fn song4(style: usize) -> Song {
        let c = |root, minor| Step { chord: Chord { root, tones: if minor { vec![0, 3, 7] } else { vec![0, 4, 7] } }, beats: 4 };
        Song { style, steps: vec![c(0, false), c(7, false), c(9, true), c(5, false)], ..Band::new().song() }
    }
    fn bars(song: &Song, n: u64, seed: u64) -> Vec<Vec<Hit>> { let mut h = Hand::default(); (0..n * 16).map(|k| play(song, k, seed, &mut h, false)).collect() }
    #[test]
    fn like_people() {
        for style in 0..STYLES.len() {
            let song = song4(style);
            let a = bars(&song, 16, 7);
            assert_eq!(a, bars(&song, 16, 7));
            let bar = |b: usize| a[b * 16..b * 16 + 16].iter().flatten().map(|h| (h.part, h.note, h.vel)).collect::<Vec<_>>();
            assert!((1..16).all(|b| bar(b) != bar(b - 1)), "{}: two bars the same", STYLES[style]);
            assert!(a.iter().flatten().all(|h| h.vel > 0 && h.late <= 20000), "{}", STYLES[style]);
            // the crash after every fill, and only there; toms and timbales only in the fills
            for (k, hits) in a.iter().enumerate() {
                assert_eq!(hits.iter().any(|h| h.part == DRUMS && h.note == CRASH), k > 0 && k % 64 == 0, "{} {k}", STYLES[style]);
                if hits.iter().any(|h| h.part == DRUMS && matches!(h.note, TOM_HI | TOM_MID | TOM_LO | TIMBALE_HI | TIMBALE_LO)) { assert!(k % 64 >= 56, "{} {k}", STYLES[style]); }
            }
            // switched off: every bar as it's written
            let off = Song { people: false, fills: 0, smooth: false, ..song.clone() };
            let b = bars(&off, 8, 7);
            assert_eq!(b[..64], b[64..]);
            for (k, hits) in b.iter().enumerate() { assert_eq!(hits.iter().filter(|h| h.part == DRUMS).map(|h| (h.note, h.vel)).collect::<Vec<_>>(), drum_hits(&off, super::style(style), k % 16)); }
        }
        // your own groove: the notes you drew, outside the fills
        let song = song4(8);
        for (k, hits) in bars(&song, 4, 3).iter().enumerate().take(56) {
            assert_eq!(hits.iter().filter(|h| h.part == DRUMS).map(|h| h.note).collect::<Vec<_>>(), drum_hits(&song, style(8), k % 16).iter().map(|h| h.0).collect::<Vec<_>>());
        }
    }
    #[test]
    fn a_file_through_the_mixer() {
        // a part's file is heard at the mixer's end, louder with its slider, and longer with more room
        let s = Arc::new(Sound::new((0..9600).map(|i| (i as f32 * 0.03).sin()).collect(), 48_000.0).unwrap());
        let b = Band::new();
        let run = |vol: i64, room: i64| {
            b.set_volume(MELODY, vol); b.set_room(MELODY, room);
            let mut m = Mixer::new(None, 48_000).unwrap();
            m.event(Ev::Play(s.clone(), MELODY, 60, 100));
            let (mut l, mut r) = (vec![0f32; 24_000], vec![0f32; 24_000]);
            for (a, b2) in l.chunks_mut(512).zip(r.chunks_mut(512)) { m.render(a, b2, &b.shared); }
            let top = |v: &[f32]| v.iter().fold(0f32, |m, x| m.max(x.abs()));
            (top(&l[..9600]), top(&l[20_000..]))
        };
        let (a, b2, c) = (run(127, 0), run(50, 0), run(127, 100));
        assert!(a.0 > 0.2 && b2.0 < a.0 * 0.4 && a.1 < 1e-4 && c.1 > 0.01, "{a:?} {b2:?} {c:?}");
    }
    #[test]
    fn sixty_four_steps() {
        let mut song = Song { people: false, fills: 0, style: 8, ..song4(8) };
        song.groove = [[0; 64]; 6]; song.groove[0][0] = 96; song.groove[1][63] = 118;
        let on = |song: &Song| bars(song, 8, 1).iter().enumerate().filter(|(_, h)| h.iter().any(|h| h.part == DRUMS)).map(|(k, _)| k).collect::<Vec<_>>();
        song.groove_bars = 4; assert_eq!(on(&song), [0, 63, 64, 127]);
        song.groove_bars = 2; assert_eq!(on(&song), [0, 32, 64, 96]);
        song.groove_bars = 1; assert_eq!(on(&song), [0, 16, 32, 48, 64, 80, 96, 112]);
        song.quiet = vec![(DRUMS, KICK, 16)]; assert_eq!(on(&song), [0, 32, 48, 64, 80, 96, 112]);
    }
    #[test]
    fn keys_land_on_the_beat() {
        assert_eq!(nearest_step(4.4, false), Some(4)); assert_eq!(nearest_step(4.6, false), Some(5));
        assert_eq!(nearest_step(-0.3, false), Some(0)); assert_eq!(nearest_step(-2.0, false), None);      // (the count-in)
        assert_eq!(nearest_step(2.6, true), Some(2)); assert_eq!(nearest_step(2.1, true), Some(2)); assert_eq!(nearest_step(1.2, true), Some(1)); assert_eq!(nearest_step(4.0, true), Some(4));
        assert_eq!(drum_key(60, 0), Some(0)); assert_eq!(drum_key(61, 0), None); assert_eq!(drum_key(38, 9), Some(1)); assert_eq!(drum_key(53, 0), Some(3));
    }
    #[test]
    fn samples_play_in_tune() {
        // 0.3 s of nothing, then a G3 (196 Hz) with overtones: starts at once, heard as G3, and plays any note
        let rate = 44_100.0;
        let mut x = vec![0f32; 13_230];
        x.extend((0..88_200).map(|i| { let t = i as f32 / rate * std::f32::consts::TAU * 196.0; (t.sin() + 0.5 * (2.0 * t).sin() + 0.25 * (3.0 * t).sin()) * 0.2 }));
        let s = Arc::new(Sound::new(x, rate).unwrap());
        assert!(s.tuned); assert_eq!(s.note(), "G3"); assert!(s.x.len() > 88_000 && s.x.len() < 88_400);
        for (note, hz) in [(55u8, 196.0f32), (67, 392.0), (48, 130.81), (60, 261.63)] {
            let (mut l, mut r) = (vec![0f32; 9000], vec![0f32; 9000]);
            let mut v = Voice::new(s.clone(), MELODY, note, 100, 48_000.0);
            assert!(v.add(&mut l, &mut r, 48_000.0));
            let got = crate::pitch::detect(&l[2000..6096], 48_000.0).unwrap();
            assert!((1200.0 * (got / hz).log2()).abs() < 12.0, "{note}: {got} Hz");
            v.off = true; assert!(!v.add(&mut l, &mut r, 48_000.0));           // let go: fades out
        }
        assert!(Sound::new(vec![0.0; 9000], rate).is_err()); assert!(Sound::new(vec![], rate).is_err());
        assert!(!Sound::new((0..9000).map(|i| (chance(3, i, 1) - 0.5) as f32).collect(), rate).unwrap().x.is_empty());
    }
    #[test]
    fn smooth_chords() {
        let song = song4(0);
        let mut h = Hand::default();
        let v: Vec<Vec<u8>> = song.steps.iter().enumerate().map(|(i, s)| h.to(&song, i, &s.chord).to_vec()).collect();
        assert_eq!(v[0], [48, 52, 55]);
        for w in v.windows(2) { for (a, b) in w[0].iter().zip(&w[1]) { assert!((*a as i32 - *b as i32).abs() <= 5, "{v:?}"); } }
        // the right notes, and the hand stays where it is, however long it plays
        let key = Key { root: 2, mode: 0 };
        for k in 0..2000usize {
            let c = key.fifths((k / 7) as i32).stacked((chance(5, k as u64, 1) * 7.0) as usize, 3 + k % 2);
            let n = h.to(&song, k + 10, &c).to_vec();
            let mut pcs: Vec<u8> = n.iter().map(|x| x % 12).collect(); pcs.sort(); pcs.dedup();
            let mut want = c.pcs(); want.sort(); want.dedup();
            assert_eq!(pcs, want);
            assert!(n.iter().all(|x| (36..76).contains(x)), "{n:?}");
        }
    }
    #[test]
    fn channels() {
        let mut p = default_parts();
        assert_eq!(channel(CHORDS, &p[CHORDS], true), 15);      // the track picked on the FM-1, as before
        assert_eq!(channel(CHORDS, &p[CHORDS], false), 0);
        p[DRUMS].place = Place::Fm1; assert_eq!(channel(DRUMS, &p[DRUMS], true), 9);
        p[BASS] = Part { on: true, place: Place::Gear("x".into()), channel: 16, octave: 0, program: None }; assert_eq!(channel(BASS, &p[BASS], true), 15);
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
        for p in &mut song.parts { *p = Part { on: true, place: Place::Gear(name.clone()), channel: 0, octave: 0, program: None }; }
        song.parts[CHORDS].channel = 5;
        let mut l = Line::new(true); l.put(crate::line::Note::new(0, 3, 0)); l.put(crate::line::Note::new(8, 8, 4));
        song.bass_line = Some(l);
        song.melody.put(crate::line::Note::new(4, 2, 7));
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
        let log = got; let got = log.lock().unwrap().clone();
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
        drop(on);
        // Stop, like people: it plays to the end of the bar, one last chord, and is done by itself
        let before = got.len();
        b.start(false);
        std::thread::sleep(Duration::from_millis(400));
        b.end();
        assert!(b.ending() && b.playing());
        std::thread::sleep(Duration::from_millis(3000));
        assert!(!b.playing(), "it never ended");
        let all = log.lock().unwrap().clone();
        let tail = &all[before..];
        let mut on = std::collections::HashMap::new();
        for (_, m) in tail { *on.entry((m[0] & 15, m[1])).or_insert(0) = (m[0] & 0xF0 == 0x90) as i32; }
        assert!(on.values().all(|&v| v == 0), "left on after the ending: {on:?}");
        assert!(tail.iter().any(|(_, m)| m[0] == 0x99 && m[1] == CRASH));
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
