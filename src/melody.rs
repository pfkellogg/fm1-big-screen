//! Melody over chords: a course on how to sing (or play) a melody that fits the chords. The FM-1 plays a loop
//! (C – G – Am – F), and each lesson explains one idea in plain words, lets you hear an example, then has you try it:
//! your voice through the computer's microphone, or the FM-1's keys. Every note you sing is coloured by how it sits
//! on the chord sounding now: gold the root, green a chord note, blue a note of the key (fine in passing), red
//! outside the key. Octaves don't matter: any octave of the right note counts.

use eframe::egui;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, StreamTrait};
use egui::Color32;

use crate::chords::{role, Chord, Key, Role, NOTE_NAMES};

pub const LESSONS: &[(&str, &str, &str)] = &[
    ("Why some notes fit",
     "A chord is three notes sounding together. C major is C, E and G. A melody note that is one of those three notes blends in: it sounds \"right\". \
      That's the whole secret: the safest notes for a melody are the notes of the chord playing at that moment. They're called chord tones.",
     "Sing or play each note of the chord: its root, its third and its fifth. Each one turns green when you find it."),
    ("Follow the root",
     "The root is the note a chord is named after: C for C major, G for G, A for A minor, F for F. Singing the root of every chord always fits. \
      It sounds plain, like a bass line, but it's the first step: you're following the chords.",
     "The loop plays. Sing (or play) the root of each chord while it sounds. The gold note shows which one."),
    ("Move to the nearest note",
     "Real melodies don't jump to the root each time. They move to the NEAREST chord tone of the next chord: E (in C) moves down to D (in G), \
      then to C (in Am), then stays on C (in F). Small steps sound smooth and singable. Singers call this voice leading.",
     "Start on E. On every chord change, move to the chord tone nearest to where you are. The target is shown in gold."),
    ("Strong beats and passing notes",
     "You don't have to sing only chord tones. Between them you can step through any note of the key: those are passing notes. \
      The rule of thumb: land on a chord tone when the chord changes (the strong beat), and pass through other notes on the way.",
     "Hear four notes over a chord. One is marked: is it a chord tone, or a passing note?"),
    ("Tension and release",
     "A note that is NOT in the chord creates tension: it leans, it wants to move. When it steps to a chord tone, the tension releases, and that \
      feels good. Hold an F over a C chord and it aches; move it down to E and it settles. Good melodies use a little tension on purpose.",
     "Hear two endings of the same melody. Which one feels finished?"),
    ("Write a melody",
     "Pick one note for each chord of the loop. Green notes are chord tones (safe), blue are notes of the key (colour, tension), red are outside the key. \
      Try: mostly green, small steps, and one blue note that steps to a green one. Then hear it with the chords.",
     "Choose a note for each chord, then press Hear my melody."),
    ("Sing over the loop",
     "Now sing freely while the loop plays. Watch the colour of your note: stay on gold or green when the chord changes, use blue in between, and \
      if you hit red, step up or down to the nearest green. The score counts how much of the time you fit.",
     "Sing anything over the loop: aim for green when the chord changes."),
];

const LOOP_KEY: Key = Key { root: 0, mode: 0 };

fn loop_chords() -> [Chord; 4] {
    [Chord { root: 0, tones: vec![0, 4, 7] }, Chord { root: 7, tones: vec![0, 4, 7] }, Chord { root: 9, tones: vec![0, 3, 7] }, Chord { root: 5, tones: vec![0, 4, 7] }]
}

pub fn role_colour(r: Role) -> Color32 {
    match r { Role::Root => Color32::from_rgb(255, 196, 40), Role::ChordTone => Color32::from_rgb(90, 200, 110), Role::InKey => Color32::from_rgb(90, 150, 230), Role::Outside => Color32::from_rgb(220, 80, 70) }
}

/// The microphone and its notes.
struct Mic {
    _stream: cpal::Stream,
    buf: Arc<Mutex<VecDeque<f32>>>,
    rate: f32,
    name: String,
}

