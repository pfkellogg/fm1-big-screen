//! The slot page on HALF-DUSK (David Aparicio's firmware): its eight pieces as slots. A piece is kept on this computer
//! (as many as wanted), and a kept one goes into any of the eight. All with the firmware's own link (its app/link.c,
//! v2.12 on): settings read with op 6 and the state stream, moved with ops 5, 7, 8, 9, 10, 12, 13; nothing is written to flash
//! but by its own SAVE. A copy is not trusted: the piece is read back and sent again until it is the same.

use crate::debugui::{amber, compact, grey, ink, panel};
use crate::i18n::tr;
use crate::install::{frame, parse};
use eframe::egui::{self, vec2, Color32, RichText};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Instant;

const STATE: u8 = 0x60;
const CONTROL: u8 = 0x61;
const SETTINGS: u8 = 0x62;
pub const PIECES: [&str; 8] = ["Monochrome", "Night Bus", "Pale Piano", "Neon Fog", "Glass Choir", "Glitch Garden", "Fragments", "Static Folk"];
/// The knobs (page * 4 + knob, its VIEW_KNOB) that belong to a piece. Left out: Tune, MIDI out, lights, Live, the EQ, the
/// Visuals and Output (the whole FM-1's), Jam, Chords and Hands (never kept), and the Mixer (the same knobs again).
const KNOBS: [std::ops::Range<usize>; 5] = [0..25, 28..32, 36..52, 54..56, 68..72];
/// Steps: Mine or the groove, and its length. (Set after the bar's hits: setting a hit turns Mine on.)
const MINE: usize = 85;
const LEN: usize = 86;

/// A piece as the FM-1 told it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece { knobs: Vec<u8>, kit: u8, steps: [u16; 4], mode: u8, pool: u16 }

#[derive(Clone)]
pub struct Kept { name: String, piece: Piece }

/// What the FM-1 said last.
#[derive(Default)]
struct Heard { slot: u8, mode: u8, root: u8, pool: u16, states: u32, playing: bool, settings: Option<(Vec<u8>, u32)>, answers: Vec<(u8, bool)> }
static HEARD: Mutex<Option<Heard>> = Mutex::new(None);

/// Every message from an FM-1 comes by here (main.rs).
pub fn heard(m: &[u8]) {
    if let Some(h) = HEARD.lock().unwrap().as_mut() { take(h, m) }
}

fn take(h: &mut Heard, m: &[u8]) {
    match parse(m) {
        Some((STATE, b)) if b.len() >= 157 => {
            (h.slot, h.playing, h.root, h.mode) = (b[3], b[4] & 1 != 0, b[7], b[8]);
            h.pool = u16::from_le_bytes([b[9], b[10]]);
            h.states += 1;
        }
        // (23 pages and the bar's hits: v2.19 on. An older one has other pages: not read)
        Some((SETTINGS, b)) if b.len() == 6 + 4 * 23 + 8 && b[1] == 23 => {
            let n = h.settings.as_ref().map_or(0, |s| s.1);
            h.settings = Some((b, n + 1));
        }
        Some((CONTROL, b)) if b.len() == 2 => h.answers.push((b[0], b[1] == 1)),
        _ => {}
    }
}

fn piece_of(h: &Heard) -> Option<Piece> {
    let (b, _) = h.settings.as_ref()?;
    if h.states == 0 || b[3] != h.slot { return None }
    let s = 6 + 4 * 23;
    Some(Piece { knobs: b[6..s].to_vec(), kit: b[5], mode: h.mode, pool: h.pool,
        steps: std::array::from_fn(|i| u16::from_le_bytes([b[s + 2 * i], b[s + 2 * i + 1]])) })
}

fn valid(p: &Piece) -> bool { p.knobs.len() == 92 && p.mode < 8 && p.pool & 1 == 1 && p.pool >> 12 == 0 && p.pool.count_ones() >= 3 && p.knobs[24] < 12 }

