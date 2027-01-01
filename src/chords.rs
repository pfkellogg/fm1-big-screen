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
    band_parts: [crate::band::Part; 4],
    /// your own bass line, whether it plays in place of the style's, and your melody (line.rs)
    bass_line: crate::line::Line,
    bass_mine: bool,
    melody_line: crate::line::Line,
    melody_sound: u8,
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
    groove: [[u8; 16]; 6],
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
                 band: crate::band::Band::new(), band_style: 0, band_parts: crate::band::default_parts(), bass_line: crate::line::Line::new(true), bass_mine: false, melody_line: crate::line::Line::new(false), melody_sound: 4,
                 line_bar: [0; 2], drawing: None, fm1_port: None, band_kept: None, band_looked: None,
                 band_count_in: true, band_people: true, band_fills: 4, band_smooth: true, band_delay: 25, groove: crate::band::default_groove(), euclid: crate::band::default_euclid(), analyzer: Default::default(), trainer: Default::default(), quiz_out: Vec::new(), melody: Default::default() }
    }
}

impl Chords {
    fn mark(&mut self, id: impl Into<String>, r: Rect) { self.rects.entry(id.into()).or_insert(r); }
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
        self.band_ui(ui, &mut out);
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
    fn band_ui(&mut self, ui: &mut egui::Ui, out: &mut Vec<Vec<u8>>) {
        use crate::band::{BASS, GROOVE_ROWS, MELODY, STYLES};
        self.read_band();
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Band").strong());
            let r = egui::ComboBox::from_id_salt("band-style").width(100.0).selected_text(STYLES[self.band_style]).show_ui(ui, |ui| {
                for (i, n) in STYLES.iter().enumerate() { ui.selectable_value(&mut self.band_style, i, *n); }
            });
            self.mark("bandstyle", r.response.rect);
            if self.band.playing() {
                let r = ui.button(if self.band.ending() { "■ Ending… stop now" } else { "■ Stop the band" }); self.mark("bandplay", r.rect);
                if r.clicked() { self.band.end(); }
            } else {
                let r = ui.add_enabled(!self.steps.is_empty() || self.band_style >= 8 || (self.bass_mine && self.band_parts[BASS].on && !self.bass_line.notes.is_empty()) || (self.band_parts[MELODY].on && !self.melody_line.notes.is_empty()), egui::Button::new("▶ Play with the band"))
                    .on_hover_text("Each part plays where you pick below: play along on the FM-1's keys");
                self.mark("bandplay", r.rect);
                if r.clicked() { self.playing = None; self.off_all(out); self.band.start(self.band_count_in); }
            }
        });
        self.plays_on(ui);
        ui.horizontal_wrapped(|ui| {
            let r = ui.checkbox(&mut self.band_people, "Like real players").on_hover_text("No two bars quite the same, small differences in timing and loudness, and a real ending when you press Stop");
            self.mark("people", r.rect);
            let r = ui.checkbox(&mut self.band_smooth, "Smooth chords").on_hover_text("Each chord moves to the nearest notes, as a pianist's hand does");
            self.mark("smoothchords", r.rect);
        });
        ui.horizontal(|ui| {
            ui.label("Drum fill every");
            for (n, t) in [(4u8, "4 bars"), (8, "8 bars"), (0, "Never")] { let r = ui.selectable_value(&mut self.band_fills, n, t); self.mark(format!("fills{n}"), r.rect); }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.band_count_in, "Count in").on_hover_text("One bar of sticks before the band starts");
            ui.label(egui::RichText::new("Timing").size(13.0)).on_hover_text("If the FM-1 or your other gear sounds early or late against this computer, move this");
            ui.add(crate::proslider::ProSlider::new(&mut self.band_delay, -150..=150).suffix(" ms"));
        });
        ui.horizontal(|ui| {
            ui.label("Bass line");
            let r = ui.selectable_value(&mut self.bass_mine, false, "The style's"); self.mark("bassstyle", r.rect);
            let r = ui.selectable_value(&mut self.bass_mine, true, "My own"); self.mark("bassmine", r.rect);
        });
        if self.bass_mine { self.line_ui(ui, 0); }
        if self.band_parts[crate::band::MELODY].on { self.line_ui(ui, 1); }
        if self.band_style == 8 {
            ui.label(egui::RichText::new("My groove: click a step to add a hit, again for an accent, again to clear").size(13.0).color(Color32::from_gray(170)));
            let at16 = None::<usize>;
            for (row, (name, _)) in GROOVE_ROWS.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized([64.0, 18.0], egui::Label::new(egui::RichText::new(*name).size(13.0)));
                    for st in 0..16 {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(20.0, 18.0), Sense::click());
                        let v = self.groove[row][st];
                        let fill = match v { 0 => if st % 4 == 0 { Color32::from_gray(70) } else { Color32::from_gray(45) }, 1..=100 => Color32::from_rgb(214, 132, 52), _ => Color32::from_rgb(255, 196, 40) };
                        ui.painter().rect_filled(r.shrink(1.5), 3.0, fill);
                        if at16 == Some(st) { ui.painter().rect_stroke(r, 3.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside); }
                        if resp.clicked() { self.groove[row][st] = match v { 0 => 96, 1..=100 => 118, _ => 0 }; }
                    }
                });
            }
        }
        if self.band_style == 9 {
            ui.label(egui::RichText::new("Euclid: each drum's hits spread as evenly as they go round a circle of 16 steps; turn the circle to move the accent").size(13.0).color(Color32::from_gray(170)));
            for line in 0..3 { ui.horizontal(|ui| {
                for (row, (name, _)) in GROOVE_ROWS.iter().enumerate().skip(line * 2).take(2) {
                    ui.vertical(|ui| {
                        ui.set_width(205.0);
                        let (h, r) = self.euclid[row];
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), Sense::hover());
                        let c = rect.center();
                        let rad = 26.0;
                        let p = ui.painter();
                        p.circle_stroke(c, rad, Stroke::new(1.0, Color32::from_gray(80)));
                        let pat = crate::band::euclid(h, r);
                        let pt = |i: usize| c + egui::vec2((i as f32 / 16.0 * std::f32::consts::TAU).sin(), -(i as f32 / 16.0 * std::f32::consts::TAU).cos()) * rad;
                        let hits: Vec<egui::Pos2> = (0..16).filter(|&i| pat[i]).map(pt).collect();
                        if hits.len() >= 2 { let mut ring = hits.clone(); ring.push(hits[0]); p.add(egui::Shape::line(ring, Stroke::new(2.0, Color32::from_rgb(214, 132, 52)))); }
                        for i in 0..16 { p.circle_filled(pt(i), if pat[i] { 4.0 } else { 2.0 }, if pat[i] { Color32::from_rgb(255, 196, 40) } else { Color32::from_gray(90) }); }
                        p.text(c, egui::Align2::CENTER_CENTER, format!("{h}"), FontId::proportional(14.0), Color32::WHITE);
                        let mut hh = h as i32; let mut rr = r as i32;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(*name).size(13.0));
                            let m = ui.small_button("−"); self.mark(format!("eu-{row}"), m.rect);
                            if m.clicked() { hh = (hh - 1).max(0); }
                            let pl = ui.small_button("+"); self.mark(format!("eu+{row}"), pl.rect);
                            if pl.clicked() { hh = (hh + 1).min(16); }
                            let t = ui.small_button("↻").on_hover_text("Turn the pattern one step"); self.mark(format!("eut{row}"), t.rect);
                            if t.clicked() { rr = (rr + 1) % 16; }
                        });
                        self.euclid[row] = (hh as u8, rr as u8);
                    });
                }
            }); }
        }
        if let Some(e) = &self.band.error { ui.label(egui::RichText::new(e).size(13.0).color(Color32::from_rgb(255, 196, 40))); }
        // what the band plays, every frame (it reads it on the beat)
        self.band.set_song(crate::band::Song {
            steps: self.steps.clone(), bpm: self.bpm, inversion: self.inversion, octave: self.octave, style: self.band_style,
            parts: self.band_parts.clone(), bass_line: self.bass_mine.then(|| self.bass_line.clone()), melody: self.melody_line.clone(), melody_sound: self.melody_sound, key: self.home,
            people: self.band_people, fills: self.band_fills, smooth: self.band_smooth,
            groove: self.groove, fm1_delay: self.band_delay, euclid: self.euclid,
        });
        self.band.look(self.fm1_port.as_deref(), &self.band_parts);
        self.band.keep();
        if self.drawing.is_none() { self.keep_band(false); }
    }

    /// Each part of the band: on or off, where it plays, its channel, and how loud it is on this computer.
    fn plays_on(&mut self, ui: &mut egui::Ui) {
        use crate::band::{Place, PARTS};
        let outputs = self.band.outputs.clone();
        egui::Grid::new("plays-on").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
            for t in ["Part", "Plays on", "Loudness or channel"] { ui.label(egui::RichText::new(t).strong().size(16.0)); }
            ui.end_row();
            for (i, name) in PARTS.iter().enumerate() {
                let p = &mut self.band_parts[i];
                let r = ui.checkbox(&mut p.on, *name);
                self.rects.entry(format!("part{name}")).or_insert(r.rect);
                let gone = matches!(&p.place, Place::Gear(n) if !outputs.contains(n));
                let text = match &p.place { Place::Computer => "Computer".to_string(), Place::Fm1 => "FM-1".into(), Place::Gear(n) if gone => format!("{n}: unplugged"), Place::Gear(n) => n.clone() };
                let mut shown = egui::RichText::new(text); if gone { shown = shown.color(Color32::from_rgb(255, 196, 40)); }
                let r = egui::ComboBox::from_id_salt(("plays-on", i)).width(190.0).truncate().selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut p.place, Place::Computer, "Computer");
                    ui.selectable_value(&mut p.place, Place::Fm1, "FM-1");
                    if !outputs.is_empty() { ui.separator(); }
                    for o in &outputs { ui.selectable_value(&mut p.place, Place::Gear(o.clone()), o); }
                });
                self.rects.entry(format!("on{name}")).or_insert(r.response.rect);
                if p.place == Place::Computer {
                    let mut v = self.band.volume(i);
                    if ui.add(crate::proslider::ProSlider::new(&mut v, 0..=127).show_value(false)).changed() { self.band.set_volume(i, v); }
                } else {
                    let usual = if p.place == Place::Fm1 { if i == 0 { "Usual (10)".to_string() } else { "Usual".into() } } else { format!("Usual ({})", crate::band::channel(i, &crate::band::Part { channel: 0, ..p.clone() }, false) + 1) };
                    let r = egui::ComboBox::from_id_salt(("channel", i)).width(84.0).selected_text(if p.channel == 0 { usual.clone() } else { p.channel.to_string() }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.channel, 0, usual.clone());
                        for c in 1..=16u8 { ui.selectable_value(&mut p.channel, c, c.to_string()); }
                    });
                    r.response.on_hover_text("The MIDI channel the other instrument listens to. On the FM-1, \"Usual\" is the track picked on it");
                }
                ui.end_row();
            }
        });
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
        if which == 1 && self.band_parts[part].place == crate::band::Place::Computer {
            let sounds = crate::band::MELODY_SOUNDS;
            ui.horizontal(|ui| {
                ui.label("Sound");
                egui::ComboBox::from_id_salt("melody-sound").selected_text(sounds.iter().find(|s| s.1 == self.melody_sound).map_or("Electric piano", |s| s.0)).show_ui(ui, |ui| {
                    for (n, p) in sounds { ui.selectable_value(&mut self.melody_sound, p, n); }
                });
            });
        }
        let line = if which == 0 { &mut self.bass_line } else { &mut self.melody_line };
        let (names, h) = (44.0, if which == 0 { 22.0 } else { 18.0 });
        let w = ((ui.available_width().min(ui.clip_rect().width() - 16.0) - names - 2.0) / 16.0).clamp(18.0, 28.0);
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
                let n = old.unwrap_or(Note { at: first + s, len: 1, row });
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
            p.rect_filled(cell(a, n.row).union(cell(b, n.row)).shrink(1.5), 4.0, if sounding { Color32::from_rgb(255, 220, 90) } else { colour });
        }
        if let Some(row) = hear {
            let note = pitch(row, line, &key, &chord, crate::band::LOW[part]);
            self.band.preview(part, note);
        }
    }

    /// The band's choices and lines, kept in the settings folder (band.json): read the first time, written a second
    /// after a change, and when the app closes.
    fn band_json(&self) -> serde_json::Value {
        use crate::band::Place;
        serde_json::json!({
            "style": self.band_style, "people": self.band_people, "fills": self.band_fills, "smooth": self.band_smooth, "count_in": self.band_count_in, "delay": self.band_delay, "groove": self.groove, "euclid": self.euclid,
            "bass_mine": self.bass_mine, "bass": self.bass_line.json(), "melody": self.melody_line.json(), "melody_sound": self.melody_sound,
            "parts": self.band_parts.iter().map(|p| serde_json::json!({ "on": p.on, "channel": p.channel,
                "place": match &p.place { Place::Computer => "computer", Place::Fm1 => "fm1", Place::Gear(_) => "gear" }, "gear": if let Place::Gear(n) = &p.place { n.as_str() } else { "" } })).collect::<Vec<_>>(),
        })
    }
    fn take_band(&mut self, v: &serde_json::Value) {
        use crate::band::{Place, STYLES};
        if let Some(s) = v["style"].as_u64() { self.band_style = (s as usize).min(STYLES.len() - 1); }
        if let Some(b) = v["count_in"].as_bool() { self.band_count_in = b; }
        if let Some(b) = v["people"].as_bool() { self.band_people = b; }
        if let Some(b) = v["smooth"].as_bool() { self.band_smooth = b; }
        if let Some(n) = v["fills"].as_u64() { self.band_fills = if matches!(n, 0 | 4 | 8) { n as u8 } else { 4 }; }
        if let Some(d) = v["delay"].as_i64() { self.band_delay = d.clamp(-150, 150); }
        for r in 0..6 {
            for s in 0..16 { if let Some(x) = v["groove"][r][s].as_u64() { self.groove[r][s] = x.min(127) as u8; } }
            if let (Some(h), Some(t)) = (v["euclid"][r][0].as_u64(), v["euclid"][r][1].as_u64()) { self.euclid[r] = (h.min(16) as u8, t.min(15) as u8); }
        }
        if let Some(b) = v["bass_mine"].as_bool() { self.bass_mine = b; }
        self.bass_line = crate::line::Line::read(&v["bass"], self.bass_line.clone());
        self.melody_line = crate::line::Line::read(&v["melody"], self.melody_line.clone());
        if let Some(s) = v["melody_sound"].as_u64() { self.melody_sound = s.min(127) as u8; }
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
        if let Some(v) = Self::band_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()) { self.take_band(&v); }
        self.band_kept = Some(self.band_json().to_string());
    }
    pub fn keep_band(&mut self, now: bool) {
        if cfg!(test) || self.band_kept.is_none() || (!now && self.band_looked.is_some_and(|t| t.elapsed() < Duration::from_secs(1))) { return; }
        self.band_looked = Some(Instant::now());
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
        c.bass_mine = true;
        c.band_parts[crate::band::MELODY].on = true;
        let frame = |c: &mut Chords, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(470.0, 3000.0))), events, ..Default::default() };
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
        assert_eq!(c.bass_line.notes, [Note { at: 4, len: 1, row: 2 }]);
        go(&mut c, at(0.0, 0.0), at(9.0, 0.0));                                // held, up to the next note
        assert_eq!(c.bass_line.notes, [Note { at: 0, len: 4, row: 0 }, Note { at: 4, len: 1, row: 2 }]);
        go(&mut c, at(4.0, 2.0), at(7.0, 5.0));                                // an old note made longer
        assert_eq!(c.bass_line.notes[1], Note { at: 4, len: 4, row: 2 });
        go(&mut c, at(6.0, 2.0), at(6.0, 2.0));                                // clicked: off
        assert_eq!(c.bass_line.notes, [Note { at: 0, len: 4, row: 0 }]);
        assert!(c.melody_line.notes.is_empty());
        // kept, and read again the same
        let v: serde_json::Value = serde_json::from_str(&c.band_json().to_string()).unwrap();
        c.band_parts[1] = crate::band::Part { on: false, place: crate::band::Place::Gear("Volca".into()), channel: 7 };
        let v2 = c.band_json(); let mut d = Chords::default(); d.take_band(&v2);
        assert_eq!(d.band_json(), v2); assert_ne!(v, v2);
        d.take_band(&serde_json::json!({ "parts": 3, "style": 99, "groove": [[9999]], "bass": { "notes": [[200, 200, 200], "x"] } }));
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