impl Mic {
    fn open() -> Result<Mic, String> {
        let device = crate::voicefx::mic().ok_or("No microphone found")?;
        let name = device.name().unwrap_or_default();
        let config = device.default_input_config().map_err(|_| "The microphone can't be opened")?;
        let rate = config.sample_rate().0 as f32;
        let ch = config.channels() as usize;
        let buf = Arc::new(Mutex::new(VecDeque::with_capacity(8192)));
        let b2 = buf.clone();
        let sc: cpal::StreamConfig = config.clone().into();
        let push = move |v: &mut dyn Iterator<Item = f32>| { let mut q = b2.lock().unwrap(); for s in v { q.push_back(s); } while q.len() > 4096 { q.pop_front(); } };
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(&sc, move |d: &[f32], _: &_| push(&mut d.chunks(ch).map(|f| f.iter().fold(0f32, |m, &x| if x.abs() > m.abs() { x } else { m }))), |_| {}, None),
            cpal::SampleFormat::I16 => device.build_input_stream(&sc, move |d: &[i16], _: &_| push(&mut d.chunks(ch).map(|f| f[0] as f32 / 32768.0)), |_| {}, None),
            _ => return Err("This microphone's format isn't supported".into()),
        }.map_err(|e| format!("Microphone: {e}"))?;
        stream.play().map_err(|e| format!("Microphone: {e}"))?;
        Ok(Mic { _stream: stream, buf, rate, name })
    }
    fn note(&self) -> Option<u8> {
        let x: Vec<f32> = self.buf.lock().unwrap().iter().cloned().collect();
        if x.len() < 2048 { return None; }
        crate::pitch::detect(&x[x.len() - 2048..], self.rate).and_then(crate::pitch::note)
    }
}

pub struct Melody {
    pub lesson: usize,
    mic: Option<Mic>,
    pub use_voice: bool,
    pub error: Option<String>,
    /// the loop: started at, and the chord sounding
    looping: Option<Instant>,
    chord_ms: u64,
    at: usize,
    sounding: Vec<u8>,
    queue: Vec<(Instant, Vec<u8>)>,
    // lesson state
    found: Vec<u8>,
    chord_i: usize,
    hits: u32,
    tries: u32,
    target: Option<u8>,
    last_target: u8,
    quiz: Option<(Vec<(Vec<u8>, u64)>, Vec<String>, usize, Vec<Vec<(Vec<u8>, u64)>>)>,
    quiz_answer: Option<usize>,
    written: [Option<u8>; 4],
    fit_time: f32,
    sung_time: f32,
    last_frame: Option<Instant>,
    pub heard: Option<u8>,
    rng: u64,
    counted: bool,
}

impl Default for Melody {
    fn default() -> Self {
        Melody { lesson: 0, mic: None, use_voice: false, error: None, looping: None, chord_ms: 2400, at: 0, sounding: vec![], queue: vec![], found: vec![], chord_i: 0, hits: 0, tries: 0,
            target: None, last_target: 4, quiz: None, quiz_answer: None, written: [None; 4], fit_time: 0.0, sung_time: 0.0, last_frame: None, heard: None,
            rng: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(9) | 1, counted: false }
    }
}

impl Melody {
    fn rand(&mut self, n: usize) -> usize { self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17; (self.rng % n.max(1) as u64) as usize }

    pub fn busy(&self) -> bool { self.looping.is_some() || !self.queue.is_empty() || self.mic.is_some() }

    fn chord(&self) -> Chord {
        if self.lesson == 0 { loop_chords()[self.chord_i % 4].clone() } else { loop_chords()[self.at % 4].clone() }
    }

    fn stop(&mut self, out: &mut Vec<Vec<u8>>) {
        self.looping = None;
        self.queue.clear();
        for n in self.sounding.drain(..) { out.push(vec![0x80, n, 0]); }
    }

    fn start_loop(&mut self, out: &mut Vec<Vec<u8>>) {
        self.stop(out);
        self.looping = Some(Instant::now());
        self.at = usize::MAX;
        self.hits = 0; self.tries = 0; self.counted = false;
        self.fit_time = 0.0; self.sung_time = 0.0;
        self.last_target = 4;
    }

    fn play(&mut self, seq: &[(Vec<u8>, u64)], out: &mut Vec<Vec<u8>>) {
        self.stop(out);
        let mut t = Instant::now();
        for (notes, ms) in seq {
            for &n in notes { self.queue.push((t, vec![0x90, n, if n >= 60 { 100 } else { 70 }])); }
            let end = t + Duration::from_millis(*ms);
            for &n in notes { self.queue.push((end - Duration::from_millis(20), vec![0x80, n, 0])); }
            t = end;
        }
    }