/// The controls that bring `now` nearer to `want`; none: they are the same. What depends on something else waits for the next round.
fn differences(now: &Piece, want: &Piece) -> Vec<[u8; 3]> {
    let mut v = vec![];
    for i in KNOBS.into_iter().flatten() { if now.knobs[i] != want.knobs[i] { v.push([5, i as u8, want.knobs[i]]) } }
    if now.kit != want.kit { v.push([12, want.kit, 0]) }
    if now.mode != want.mode { v.push([10, want.mode, 0]) }      // (it brings its own scale: the notes, next round)
    else if now.knobs[24] == want.knobs[24] {
        for on in [1, 0] {                                       // added first: never fewer than three
            for i in 1..12u8 { if (now.pool ^ want.pool) >> i & 1 == 1 && (want.pool >> i & 1) as u8 == on { v.push([9, (want.knobs[24] + i) % 12, on]) } }
        }
    }
    let mut hits = false;
    for l in 0..4 { for s in 0..16 { if (now.steps[l] ^ want.steps[l]) >> s & 1 == 1 { hits = true; v.push([13, (l * 16 + s) as u8, (want.steps[l] >> s & 1) as u8]) } } }
    if !hits && now.knobs[MINE] != want.knobs[MINE] { v.push([5, MINE as u8, want.knobs[MINE]]) }
    if now.knobs[LEN] != want.knobs[LEN] { v.push([5, LEN as u8, want.knobs[LEN]]) }
    v
}

#[derive(Clone, Debug, PartialEq)]
enum At { Read(u32, u32), Send, Saving }

/// A kept piece on its way into the slot that is playing.
struct Job { slot: u8, want: Piece, at: At, queue: Vec<[u8; 3]>, waiting: Option<([u8; 3], u64)>, tries: u32, round: u32, since: u64, asked: u64, done: Option<bool> }

impl Job {
    fn new(slot: u8, want: Piece, h: &Heard, now: u64) -> Job {
        Job { slot, want, at: At::Read(h.states, h.settings.as_ref().map_or(0, |s| s.1)), queue: vec![], waiting: None, tries: 0, round: 0, since: now, asked: 0, done: None }
    }
    fn read(&mut self, h: &Heard, now: u64) { self.at = At::Read(h.states, h.settings.as_ref().map_or(0, |s| s.1)); self.since = now; self.asked = 0 }
    fn step(&mut self, now: u64, h: &mut Heard) -> Vec<[u8; 3]> {
        if self.done.is_some() { return vec![] }
        if h.slot != self.slot { self.done = Some(false); return vec![] }        // (another piece picked on the FM-1: hands off)
        if now - self.since > 6000 { self.done = Some(false); return vec![] }
        match self.at.clone() {
            // two states and one answer newer than the last control: what the piece is now
            At::Read(states, settings) => {
                if h.states >= states + 2 && h.settings.as_ref().is_some_and(|s| s.1 > settings) {
                    let Some(p) = piece_of(h) else { return vec![] };
                    self.queue = differences(&p, &self.want);
                    self.since = now;
                    self.round += 1;
                    if self.queue.is_empty() { self.at = At::Saving; self.asked = now; return vec![[8, 3, 0]] }
                    if self.round > 8 { self.done = Some(false); return vec![] }
                    self.queue.reverse();
                    self.at = At::Send;
                } else if h.states >= states + 2 && now - self.asked > 300 { self.asked = now; return vec![[6, 0, 0]] }
                vec![]
            }
            At::Send => {
                if let Some((c, t)) = self.waiting {
                    let answered = h.answers.iter().any(|a| a.0 == c[0]);
                    if !answered && now - t < 400 { return vec![] }
                    if !answered { self.tries += 1; if self.tries < 3 { self.waiting = Some((c, now)); return vec![c] } }
                    self.waiting = None;
                }
                self.tries = 0;
                h.answers.clear();
                match self.queue.pop() {
                    Some(c) => { self.since = now; self.waiting = Some((c, now)); vec![c] }
                    None => { self.read(h, now); vec![] }
                }
            }
            // its own word: nothing left unsaved
            At::Saving => {
                if now - self.since > 600 && h.settings.as_ref().is_some_and(|s| s.0[2] & 1 == 0) { self.done = Some(true); return vec![] }
                if now - self.asked > 300 { self.asked = now; return vec![[6, 0, 0]] }
                vec![]
            }
        }
    }
}

#[derive(Default)]
pub struct DuskSlots { t0: Option<Instant>, alive: u64, asked: u64, shelf: Option<Vec<Kept>>, job: Option<(Job, String)>, undo: Option<(u8, Piece)>, says: String, remove: Option<usize> }

