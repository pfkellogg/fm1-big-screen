//! Connect: a strip of film with a sound in each frame. It moves one frame at a time, as in a projector; the frame in
//! the light is heard, until one is clicked.

use crate::band::{Band, File, DRUMS, GROOVE_ROWS, PARTS};
use crate::tiles::{effect_name, Frame, Tile, EFFECTS, PLAYERS};
use crate::shelf::{self, Heard};
use eframe::egui::{self, Color32, FontId, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

/// What the strip shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab { /** the band's own sounds */ Own, /** the instruments on this computer */ Mine, /** sound files */ Files, Effects }

pub struct Strip {
    pub part: usize,
    /// one drum (files only), or the whole kit
    pub drum: Option<usize>,
    pub tab: Tab,
    frames: Vec<Frame>,
    /// the frame in the light (it goes round), where the film is, and since when it's there
    at: i64, pos: f32, since: Instant, sounded: bool,
    pub paused: bool,
    /// when it opened (the page scrolls to it)
    pub opened: Instant,
    scan: Option<mpsc::Receiver<Vec<String>>>,
    scanned: Instant,
}

pub enum Done { No, Use(Frame), /** into one of the FM-1's slots */ Slot(Frame), Close }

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

/// The pictures of the band's own sounds: each played once, unheard, on a thread of its own, when first looked at.
pub fn picture(part: usize, program: u8) -> Option<Vec<f32>> {
    static GOT: Mutex<Option<HashMap<(bool, u8), Option<Vec<f32>>>>> = Mutex::new(None);
    static ASK: Mutex<Option<mpsc::Sender<(bool, u8)>>> = Mutex::new(None);
    if cfg!(test) { return None; }
    let key = (part == DRUMS, program);
    let mut got = GOT.lock().unwrap();
    let all = got.get_or_insert_with(HashMap::new);
    if let Some(p) = all.get(&key) { return p.clone(); }
    all.insert(key, None);
    let mut ask = ASK.lock().unwrap();
    if ask.is_none() {
        let (tx, rx) = mpsc::channel::<(bool, u8)>();
        *ask = Some(tx);
        std::thread::spawn(move || {
            let Some(font) = crate::rich::font() else { return };
            for (drums, n) in rx {
                let Ok(mut s) = rustysynth::Synthesizer::new(&font, &rustysynth::SynthesizerSettings::new(22_050)) else { return };
                let (ch, part) = if drums { (9, DRUMS) } else { (0, 3) };
                s.process_midi_message(ch, 0xC0, n as i32, 0);
                let (mut l, mut r, mut all) = (vec![0f32; 5512], vec![0f32; 5512], vec![]);
                for note in phrase(part, None) { s.note_on(ch, note.1 as i32, 100); s.render(&mut l, &mut r); all.extend_from_slice(&l); if !drums { s.note_off(ch, note.1 as i32); } }
                if let Some(g) = GOT.lock().unwrap().as_mut() { g.insert((drums, n), Some(crate::mix::picture(&all, 40))); }
            }
        });
    }
    if let Some(a) = ask.as_ref() { let _ = a.send(key); }
    None
}
/// A frame's or a tile's name.
pub fn name(part: usize, usual: u8, f: &Frame) -> String {
    match f {
        Frame::Usual => name(part, usual, &Frame::Own(usual)),
        Frame::Own(n) if part == DRUMS => KITS.iter().find(|k| k.0 == *n).map_or("Kit", |k| k.1).into(),
        Frame::Own(n) => crate::rich::GM.get(*n as usize).copied().unwrap_or("Sound").into(),
        Frame::File(p) => std::path::Path::new(p).file_stem().map_or_else(|| p.clone(), |n| n.to_string_lossy().to_string()),
        Frame::Plug { name, .. } => name.clone(),
        Frame::Fx(n) => effect_name(*n),
    }
}
/// What's drawn for it: a sound's shape, a guitar, or an effect's sign.
pub fn draw(p: &egui::Painter, r: Rect, part: usize, usual: u8, f: &Frame, band: &Band, guitars: &[egui::TextureHandle], lit: bool, heard: f32) {
    let (low, high) = (if lit { Color32::from_rgb(222, 150, 66) } else { Color32::from_gray(135) }, Color32::from_rgb(255, 226, 120));
    let shape = match f {
        Frame::Usual => picture(part, usual),
        Frame::Own(n) => picture(part, *n),
        Frame::File(x) => match band.file(x) { Some(File::Ready(s)) => Some(s.shape.clone()), _ => None },
        Frame::Plug { id, .. } => match shelf::items().iter().find(|i| i.what.id == *id).map(|i| i.heard.clone()) { Some(Heard::Notes(w)) => match band.file(&w.to_string_lossy()) { Some(File::Ready(s)) => Some(s.shape.clone()), _ => None }, _ => None },
        Frame::Fx(n) => {
            let c = r.center();
            if let Some(t) = guitars.get(*n as usize) {
                let h = r.height(); let b = Rect::from_center_size(c, egui::vec2(h * 0.5, h));
                p.image(t.id(), b, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), if lit { Color32::WHITE } else { Color32::from_gray(150) });
                return;
            }
            let s = Stroke::new(2.5f32, if lit { high } else { low });
            let k = r.height() * 0.5;
            match (*n as usize).saturating_sub(PLAYERS) {
                0 | 2 => for d in [-0.62, 0.62] { let q = c + egui::vec2(d * k, 0.0); p.circle_stroke(q, k * 0.5, s); p.circle_filled(q, k * 0.14, s.color); },      // tape reels
                1 => { p.rect_stroke(Rect::from_center_size(c, egui::vec2(k, k * 1.6)), k * 0.5, s, egui::StrokeKind::Inside); for i in -1..=1 { p.line_segment([c + egui::vec2(-k * 0.25, i as f32 * k * 0.3), c + egui::vec2(k * 0.25, i as f32 * k * 0.3)], s); } }   // a tube
                3 => for d in [-0.25f32, 0.25] { let v: Vec<egui::Pos2> = (0..=30).map(|i| { let t = i as f32 / 30.0; c + egui::vec2((t - 0.5) * k * 3.0, (t * 9.4).sin() * k * 0.4 + d * k) }).collect(); p.add(egui::Shape::line(v, s)); },      // two waves
                4 => { p.circle_stroke(c, k * 0.75, s); p.line_segment([c - egui::vec2(k * 0.55, k * 0.3), c + egui::vec2(k * 0.55, k * 0.3)], s); p.circle_filled(c, k * 0.14, s.color); }       // a spinning horn
                7 => { let v: Vec<egui::Pos2> = (0..=60).map(|i| { let t = i as f32 / 60.0; let u = ((t * 3.0).fract() / 0.72).min(1.0); c + egui::vec2((t - 0.5) * k * 3.2, k * 0.7 - u * u * (3.0 - 2.0 * u) * k * 1.4) }).collect(); p.add(egui::Shape::line(v, s)); }      // swelling after each beat
                5 => for i in 1..=3 { p.add(egui::Shape::circle_stroke(c, k * 0.28 * i as f32, Stroke::new(3.2 - i as f32 * 0.7, s.color))); },     // rings in space
                _ => { let v: Vec<egui::Pos2> = (0..=24).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 24.0); c + egui::vec2(a.cos() * k * 0.8, a.sin() * k * 0.8 + k * 0.35) }).collect(); p.add(egui::Shape::line(v, s)); p.line_segment([c + egui::vec2(-k, k * 0.4), c + egui::vec2(k, k * 0.4)], s); p.line_segment([c + egui::vec2(0.0, -k * 0.45), c + egui::vec2(0.0, -k * 0.85)], s); }     // a dome
            }
            return;
        }
    };
    let (mid, top) = (r.center().y, r.height() * 0.5);
    match shape {
        Some(v) => for (j, h) in v.iter().enumerate() {
            let x = r.left() + (j as f32 + 0.5) * r.width() / v.len() as f32;
            let h = (h * top).max(1.0);
            p.line_segment([egui::pos2(x, mid - h), egui::pos2(x, mid + h)], Stroke::new((r.width() / v.len() as f32 * 0.6).max(1.0), if (j as f32) < heard * v.len() as f32 { high } else { low }));
        },
        None => { p.line_segment([egui::pos2(r.left(), mid), egui::pos2(r.right(), mid)], Stroke::new(2.0f32, Color32::from_gray(110))); }
    }
}

