//! Chord training: an ear-training course for chords, built in. The FM-1 plays; you name what you heard. Seven
//! lessons, each unlocked by the one before (8 right of the last 10): major or minor; the four triads; sevenths;
//! inversions; the chord's number in a key (I, ii, iii, IV, V, vi); famous progressions; and play it yourself on the
//! FM-1's keys. A wrong answer plays the right chord and then yours, so you hear the difference. Progress is kept.

use eframe::egui;
use std::time::{Duration, Instant};

use egui::Color32;

use crate::chords::{Chord, Key, NOTE_NAMES};

pub const LESSONS: &[(&str, &str)] = &[
    ("Major or minor?", "The first thing every ear learns: bright (major) or dark (minor)."),
    ("The four triads", "Major, minor, diminished (tense, small) and augmented (dreamy, unresolved)."),
    ("Sevenths", "maj7 (dreamy), 7 (bluesy, wants to move), m7 (smooth), m7b5 (half-diminished, moody)."),
    ("Inversions", "The same chord with a different note at the bottom: root position, 1st or 2nd inversion."),
    ("Which number in the key?", "You hear the key's home chord, then one more: which step of the key is it?"),
    ("Famous progressions", "Four chords in a row: which well-known loop is it?"),
    ("Play it yourself", "The chord's name is shown: play it on the FM-1's keys (any octave, any inversion)."),
];

const PROGS: &[(&str, &[(u8, bool)])] = &[
    ("I – V – vi – IV (pop axis)", &[(0, true), (7, true), (9, false), (5, true)]),
    ("I – vi – IV – V (50s)", &[(0, true), (9, false), (5, true), (7, true)]),
    ("vi – IV – I – V (sad pop)", &[(9, false), (5, true), (0, true), (7, true)]),
    ("I – IV – V – I (blues/rock)", &[(0, true), (5, true), (7, true), (0, true)]),
    ("ii – V – I – I (jazz)", &[(2, false), (7, true), (0, true), (0, true)]),
    ("I – bVII – IV – I (rock)", &[(0, true), (10, true), (5, true), (0, true)]),
];

#[derive(Clone)]
struct Question {
    /// what to play: chords, each (notes, ms)
    plays: Vec<(Vec<u8>, u64)>,
    answers: Vec<String>,
    right: usize,
    /// to play a wrong answer back (chord notes for each answer), when it makes sense
    each: Vec<Vec<(Vec<u8>, u64)>>,
    /// lesson 7: the pitch classes to play
    target: Option<Vec<u8>>,
}

pub struct Trainer {
    pub open: bool,
    pub lesson: usize,
    /// per lesson: the last answers (true = right), and lessons passed
    history: Vec<Vec<bool>>,
    pub passed: Vec<bool>,
    q: Option<Question>,
    /// Some((answer, right?))
    answered: Option<(usize, bool)>,
    queue: Vec<(Instant, Vec<u8>)>,
    sounding: Vec<u8>,
    next_at: Option<Instant>,
    rng: u64,
    streak: u32,
    held_ok_since: Option<Instant>,
    loaded: bool,
}

impl Default for Trainer {
    fn default() -> Self {
        Trainer { open: false, lesson: 0, history: vec![Vec::new(); LESSONS.len()], passed: vec![false; LESSONS.len()], q: None, answered: None, queue: Vec::new(), sounding: Vec::new(), next_at: None,
            rng: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1, streak: 0, held_ok_since: None, loaded: false }
    }
}

fn progress_path() -> Option<std::path::PathBuf> { Some(dirs::config_dir()?.join(crate::SETTINGS_DIR).join("chord-training.json")) }

impl Trainer {
    fn rand(&mut self, n: usize) -> usize {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
        (self.rng % n.max(1) as u64) as usize
    }

