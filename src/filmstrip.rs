//! Connect: a strip of film with a sound in each frame. It moves one frame at a time, as in a projector; the frame in
//! the light is heard, until one is clicked.

use crate::band::{Band, File, Part, Place, Song, DRUMS, GROOVE_ROWS, PARTS};
use eframe::egui::{self, Color32, FontId, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub enum Frame { /** one of the band's own (General MIDI) */ Own(u8), File(String) }

pub struct Strip {
    pub part: usize,
    /// one drum (files only), or the whole kit
    pub drum: Option<usize>,
    pub files: bool,
    frames: Vec<Frame>,
    /// the frame in the light (it goes round), where the film is, and since when it's there
    at: i64, pos: f32, since: Instant, sounded: bool,
    pub paused: bool,
    scan: Option<mpsc::Receiver<Vec<String>>>,
    pictures: Arc<Mutex<HashMap<(usize, u8), Vec<f32>>>>,
}

pub enum Done { No, Use(Frame), Close }

const KITS: [(u8, &str); 9] = [(0, "Standard kit"), (8, "Room kit"), (16, "Power kit"), (24, "Electronic kit"), (25, "TR-808 kit"), (32, "Jazz kit"), (40, "Brush kit"), (48, "Orchestra kit"), (56, "Sound effects")];
const KINDS: &[&str] = &["wav", "mp3", "m4a", "aac", "aif", "aiff", "flac", "ogg"];
const HOLD: Duration = Duration::from_millis(1900);

/// The band's own sounds that suit a part, the likeliest first.
fn own(part: usize) -> Vec<Frame> {
    let list: Vec<u8> = match part {
        DRUMS => KITS.iter().map(|k| k.0).collect(),
        1 => (32..40).chain([43, 58, 87]).collect(),
        2 => (0..8).chain(16..32).chain(48..55).chain(88..96).collect(),
        _ => [4, 11, 73, 65, 48, 80].into_iter().chain((0..32).chain(40..47).chain(56..88).filter(|p| ![4, 11, 73, 65, 80].contains(p))).collect(),
    };
    list.into_iter().map(Frame::Own).collect()
}

/// The sound files in a folder and the folders in it, by name.
pub fn look_in(dir: &std::path::Path) -> Vec<String> {
    let (mut out, mut todo, mut seen) = (vec![], vec![(dir.to_path_buf(), 0)], 0);
    while let Some((d, deep)) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 50_000 || out.len() >= 2000 { todo.clear(); break; }
            if e.file_name().to_string_lossy().starts_with('.') { continue; }
            // (links aren't followed: no going round)
            let Ok(t) = e.file_type() else { continue };
            let p = e.path();
            if t.is_dir() { if deep < 5 { todo.push((p, deep + 1)); } }
            else if t.is_file() && p.extension().is_some_and(|x| KINDS.contains(&x.to_string_lossy().to_lowercase().as_str())) { out.push(p.to_string_lossy().to_string()); }
        }
    }
    out.sort_by_key(|p| p.to_lowercase());
    out
}

/// A part put in a frame's sound.
pub fn wear(parts: &mut [Part; 4], kit: &mut [Option<String>; 6], part: usize, drum: Option<usize>, f: &Frame) {
    let p = &mut parts[part];
    p.on = true;
    match (f, drum) {
        (Frame::Own(n), _) => { p.place = Place::Computer; p.program = Some(*n); if part == DRUMS { *kit = Default::default(); } }
        (Frame::File(f), Some(d)) if part == DRUMS => { p.place = Place::Computer; kit[d] = Some(f.clone()); }
        (Frame::File(f), _) => { if p.place != Place::Sample(f.clone()) { p.octave = 0; } p.place = Place::Sample(f.clone()); }
    }
}