fn shelf_path() -> Option<std::path::PathBuf> { Some(crate::settings_path()?.with_file_name("halfdusk-pieces.json")) }
fn to_json(k: &Kept) -> Value {
    let p = &k.piece;
    json!({ "name": k.name, "knobs": p.knobs, "kit": p.kit, "steps": p.steps, "mode": p.mode, "scale": p.pool })
}
fn from_json(v: &Value) -> Option<Kept> {
    let n = |v: &Value, most: u64| v.as_u64().filter(|&x| x <= most);
    let steps: Vec<u16> = v["steps"].as_array()?.iter().filter_map(|x| n(x, 0xffff)).map(|x| x as u16).collect();
    let piece = Piece { knobs: v["knobs"].as_array()?.iter().filter_map(|x| n(x, 255)).map(|x| x as u8).collect(), kit: n(&v["kit"], 3)? as u8,
        steps: steps.try_into().ok()?, mode: n(&v["mode"], 7)? as u8, pool: n(&v["scale"], 0xfff)? as u16 };
    valid(&piece).then(|| Kept { name: v["name"].as_str().unwrap_or("Piece").to_string(), piece })
}
fn load() -> Vec<Kept> {
    let v: Value = shelf_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.as_array().map(|a| a.iter().filter_map(from_json).collect()).unwrap_or_default()
}
/// Written beside and moved over, so a full disk never leaves half a file.
fn store(v: &[Kept]) -> bool {
    let Some(p) = shelf_path() else { return false };
    let t = p.with_extension("tmp");
    serde_json::to_vec_pretty(&v.iter().map(to_json).collect::<Vec<_>>()).ok().is_some_and(|b| std::fs::write(&t, b).is_ok() && std::fs::rename(&t, &p).is_ok())
}

fn big(ui: &mut egui::Ui, on: bool, lit: bool, text: String, w: f32) -> bool {
    let mut b = egui::Button::new(RichText::new(text).size(18.0).strong().color(if lit { Color32::BLACK } else { ink() })).min_size(vec2(w, 44.0));
    if lit { b = b.fill(Color32::from_rgb(0xf5, 0xd7, 0x6e)) }
    ui.add_enabled(on, b).clicked()
}

impl crate::App {
    pub(crate) fn is_dusk(&self) -> bool { self.link.is_some() && self.port.to_uppercase().contains("HALF-DUSK") }

    fn dusk_send(&self, c: [u8; 3]) {
        if let Some(l) = &self.link {
            let m = frame(CONTROL, &c);
            if crate::debug::check(&l.name, crate::debug::Dir::Out, &m, "app window", false) { let _ = l.out.lock().unwrap().send(&m); }
        }
    }

