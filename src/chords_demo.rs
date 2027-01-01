//! FM1_CHORDS_DEMO=<file>: the Chords panel presses its own buttons on cue, for videos. Each time the file is
//! written, its script starts again from 0 s. A line is "<seconds> <action> [args]"; every press is marked with a gold
//! ring (and the chord lit) so a viewer sees where it happened. Without the variable nothing here runs.
//!
//! Actions: key C Major · view G Major · fifths +1 · mode Minor · home · back · press Am [ms] [row] · add on|off ·
//! inv 1 · oct +1 · bass on|off · beats <step> <n> · play · stop · loop on|off · bpm 90 · clear · save ·
//! melody <ms> 64 62 60 (0 = a rest) · hold 60 64 67 · release · match · pick Am · ring <id> [ms] · scroll <y> ·
//! smooth on|off · silence

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{self, Color32, Rect, Stroke};

use crate::chords::{matches, Chords, Key, MODES, NOTE_NAMES};

#[derive(Default)]
pub struct Demo {
    path: Option<PathBuf>,
    stamp: Option<SystemTime>,
    script: Vec<(f64, String)>,
    t0: Option<Instant>,
    next: usize,
    /// a palette chord lit as if pressed: (row, name)
    pub lit: Option<(usize, String)>,
    let_go_at: Option<Instant>,
    /// notes the demo is "playing" on a keyboard (the guide and the matcher see them)
    pub down: Vec<u8>,
    melody: Vec<(Instant, u8, bool)>,
    rings: Vec<(String, Instant, Duration)>,
    /// the panel's scroll: where it is and where it's going (main.rs applies it)
    scroll_now: f32,
    scroll_to: Option<f32>,
    pub smooth: Option<bool>,
    checked: Option<Instant>,
    /// a magenta square for 200 ms when a script starts: the film finds the scene's start by it
    marker: Option<Instant>,
}

fn key_of(words: &[&str]) -> Option<Key> {
    let first = words.first()?;
    let root = NOTE_NAMES.iter().position(|n| n.eq_ignore_ascii_case(first))? as u8;
    let mode_name = words[1..].join(" ");
    let mode = MODES.iter().position(|m| m.0.eq_ignore_ascii_case(&mode_name)).unwrap_or(0);
    Some(Key { root, mode })
}

