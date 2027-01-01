//! Chords: a chord helper beside the Big Screen, for players who don't know every chord and key by heart.
//! Pick a key and a mode; the palette shows that key's chords (triads, sevenths, sus and power chords), coloured by
//! kind (major warm, minor cool, the rest grey), with a filled dot when every note is in the home key and a hollow one
//! when a note is borrowed. Click a chord to hear it on the FM-1 (it sounds while held). Step around the circle of
//! fifths (◀ ▶) or switch the mode to borrow chords from a neighbouring key. Build a progression, play it at a tempo,
//! loop it, and save it as a MIDI file for any DAW. "Match what I played" suggests chords that contain the notes you
//! just played; the guide keyboard colours every note you play by how it sits with the chord: root, chord note, a
//! note of the key (a passing note), or outside the key.
//!
//! Everything here is pure: the panel returns the MIDI messages to send, and main.rs sends them the way the on-screen
//! keyboard does (screen_note), so a Felucca-family firmware hears them on its selected track.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke};

pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// The modes: name and the scale's semitones above the root.
pub const MODES: &[(&str, [u8; 7])] = &[
    ("Major", [0, 2, 4, 5, 7, 9, 11]),
    ("Minor", [0, 2, 3, 5, 7, 8, 10]),
    ("Dorian", [0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", [0, 1, 3, 5, 7, 8, 10]),
    ("Lydian", [0, 2, 4, 6, 7, 9, 11]),
    ("Mixolydian", [0, 2, 4, 5, 7, 9, 10]),
    ("Locrian", [0, 1, 3, 5, 6, 8, 10]),
    ("Harmonic minor", [0, 2, 3, 5, 7, 8, 11]),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Major, Minor, Other }

/// A chord: its root (0..12, C = 0) and its notes as semitones above the root.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chord {
    pub root: u8,
    pub tones: Vec<u8>,
}

/// Chord shapes the palette and the matcher know: semitones above the root, the suffix, and the colour kind.
const SHAPES: &[(&[u8], &str, Kind)] = &[
    (&[0, 4, 7], "", Kind::Major), (&[0, 3, 7], "m", Kind::Minor), (&[0, 3, 6], "dim", Kind::Other), (&[0, 4, 8], "aug", Kind::Other),
    (&[0, 4, 7, 11], "maj7", Kind::Major), (&[0, 4, 7, 10], "7", Kind::Major), (&[0, 3, 7, 10], "m7", Kind::Minor),
    (&[0, 3, 6, 10], "m7b5", Kind::Other), (&[0, 3, 6, 9], "dim7", Kind::Other), (&[0, 3, 7, 11], "m(maj7)", Kind::Minor),
    (&[0, 4, 8, 11], "maj7#5", Kind::Other),
    (&[0, 2, 7], "sus2", Kind::Other), (&[0, 5, 7], "sus4", Kind::Other), (&[0, 7], "5", Kind::Other),
    (&[0, 4, 7, 14], "add9", Kind::Major), (&[0, 3, 7, 14], "m(add9)", Kind::Minor),
];

impl Chord {
    fn shape(&self) -> Option<&'static (&'static [u8], &'static str, Kind)> {
        SHAPES.iter().find(|(t, _, _)| *t == self.tones.as_slice())
    }
    pub fn name(&self) -> String {
        format!("{}{}", NOTE_NAMES[self.root as usize], self.shape().map_or("?", |s| s.1))
    }
    pub fn kind(&self) -> Kind {
        self.shape().map_or(Kind::Other, |s| s.2)
    }
    /// Its pitch classes (0..12).
    pub fn pcs(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self.tones.iter().map(|t| (self.root + t) % 12).collect();
        v.dedup();
        v
    }
    /// Every note is in the scale.
    pub fn in_key(&self, key: &Key) -> bool {
        let s = key.pcs();
        self.pcs().iter().all(|p| s.contains(p))
    }
    /// Roman numeral in `key` ("ii", "V7", "bVII"), or "" when its root isn't a scale step or a flat one.
    pub fn roman(&self, key: &Key) -> String {
        const R: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
        let off = (self.root + 12 - key.root) % 12;
        let scale = MODES[key.mode].1;
        let (deg, flat) = match scale.iter().position(|&s| s == off) {
            Some(d) => (d, ""),
            // a raised IV is written #iv (F# in C); every other note between steps as a flat (bII, bIII, bVI, bVII)
            None => match (scale.iter().position(|&s| s == (off + 11) % 12), scale.iter().position(|&s| s == (off + 1) % 12)) {
                (Some(3), _) => (3, "#"),
                (_, Some(d)) => (d, "b"),
                _ => return String::new(),
            },
        };
        let base = match self.kind() { Kind::Minor => R[deg].to_lowercase(), _ => R[deg].to_string() };
        let suffix = match self.shape().map(|s| s.1).unwrap_or("") {
            "dim" => "°", "aug" => "+", "m7b5" => "ø7", "dim7" => "°7", "m" | "" => "", "m7" => "7", s => s,
        };
        let base = if matches!(self.shape().map(|s| s.1), Some("dim" | "m7b5" | "dim7")) { R[deg].to_lowercase() } else { base };
        if matches!(self.shape().map(|s| s.1), Some("sus2" | "sus4" | "5")) { return format!("{flat}{}", R[deg]); }
        format!("{flat}{base}{suffix}")
    }
    /// MIDI notes to play: root position from around C3 (48), turned `inversion` times (the lowest note moved up an
    /// octave each time), moved by `octave`, with the root an octave below when `bass`.
    pub fn voicing(&self, inversion: usize, octave: i8, bass: bool) -> Vec<u8> {
        let base = 48 + self.root as i32 + octave as i32 * 12;
        let mut notes: Vec<i32> = self.tones.iter().map(|&t| base + t as i32).collect();
        for _ in 0..inversion.min(notes.len().saturating_sub(1)) {
            notes.sort();
            let low = notes.remove(0);
            notes.push(low + 12);
        }
        notes.sort();
        if bass {
            notes.insert(0, base - 12);
        }
        notes.into_iter().filter(|n| (0..128).contains(n)).map(|n| n as u8).collect()
    }
}

/// A key: its root (0..12) and its mode (an index into MODES).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key { pub root: u8, pub mode: usize }

impl Key {
    pub fn pcs(&self) -> Vec<u8> { MODES[self.mode].1.iter().map(|s| (self.root + s) % 12).collect() }
    pub fn name(&self) -> String { format!("{} {}", NOTE_NAMES[self.root as usize], MODES[self.mode].0.to_lowercase()) }
    /// One step around the circle of fifths: +1 a fifth up (sharper), -1 a fifth down (flatter).
    pub fn fifths(&self, steps: i32) -> Key { Key { root: ((self.root as i32 + 7 * steps).rem_euclid(12)) as u8, mode: self.mode } }
    /// The chord on scale step `deg` (0..7), stacking scale thirds: 3 notes for a triad, 4 for a seventh.
    pub fn stacked(&self, deg: usize, notes: usize) -> Chord {
        let s = MODES[self.mode].1;
        let abs = |j: usize| s[j % 7] + 12 * (j / 7) as u8;   // scale step j, in semitones above the key's root
        let t: Vec<u8> = (0..notes).map(|i| abs(deg + 2 * i) - abs(deg)).collect();
        let root = s[deg];
        Chord { root: (self.root + root) % 12, tones: t }
    }
    /// The palette: rows of chords for this key. Triads, sevenths, then sus and power chords on each step.
    pub fn palette(&self) -> Vec<(&'static str, Vec<Chord>)> {
        let s = MODES[self.mode].1;
        let triads = (0..7).map(|d| self.stacked(d, 3)).collect();
        let sevenths = (0..7).map(|d| self.stacked(d, 4)).collect();
        let mut colour = Vec::new();
        for (d, &st) in s.iter().enumerate() {
            let root = (self.root + st) % 12;
            for tones in [&[0u8, 2, 7][..], &[0, 5, 7], &[0, 7]] {
                let c = Chord { root, tones: tones.to_vec() };
                if c.in_key(self) || tones.len() == 2 { colour.push(c); }
            }
            let _ = d;
        }
        vec![("Triads", triads), ("Sevenths", sevenths), ("Sus and power", colour)]
    }
}