    pub(crate) fn dusk_page(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(std::time::Duration::from_millis(15));
        let now = self.dusk_slots.t0.get_or_insert_with(Instant::now).elapsed().as_millis() as u64 + 10_000;
        if self.dusk_slots.shelf.is_none() { self.dusk_slots.shelf = Some(load()) }
        let mut out = vec![];
        // the state, 8 a second, while this page is up (the FM-1 stops by itself 3 s after the last ask)
        if now - self.dusk_slots.alive > 1000 { self.dusk_slots.alive = now; out.push([1, 8, 0]) }
        let (slot, piece, playing);
        {
            let mut g = HEARD.lock().unwrap();
            let h = g.get_or_insert_with(Heard::default);
            if let Some((j, name)) = &mut self.dusk_slots.job {
                out.extend(j.step(now, h));
                if let Some(ok) = j.done {
                    let n = PIECES[j.slot as usize & 7];
                    self.dusk_slots.says = if ok { tr("Done. {} is in slot {}, saved.").replacen("{}", name, 1).replacen("{}", &format!("{} ({n})", j.slot + 1), 1) }
                        else { tr("Stopped: the piece did not go in completely. Press Undo to bring back the one before.").to_string() };
                    if ok && name == tr("The one before") { self.dusk_slots.undo = None }      // (kept until it is back)
                    self.dusk_slots.job = None;
                }
            } else if now - self.dusk_slots.asked > 700 { self.dusk_slots.asked = now; out.push([6, 0, 0]); h.answers.clear() }
            (slot, piece, playing) = (h.slot, piece_of(h), h.playing);
        }
        for c in out { self.dusk_send(c) }

        egui::CentralPanel::default().frame(panel()).show(ctx, |ui| {
            compact(ui);
            let side = (ui.available_height() - 24.0).min(ui.available_width() * 0.46).max(200.0);
            ui.horizontal_top(|ui| {
                self.slots_screen(ui, side);
                ui.add_space(18.0);
                egui::ScrollArea::vertical().id_salt("dusk_slots").auto_shrink([false, false]).show(ui, |ui| { ui.vertical(|ui| {
                    let w = (ui.available_width() - 14.0).min(620.0);
                    let busy = self.dusk_slots.job.is_some();
                    let can = piece.is_some() && !busy;
                    let title = |ui: &mut egui::Ui, t: &str, help: &str| {
                        ui.label(RichText::new(t).size(21.0).strong().color(ink()));
                        ui.add(egui::Label::new(RichText::new(help).size(16.0).color(ink())).wrap());
                        ui.add_space(4.0);
                    };
                    let mut send = vec![];
                    title(ui, tr("1. Pick a slot"), tr("HALF-DUSK's eight pieces are its slots."));
                    for r in 0..4 { ui.horizontal(|ui| for c in 0..2 {
                        let i = r * 2 + c;
                        if big(ui, can, piece.is_some() && slot as usize == i, format!("{}  {}", i + 1, PIECES[i]), (w - 8.0) / 2.0) { send.push([7, i as u8, 0]); self.dusk_slots.says.clear() }
                    }); }
                    ui.horizontal(|ui| {
                        if big(ui, can, false, tr(if playing { "Stop" } else { "Play" }).to_string(), (w - 8.0) / 2.0) { send.push([8, 0, !playing as u8]) }
                    });
                    ui.add_space(12.0);
                    title(ui, tr("2. Keep it on this computer"), tr("Shaped it your way? Keep a copy. Keep as many as you like."));
                    let here = PIECES[slot as usize & 7];
                    if big(ui, can, false, tr("Keep {}").replace("{}", here), w) {
                        let mut v = self.dusk_slots.shelf.clone().unwrap_or_default();
                        let n = v.iter().filter(|k| k.name.starts_with(here)).filter_map(|k| k.name[here.len()..].trim().parse::<u32>().ok()).max().unwrap_or(0) + 1;
                        v.insert(0, Kept { name: format!("{here} {n}"), piece: piece.clone().unwrap() });
                        if store(&v) { self.dusk_slots.says = tr("Kept: {}").replace("{}", &v[0].name); self.dusk_slots.shelf = Some(v) }
                        else { self.dusk_slots.says = tr("Could not write the file. Is the disk full?").into() }
                    }
                    ui.add_space(12.0);
                    title(ui, &tr("3. Put a kept one in slot {}").replace("{}", &format!("{} ({here})", slot + 1)), tr("Its sound goes in and is saved. The slot keeps its own name, picture and cut style."));
                    let shelf = self.dusk_slots.shelf.clone().unwrap_or_default();
                    if shelf.is_empty() { ui.label(RichText::new(tr("Nothing kept yet.")).size(17.0).color(grey())); }
                    let mut put = None;
                    for (i, k) in shelf.iter().enumerate() { ui.horizontal(|ui| {
                        if big(ui, can, false, k.name.clone(), w - 118.0) { put = Some((k.piece.clone(), k.name.clone(), true)) }
                        let sure = self.dusk_slots.remove == Some(i);
                        if big(ui, !busy, false, tr(if sure { "Sure?" } else { "Remove" }).to_string(), 110.0) {
                            if sure { let mut v = shelf.clone(); v.remove(i); if store(&v) { self.dusk_slots.shelf = Some(v) } self.dusk_slots.remove = None } else { self.dusk_slots.remove = Some(i) }
                        }
                    }); }
                    if let Some((s, p)) = self.dusk_slots.undo.clone().filter(|u| u.0 == slot) {
                        ui.add_space(6.0);
                        if big(ui, can, false, tr("Undo: slot {} as it was").replace("{}", &(s + 1).to_string()), w) { put = Some((p, tr("The one before").to_string(), false)) }
                    }
                    if let (Some((p, name, first)), Some(before)) = (put, piece.clone()) {
                        if first { self.dusk_slots.undo = Some((slot, before)) }
                        let g = HEARD.lock().unwrap();
                        self.dusk_slots.says.clear();
                        self.dusk_slots.job = Some((Job::new(slot, p, g.as_ref().unwrap(), now), name));
                    }
                    for c in send { self.dusk_send(c) }
                    ui.add_space(8.0);
                    let says = if busy { tr("Putting it in…").to_string() } else if piece.is_none() { tr("Reading the pieces… (needs HALF-DUSK 2.19 or newer)").to_string() } else { self.dusk_slots.says.clone() };
                    ui.add(egui::Label::new(RichText::new(says).size(20.0).strong().color(amber())).wrap());
                }); });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    /// David's own code, as a program on this computer (HALFDUSK_HOST=…/halfdusk_host): `cargo test dusk -- --ignored`.
    struct Sim { p: std::process::Child, out: std::io::BufReader<std::process::ChildStdout>, h: Heard, now: u64 }
    impl Sim {
        fn new() -> Sim {
            let d = std::env::temp_dir().join("halfdusk-slots-test");
            std::fs::create_dir_all(&d).unwrap();
            let mut p = std::process::Command::new(std::env::var("HALFDUSK_HOST").unwrap()).arg("--serve").arg(d)
                .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().unwrap();
            let out = std::io::BufReader::new(p.stdout.take().unwrap());
            Sim { p, out, h: Heard::default(), now: 10_000 }
        }
        fn send(&mut self, c: [u8; 3]) {
            let hex: String = frame(CONTROL, &c).iter().map(|b| format!("{b:02X}")).collect();
            writeln!(self.p.stdin.as_mut().unwrap(), "sx {hex}").unwrap();
        }
        fn run(&mut self, ms: u64) {
            for _ in 0..ms / 10 {
                if self.now % 1000 == 0 { self.send([1, 8, 0]) }
                writeln!(self.p.stdin.as_mut().unwrap(), "run 10").unwrap();
                self.now += 10;
                loop {
                    let mut l = String::new();
                    assert!(self.out.read_line(&mut l).unwrap() > 0, "simulator stopped");
                    if let Some(x) = l.trim().strip_prefix("sx ") {
                        let m: Vec<u8> = (0..x.len() / 2).map(|i| u8::from_str_radix(&x[2 * i..2 * i + 2], 16).unwrap()).collect();
                        take(&mut self.h, &m);
                    } else if l.starts_with("ok") { break }
                }
            }
        }
        fn read(&mut self) -> Piece { self.run(500); self.send([6, 0, 0]); self.run(300); piece_of(&self.h).expect("no piece read") }
        fn put(&mut self, p: &Piece) -> (bool, u32) {
            let mut j = Job::new(self.h.slot, p.clone(), &self.h, self.now);
            while j.done.is_none() { for c in j.step(self.now, &mut self.h) { self.send(c) } self.run(10) }
            (j.done.unwrap(), j.round)
        }
    }
    impl Drop for Sim { fn drop(&mut self) { let _ = self.p.kill(); let _ = self.p.wait(); } }

    #[test]
    #[ignore = "needs HALFDUSK_HOST"]
    fn a_piece_goes_from_slot_to_slot_and_back() {
        let mut s = Sim::new();
        s.run(3000);
        let mut kept = vec![];
        for i in 0..8 { s.send([7, i, 0]); s.run(600); kept.push(s.read()); assert!(valid(&kept[i as usize])) }
        // one shaped by hand: notes out, hits of its own, its kit
        for c in [[9, 2, 0], [9, 6, 1], [13, 3, 1], [13, 20, 1], [12, 2, 0], [5, 4, 11]] { s.send(c); s.run(100) }
        kept.push(s.read());
        for (from, to) in [(0, 7), (7, 0), (3, 5), (8, 2), (2, 2), (6, 1), (8, 6), (4, 6)] {
            s.send([7, to, 0]); s.run(600);
            let before = s.read();
            let r = s.put(&kept[from]);
            let k = from_json(&to_json(&Kept { name: "x".into(), piece: kept[from].clone() })).unwrap();
            assert_eq!(k.piece, kept[from]);                         // (its file says the same)
            assert!(r.0, "{from} to {to}: {:?}", differences(&s.read(), &kept[from]));
            assert!(differences(&s.read(), &kept[from]).is_empty());
            // away and back: the slot kept it; then undo
            s.send([7, (to + 1) % 8, 0]); s.run(600); s.send([7, to, 0]); s.run(600);
            assert!(differences(&s.read(), &kept[from]).is_empty());
            println!("piece {from} into slot {to}: {} rounds, saved", r.1);
            assert!(s.put(&before).0 && differences(&s.read(), &before).is_empty(), "undo");
        }
    }

    #[test]
    fn another_piece_picked_stops_the_copy() {
        let p = Piece { knobs: vec![0; 92], kit: 0, steps: [0; 4], mode: 0, pool: 0b1011 };
        let mut h = Heard::default();
        let mut j = Job::new(0, p, &h, 10_000);
        h.slot = 1;
        assert!(j.step(10_010, &mut h).is_empty());
        assert_eq!(j.done, Some(false));
    }
}