impl Strip {
    pub fn new(part: usize, now: Option<u8>) -> Strip {
        let frames = own(part);
        let at = now.and_then(|n| frames.iter().position(|f| *f == Frame::Own(n))).unwrap_or(0) as i64;
        let pictures: Arc<Mutex<HashMap<(usize, u8), Vec<f32>>>> = Default::default();
        // the pictures of the band's own sounds: each played once, unheard, on a thread of its own
        if !cfg!(test) {
            let (todo, pics) = (frames.clone(), pictures.clone());
            std::thread::spawn(move || {
                let Some(font) = crate::rich::font() else { return };
                for f in todo {
                    if Arc::strong_count(&pics) < 2 { return; }     // (closed)
                    let Frame::Own(n) = f else { continue };
                    let Ok(mut s) = rustysynth::Synthesizer::new(&font, &rustysynth::SynthesizerSettings::new(22_050)) else { return };
                    let ch = if part == DRUMS { 9 } else { 0 };
                    s.process_midi_message(ch, 0xC0, n as i32, 0);
                    let (mut l, mut r, mut all) = (vec![0f32; 5512], vec![0f32; 5512], vec![]);
                    for note in phrase(part, None) { s.note_on(ch, note.1 as i32, 100); s.render(&mut l, &mut r); all.extend_from_slice(&l); if part != DRUMS { s.note_off(ch, note.1 as i32); } }
                    pics.lock().unwrap().insert((part, n), crate::mix::picture(&all, 40));
                }
            });
        }
        Strip { part, drum: None, files: false, frames, at, pos: at as f32 - 1.0, since: Instant::now(), sounded: false, paused: false, scan: None, pictures }
    }
    /// The files of a folder in place of the band's own.
    pub fn open_folder(&mut self, dir: &str) {
        self.files = true;
        if self.part == DRUMS && self.drum.is_none() { self.drum = Some(0); }
        self.frames.clear(); self.go(0); self.pos = -1.0;
        let (tx, rx) = mpsc::channel();
        let d = std::path::PathBuf::from(dir);
        std::thread::spawn(move || { let _ = tx.send(look_in(&d)); });
        self.scan = Some(rx);
    }
    pub fn open_own(&mut self) { self.files = false; self.drum = None; self.scan = None; self.frames = own(self.part); self.go(0); self.pos = -1.0; }
    fn go(&mut self, to: i64) { self.at = to; self.sounded = false; self.since = Instant::now(); }
    fn frame(&self, i: i64) -> Option<&Frame> { if self.frames.is_empty() { None } else { self.frames.get(i.rem_euclid(self.frames.len() as i64) as usize) } }
    fn name(&self, f: &Frame) -> String {
        match f {
            Frame::Own(n) if self.part == DRUMS => KITS.iter().find(|k| k.0 == *n).map_or("Kit", |k| k.1).into(),
            Frame::Own(n) => crate::rich::GM.get(*n as usize).copied().unwrap_or("Sound").into(),
            Frame::File(p) => std::path::Path::new(p).file_stem().map_or_else(|| p.clone(), |n| n.to_string_lossy().to_string()),
        }
    }
    /// The sound in the light, for the band to play while it's playing.
    pub fn trying(&self) -> Option<&Frame> { self.frame(self.at).filter(|_| self.sounded) }
    /// The files near the light, read ahead.
    pub fn near(&self) -> Vec<String> {
        let n = (self.frames.len() as i64).min(5);
        (0..n).filter_map(|i| self.frame(self.at - 1 + i)).filter_map(|f| if let Frame::File(p) = f { Some(p.clone()) } else { None }).collect()
    }