    /// Notes due now: the loop's chord changes and any example playing.
    pub fn tick(&mut self, now: Instant) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Some(i) = self.queue.iter().position(|(t, _)| *t <= now) { out.push(self.queue.remove(i).1); }
        if let Some(t0) = self.looping {
            let i = (now.duration_since(t0).as_millis() as u64 / self.chord_ms) as usize;
            if i != self.at {
                // the chord before: did you hit its target?
                if self.at != usize::MAX && (self.lesson == 1 || self.lesson == 2) { self.tries += 1; if self.counted { self.hits += 1; } }
                self.counted = false;
                for n in self.sounding.drain(..) { out.push(vec![0x80, n, 0]); }
                self.at = i;
                let c = loop_chords()[i % 4].clone();
                let notes = c.voicing(0, -1, true);
                for &n in &notes { out.push(vec![0x90, n, 64]); }
                self.sounding = notes;
                // the target for this chord
                self.target = match self.lesson {
                    1 => Some(c.root),
                    2 => { let t = nearest(self.last_target, &c); self.last_target = t; Some(t) }
                    _ => None,
                };
            }
        }
        out
    }

    /// The course's part of the Chords panel; `down`: keys held on the FM-1.
    pub fn ui(&mut self, ui: &mut egui::Ui, down: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        ui.label(egui::RichText::new("Sing a melody over chords").strong());
        ui.horizontal_wrapped(|ui| {
            for (i, (name, _, _)) in LESSONS.iter().enumerate() {
                if ui.selectable_label(self.lesson == i, egui::RichText::new(format!("{} {}", i + 1, name)).size(13.0)).clicked() && self.lesson != i {
                    self.lesson = i;
                    self.stop(&mut out);
                    self.found.clear(); self.chord_i = 0; self.quiz = None; self.quiz_answer = None; self.target = None;
                }
            }
        });
        let (_, idea, task) = LESSONS[self.lesson];
        ui.label(egui::RichText::new(idea).size(14.0).color(Color32::from_gray(225)));
        ui.label(egui::RichText::new(task).size(13.0).color(Color32::from_rgb(255, 210, 120)));
        // voice or keys
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.use_voice, "Use my voice").on_hover_text("Listen through the computer's microphone (the computer asks once). Off: the FM-1's keys").changed() {
                if self.use_voice { match Mic::open() { Ok(m) => { self.mic = Some(m); self.error = None; } Err(e) => { self.error = Some(e); self.use_voice = false; } } } else { self.mic = None; }
            }
            if let Some(m) = &self.mic { ui.label(egui::RichText::new(format!("🎤 {}", m.name)).size(12.0).color(Color32::from_gray(160))); }
        });
        if let Some(e) = &self.error { ui.label(egui::RichText::new(e).color(Color32::from_rgb(255, 196, 40))); }
        // what you're singing or playing now
        let now_note = if let Some(m) = &self.mic { m.note() } else { down.iter().max().copied() };
        self.heard = now_note;
        let chord = self.chord();
        let dt = self.last_frame.map_or(0.0, |t| t.elapsed().as_secs_f32()).min(0.1);
        self.last_frame = Some(Instant::now());
        self.notes_bar(ui, &chord, now_note);
        match self.lesson {
            0 => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("Chord: {}", chord.name())).size(18.0).strong());
                    if ui.button("Hear the chord").clicked() { let c = chord.voicing(0, 0, false); self.play(&[(c, 1500)], &mut out); }
                });
                if let Some(n) = now_note { let pc = n % 12; if chord.pcs().contains(&pc) && !self.found.contains(&pc) { self.found.push(pc); } }
                ui.horizontal(|ui| {
                    for (pc, label) in chord.pcs().iter().zip(["root", "third", "fifth", "seventh"]) {
                        let done = self.found.contains(pc);
                        ui.label(egui::RichText::new(format!("{} {} {}", if done { "✔" } else { "○" }, NOTE_NAMES[*pc as usize], label)).size(16.0)
                            .color(if done { Color32::from_rgb(110, 210, 120) } else { Color32::from_gray(170) }));
                    }
                });
                if chord.pcs().iter().all(|p| self.found.contains(p)) {
                    ui.label(egui::RichText::new("All three! Those are the notes that fit this chord.").color(Color32::from_rgb(110, 210, 120)));
                    if ui.button("Next chord ▶").clicked() { self.chord_i += 1; self.found.clear(); }
                }
            }
            1 | 2 => {
                ui.horizontal(|ui| {
                    if self.looping.is_some() { if ui.button("■ Stop").clicked() { self.stop(&mut out); } }
                    else if ui.button("▶ Start the loop").clicked() { self.start_loop(&mut out); }
                    ui.add(crate::proslider::ProSlider::new(&mut self.chord_ms, 1500..=4000).text("ms a chord").show_value(false));
                    if self.lesson == 2 && ui.button("Hear an example").clicked() {
                        // E D C C over the loop
                        let mut seq = Vec::new();
                        let mut last = 4u8;
                        for c in loop_chords() { let t = nearest(last, &c); last = t; let mut n = c.voicing(0, -1, true); n.push(60 + t); seq.push((n, 1400)); }
                        self.play(&seq, &mut out);
                    }
                });
                if self.looping.is_some() {
                    if let (Some(t), Some(n)) = (self.target, now_note) { if n % 12 == t { self.counted = true; } }
                    let t = self.target.map(|t| NOTE_NAMES[t as usize]).unwrap_or("–");
                    ui.label(egui::RichText::new(format!("{}  to  sing {}", chord.name(), t)).size(22.0).strong().color(if self.counted { Color32::from_rgb(110, 210, 120) } else { Color32::from_rgb(255, 196, 40) }));
                }
                if self.tries > 0 { ui.label(format!("{} of {} chords on target", self.hits, self.tries)); }
            }
            3 | 4 => {
                if self.quiz.is_none() { self.quiz = Some(if self.lesson == 3 { self.passing_quiz() } else { self.ending_quiz() }); self.quiz_answer = None; }
                let (seq, answers, right, each) = self.quiz.clone().unwrap();
                ui.horizontal(|ui| {
                    if ui.button("🔁 Hear it").clicked() { self.play(&seq, &mut out); }
                    if self.lesson == 4 {
                        if ui.button("Ending A").clicked() { let s = each[0].clone(); self.play(&s, &mut out); }
                        if ui.button("Ending B").clicked() { let s = each[1].clone(); self.play(&s, &mut out); }
                    }
                });
                if self.lesson == 3 { ui.label(egui::RichText::new(answers.last().cloned().unwrap_or_default()).size(14.0)); }
                ui.horizontal(|ui| {
                    for (i, a) in answers.iter().take(2).enumerate() {
                        let fill = match self.quiz_answer { Some(_) if i == right => Color32::from_rgb(60, 150, 80), Some(x) if x == i => Color32::from_rgb(170, 60, 50), _ => Color32::from_gray(60) };
                        if ui.add_enabled(self.quiz_answer.is_none(), egui::Button::new(egui::RichText::new(a).size(15.0)).fill(fill).min_size(egui::vec2(120.0, 32.0))).clicked() { self.quiz_answer = Some(i); }
                    }
                });
                if let Some(x) = self.quiz_answer {
                    let why = if self.lesson == 3 {
                        if right == 0 { "It's one of the chord's notes: it blends in." } else { "It's a note of the key between two chord notes: it passes by." }
                    } else { "The finished one ends on a chord note (the root here): the tension is gone." };
                    ui.label(egui::RichText::new(format!("{} {}", if x == right { "Right!" } else { "Not quite." }, why)).color(if x == right { Color32::from_rgb(110, 210, 120) } else { Color32::from_rgb(255, 150, 120) }));
                    if ui.button("Next ▶").clicked() { self.quiz = None; }
                }
            }
            5 => {
                for (i, c) in loop_chords().iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_sized([34.0, 20.0], egui::Label::new(egui::RichText::new(c.name()).strong()));
                        for pc in [0u8, 2, 4, 5, 7, 9, 11] {
                            let r = role(60 + pc, Some(c), &LOOP_KEY);
                            let picked = self.written[i] == Some(pc);
                            let b = egui::Button::new(egui::RichText::new(NOTE_NAMES[pc as usize]).size(13.0).color(Color32::BLACK)).fill(role_colour(r))
                                .stroke(if picked { egui::Stroke::new(2.5, Color32::WHITE) } else { egui::Stroke::NONE }).min_size(egui::vec2(30.0, 22.0));
                            if ui.add(b).clicked() { self.written[i] = Some(pc); let mut n = c.voicing(0, -1, true); n.push(60 + pc); self.play(&[(n, 900)], &mut out); }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.written.iter().all(|w| w.is_some()), egui::Button::new("▶ Hear my melody")).clicked() {
                        let seq: Vec<_> = loop_chords().iter().zip(self.written).map(|(c, w)| { let mut n = c.voicing(0, -1, true); n.push(60 + w.unwrap()); (n, 1400) }).collect();
                        let mut s2 = seq.clone(); s2.extend(seq);
                        self.play(&s2, &mut out);
                    }
                    if ui.button("Clear").clicked() { self.written = [None; 4]; }
                });
                if self.written.iter().all(|w| w.is_some()) {
                    let tips = write_tips(&self.written.map(|w| w.unwrap()));
                    for t in tips { ui.label(egui::RichText::new(t).size(13.0).color(Color32::from_gray(210))); }
                }
            }
            _ => {
                ui.horizontal(|ui| {
                    if self.looping.is_some() { if ui.button("■ Stop").clicked() { self.stop(&mut out); } }
                    else if ui.button("▶ Start the loop").clicked() { self.start_loop(&mut out); }
                    ui.add(crate::proslider::ProSlider::new(&mut self.chord_ms, 1500..=4000).text("ms a chord").show_value(false));
                });
                if self.looping.is_some() {
                    if let Some(n) = now_note {
                        self.sung_time += dt;
                        if matches!(role(n, Some(&chord), &LOOP_KEY), Role::Root | Role::ChordTone) { self.fit_time += dt; }
                    }
                    ui.label(egui::RichText::new(chord.name()).size(22.0).strong());
                }
                if self.sung_time > 1.0 {
                    let pct = self.fit_time / self.sung_time * 100.0;
                    ui.label(egui::RichText::new(format!("On chord notes {pct:.0}% of the time you sang")).size(15.0)
                        .color(if pct > 60.0 { Color32::from_rgb(110, 210, 120) } else { Color32::from_rgb(255, 196, 40) }));
                }
            }
        }
        if self.busy() { ui.ctx().request_repaint_after(Duration::from_millis(40)); }
        out
    }

    /// One octave of notes, coloured for the chord sounding now, with your note circled.
    fn notes_bar(&self, ui: &mut egui::Ui, chord: &Chord, now: Option<u8>) {
        ui.horizontal(|ui| {
            for pc in 0..12u8 {
                let r = role(60 + pc, Some(chord), &LOOP_KEY);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                let col = role_colour(r);
                let target = self.target == Some(pc);
                ui.painter().rect_filled(rect.shrink(2.0), 5.0, if matches!(r, Role::Outside) { Color32::from_gray(50) } else { col.gamma_multiply(0.55) });
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, NOTE_NAMES[pc as usize], egui::FontId::proportional(12.0), Color32::WHITE);
                if now.is_some_and(|n| n % 12 == pc) { ui.painter().rect_stroke(rect.shrink(1.0), 5.0, egui::Stroke::new(3.0, col), egui::StrokeKind::Inside); }
                if target { ui.painter().circle_filled(egui::pos2(rect.center().x, rect.bottom() - 3.0), 3.0, Color32::from_rgb(255, 196, 40)); }
            }
        });
        let label = match now { Some(n) => { let r = role(n, Some(chord), &LOOP_KEY); format!("{}: {}", NOTE_NAMES[(n % 12) as usize], match r { Role::Root => "the root, fits", Role::ChordTone => "a chord note, fits", Role::InKey => "in the key: fine passing through", Role::Outside => "outside the key: step to a green note" }) } None => "Sing or play a note…".into() };
        ui.label(egui::RichText::new(label).size(13.0).color(now.map_or(Color32::from_gray(150), |n| role_colour(role(n, Some(chord), &LOOP_KEY)))));
    }

    fn passing_quiz(&mut self) -> (Vec<(Vec<u8>, u64)>, Vec<String>, usize, Vec<Vec<(Vec<u8>, u64)>>) {
        let c = loop_chords()[self.rand(4)].clone();
        let pcs = c.pcs();
        // four notes stepping through the key; mark one
        let scale = LOOP_KEY.pcs();
        let start = self.rand(7);
        let notes: Vec<u8> = (0..4).map(|i| scale[(start + i) % 7]).collect();
        let mark = self.rand(4);
        let bass = c.voicing(0, -1, true);
        let seq: Vec<(Vec<u8>, u64)> = notes.iter().enumerate().map(|(i, &n)| { let mut v = if i == 0 { bass.clone() } else { vec![] }; v.push(60 + n); (v, 600) }).collect();
        let right = if pcs.contains(&notes[mark]) { 0 } else { 1 };
        let names: Vec<String> = notes.iter().enumerate().map(|(i, n)| if i == mark { format!("[{}]", NOTE_NAMES[*n as usize]) } else { NOTE_NAMES[*n as usize].to_string() }).collect();
        (seq, vec!["Chord tone".into(), "Passing note".into(), format!("Over {}: {}", c.name(), names.join("  "))], right, vec![])
    }

    fn ending_quiz(&mut self) -> (Vec<(Vec<u8>, u64)>, Vec<String>, usize, Vec<Vec<(Vec<u8>, u64)>>) {
        // a phrase over G then C; it ends on C (finished) or on F / D / B (not)
        let g = Chord { root: 7, tones: vec![0, 4, 7] }.voicing(0, -1, true);
        let c = Chord { root: 0, tones: vec![0, 4, 7] }.voicing(0, -1, true);
        let unfinished = [65u8, 62, 71][self.rand(3)];
        let phrase = |end: u8| vec![({ let mut v = g.clone(); v.push(67); v }, 500), (vec![65], 500), (vec![64], 500), (vec![62], 500), ({ let mut v = c.clone(); v.push(end); v }, 1400)];
        let fin = phrase(72);
        let un = phrase(unfinished);
        let right = self.rand(2);
        let each = if right == 0 { vec![fin.clone(), un] } else { vec![un, fin.clone()] };
        let mut seq = each[0].clone(); seq.push((vec![], 400)); seq.extend(each[1].clone());
        (seq, vec!["A is finished".into(), "B is finished".into()], right, each)
    }
}