impl Strip {
    pub fn new(part: usize, tab: Tab, now: Option<u8>) -> Strip {
        let mut s = Strip { part, drum: None, tab, frames: vec![], at: 0, pos: -1.0, since: Instant::now(), sounded: false, paused: false, opened: Instant::now(), scan: None, scanned: Instant::now() };
        s.open(tab);
        if let Some(i) = now.and_then(|n| s.frames.iter().position(|f| *f == Frame::Own(n))) { s.at = i as i64; s.pos = i as f32 - 1.0; }
        s
    }
    /// Another kind of sounds (files: open_folder).
    pub fn open(&mut self, tab: Tab) {
        self.tab = tab; self.drum = None; self.scan = None;
        self.frames = match tab { Tab::Own => own(self.part), Tab::Effects => (0..EFFECTS as u8).map(Frame::Fx).collect(), Tab::Mine => Strip::mine(), Tab::Files => vec![] };
        self.go(0); self.pos = -1.0;
    }
    /// The instruments found so far: new ones first; the ones that don't open left out.
    fn mine() -> Vec<Frame> {
        let mut v = shelf::items(); v.retain(|i| i.heard != Heard::No);
        v.sort_by_key(|i| (!i.new, matches!(i.heard, Heard::Empty)));
        v.into_iter().map(|i| Frame::Plug { id: i.what.id, name: i.what.name }).collect()
    }
    /// The files of a folder in place of the band's own.
    pub fn open_folder(&mut self, dir: &str) {
        self.tab = Tab::Files;
        if self.part == DRUMS && self.drum.is_none() { self.drum = Some(0); }
        self.frames.clear(); self.go(0); self.pos = -1.0;
        self.look(dir);
    }
    fn look(&mut self, dir: &str) {
        let (tx, rx) = mpsc::channel();
        let d = std::path::PathBuf::from(dir);
        std::thread::spawn(move || { let _ = tx.send(look_in(&d)); });
        self.scan = Some(rx); self.scanned = Instant::now();
    }
    fn go(&mut self, to: i64) { self.at = to; self.sounded = false; self.since = Instant::now(); }
    /// The frames as found now, the one in the light still there.
    fn keep(&mut self, got: Vec<Frame>) {
        if got == self.frames { return; }
        let cur = self.frame(self.at).cloned();
        self.frames = got;
        if let Some(i) = cur.and_then(|c| self.frames.iter().position(|f| *f == c)) { let d = self.pos - self.at as f32; self.at = i as i64; self.pos = self.at as f32 + d; } else { self.go(0); self.pos = 0.0; }
    }
    /// For a film's script: this frame in the light, held there.
    pub fn show(&mut self, i: i64) { self.go(i); self.paused = true; }
    pub fn lit(&self) -> Option<Frame> { self.frame(self.at).cloned() }
    pub fn find(&self, part: usize, want: &str) -> Option<i64> { self.frames.iter().position(|f| name(part, 0, f).to_lowercase().contains(&want.to_lowercase())).map(|i| i as i64) }
    fn frame(&self, i: i64) -> Option<&Frame> { if self.frames.is_empty() { None } else { self.frames.get(i.rem_euclid(self.frames.len() as i64) as usize) } }
    /// The sound in the light, for the band to play while it's playing.
    pub fn trying(&self) -> Option<Tile> { self.frame(self.at).filter(|f| self.sounded && !matches!(f, Frame::Plug { .. })).map(|f| Tile { id: u64::MAX - self.at.rem_euclid(1 << 20) as u64, ..Tile::new(f.clone(), self.drum) }) }
    /// The files near the light, read ahead.
    pub fn near(&self) -> Vec<String> {
        let n = (self.frames.len() as i64).min(5);
        (0..n).filter_map(|i| self.frame(self.at - 1 + i)).filter_map(wav).collect()
    }