    /// Moves, sounds and draws it. `song`: the band as it is, `live`: the band is playing this part now.
    pub fn ui(&mut self, ui: &mut egui::Ui, band: &mut Band, song: &Song, live: bool, folder: &mut Option<String>) -> Done {
        let mut done = Done::No;
        if let Some(got) = self.scan.as_ref().and_then(|s| s.try_recv().ok()) { self.scan = None; self.frames = got.into_iter().map(Frame::File).collect(); self.go(0); self.pos = -1.0; }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("{}: click the sound you want", self.drum.map_or(PARTS[self.part], |d| GROOVE_ROWS[d].0))).size(17.0).color(Color32::WHITE));
            if ui.button("Close").clicked() { done = Done::Close; }
        });
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.files, "The band's sounds").clicked() && self.files { self.open_own(); }
            if ui.selectable_label(self.files, "My sounds").clicked() && !self.files {
                if folder.is_none() { *folder = pick_folder(); }
                if let Some(f) = folder.clone() { self.open_folder(&f); }
            }
            if self.files && ui.button("Folder…").on_hover_text("Shows every sound in a folder on this computer").clicked() { if let Some(f) = pick_folder() { *folder = Some(f.clone()); self.open_folder(&f); } }
            if ui.button("One file…").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Sound", KINDS).pick_file() {
                    let p = p.to_string_lossy().to_string();
                    band.forget(&p);
                    self.files = true; self.scan = None;
                    if self.part == DRUMS && self.drum.is_none() { self.drum = Some(0); }
                    self.frames = vec![Frame::File(p)]; self.go(0); self.pos = -1.0;
                }
            }
        });
        if self.part == DRUMS && self.files {
            ui.horizontal(|ui| { for (d, (n, _)) in GROOVE_ROWS.iter().enumerate() { if ui.selectable_label(self.drum == Some(d), *n).clicked() { self.drum = Some(d); self.go(self.at); } } });
        }
        if self.frames.is_empty() {
            if self.scan.is_some() { ui.horizontal(|ui| { ui.spinner(); ui.label("Looking for sounds…"); }); } else { ui.label(egui::RichText::new("No sounds in this folder. Press Folder… to pick another.").color(Color32::from_rgb(255, 196, 40))); }
            return done;
        }
        // it glides to the next frame, stops there, and is heard
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        self.pos += (self.at as f32 - self.pos) * (1.0 - (-dt * 10.0).exp());
        let here = (self.at as f32 - self.pos).abs() < 0.03;
        if here { self.pos = self.at as f32; }
        let cur = self.frame(self.at).cloned().unwrap();
        let state = if let Frame::File(p) = &cur { band.file(p) } else { None };
        let (bad, ready) = match (&cur, &state) { (Frame::Own(_), _) | (_, Some(File::Ready(_))) => (false, true), (_, Some(File::Bad(_))) => (true, false), _ => (false, false) };
        if here && !self.sounded && (ready || bad) {
            self.sounded = true; self.since = Instant::now();
            if ready && !live {
                let mut s = song.clone();
                wear(&mut s.parts, &mut s.kit, self.part, self.drum, &cur);
                band.phrase(&s, self.part, &phrase(self.part, self.drum));
            }
        }
        // (with the band playing: a whole bar of it)
        let hold = if bad { Duration::from_millis(500) } else if live { HOLD.max(Duration::from_secs_f64(240.0 / song.bpm.max(20) as f64)) } else { HOLD };
        if self.sounded && !self.paused && self.since.elapsed() > hold { self.go(self.at + 1); }
        ui.ctx().request_repaint();

        // the film
        let w = ui.available_width().min(ui.clip_rect().width() - 16.0);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 176.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter_at(r);
        p.rect_filled(r, 4.0, Color32::from_rgb(24, 20, 17));
        let (fw, gap) = (164.0, 12.0);
        let step = fw + gap;
        // the sprocket holes, eight to a frame, top and bottom, moving with it
        let pitch = step / 8.0;
        let slide = (self.pos * step).rem_euclid(pitch);
        for i in -1..=(w / pitch) as i32 + 1 {
            let x = r.center().x - step * 0.5 + i as f32 * pitch - slide - ((w * 0.5 / pitch).floor() - 4.0) * pitch;
            for y in [r.top() + 11.0, r.bottom() - 11.0] { p.rect_filled(Rect::from_center_size(egui::pos2(x + pitch * 0.5, y), egui::vec2(11.0, 12.0)), 3.0, Color32::from_rgb(214, 206, 190)); }
        }
        let first = self.pos.round() as i64;
        let mut hit = None;
        for i in first - 2..=first + 2 {
            let Some(f) = self.frame(i) else { continue };
            let c = egui::pos2(r.center().x + (i as f32 - self.pos) * step, r.center().y);
            let cell = Rect::from_center_size(c, egui::vec2(fw, 126.0));
            if !cell.intersects(r) { continue; }
            let lit = i == self.at && here;
            let over = resp.hover_pos().is_some_and(|m| cell.contains(m));
            p.rect_filled(cell, 3.0, if lit { Color32::from_rgb(92, 62, 24) } else if over { Color32::from_rgb(66, 54, 42) } else { Color32::from_rgb(48, 41, 35) });
            // its sound, drawn; the part heard so far is bright
            let pic = match f { Frame::Own(n) => self.pictures.lock().unwrap().get(&(self.part, *n)).cloned(), Frame::File(x) => match band.file(x) { Some(File::Ready(s)) => Some(s.shape.clone()), _ => None } };
            let heard = if lit && self.sounded { self.since.elapsed().as_secs_f32() / hold.as_secs_f32() } else { 0.0 };
            let mid = cell.top() + 42.0;
            match pic {
                Some(v) => for (j, h) in v.iter().enumerate() {
                    let x = cell.left() + 10.0 + (j as f32 + 0.5) * (fw - 20.0) / v.len() as f32;
                    let h = (h * 30.0).max(1.0);
                    p.line_segment([egui::pos2(x, mid - h), egui::pos2(x, mid + h)], Stroke::new(2.4f32, if (j as f32) < heard * v.len() as f32 { Color32::from_rgb(255, 226, 120) } else if lit { Color32::from_rgb(222, 150, 66) } else { Color32::from_gray(135) }));
                },
                None => { p.line_segment([egui::pos2(cell.left() + 10.0, mid), egui::pos2(cell.right() - 10.0, mid)], Stroke::new(2.0f32, Color32::from_gray(110))); }
            }
            let text = if matches!(f, Frame::File(x) if matches!(band.file(x), Some(File::Bad(_)))) { format!("{}: can't be read", self.name(f)) } else { self.name(f) };
            let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(17.0), if lit { Color32::WHITE } else { Color32::from_gray(205) }, fw - 14.0);
            job.wrap.max_rows = 2; job.wrap.break_anywhere = false; job.halign = egui::Align::Center;
            let g = ui.fonts(|x| x.layout_job(job));
            p.galley(egui::pos2(cell.center().x, cell.top() + 80.0), g, Color32::WHITE);
            if lit { p.rect_stroke(cell.expand(3.0), 4.0, Stroke::new(3.0f32, Color32::from_rgb(255, 196, 40)), egui::StrokeKind::Outside); }
            if over { hit = Some(f.clone()); }
        }
        if resp.clicked() { if let Some(f) = hit { done = Done::Use(f); } }
        ui.horizontal(|ui| {
            if ui.button("◀").on_hover_text("The sound before").clicked() { self.go(self.at - 1); self.paused = true; }
            if ui.button(if self.paused { "▶ Go on" } else { "■ Hold here" }).clicked() { self.paused = !self.paused; }
            if ui.button("▶").on_hover_text("The next sound").clicked() { self.go(self.at + 1); self.paused = true; }
            if ui.button("Hear again").clicked() { self.go(self.at); }
            let name = self.name(&cur);
            let b = egui::Button::new(egui::RichText::new(format!("Use {name}")).size(16.0).color(Color32::BLACK)).fill(Color32::from_rgb(255, 196, 40)).truncate();
            if ui.add_enabled(!bad, b).clicked() { done = Done::Use(cur.clone()); }
        });
        done
    }
}