impl Demo {
    pub fn active(&self) -> bool {
        self.t0.is_some() && (self.marker.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) || self.next < self.script.len() || !self.melody.is_empty() || self.let_go_at.is_some() || !self.rings.is_empty() || self.scroll_to.is_some())
    }

    /// The scroll offset to apply this frame, while the demo moves the panel.
    pub fn scroll(&mut self) -> Option<f32> {
        let to = self.scroll_to?;
        let d = to - self.scroll_now;
        if d.abs() < 1.0 { self.scroll_now = to; self.scroll_to = None; } else { self.scroll_now += d * 0.12; }
        Some(self.scroll_now)
    }

    fn reload(&mut self) {
        if self.path.is_none() {
            match std::env::var_os("FM1_CHORDS_DEMO") { Some(p) => self.path = Some(PathBuf::from(p)), None => return }
        }
        let now = Instant::now();
        if self.checked.is_some_and(|t| now.duration_since(t) < Duration::from_millis(200)) { return; }
        self.checked = Some(now);
        let Some(p) = &self.path else { return };
        let Ok(stamp) = std::fs::metadata(p).and_then(|m| m.modified()) else { return };
        if self.stamp == Some(stamp) { return; }
        self.stamp = Some(stamp);
        let text = std::fs::read_to_string(p).unwrap_or_default();
        self.script = text.lines().filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') { return None; }
            let (t, rest) = l.split_once(char::is_whitespace)?;
            Some((t.parse().ok()?, rest.trim().to_string()))
        }).collect();
        self.script.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        self.t0 = Some(now);
        self.next = 0;
        self.marker = Some(now);
    }

    fn ring(&mut self, id: impl Into<String>, ms: u64) {
        self.rings.push((id.into(), Instant::now(), Duration::from_millis(ms)));
    }

    pub fn run(&mut self, c: &mut Chords, out: &mut Vec<Vec<u8>>, dir: &Path) {
        self.reload();
        let now = Instant::now();
        // notes of a melody, on time
        let due: Vec<(u8, bool)> = self.melody.iter().filter(|m| m.0 <= now).map(|m| (m.1, m.2)).collect();
        self.melody.retain(|m| m.0 > now);
        for (n, on) in due {
            if on { out.push(vec![0x90, n, 100]); if !self.down.contains(&n) { self.down.push(n); } } else { out.push(vec![0x80, n, 0]); self.down.retain(|&x| x != n); }
        }
        if self.let_go_at.is_some_and(|t| now >= t) {
            self.let_go_at = None;
            self.lit = None;
            c.let_go(out);
        }
        self.rings.retain(|r| now.duration_since(r.1) < r.2);
        let Some(t0) = self.t0 else { return };
        let t = now.duration_since(t0).as_secs_f64();
        while self.next < self.script.len() && self.script[self.next].0 <= t {
            let line = self.script[self.next].1.clone();
            self.next += 1;
            self.act(&line, c, out, dir);
        }
    }

    fn act(&mut self, line: &str, c: &mut Chords, out: &mut Vec<Vec<u8>>, dir: &Path) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let on = |i: usize| w.get(i).is_some_and(|s| *s == "on");
        let num = |i: usize, d: i64| w.get(i).and_then(|s| s.parse::<i64>().ok()).unwrap_or(d);
        match w.first().copied().unwrap_or("") {
            "key" => if let Some(k) = key_of(&w[1..]) { c.view = k; c.home = k; self.ring("homeline", 1200); },
            "view" => if let Some(k) = key_of(&w[1..]) { c.view = k; self.ring("root", 1200); },
            "fifths" => { let s = num(1, 1) as i32; c.view = c.view.fifths(s); self.ring(if s > 0 { "next" } else { "prev" }, 1000); }
            "mode" => if let Some(m) = MODES.iter().position(|m| m.0.eq_ignore_ascii_case(&w[1..].join(" "))) { c.view.mode = m; self.ring("mode", 1200); },
            "home" => { self.ring("makehome", 1000); c.home = c.view; }
            "back" => { self.ring("back", 1000); c.view = c.home; }
            "press" => {
                let name = w.get(1).copied().unwrap_or("C");
                let ms = num(2, 900) as u64;
                let pal = c.view.palette();
                let row = w.get(3).and_then(|s| s.parse::<usize>().ok()).or_else(|| pal.iter().position(|(_, cs)| cs.iter().any(|x| x.name() == name)));
                if let Some(ri) = row {
                    if let Some(ch) = pal[ri].1.iter().find(|x| x.name() == name).cloned() {
                        self.ring(format!("chord:{ri}:{name}"), ms.max(700) + 300);
                        self.lit = Some((ri, name.to_string()));
                        c.press_chord(&ch, out);
                        self.let_go_at = Some(Instant::now() + Duration::from_millis(ms));
                    }
                }
            }
            "add" => { c.add_on_click = on(1); self.ring("add", 1000); }
            "inv" => { c.inversion = num(1, 0).clamp(0, 3) as usize; self.ring(format!("inv{}", c.inversion), 1000); }
            "oct" => { let d = num(1, 1) as i8; c.octave = (c.octave + d).clamp(-2, 2); self.ring(if d > 0 { "oct+" } else { "oct-" }, 900); }
            "bass" => { c.bass = on(1); self.ring("bass", 1000); }
            "beats" => { let i = num(1, 0) as usize; if let Some(s) = c.steps.get_mut(i) { s.beats = num(2, 4) as u32; } self.ring(format!("step{i}"), 900); }
            "play" => { self.ring("play", 900); c.start_pub(out); }
            "stop" => { self.ring("play", 900); c.stop_pub(out); }
            "loop" => { c.looping = on(1); self.ring("loop", 900); }
            "bpm" => { c.bpm = num(1, 90).clamp(40, 200) as u32; self.ring("bpm", 1000); }
            "clear" => { self.ring("clear", 900); c.stop_pub(out); c.steps.clear(); }
            "save" => { self.ring("save", 1200); c.save_file(dir, false); }
            "melody" => {
                let ms = num(1, 400) as u64;
                let mut at = Instant::now();
                for n in w.iter().skip(2).filter_map(|s| s.parse::<u8>().ok()) {
                    if n > 0 {
                        self.melody.push((at, n, true));
                        self.melody.push((at + Duration::from_millis(ms * 9 / 10), n, false));
                    }
                    at += Duration::from_millis(ms);
                }
            }
            "hold" => for n in w.iter().skip(1).filter_map(|s| s.parse::<u8>().ok()) { out.push(vec![0x90, n, 100]); if !self.down.contains(&n) { self.down.push(n); } },
            "release" => { for n in self.down.drain(..) { out.push(vec![0x80, n, 0]); } }
            "match" => { self.ring("match", 1200); c.suggestions = matches(&c.heard_notes(), &c.home, 6); }
            "pick" => {
                let name = w.get(1).copied().unwrap_or("");
                if let Some(ch) = c.suggestions.iter().find(|x| x.name() == name).cloned() {
                    self.ring(format!("sugg:{name}"), 1300);
                    let add = c.add_on_click;
                    c.press_chord(&ch, out);
                    let _ = add;
                    self.let_go_at = Some(Instant::now() + Duration::from_millis(1200));
                }
            }
            "ring" => { let id = w.get(1).copied().unwrap_or("").to_string(); self.ring(id, num(2, 1500) as u64); }
            "scroll" => { self.scroll_to = Some(num(1, 0) as f32); }
            "smooth" => { self.smooth = Some(on(1)); }
            "reset" => {
                self.melody.clear(); for n in self.down.drain(..) { out.push(vec![0x80, n, 0]); }
                self.lit = None; self.let_go_at = None; self.rings.clear();
                c.stop_pub(out); c.let_go(out);
                let k = Key { root: 0, mode: 0 };
                c.view = k; c.home = k; c.inversion = 0; c.octave = 0; c.bass = false; c.add_on_click = false;
                c.steps.clear(); c.bpm = 90; c.looping = true; c.suggestions.clear(); c.note.clear(); c.current = None;
                self.scroll_now = 1.0; self.scroll_to = Some(0.0);
            }
            "style" => { if let Some(i) = crate::band::STYLES.iter().position(|n| n.eq_ignore_ascii_case(&w[1..].join(" "))) { c.band_style = i; } self.ring("bandstyle", 1200); }
            "band" => { self.ring("bandplay", 1000); if on(1) { c.stop_pub(out); c.band.start(w.get(2).is_some_and(|x| *x == "count")); } else { c.band.stop(); } }
            "open" => { c.analyzer.open_file(std::path::PathBuf::from(w[1..].join(" "))); }
            "mark" => { if let (Some(a), Some(b)) = (w.get(1).and_then(|x| x.parse().ok()), w.get(2).and_then(|x| x.parse().ok())) { c.analyzer.a = a; c.analyzer.b = b; } }
            "analyze" => { c.analyzer.run(); }
            "silence" => { self.melody.clear(); for n in self.down.drain(..) { out.push(vec![0x80, n, 0]); } self.lit = None; self.let_go_at = None; c.stop_pub(out); }
            _ => if !w.is_empty() { if let Some(id) = c.film(&w) { self.ring(id, 1000); } }
        }
    }

    /// Gold rings over what the script pressed, fading out.
    pub fn paint(&self, ui: &egui::Ui, rects: &HashMap<String, Rect>) {
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("chords-demo")));
        let now = Instant::now();
        if self.marker.is_some_and(|t| now.duration_since(t) < Duration::from_millis(200)) {
            p.rect_filled(Rect::from_min_size(ui.ctx().screen_rect().min, egui::vec2(40.0, 40.0)), 0.0, Color32::from_rgb(255, 0, 255));
        }
        if self.rings.is_empty() { return; }
        for (id, at, len) in &self.rings {
            let Some(r) = rects.get(id) else { continue };
            let k = now.duration_since(*at).as_secs_f32() / len.as_secs_f32();
            let a = if k < 0.7 { 1.0 } else { ((1.0 - k) / 0.3).max(0.0) };
            let grow = 4.0 + 6.0 * (1.0 - (k * 4.0).min(1.0));
            let col = Color32::from_rgba_unmultiplied(255, 205, 40, (255.0 * a) as u8);
            p.rect_stroke(r.expand(grow), 9.0, Stroke::new(4.0, col), egui::StrokeKind::Outside);
        }
    }
}