    /// Moves, sounds and draws it. `live`: the band is playing this part now (at `bpm`).
    pub fn ui(&mut self, ui: &mut egui::Ui, band: &mut Band, bpm: u32, live: bool, folder: &mut Option<String>, guitars: &[egui::TextureHandle]) -> Done {
        let mut done = Done::No;
        if let Some(got) = self.scan.as_ref().and_then(|s| s.try_recv().ok()) { self.scan = None; let got: Vec<Frame> = got.into_iter().map(Frame::File).collect(); if self.frames.is_empty() { self.frames = got; self.go(0); self.pos = -1.0; } else { self.keep(got); } }
        // new files and instruments come in by themselves
        if self.tab == Tab::Files && self.scan.is_none() && self.scanned.elapsed() > Duration::from_secs(20) { if let Some(f) = folder.clone() { self.look(&f); } }
        if self.tab == Tab::Mine { let m = Strip::mine(); if m.len() != self.frames.len() { self.keep(m); } }
        ui.horizontal(|ui| {
            let who = self.drum.map_or(PARTS[self.part], |d| GROOVE_ROWS[d].0);
            ui.label(egui::RichText::new(format!("{who}: click the {} you want", if self.tab == Tab::Effects { "effect" } else { "sound" })).size(19.0).color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button("Back").clicked() { done = Done::Close; });
        });
        ui.add_space(6.0);
        if self.tab != Tab::Effects { ui.horizontal(|ui| {
            if ui.selectable_label(self.tab == Tab::Own, "The band's sounds").clicked() && self.tab != Tab::Own { self.open(Tab::Own); }
            if cfg!(target_os = "macos") { if ui.selectable_label(self.tab == Tab::Mine, "My instruments").clicked() && self.tab != Tab::Mine { self.open(Tab::Mine); } }
            if ui.selectable_label(self.tab == Tab::Files, "My sound files").clicked() && self.tab != Tab::Files {
                if folder.is_none() { *folder = pick_folder(); }
                if let Some(f) = folder.clone() { self.open_folder(&f); }
            }
            if self.tab == Tab::Files {
                ui.add_space(20.0);
                if ui.button("Another folder…").clicked() { if let Some(f) = pick_folder() { *folder = Some(f.clone()); self.open_folder(&f); } }
                if ui.button("One file…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Sound", KINDS).pick_file() {
                        let p = p.to_string_lossy().to_string();
                        band.forget(&p);
                        self.scan = None;
                        if self.part == DRUMS && self.drum.is_none() { self.drum = Some(0); }
                        self.frames.retain(|f| *f != Frame::File(p.clone())); self.frames.insert(0, Frame::File(p)); self.go(0); self.pos = -1.0;
                    }
                }
            }
        }); }
        if self.part == DRUMS && self.tab == Tab::Files {
            ui.horizontal(|ui| { for (d, (n, _)) in GROOVE_ROWS.iter().enumerate() { if ui.selectable_label(self.drum == Some(d), *n).clicked() { self.drum = Some(d); self.go(self.at); } } });
        }
        if self.frames.is_empty() {
            if self.scan.is_some() { ui.horizontal(|ui| { ui.spinner(); ui.label("Looking for sounds…"); }); } else if self.tab == Tab::Mine { ui.horizontal(|ui| { ui.spinner(); ui.label("Looking for the instruments on this computer…"); }); ui.ctx().request_repaint_after(Duration::from_millis(300)); } else { ui.label(egui::RichText::new("No sounds in this folder. Press Another folder…").color(Color32::from_rgb(255, 196, 40))); }
            return done;
        }
        // it glides to the next frame, stops there, and is heard
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        self.pos += (self.at as f32 - self.pos) * (1.0 - (-dt * 10.0).exp());
        let here = (self.at as f32 - self.pos).abs() < 0.03;
        if here { self.pos = self.at as f32; }
        let cur = self.frame(self.at).cloned().unwrap();
        // (an instrument: the notes its helper kept)
        let item = if let Frame::Plug { id, .. } = &cur { shelf::items().into_iter().find(|i| i.what.id == *id) } else { None };
        let state = wav(&cur).and_then(|p| band.file(&p));
        let (bad, ready) = match (&cur, &state) { (_, Some(File::Ready(_))) => (false, true), (Frame::File(_), Some(File::Bad(_))) => (true, false), (Frame::File(_), _) => (false, false), _ => (false, true) };
        let live = live && !matches!(cur, Frame::Plug { .. });
        if here && !self.sounded && (ready || bad) {
            self.sounded = true; self.since = Instant::now();
            if let (Frame::Plug { .. }, Some(File::Ready(s))) = (&cur, &state) { band.hear(s.clone()); }
            else if ready && !live && !matches!(cur, Frame::Plug { .. }) { band.phrase(self.part, &phrase(self.part, self.drum)); }
        }
        // (with the band playing: a whole bar of it)
        let hold = if bad { Duration::from_millis(500) } else if live { HOLD.max(Duration::from_secs_f64(240.0 / bpm.max(20) as f64)) } else { HOLD };
        if self.sounded && !self.paused && self.since.elapsed() > hold { self.go(self.at + 1); }
        ui.ctx().request_repaint();