/// Chords that contain the played pitch classes best: every major, minor, seventh and sus chord on every root,
/// scored by how many played notes they hold, less the notes they'd add, with chords in `key` first on a tie.
pub fn matches(played: &[u8], key: &Key, n: usize) -> Vec<Chord> {
    let mut pcs: Vec<u8> = played.iter().map(|p| p % 12).collect();
    pcs.sort();
    pcs.dedup();
    if pcs.is_empty() { return vec![]; }
    let mut all: Vec<(i32, Chord)> = Vec::new();
    for root in 0..12u8 {
        for (tones, _, _) in SHAPES.iter().filter(|s| s.0.len() >= 3) {
            let c = Chord { root, tones: tones.to_vec() };
            let cp = c.pcs();
            let held = pcs.iter().filter(|p| cp.contains(p)).count() as i32;
            if held == 0 { continue; }
            let missing = pcs.len() as i32 - held;
            let extra = cp.len() as i32 - held;
            let rooted = if pcs.contains(&root) { 1 } else { 0 };
            let score = held * 10 - missing * 12 - extra * 3 + rooted * 2 + if c.in_key(key) { 4 } else { 0 };
            all.push((score, c));
        }
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().take(n).map(|(_, c)| c).collect()
}

/// How a played note sits with the chord: its root, a chord note, a note of the key, or outside the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role { Root, ChordTone, InKey, Outside }

pub fn role(note: u8, chord: Option<&Chord>, key: &Key) -> Role {
    let p = note % 12;
    if let Some(c) = chord {
        if p == c.root { return Role::Root; }
        if c.pcs().contains(&p) { return Role::ChordTone; }
    }
    if key.pcs().contains(&p) { Role::InKey } else { Role::Outside }
}

pub fn role_colour(r: Role) -> Color32 {
    match r {
        Role::Root => Color32::from_rgb(255, 196, 40),
        Role::ChordTone => Color32::from_rgb(90, 210, 120),
        Role::InKey => Color32::from_rgb(110, 160, 255),
        Role::Outside => Color32::from_rgb(235, 80, 80),
    }
}

fn kind_colour(k: Kind) -> Color32 {
    match k { Kind::Major => Color32::from_rgb(214, 132, 52), Kind::Minor => Color32::from_rgb(70, 118, 200), Kind::Other => Color32::from_gray(110) }
}

/// One chord of a progression and how many beats it lasts.
#[derive(Clone, Debug)]
pub struct Step { pub chord: Chord, pub beats: u32 }

/// A standard MIDI file (format 0, 480 ticks a beat) of the progression, each chord held its beats.
pub fn midi_file(steps: &[Step], bpm: u32, inversion: usize, octave: i8, bass: bool) -> Vec<u8> {
    fn vlq(mut v: u32, out: &mut Vec<u8>) {
        let mut b = vec![(v & 0x7F) as u8];
        v >>= 7;
        while v > 0 { b.push(0x80 | (v & 0x7F) as u8); v >>= 7; }
        b.reverse();
        out.extend(b);
    }
    let mut tr = Vec::new();
    let us = 60_000_000 / bpm.max(1);
    tr.extend([0x00, 0xFF, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
    tr.extend([0x00, 0xFF, 0x03, 0x06]);
    tr.extend(b"Chords");
    for s in steps {
        let notes = s.chord.voicing(inversion, octave, bass);
        for (i, n) in notes.iter().enumerate() { vlq(0, &mut tr); let _ = i; tr.extend([0x90, *n, 96]); }
        for (i, n) in notes.iter().enumerate() { vlq(if i == 0 { s.beats * 480 } else { 0 }, &mut tr); tr.extend([0x80, *n, 0]); }
    }
    tr.extend([0x00, 0xFF, 0x2F, 0x00]);
    let mut f = b"MThd".to_vec();
    f.extend([0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xE0]);
    f.extend(b"MTrk");
    f.extend((tr.len() as u32).to_be_bytes());
    f.extend(tr);
    f
}

/// A note of a drawn line under the mouse: whose line, the note, whether it was there before, the step pressed, and
/// whether the mouse has left that step.
#[derive(Clone, Copy)]
struct Drawing { which: usize, note: crate::line::Note, was: bool, pressed: u8, moved: bool }

/// Playing in: the part, and the note still held (the key, where it was put, when, and a 16th's length).
struct Take { part: usize, held: Option<(u8, crate::line::Note, Instant, Duration)>, got: usize, /** the last note from a keyboard: the FM-1 may send it back */ kb: Option<Instant> }
/// What a take can change.
#[derive(Clone)]
struct Before { groove: crate::band::Groove, groove_bars: u8, style: usize, bass: crate::line::Line, bass_mine: bool, melody: crate::line::Line }
#[derive(Clone, PartialEq)]
enum Ask { Open(String), New, Replace, Delete }

const TABS: [&str; 5] = ["Sounds", "Drums", "Bass line", "Melody", "Feel"];
/// What was done to an icon.
enum Act { Toggle, Vol(u8), Off, Move(usize), Window, Octave(i8) }

/// Songs are files in the settings folder, one each.
fn songs_dir() -> Option<std::path::PathBuf> {
    if cfg!(test) { return Some(std::env::temp_dir().join(format!("band-songs-test-{}", std::process::id()))); }
    Some(dirs::config_dir()?.join(crate::SETTINGS_DIR).join("songs"))
}
/// A name that can be a file's: no slashes and the like.
fn song_file(name: &str) -> Option<String> {
    let n: String = name.trim().chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).take(60).collect();
    let n = n.trim().trim_start_matches('.').trim().to_string();
    (!n.is_empty()).then_some(n)
}
fn song_list() -> Vec<String> {
    let mut v: Vec<String> = songs_dir().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json")).filter_map(|e| Some(e.path().file_stem()?.to_string_lossy().to_string())).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// The panel's state.
pub struct Chords {
    pub home: Key,
    pub view: Key,
    pub inversion: usize,
    pub octave: i8,
    pub bass: bool,
    pub add_on_click: bool,
    pub steps: Vec<Step>,
    pub bpm: u32,
    pub looping: bool,
    /// playing the progression: which step, since when, and the notes sounding
    playing: Option<(usize, Instant)>,
    sounding: Vec<u8>,
    /// a palette chord held down with the mouse
    held: Option<usize>,
    /// a chord clicked (not held): its notes stop at this time
    release_at: Option<Instant>,
    held_since: Option<Instant>,
    /// the chord the guide keyboard measures against (the last one played)
    pub current: Option<Chord>,
    /// notes played on the keyboard or the FM-1 lately: (note, when)
    heard: Vec<(u8, Instant)>,
    last_down: Vec<u8>,
    pub suggestions: Vec<Chord>,
    pub note: String,
    /// FM1_CHORDS_DEMO: a script that presses the panel's buttons on cue (for videos), see demo.rs
    pub demo: crate::chords_demo::Demo,
    /// where each control was drawn this frame (for the demo's gold rings)
    rects: std::collections::HashMap<String, Rect>,
    /// Band (band.rs): drums and base on the computer, the chords on the FM-1, in a style
    pub band: crate::band::Band,
    pub(crate) band_style: usize,
    /// the last style that wasn't a beat of your own: the bass and chords stay in it
    pub(crate) band_feel: usize,
    /// Bandleader without the Chords page (it runs the film script then)
    pub alone: bool,
    band_parts: [crate::band::Part; 4],
    /// your own bass line, whether it plays in place of the style's, and your melody (line.rs)
    bass_line: crate::line::Line,
    bass_mine: bool,
    melody_line: crate::line::Line,
    /// each instrument's sounds and effects, as icons (tiles.rs), and the one being dragged
    rows: [crate::tiles::Row; 4],
    tile_drag: Option<(usize, bool, u64)>,
    /// Bandleader's own window is open, and the page shown in it
    pub bandleader: bool,
    band_tab: usize,
    pub guitars: Vec<egui::TextureHandle>,
    song_changed: Option<(Instant, bool)>,
    /// the bar shown of each, and the note being drawn
    line_bar: [u8; 2],
    drawing: Option<Drawing>,
    /// the FM-1's own port, not listed as other gear
    pub fm1_port: Option<String>,
    band_kept: Option<String>,
    band_looked: Option<Instant>,
    band_count_in: bool,
    band_people: bool,
    band_fills: u8,
    band_smooth: bool,
    band_delay: i64,
    groove: crate::band::Groove,
    groove_bars: u8,
    groove_bar: u8,
    /// Connect: the film strip of sounds, and the folder of the user's own
    strip: Option<crate::filmstrip::Strip>,
    /// a sound on its way to one of the FM-1's slots (main.rs takes it there)
    pub to_slot: Option<(crate::fit::Source, String)>,
    film_row: Option<usize>,
    sounds_folder: Option<String>,
    /// being played in (Record), and how it was before the last time (Undo)
    take: Option<Take>,
    before: Option<Before>,
    quiet: Vec<(usize, u8, u64)>,
    /// the song's name, how it was when last saved or opened, and a question waiting for its answer
    song_name: String,
    song_open: String,
    song_saved: String,
    song_ask: Option<Ask>,
    song_says: String,
    euclid: [(u8, u8); 6],
    /// Analyze a song (analyze.rs) and Chord training (train.rs)
    pub analyzer: crate::analyze::Analyzer,
    pub trainer: crate::train::Trainer,
    /// The chord training's notes, heard but kept out of the spyglass (its chord name would give the answer away)
    pub(crate) quiz_out: Vec<Vec<u8>>,
    pub melody: crate::melody::Melody,
}

impl Default for Chords {
    fn default() -> Self {
        let k = Key { root: 0, mode: 0 };
        Chords { home: k, view: k, inversion: 0, octave: 0, bass: false, add_on_click: false, steps: vec![], bpm: 90, looping: true,
                 playing: None, sounding: vec![], held: None, release_at: None, held_since: None, current: None, heard: vec![], last_down: vec![], suggestions: vec![], note: String::new(), demo: Default::default(), rects: Default::default(),
                 band: crate::band::Band::new(), band_style: 0, band_feel: 0, alone: false, band_parts: crate::band::default_parts(), bass_line: crate::line::Line::new(true), bass_mine: false, melody_line: crate::line::Line::new(false), rows: std::array::from_fn(|_| crate::tiles::Row::usual()), tile_drag: None, bandleader: false, band_tab: 0, guitars: vec![], song_changed: None,
                 line_bar: [0; 2], drawing: None, fm1_port: None, band_kept: None, band_looked: None,
                 band_count_in: true, band_people: true, band_fills: 4, band_smooth: true, band_delay: 25, groove: crate::band::default_groove(), groove_bars: 1, groove_bar: 0, strip: None, to_slot: None, film_row: None, sounds_folder: None, take: None, before: None, quiet: vec![],
                 song_name: String::new(), song_open: String::new(), song_saved: String::new(), song_ask: None, song_says: String::new(), euclid: crate::band::default_euclid(), analyzer: Default::default(), trainer: Default::default(), quiz_out: Vec::new(), melody: Default::default() }
    }
}

impl Chords {
    fn mark(&mut self, id: impl Into<String>, r: Rect) { self.rects.entry(id.into()).or_insert(r); }
    pub fn fresh_rects(&mut self) { self.rects.clear(); }
    pub(crate) fn rect(&self, id: &str) -> Option<Rect> { self.rects.get(id).copied() }
    pub(crate) fn press_chord(&mut self, c: &Chord, out: &mut Vec<Vec<u8>>) {
        self.playing = None;
        self.off_all(out);
        self.on(c.voicing(self.inversion, self.octave, self.bass), out);
        self.current = Some(c.clone());
        if self.add_on_click { self.steps.push(Step { chord: c.clone(), beats: 4 }); }
    }
    /// A chord heard for a moment (from the analyzer's timeline).
    fn press_chord_quick(&mut self, c: &Chord, out: &mut Vec<Vec<u8>>) {
        self.playing = None;
        self.off_all(out);
        self.on(c.voicing(self.inversion, self.octave, self.bass), out);
        self.current = Some(c.clone());
        self.release_at = Some(Instant::now() + Duration::from_millis(1200));
    }
    pub(crate) fn let_go(&mut self, out: &mut Vec<Vec<u8>>) { if self.playing.is_none() { self.off_all(out); } }
    pub(crate) fn start_pub(&mut self, out: &mut Vec<Vec<u8>>) { self.start(out); }
    pub(crate) fn stop_pub(&mut self, out: &mut Vec<Vec<u8>>) { self.playing = None; self.off_all(out); }
    pub(crate) fn heard_notes(&self) -> Vec<u8> { self.heard.iter().map(|(n, _)| *n).collect() }
    pub(crate) fn save_file(&mut self, file_dir: &std::path::Path, reveal: bool) {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let f = file_dir.join(format!("FM-1 Big Screen chords {secs}.mid"));
        let data = midi_file(&self.steps, self.bpm, self.inversion, self.octave, self.bass);
        self.note = match std::fs::create_dir_all(file_dir).and_then(|_| std::fs::write(&f, data)) {
            Ok(()) => {
                #[cfg(target_os = "macos")]
                if reveal { let _ = std::process::Command::new("open").arg("-R").arg(&f).spawn(); }
                let _ = reveal;
                format!("Saved: {}", f.display())
            }
            Err(e) => format!("Couldn't save: {e}"),
        };
    }
    fn on(&mut self, notes: Vec<u8>, out: &mut Vec<Vec<u8>>) {
        for n in &notes { out.push(vec![0x90, *n, 96]); }
        self.sounding.extend(notes);
    }
    fn off_all(&mut self, out: &mut Vec<Vec<u8>>) {
        for n in self.sounding.drain(..) { out.push(vec![0x80, n, 0]); }
    }
    pub fn is_playing(&self) -> bool { self.playing.is_some() || self.release_at.is_some() || self.held.is_some() || self.band.playing() || self.analyzer.busy() || self.trainer.busy() || self.melody.busy() }

    /// Stop everything sounding (the panel closed, the FM-1 unplugged).
    pub fn silence(&mut self) -> Vec<Vec<u8>> {
        let mut out = vec![];
        self.playing = None;
        self.held = None;
        self.release_at = None;
        self.band.stop();
        self.off_all(&mut out);
        out
    }

    /// The progression's clock: the messages due now. Call every frame; repaint soon while it plays.
    pub fn tick(&mut self, now: Instant) -> Vec<Vec<u8>> {
        // the chord training's questions go out apart (quiz_out): they must not show their names in the spyglass
        let quiz = self.trainer.tick(now);
        self.quiz_out.extend(quiz);
        let mut out = self.melody.tick(now);
        let Some((i, since)) = self.playing else { return out };
        if self.steps.is_empty() { self.playing = None; self.off_all(&mut out); return out; }
        let beat = Duration::from_secs_f64(60.0 / self.bpm.max(20) as f64);
        if now.duration_since(since) >= beat * self.steps[i.min(self.steps.len() - 1)].beats {
            self.off_all(&mut out);
            let next = i + 1;
            if next >= self.steps.len() && !self.looping {
                self.playing = None;
                return out;
            }
            let next = next % self.steps.len();
            let c = self.steps[next].chord.clone();
            self.on(c.voicing(self.inversion, self.octave, self.bass), &mut out);
            self.current = Some(c);
            self.playing = Some((next, since + beat * self.steps[i.min(self.steps.len() - 1)].beats));
        }
        out
    }

    fn start(&mut self, out: &mut Vec<Vec<u8>>) {
        self.off_all(out);
        if let Some(s) = self.steps.first() {
            let c = s.chord.clone();
            self.on(c.voicing(self.inversion, self.octave, self.bass), out);
            self.current = Some(c);
            self.playing = Some((0, Instant::now()));
        }
    }

    /// Note what's held on the keyboard or the FM-1 now (from keys::Played), for the matcher and the guide.
    pub fn listen(&mut self, down: &[u8]) {
        let now = Instant::now();
        for &n in down { if !self.last_down.contains(&n) { self.heard.push((n, now)); } }
        self.last_down = down.to_vec();
        self.heard.retain(|(_, t)| now.duration_since(*t) < Duration::from_secs(8));
    }

    /// The panel. `down`: the notes held now. Returns the MIDI messages to send to the FM-1.
    pub fn ui(&mut self, ui: &mut egui::Ui, down: &[u8], file_dir: &std::path::Path) -> Vec<Vec<u8>> {
        let mut out = vec![];
        let mut demo = std::mem::take(&mut self.demo);
        demo.run(self, &mut out, file_dir);
        self.demo = demo;
        let mut all: Vec<u8> = down.to_vec();
        all.extend(self.demo.down.iter().copied());
        let down = all.as_slice();
        self.rects.clear();
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        // the key: ◀ root mode ▶, and home
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Key").strong());
            let r = ui.button("◀").on_hover_text("A fifth down (flatter): borrow from the next key round the circle of fifths");
            self.mark("prev", r.rect);
            if r.clicked() { self.view = self.view.fifths(-1); }
            let r = egui::ComboBox::from_id_salt("chords-root").width(56.0).selected_text(NOTE_NAMES[self.view.root as usize]).show_ui(ui, |ui| {
                for (i, n) in NOTE_NAMES.iter().enumerate() { ui.selectable_value(&mut self.view.root, i as u8, *n); }
            });
            self.mark("root", r.response.rect);
            let r = egui::ComboBox::from_id_salt("chords-mode").width(120.0).selected_text(MODES[self.view.mode].0).show_ui(ui, |ui| {
                for (i, m) in MODES.iter().enumerate() { ui.selectable_value(&mut self.view.mode, i, m.0); }
            });
            self.mark("mode", r.response.rect);
            let r = ui.button("▶").on_hover_text("A fifth up (sharper)");
            self.mark("next", r.rect);
            if r.clicked() { self.view = self.view.fifths(1); }
        });
        ui.horizontal_wrapped(|ui| {
            if self.view == self.home {
                let l = ui.label(egui::RichText::new(format!("Home key: {}", self.home.name())).color(Color32::from_gray(200)));
                self.mark("homeline", l.rect);
                let r = ui.small_button("Make this home").on_hover_text("The home key decides the filled and hollow dots");
                self.mark("makehome", r.rect);
                if r.clicked() { self.home = self.view; }
            } else {
                let l = ui.label(egui::RichText::new(format!("Borrowing from {}", self.view.name())).color(Color32::from_rgb(255, 196, 40)));
                self.mark("homeline", l.rect);
                let r = ui.small_button("Back home");
                self.mark("back", r.rect);
                if r.clicked() { self.view = self.home; }
                let r = ui.small_button("Make this home");
                self.mark("makehome", r.rect);
                if r.clicked() { self.home = self.view; }
            }
        });
        if self.view == self.home && self.home != self.view { self.home = self.view; }
        let l = ui.label(egui::RichText::new("● every note in the home key   ○ a borrowed note").size(13.0).color(Color32::from_gray(170)));
        self.mark("dots", l.rect);

        // the palette
        let mut idx = 0usize;
        let pal = self.view.palette();
        let pointer_down = ui.input(|i| i.pointer.primary_down());
        let demo_lit = self.demo.lit.clone();
        for (ri, (row, chords)) in pal.iter().enumerate() {
            let l = ui.label(egui::RichText::new(*row).size(13.0).color(Color32::from_gray(170)));
            self.mark(format!("row{ri}"), l.rect);
            let mut row_rect: Option<Rect> = None;
            ui.horizontal_wrapped(|ui| {
                for c in chords {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(56.0, 46.0), Sense::click_and_drag());
                    self.mark(format!("chord:{ri}:{}", c.name()), r);
                    self.mark(format!("chord:{}", c.name()), r);
                    row_rect = Some(row_rect.map_or(r, |x| x.union(r)));
                    let p = ui.painter();
                    let lit = self.held == Some(idx) || demo_lit.as_ref() == Some(&(ri, c.name()));
                    let fill = if lit { Color32::from_rgb(255, 214, 90) } else { kind_colour(c.kind()) };
                    p.rect_filled(r, 7.0, fill);
                    if resp.hovered() { p.rect_stroke(r, 7.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside); }
                    let txt = if lit { Color32::BLACK } else { Color32::WHITE };
                    p.text(r.center_top() + egui::vec2(0.0, 15.0), Align2::CENTER_CENTER, c.name(), FontId::proportional(16.0), txt);
                    p.text(r.center_bottom() - egui::vec2(0.0, 11.0), Align2::CENTER_CENTER, c.roman(&self.home), FontId::proportional(12.0), txt);
                    let dot = r.right_top() + egui::vec2(-8.0, 8.0);
                    if c.in_key(&self.home) { p.circle_filled(dot, 4.0, txt); } else { p.circle_stroke(dot, 4.0, Stroke::new(1.5, txt)); }
                    let pressed = resp.is_pointer_button_down_on() || resp.clicked();
                    if pressed && self.held != Some(idx) {
                        self.playing = None;
                        self.off_all(&mut out);
                        self.on(c.voicing(self.inversion, self.octave, self.bass), &mut out);
                        self.held = Some(idx);
                        self.held_since = Some(Instant::now());
                        self.release_at = None;
                        self.current = Some(c.clone());
                        if self.add_on_click { self.steps.push(Step { chord: c.clone(), beats: 4 }); }
                    }
                    resp.on_hover_text(format!("{}: {}", c.name(), c.pcs().iter().map(|p| NOTE_NAMES[*p as usize]).collect::<Vec<_>>().join(" ")));
                    idx += 1;
                }
            });
            if let Some(r) = row_rect { self.mark(format!("rowchords{ri}"), r); }
        }
        if self.held.is_some() && !pointer_down {
            // let go: a held chord stops now; a quick click still sounds for a moment
            self.held = None;
            let held_for = self.held_since.take().map_or(Duration::ZERO, |t| t.elapsed());
            self.release_at = Some(Instant::now() + Duration::from_millis(900).saturating_sub(held_for));
        }
        if self.release_at.is_some_and(|t| Instant::now() >= t) && self.playing.is_none() {
            self.release_at = None;
            self.off_all(&mut out);
        }

        // voicing
        ui.horizontal(|ui| {
            ui.label("Inversion");
            for (i, n) in ["Root", "1st", "2nd", "3rd"].iter().enumerate() { let r = ui.selectable_value(&mut self.inversion, i, *n); self.mark(format!("inv{i}"), r.rect); }
        });
        ui.horizontal(|ui| {
            ui.label("Octave");
            let r = ui.small_button("−"); self.mark("oct-", r.rect);
            if r.clicked() { self.octave = (self.octave - 1).max(-2); }
            ui.label(format!("{:+}", self.octave));
            let r = ui.small_button("+"); self.mark("oct+", r.rect);
            if r.clicked() { self.octave = (self.octave + 1).min(2); }
            let r = ui.checkbox(&mut self.bass, "Bass note").on_hover_text("The root an octave below too");
            self.mark("bass", r.rect);
        });
        ui.separator();

        // the progression
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Progression").strong());
            let r = ui.checkbox(&mut self.add_on_click, "Clicking a chord adds it");
            self.mark("add", r.rect);
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            if self.steps.is_empty() { ui.label(egui::RichText::new("Tick \"Clicking a chord adds it\", then click chords.").color(Color32::from_gray(170))); }
            if self.steps.is_empty() {
                // the four chords of a thousand songs, in this key (its steps 1, 5, 6 and 4)
                let four: Vec<Chord> = [0, 4, 5, 3].iter().map(|&d| self.view.stacked(d, 3)).collect();
                let r = ui.button(format!("Start with {}", four.iter().map(|c| c.name()).collect::<Vec<_>>().join("  "))); self.mark("four", r.rect);
                if r.clicked() { self.home = self.view; self.steps = four.into_iter().map(|chord| Step { chord, beats: 4 }).collect(); }
            }
            let now_i = self.playing.map(|(i, _)| i).or(self.band.at());
            for (i, s) in self.steps.iter_mut().enumerate() {
                let text = format!("{} · {}", s.chord.name(), s.beats);
                let b = egui::Button::new(egui::RichText::new(text).color(Color32::WHITE)).fill(if now_i == Some(i) { Color32::from_rgb(200, 150, 20) } else { kind_colour(s.chord.kind()) });
                let r = ui.add(b).on_hover_text("Click: change its beats (1, 2, 4, 8). Right-click: take it out.");
                self.rects.entry(format!("step{i}")).or_insert(r.rect);
                if r.clicked() { s.beats = match s.beats { 1 => 2, 2 => 4, 4 => 8, _ => 1 }; }
                if r.secondary_clicked() { remove = Some(i); }
            }
        });
        if let Some(i) = remove { self.steps.remove(i); if self.steps.is_empty() { self.playing = None; self.off_all(&mut out); } }
        ui.horizontal(|ui| {
            if self.playing.is_some() {
                let r = ui.button("■ Stop"); self.mark("play", r.rect);
                if r.clicked() { self.playing = None; self.off_all(&mut out); }
            } else {
                let r = ui.add_enabled(!self.steps.is_empty(), egui::Button::new("▶ Play")); self.mark("play", r.rect);
                if r.clicked() { self.start(&mut out); }
            }
            let r = ui.checkbox(&mut self.looping, "Loop"); self.mark("loop", r.rect);
            let r = ui.add(egui::DragValue::new(&mut self.bpm).range(40..=200).suffix(" BPM")); self.mark("bpm", r.rect);
            let r = ui.add_enabled(!self.steps.is_empty(), egui::Button::new("Clear")); self.mark("clear", r.rect);
            if r.clicked() { self.steps.clear(); self.playing = None; self.off_all(&mut out); }
        });
        let r = ui.add_enabled(!self.steps.is_empty(), egui::Button::new("Save as a MIDI file…")).on_hover_text("For any DAW: drag the file onto a track");
        self.mark("save", r.rect);
        if r.clicked() { self.save_file(file_dir, true); }
        if !self.note.is_empty() { let l = ui.label(egui::RichText::new(&self.note).size(13.0).color(Color32::from_gray(190))); self.mark("note", l.rect); }
        self.band_link(ui, &mut out);
        ui.separator();
        let (hear, use_it) = self.analyzer.ui(ui);
        if let Some(c) = hear { self.press_chord_quick(&c, &mut out); }
        if let Some((chords, bpm, key)) = use_it {
            self.steps = chords.into_iter().map(|(chord, beats)| Step { chord, beats: beats.clamp(1, 8) }).collect();
            self.bpm = bpm.clamp(40, 220);
            self.home = key;
            self.view = key;
            self.note = format!("The song's chords are your progression now ({} · {} BPM): press Play, or Play with the band", key.name(), self.bpm);
        }
        ui.separator();
        let quiz = self.trainer.ui(ui, down);
        self.quiz_out.extend(quiz);
        ui.separator();
        out.extend(self.melody.ui(ui, down));
        ui.separator();

        // match what I played
        self.listen(down);
        ui.label(egui::RichText::new("Match what I played").strong());
        let now_name = crate::chord::chord_name(down);
        ui.horizontal_wrapped(|ui| {
            let heard: Vec<u8> = self.heard.iter().map(|(n, _)| *n).collect();
            let r = ui.add_enabled(!heard.is_empty(), egui::Button::new("Find chords for my notes")).on_hover_text("The notes you played in the last 8 seconds, on your keyboard or the FM-1 (KEY OUT on)");
            self.mark("match", r.rect);
            if r.clicked() { self.suggestions = matches(&heard, &self.home, 6); }
            if let Some(n) = &now_name { let l = ui.label(format!("Playing now: {n}")); self.mark("now", l.rect); }
        });
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            for (i, c) in self.suggestions.iter().enumerate() {
                let b = egui::Button::new(egui::RichText::new(format!("{} {}", c.name(), if c.in_key(&self.home) { "●" } else { "○" })).color(Color32::WHITE)).fill(kind_colour(c.kind()));
                let r = ui.add(b);
                self.rects.entry(format!("sugg:{}", c.name())).or_insert(r.rect);
                if r.clicked() { pick = Some(i); }
            }
        });
        if let Some(i) = pick {
            let c = self.suggestions[i].clone();
            self.playing = None;
            self.off_all(&mut out);
            self.on(c.voicing(self.inversion, self.octave, self.bass), &mut out);
            self.current = Some(c.clone());
            self.release_at = Some(Instant::now() + Duration::from_millis(1200));
            if self.add_on_click { self.steps.push(Step { chord: c, beats: 4 }); }
        }
        ui.separator();

        // the guide keyboard: two octaves from C3, the chord lit, played notes coloured by how they sit with it
        ui.label(egui::RichText::new(match &self.current { Some(c) => format!("Guide: your notes against {}", c.name()), None => "Guide: play a chord, then play over it".into() }).strong());
        let gtop = ui.cursor().min;
        self.guide(ui, down);
        self.mark("guide", Rect::from_min_size(gtop, egui::vec2(ui.available_width().min(420.0), 70.0)));
        ui.horizontal_wrapped(|ui| {
            for (r, t) in [(Role::Root, "root"), (Role::ChordTone, "chord note"), (Role::InKey, "in the key: a passing note"), (Role::Outside, "outside the key")] {
                let (rr, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect_filled(rr, 3.0, role_colour(r));
                ui.label(egui::RichText::new(t).size(13.0));
            }
        });
        ui.label(egui::RichText::new("Tip: bass lines love the root; arpeggios use the chord notes; melodies are mostly chord notes with a few passing notes between.").size(13.0).color(Color32::from_gray(170)));
        self.demo.paint(ui, &self.rects);
        out
    }

    /// The band: a style, Play with the band, what plays where, levels, and My groove's grid.
    /// On the Chords page: the way into Bandleader, and its Start.
    fn band_link(&mut self, ui: &mut egui::Ui, out: &mut Vec<Vec<u8>>) {
        ui.separator();
        ui.horizontal(|ui| {
            let b = egui::Button::new(egui::RichText::new("Bandleader").size(20.0).strong().color(Color32::BLACK)).fill(Color32::from_rgb(255, 196, 40));
            let r = ui.add(b).on_hover_text("Drums, bass, chords and a melody that play with you: opens in its own window"); self.mark("bandleader", r.rect);
            if r.clicked() { self.bandleader = true; }
            self.start_button(ui, out);
        });
        if !self.bandleader { self.band_begin(); self.band_end(); }
    }
    fn start_button(&mut self, ui: &mut egui::Ui, out: &mut Vec<Vec<u8>>) {
        use crate::band::{BASS, MELODY};
        if self.band.playing() {
            let r = ui.add(egui::Button::new(egui::RichText::new(if self.band.ending() { "■ Ending… stop now" } else { "■ Stop" }).size(20.0)).min_size(egui::vec2(110.0, 38.0))); self.mark("bandplay", r.rect);
            if r.clicked() { self.band.end(); }
        } else {
            let ready = !self.steps.is_empty() || crate::band::own_beat(self.band_style) || (self.bass_mine && self.band_parts[BASS].on && !self.bass_line.notes.is_empty()) || (self.band_parts[MELODY].on && !self.melody_line.notes.is_empty());
            let r = ui.add(egui::Button::new(egui::RichText::new("▶ Start").size(20.0)).min_size(egui::vec2(110.0, 38.0)));
            self.mark("bandplay", r.rect);
            if r.clicked() {
                // (no chords yet: four that always go together, in this key)
                if !ready { self.home = self.view; self.steps = [0, 4, 5, 3].iter().map(|&d| Step { chord: self.view.stacked(d, 3), beats: 4 }).collect(); self.band_end(); }
                self.playing = None; self.off_all(out); self.band.start(self.band_count_in);
            }
        }
    }
    /// Master sync: this computer's tempo, Start and Stop for every FM-1 plugged in.
    fn sync_button(&mut self, ui: &mut egui::Ui) {
        let (on, n) = (self.band.sync(), self.band.synced());
        let text = if !on { "Master sync: off".to_string() } else { match n { 0 => "Master sync: no FM-1 yet".into(), 1 => "Master sync: 1 FM-1".into(), n => format!("Master sync: {n} FM-1s") } };
        let b = egui::Button::new(egui::RichText::new(text).size(18.0).strong().color(if on { Color32::BLACK } else { Color32::from_gray(210) }))
            .fill(if !on { Color32::from_gray(62) } else if n > 0 { Color32::from_rgb(90, 220, 110) } else { Color32::from_rgb(255, 196, 40) }).min_size(egui::vec2(0.0, 38.0));
        let r = ui.add(b).on_hover_text("On: every FM-1 plugged into this computer starts, stops and keeps time with the band"); self.mark("sync", r.rect);
        if r.clicked() { self.band.set_sync(!on); }
    }

    /// Bandleader's window.
    pub fn band_ui(&mut self, ui: &mut egui::Ui, out: &mut Vec<Vec<u8>>) {
        use crate::band::STYLES;
        if self.alone { self.fresh_rects(); let mut demo = std::mem::take(&mut self.demo); demo.run(self, out, std::path::Path::new(".")); self.demo = demo; }
        self.band_begin();
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
        ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
        ui.horizontal(|ui| {
            self.start_button(ui, out);
            ui.add_space(14.0);
            ui.label("Style");
            let r = egui::ComboBox::from_id_salt("band-style").width(120.0).selected_text(STYLES[self.band_style]).show_ui(ui, |ui| {
                for i in crate::band::LISTED { ui.selectable_value(&mut self.band_style, i, STYLES[i]); }
            });
            self.mark("bandstyle", r.response.rect);
            ui.add_space(14.0);
            ui.label("Tempo");
            ui.add(egui::DragValue::new(&mut self.bpm).range(40..=220));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.sync_button(ui));
        });
        if self.band.sync() {
            ui.label(egui::RichText::new("On each FM-1 with SLOOP: GLO > SYSTEM > SYNC = USB. Other firmwares follow only if they listen to an outside clock.").size(15.0).color(Color32::from_gray(185)));
        }
        if let Some(e) = &self.band.error { ui.label(egui::RichText::new(e).color(Color32::from_rgb(255, 196, 40))); }
        ui.add_space(4.0);
        self.songs_ui(ui, out);
        ui.add_space(8.0);
        ui.horizontal(|ui| for (i, t) in TABS.iter().enumerate() {
            let on = self.band_tab == i;
            let b = egui::Button::new(egui::RichText::new(*t).size(19.0).color(if on { Color32::BLACK } else { Color32::from_gray(215) })).fill(if on { Color32::from_rgb(255, 196, 40) } else { Color32::from_gray(50) }).min_size(egui::vec2(120.0, 38.0));
            let r = ui.add(b); self.mark(format!("tab{i}"), r.rect);
            if r.clicked() { self.band_tab = i; }
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("band-tab", self.band_tab)).show(ui, |ui| match self.band_tab {
            0 => self.plays_on(ui),
            1 => self.drums_ui(ui),
            2 => {
                ui.horizontal(|ui| {
                    let r = ui.selectable_value(&mut self.bass_mine, false, "The style's bass line"); self.mark("bassstyle", r.rect);
                    let r = ui.selectable_value(&mut self.bass_mine, true, "My own"); self.mark("bassmine", r.rect);
                });
                if self.bass_mine { self.line_ui(ui, 0); } else { ui.label(egui::RichText::new("The bass player follows your chords in this style. Pick My own to draw the line yourself, or press Bass beside Record and play it.").color(Color32::from_gray(185))); }
            }
            3 => {
                let p = &mut self.band_parts[crate::band::MELODY];
                if !p.on { ui.horizontal(|ui| { ui.label("The melody is off."); if ui.button("Turn it on").clicked() { p.on = true; } }); }
                self.line_ui(ui, 1);
            }
            _ => self.feel_ui(ui),
        });
        if self.alone { self.demo.paint(ui, &self.rects); }
        self.band_end();
    }
    /// The film script's own commands for this window (chords_demo.rs); the name of what was pressed, for its gold ring.
    pub(crate) fn film(&mut self, w: &[&str]) -> Option<String> {
        use crate::filmstrip::{Done, Strip, Tab};
        let num = |i: usize| w.get(i).and_then(|s| s.parse::<i64>().ok());
        let part = num(1).unwrap_or(0).clamp(0, 3) as usize;
        let fx = w.contains(&"fx");
        match w[0] {
            "song" => { self.open_song(&w[1..].join(" ")); return Some("songopen".into()); }
            "tab" => { self.band_tab = num(1)?.clamp(0, 4) as usize; return Some(format!("tab{}", self.band_tab)); }
            "chords" => self.steps = w[1..].iter().filter_map(|n| self.home.palette().into_iter().flat_map(|p| p.1).find(|c| c.name() == *n)).map(|chord| Step { chord, beats: 4 }).collect(),
            "part" => { self.band_parts[part].on = w.get(2) == Some(&"on"); return Some(format!("part{}", crate::band::PARTS[part])); }
            "strip" => {
                let tab = if fx { Tab::Effects } else if w.contains(&"mine") { Tab::Mine } else { Tab::Own };
                self.strip = Some(Strip::new(part, tab, None));
            }
            "place" => { self.band_parts[part].place = if w.contains(&"fm1") { crate::band::Place::Fm1 } else { crate::band::Place::Computer }; self.band_parts[part].channel = num(3).unwrap_or(0) as u8; self.film_row = Some(part); return Some(format!("on{}", crate::band::PARTS[part])); }
            "show" => { let s = self.strip.as_mut()?; let i = s.find(s.part, &w[1..].join(" "))?; s.show(i); s.paused = true; }
            "use" => { let s = self.strip.take()?; if let Some(f) = s.lit() { self.used(s.part, s.drum, Done::Use(f)); } }
            "shut" => self.strip = None,
            "toslot" => { let s = self.strip.as_ref()?; let f = s.lit()?; self.to_slot = crate::filmstrip::for_slot(&f).map(|x| (x, crate::filmstrip::name(s.part, 0, &f))); return Some("toslot".into()); }
            "tape" => if w.get(1) == Some(&"on") { self.band.tape(None); } else { self.band.tape(Some(std::path::Path::new(&w[1..].join(" ")))); },
            "start" => { self.off_all(&mut vec![]); self.band_end(); self.band.start(false); return Some("bandplay".into()); }
            "tile" => {
                self.film_row = Some(part);
                let i = num(2)? as usize;
                let v = if fx { &mut self.rows[part].effects } else { &mut self.rows[part].sounds };
                let t = v.get_mut(i)?;
                match *w.last()? { "on" => t.on = true, "off" => t.on = false, n => t.vol = n.parse::<u8>().ok()?.min(100) }
                return Some(format!("tile{part}{}{i}", if fx { "fx" } else { "" }));
            }
            "loud" => self.band.set_volume(part, num(2)?),
            "effect" => self.band.set_effect(part, num(2)?),
            "room" => self.band.set_room(part, num(2)?),
            "sync" => { self.band.set_sync(w.get(1) == Some(&"on")); return Some("sync".into()); }
            "end" => { self.band.end(); return Some("bandplay".into()); }
            "copybeat" => { self.copy_beat(); return Some("gstyle".into()); }
            "hit" => { let (r, s, v) = (part.max(num(1)? as usize).min(5), num(2)? as usize % 64, num(3).unwrap_or(96)); self.groove[r][s] = v as u8; return Some(format!("g{r}-{}", s % 16)); }
            _ => {}
        }
        None
    }
    fn drums_ui(&mut self, ui: &mut egui::Ui) {
        use crate::band::GROOVE_ROWS;
        ui.horizontal(|ui| {
            for (n, t) in [(8, "My groove"), (9, "Euclid")] { let r = ui.selectable_value(&mut self.band_style, n, t); self.mark(format!("drums{n}"), r.rect); }
            ui.add_space(20.0);
            ui.label("Drum fill every");
            for (n, t) in [(4u8, "4 bars"), (8, "8 bars"), (0, "Never")] { let r = ui.selectable_value(&mut self.band_fills, n, t); self.mark(format!("fills{n}"), r.rect); }
        });
        if !crate::band::own_beat(self.band_style) { ui.label(egui::RichText::new(format!("The drummer plays {}. Pick My groove to make your own beat.", crate::band::STYLES[self.band_style])).color(Color32::from_gray(185))); }
        if self.band_style == 8 { self.groove_ui(ui); }
        if self.band_style == 9 {
            ui.label(egui::RichText::new("Euclid: each drum's hits spread as evenly as they go round a circle of 16 steps; turn the circle to move the accent").size(16.0).color(Color32::from_gray(170)));
            for line in 0..2 { ui.horizontal(|ui| {
                for (row, (name, _)) in GROOVE_ROWS.iter().enumerate().skip(line * 3).take(3) {
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        let (h, r) = self.euclid[row];
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(110.0, 110.0), Sense::hover());
                        let c = rect.center();
                        let rad = 46.0;
                        let p = ui.painter();
                        p.circle_stroke(c, rad, Stroke::new(1.0, Color32::from_gray(80)));
                        let pat = crate::band::euclid(h, r);
                        let pt = |i: usize| c + egui::vec2((i as f32 / 16.0 * std::f32::consts::TAU).sin(), -(i as f32 / 16.0 * std::f32::consts::TAU).cos()) * rad;
                        let hits: Vec<egui::Pos2> = (0..16).filter(|&i| pat[i]).map(pt).collect();
                        if hits.len() >= 2 { let mut ring = hits.clone(); ring.push(hits[0]); p.add(egui::Shape::line(ring, Stroke::new(2.0, Color32::from_rgb(214, 132, 52)))); }
                        for i in 0..16 { p.circle_filled(pt(i), if pat[i] { 4.0 } else { 2.0 }, if pat[i] { Color32::from_rgb(255, 196, 40) } else { Color32::from_gray(90) }); }
                        p.text(c, egui::Align2::CENTER_CENTER, format!("{h}"), FontId::proportional(24.0), Color32::WHITE);
                        let mut hh = h as i32; let mut rr = r as i32;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(*name).size(16.0));
                            let m = ui.button("−"); self.mark(format!("eu-{row}"), m.rect);
                            if m.clicked() { hh = (hh - 1).max(0); }
                            let pl = ui.button("+"); self.mark(format!("eu+{row}"), pl.rect);
                            if pl.clicked() { hh = (hh + 1).min(16); }
                            let t = ui.button("↻").on_hover_text("Turn the pattern one step"); self.mark(format!("eut{row}"), t.rect);
                            if t.clicked() { rr = (rr + 1) % 16; }
                        });
                        self.euclid[row] = (hh as u8, rr as u8);
                    });
                }
            }); }
                }
    }
    fn feel_ui(&mut self, ui: &mut egui::Ui) {
        let grey = Color32::from_gray(185);
        let r = ui.checkbox(&mut self.band_people, "Like real players"); self.mark("people", r.rect);
        ui.label(egui::RichText::new("No two bars quite the same, and a real ending when you press Stop.").size(15.0).color(grey));
        ui.add_space(10.0);
        let r = ui.checkbox(&mut self.band_smooth, "Smooth chords"); self.mark("smoothchords", r.rect);
        ui.label(egui::RichText::new("Each chord moves to the nearest notes, as a pianist's hand does.").size(15.0).color(grey));
        ui.add_space(10.0);
        ui.checkbox(&mut self.band_count_in, "Count in");
        ui.label(egui::RichText::new("One bar of sticks before the band starts.").size(15.0).color(grey));
        ui.add_space(10.0);
        ui.horizontal(|ui| { ui.label("Timing"); ui.spacing_mut().slider_width = 300.0; ui.add(crate::proslider::ProSlider::new(&mut self.band_delay, -150..=150).suffix(" ms")); });
        ui.label(egui::RichText::new("If the FM-1 or your other gear sounds early or late against this computer, move this.").size(15.0).color(grey));
    }

    /// Every frame, before the page: what was kept, and the keys played in.
    fn band_begin(&mut self) { self.read_band(); self.played_in(); }
    /// Every frame, after it: what the band plays (it reads it on the beat), and its sounds.
    fn band_end(&mut self) {
        if !crate::band::own_beat(self.band_style) { self.band_feel = self.band_style; }
        use crate::tiles::Frame;
        let (rows, full) = self.playing_rows();
        let shelf = crate::shelf::items();
        let mut files: Vec<String> = rows.iter().chain(&self.rows).flat_map(|r| &r.sounds).filter_map(|t| match &t.what {
            Frame::File(f) => Some(f.clone()),
            Frame::Plug { id, .. } => shelf.iter().find(|i| i.what.id == *id).and_then(|i| if let crate::shelf::Heard::Notes(p) = &i.heard { Some(p.to_string_lossy().to_string()) } else { None }),
            _ => None,
        }).collect();
        if let Some(s) = &self.strip { files.extend(s.near()); }
        self.band.read(&files);
        self.band.only(&files);
        self.band.set_song(self.song());
        self.band.set_rows(&rows, crate::band::usual(self.band_feel), full);
        for (id, state) in self.band.closed() { self.keep_settings(id, state); }
        self.band.look(self.fm1_port.as_deref(), &self.band_parts);
        self.band.keep();
        if self.drawing.is_none() { self.keep_band(false); }
    }
    fn keep_settings(&mut self, id: u64, state: String) { for t in self.rows.iter_mut().flat_map(|r| &mut r.sounds) { if t.id == id { t.state = state.clone(); } } }
    /// The plug-ins' sounds as they are now, to go with the song.
    fn read_plugs(&mut self) {
        let ids: Vec<u64> = self.rows.iter().flat_map(|r| &r.sounds).filter(|t| matches!(t.what, crate::tiles::Frame::Plug { .. })).map(|t| t.id).collect();
        for id in ids { if let Some(s) = self.band.settings(id) { self.keep_settings(id, s); } }
    }

    /// What's on each row now: with the film strip open, the sound or effect in its light; and the row whose effect is tried.
    fn playing_rows(&self) -> ([crate::tiles::Row; 4], Option<usize>) {
        let mut rows = self.rows.clone();
        let Some((part, t)) = self.strip.as_ref().and_then(|s| Some((s.part, s.trying()?))) else { return (rows, None) };
        if matches!(t.what, crate::tiles::Frame::Fx(_)) { rows[part] = rows[part].with(t); return (rows, Some(part)); }
        // (a sound is heard alone; one drum, with the other drums)
        if t.drum.is_some() { rows[part] = rows[part].with(t); } else { for s in &mut rows[part].sounds { if s.drum.is_none() { s.on = false; } } rows[part].sounds.push(t); }
        (rows, None)
    }
    /// The song as it is.
    fn song(&self) -> crate::band::Song {
        use crate::band::DRUMS;
        // (played in with no drums to hear: a stick on each beat)
        let click = self.take.is_some() && (!self.band_parts[DRUMS].on || self.band_style == 8 && self.groove.iter().all(|r| r[..self.groove_bars as usize * 16].iter().all(|v| *v == 0)));
        crate::band::Song {
            steps: self.steps.clone(), bpm: self.bpm, inversion: self.inversion, octave: self.octave, style: self.band_style, feel: self.band_feel,
            parts: self.band_parts.clone(), bass_line: self.bass_mine.then(|| self.bass_line.clone()), melody: self.melody_line.clone(), key: self.home,
            people: self.band_people, fills: self.band_fills, smooth: self.band_smooth,
            groove: self.groove, groove_bars: self.groove_bars, quiet: self.quiet.clone(), click, fm1_delay: self.band_delay, euclid: self.euclid,
        }
    }

    /// The song's name, Save, Open, New and Delete.
    fn songs_ui(&mut self, ui: &mut egui::Ui, out: &mut Vec<Vec<u8>>) {
        // (a plug-in's settings can be long: not compared every frame)
        let changed = match self.song_changed { Some((t, c)) if t.elapsed() < Duration::from_millis(400) => c, _ => { let c = self.changed(); self.song_changed = Some((Instant::now(), c)); c } };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Song").strong());
            let r = ui.add(egui::TextEdit::singleline(&mut self.song_name).hint_text("Name your song").desired_width((ui.available_width() - 900.0).clamp(150.0, 300.0))); self.mark("songname", r.rect);
            let r = ui.add_enabled(song_file(&self.song_name).is_some() && (changed || self.song_name != self.song_open), egui::Button::new("Save")).on_hover_text("Keeps the chords, tempo, drums, lines and sounds"); self.mark("songsave", r.rect);
            if r.clicked() { self.save_song(false); }
            let r = egui::ComboBox::from_id_salt("open-song").width(70.0).selected_text("Open").show_ui(ui, |ui| {
                let all = song_list();
                if all.is_empty() { ui.label("No songs saved yet"); }
                all.into_iter().find(|n| ui.selectable_label(*n == self.song_open, n).clicked())
            });
            self.mark("songopen", r.response.rect);
            if let Some(n) = r.inner.flatten() { if changed { self.song_ask = Some(Ask::Open(n)); } else { self.open_song(&n); } }
            let r = ui.button("New"); self.mark("songnew", r.rect);
            if r.clicked() { if changed { self.song_ask = Some(Ask::New); } else { self.new_song(); } }
            if !self.song_open.is_empty() { let r = ui.button("Delete"); self.mark("songdelete", r.rect); if r.clicked() { self.song_ask = Some(Ask::Delete); } }
            ui.add_space(18.0);
            self.record_ui(ui, out);
        });
        self.recording_ui(ui);
        if let Some(ask) = self.song_ask.clone() {
            let (text, yes, no) = match &ask {
                Ask::Open(_) | Ask::New => ("Save the song you have now first?".to_string(), "Save it", Some("Don't save")),
                Ask::Replace => (format!("You already have a song called {}. Replace it?", song_file(&self.song_name).unwrap_or_default()), "Replace", None),
                Ask::Delete => (format!("Delete {}?", self.song_open), "Delete", None),
            };
            ui.label(egui::RichText::new(text).size(15.0).color(Color32::from_rgb(255, 196, 40)));
            ui.horizontal(|ui| {
                let y = ui.button(yes); self.mark("askyes", y.rect);
                let n = no.map(|n| { let r = ui.button(n); self.mark("askno", r.rect); r.clicked() }).unwrap_or(false);
                if ui.button("Cancel").clicked() { self.song_ask = None; }
                if y.clicked() {
                    self.song_ask = None;
                    match &ask {
                        Ask::Replace => { self.save_song(true); }
                        Ask::Delete => self.delete_song(),
                        _ if song_file(&self.song_name).is_none() => self.song_says = "Type a name for it, then press Save.".into(),
                        // (not saved: its name is another song's, and that's asked)
                        _ => if self.save_song(false) { if let Ask::Open(n) = &ask { self.open_song(n); } else { self.new_song(); } }
                    }
                } else if n {
                    self.song_ask = None;
                    if let Ask::Open(n) = &ask { self.open_song(n); } else { self.new_song(); }
                }
            });
        }
        if !self.song_says.is_empty() { ui.label(egui::RichText::new(&self.song_says).size(13.0).color(Color32::from_gray(180))); }
    }

    /// What's in a song: the band's choices, without this computer's timing.
    fn song_json(&self) -> String {
        let mut v = self.band_json();
        if let Some(o) = v.as_object_mut() { for k in ["delay", "song", "folder", "sync"] { o.remove(k); } }
        v.to_string()
    }
    fn changed(&self) -> bool {
        let now = self.song_json();
        now != self.song_saved && !(self.song_open.is_empty() && now == Chords::default().song_json())
    }
    /// Writes the song under its name; false when it isn't written (another has that name: asked first).
    fn save_song(&mut self, replace: bool) -> bool {
        let (Some(name), Some(d)) = (song_file(&self.song_name), songs_dir()) else { return false };
        self.song_changed = None;
        let f = d.join(format!("{name}.json"));
        if !replace && name != self.song_open && f.exists() { self.song_ask = Some(Ask::Replace); return false; }
        self.read_plugs();
        let s = self.song_json();
        // (beside it first, then in its place: never half a song)
        let part = d.join(format!("{name}.part"));
        match std::fs::create_dir_all(&d).and_then(|_| std::fs::write(&part, &s)).and_then(|_| std::fs::rename(&part, &f)) {
            Ok(()) => { self.song_says = format!("Saved: {name}"); self.song_name = name.clone(); self.song_open = name; self.song_saved = s; true }
            Err(e) => { self.song_says = format!("Couldn't save it: {e}"); false }
        }
    }
    fn open_song(&mut self, name: &str) {
        let got = songs_dir().and_then(|d| std::fs::read_to_string(d.join(format!("{name}.json"))).ok()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).filter(|v| v.is_object());
        let Some(v) = got else { self.song_says = format!("Couldn't read {name}"); return };
        self.fresh(&v);
        self.song_name = name.into(); self.song_open = name.into();
        self.song_saved = self.song_json();
        self.song_says = format!("Opened: {name}");
    }
    fn new_song(&mut self) {
        self.fresh(&serde_json::json!({}));
        self.song_name.clear(); self.song_open.clear(); self.song_says.clear();
        self.song_saved = self.song_json();
    }
    /// Everything as in a new song, then what `v` holds.
    fn fresh(&mut self, v: &serde_json::Value) {
        self.stop_take();
        self.before = None;
        self.strip = None; self.song_changed = None;
        self.band.stop();
        let mut base = Chords::default().band_json();
        if let Some(o) = base.as_object_mut() { o.remove("delay"); o.remove("sync"); }
        self.take_band(&base);
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() { o.remove("delay"); o.remove("sync"); }
        self.take_band(&v);
        self.view = self.home;
    }
    fn delete_song(&mut self) {
        let Some(d) = songs_dir() else { return };
        // (kept in a folder of its own, not destroyed)
        let bin = d.join("Deleted");
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        match std::fs::create_dir_all(&bin).and_then(|_| std::fs::rename(d.join(format!("{}.json", self.song_open)), bin.join(format!("{} {secs}.json", self.song_open)))) {
            Ok(()) => { let n = std::mem::take(&mut self.song_open); self.song_name.clear(); self.song_saved.clear(); self.song_says = format!("Deleted: {n}. It's still on the screen until you open another or press New."); }
            Err(e) => self.song_says = format!("Couldn't delete it: {e}"),
        }
    }

    /// Record: play a part on the keys and the band keeps it.
    fn record_ui(&mut self, ui: &mut egui::Ui, out: &mut Vec<Vec<u8>>) {
        use crate::band::{BASS, DRUMS, MELODY};
        {
            ui.label(egui::RichText::new("Record").strong());
            for (part, name) in [(DRUMS, "Drums"), (BASS, "Bass"), (MELODY, "Melody")] {
                let on = self.take.as_ref().is_some_and(|t| t.part == part);
                let b = egui::Button::new(if on { format!("■ Stop {name}") } else { name.to_string() }).fill(if on { Color32::from_rgb(190, 40, 40) } else { Color32::from_rgb(90, 36, 36) });
                let r = ui.add(b).on_hover_text("Press it, wait for the count-in, and play: what you play is kept, moved to the beat");
                self.mark(format!("rec{part}"), r.rect);
                if r.clicked() { if on { self.stop_take(); } else { self.start_take(part, out); } }
            }
            let r = ui.add_enabled(self.before.is_some() && self.take.is_none(), egui::Button::new("Undo")).on_hover_text("Takes off what you last played in"); self.mark("recundo", r.rect);
            if r.clicked() { if let Some(b) = self.before.take() { self.groove = b.groove; self.groove_bars = b.groove_bars; self.band_style = b.style; self.bass_line = b.bass; self.bass_mine = b.bass_mine; self.melody_line = b.melody; } }
        }
    }
    /// While it's recording: what to do, and how much came.
    fn recording_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(t) = &self.take {
            let counting = self.band.step().is_none();
            let text = match (counting, t.part == crate::band::DRUMS) {
                (true, _) => "Get ready: 1, 2, 3, 4…".to_string(),
                (_, true) => format!("Recording. C kick, D snare, E clap, F hat, G open hat, A ride. Hits so far: {}", t.got),
                _ => format!("Recording, one note at a time. It goes round, so you can play over it. Notes so far: {}", t.got),
            };
            ui.label(egui::RichText::new(text).size(16.0).color(Color32::from_rgb(255, 120, 110)));
            ui.ctx().request_repaint();
        }
    }
    fn start_take(&mut self, part: usize, out: &mut Vec<Vec<u8>>) {
        use crate::band::{BASS, DRUMS};
        self.stop_take();
        self.before = Some(Before { groove: self.groove, groove_bars: self.groove_bars, style: self.band_style, bass: self.bass_line.clone(), bass_mine: self.bass_mine, melody: self.melody_line.clone() });
        self.band_parts[part].on = true;
        if part == DRUMS { self.band_style = 8; } else {
            if part == BASS { self.bass_mine = true; }
            // (an empty line: room for four bars)
            let l = if part == BASS { &mut self.bass_line } else { &mut self.melody_line };
            if l.notes.is_empty() { l.bars = 4; }
        }
        self.quiet.clear();
        self.take = Some(Take { part, held: None, got: 0, kb: None });
        *crate::keys::TAP.lock().unwrap() = Some(vec![]);
        if !self.band.playing() {
            self.playing = None; self.off_all(out);
            self.band.set_song(self.song());
            self.band.start(true);
            if !self.band.playing() { self.stop_take(); self.before = None; }
        }
    }
    fn stop_take(&mut self) {
        self.let_key_go(Instant::now(), None);
        if self.take.take().is_some_and(|t| t.got == 0) { self.undo_nothing(); }
        *crate::keys::TAP.lock().unwrap() = None;
    }
    /// Nothing was played: everything as before, and nothing to undo.
    fn undo_nothing(&mut self) { if let Some(b) = self.before.take() { self.band_style = b.style; self.bass_mine = b.bass_mine; self.bass_line.bars = b.bass.bars; self.melody_line.bars = b.melody.bars; } }

    /// The held note gets its length, never past `upto` (the next note's step).
    fn let_key_go(&mut self, at: Instant, upto: Option<u8>) {
        let Some(t) = self.take.as_mut() else { return };
        let (part, Some((_, n, from, len))) = (t.part, t.held.take()) else { return };
        let mut steps = ((at.saturating_duration_since(from).as_secs_f64() / len.as_secs_f64()).round().clamp(1.0, 64.0)) as u8;
        if let Some(u) = upto.filter(|u| *u > n.at) { steps = steps.min(u - n.at); }
        let l = if part == crate::band::BASS { &mut self.bass_line } else { &mut self.melody_line };
        // (still there: not replaced since)
        if l.notes.iter().any(|o| o.at == n.at && o.row == n.row && o.off == n.off) { l.put(crate::line::Note { len: steps, ..n }); }
    }

    /// The keys played since the last frame go into the part being played in.
    fn played_in(&mut self) {
        if self.take.is_none() { return; }
        if !self.band.playing() { self.stop_take(); return; }
        let taps = crate::keys::TAP.lock().unwrap().as_mut().map(std::mem::take).unwrap_or_default();
        for t in taps { if let Some((k, len)) = self.band.when(t.at) { self.tap(t, k, len); } }
        if let Some(k) = self.band.step() {
            match self.take.as_ref().map(|t| t.part) {
                Some(crate::band::DRUMS) => self.groove_bar = (k / 16 % self.groove_bars as usize) as u8,
                Some(p) => { let w = (p != crate::band::BASS) as usize; let bars = if w == 0 { self.bass_line.bars } else { self.melody_line.bars }; self.line_bar[w] = (k / 16 % bars as usize) as u8; }
                None => {}
            }
        }
    }
    /// One key, down or up, nearest to 16th `k` of the song.
    fn tap(&mut self, t: crate::keys::Tap, k: u64, len: Duration) {
        use crate::band::{drum_key, Place, BASS, DRUMS, GROOVE_ROWS, LOW};
        let Some(take) = self.take.as_mut() else { return };
        let part = take.part;
        if t.fm1 {
            // what the FM-1 sends back: a keyboard's note that went to it, or the band's own
            if take.kb.is_some_and(|a| t.at.saturating_duration_since(a) < Duration::from_millis(60)) || t.on && self.band.echo(t.note, t.at) { return; }
        } else if t.on { take.kb = Some(t.at); }
        if part == DRUMS {
            if !t.on { return; }
            let Some(row) = drum_key(t.note, t.channel) else { return };
            take.got += 1;
            let vel = t.vel.clamp(30, 127);
            self.groove[row][(k % (self.groove_bars as u64 * 16)) as usize] = vel;
            self.quiet.push((DRUMS, GROOVE_ROWS[row].1, k));
            if !(self.band_parts[DRUMS].place == Place::Fm1 && t.fm1 && t.channel == 9) { let s = self.song(); self.band.sound(&s, DRUMS, GROOVE_ROWS[row].1, vel); }
        } else {
            if !t.on { if take.held.as_ref().is_some_and(|h| h.0 == t.note) { self.let_key_go(t.at, None); } return; }
            take.got += 1;
            // a bass stays low, wherever it's played
            let mut note = t.note as i32;
            if part == BASS { while note > 52 { note -= 12; } }
            let chord = crate::band::chord_on(&self.steps, &self.home, k);
            let (key, which) = (self.home, (part != BASS) as usize);
            let line = if part == BASS { &mut self.bass_line } else { &mut self.melody_line };
            let at = (k % line.steps() as u64) as u8;
            let (row, off) = crate::line::fit(note, [8, 15][which], line, &key, &chord, LOW[part]);
            let n = crate::line::Note { off, vel: t.vel.clamp(30, 127), ..crate::line::Note::new(at, 1, row) };
            self.let_key_go(t.at, Some(at));
            if part == BASS { &mut self.bass_line } else { &mut self.melody_line }.put(n);
            if let Some(take) = self.take.as_mut() { take.held = Some((t.note, n, t.at, len)); }
            self.quiet.push((part, 0, k));
            // (played on the FM-1, or through it: it sounded there already)
            if self.band_parts[part].place != Place::Fm1 { let s = self.song(); self.band.sound(&s, part, note.clamp(0, 127) as u8, n.vel); }
        }
        if self.quiet.len() > 64 { self.quiet.remove(0); }
    }

    /// My groove: six drums, 16 steps a bar, one to four bars.
    pub(crate) fn copy_beat(&mut self) { let b = crate::band::beat_of(self.band_feel); let at = self.groove_bar as usize * 16; for (row, r) in self.groove.iter_mut().zip(b) { row[at..at + 16].copy_from_slice(&r); } }
    fn groove_ui(&mut self, ui: &mut egui::Ui) {
        use crate::band::GROOVE_ROWS;
        ui.label(egui::RichText::new("My groove: click a step to add a hit, again for an accent, again to clear").size(15.0).color(Color32::from_gray(190)));
        ui.horizontal_wrapped(|ui| {
            ui.label("Bars");
            for n in 1..=4u8 {
                let r = ui.selectable_label(self.groove_bars == n, n.to_string()); self.mark(format!("gbars{n}"), r.rect);
                if r.clicked() {
                    // (the new bars start as the ones there, so the beat goes on)
                    let had = self.groove_bars as usize * 16;
                    for row in &mut self.groove { for s in had..n as usize * 16 { row[s] = row[s % had]; } }
                    self.groove_bars = n;
                }
            }
            if self.groove_bars > 1 {
                ui.separator(); ui.label("Show bar");
                for n in 0..self.groove_bars { let r = ui.selectable_value(&mut self.groove_bar, n, (n + 1).to_string()); self.mark(format!("gbar{n}"), r.rect); }
            }
        });
        self.groove_bar = self.groove_bar.min(self.groove_bars - 1);
        let first = self.groove_bar as usize * 16;
        ui.horizontal_wrapped(|ui| {
            if self.groove_bars > 1 {
                let r = ui.button(format!("Copy bar {} to the others", self.groove_bar + 1)); self.mark("gcopy", r.rect);
                if r.clicked() { for row in &mut self.groove { for s in 0..64 { row[s] = row[first + s % 16]; } } }
            }
            let r = ui.button(format!("Copy the {} beat", crate::band::STYLES[self.band_feel])).on_hover_text("Puts the drummer's beat in this bar, to change as you like"); self.mark("gstyle", r.rect);
            if r.clicked() { self.copy_beat(); }
            let r = ui.button(if self.groove_bars > 1 { "Clear this bar" } else { "Clear" }); self.mark("gclear", r.rect);
            if r.clicked() { for row in &mut self.groove { row[first..first + 16].fill(0); } }
        });
        let now = self.band.step().map(|k| k % (self.groove_bars as usize * 16));
        let w = ((ui.available_width() - 90.0) / 16.0 - 2.0).clamp(20.0, 48.0);
        for (row, (name, _)) in GROOVE_ROWS.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_sized([84.0, 32.0], egui::Label::new(egui::RichText::new(*name).size(16.0)));
                for st in 0..16 {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::click());
                    self.mark(format!("g{row}-{st}"), r);
                    let v = self.groove[row][first + st];
                    let fill = match v { 0 => if st % 4 == 0 { Color32::from_gray(70) } else { Color32::from_gray(45) }, 1..=100 => Color32::from_rgb(214, 132, 52), _ => Color32::from_rgb(255, 196, 40) };
                    ui.painter().rect_filled(r.shrink(1.0), 3.0, fill);
                    if now == Some(first + st) { ui.painter().rect_stroke(r, 3.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside); }
                    if resp.clicked() { self.groove[row][first + st] = match v { 0 => 96, 1..=100 => 118, _ => 0 }; }
                }
            });
        }
    }

    /// Each instrument: on or off, where it plays, its Loudness, Effects and Room, and its sounds and effects as icons.
    fn plays_on(&mut self, ui: &mut egui::Ui) {
        use crate::band::{Place, PARTS};
        use crate::proslider::ProSlider;
        let outputs = self.band.outputs.clone();
        let (grey, amber) = (Color32::from_gray(190), Color32::from_rgb(255, 196, 40));
        for (i, name) in PARTS.iter().enumerate() {
            let row = egui::Frame::new().fill(Color32::from_gray(36)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // one row a player: who and where on the left, its sounds in the middle, its sliders on the right
                const LEFT: f32 = 158.0;
                const RIGHT: f32 = 268.0;
                let computer = self.band_parts[i].place == Place::Computer;
                let middle = (ui.available_width() - LEFT - RIGHT - 2.0 * ui.spacing().item_spacing.x).max(200.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(LEFT, 100.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        ui.set_width(LEFT);
                        ui.add_space(8.0);
                        let p = &mut self.band_parts[i];
                        let r = ui.checkbox(&mut p.on, egui::RichText::new(*name).size(21.0).strong());
                        self.rects.entry(format!("part{name}")).or_insert(r.rect);
                        let gone = matches!(&p.place, Place::Gear(n) if !outputs.contains(n));
                        let text = match &p.place { Place::Computer => "Computer".to_string(), Place::Fm1 => "FM-1".into(), Place::Gear(n) if gone => format!("{n}: unplugged"), Place::Gear(n) => n.clone() };
                        let mut shown = egui::RichText::new(text); if gone { shown = shown.color(amber); }
                        let r = egui::ComboBox::from_id_salt(("plays-on", i)).width(138.0).truncate().selected_text(shown).show_ui(ui, |ui| {
                            ui.selectable_value(&mut p.place, Place::Computer, "Computer");
                            ui.selectable_value(&mut p.place, Place::Fm1, "FM-1");
                            if !outputs.is_empty() { ui.separator(); }
                            for o in &outputs { ui.selectable_value(&mut p.place, Place::Gear(o.clone()), o); }
                        });
                        self.rects.entry(format!("on{name}")).or_insert(r.response.rect);
                    });
                    ui.allocate_ui_with_layout(egui::vec2(if computer { middle } else { middle + RIGHT }, 100.0), egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true), |ui| {
                        if computer {
                            ui.set_width(middle);
                            self.tiles_ui(ui, i, false);
                            ui.add_space(14.0);
                            self.tiles_ui(ui, i, true);
                        } else {
                            ui.add_space(8.0);
                            let p = &mut self.band_parts[i];
                            let usual = if p.place == Place::Fm1 { if i == 0 { "Usual (10)".to_string() } else { "Usual".into() } } else { format!("Usual ({})", crate::band::channel(i, &crate::band::Part { channel: 0, ..p.clone() }, false) + 1) };
                            ui.label(egui::RichText::new("Channel").size(15.0).color(grey));
                            let r = egui::ComboBox::from_id_salt(("channel", i)).width(100.0).selected_text(if p.channel == 0 { usual.clone() } else { p.channel.to_string() }).show_ui(ui, |ui| {
                                ui.selectable_value(&mut p.channel, 0, usual.clone());
                                for c in 1..=16u8 { ui.selectable_value(&mut p.channel, c, c.to_string()); }
                            });
                            r.response.on_hover_text("The MIDI channel the other instrument listens to. On the FM-1, \"Usual\" is the track picked on it");
                            ui.label(egui::RichText::new("Its own knobs set its sound").size(15.0).color(grey));
                        }
                    });
                    if computer {
                        ui.allocate_ui_with_layout(egui::vec2(RIGHT, 100.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                            ui.add_space(4.0);
                            ui.spacing_mut().item_spacing.y = 6.0;
                            let fx = if self.rows[i].effects.is_empty() { crate::mix::EFFECTS[i] } else { "Effects" };
                            ui.spacing_mut().slider_width = 160.0;
                            let mut one = |ui: &mut egui::Ui, title: &str, mut v: i64, top: i64| ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(egui::vec2(84.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_min_width(84.0); ui.label(egui::RichText::new(title).size(15.0).color(grey)); });
                                ui.add(ProSlider::new(&mut v, 0..=top).show_value(false)).changed().then_some(v)
                            }).inner;
                            if let Some(v) = one(ui, "Loudness", self.band.volume(i), 127) { self.band.set_volume(i, v); }
                            if let Some(v) = one(ui, fx, self.band.effect(i), 100) { self.band.set_effect(i, v); }
                            if let Some(v) = one(ui, "Room", self.band.room(i), 100) { self.band.set_room(i, v); }
                        });
                    }
                });
                if computer {
                    if self.strip.as_ref().is_some_and(|s| s.part == i) { ui.add_space(8.0); let r = ui.scope(|ui| self.strip_ui(ui)).response.rect; if self.strip.as_ref().is_some_and(|s| s.opened.elapsed().as_millis() < 700) { ui.scroll_to_rect(r.expand(10.0), None); } }
                }
            }).response.rect;
            if self.film_row == Some(i) { self.film_row = None; ui.scroll_to_rect(row, None); }
            ui.add_space(2.0);
        }
    }

    /// An instrument's sounds, or its effects: an icon each, and one more to add another.
    fn tiles_ui(&mut self, ui: &mut egui::Ui, part: usize, fx: bool) {
        use crate::filmstrip::{draw, name, Strip, Tab};
        use crate::tiles::{Frame, Tile};
        const SIZE: egui::Vec2 = egui::vec2(126.0, 100.0);
        let usual = crate::band::usual(self.band_feel)[part];
        let list: Vec<Tile> = if fx { self.rows[part].effects.clone() } else { self.rows[part].sounds.clone() };
        let (green, amber) = (Color32::from_rgb(90, 220, 110), Color32::from_rgb(255, 196, 40));
        let mut act = None;
        let mut spots: Vec<Rect> = vec![];
        let moving = self.tile_drag.filter(|d| d.0 == part && d.1 == fx).map(|d| d.2);
        for t in &list {
            let (r, _) = ui.allocate_exact_size(SIZE, Sense::hover());
            self.mark(format!("tile{part}{}{}", if fx { "fx" } else { "" }, spots.len()), r);
            spots.push(r);
            let id = ui.id().with(("tile", t.id));
            let trouble = self.band.trouble.get(&t.id).cloned();
            let plug = matches!(t.what, Frame::Plug { .. });
            let top = ui.interact(Rect::from_min_size(r.min, egui::vec2(SIZE.x, 76.0)), id, Sense::click_and_drag());
            let bar = Rect::from_min_max(egui::pos2(r.min.x + 8.0, r.max.y - 17.0), egui::pos2(r.max.x - 8.0, r.max.y - 7.0));
            let vol = ui.interact(Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 24.0), r.max), id.with("vol"), Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(r, 10.0, Color32::from_gray(if t.on { 62 } else { 46 }));
            if moving == Some(t.id) { p.rect_stroke(r, 10.0, Stroke::new(2.5, amber), egui::StrokeKind::Inside); } else if top.hovered() { p.rect_stroke(r, 10.0, Stroke::new(1.5, Color32::from_gray(150)), egui::StrokeKind::Inside); }
            draw(p, Rect::from_min_max(r.min + egui::vec2(30.0, 8.0), egui::pos2(r.max.x - 28.0, r.min.y + 50.0)), part, usual, &t.what, &self.band, &self.guitars, t.on, if t.on { 1.0 } else { 0.0 });
            // on: a green tick; off: an empty ring
            let c = r.min + egui::vec2(16.0, 17.0);
            if t.on { p.circle_filled(c, 9.0, green); p.add(egui::Shape::line(vec![c + egui::vec2(-4.5, 0.0), c + egui::vec2(-1.0, 4.0), c + egui::vec2(5.0, -4.0)], Stroke::new(2.5, Color32::BLACK))); }
            else { p.circle_stroke(c, 8.0, Stroke::new(2.0, Color32::from_gray(140))); }
            let text = match t.drum { Some(d) => format!("{}: {}", crate::band::GROOVE_ROWS[d].0, name(part, usual, &t.what)), None => name(part, usual, &t.what) };
            let opening = plug && trouble.is_none() && self.band.playing() && !self.band.live(t.id);
            let (text, col) = if trouble.is_some() { ("Can't play it".to_string(), amber) } else if opening { ("Opening…".into(), amber) } else { (text, if t.on { Color32::WHITE } else { Color32::from_gray(150) }) };
            let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), FontId::proportional(14.0), col);
            job.wrap = egui::text::TextWrapping::truncate_at_width(SIZE.x - 14.0);
            let g = p.layout_job(job);
            p.galley(egui::pos2(r.center().x - g.size().x / 2.0, r.min.y + 55.0), g, col);
            p.rect_filled(bar, 5.0, Color32::from_gray(28));
            p.rect_filled(Rect::from_min_size(bar.min, egui::vec2(bar.width() * t.vol as f32 / 100.0, bar.height())), 5.0, if t.on { amber } else { Color32::from_gray(110) });
            if opening { ui.ctx().request_repaint(); }
            // taken off (the style's own stays when it's alone)
            if list.len() > 1 || fx || t.what != Frame::Usual {
                let b = Rect::from_center_size(egui::pos2(r.max.x - 15.0, r.min.y + 16.0), egui::vec2(28.0, 28.0));
                let x = ui.interact(b, id.with("x"), Sense::click()).on_hover_text("Take it off");
                let (c, s) = (b.center(), Stroke::new(2.0, if x.hovered() { Color32::WHITE } else { Color32::from_gray(160) }));
                ui.painter().line_segment([c + egui::vec2(-5.0, -5.0), c + egui::vec2(5.0, 5.0)], s); ui.painter().line_segment([c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, -5.0)], s);
                if x.clicked() { act = Some((t.id, Act::Off)); }
            }
            if plug && trouble.is_none() {
                let b = Rect::from_min_size(egui::pos2(r.center().x - 27.0, r.min.y + 28.0), egui::vec2(54.0, 24.0));
                if ui.put(b, egui::Button::new(egui::RichText::new("Open").size(14.0))).on_hover_text("Its own window, to pick its sound").clicked() { act = Some((t.id, Act::Window)); }
            }
            if vol.dragged() || vol.clicked() { if let Some(q) = vol.interact_pointer_pos() { act = Some((t.id, Act::Vol(((q.x - bar.min.x) / bar.width() * 100.0).round().clamp(0.0, 100.0) as u8))); } }
            if top.clicked() { act = Some((t.id, Act::Toggle)); }
            if top.drag_started() { self.tile_drag = Some((part, fx, t.id)); }
            vol.on_hover_text(format!("How loud: {}", t.vol));
            if !fx && part != crate::band::DRUMS { top.context_menu(|ui| {
                ui.label(format!("Octave {:+}", t.octave));
                if ui.button("An octave higher").clicked() { act = Some((t.id, Act::Octave(1))); ui.close_menu(); }
                if ui.button("An octave lower").clicked() { act = Some((t.id, Act::Octave(-1))); ui.close_menu(); }
            }); }
            let help = trouble.unwrap_or_else(|| format!("{text}. Click: on or off. Drag: move it.{}", if !fx && part != crate::band::DRUMS { " Right-click: octave." } else { "" }));
            if !top.dragged() { top.on_hover_text(help); }
        }
        // dragged: let go where the line is
        if let (Some(id), Some(q)) = (moving, ui.input(|i| i.pointer.interact_pos())) {
            let to = spots.iter().filter(|r| q.y > r.max.y || (q.y > r.min.y && q.x > r.center().x)).count();
            if let Some(r) = spots.get(to).or(spots.last()) { let x = if to < spots.len() { r.min.x - 5.0 } else { r.max.x + 5.0 }; ui.painter().line_segment([egui::pos2(x, r.min.y), egui::pos2(x, r.max.y)], Stroke::new(4.0, amber)); }
            if !ui.input(|i| i.pointer.any_down()) { act = Some((id, Act::Move(to))); self.tile_drag = None; }
        }
        // one more
        let (r, add) = ui.allocate_exact_size(egui::vec2(if fx { 92.0 } else { 88.0 }, SIZE.y), Sense::click());
        self.mark(format!("add{part}{}", if fx { "fx" } else { "" }), r);
        let open = self.strip.as_ref().is_some_and(|s| s.part == part && (s.tab == Tab::Effects) == fx);
        let c = if open { amber } else if add.hovered() { Color32::WHITE } else { Color32::from_gray(165) };
        let p = ui.painter();
        p.rect_stroke(r, 10.0, Stroke::new(if open { 2.5 } else { 1.5 }, c), egui::StrokeKind::Inside);
        let m = r.center() - egui::vec2(0.0, 12.0);
        p.line_segment([m - egui::vec2(11.0, 0.0), m + egui::vec2(11.0, 0.0)], Stroke::new(3.0, c)); p.line_segment([m - egui::vec2(0.0, 11.0), m + egui::vec2(0.0, 11.0)], Stroke::new(3.0, c));
        p.text(r.center() + egui::vec2(0.0, 24.0), Align2::CENTER_CENTER, if fx { "Effect" } else { "Sound" }, FontId::proportional(16.0), c);
        if add.on_hover_text(if fx { "Guitar players, tape, rooms: hear each on a strip of film, and click one" } else { "Hear the sounds on a strip of film, and click one: the band's, your instruments, or your own files" }).clicked() {
            let now = list.iter().find_map(|t| match t.what { Frame::Usual => Some(usual), Frame::Own(n) => Some(n), _ => None });
            self.strip = if open { None } else { Some(Strip::new(part, if fx { Tab::Effects } else { Tab::Own }, now)) };
        }
        let Some((id, act)) = act else { return };
        if matches!(act, Act::Window) {
            let title = list.iter().find(|t| t.id == id).map(|t| name(part, usual, &t.what)).unwrap_or_default();
            if !self.band.window(id, &title) { self.song_says = format!("{title} has no window of its own."); }
            return;
        }
        let v = if fx { &mut self.rows[part].effects } else { &mut self.rows[part].sounds };
        let Some(i) = v.iter().position(|t| t.id == id) else { return };
        match act {
            Act::Toggle => v[i].on = !v[i].on,
            Act::Vol(n) => v[i].vol = n,
            Act::Octave(d) => v[i].octave = (v[i].octave + d).clamp(-3, 3),
            Act::Move(to) => { let t = v.remove(i); let to = if to > i { to - 1 } else { to }; v.insert(to.min(v.len()), t); }
            _ => { v.remove(i); if !fx && !v.iter().any(|t| t.drum.is_none()) { v.insert(0, Tile::new(Frame::Usual, None)); } }
        }
    }
    fn strip_ui(&mut self, ui: &mut egui::Ui) {
        use crate::band::{CHORDS, MELODY};
        use crate::filmstrip::Done;
        let Some(mut strip) = self.strip.take() else { return };
        let song = self.song();
        // does the band play this part now? Else the strip plays a few notes itself
        let live = self.band.playing() && song.parts[strip.part].on && match strip.part { MELODY => !song.melody.notes.is_empty(), CHORDS => !song.steps.is_empty(), crate::band::BASS => !song.steps.is_empty() || song.bass_line.is_some(), _ => strip.drum.is_none() };
        match strip.ui(ui, &mut self.band, self.bpm, live, &mut self.sounds_folder, &self.guitars) {
            Done::No => self.strip = Some(strip),
            Done::Slot(f) => { self.to_slot = crate::filmstrip::for_slot(&f).map(|s| (s, crate::filmstrip::name(strip.part, 0, &f))); self.strip = Some(strip); }
            Done::Close => {}
            d => self.used(strip.part, strip.drum, d),
        }
    }
    /// A frame clicked on the strip goes on its row.
    fn used(&mut self, part: usize, drum: Option<usize>, d: crate::filmstrip::Done) {
        use crate::tiles::{Frame, Tile};
        let crate::filmstrip::Done::Use(f) = d else { return };
                let row = &mut self.rows[part];
                // (the first effect chosen: heard whole)
                if matches!(f, Frame::Fx(_)) && row.effects.is_empty() { self.band.set_effect(part, 100); }
                let fx = matches!(f, Frame::Fx(_));
                let mut t = Tile::new(f, drum.filter(|_| !fx));
                if fx { t.vol = 100; }
                *row = row.with(t);
    }

    /// Your own line on its grid: 0 the bass, 1 the melody. Click for a note, drag right to hold it, click it to take
    /// it off.
    fn line_ui(&mut self, ui: &mut egui::Ui, which: usize) {
        use crate::line::{pitch, row_name, Note};
        let (title, part, rows) = [("My bass line", crate::band::BASS, 8u8), ("My melody", crate::band::MELODY, 15)][which];
        let key = self.home;
        let chord = self.band.at().and_then(|i| self.steps.get(i)).or(self.steps.first()).map_or_else(|| key.stacked(0, 3), |s| s.chord.clone());
        ui.label(egui::RichText::new(format!("{title}: click for a note, drag right to hold it, click it again to take it off")).size(15.0).color(Color32::from_gray(190)));
        let (bar, line) = (&mut self.line_bar[which], if which == 0 { &mut self.bass_line } else { &mut self.melody_line });
        ui.horizontal_wrapped(|ui| {
            ui.label("Bars");
            for n in 1..=4u8 { if ui.selectable_label(line.bars == n, n.to_string()).clicked() { line.bars = n; } }
            if line.bars > 1 {
                ui.separator(); ui.label("Show bar");
                for n in 0..line.bars { ui.selectable_value(bar, n, (n + 1).to_string()); }
            }
        });
        *bar = (*bar).min(line.bars - 1);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut line.follow, "Follow the chords").on_hover_text("On: the line moves with each chord. Off: it plays the notes as you drew them");
            ui.label("Octave");
            if ui.small_button("−").clicked() { line.octave = (line.octave - 1).max(-2); }
            ui.label(format!("{:+}", line.octave));
            if ui.small_button("+").clicked() { line.octave = (line.octave + 1).min(2); }
            if ui.add_enabled(!line.notes.is_empty(), egui::Button::new("Clear")).clicked() { line.notes.clear(); }
        });
        let line = if which == 0 { &mut self.bass_line } else { &mut self.melody_line };
        let (names, h) = (44.0, if which == 0 { 22.0 } else { 18.0 });
        let w = ((ui.available_width().min(ui.clip_rect().width() - 16.0) - names - 2.0) / 16.0).clamp(18.0, 52.0);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(names + w * 16.0, h * rows as f32), Sense::click_and_drag());
        self.rects.entry(format!("line{which}")).or_insert(r);
        let first = self.line_bar[which] * 16;
        let cell = |step: u8, row: u8| Rect::from_min_size(egui::pos2(r.min.x + names + step as f32 * w, r.max.y - (row + 1) as f32 * h), egui::vec2(w, h));
        let find = |p: egui::Pos2| ((((p.x - r.min.x - names) / w).floor().clamp(0.0, 15.0)) as u8, ((r.max.y - p.y) / h).floor().clamp(0.0, rows as f32 - 1.0) as u8);
        let mut hear = None;
        // (the button itself, not egui's drag: that starts only after a few pixels)
        let (pressed, down, pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
        if let Some(p) = pos {
            if pressed && resp.contains_pointer() && p.x >= r.min.x + names {
                let (s, row) = find(p);
                let old = line.on_step(first + s).filter(|n| n.row == row);
                let n = old.unwrap_or(Note::new(first + s, 1, row));
                if old.is_none() { line.put(n); hear = Some(row); }
                self.drawing = Some(Drawing { which, note: n, was: old.is_some(), pressed: first + s, moved: false });
            } else if let Some(d) = self.drawing.as_mut().filter(|d| d.which == which && down) {
                let to = first + find(p).0;
                d.moved |= to != d.pressed;
                if d.moved {
                    // as far as the next note, never over it
                    let at = d.note.at;
                    let next = line.notes.iter().filter(|o| o.at > at).map(|o| o.at).min().unwrap_or(64);
                    line.put(Note { len: (to.max(at) - at + 1).min(next - at), ..d.note });
                }
            }
        }
        if let Some(d) = self.drawing.filter(|d| d.which == which && !down) {
            if d.was && !d.moved { line.take(d.note.at); }          // clicked, not stretched
            self.drawing = None;
        }
        // the picture
        let p = ui.painter();
        let now = self.band.step().map(|k| (k % line.steps() as usize) as u8);
        for row in 0..rows {
            let root = row % 7 == 0;
            p.text(egui::pos2(r.min.x + names - 6.0, cell(0, row).center().y), egui::Align2::RIGHT_CENTER, row_name(row, line, &key), FontId::proportional(14.0), if root { Color32::WHITE } else { Color32::from_gray(190) });
            for s in 0..16 {
                let lit = now == Some(first + s);
                p.rect_filled(cell(s, row).shrink(1.0), 2.0, Color32::from_gray(if lit { 105 } else if s % 4 == 0 { 66 } else { 44 } + if root { 10 } else { 0 }));
            }
        }
        let colour = if which == 0 { Color32::from_rgb(214, 132, 52) } else { Color32::from_rgb(90, 170, 250) };
        for n in line.notes.iter().filter(|n| n.at < first + 16 && n.at + n.len > first) {
            let (a, b) = (n.at.max(first) - first, (n.at + n.len).min(first + 16) - 1 - first);
            let sounding = now.is_some_and(|s| n.at <= s && s < n.at + n.len);
            let c = cell(a, n.row).union(cell(b, n.row)).shrink(1.5);
            p.rect_filled(c, 4.0, if sounding { Color32::from_rgb(255, 220, 90) } else { colour });
            // (played in, off its row: a sharp, a flat, or another octave)
            if n.off != 0 { p.text(c.left_center() + egui::vec2(3.0, 0.0), egui::Align2::LEFT_CENTER, if n.off % 12 != 0 { if n.off > 0 { "#" } else { "b" } } else if n.off > 0 { "^" } else { "v" }, FontId::proportional(13.0), Color32::BLACK); }
        }
        if let Some(row) = hear {
            let note = pitch(row, line, &key, &chord, crate::band::LOW[part]);
            let song = self.song();
            self.band.sound(&song, part, note, 100);
        }
    }

    /// The band's choices and lines, kept in the settings folder (band.json): read the first time, written a second
    /// after a change, and when the app closes.
    fn band_json(&self) -> serde_json::Value {
        use crate::band::Place;
        serde_json::json!({
            "style": self.band_style, "feel": self.band_feel, "people": self.band_people, "fills": self.band_fills, "smooth": self.band_smooth, "count_in": self.band_count_in, "delay": self.band_delay, "groove": self.groove.iter().map(|r| r[..self.groove_bars as usize * 16].to_vec()).collect::<Vec<_>>(), "groove_bars": self.groove_bars, "sync": self.band.sync(), "rows": self.rows.iter().map(|r| serde_json::json!({ "sounds": r.sounds.iter().map(|t| t.json()).collect::<Vec<_>>(), "effects": r.effects.iter().map(|t| t.json()).collect::<Vec<_>>() })).collect::<Vec<_>>(), "song": self.song_open,
            "loud": (0..4).map(|i| self.band.volume(i)).collect::<Vec<_>>(), "effects": (0..4).map(|i| self.band.effect(i)).collect::<Vec<_>>(), "room": (0..4).map(|i| self.band.room(i)).collect::<Vec<_>>(), "folder": self.sounds_folder,
            "steps": self.steps.iter().map(|s| serde_json::json!({ "root": s.chord.root, "tones": s.chord.tones, "beats": s.beats })).collect::<Vec<_>>(), "bpm": self.bpm, "key": [self.home.root as usize, self.home.mode], "inversion": self.inversion, "octave": self.octave, "bass_note": self.bass, "euclid": self.euclid,
            "bass_mine": self.bass_mine, "bass": self.bass_line.json(), "melody": self.melody_line.json(),
            "parts": self.band_parts.iter().map(|p| serde_json::json!({ "on": p.on, "channel": p.channel,
                "place": match &p.place { Place::Computer => "computer", Place::Fm1 => "fm1", Place::Gear(_) => "gear"}, "gear": if let Place::Gear(n) = &p.place { n.as_str() } else { "" } })).collect::<Vec<_>>(),
        })
    }
    fn take_band(&mut self, v: &serde_json::Value) {
        use crate::band::{Place, STYLES};
        use crate::tiles::{Frame, Tile};
        if let Some(s) = v["style"].as_u64() { self.band_style = (s as usize).min(STYLES.len() - 1); }
        self.band_feel = v["feel"].as_u64().map_or(if crate::band::own_beat(self.band_style) { 0 } else { self.band_style }, |f| (f as usize).min(STYLES.len() - 1));
        if let Some(b) = v["count_in"].as_bool() { self.band_count_in = b; }
        if let Some(b) = v["people"].as_bool() { self.band_people = b; }
        if let Some(b) = v["smooth"].as_bool() { self.band_smooth = b; }
        if let Some(n) = v["fills"].as_u64() { self.band_fills = if matches!(n, 0 | 4 | 8) { n as u8 } else { 4 }; }
        if let Some(d) = v["delay"].as_i64() { self.band_delay = d.clamp(-150, 150); }
        for r in 0..6 {
            // (a shorter one goes round)
            if let Some(a) = v["groove"][r].as_array().filter(|a| !a.is_empty()) { for s in 0..64 { if let Some(x) = a[s % a.len().min(64)].as_u64() { self.groove[r][s] = x.min(127) as u8; } } }
            if let (Some(h), Some(t)) = (v["euclid"][r][0].as_u64(), v["euclid"][r][1].as_u64()) { self.euclid[r] = (h.min(16) as u8, t.min(15) as u8); }
        }
        if v["groove"].is_array() { self.groove_bars = v["groove_bars"].as_u64().unwrap_or(1).clamp(1, 4) as u8; }
        if let Some(b) = v["sync"].as_bool() { self.band.set_sync(b); }
        if v["rows"].is_array() { for (i, row) in self.rows.iter_mut().enumerate() {
            let list = |k: &str| v["rows"][i][k].as_array().map(|a| a.iter().take(16).filter_map(Tile::read).collect::<Vec<_>>()).unwrap_or_default();
            *row = crate::tiles::Row { sounds: list("sounds").into_iter().filter(|t| !matches!(t.what, Frame::Fx(_))).collect(), effects: list("effects").into_iter().filter(|t| matches!(t.what, Frame::Fx(_))).collect() };
            if !row.sounds.iter().any(|t| t.drum.is_none()) { row.sounds.insert(0, Tile::new(Frame::Usual, None)); }
        } } else {
            // (kept by the first versions: one sound a part, and a kit)
            for d in 0..6 { if let Some(p) = v["kit"][d].as_str().filter(|p| !p.is_empty()) { self.rows[0] = self.rows[0].with(Tile::new(Frame::File(p.into()), Some(d))); } }
            for i in 0..4 {
                let q = &v["parts"][i];
                if let Some(n) = q["program"].as_u64() { self.rows[i] = self.rows[i].with(Tile::new(Frame::Own(n.min(127) as u8), None)); }
                if let (Some("sample"), Some(f)) = (q["place"].as_str(), q["gear"].as_str()) { self.rows[i] = self.rows[i].with(Tile::new(Frame::File(f.into()), None)); self.band_parts[i].place = Place::Computer; }
            }
        }
        if let Some(a) = v["steps"].as_array() {
            self.steps = a.iter().take(256).filter_map(|s| {
                let mut tones: Vec<u8> = s["tones"].as_array()?.iter().filter_map(|t| t.as_u64()).filter(|t| *t < 24).map(|t| t as u8).collect();
                tones.truncate(8);
                (!tones.is_empty()).then(|| Step { chord: Chord { root: (s["root"].as_u64().unwrap_or(0) % 12) as u8, tones }, beats: s["beats"].as_u64().unwrap_or(4).clamp(1, 16) as u32 })
            }).collect();
        }
        for i in 0..4 {
            if let Some(x) = v["loud"][i].as_i64() { self.band.set_volume(i, x); }
            if let Some(x) = v["effects"][i].as_i64() { self.band.set_effect(i, x); }
            if let Some(x) = v["room"][i].as_i64() { self.band.set_room(i, x); }
        }
        if let Some(f) = v["folder"].as_str() { self.sounds_folder = Some(f.into()); }
        if let Some(b) = v["bpm"].as_u64() { self.bpm = b.clamp(40, 220) as u32; }
        if let (Some(r), Some(m)) = (v["key"][0].as_u64(), v["key"][1].as_u64()) { self.home = Key { root: (r % 12) as u8, mode: (m as usize).min(MODES.len() - 1) }; }
        if let Some(i) = v["inversion"].as_u64() { self.inversion = i.min(3) as usize; }
        if let Some(o) = v["octave"].as_i64() { self.octave = o.clamp(-2, 2) as i8; }
        if let Some(b) = v["bass_note"].as_bool() { self.bass = b; }
        if let Some(b) = v["bass_mine"].as_bool() { self.bass_mine = b; }
        self.bass_line = crate::line::Line::read(&v["bass"], self.bass_line.clone());
        self.melody_line = crate::line::Line::read(&v["melody"], self.melody_line.clone());
        for (i, p) in self.band_parts.iter_mut().enumerate() {
            let q = &v["parts"][i];
            if let Some(b) = q["on"].as_bool() { p.on = b; }
            if let Some(c) = q["channel"].as_u64() { p.channel = c.min(16) as u8; }
            match (q["place"].as_str(), q["gear"].as_str()) { (Some("computer"), _) => p.place = Place::Computer, (Some("fm1"), _) => p.place = Place::Fm1, (Some("gear"), Some(n)) if !n.is_empty() => p.place = Place::Gear(n.into()), _ => {} }
        }
    }
    fn band_path() -> Option<std::path::PathBuf> { Some(dirs::config_dir()?.join(crate::SETTINGS_DIR).join("band.json")) }
    fn read_band(&mut self) {
        if self.band_kept.is_some() || cfg!(test) { return; }
        if let Some(v) = Self::band_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()) {
            self.take_band(&v);
            self.view = self.home;
            // the song that was open, and how it was saved
            if let Some(n) = v["song"].as_str().filter(|n| !n.is_empty()) {
                if let Some(s) = songs_dir().and_then(|d| std::fs::read_to_string(d.join(format!("{n}.json"))).ok()) { self.song_name = n.into(); self.song_open = n.into(); self.song_saved = s; }
            }
        }
        self.band_kept = Some(self.band_json().to_string());
    }
    pub fn keep_band(&mut self, now: bool) {
        if cfg!(test) || self.band_kept.is_none() || (!now && self.band_looked.is_some_and(|t| t.elapsed() < Duration::from_secs(1))) { return; }
        self.band_looked = Some(Instant::now());
        if now { self.read_plugs(); }
        let s = self.band_json().to_string();
        if self.band_kept.as_ref() == Some(&s) { return; }
        let Some(p) = Self::band_path() else { return };
        let _ = p.parent().map(std::fs::create_dir_all);
        if std::fs::write(p, &s).is_ok() { self.band_kept = Some(s); }
    }

    fn guide(&self, ui: &mut egui::Ui, down: &[u8]) {
        let w = ui.available_width().min(420.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(w, 70.0), Sense::hover());
        let p = ui.painter();
        // notes outside C3..B4 show on the key of the same name (low octave)
        let folded: Vec<u8> = down.iter().map(|&n| if (48..72).contains(&n) { n } else { 48 + n % 12 }).collect();
        let down = folded.as_slice();
        const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
        let n_white = 14;
        let kw = w / n_white as f32;
        let lit = |n: u8| -> Option<Color32> {
            if down.contains(&n) { return Some(role_colour(role(n, self.current.as_ref(), &self.home))); }
            if self.current.as_ref().is_some_and(|c| c.pcs().contains(&(n % 12))) { return Some(role_colour(Role::ChordTone).gamma_multiply(0.35)); }
            None
        };
        for i in 0..n_white {
            let n = 48 + 12 * (i / 7) as u8 + WHITE[i % 7];
            let k = Rect::from_min_size(r.min + egui::vec2(i as f32 * kw + 1.0, 0.0), egui::vec2(kw - 2.0, 70.0));
            p.rect_filled(k, 3.0, lit(n).unwrap_or(Color32::from_gray(235)));
        }
        for i in 0..n_white - 1 {
            if WHITE[i % 7] == 4 || WHITE[i % 7] == 11 { continue; }   // no black key after E or B
            let b = 48 + 12 * (i / 7) as u8 + WHITE[i % 7] + 1;
            let k = Rect::from_min_size(r.min + egui::vec2((i + 1) as f32 * kw - kw * 0.3, 0.0), egui::vec2(kw * 0.6, 42.0));
            p.rect_filled(k, 2.0, lit(b).unwrap_or(Color32::from_gray(30)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_is_drawn_with_the_mouse() {
        use crate::line::Note;
        let ctx = egui::Context::default();
        let mut c = Chords::default();
        c.bass_mine = true; c.band_tab = 2;
        c.band_parts[crate::band::MELODY].on = true;
        let frame = |c: &mut Chords, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 1400.0))), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { c.rects.clear(); let mut out = vec![]; c.band_ui(ui, &mut out); }); });
        };
        for p in &mut c.band_parts { p.place = crate::band::Place::Fm1; }      // (no FM-1: nothing sounds)
        for _ in 0..3 { frame(&mut c, vec![]); }
        let r = c.rect("line0").unwrap();
        let w = (r.width() - 44.0) / 16.0;
        let at = |step: f32, row: f32| egui::pos2(r.min.x + 44.0 + (step + 0.5) * w, r.max.y - (row + 0.5) * 22.0);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let go = |c: &mut Chords, from: egui::Pos2, to: egui::Pos2| {
            frame(c, vec![egui::Event::PointerMoved(from)]);
            frame(c, vec![button(from, true)]);
            if from != to { frame(c, vec![egui::Event::PointerMoved(to)]); }
            frame(c, vec![button(to, false)]);
            frame(c, vec![]);
        };
        go(&mut c, at(4.0, 2.0), at(4.0, 2.0));
        assert_eq!(c.bass_line.notes, [Note::new(4, 1, 2)]);
        go(&mut c, at(0.0, 0.0), at(9.0, 0.0));                                // held, up to the next note
        assert_eq!(c.bass_line.notes, [Note::new(0, 4, 0), Note::new(4, 1, 2)]);
        go(&mut c, at(4.0, 2.0), at(7.0, 5.0));                                // an old note made longer
        assert_eq!(c.bass_line.notes[1], Note::new(4, 4, 2));
        go(&mut c, at(6.0, 2.0), at(6.0, 2.0));                                // clicked: off
        assert_eq!(c.bass_line.notes, [Note::new(0, 4, 0)]);
        assert!(c.melody_line.notes.is_empty());
        // kept, and read again the same
        let v: serde_json::Value = serde_json::from_str(&c.band_json().to_string()).unwrap();
        c.band_parts[1] = crate::band::Part { on: false, place: crate::band::Place::Gear("Volca".into()), channel: 7 };
        c.rows[1] = c.rows[1].with(crate::tiles::Tile::new(crate::tiles::Frame::Own(40), None)).with(crate::tiles::Tile::new(crate::tiles::Frame::Fx(3), None));
        let v2 = c.band_json(); let mut d = Chords::default(); d.take_band(&v2);
        assert_eq!(d.band_json(), v2); assert_ne!(v, v2);
        d.take_band(&serde_json::json!({ "parts": 3, "style": 99, "groove": [[9999]], "bass": { "notes": [[200, 200, 200], "x"] } }));
    }
    #[test]
    fn icons_are_clicked_dragged_and_taken_off() {
        use crate::filmstrip::Tab;
        use crate::tiles::{Frame, Tile};
        let ctx = egui::Context::default();
        let mut c = Chords::default();
        let frame = |c: &mut Chords, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1060.0, 560.0))), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { c.rects.clear(); let mut out = vec![]; c.band_ui(ui, &mut out); }); });
        };
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let go = |c: &mut Chords, from: egui::Pos2, to: egui::Pos2| {
            frame(c, vec![egui::Event::PointerMoved(from)]); frame(c, vec![button(from, true)]);
            if from != to { for i in 1..=4 { frame(c, vec![egui::Event::PointerMoved(from + (to - from) * i as f32 / 4.0)]); } }
            frame(c, vec![button(to, false)]); frame(c, vec![]);
        };
        for p in &mut c.band_parts { p.place = crate::band::Place::Computer; }
        for _ in 0..3 { frame(&mut c, vec![]); }
        let at = |c: &Chords, k: &str| c.rect(k).unwrap().center();
        let q = at(&c, "add1fx"); go(&mut c, q, q);
        assert!(c.strip.as_ref().is_some_and(|s| s.part == 1 && s.tab == Tab::Effects), "+ Effect opens its strip");
        // (a quick click: all of it in one frame)
        c.strip = None; for _ in 0..2 { frame(&mut c, vec![]); }
        let q = at(&c, "add1fx"); frame(&mut c, vec![egui::Event::PointerMoved(q), button(q, true), button(q, false)]); let a = c.strip.is_some(); frame(&mut c, vec![]); frame(&mut c, vec![]);
        assert!(a && c.strip.is_some(), "a quick click: {a} {}", c.strip.is_some());
        let q = at(&c, "add1"); go(&mut c, q, q);
        assert!(c.strip.as_ref().is_some_and(|s| s.part == 1 && s.tab == Tab::Own), "+ Sound opens the sounds");
        c.strip = None;
        for n in [3, 5, 7] { c.rows[1] = c.rows[1].with(Tile::new(Frame::Fx(n), None)); }
        let order = |c: &Chords| c.rows[1].effects.iter().map(|t| t.what.clone()).collect::<Vec<_>>();
        for _ in 0..2 { frame(&mut c, vec![]); }
        let q = at(&c, "tile1fx1") - egui::vec2(0.0, 20.0); go(&mut c, q, q);
        assert!(!c.rows[1].effects[1].on && c.rows[1].effects[0].on, "clicked: off");
        let (a, b) = (at(&c, "tile1fx0") - egui::vec2(0.0, 20.0), c.rect("tile1fx2").unwrap().right_center() - egui::vec2(6.0, 20.0)); go(&mut c, a, b);
        assert_eq!(order(&c), [Frame::Fx(5), Frame::Fx(7), Frame::Fx(3)], "dragged to the end");
        let r = c.rect("tile1fx0").unwrap(); go(&mut c, r.left_bottom() + egui::vec2(100.0, -12.0), r.left_bottom() + egui::vec2(63.0, -12.0));
        assert!((45..=55).contains(&c.rows[1].effects[0].vol), "its volume: {}", c.rows[1].effects[0].vol);
        let q = r.right_top() + egui::vec2(-15.0, 16.0); go(&mut c, q, q);
        assert_eq!(order(&c), [Frame::Fx(7), Frame::Fx(3)], "taken off");
        let q = at(&c, "sync"); go(&mut c, q, q); assert!(c.band.sync()); c.band.set_sync(false);
    }
    #[test]
    fn played_in_and_kept() {
        use crate::band::{Place, BASS, DRUMS, MELODY};
        use crate::keys::Tap;
        let mut c = Chords::default();
        for p in &mut c.band_parts { p.place = Place::Fm1; }        // (no FM-1: nothing sounds)
        let t0 = Instant::now();
        let len = Duration::from_millis(100);
        let key = |on, note, ms: u64| Tap { at: t0 + Duration::from_millis(ms), fm1: false, on, channel: 0, note, vel: 88 };
        let take = |c: &mut Chords, part| { c.take = Some(Take { part, held: None, got: 0, kb: None }); };
        // drums on the last step of four bars, by the white keys; black keys do nothing
        c.groove = [[0; 64]; 6]; c.groove_bars = 4; c.band_style = 8;
        take(&mut c, DRUMS);
        c.tap(key(true, 62, 0), 63, len); c.tap(key(true, 61, 0), 5, len); c.tap(key(true, 60, 0), 64, len);
        assert_eq!((c.groove[1][63], c.groove[0][0]), (88, 88)); assert_eq!(c.groove.iter().flatten().filter(|v| **v > 0).count(), 2);
        // a melody: lengths as held, a note ends where the next starts, a black key stays one
        c.take = None; c.melody_line.bars = 2; take(&mut c, MELODY);
        c.tap(key(true, 64, 0), 32, len); c.tap(key(false, 64, 410), 36, len);
        c.tap(key(true, 66, 800), 40, len); c.tap(key(true, 67, 1000), 42, len); c.tap(key(false, 66, 1100), 43, len); c.tap(key(false, 67, 1300), 45, len);
        let m: Vec<(u8, u8)> = c.melody_line.notes.iter().map(|n| (n.at, n.len)).collect();
        assert_eq!(m, [(0, 4), (8, 2), (10, 3)]);
        let low = crate::band::LOW[MELODY];
        let heard: Vec<i32> = c.melody_line.notes.iter().map(|n| crate::line::pitch(n.row, &c.melody_line, &c.home, &c.home.stacked(0, 3), low) as i32 + n.off as i32).collect();
        assert_eq!(heard, [64, 66, 67]);
        // what the FM-1 sends back isn't played twice
        c.tap(Tap { fm1: true, ..key(true, 67, 1010) }, 42, len); assert_eq!(c.melody_line.notes.len(), 3);
        // a bass played high comes down
        c.take = None; c.bass_line.follow = false; take(&mut c, BASS);
        c.tap(key(true, 72, 0), 0, len); c.tap(key(false, 72, 90), 1, len);
        let n = c.bass_line.notes[0];
        assert_eq!(crate::line::pitch(n.row, &c.bass_line, &c.home, &c.home.stacked(0, 3), crate::band::LOW[BASS]) as i32 + n.off as i32, 48);
        c.take = None; c.before = None;

        // the song kept, opened again the same, never over another unasked
        let dir = songs_dir().unwrap(); let _ = std::fs::remove_dir_all(&dir);
        c.steps = vec![Step { chord: c.home.stacked(3, 4), beats: 2 }]; c.bpm = 133; c.rows[DRUMS] = c.rows[DRUMS].with(crate::tiles::Tile::new(crate::tiles::Frame::File("/x/clap.wav".into()), Some(2)));
        assert!(c.changed()); c.song_name = " My/song ".into(); assert!(c.save_song(false)); assert!(!c.changed()); assert_eq!(c.song_open, "My-song");
        let want = c.song_json();
        c.band_delay = 70;
        c.new_song(); assert!(c.steps.is_empty() && c.rows[DRUMS].sounds.len() == 1 && !c.changed()); assert_eq!(c.band_delay, 70);
        c.bpm = 77; c.song_name = "My-song".into(); assert!(!c.save_song(false)); assert!(c.song_ask == Some(Ask::Replace));
        c.open_song("My-song"); assert_eq!(c.song_json(), want); assert_eq!(c.bpm, 133); assert_eq!(c.groove[1][63], 88);
        assert_eq!(song_list(), ["My-song"]); c.delete_song(); assert!(song_list().is_empty()); assert_eq!(std::fs::read_dir(dir.join("Deleted")).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(song_file("../.."), Some("-..".into())); assert_eq!(song_file(" .. "), None);
    }
    #[test]
    fn c_major_triads() {
        let k = Key { root: 0, mode: 0 };
        let names: Vec<String> = (0..7).map(|d| k.stacked(d, 3).name()).collect();
        assert_eq!(names, ["C", "Dm", "Em", "F", "G", "Am", "Bdim"]);
        let romans: Vec<String> = (0..7).map(|d| k.stacked(d, 3).roman(&k)).collect();
        assert_eq!(romans, ["I", "ii", "iii", "IV", "V", "vi", "vii°"]);
    }
    #[test]
    fn c_major_sevenths() {
        let k = Key { root: 0, mode: 0 };
        let names: Vec<String> = (0..7).map(|d| k.stacked(d, 4).name()).collect();
        assert_eq!(names, ["Cmaj7", "Dm7", "Em7", "Fmaj7", "G7", "Am7", "Bm7b5"]);
    }
    #[test]
    fn a_minor_and_harmonic_minor() {
        let am = Key { root: 9, mode: 1 };
        let names: Vec<String> = (0..7).map(|d| am.stacked(d, 3).name()).collect();
        assert_eq!(names, ["Am", "Bdim", "C", "Dm", "Em", "F", "G"]);
        let hm = Key { root: 9, mode: 7 };
        assert_eq!(hm.stacked(4, 3).name(), "E");   // the major V of harmonic minor
        assert_eq!(hm.stacked(4, 4).name(), "E7");
    }
    #[test]
    fn every_key_and_mode_stacks_known_chords() {
        for root in 0..12 { for mode in 0..MODES.len() { for d in 0..7 { for n in [3, 4] {
            let c = Key { root, mode }.stacked(d, n);
            assert!(!c.name().ends_with('?'), "{} {} deg {d} n {n}: {:?}", NOTE_NAMES[root as usize], MODES[mode].0, c);
            assert!(c.in_key(&Key { root, mode }));
        }}}}
    }
    #[test]
    fn sharp_four() {
        let c = Key { root: 0, mode: 0 };
        assert_eq!(Chord { root: 6, tones: vec![0, 3, 6] }.roman(&c), "#iv°");
        assert_eq!(Chord { root: 8, tones: vec![0, 4, 7] }.roman(&c), "bVI");
        assert_eq!(Chord { root: 2, tones: vec![0, 4, 7] }.roman(&c), "II");
    }
    #[test]
    fn borrowing_marks_hollow() {
        let c = Key { root: 0, mode: 0 };
        let bb = Chord { root: 10, tones: vec![0, 4, 7] };   // Bb major in C: borrowed
        assert!(!bb.in_key(&c));
        assert_eq!(bb.roman(&c), "bVII");
        assert_eq!(c.fifths(1).root, 7);
        assert_eq!(c.fifths(-1).root, 5);
    }
    #[test]
    fn voicings() {
        let c = Chord { root: 0, tones: vec![0, 4, 7] };
        assert_eq!(c.voicing(0, 0, false), vec![48, 52, 55]);
        assert_eq!(c.voicing(1, 0, false), vec![52, 55, 60]);
        assert_eq!(c.voicing(2, 0, false), vec![55, 60, 64]);
        assert_eq!(c.voicing(0, 1, true), vec![48, 60, 64, 67]);
        assert_eq!(c.voicing(3, 0, false), vec![55, 60, 64]);   // a triad has no 3rd inversion: the 2nd
    }
    #[test]
    fn matching() {
        let c = Key { root: 0, mode: 0 };
        let m = matches(&[60, 64, 67], &c, 3);
        assert_eq!(m[0].name(), "C");
        let m = matches(&[57, 60, 64], &c, 3);
        assert_eq!(m[0].name(), "Am");
        let m = matches(&[67, 71, 74, 77], &c, 2);
        assert_eq!(m[0].name(), "G7");
    }
    #[test]
    fn roles() {
        let k = Key { root: 0, mode: 0 };
        let c = Chord { root: 0, tones: vec![0, 4, 7] };
        assert_eq!(role(60, Some(&c), &k), Role::Root);
        assert_eq!(role(64, Some(&c), &k), Role::ChordTone);
        assert_eq!(role(62, Some(&c), &k), Role::InKey);
        assert_eq!(role(61, Some(&c), &k), Role::Outside);
    }
    #[test]
    fn midi_file_shape() {
        let s = vec![Step { chord: Chord { root: 0, tones: vec![0, 4, 7] }, beats: 4 }, Step { chord: Chord { root: 7, tones: vec![0, 4, 7] }, beats: 2 }];
        let f = midi_file(&s, 120, 0, 0, false);
        assert_eq!(&f[0..4], b"MThd");
        assert_eq!(&f[14..18], b"MTrk");
        let len = u32::from_be_bytes([f[18], f[19], f[20], f[21]]) as usize;
        assert_eq!(f.len(), 22 + len);
        assert_eq!(&f[f.len() - 4..], &[0x00, 0xFF, 0x2F, 0x00]);
        assert_eq!(f.iter().filter(|&&b| b == 0x90).count(), 6);
    }
    #[test]
    fn progression_plays_and_loops() {
        let mut c = Chords::default();
        c.bpm = 120;   // a beat = 0.5 s
        c.steps = vec![Step { chord: Chord { root: 0, tones: vec![0, 4, 7] }, beats: 1 }, Step { chord: Chord { root: 7, tones: vec![0, 4, 7] }, beats: 1 }];
        let mut out = vec![];
        c.start(&mut out);
        assert_eq!(out.len(), 3);
        let t0 = c.playing.unwrap().1;
        assert!(c.tick(t0 + Duration::from_millis(100)).is_empty());
        let o = c.tick(t0 + Duration::from_millis(510));
        assert_eq!(o.len(), 6);              // 3 offs, 3 ons (G)
        assert_eq!(o[3], vec![0x90, 55, 96]);
        let o = c.tick(t0 + Duration::from_millis(1010));
        assert_eq!(o[3], vec![0x90, 48, 96]); // looped back to C
        assert_eq!(c.silence().len(), 3);
    }
}