/// What a sound plays to be heard: (when in ms, note, how long in ms).
pub fn phrase(part: usize, drum: Option<usize>) -> Vec<(u64, u8, u64)> {
    match (part, drum) {
        (DRUMS, Some(d)) => [0, 450, 900].iter().map(|t| (*t, GROOVE_ROWS[d].1, 200)).collect(),
        (DRUMS, None) => vec![(0, 36, 100), (0, 42, 100), (200, 42, 100), (400, 38, 100), (400, 42, 100), (600, 42, 100), (700, 36, 100), (800, 36, 100), (1000, 46, 100), (1200, 38, 100)],
        (1, _) => vec![(0, 36, 380), (400, 43, 180), (600, 45, 180), (800, 36, 700)],
        (2, _) => vec![(0, 60, 1400), (0, 64, 1400), (0, 67, 1400)],
        _ => vec![(0, 67, 280), (300, 72, 280), (600, 76, 900)],
    }
}

pub fn pick_folder() -> Option<String> { Some(rfd::FileDialog::new().pick_folder()?.to_string_lossy().to_string()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves_sounds_and_is_picked() {
        let ctx = egui::Context::default();
        let mut band = Band::new();
        let song = band.song();
        let mut s = Strip::new(1, Some(33));
        let mut folder = None;
        let mut frame = |s: &mut Strip, events: Vec<egui::Event>| {
            let mut got = None;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(470.0, 600.0))), events, predicted_dt: 0.05, ..Default::default() };
            let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { got = Some(s.ui(ui, &mut band, &song, true, &mut folder)); }); });
            got.unwrap()
        };
        for _ in 0..60 { frame(&mut s, vec![]); }
        assert_eq!(s.trying(), Some(&Frame::Own(33)));                 // it starts at the sound there is now, and stays a while
        s.since = Instant::now() - Duration::from_secs(9);
        for _ in 0..60 { frame(&mut s, vec![]); }
        assert_eq!(s.trying(), Some(&Frame::Own(34)));
        s.paused = true; s.since = Instant::now() - Duration::from_secs(9);
        frame(&mut s, vec![]); assert_eq!(s.trying(), Some(&Frame::Own(34)));
        // a click on the frame beside the lit one takes that one
        let pos = egui::pos2(235.0 + 130.0, 190.0);
        let b = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut s, vec![egui::Event::PointerMoved(pos)]); frame(&mut s, vec![b(true)]);
        let got = frame(&mut s, vec![b(false)]);
        assert!(matches!(got, Done::Use(Frame::Own(35))));
        let (mut parts, mut kit) = (crate::band::default_parts(), Default::default());
        wear(&mut parts, &mut kit, 2, None, &Frame::Own(18)); assert_eq!((parts[2].place.clone(), parts[2].program), (Place::Computer, Some(18)));
        wear(&mut parts, &mut kit, DRUMS, Some(1), &Frame::File("/a.wav".into())); assert_eq!(kit[1].as_deref(), Some("/a.wav"));
        wear(&mut parts, &mut kit, 3, None, &Frame::File("/b.wav".into())); assert_eq!(parts[3].place, Place::Sample("/b.wav".into()));
    }
    #[test]
    fn finds_the_sounds_in_a_folder() {
        let d = std::env::temp_dir().join(format!("film-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("more")).unwrap();
        for f in ["b.WAV", "a.mp3", "note.txt", ".hidden.wav", "more/c.flac"] { std::fs::write(d.join(f), b"x").unwrap(); }
        let names: Vec<String> = look_in(&d).iter().map(|p| p[d.to_string_lossy().len() + 1..].to_string()).collect();
        assert_eq!(names, ["a.mp3", "b.WAV", "more/c.flac"]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(look_in(&d).is_empty());
    }
}