        // the film
        ui.add_space(8.0);
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 176.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter_at(r);
        p.rect_filled(r, 4.0, Color32::from_rgb(24, 20, 17));
        let (fw, gap) = (190.0, 14.0);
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
        let items = shelf::items();
        for i in first - 4..=first + 4 {
            let Some(f) = self.frame(i) else { continue };
            let c = egui::pos2(r.center().x + (i as f32 - self.pos) * step, r.center().y);
            let cell = Rect::from_center_size(c, egui::vec2(fw, 126.0));
            if !cell.intersects(r) { continue; }
            let lit = i == self.at && here;
            let over = resp.hover_pos().is_some_and(|m| cell.contains(m));
            p.rect_filled(cell, 3.0, if lit { Color32::from_rgb(92, 62, 24) } else if over { Color32::from_rgb(66, 54, 42) } else { Color32::from_rgb(48, 41, 35) });
            // its sound, drawn; the part heard so far is bright
            let heard = if lit && self.sounded { self.since.elapsed().as_secs_f32() / hold.as_secs_f32() } else { 0.0 };
            draw(&p, Rect::from_min_size(cell.min + egui::vec2(12.0, 12.0), egui::vec2(fw - 24.0, 60.0)), self.part, 0, f, band, guitars, lit, heard);
            let mut text = name(self.part, 0, f);
            if matches!(f, Frame::File(x) if matches!(band.file(x), Some(File::Bad(_)))) { text += ": can't be read"; }
            if let Frame::Plug { id, .. } = f { if let Some(i) = items.iter().find(|i| i.what.id == *id) {
                if i.new { p.text(cell.right_top() + egui::vec2(-8.0, 6.0), egui::Align2::RIGHT_TOP, "NEW", FontId::proportional(14.0), Color32::from_rgb(120, 230, 120)); }
                if i.heard == Heard::Empty { text += " (pick a sound in its window)"; }
            } }
            let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(16.0), if lit { Color32::WHITE } else { Color32::from_gray(205) }, fw - 14.0);
            job.wrap.max_rows = 2; job.wrap.break_anywhere = false; job.halign = egui::Align::Center;
            let g = ui.fonts(|x| x.layout_job(job));
            p.galley(egui::pos2(cell.center().x, cell.top() + 80.0), g, Color32::WHITE);
            if lit { p.rect_stroke(cell.expand(3.0), 4.0, Stroke::new(3.0f32, Color32::from_rgb(255, 196, 40)), egui::StrokeKind::Outside); }
            if over { hit = Some(f.clone()); }
        }
        if resp.clicked() { if let Some(f) = hit { done = Done::Use(f); } }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("◀").on_hover_text("The one before").clicked() { self.go(self.at - 1); self.paused = true; }
            if ui.button(if self.paused { "▶ Go on" } else { "■ Hold here" }).clicked() { self.paused = !self.paused; }
            if ui.button("▶").on_hover_text("The next one").clicked() { self.go(self.at + 1); self.paused = true; }
            if ui.button("Hear again").clicked() { self.go(self.at); }
            ui.add_space(24.0);
            let b = egui::Button::new(egui::RichText::new(format!("Use {}", name(self.part, 0, &cur))).size(18.0).color(Color32::BLACK)).fill(Color32::from_rgb(255, 196, 40));
            if ui.add_enabled(!bad, b).clicked() { done = Done::Use(cur.clone()); }
            if for_slot(&cur).is_some() && ui.add_enabled(!bad, egui::Button::new(egui::RichText::new("Put in an FM-1 slot").size(18.0))).on_hover_text("Made small enough for one of SLOOP's four slots, then played by the FM-1 itself. Nothing is written until you press Save").clicked() { done = Done::Slot(cur.clone()); }
            if let Some(i) = &item { ui.label(egui::RichText::new(match i.heard { Heard::Waiting => "Listening to it in the background: its notes come in a moment.", Heard::Empty => "It opens empty. Use it, then pick a sound in its own window.", _ => "" }).color(Color32::from_gray(180))); }
        });
        done
    }
}