    fn load(&mut self) {
        if self.loaded { return; }
        self.loaded = true;
        let Some(p) = progress_path() else { return };
        let Ok(s) = std::fs::read_to_string(p) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return };
        if let Some(a) = v["passed"].as_array() { for (i, x) in a.iter().enumerate().take(LESSONS.len()) { self.passed[i] = x.as_bool().unwrap_or(false); } }
        if let Some(l) = v["lesson"].as_u64() { self.lesson = (l as usize).min(LESSONS.len() - 1); }
    }

    fn save(&self) {
        if cfg!(test) { return; }
        let Some(p) = progress_path() else { return };
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(p, serde_json::json!({ "passed": self.passed, "lesson": self.lesson }).to_string());
    }

    pub fn unlocked(&self, i: usize) -> bool { i == 0 || self.passed[i - 1] || self.passed[i] }

    /// Notes due now (note-ons and offs for the FM-1).
    pub fn tick(&mut self, now: Instant) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Some(i) = self.queue.iter().position(|(t, _)| *t <= now) {
            let (_, m) = self.queue.remove(i);
            out.push(m);
        }
        if self.next_at.is_some_and(|t| now >= t) { self.next_at = None; self.new_question(&mut out); }
        out
    }

    pub fn busy(&self) -> bool { !self.queue.is_empty() || self.next_at.is_some() || (self.open && self.q.as_ref().is_some_and(|q| q.target.is_some())) }

    fn stop_sound(&mut self, out: &mut Vec<Vec<u8>>) {
        self.queue.clear();
        for n in self.sounding.drain(..) { out.push(vec![0x80, n, 0]); }
    }

    fn schedule(&mut self, plays: &[(Vec<u8>, u64)], out: &mut Vec<Vec<u8>>) {
        self.stop_sound(out);
        let mut t = Instant::now();
        for (notes, ms) in plays {
            for &n in notes { self.queue.push((t, vec![0x90, n, 92])); }
            let end = t + Duration::from_millis(*ms);
            for &n in notes { self.queue.push((end - Duration::from_millis(30), vec![0x80, n, 0])); }
            t = end + Duration::from_millis(60);
        }
        // remember what was struck so stop_sound can let go
        self.sounding = plays.iter().flat_map(|(n, _)| n.clone()).collect();
        self.sounding.sort();
        self.sounding.dedup();
    }

    fn triad(root: u8, tones: &[u8], low: u8) -> Vec<u8> { tones.iter().map(|t| low + root + t).collect() }

    fn make(&mut self) -> Question {
        let root = self.rand(12) as u8;
        let low: u8 = if root > 6 { 36 } else { 48 };
        match self.lesson {
            0 => {
                let opts: [(&str, &[u8]); 2] = [("Major", &[0, 4, 7]), ("Minor", &[0, 3, 7])];
                let r = self.rand(2);
                let each: Vec<_> = opts.iter().map(|(_, t)| vec![(Self::triad(root, t, low), 1600)]).collect();
                Question { plays: each[r].clone(), answers: opts.iter().map(|o| o.0.to_string()).collect(), right: r, each, target: None }
            }
            1 => {
                let opts: [(&str, &[u8]); 4] = [("Major", &[0, 4, 7]), ("Minor", &[0, 3, 7]), ("Diminished", &[0, 3, 6]), ("Augmented", &[0, 4, 8])];
                let r = self.rand(4);
                let each: Vec<_> = opts.iter().map(|(_, t)| vec![(Self::triad(root, t, low), 1600)]).collect();
                Question { plays: each[r].clone(), answers: opts.iter().map(|o| o.0.to_string()).collect(), right: r, each, target: None }
            }
            2 => {
                let opts: [(&str, &[u8]); 4] = [("maj7", &[0, 4, 7, 11]), ("7", &[0, 4, 7, 10]), ("m7", &[0, 3, 7, 10]), ("m7b5", &[0, 3, 6, 10])];
                let r = self.rand(4);
                let each: Vec<_> = opts.iter().map(|(_, t)| vec![(Self::triad(root, t, low), 1800)]).collect();
                Question { plays: each[r].clone(), answers: opts.iter().map(|o| o.0.to_string()).collect(), right: r, each, target: None }
            }
            3 => {
                let c = Chord { root, tones: vec![0, 4, 7] };
                let names = ["Root position", "1st inversion", "2nd inversion"];
                let r = self.rand(3);
                let each: Vec<_> = (0..3).map(|i| vec![(c.voicing(i, 0, false), 1600)]).collect();
                Question { plays: each[r].clone(), answers: names.iter().map(|s| s.to_string()).collect(), right: r, each, target: None }
            }
            4 => {
                let key = Key { root, mode: 0 };
                let degs = ["I", "ii", "iii", "IV", "V", "vi"];
                let r = self.rand(6);
                let home = key.stacked(0, 3).voicing(0, 0, true);
                let each: Vec<_> = (0..6).map(|d| vec![(home.clone(), 1100), (key.stacked(d, 3).voicing(0, 0, true), 1500)]).collect();
                Question { plays: each[r].clone(), answers: degs.iter().map(|s| s.to_string()).collect(), right: r, each, target: None }
            }
            5 => {
                // four of the progressions, one of them played
                let mut pool: Vec<usize> = (0..PROGS.len()).collect();
                let mut pick = Vec::new();
                while pick.len() < 4 { let i = self.rand(pool.len()); pick.push(pool.remove(i)); }
                let r = self.rand(4);
                let key = root;
                let each: Vec<_> = pick.iter().map(|&p| PROGS[p].1.iter().map(|&(off, maj)| {
                    let c = Chord { root: (key + off) % 12, tones: if maj { vec![0, 4, 7] } else { vec![0, 3, 7] } };
                    (c.voicing(0, 0, true), 800)
                }).collect::<Vec<_>>()).collect();
                Question { plays: each[r].clone(), answers: pick.iter().map(|&p| PROGS[p].0.to_string()).collect(), right: r, each, target: None }
            }
            _ => {
                let shapes: [(&str, &[u8]); 3] = [("", &[0, 4, 7]), ("m", &[0, 3, 7]), ("7", &[0, 4, 7, 10])];
                let s = self.rand(if self.passed[2] { 3 } else { 2 });
                let c = Chord { root, tones: shapes[s].1.to_vec() };
                let name = format!("{}{}", NOTE_NAMES[root as usize], shapes[s].0);
                Question { plays: vec![], answers: vec![name], right: 0, each: vec![vec![(c.voicing(0, 0, false), 1400)]], target: Some(c.pcs()) }
            }
        }
    }

    fn new_question(&mut self, out: &mut Vec<Vec<u8>>) {
        let q = self.make();
        self.answered = None;
        self.held_ok_since = None;
        let plays = q.plays.clone();
        self.q = Some(q);
        if !plays.is_empty() { self.schedule(&plays, out); } else { self.stop_sound(out); }
    }

    fn record(&mut self, right: bool) {
        let h = &mut self.history[self.lesson];
        h.push(right);
        if h.len() > 10 { h.remove(0); }
        self.streak = if right { self.streak + 1 } else { 0 };
        if h.len() >= 10 && h.iter().filter(|&&x| x).count() >= 8 && !self.passed[self.lesson] {
            self.passed[self.lesson] = true;
        }
        self.save();
    }

    /// The course's part of the Chords panel; `down`: the keys held now (for "Play it yourself").
    pub fn ui(&mut self, ui: &mut egui::Ui, down: &[u8]) -> Vec<Vec<u8>> {
        self.load();
        let mut out = Vec::new();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Chord training").strong());
            let done = self.passed.iter().filter(|&&p| p).count();
            ui.label(egui::RichText::new(format!("{done} of {} lessons passed", LESSONS.len())).size(13.0).color(Color32::from_gray(170)));
        });
        // the lessons
        ui.horizontal_wrapped(|ui| {
            for (i, (name, _)) in LESSONS.iter().enumerate() {
                let open = self.unlocked(i);
                let label = format!("{}{} {}", if self.passed[i] { "✔ " } else { "" }, i + 1, name);
                let b = ui.add_enabled(open, egui::SelectableLabel::new(self.lesson == i, egui::RichText::new(label).size(13.0)))
                    .on_disabled_hover_text("Pass the lesson before (8 right of the last 10) to open this one");
                if b.clicked() && self.lesson != i { self.lesson = i; self.q = None; self.answered = None; self.streak = 0; self.stop_sound(&mut out); self.save(); }
            }
        });
        ui.label(egui::RichText::new(LESSONS[self.lesson].1).size(13.0).color(Color32::from_gray(190)));
        let Some(q) = self.q.clone() else {
            if ui.button(egui::RichText::new("▶ Start").strong()).clicked() { self.new_question(&mut out); }
            return out;
        };
        // play it yourself: watch the keys
        if let Some(target) = &q.target {
            ui.label(egui::RichText::new(format!("Play {}", q.answers[0])).size(26.0).strong().color(Color32::from_rgb(255, 210, 120)));
            let mut pcs: Vec<u8> = down.iter().map(|n| n % 12).collect();
            pcs.sort(); pcs.dedup();
            let mut t = target.clone(); t.sort();
            let ok = pcs == t;
            if self.answered.is_none() {
                if ok {
                    let since = *self.held_ok_since.get_or_insert(Instant::now());
                    if since.elapsed() > Duration::from_millis(350) { self.answered = Some((0, true)); self.record(true); self.next_at = Some(Instant::now() + Duration::from_millis(1300)); }
                } else { self.held_ok_since = None; }
                let shown: Vec<&str> = pcs.iter().map(|p| NOTE_NAMES[*p as usize]).collect();
                ui.label(egui::RichText::new(if shown.is_empty() { "Hold the chord's notes on the FM-1…".to_string() } else { format!("You're holding {}", shown.join(" ")) }).size(14.0));
                ui.horizontal(|ui| {
                    if ui.button("Hear it").clicked() { let p = q.each[0].clone(); self.schedule(&p, &mut out); }
                    if ui.button("Show me").on_hover_text("The notes, then the next chord").clicked() {
                        let names: Vec<&str> = target.iter().map(|p| NOTE_NAMES[*p as usize]).collect();
                        self.answered = Some((0, false)); self.record(false);
                        let p = q.each[0].clone(); self.schedule(&p, &mut out);
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("train-show"), names.join(" ")));
                    }
                });
            }
        } else {
            ui.horizontal(|ui| {
                if ui.button("🔁 Hear it again").clicked() { let p = q.plays.clone(); self.schedule(&p, &mut out); }
                if ui.button("Arpeggio").on_hover_text("The same notes one at a time").clicked() {
                    let p: Vec<(Vec<u8>, u64)> = q.plays.iter().flat_map(|(n, _)| n.iter().map(|&x| (vec![x], 380)).collect::<Vec<_>>()).collect();
                    self.schedule(&p, &mut out);
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (i, a) in q.answers.iter().enumerate() {
                    let fill = match self.answered {
                        Some(_) if i == q.right => Color32::from_rgb(60, 150, 80),
                        Some((x, false)) if x == i => Color32::from_rgb(170, 60, 50),
                        _ => Color32::from_gray(60),
                    };
                    let b = ui.add_enabled(self.answered.is_none(), egui::Button::new(egui::RichText::new(a).size(15.0)).fill(fill).min_size(egui::vec2(90.0, 34.0)));
                    if b.clicked() {
                        let right = i == q.right;
                        self.answered = Some((i, right));
                        self.record(right);
                        if right { self.next_at = Some(Instant::now() + Duration::from_millis(1100)); }
                        else {
                            // the right one, then yours
                            let mut p = q.each[q.right].clone();
                            p.extend(q.each[i].clone());
                            self.schedule(&p, &mut out);
                        }
                    }
                }
            });
        }
        match self.answered {
            Some((_, true)) => { ui.label(egui::RichText::new(if self.streak >= 3 { format!("Right! {} in a row", self.streak) } else { "Right!".into() }).size(16.0).color(Color32::from_rgb(110, 210, 120))); }
            Some((_, false)) => {
                let show: Option<String> = ui.ctx().data(|d| d.get_temp(egui::Id::new("train-show")));
                let msg = if q.target.is_some() { format!("Its notes: {}", show.unwrap_or_default()) } else { format!("It was {}. You heard it, then yours.", q.answers[q.right]) };
                ui.label(egui::RichText::new(msg).size(15.0).color(Color32::from_rgb(255, 150, 120)));
                if ui.button("Next ▶").clicked() { self.new_question(&mut out); }
            }
            None => {}
        }
        // the last ten
        let h = &self.history[self.lesson];
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Last 10").size(12.0).color(Color32::from_gray(160)));
            for i in 0..10 {
                let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                let c = match h.get(i) { Some(true) => Color32::from_rgb(90, 200, 110), Some(false) => Color32::from_rgb(200, 80, 70), None => Color32::from_gray(60) };
                ui.painter().circle_filled(r.center(), 5.0, c);
            }
            if self.passed[self.lesson] { ui.label(egui::RichText::new("Lesson passed ✔").size(13.0).color(Color32::from_rgb(110, 210, 120))); }
            else { ui.label(egui::RichText::new("8 of 10 to pass").size(12.0).color(Color32::from_gray(160))); }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_lesson_makes_questions() {
        let mut t = Trainer::default();
        t.passed = vec![true; LESSONS.len()];
        for l in 0..LESSONS.len() {
            t.lesson = l;
            for _ in 0..50 {
                let q = t.make();
                assert!(q.right < q.answers.len().max(1));
                assert!(q.each.len() == q.answers.len() || q.target.is_some());
                for (notes, _) in q.plays.iter().chain(q.each.iter().flatten()) { assert!(notes.iter().all(|&n| (24..=96).contains(&n)), "lesson {l}: {notes:?}"); }
            }
        }
    }
    #[test]
    fn passing_unlocks_the_next() {
        let mut t = Trainer::default();
        assert!(!t.unlocked(1));
        for i in 0..10 { t.history[0].push(i != 3); }
        t.history[0].pop();
        t.lesson = 0;
        t.record(true);
        assert!(t.passed[0] && t.unlocked(1) && !t.unlocked(2));
    }
}