/// The chord tone of `c` nearest to `from` (pitch classes), the lower one on a tie.
pub fn nearest(from: u8, c: &Chord) -> u8 {
    *c.pcs().iter().min_by_key(|&&p| { let d = (p as i32 - from as i32).rem_euclid(12); (d.min(12 - d), p) }).unwrap()
}

fn write_tips(w: &[u8; 4]) -> Vec<String> {
    let chords = loop_chords();
    let mut fit = 0;
    let mut tips = Vec::new();
    for (i, (c, &n)) in chords.iter().zip(w).enumerate() {
        if c.pcs().contains(&n) { fit += 1; } else { tips.push(format!("• {} over {} is a passing note: it leans; on the next chord step to a green note.", NOTE_NAMES[n as usize], chords[i].name())); }
    }
    let leaps = w.windows(2).filter(|p| { let d = (p[0] as i32 - p[1] as i32).rem_euclid(12); d.min(12 - d) > 4 }).count();
    let mut v = vec![format!("{fit} of 4 notes are chord tones. {}", match fit { 4 => "Everything fits: safe and singable. Try one blue note for colour.", 3 => "A good balance: mostly fits, one note of colour.", 2 => "Half fit: the other notes add tension; make sure they step to a chord tone.", _ => "Most notes clash with their chords: try the green ones." })];
    if leaps > 0 { v.push(format!("{leaps} big jump{}: smaller steps are easier to sing.", if leaps > 1 { "s" } else { "" })); } else { v.push("Small steps: smooth and easy to sing.".into()); }
    v.extend(tips);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_notes_lead_smoothly() {
        let c = loop_chords();
        let mut last = 4u8; // E
        let path: Vec<&str> = c.iter().skip(1).map(|ch| { last = nearest(last, ch); NOTE_NAMES[last as usize] }).collect();
        assert_eq!(path, ["D", "C", "C"]);   // E (C) -> D (G) -> C (Am) -> C (F)
    }
    #[test]
    fn tips_count_chord_tones() {
        assert!(write_tips(&[4, 2, 0, 0])[0].starts_with("4 of 4"));
        assert!(write_tips(&[5, 2, 0, 0])[0].starts_with("3 of 4"));
    }
}