/// The sound as the slot editor takes it (an instrument: the notes its helper kept), if it can go in a slot.
pub fn for_slot(f: &Frame) -> Option<crate::fit::Source> {
    match f { Frame::Own(n) => Some(crate::fit::Source::Sound(format!("rich:{n}"))), _ => wav(f).map(|p| crate::fit::Source::File(p.into())) }
}

/// The file that holds its sound, if it's one.
fn wav(f: &Frame) -> Option<String> {
    match f { Frame::File(p) => Some(p.clone()), Frame::Plug { id, .. } => shelf::items().iter().find(|i| i.what.id == *id).and_then(|i| if let Heard::Notes(p) = &i.heard { Some(p.to_string_lossy().to_string()) } else { None }), _ => None }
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
        let mut s = Strip::new(1, Tab::Own, Some(33));
        let mut folder = None;
        let mut frame = |s: &mut Strip, events: Vec<egui::Event>| {
            let mut got = None;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 600.0))), events, predicted_dt: 0.05, ..Default::default() };
            let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { got = Some(s.ui(ui, &mut band, 90, true, &mut folder, &[])); }); });
            got.unwrap()
        };
        for _ in 0..60 { frame(&mut s, vec![]); }
        assert_eq!(s.trying().map(|t| t.what), Some(Frame::Own(33)));                 // it starts at the sound there is now, and stays a while
        s.since = Instant::now() - Duration::from_secs(9);
        for _ in 0..60 { frame(&mut s, vec![]); }
        assert_eq!(s.trying().map(|t| t.what), Some(Frame::Own(34)));
        s.paused = true; s.since = Instant::now() - Duration::from_secs(9);
        frame(&mut s, vec![]); assert_eq!(s.trying().map(|t| t.what), Some(Frame::Own(34)));
        // a click on the frame beside the lit one takes that one
        let pos = egui::pos2(350.0 + 190.0, 190.0);
        let b = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut s, vec![egui::Event::PointerMoved(pos)]); frame(&mut s, vec![b(true)]);
        let got = frame(&mut s, vec![b(false)]);
        assert!(matches!(got, Done::Use(Frame::Own(35))));
    }
    #[test]
    fn finds_the_sounds_in_a_folder() {
        let d = std::env::temp_dir().join(format!("film-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("more")).unwrap();
        for f in ["b.WAV", "a.mp3", "note.txt", ".hidden.wav", "more/c.flac"] { std::fs::write(d.join(f), b"x").unwrap(); }
        let names: Vec<String> = look_in(&d).iter().map(|p| p[d.to_string_lossy().len() + 1..].replace('\\', "/")).collect();
        assert_eq!(names, ["a.mp3", "b.WAV", "more/c.flac"]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(look_in(&d).is_empty());
    }
}
