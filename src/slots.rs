//! The debugger's "Slots info" and "How the FM-1 works" pages: SLOOP's sample slots and the knobs that shape the sound
//! (read from the FM-1 and turned from here, over SLOOP's editor protocol, web/EDITOR_PROTOCOL.md), the live Big
//! Screen, an animated before / after of the room SLOOP needs for Wi-Fi, and the FM-1's chip, memory, firmware and API.
use crate::i18n::tr;
use crate::debug;
use crate::slotfx::{Done, Fx, Shelf, KNOBS, READY};
use crate::debugui::{amber, blue, compact, green, grey, hilite, ink, line, panel, pick, red};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ---- what the FM-1 says (SLOOP's editor protocol) -------------------------------------------------------------------

/// One knob as SLOOP describes it (DESC): its name, its range, its names when it's a list.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Desc { pub min: i32, pub max: i32, pub label: String, pub names: Vec<String> }

#[derive(Default)]
struct Heard {
    firmware: String,
    engines: Vec<String>,
    count: usize,
    e0: usize,
    /// USR1..4: recordings in it (0: empty), its name, its KB; and a slot's size in KB
    user: Vec<(u8, String, u8)>,
    user_kb: u8,
    track: Option<u8>,
    /// each track's engine
    engines_on: Vec<u8>,
    /// each track's level and MUTE, and the tracks soloed (a bit each)
    mix: Vec<(i32, bool)>,
    solo: u8,
    /// the picked track's engine and every value of its sound
    engine: u8,
    vals: Vec<i32>,
    desc: BTreeMap<u8, Desc>,
    at: Option<Instant>,
    /// the last value the FM-1 confirmed, by (track, knob)
    sure: BTreeMap<(u8, u8), i32>,
}

static HEARD: Mutex<Option<Heard>> = Mutex::new(None);

/// Which slot page fits the firmware on the FM-1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum For { NoFm1, Asking, Sloop, Shrub, Dusk, Other(String) }

/// `says`: the firmware's own answer (only SLOOP's family answers); `shrub`: seen on its screen, or its identity;
/// `waited`: long enough for an answer; `name`: what to call it when it doesn't say.
/// Only a firmware that says SLOOP gets SLOOP's page: its slots are written to flash, at SLOOP's own places.
fn fits(connected: bool, says: Option<&str>, shrub: bool, waited: bool, name: &str) -> For {
    match says {
        _ if !connected => For::NoFm1,
        Some(s) if s.to_uppercase().contains("SLOOP") => For::Sloop,
        Some(_) => For::Other(name.to_string()),
        None if shrub => For::Shrub,
        None if waited => For::Other(name.to_string()),
        None => For::Asking,
    }
}

fn v14(b: &[u8]) -> i32 { (b[0] as i32 | (b[1] as i32) << 7) - 8192 }

fn text(b: &[u8], i: &mut usize) -> Option<String> {
    let n = b.get(*i..)?.iter().position(|&c| c == 0)?;
    let s = String::from_utf8_lossy(&b[*i..*i + n]).into_owned();
    *i += n + 1;
    Some(s)
}

/// Every message from an FM-1 comes by here (main.rs, the MIDI thread); SLOOP's answers are kept.
pub fn heard(m: &[u8]) {
    if m.len() < 6 || m[..4] != [0xF0, 0x7D, b'F', b'L'] || m[m.len() - 1] != 0xF7 {
        return;
    }
    if let Some(h) = HEARD.lock().unwrap().as_mut() {
        take(h, m[4], &m[5..m.len() - 1]);
    }
}

fn take(h: &mut Heard, cmd: u8, b: &[u8]) -> Option<()> {
    match cmd {
        1 => {
            let mut i = 0;
            let fw = text(b, &mut i)?;
            let (engines, count, e0) = (*b.get(i)? as usize, *b.get(i + 1)? as usize, *b.get(i + 4)? as usize);
            i += 5;
            h.engines = (0..engines).map(|_| text(b, &mut i)).collect::<Option<_>>()?;
            (h.firmware, h.count, h.e0) = (fw, count, e0);
        }
        5 if b.len() > 9 && b[0] == 0 => {
            let mut i = 9;
            let (min, max) = (v14(&b[3..]), v14(&b[5..]));
            let label = text(b, &mut i)?;
            let _unit = text(b, &mut i)?;
            let mut names = vec![];
            while let Some(s) = text(b, &mut i) { names.push(s) }
            h.desc.insert(b[1], Desc { min, max, label, names });
        }
        15 => {
            let (n, kb) = (*b.first()?, *b.get(1)?);
            let mut i = 2;
            let mut v = vec![];
            for _ in 0..n {
                let z = *b.get(i)?;
                i += 1;
                let s = text(b, &mut i)?;
                v.push((z, s, *b.get(i)?));
                i += 1;
            }
            (h.user, h.user_kb) = (v, kb);
        }
        27 => {
            let t = *b.first()?;
            h.engines_on = b.get(2..)?.chunks_exact(6).take(b[1] as usize).map(|c| c[0]).collect();
            h.mix = b[2..].chunks_exact(6).take(b[1] as usize).map(|c| (v14(&c[2..]), c[4] != 0)).collect();
            h.solo = b.get(2 + 6 * b[1] as usize).copied().unwrap_or(0);
            if h.track != Some(t) { h.track = Some(t); h.vals.clear(); h.desc.clear() }
        }
        29 if b.len() >= 3 && Some(b[0]) == h.track => {
            if h.engine != b[1] { h.engine = b[1]; h.desc.clear() }   // (another sound engine: other knobs)
            h.vals = b[3..].chunks_exact(2).map(v14).collect();
        }
        31 if b.len() >= 4 => {
            h.sure.insert((b[0], b[1]), v14(&b[2..]));
            if Some(b[0]) != h.track { return Some(()) }
             if let Some(v) = h.vals.get_mut(b[1] as usize) { *v = v14(&b[2..]) } }
        _ => return None,
    }
    h.at = Some(Instant::now());
    Some(())
}

fn ask(b: &[u8]) -> Vec<u8> { [&[0xF0, 0x7D, b'F', b'L'], b, &[0xF7]].concat() }

/// TRACK_PARAM: a knob of a track set to v.
fn set(track: u8, id: u8, v: i32) -> Vec<u8> {
    let w = (v + 8192).clamp(0, 16383);
    ask(&[31, track, id, (w & 127) as u8, (w >> 7) as u8])
}

// ---- the numbers of the two builds (~/claude-apps/sloop-wifi, 2026-12-26) -------------------------------------------

/// A built-in sound: its name, its recordings and bytes before and after.
pub struct Built { pub name: &'static str, pub recs: (u32, u32), pub bytes: (u32, u32) }
pub const BUILT: [Built; 8] = [
    Built { name: "PIANO", recs: (4, 2), bytes: (44_104, 22_052) }, Built { name: "BASS", recs: (4, 4), bytes: (39_138, 39_138) },
    Built { name: "VIBES", recs: (3, 3), bytes: (33_078, 33_078) }, Built { name: "HORNS", recs: (4, 4), bytes: (26_462, 26_462) },
    Built { name: "STRGS", recs: (3, 3), bytes: (19_844, 19_844) }, Built { name: "FLUTE", recs: (3, 3), bytes: (31_422, 31_422) },
    Built { name: "SCRCH", recs: (1, 1), bytes: (3_020, 3_020) }, Built { name: "PERC", recs: (27, 27), bytes: (86_144, 86_144) },
];
/// The room for the firmware, and the firmware (its sounds included), before and after.
pub const ROOM: u32 = 581_564;
pub const IMAGE: (u32, u32) = (578_072, 555_960);
pub const SOUNDS: (u32, u32) = (283_212, 261_160);
/// The Wi-Fi code as measured in Big Screen Classical Wi-Fi 1.2 (the functions with a name: a little more in all).
/// (measured in Classical Wi-Fi 1.2: starting the radio 13,021, the FM-1's own network 15,975, and about 1,000 to join them)
pub const WIFI: u32 = 30_000;
/// GRAND PNO: (the note recorded, the lowest and highest key it plays), before and after.
const ZONES: [&[(i32, i32, i32)]; 2] = [&[(48, 0, 52), (56, 53, 60), (64, 61, 68), (72, 69, 127)], &[(56, 0, 64), (72, 65, 127)]];

/// GRAND PNO before and after, rendered by SLOOP's own code (tests/hostsim.c): Beethoven's Ode to Joy, the same level.
const BEFORE: &[u8] = include_bytes!("../assets/slots/piano-before.ogg");
const AFTER: &[u8] = include_bytes!("../assets/slots/piano-after.ogg");

/// How far (semitones) a key is from the recording that plays it, and which recording.
fn stretch(after: usize, key: i32) -> (i32, usize) {
    let i = ZONES[after].iter().position(|z| key >= z.1 && key <= z.2).unwrap_or(0);
    (key - ZONES[after][i].0, i)
}

/// The FM-1's flash (1 MB), in SLOOP: from, to, what, and why it matters here.
const FLASH: [(u32, u32, &str, &str); 9] = [
    (0x00000, 0x04000, "Start-up", "The boot loader: the first thing that runs. It starts the firmware, or waits for a new one."),
    (0x04000, 0x93000, "The firmware (SLOOP) and its built-in sounds", "The one part that's nearly full, and where Wi-Fi's code must go. GRAND PNO is in here: that's why making it smaller makes room."),
    (0x93000, 0x97000, "Spare", "Between the firmware and SLOOP's own store."),
    (0x97000, 0xA0000, "Projects", "Your four projects and SLOOP's automatic save."),
    (0xA0000, 0xDC000, "Your sounds USR1 to USR3", "80 KB each. AIK GRAND lives here, outside the firmware: Wi-Fi doesn't touch it."),
    (0xDC000, 0xE0000, "Your sound presets", "U01 to U32."),
    (0xE0000, 0xE7000, "Update + FM6 patches", "Room for the updater, then the FM6 engine's patches."),
    (0xE7000, 0xFB000, "Your sound USR4", "80 KB, the fourth sound of yours."),
    (0xFB000, 0x100000, "Settings", "SLOOP's settings and the chip's own records."),
];

/// The knobs shown: the engine's eight (E0..E7), then these of every sound; what each does to the sound.
const COMMON: [u8; 9] = [0, 1, 2, 3, 4, 33, 34, 35, 36];
fn what(label: &str) -> &'static str {
    match label {
        "SET" => "Which recording plays: the eight built-in sounds, then your four (USR1 to USR4)",
        "TUNE" => "Higher or lower, in semitones: the recording is played faster or slower",
        "BITS" => "Rougher, like an old sampler: fewer steps to each number",
        "LOOP" => "Held notes go on by repeating the end of the recording",
        "CUT" => "Darker when turned down: the highs are taken off",
        "DRV" => "Drive: louder and dirtier",
        "LVL" => "How loud this track is",
        "ATK" => "Attack: how slowly a note comes in",
        "DEC" => "Decay: how fast it falls after the start",
        "SUS" => "Sustain: how loud it stays while the key is held",
        "REL" => "Release: how long it rings after the key is let go",
        "DIST" => "Distortion",
        "CHOR" | "CHO" => "Chorus: wider, as if two played",
        "DLY" => "Delay: echoes",
        "REV" => "Reverb: the room around it",
        _ => KNOBS.iter().find(|k| k.0 == label).map_or("A setting of this sound", |k| k.4),
    }
}

// ---- the pages ------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Page { #[default] Messages, Slots, Works, /** the slot editor alone, from its own icon under the bug */ Edit }

/// A slot being played: on which track, that track's own SET (put back after), and where in the tune.
struct Playing { slot: usize, track: u8, set_was: i32, step: usize, note: Option<u8>, next: Instant }

/// The tune: C E G C' and back; the drums a beat (kick, hat, snare, hat).
const TUNE: [u8; 8] = [60, 64, 67, 72, 67, 64, 60, 0];
const BEAT: [u8; 8] = [36, 42, 38, 42, 36, 36, 38, 46];

/// The birds in the BIRDS slot (~/claude-apps/fm1_sounds/slots/birds_slot.py), in key order.
const BIRDS: [&str; 8] = ["Loon", "Kokako", "Cuckoo", "Bellbird", "Wood Thrush", "Musician Wren", "Nightingale", "Cardinal"];

#[derive(Default)]
pub struct Slots {
    /// a sound from Bandleader, waiting for a slot to be picked: what, its name
    pub waiting: Option<(crate::fit::Source, String)>,
    /// When this FM-1 was connected (slots_for: how long to wait for its answer).
    since: Option<Instant>,
    playing: Option<Playing>,
    /// GRAND PNO before (false) or after (true), playing on this computer: its sound, since when, how long
    ab: Option<(bool, crate::slotfx::Quiet, Instant, Duration)>,
    /// knobs set and not confirmed yet: (track, knob) -> value, when last sent, times sent
    unsure: BTreeMap<(u8, u8), (i32, Instant, u32)>,
    /// tracks asked to rest or play and not confirmed yet: what, when last sent, times sent
    resting: [Option<(bool, Instant, u32)>; 4],
    pub page: Page,
    asks: VecDeque<Vec<u8>>,
    asked_at: Option<Instant>,
    poll_at: Option<Instant>,
    /// the port asked last (another FM-1: from the start)
    port: String,
    /// the sound as it was when the page first saw it, by track and engine: "Put the sound back"
    orig: BTreeMap<(u8, u8), Vec<i32>>,
    /// the before / after chart: shown (0 before .. 1 after), where it's going, since when; playing by itself
    chart: f32,
    goal: f32,
    paused: bool,
    turned_at: Option<Instant>,
    api_said: String,
    /// Filming (FM1_DEMO): the page scrolled to here; a knob to turn (id, value).
    pub scroll_to: Option<f32>,
    pub turn: Option<(u8, i32)>,
    pub press: Option<usize>,
    pub press_ab: Option<bool>,
    /// Effects on a slot (slotfx.rs)
    pub bench: crate::slotfx::Bench,
    /// what each USR slot held when last listed, and what it held before it last changed (Before / Now)
    seen: Vec<(u8, String, u8)>,
    before: [Option<(u8, String, u8)>; 4],
    /// the slot being saved in, and the last one saved, since when (the memory map lights it)
    going_in: Option<u8>,
    just_in: Option<(u8, Instant)>,
    /// "Play it on the FM-1": the slot, its track, and the messages still to send, each when, with what it does
    show: Option<(u8, u8, VecDeque<(Instant, Vec<u8>, String)>)>,
    show_says: String,
}

/// The FM-1's last answers to "who are you?" (1) and "what's in my slots?" (15), as they came.
static HELLO: Mutex<[Option<Vec<u8>>; 2]> = Mutex::new([None, None]);

/// The slot (0..3) each synth track plays, by its SAMPLE sound's SET; None: another sound.
fn track_slots(h: &Heard) -> [Option<u8>; 3] {
    let mut o = [None; 3];
    for (t, o) in o.iter_mut().enumerate() {
        let sample = h.engines_on.get(t).and_then(|e| h.engines.get(*e as usize)).is_some_and(|e| e == "SAMPLE");
        if let (true, Some(v)) = (sample, h.sure.get(&(t as u8, h.e0 as u8))) { if (8..12).contains(v) { *o = Some(*v as u8 - 8) } }
    }
    o
}

/// TRACK_MIX: a track heard or resting (its MUTE), its level as it is.
fn mute(t: u8, level: i32, rest: bool) -> Vec<u8> {
    let w = (level + 8192).clamp(0, 16383);
    ask(&[28, t, (w & 127) as u8, (w >> 7) as u8, rest as u8])
}

/// The messages that make track `t` play slot `i` on the FM-1 and hold three keys, with what each does.
/// GM KIT is SLOOP's plainest SAMPLE sound (no filter, no drive, held as long as the key), and SET's last before USR1.
fn show_slot(i: u8, t: u8, sample: u8, e0: u8, ready: bool) -> Vec<(u64, Vec<u8>, String)> {
    let v = 8 + i as i32 + 8192;
    let mut q = vec![(0, ask(&[27, t]), format!("ALGORITHM: choose track {}", t + 1))];
    if !ready {
        q.push((1200, ask(&[8, sample, 7]), "PRESETS: choose GM KIT, a SAMPLE sound".into()));
        q.push((1400, ask(&[31, t, e0, (v & 127) as u8, (v >> 7) as u8]), format!("EDIT, KNOB 1: SET to USR{}", i + 1)));
    }
    for n in [60u8, 64, 67] {
        q.push((1200, vec![0x90 | t, n, 110], format!("Hold a key: track {} plays USR{}", t + 1, i + 1)));
        q.push((1900, vec![0x80 | t, n, 0], String::new()));
    }
    q
}

/// From a key to the speaker, for slot `i` on track `t`: the way a note goes, with the note on it.
fn slot_path(ui: &mut egui::Ui, i: u8, t: u8, name: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 92.0), Sense::hover());
    let p = ui.painter();
    let boxes = [("Your key".to_string(), "sends a note".to_string(), false), (format!("Track {}", t + 1), "gets the note".into(), false), (format!("SET: USR{}", i + 1), "says which slot".into(), false), (format!("USR{}", i + 1), name.to_string(), true), ("Speaker".into(), "you hear it".into(), false)];
    let (gap, y) = (46.0, r.center().y);
    let w = (r.width() - gap * 4.0) / 5.0;
    let k = ui.input(|q| q.time / 5.0).fract() as f32 * 5.0;       // (the box the note is in, and how long)
    for (n, (a, b, pink)) in boxes.iter().enumerate() {
        let q = Rect::from_min_size(pos2(r.left() + n as f32 * (w + gap), r.top() + 4.0), vec2(w, 84.0));
        let on = k as usize == n;
        p.rect_filled(q, 10.0, if *pink { PINK } else if on { Color32::from_rgb(70, 76, 92) } else { Color32::from_rgb(38, 42, 52) });
        p.rect_stroke(q, 10.0, Stroke::new(if on { 5.0_f32 } else { 2.0 }, if on { Color32::WHITE } else if *pink { PINK } else { Color32::from_rgb(96, 102, 118) }), StrokeKind::Inside);
        for (t, dy, z) in [(a, -14.0, 21.0), (b, 16.0, 16.0)] {
            if *pink { p.text(pos2(q.center().x + 1.5, y + dy + 1.5), Align2::CENTER_CENTER, t, font(z), Color32::BLACK); }
            p.text(pos2(q.center().x, y + dy), Align2::CENTER_CENTER, t, font(z), Color32::WHITE);
        }
        if n < 4 {
            let (x0, x1) = (q.right() + 6.0, q.right() + gap - 6.0);
            p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(3.0_f32, gold()));
            p.line_segment([pos2(x1, y), pos2(x1 - 9.0, y - 7.0)], Stroke::new(3.0_f32, gold()));
            p.line_segment([pos2(x1, y), pos2(x1 - 9.0, y + 7.0)], Stroke::new(3.0_f32, gold()));
        }
    }
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

/// One question and its answer: plain words, then the message itself.
fn talk(ui: &mut egui::Ui, who: &str, says: &str, m: &[u8], c: Color32) {
    ui.horizontal_top(|ui| {
        col(ui, 84.0, RichText::new(who).size(17.0).strong().color(c));
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(says).size(17.0).color(ink())).wrap());
            let h = debug::hex(m);
            let h = if h.len() > 150 { format!("{} … ({} bytes)", &h[..135], m.len()) } else { h };
            ui.add(egui::Label::new(RichText::new(h).monospace().size(13.0).color(grey())).wrap());
        });
    });
    ui.add_space(4.0);
}

/// The USR slots' own colour, nowhere else in the app.
const PINK: Color32 = Color32::from_rgb(0xff, 0x2e, 0x93);
/// Where USR1..4 are in the FM-1's memory (SLOOP's SMP_USER_OFF; 80 KB each).
const USR_AT: [u32; 4] = [0xA0000, 0xB4000, 0xC8000, 0xE7000];
const USR_LEN: u32 = 0x14000;

/// The FM-1's whole 1 MB, to scale: all dark but the four USR slots. `part`: the slot being saved, and how far;
/// `from`: where each slot's button is (its sound flies from there); `lit`: just saved, and how long ago (0..1).
fn memory_map(ui: &mut egui::Ui, user: &[(u8, String, u8)], part: Option<(u8, f32)>, from: &[Pos2], lit: Option<(u8, f32)>, small: bool) -> Rect {
    if !small { ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("The FM-1's memory: 1 MB.").size(18.0).strong().color(ink()));
        ui.label(RichText::new("Pink is yours.").size(18.0).strong().color(pick((0xc4, 0x0a, 0x64), (0xff, 0x6a, 0xb4))));
        ui.label(RichText::new("Dark is SLOOP and your projects.").size(18.0).color(grey()));
    }); }
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, if small { 56.0 } else { 74.0 }), Sense::hover());
    let p = ui.painter();
    let x = |a: u32| r.left() + r.width() * a as f32 / 0x100000 as f32;
    p.rect_filled(r, 8.0, Color32::from_rgb(10, 11, 14));
    for z in FLASH.iter().filter(|z| !USR_AT.contains(&z.0)) {
        let q = Rect::from_min_max(pos2(x(z.0) + 1.0, r.top() + 14.0), pos2(x(z.1) - 1.0, r.bottom() - 14.0));
        p.rect_filled(q, 3.0, Color32::from_rgb(48, 52, 62));
        if q.width() > 190.0 { p.text(q.center(), Align2::CENTER_CENTER, z.2, font(15.0), Color32::from_rgb(168, 174, 188)); }
    }
    let now = ui.input(|i| i.time) as f32;
    for i in 0..4u8 {
        let a = USR_AT[i as usize];
        let q = Rect::from_min_max(pos2(x(a) + 2.0, r.top()), pos2(x(a + USR_LEN) - 2.0, r.bottom()));
        let u = user.get(i as usize).cloned().unwrap_or_default();
        let going = part.filter(|k| k.0 == i).map(|k| k.1);
        let full = going.unwrap_or(if u.0 == 0 { 0.0 } else { (u.2 as f32 / 80.0).min(1.0) });
        p.rect_filled(q, 6.0, Color32::from_rgb(58, 10, 34));
        if full > 0.0 { p.rect_filled(Rect::from_min_max(pos2(q.left(), q.bottom() - q.height() * full), q.max), 6.0, PINK); }
        p.rect_stroke(q, 6.0, Stroke::new(3.0_f32, PINK), StrokeKind::Inside);
        let (t, k) = match going { Some(f) => (format!("{} %", (f * 100.0) as u32), "saving".to_string()), None => (format!("USR{}", i + 1), if u.0 == 0 { tr("empty").to_string() } else { u.1.clone() }) };
        for (t, y, z) in [(t, -13.0, 20.0), (k, 13.0, 14.0)] {
            for o in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0)] { p.text(q.center() + vec2(0.0, y) + o, Align2::CENTER_CENTER, &t, font(z), Color32::BLACK); }
            p.text(q.center() + vec2(0.0, y), Align2::CENTER_CENTER, &t, font(z), Color32::WHITE);
        }
        if let Some((_, k)) = lit.filter(|l| l.0 == i) {      // saved: rings going out, twice
            let k2 = (k * 2.0).fract();
            p.rect_stroke(q.expand(3.0 + 16.0 * k2), 9.0, Stroke::new(5.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * (1.0 - k2)) as u8)), StrokeKind::Outside);
            p.rect_stroke(q, 6.0, Stroke::new(4.0_f32, Color32::WHITE), StrokeKind::Inside);
        }
        if let (Some(_), Some(f)) = (going, from.get(i as usize)) {
            let over = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("slot flight")));
            for d in 0..9 {
                let k = (now * 0.9 + d as f32 / 9.0).fract();
                let k = k * k * (3.0 - 2.0 * k);
                let c = *f + (q.center_top() - *f) * k + vec2(((d * 37 % 11) as f32 - 5.0) * 4.0 * (1.0 - k), 0.0);
                over.circle_filled(c, 7.0, Color32::WHITE);
                over.circle_filled(c, 5.5, PINK);
            }
        }
    }
    if part.is_some() || lit.is_some() { ui.ctx().request_repaint() }
    r
}

/// What a slot holds, in words: its name, how many recordings, how big.
fn holds(u: &(u8, String, u8)) -> String {
    match u.0 { 0 => tr("empty").to_string(), 1 => format!("{}, 1 recording, {} KB", u.1, u.2), n => format!("{}, {n} recordings, {} KB", u.1, u.2) }
}
/// Keeps what a slot held before, whenever a new listing says something else.
fn keep_before(seen: &mut Vec<(u8, String, u8)>, before: &mut [Option<(u8, String, u8)>; 4], user: &[(u8, String, u8)]) {
    if user.len() < 4 { return }                           // (being asked again: not "empty")
    for (i, was) in seen.iter().enumerate().take(4) { if *was != user[i] { before[i] = Some(was.clone()) } }
    *seen = user.to_vec();
}

fn num(n: u32) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { o.push(',') }
        o.push(c);
    }
    o
}

fn font(s: f32) -> FontId { FontId::proportional(s) }

/// Red and green for words (the buttons' own are too dark to read on the dark page).
fn red_ink() -> Color32 { pick((186, 28, 28), (255, 138, 128)) }
fn green_ink() -> Color32 { pick((14, 108, 50), (112, 222, 148)) }

/// Gold that reads on the page, light or dark.
fn gold_ink() -> Color32 { pick((138, 92, 0), (0xf2, 0xc0, 0x4c)) }
fn gold() -> Color32 { Color32::from_rgb(0xf2, 0xc0, 0x4c) }

/// A knob: its ring filled to its value, a small mark where it was, its name over and its value under. Dragged up or
/// right: its new value. A double click puts it back.
fn knob(ui: &mut egui::Ui, w: f32, d: &Desc, id: u8, v: i32, was: Option<i32>) -> Option<i32> {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 104.0), Sense::click_and_drag());
    let c = pos2(r.center().x, r.top() + 52.0);
    let (rad, span) = (25.0, (d.max - d.min).max(1) as f32);
    let at = |v: i32| ((v - d.min) as f32 / span - 0.5) * 270f32.to_radians() - std::f32::consts::FRAC_PI_2;
    let dir = |a: f32| vec2(a.cos(), a.sin());
    let live = resp.hovered() || resp.dragged();
    let p = ui.painter();
    let arc = |a0: f32, a1: f32| (0..=32).map(|i| c + dir(a0 + (a1 - a0) * i as f32 / 32.0) * rad).collect::<Vec<Pos2>>();
    p.add(egui::Shape::line(arc(at(d.min), at(d.max)), Stroke::new(5.0_f32, line())));
    let zero = if d.min < 0 { at(0) } else { at(d.min) };
    p.add(egui::Shape::line(arc(zero, at(v)), Stroke::new(5.0_f32, gold())));
    p.circle_filled(c, rad - 6.0, if live { pick((226, 230, 236), (0x3f, 0x42, 0x4b)) } else { pick((240, 242, 245), (0x2a, 0x2c, 0x33)) });
    p.line_segment([c + dir(at(v)) * 5.0, c + dir(at(v)) * (rad - 9.0)], Stroke::new(3.5_f32, ink()));
    if let Some(o) = was.filter(|o| *o != v) {
        p.circle_filled(c + dir(at(o)) * (rad + 7.0), 3.0, blue());
    }
    p.text(pos2(c.x, r.top() + 2.0), Align2::CENTER_TOP, &d.label, font(14.0), grey());
    let says = d.names.get((v - d.min) as usize).cloned().unwrap_or_else(|| v.to_string());
    p.text(pos2(c.x, r.bottom() - 2.0), Align2::CENTER_BOTTOM, says, font(16.0), ink());
    // the drag's part steps are kept, so a slow drag turns it too
    let key = ui.id().with(("slot_knob", id));
    let mut new = None;
    if resp.dragged() {
        let m = resp.drag_delta().x - resp.drag_delta().y;
        let sum = ui.data(|t| t.get_temp::<f32>(key)).unwrap_or(0.0) + m * (span / 170.0).max(0.04);
        let whole = sum.trunc();
        ui.data_mut(|t| t.insert_temp(key, sum - whole));
        if whole != 0.0 { new = Some((v + whole as i32).clamp(d.min, d.max)) }
    }
    if resp.double_clicked() { new = was }
    resp.on_hover_text(format!("{}\nDrag up or right to turn it up; double click: as it was", what(&d.label)));
    new.filter(|n| *n != v)
}

/// Words in a column this wide, from its left edge.
fn col(ui: &mut egui::Ui, w: f32, t: RichText) {
    ui.allocate_ui_with_layout(vec2(w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(w);
        ui.label(t);
    });
}

/// The round play / pause button.
fn play_button(p: &egui::Painter, c: Pos2, on: bool, can: bool, hover: bool) {
    let ic = if on { Color32::BLACK } else if can { ink() } else { grey().gamma_multiply(0.5) };
    p.circle_filled(c, 17.0, if on { gold() } else if hover && can { pick((214, 224, 240), (0x3f, 0x46, 0x56)) } else { pick((230, 233, 239), (0x2c, 0x2f, 0x37)) });
    if on {
        for dx in [-4.5, 4.5] { p.rect_filled(Rect::from_center_size(c + vec2(dx, 0.0), vec2(5.0, 15.0)), 1.5, ic); }
    } else {
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -8.0), c + vec2(9.0, 0.0), c + vec2(-5.0, 8.0)], ic, Stroke::NONE));
    }
}

/// A heading and a line under it.
fn head(ui: &mut egui::Ui, h: &str, t: &str) {
    ui.label(RichText::new(h).size(20.0).strong().color(ink()));
    ui.add(egui::Label::new(RichText::new(t).size(14.5).color(grey())).wrap());
    ui.add_space(8.0);
}

impl crate::App {
    /// The three pages' buttons, at the top of the debugger.
    pub(crate) fn debug_pages(&mut self, ui: &mut egui::Ui) {
        if self.slots.page == Page::Edit { return }      // (a page of its own, not one of the debugger's)
        for (p, t) in [(Page::Messages, "Messages"), (Page::Slots, "Slots info"), (Page::Works, "How the FM-1 works")] {
            let on = self.slots.page == p;
            let b = egui::Button::new(RichText::new(t).size(16.0).strong().color(if on { Color32::BLACK } else { ink() }))
                .min_size(vec2(0.0, 34.0)).corner_radius(9.0);
            if ui.add(if on { b.fill(gold()) } else { b }).clicked() { self.slots.page = p }
        }
    }

    /// Sends a knob and keeps it until the FM-1 says it has it (one was lost on 2026-12-26: a sound stayed changed).
    fn slots_set(&mut self, track: u8, id: u8, v: i32) {
        if let Some(h) = HEARD.lock().unwrap().as_mut() { h.sure.remove(&(track, id)); }
        self.slots.unsure.insert((track, id), (v, Instant::now(), 1));
        self.slots_send(&set(track, id, v));
    }

    /// The knobs not confirmed: sent again after 150 ms, 20 times at most.
    fn slots_check(&mut self) {
        let mut again = vec![];
        let g = HEARD.lock().unwrap();
        let Some(h) = g.as_ref() else { return };
        self.slots.unsure.retain(|k, (v, at, n)| {
            if h.sure.get(k) == Some(v) || *n >= 20 { return false }
            if at.elapsed() > Duration::from_millis(150) { *at = Instant::now(); *n += 1; again.push(set(k.0, k.1, *v)) }
            true
        });
        drop(g);
        for m in again { self.slots_send(&m) }
    }

    fn slots_send(&self, m: &[u8]) {
        if let Some(l) = &self.link {
            if debug::check(&l.name, debug::Dir::Out, m, "app window", false) {
                let _ = l.out.lock().unwrap().send(m);
            }
        }
    }

    /// Asks the FM-1 what the page shows, one question at a time (SLOOP takes one a pass), and its values twice a second.
    fn slots_ask(&mut self) {
        let mut g = HEARD.lock().unwrap();
        let port = if self.link.is_some() { self.port.clone() } else { String::new() };
        if g.is_none() || self.slots.port != port {
            *g = Some(Heard::default());
            self.slots.port = port;
            self.slots.asks.clear();
            self.slots.orig.clear();
        }
        let h = g.as_mut().unwrap();
        let sl = &mut self.slots;
        if sl.bench.job.is_some() { return }
        if sl.asks.is_empty() && sl.poll_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
            sl.poll_at = Some(Instant::now());
            if h.engines.is_empty() {
                sl.asks.push_back(ask(&[1]));
            } else {
                if h.user.is_empty() { sl.asks.push_back(ask(&[15])) }
                sl.asks.push_back(ask(&[27]));
                if sl.page == Page::Edit { for t in 0..3 { sl.asks.push_back(ask(&[31, t, h.e0 as u8])) } }
                if let Some(t) = h.track {
                    sl.asks.push_back(ask(&[29, t]));
                    if !h.vals.is_empty() {
                        for id in (h.e0..h.e0 + 8).map(|i| i as u8).chain(COMMON) {
                            if !h.desc.contains_key(&id) { sl.asks.push_back(ask(&[5, 0, id])) }
                        }
                    }
                }
            }
        }
        if let (Some(t), false) = (h.track, h.vals.is_empty()) {
            sl.orig.entry((t, h.engine)).or_insert_with(|| h.vals.clone());
        }
        drop(g);
        if self.slots.asked_at.is_none_or(|t| t.elapsed() > Duration::from_millis(25)) {
            if let Some(m) = self.slots.asks.pop_front() {
                self.slots.asked_at = Some(Instant::now());
                self.slots_send(&m);
            }
        }
    }

    /// Play on a slot: its recording on a track with the SAMPLE engine, a short tune round and round.
    fn slots_play(&mut self, slot: usize) {
        self.slots_stop();
        let g = HEARD.lock().unwrap();
        let Some(h) = g.as_ref() else { return };
        let is = |e: u8| h.engines.get(e as usize).is_some_and(|n| n == "SAMPLE");
        let (Some(t), false) = (h.track, h.vals.is_empty()) else { return };
        if !is(h.engine) || t > 2 { return }
        let (e0, was) = (h.e0 as u8, h.vals.get(h.e0).copied().unwrap_or(0));
        drop(g);
        self.slots_set(t, e0, slot as i32);
        self.slots.playing = Some(Playing { slot, track: t, set_was: was, step: 0, note: None, next: Instant::now() + Duration::from_millis(60) });
    }

    /// Pause: the note let go, the track's own sound back.
    pub(crate) fn slots_stop(&mut self) {
        let Some(p) = self.slots.playing.take() else { return };
        if let Some(n) = p.note { self.slots_send(&[0x80 | p.track, n, 0]) }
        self.slots_send(&[0xB0 | p.track, 123, 0]);
        let e0 = HEARD.lock().unwrap().as_ref().map_or(0, |h| h.e0 as u8);
        if e0 > 0 { self.slots_set(p.track, e0, p.set_was) }
    }

    /// Each frame (main.rs): the tune's next note; stopped when the page isn't shown, or another track is picked.
    /// "Play it on the FM-1" stopped, its key let go.
    pub(crate) fn slot_show_stop(&mut self) {
        if let Some((_, t, q)) = self.slots.show.take() {
            for (_, m, _) in q.iter().filter(|m| m.1[0] == 0x80 | t) { self.slots_send(m) }
        }
        self.slots.show_says.clear();
    }

    fn slot_show_tick(&mut self, ctx: &egui::Context) {
        if self.slots.show.is_none() { return }
        if self.link.is_none() || self.slots.page != Page::Edit { return self.slot_show_stop() }
        ctx.request_repaint_after(Duration::from_millis(15));
        while let Some((_, m, says)) = { let q = &mut self.slots.show.as_mut().unwrap().2; if q.front().is_some_and(|f| f.0 <= Instant::now()) { q.pop_front() } else { None } } {
            self.slots_send(&m);
            if !says.is_empty() { self.slots.show_says = says }
        }
        if self.slots.show.as_ref().unwrap().2.is_empty() { self.slot_show_stop() }
    }

    pub(crate) fn slots_tick(&mut self, ctx: &egui::Context) {
        self.shrub_tick(ctx);
        self.slot_show_tick(ctx);
        self.fx_tick(ctx);
        self.slots_check();
        if !self.slots.unsure.is_empty() { ctx.request_repaint_after(Duration::from_millis(50)) }
        let shown = (self.dbg_here || self.dbg.open) && matches!(self.slots.page, Page::Slots | Page::Edit);
        if self.slots.ab.as_ref().is_some_and(|a| !shown || a.2.elapsed() > a.3 + Duration::from_millis(200)) { self.slots.ab = None }
        let Some(track) = self.slots.playing.as_ref().map(|p| p.track) else { return };
        let picked = HEARD.lock().unwrap().as_ref().and_then(|h| h.track);
        if !shown || picked != Some(track) || self.link.is_none() {
            self.slots_stop();
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(15));
        let p = self.slots.playing.as_mut().unwrap();
        if Instant::now() < p.next { return }
        let n = if p.slot == 7 { BEAT[p.step % 8] } else { TUNE[p.step % 8] };
        let old = p.note.take();
        p.note = (n > 0).then_some(n);
        p.step += 1;
        p.next = Instant::now() + Duration::from_millis(330);
        if let Some(o) = old { self.slots_send(&[0x80 | track, o, 0]) }
        if n > 0 { self.slots_send(&[0x90 | track, n, 92]) }
    }

    /// An FM-1 was just connected, maybe with another firmware under the same USB name: nothing kept from before.
    pub(crate) fn slots_forget(&mut self) {
        *HEARD.lock().unwrap() = None;
        self.slots.since = Some(Instant::now());
    }

    pub(crate) fn slots_for(&self) -> For {
        let shrub = self.is_shrub();
        let s = self.shared.lock().unwrap();
        let says = s.firmware.as_deref();
        let name = match says {
            Some(i) => crate::screen::firmware_name(i, s.identity.as_deref()),
            None => crate::screen::community(None, s.identity.as_deref(), &self.port).map_or(self.port.clone(), |c| c.name.to_string()),
        };
        #[cfg(debug_assertions)]   // (tests: the page seen with another firmware plugged in)
        if std::env::var("FM1_AS_SHRUB").is_ok() { return For::Shrub }
        #[cfg(debug_assertions)]
        if let Ok(f) = std::env::var("FM1_AS_OTHER") { return fits(true, Some(&f), false, true, &f) }
        if self.is_dusk() { return For::Dusk }
        fits(self.link.is_some(), says, shrub, self.slots.since.is_none_or(|t| t.elapsed() > Duration::from_secs(5)), &name)
    }

    /// The slot page when it can't edit this FM-1: why, in big words.
    fn no_slots_page(&mut self, ctx: &egui::Context, big: String, more: &str) {
        ctx.request_repaint_after(Duration::from_millis(200));
        egui::CentralPanel::default().frame(panel()).show(ctx, |ui| {
            let side = (ui.available_height() - 24.0).min(ui.available_width() * 0.5).max(200.0);
            ui.horizontal_top(|ui| {
                self.slots_screen(ui, side);
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(RichText::new(big).size(28.0).strong().color(amber())).wrap());
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(RichText::new(more).size(20.0).color(ink())).wrap());
                });
            });
        });
    }

    pub(crate) fn slots_page(&mut self, ctx: &egui::Context) {
        if self.slots.page == Page::Edit {
            match self.slots_for() {
                For::Shrub => return self.shrub_page(ctx),       // (shrubslots.rs; SLOOP's questions are not sent to it)
                For::Dusk => return self.dusk_page(ctx),         // (duskslots.rs)
                For::Sloop | For::NoFm1 => {}
                For::Asking => {
                    self.slots_ask();
                    return self.no_slots_page(ctx, tr("Looking at which firmware is on the FM-1…").into(), "");
                }
                For::Other(name) => {
                    let silent = self.shared.lock().unwrap().firmware.is_none();
                    if silent { self.slots_ask() }               // (a late answer still opens SLOOP's page)
                    let more = if silent { tr("The slot editor works with SLOOP and SHRUB. If SHRUB is on this FM-1, turn the big screen on and press HOME on the FM-1.") } else { tr("The slot editor works with SLOOP and SHRUB, not with this firmware. Nothing on your FM-1 was changed.") };
                    return self.no_slots_page(ctx, tr("No slot editor for {}").replace("{}", &name), more);
                }
            }
        }
        self.slots_ask();
        ctx.request_repaint_after(Duration::from_millis(33));
        egui::CentralPanel::default().frame(panel()).show(ctx, |ui| {
            compact(ui);
            let mut area = egui::ScrollArea::vertical().id_salt(self.slots.page as u8).auto_shrink([false, false]);
            if let Some(y) = self.slots.scroll_to.take() { area = area.vertical_scroll_offset(y) }
            area.show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 18, top: 4, bottom: 18 }).show(ui, |ui| {
                    match self.slots.page {
                        Page::Works => self.works_ui(ui),
                        Page::Edit => {
                            let user = HEARD.lock().unwrap().as_ref().map(|h| h.user.clone()).unwrap_or_default();
                            self.fx_ui(ui, &user);
                        }
                        _ => self.slots_ui(ui),
                    }
                });
            });
        });
    }

    /// The FM-1's screen, live, this big.
    pub(crate) fn slots_screen(&self, ui: &mut egui::Ui, side: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 12.0, Color32::BLACK);
        p.rect_stroke(r, 12.0, Stroke::new(2.0_f32, Color32::from_rgb(0x4a, 0x4c, 0x54)), StrokeKind::Inside);
        match &self.texture {
            Some(t) if self.link.is_some() => {
                p.image(t.id(), r.shrink(12.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            _ => { p.text(r.center(), Align2::CENTER_CENTER, "The FM-1's screen\nshows here", font(18.0), Color32::from_gray(150)); }
        }
    }

    fn slots_ui(&mut self, ui: &mut egui::Ui) {
        let g = HEARD.lock().unwrap();
        let h = g.as_ref().unwrap();
        let (track, engine, e0) = (h.track, h.engine, h.e0);
        let sample = h.engines.get(engine as usize).is_some_and(|e| e == "SAMPLE");
        let ename = h.engines.get(engine as usize).cloned().unwrap_or_default();
        let (vals, desc, user, user_kb, fw) = (h.vals.clone(), h.desc.clone(), h.user.clone(), h.user_kb, h.firmware.clone());
        drop(g);
        let was = track.and_then(|t| self.slots.orig.get(&(t, engine)).cloned()).unwrap_or_default();
        let mut send: Vec<Vec<u8>> = vec![];
        let mut now = vals.clone();
        let playing = self.slots.playing.as_ref().map(|p| p.slot);
        let mut press: Option<usize> = self.slots.press.take();
        if let (Some((id, v)), Some(t)) = (self.slots.turn.take(), track) {
            if let Some(x) = now.get_mut(id as usize) { *x = v; send.push(set(t, id, v)) }
        }

        ui.horizontal_top(|ui| {
            self.slots_screen(ui, 330.0);
            ui.add_space(22.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                head(ui, "The knobs that shape this sound",
                    "Drag a knob: the FM-1 changes at once, and its screen shows it. A blue dot marks where a knob was.");
                if vals.is_empty() {
                    let t = if self.link.is_none() { "Plug in the FM-1 to see and turn its knobs." }
                        else if fw.is_empty() { "Waiting for SLOOP… The knobs work with SLOOP on the FM-1. The charts below work with any firmware." } else { "Reading the sound…" };
                    ui.label(RichText::new(t).size(17.0).color(amber()));
                    return;
                }
                let tr = track.unwrap_or(0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Track").size(16.0).color(grey()));
                    for t in 0..4u8 {
                        let on = tr == t;
                        let b = egui::Button::new(RichText::new(if t == 3 { "Drums".to_string() } else { (t + 1).to_string() }).size(16.0).strong()
                            .color(if on { Color32::BLACK } else { ink() })).min_size(vec2(44.0, 32.0)).corner_radius(8.0);
                        if ui.add(if on { b.fill(gold()) } else { b }).clicked() && !on { send.push(ask(&[27, t])) }
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new(format!("{ename} engine")).size(16.0).strong().color(ink()));
                    ui.add_space(12.0);
                    let moved = was != vals && was.len() == vals.len();
                    if ui.add_enabled(moved, egui::Button::new(RichText::new("Put the sound back").size(15.0)).min_size(vec2(0.0, 32.0)).corner_radius(8.0)).clicked() {
                        for (i, (a, b)) in was.iter().zip(&vals).enumerate() {
                            if a != b { send.push(set(tr, i as u8, *a)); now[i] = *a }
                        }
                    }
                });
                ui.add_space(10.0);
                for (name, ids) in [("This engine", (0..8).map(|i| (e0 + i) as u8).collect::<Vec<_>>()), ("Every sound", COMMON.to_vec())] {
                    ui.label(RichText::new(name).size(14.0).color(grey()));
                    ui.horizontal(|ui| {
                        let shown: Vec<_> = ids.iter().filter_map(|i| desc.get(i).filter(|d| d.max > d.min).map(|d| (*i, d))).collect();
                        let w = (ui.available_width() / 9.0 - 8.0).clamp(58.0, 96.0);
                        for (id, d) in shown {
                            let Some(v) = vals.get(id as usize).copied() else { continue };
                            if let Some(n) = knob(ui, w, d, id, v, was.get(id as usize).copied()) {
                                send.push(set(tr, id, n));
                                now[id as usize] = n;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });
        });
        ui.add_space(20.0);

        head(ui, "The sample slots",
            "SLOOP's SAMPLE engine plays recordings from 12 slots. Eight come with SLOOP, inside the firmware. Four are yours, in their own memory. The bar is each slot's size.");
        let now_set = if sample { vals.get(e0).copied() } else { None };
        let w = (ui.available_width() - 5.0 * 12.0) / 6.0;
        let k = self.slots.chart;
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for i in row * 6..row * 6 + 6 {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click());
                    let on = now_set == Some(i as i32);
                    let changed = i < 8 && BUILT[i].bytes.0 != BUILT[i].bytes.1;
                    let p = ui.painter();
                    p.rect_filled(r, 10.0, if on { hilite() } else { pick((246, 247, 250), (0x1f, 0x21, 0x27)) });
                    let edge = if changed { red() } else if on { gold() } else if resp.hovered() { blue() } else { line() };
                    p.rect_stroke(r, 10.0, Stroke::new(if changed || on { 2.5 } else { 1.0_f32 }, edge), StrokeKind::Inside);
                    let (name, recs, bytes, full, own) = if i < 8 {
                        let b = &BUILT[i];
                        let n = b.bytes.0 as f32 + (b.bytes.1 as f32 - b.bytes.0 as f32) * k;
                        (b.name.to_string(), if k > 0.5 { b.recs.1 } else { b.recs.0 }, n, 90_000.0, false)
                    } else {
                        let u = user.get(i - 8).cloned().unwrap_or_default();
                        (if u.0 == 0 { format!("USR{}", i - 7) } else { u.1 }, u.0 as u32, u.2 as f32 * 1024.0, user_kb.max(1) as f32 * 1024.0, true)
                    };
                    let x = r.left() + 14.0;
                    p.text(pos2(x, r.top() + 12.0), Align2::LEFT_TOP, &name, font(17.0), ink());
                    let tag = if changed { ("CHANGES", red_ink()) } else if own { (if recs == 0 { "EMPTY" } else { "YOURS" }, if recs == 0 { grey() } else { green_ink() }) } else { ("", grey()) };
                    p.text(pos2(r.right() - 58.0, r.top() + 15.0), Align2::RIGHT_TOP, tag.0, font(13.0), tag.1);
                    let says = if recs == 0 { "No recording".to_string() } else { format!("{recs} recording{}", if recs == 1 { "" } else { "s" }) };
                    p.text(pos2(x, r.top() + 40.0), Align2::LEFT_TOP, says, font(14.0), grey());
                    let bar = Rect::from_min_size(pos2(x, r.top() + 66.0), vec2(r.width() - 28.0, 8.0));
                    p.rect_filled(bar, 4.0, line());
                    if bytes > 0.0 {
                        let c = if changed { red() } else if own { green() } else { blue() };
                        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * (bytes / full).min(1.0), 8.0)), 4.0, c);
                    }
                    p.text(pos2(x, r.top() + 82.0), Align2::LEFT_TOP, if own { format!("{:.0} of {user_kb} KB", bytes / 1024.0) } else { format!("{:.1} KB", bytes / 1024.0) }, font(13.0), grey());
                    if on { p.text(pos2(r.right() - 14.0, r.top() + 82.0), Align2::RIGHT_TOP, "THIS TRACK", font(12.0), amber()); }
                    // play / pause, at its top right corner
                    let can = sample && track.is_some_and(|t| t < 3) && (i < 8 || recs > 0);
                    let mine = playing == Some(i);
                    let br = Rect::from_center_size(pos2(r.right() - 28.0, r.top() + 25.0), vec2(36.0, 36.0));
                    let b = ui.interact(br, ui.id().with(("slot_play", i)), if can { Sense::click() } else { Sense::hover() });
                    let p = ui.painter();
                    play_button(p, br.center(), mine, can, b.hovered());
                    if b.clicked() { press = Some(i) }
                    let b = b.on_hover_text(if mine { "Pause: your own sound comes back" } else if can { "Play this slot on the FM-1" } else if i >= 8 && recs == 0 { "Nothing recorded here" } else { "Pick a track with a SAMPLE sound first" });
                    b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, can, format!("{} {name}", if mine { "Pause" } else { "Play" })));
                    let playable = sample && !on && (i < 8 || recs > 0) && playing.is_none() && !b.hovered();
                    if playable && resp.clicked() {
                        send.push(set(track.unwrap_or(0), e0 as u8, i as i32));
                        now[e0] = i as i32;
                    }
                    if playable { resp.on_hover_text("Click: this track plays it (Put the sound back undoes it)"); }
                }
            });
            ui.add_space(12.0);
        }
        if !sample && !vals.is_empty() {
            ui.label(RichText::new(format!("This track plays the {ename} engine, which makes its sound with no recordings. Pick a track with a SAMPLE sound to see its slot.")).size(14.5).color(amber()));
        }
        ui.add_space(6.0);
        self.fx_ui(ui, &user);
        ui.add_space(20.0);
        self.chart_ui(ui);

        if let Some(i) = press { if playing == Some(i) { self.slots_stop() } else { self.slots_play(i) } }
        for m in &send {
            if m[4] == 31 { self.slots_set(m[5], m[6], v14(&m[7..])) } else { self.slots_send(m) }
        }
        if !send.is_empty() {
            if let Some(h) = HEARD.lock().unwrap().as_mut() { if h.vals.len() == now.len() { h.vals = now } }
        }
    }

    /// The slot's transfer goes on whatever page shows; what plays here stops when the page is left.
    fn fx_tick(&mut self, ctx: &egui::Context) {
        let shown = (self.dbg_here || self.dbg.open) && matches!(self.slots.page, Page::Slots | Page::Edit);
        if !shown { (self.slots.bench.player, self.slots.bench.rec) = (None, None) }
        let Some(mut j) = self.slots.bench.job.take() else { return };
        let d = if self.link.is_none() { Some(Done::Failed("The FM-1 isn't plugged in.".into())) } else { j.tick(Instant::now(), |m| self.slots_send(m)) };
        self.slots.bench.job = Some(j);
        if let Some(d) = d {
            self.slots.bench.over(d, Shelf::new());
            if let Some(h) = HEARD.lock().unwrap().as_mut() { h.user.clear() }      // (asked again)
        }
        ctx.request_repaint_after(Duration::from_millis(3));
    }

    /// Which tracks play together: a button each (the FM-1's own MUTE), any two, three or all four.
    fn together(&mut self, ui: &mut egui::Ui, user: &[(u8, String, u8)], busy: bool) {
        let Some((mix, solo, plays, names)) = HEARD.lock().unwrap().as_ref().map(|h| (h.mix.clone(), h.solo, track_slots(h), h.engines_on.iter().map(|e| h.engines.get(*e as usize).cloned().unwrap_or_default()).collect::<Vec<_>>())) else { return };
        if user.is_empty() || mix.len() < 4 || plays.iter().flatten().count() < 2 { return }     // (from two of your slots on)
        // what was asked for shows at once; asked again until the FM-1 says it's so
        let mut mix = mix;
        for t in 0..4u8 {
            let Some((rest, sent, n)) = self.slots.resting[t as usize] else { continue };
            if mix[t as usize].1 == rest || n > 8 { self.slots.resting[t as usize] = None; continue }
            if sent.elapsed() > Duration::from_millis(700) {
                self.slots.resting[t as usize] = Some((rest, Instant::now(), n + 1));
                self.slots.asks.push_front(mute(t, mix[t as usize].0, rest));
            }
            mix[t as usize].1 = rest;
        }
        let on = mix.iter().filter(|m| !m.1).count();
        let mut set: Vec<(u8, bool)> = vec![];
        {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(26.0);
            ui.label(RichText::new("Who plays together?").size(17.0).strong().color(ink()));
            for t in 0..4u8 {
                let heard = !mix[t as usize].1;
                let what = match plays.get(t as usize).copied().flatten() { Some(i) => user.get(i as usize).map_or(String::new(), |u| u.1.clone()), None if t == 3 => "Drums".into(), None => names.get(t as usize).cloned().unwrap_or_default() };
                let b = egui::Button::new(RichText::new(format!("{}  {what}", t + 1)).size(16.0).strong().color(if heard { Color32::BLACK } else { grey() })).min_size(vec2(118.0, 34.0)).corner_radius(9.0);
                let last = heard && on == 1;
                if ui.add_enabled(!busy && !last, if heard { b.fill(gold()) } else { b }).on_hover_text(if heard { "It plays. Click: it rests (MUTE on the FM-1)" } else { "It rests. Click: it plays again" }).on_disabled_hover_text(if last { "One has to play" } else { "Saving" }).clicked() { set.push((t, heard)) }
            }
            if ui.add_enabled(!busy && on < 4, egui::Button::new(RichText::new("All four").size(16.0)).min_size(vec2(84.0, 34.0)).corner_radius(9.0)).clicked() { set.extend((0..4).map(|t| (t, false))) }
            let says = if solo != 0 { "SOLO is on at the FM-1 (GLO + keys 5 to 8)".to_string() } else { match on { 4 => "All four play".into(), 1 => "One plays".into(), n => format!("{n} play together") } };
            ui.label(RichText::new(says).size(16.0).color(if on < 4 || solo != 0 { gold_ink() } else { grey() }));
        }
        for (t, rest) in set {
            self.slots.resting[t as usize] = Some((rest, Instant::now(), 1));
            self.slots.asks.push_front(mute(t, mix[t as usize].0, rest));       // (one a pass: SLOOP loses the others)
        }
    }

    /// Effects on your own slots: heard at once, saved where they live.
    fn fx_ui(&mut self, ui: &mut egui::Ui, user: &[(u8, String, u8)]) {
        // (its explanation is below, while no slot is open: an open slot needs the room for its knobs)
        let usb = self.link.is_some();                     // (the cable or the FM-1's own Wi-Fi)
        let busy = self.slots.bench.job.is_some();
        ui.horizontal(|ui| {                               // (one line, as high with the buttons as without)
            ui.set_min_height(34.0);
            ui.label(RichText::new("Effects on your slots").size(20.0).color(ink()));
            self.together(ui, user, busy);
        });
        if let Some((_, name)) = &self.slots.waiting {
            let t = if self.slots.bench.slot.is_none() { format!("{name}: pick a slot for it. Nothing is written until you press Save.") } else { format!("{name}: reading the slot first, so Undo can bring its sound back.") };
            ui.label(RichText::new(t).size(18.0).strong().color(gold_ink()));
            let b = &self.slots.bench;
            if !busy && !b.bringing() && (b.orig.is_some() || b.blank) { if let Some((s, _)) = self.slots.waiting.take() { self.slots.bench.bring(s) } }
        }
        if !usb { self.slots.seen.clear(); self.slots.before = Default::default() }     // (maybe another FM-1 next)
        keep_before(&mut self.slots.seen, &mut self.slots.before, user);
        let mut from = vec![];
        let cell = ((ui.available_width() - 40.0) / 4.0 - ui.spacing().item_spacing.x).max(200.0);
        let (plays, sample, e0) = HEARD.lock().unwrap().as_ref().map_or(([None; 3], None, 0), |h| (track_slots(h), h.engines.iter().position(|e| e == "SAMPLE"), h.e0));
        let mut go = None;
        ui.horizontal_top(|ui| {
            for i in 0..4u8 {
              ui.allocate_ui_with_layout(vec2(cell, 92.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(cell);
                let u = user.get(i as usize).cloned().unwrap_or_default();
                let why = if !usb { "Connect the FM-1" } else if user.is_empty() { "The slots work with SLOOP" } else { "" };
                let on = self.slots.bench.slot == Some(i);
                let t = format!("USR{}  {}", i + 1, if u.0 == 0 { tr("empty") } else { &u.1 });
                let b = egui::Button::new(RichText::new(t).size(16.0).strong().color(if on { Color32::BLACK } else if why.is_empty() { ink() } else { grey() })).min_size(vec2(150.0, 38.0)).corner_radius(9.0);
                let r = ui.add_enabled(why.is_empty() && !busy, if on { b.fill(gold()) } else { b });
                if r.clicked() { if on { self.slots.bench = Default::default() } else { self.slots.bench.open(i) } }
                from.push(r.rect.center_bottom());
                r.on_disabled_hover_text(why);
                if !user.is_empty() {
                    if let Some(w) = &self.slots.before[i as usize] { ui.label(RichText::new(format!("{}: {}", tr("Before"), holds(w))).size(16.0).color(grey())); }
                    let new = self.slots.before[i as usize].is_some();
                    ui.label(RichText::new(format!("{}: {}", tr("Now"), holds(&u))).size(16.0).strong().color(if new { green_ink() } else { ink() }));
                    if u.0 > 0 {
                        let on: Vec<String> = plays.iter().enumerate().filter(|(_, p)| **p == Some(i)).map(|(t, _)| (t + 1).to_string()).collect();
                        ui.label(RichText::new(match on.len() { 0 => "No track plays it yet".to_string(), 1 => format!("Track {} plays it", on[0]), _ => format!("Tracks {} play it", on.join(" and ")) }).size(16.0).color(if on.is_empty() { grey() } else { gold_ink() }));
                        let showing = self.slots.show.as_ref().is_some_and(|s| s.0 == i);
                        let b = egui::Button::new(RichText::new(if showing { "Stop" } else { "Play it on the FM-1" }).size(15.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(0xb0, 0x12, 0x5e)).min_size(vec2(180.0, 32.0)).corner_radius(8.0);
                        if ui.add_enabled(!busy && usb && sample.is_some(), b).on_hover_text("Does the steps for you: a track is chosen, set to this slot, and three keys are held. The track keeps this sound until you choose another. No project is saved.").clicked() { go = Some(i) }
                    }
                }
              });
            }
        });
        if let Some(i) = go {
            let same = self.slots.show.as_ref().is_some_and(|s| s.0 == i);
            self.slot_show_stop();
            if let (false, Some(e)) = (same, sample) {
                let had = plays.iter().position(|p| *p == Some(i));
                let t = had.unwrap_or([0, 1, 2, 2][i as usize]) as u8;
                let mut at = Instant::now();
                let q = show_slot(i, t, e as u8, e0 as u8, had.is_some()).into_iter().map(|(w, m, s)| { at += Duration::from_millis(w); (at, m, s) }).collect();
                self.slots.show = Some((i, t, q));
            }
        }
        ui.add_space(4.0);
        if !self.slots.show_says.is_empty() { ui.label(RichText::new(&self.slots.show_says).size(22.0).strong().color(gold_ink())); }
        if !user.is_empty() || self.slots.going_in.is_some() {
            let b = &self.slots.bench;
            let part = b.job.as_ref().filter(|j| j.writing).and_then(|j| b.slot.map(|n| (n, j.part())));
            let began = part.is_some() && self.slots.going_in.is_none();
            match part {
                Some((n, _)) => self.slots.going_in = Some(n),
                None => if let Some(n) = self.slots.going_in.take() { if b.is_saved() { self.slots.just_in = Some((n, Instant::now())) } }
            }
            let lit = self.slots.just_in.map(|(n, t)| (n, t.elapsed().as_secs_f32() / 3.0)).filter(|l| l.1 < 1.0);
            let listed = if user.is_empty() { &self.slots.seen[..] } else { user };
            let r = memory_map(ui, listed, part, &from, lit, self.slots.bench.slot.is_some());
            if began { ui.scroll_to_rect(r.expand2(vec2(0.0, 200.0)), None) }        // (Save is further down: come and see)
        }
        ui.add_space(8.0);
        let Some(slot) = self.slots.bench.slot else {
            if usb && !user.is_empty() {
                ui.label(RichText::new("Click the slot you want to work on.").size(22.0).strong().color(ink()));
                ui.add_space(6.0);
                ui.label(RichText::new("USR means user: these four slots are yours to fill. SLOOP's own sounds are built in and stay as they are.").size(18.0).color(ink()));
                ui.label(RichText::new("Press play and turn the knobs: you hear it at once on this computer. Save puts it in the FM-1. Undo brings the original back.").size(16.0).color(ink()));
                ui.add_space(14.0);
                head(ui, "How a slot makes a sound", "The FM-1's main screen shows the name of the sound setting (as GM KIT). Its SET says which slot that sound plays: press EDIT to see it.");
                let i = self.slots.show.as_ref().map(|s| s.0).or_else(|| (0..4u8).find(|i| user[*i as usize].0 > 0)).unwrap_or(0);
                let t = self.slots.show.as_ref().map(|s| s.1).or_else(|| plays.iter().position(|p| *p == Some(i)).map(|t| t as u8)).unwrap_or([0, 1, 2, 2][i as usize]);
                slot_path(ui, i, t, if user[i as usize].0 == 0 { "empty: no sound" } else { &user[i as usize].1 });
                ui.add_space(14.0);
                head(ui, "What the app and the FM-1 say to each other", "The real messages, over the cable. F0 7D 46 4C starts each one, then the question's number, and F7 ends it.");
                let got = HELLO.lock().unwrap().clone();
                let fw = HEARD.lock().unwrap().as_ref().map(|h| h.firmware.clone()).unwrap_or_default();
                talk(ui, "App", "Hello. Who are you?", &ask(&[1]), blue());
                if let Some(m) = &got[0] { talk(ui, "FM-1", &format!("I am {fw}."), m, green_ink()) }
                talk(ui, "App", "What is in my four slots?", &ask(&[15]), blue());
                if let Some(m) = &got[1] { talk(ui, "FM-1", &(0..4).map(|i| format!("USR{}: {}.", i + 1, holds(&user[i]))).collect::<Vec<_>>().join("  "), m, green_ink()) }
            }
            return
        };
        // always in sight: the slot being worked on, what's in it, and whether what's heard is saved
        ui.horizontal_wrapped(|ui| {
            let b = &self.slots.bench;
            let u = user.get(slot as usize).cloned().unwrap_or_default();
            let named = if u.0 == 0 { tr("empty").to_string() } else { u.1 };
            ui.label(RichText::new(format!("You are working on slot {}: {named}", slot + 1)).size(24.0).strong().color(gold_ink()));
            // Save and Undo right here, in sight whatever the page is scrolled to below
            let (fx, broken, shown) = (b.fx, b.broken, b.base().is_some() || b.broken);
            let (can_save, can_undo) = (broken || !b.is_saved(), broken || !b.is_original());
            let undo = if b.blank { "Undo: empty again" } else { "Undo: the original back" };
            let state = if b.job.is_some() { "" } else if b.is_saved() { "The slot has this sound now." } else { "Not saved yet: only you hear it." };
            let good = b.is_saved();
            if shown {
                ui.add_space(10.0);
                let b = egui::Button::new(RichText::new(format!("Save in USR{}", slot + 1)).size(18.0).strong().color(Color32::BLACK)).fill(gold()).min_size(vec2(180.0, 42.0)).corner_radius(10.0);
                if ui.add_enabled(usb && !busy && can_save, b).clicked() { self.slots_stop(); self.slot_show_stop(); self.slots.bench.save(fx, Shelf::new()) }
                let b = egui::Button::new(RichText::new(undo).size(16.0)).min_size(vec2(200.0, 42.0)).corner_radius(10.0);
                if ui.add_enabled(usb && !busy && can_undo, b).clicked() { self.slots_stop(); self.slot_show_stop(); self.slots.bench.undo(Shelf::new()) }
                ui.label(RichText::new(state).size(18.0).strong().color(if good { green_ink() } else { red_ink() }));
            }
        });
        ui.add_space(6.0);
        if let Some(j) = &self.slots.bench.job {
            let t = if j.writing { format!("Saving in USR{}. Keep the FM-1 connected.", slot + 1) } else { format!("Reading USR{} from the FM-1", slot + 1) };
            ui.label(RichText::new(t).size(16.0).strong().color(ink()));
            ui.add_space(4.0);
            let (m, t) = j.saying();
            talk(ui, "App", &t, &m, blue());
            ui.add(egui::ProgressBar::new(j.part()).desired_width(460.0).desired_height(12.0).fill(gold()));
            ui.add_space(8.0);
        } else if !self.slots.bench.says.is_empty() {
            let b = &self.slots.bench;
            ui.add(egui::Label::new(RichText::new(&b.says).size(16.0).strong().color(if b.bad { red_ink() } else { green_ink() })).wrap());
            ui.add_space(8.0);
        }
        self.slots.bench.arrive();
        self.bring_ui(ui, busy);
        let Some(o) = self.slots.bench.base() else { return };
        let songs = o.pcm.len();
        let birds = o.raw.get(8..14) == Some(b"BIRDS\0");
        let (ring, tuneful) = (!o.once(), o.tuneful());
        let names: Vec<String> = (0..songs).map(|i| if birds && songs == 8 { BIRDS[i].to_string() } else { o.note(i) }).collect();
        ui.horizontal_wrapped(|ui| {
            if tuneful {
                let on = self.slots.bench.tune;
                let b = egui::Button::new(RichText::new("Play a tune").size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(0.0, 34.0)).corner_radius(9.0);
                if ui.add(if on { b.fill(gold()) } else { b }).clicked() { self.slots.bench.tune = !on; if self.slots.bench.player.is_some() { self.slots.bench.play() } }
            }
            for i in 0..songs {
                let on = self.slots.bench.song == i && !(tuneful && self.slots.bench.tune);
                let b = egui::Button::new(RichText::new(&names[i]).size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(0.0, 34.0)).corner_radius(9.0);
                if ui.add(if on { b.fill(gold()) } else { b }).clicked() {
                    (self.slots.bench.song, self.slots.bench.tune) = (i, false);
                    if self.slots.bench.player.is_some() { self.slots.bench.play() }
                }
            }
        });
        ui.add_space(10.0);
        let (mut playing, mut pressed) = (self.slots.bench.player.is_some(), false);
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
            play_button(ui.painter(), r.center(), playing, true, resp.hovered());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, if playing { "Pause" } else { "Play" }));
            if resp.clicked() { pressed = true }
            ui.add_space(8.0);
            let at = self.slots.bench.player.as_ref().map(|p| p.at());
            let shape: Vec<f32> = self.slots.bench.sound().map(|(x, _)| x.chunks(x.len() / 240 + 1).map(|c| c.iter().fold(0f32, |m, v| m.max(v.abs()))).collect()).unwrap_or_default();
            let (r, _) = ui.allocate_exact_size(vec2((ui.available_width() - 250.0).max(200.0), 46.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 8.0, pick((246, 247, 250), (0x1f, 0x21, 0x27)));
            let w = r.width() / shape.len().max(1) as f32;
            for (i, v) in shape.iter().enumerate() {
                let past = at.is_some_and(|a| i as f32 / shape.len() as f32 <= a);
                let c = pos2(r.left() + (i as f32 + 0.5) * w, r.center().y);
                p.rect_filled(Rect::from_center_size(c, vec2((w - 1.0).max(1.0), 2.0 + v * 54.0)), 1.0, if past { gold() } else { blue() });
            }
            ui.add_space(10.0);
            for (plain, t) in [(true, "Before"), (false, "After")] {
                let on = self.slots.bench.plain == plain;
                let b = egui::Button::new(RichText::new(t).size(15.0).strong().color(if on { Color32::BLACK } else { ink() })).min_size(vec2(84.0, 38.0)).corner_radius(9.0);
                if ui.add(if on { b.fill(gold()) } else { b }).clicked() { self.slots.bench.plain = plain }
            }
        });
        if pressed {
            playing = !playing;
            if playing { self.slots_stop(); self.slots.bench.play() } else { self.slots.bench.player = None }
        }
        ui.add_space(12.0);
        let was = self.slots.bench.fx;
        for (t, tip, part) in [("Try any, together too", "As many together as you like", 0..crate::slotfx::MUSIC), ("Music", "The sound plays in the style's own rhythm, from one key", crate::slotfx::MUSIC..READY.len())] {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t).size(15.0).color(grey())).on_hover_text(tip);
                if part.start > 0 { ui.spacing_mut().item_spacing.x = 5.0 }        // (seventeen on one line)
                for i in part.clone() {
                    let on = self.slots.bench.ready >> i & 1 == 1;
                    let b = egui::Button::new(RichText::new(READY[i].0).size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(0.0, 34.0)).corner_radius(9.0);
                    if ui.add(if on { b.fill(gold()) } else { b }).clicked() { self.slots.bench.try_one(i) }
                }
                if part.start == 0 && ui.add_enabled(was != Fx::default(), egui::Button::new(RichText::new("No effects").size(15.0)).min_size(vec2(0.0, 34.0)).corner_radius(9.0)).clicked() { self.slots.bench.clear() }
            });
            if part.start == 0 { ui.add_space(6.0) }
        }
        use crate::rack;
        for (t, from, to) in [("Studio Effects", 1, rack::STUDIO.len() as u8), ("Guitars", rack::STUDIO.len() as u8 + 1, rack::LAST)] {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr(t)).size(15.0).color(grey()));
                for k in from..=to {
                    if rack::name(k) == "George" { continue }          // (taken out, 2026-12-27; the others keep their numbers)
                    let on = rack::on(was.rack, k);
                    let b = egui::Button::new(RichText::new(rack::name(k)).size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(0.0, 34.0)).corner_radius(9.0);
                    if ui.add(if on { b.fill(gold()) } else { b }).clicked() { self.slots.bench.pick(k) }
                }
            });
        }
        let look = self.slots.bench.look;
        if look > 0 {
            // its own sliders: the same ones as in Studio Effects
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for p in rack::params(look) {
                    let mut v = p.at.load(std::sync::atomic::Ordering::Relaxed) as f32 / p.scale;
                    if ui.add(crate::proslider::ProSlider::new(&mut v, p.min..=p.max).text(tr(p.name)).suffix(p.unit).max_decimals(if p.scale > 1.0 { 1 } else { 0 }).strip()).changed() {
                        p.at.store((v * p.scale).round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        for (n, a, _) in rack::switches(look) {
                            let on = a.load(std::sync::atomic::Ordering::Relaxed);
                            let b = egui::Button::new(RichText::new(tr(n)).size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(44.0, 34.0)).corner_radius(9.0);
                            if ui.add(if on { b.fill(gold()) } else { b }).clicked() { a.store(!on, std::sync::atomic::Ordering::Relaxed) }
                        }
                        if look == 7 {
                            for (m, n) in [(1, "I"), (2, "II"), (3, "I+II")] {
                                let on = crate::juno::MODE.load(std::sync::atomic::Ordering::Relaxed) == m;
                                let b = egui::Button::new(RichText::new(n).size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(44.0, 34.0)).corner_radius(9.0);
                                if ui.add(if on { b.fill(gold()) } else { b }).clicked() { crate::juno::MODE.store(m, std::sync::atomic::Ordering::Relaxed) }
                            }
                        }
                    });
                    if was.rack.count_ones() > 1 {
                        // several on: whose faders these are, and a click for another's
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Faders of").size(15.0).color(grey()));
                            for k in (1..=rack::LAST).filter(|k| rack::on(was.rack, *k)) {
                                let b = egui::Button::new(RichText::new(rack::name(k)).size(14.0).color(if k == look { gold() } else { ink() })).min_size(vec2(0.0, 28.0)).corner_radius(9.0);
                                if ui.add(if k == look { b.stroke(Stroke::new(1.5_f32, gold())) } else { b }).clicked() { self.slots.bench.look = k }
                            }
                        });
                    }
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(RichText::new(tr("Reset")).size(15.0)).min_size(vec2(90.0, 34.0)).corner_radius(9.0)).clicked() { rack::reset(look) }
                });
            });
        }
        self.slots.bench.fx.set = rack::stand_all(self.slots.bench.fx.rack);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let w = ((ui.available_width() - 150.0) / 9.0 - 8.0).clamp(66.0, 100.0);
            for (i, k) in KNOBS.iter().enumerate() {
                let d = Desc { min: k.1, max: k.2, label: k.0.into(), names: vec![] };
                if let Some(v) = knob(ui, w, &d, 200 + i as u8, was.v[i], Some(k.3)) { self.slots.bench.fx.v[i] = v }
            }
            ui.vertical(|ui| {
                for (on, t, tip) in [(was.back, "Backwards", "The song from its end to its start"), (was.taj, "Taj Mahal dome", "ROOM becomes the Taj Mahal's marble dome. A slot is short: you get the start of its long echo")] {
                    let b = egui::Button::new(RichText::new(t).size(15.0).color(if on { Color32::BLACK } else { ink() })).min_size(vec2(130.0, 38.0)).corner_radius(9.0);
                    if ui.add(if on { b.fill(gold()) } else { b }).on_hover_text(tip).clicked() {
                        let f = &mut self.slots.bench.fx;
                        if t == "Backwards" { f.back = !on } else {
                            f.taj = !on;
                            if f.taj && f.v[crate::slotfx::ROOM] == 0 { f.v[crate::slotfx::ROOM] = 70 }
                        }
                    }
                }
            });
        });
        if self.slots.bench.fx != was { self.slots.bench.plain = false }
        ui.add_space(-4.0);
        if ring { ui.label(RichText::new("These recordings repeat while a key is held, so LENGTH does nothing here. Play holds the note for two seconds.").size(14.0).color(grey())); }
        ui.add_space(8.0);
    }

    /// Another sound for the slot: any of the app's, a bird, the pads or a file, made small enough; and how.
    fn bring_ui(&mut self, ui: &mut egui::Ui, busy: bool) {
        use crate::fit::Source;
        if self.slots.bench.orig.is_none() && !self.slots.bench.blank { return }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some(r) = &self.slots.bench.rec {
                let t = r.secs();
                let b = egui::Button::new(RichText::new("Stop").size(16.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(0xc8, 0x32, 0x32)).min_size(vec2(90.0, 32.0)).corner_radius(9.0);
                if ui.add(b).clicked() { self.slots.bench.rec_stop(); return }
                ui.add(egui::ProgressBar::new(t / crate::fit::LONGEST).desired_width(300.0).desired_height(12.0).fill(Color32::from_rgb(0xc8, 0x32, 0x32)));
                ui.label(RichText::new(if t == 0.0 { "Play the FM-1: recording starts with its first sound".to_string() } else { format!("{t:.1} of {:.1} seconds", crate::fit::LONGEST) }).size(15.0).color(ink()));
                ui.ctx().request_repaint_after(Duration::from_millis(50));
                return;
            }
            if ui.add_enabled(!busy && !self.slots.bench.bringing(), egui::Button::new(RichText::new("\u{23FA} Record the FM-1").size(16.0)).min_size(vec2(0.0, 32.0)).corner_radius(9.0))
                .on_hover_text("The tracks that play together become one sound for this slot (choose them above). Effects can go on top, then Save").clicked() { self.slots_stop(); self.slots.bench.rec_start() }
            let mut go = None;
            let big = |t: &str| egui::Button::new(RichText::new(t).size(15.0)).min_size(vec2(230.0, 26.0));
            ui.add_enabled_ui(!busy && !self.slots.bench.bringing(), |ui| {
                ui.menu_button(RichText::new("Put another sound here \u{23F7}").size(16.0).color(ink()), |ui| {
                    egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                        if ui.add(big("A file from this computer…")).clicked() { ui.close_menu(); go = Some(None) }
                        if ui.add(big("The Sampler's pads")).clicked() { ui.close_menu(); go = Some(Some(Source::Pads)) }
                        // (what nearly everyone wants first)
                        if crate::birds::dir().is_some_and(|d| d.join("01.wav").is_file()) && ui.add(big("Eight birds, a key each")).clicked() { ui.close_menu(); go = Some(Some(Source::Birds)) }
                        let sounds = crate::mellotron::installed();
                        for id in ["piano", "sitar"] {
                            if sounds.iter().any(|s| s == id) && ui.add(big(&crate::mellotron::label_of(id))).clicked() { ui.close_menu(); go = Some(Some(Source::Sound(id.into()))) }
                        }
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let rich = crate::rich::downloaded();
                        let mut gm = |ui: &mut egui::Ui, l: &str, p: std::ops::Range<usize>, go: &mut Option<Option<Source>>| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(l).size(14.0).color(grey()));
                            for i in p { if ui.add(big(crate::rich::GM[i])).clicked() { ui.close_menu(); *go = Some(Some(Source::Sound(format!("rich:{i}")))) } }
                        };
                        ui.add_space(6.0);
                        ui.label(RichText::new("Big Screen's sounds").size(14.0).color(grey()));
                        for id in sounds.into_iter().filter(|s| s != "piano" && s != "sitar") {
                            if ui.add(big(&crate::mellotron::label_of(&id))).clicked() { ui.close_menu(); go = Some(Some(Source::Sound(id))) }
                        }
                        if crate::birds::dir().is_some_and(|d| d.join("01.wav").is_file()) {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Birds").size(14.0).color(grey()));
                            for n in 1..=27u8 { if ui.add(big(&crate::fit::bird_name(n))).clicked() { ui.close_menu(); go = Some(Some(Source::Bird(n))) } }
                        }
                        if rich { gm(ui, "Guitars", 24..32, &mut go) }
                        if rich { gm(ui, "Rich: every instrument", 0..128, &mut go) }
                    });
                });
            });
            match go {
                Some(Some(s)) => self.slots.bench.bring(s),
                Some(None) => if let Some(p) = rfd::FileDialog::new().add_filter("Sound", &["wav", "mp3", "m4a", "aac", "aif", "aiff", "flac", "ogg"]).pick_file() { self.slots.bench.bring(Source::File(p)) },
                None => {}
            }
            let b = &mut self.slots.bench;
            if b.bringing() { ui.label(RichText::new("Making it fit").size(15.0).color(grey())); ui.ctx().request_repaint_after(Duration::from_millis(60)); }
            if b.other.is_some() && !b.blank && ui.add_enabled(!busy, egui::Button::new(RichText::new("The slot's own sound again").size(15.0)).min_size(vec2(0.0, 32.0)).corner_radius(9.0)).clicked() { b.put_away() }
            if let (Some(m), Some(w)) = (&b.made, &b.whole) {
                let (now, was) = (m.clone(), b.want);
                let mut want = was;
                let several = w.takes.len() > 1 && !w.kit;
                let mut chip = |ui: &mut egui::Ui, t: &str, on: bool| {
                    let c = egui::Button::new(RichText::new(t).size(14.0).color(if on { gold() } else { ink() })).min_size(vec2(0.0, 28.0)).corner_radius(9.0);
                    ui.add_enabled(!busy, if on { c.stroke(Stroke::new(1.5_f32, gold())) } else { c }).clicked()
                };
                if several {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Keys").size(14.0).color(grey()));
                    for k in [4, 6, 8, 12, 16] { if k <= w.takes.len() && chip(ui, &k.to_string(), now.keys == k) { want.keys = k } }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Quality").size(14.0).color(grey()));
                for (t, r) in [("Best", 22_050), ("Good", 16_000), ("Longest", 11_025)] { if chip(ui, t, now.rate == r) { want.rate = r } }
                if several {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Key held").size(14.0).color(grey()));
                    for (t, h) in [("Repeats", true), ("Plays once", false)] { if chip(ui, t, now.holds == h) { want.holds = Some(h) } }
                }
                if want != was { b.want = want; b.fit() }
            }
        });
        if let (Some(m), Some(w)) = (&self.slots.bench.made, &self.slots.bench.whole) {
            ui.label(RichText::new(format!("{}. {}", w.name, m.says)).size(15.0).color(ink()));
        }
        ui.add_space(4.0);
    }

    /// Making room for Wi-Fi: before and after, one turning into the other.
    fn chart_ui(&mut self, ui: &mut egui::Ui) {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let mut stop = false;
        let s = &mut self.slots;
        head(ui, "Making room for Wi-Fi: before and after",
            "Real sizes from two builds of SLOOP. GRAND PNO keeps two of its four recordings; the room it leaves is for Wi-Fi's code. Press a play button to hear each: SLOOP's own sound code, the same tune, played on this computer.");
        ui.horizontal(|ui| {
            for (t, v) in [("Before", 0.0), ("After", 1.0)] {
                let on = s.goal == v;
                let b = egui::Button::new(RichText::new(t).size(16.0).strong().color(if on { Color32::BLACK } else { ink() })).min_size(vec2(90.0, 34.0)).corner_radius(9.0);
                if ui.add(if on { b.fill(gold()) } else { b }).clicked() { s.goal = v; s.paused = true }
                // hear it: GRAND PNO as SLOOP's own sound code plays it, on this computer
                let mine = s.ab.as_ref().is_some_and(|a| a.0 == (v == 1.0));
                let (br, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                play_button(ui.painter(), br.center(), mine, true, resp.hovered());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} GRAND PNO {}", if mine { "Pause" } else { "Play" }, t.to_lowercase())));
                if resp.clicked() || s.press_ab == Some(v == 1.0) {
                    s.press_ab = None;
                    s.ab = None;                                    // (the other one stops first)
                    if !mine {
                        s.ab = crate::voice::clip(if v == 1.0 { AFTER } else { BEFORE }).map(|(st, d)| (v == 1.0, crate::slotfx::Quiet(st), Instant::now(), d));
                        s.goal = v;
                        s.paused = true;
                        stop = true;
                    }
                }
                resp.on_hover_text(if mine { "Pause" } else if v == 1.0 { "Hear GRAND PNO with two recordings (on this computer)" } else { "Hear GRAND PNO with its four recordings (on this computer)" });
                ui.add_space(14.0);
            }
            if ui.add(egui::Button::new(RichText::new(if s.paused { "Move by itself" } else { "Hold still" }).size(16.0)).min_size(vec2(130.0, 34.0)).corner_radius(9.0)).clicked() { s.paused = !s.paused; s.turned_at = None }
        });
        ui.add_space(10.0);
        let turned = *s.turned_at.get_or_insert_with(Instant::now);
        if !s.paused && turned.elapsed() > Duration::from_millis(4500) { s.goal = 1.0 - s.goal; s.turned_at = Some(Instant::now()) }
        let step = dt / 1.4;
        s.chart = if s.chart < s.goal { (s.chart + step).min(s.goal) } else { (s.chart - step).max(s.goal) };
        let k = s.chart * s.chart * (3.0 - 2.0 * s.chart);
        let mix = |a: u32, b: u32| a as f32 + (b as f32 - a as f32) * k;

        // 1. the firmware's room, as one bar
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 128.0), Sense::hover());
        let p = ui.painter();
        let (sounds, image) = (mix(SOUNDS.0, SOUNDS.1), mix(IMAGE.0, IMAGE.1));
        let free = ROOM as f32 - image;
        let bar = Rect::from_min_size(pos2(r.left(), r.top() + 26.0), vec2(r.width(), 46.0));
        let x = |b: f32| bar.left() + bar.width() * b / ROOM as f32;
        p.text(pos2(r.left(), r.top()), Align2::LEFT_TOP, format!("The firmware's room: {} bytes", num(ROOM)), font(15.0), grey());
        p.rect_filled(bar, 8.0, line());
        let part = |a: f32, b: f32, c: Color32, t: &str| {
            let q = Rect::from_min_max(pos2(x(a), bar.top()), pos2(x(b), bar.bottom()));
            p.rect_filled(q, 6.0, c);
            p.text(q.center(), Align2::CENTER_CENTER, t, font(15.0), Color32::WHITE);
        };
        let piano = mix(BUILT[0].bytes.0, BUILT[0].bytes.1);
        part(0.0, image - sounds, Color32::from_rgb(70, 78, 96), &format!("SLOOP's program  {}", num((image - sounds) as u32)));
        part(image - sounds, image - piano, Color32::from_rgb(36, 92, 170), &format!("Built-in sounds  {}", num((sounds - piano) as u32)));
        part(image - piano, image, red(), "");
        p.text(pos2(bar.right(), r.top()), Align2::RIGHT_TOP, format!("GRAND PNO  {}", num(piano as u32)), font(15.0), red_ink());
        p.rect_filled(Rect::from_min_max(pos2(x(image), bar.top()), bar.max), 6.0, green());
        p.text(pos2(bar.right(), bar.bottom() + 8.0), Align2::RIGHT_TOP, format!("Free  {}", num(free as u32)), font(17.0), green_ink());
        let need = free / WIFI as f32;
        p.text(pos2(bar.right(), bar.bottom() + 32.0), Align2::RIGHT_TOP,
            if need < 1.0 { format!("Wi-Fi needs about {}: it doesn't fit yet", num(WIFI)) } else { format!("Wi-Fi needs about {}: it should fit", num(WIFI)) },
            font(15.0), if need < 1.0 { red_ink() } else { green_ink() });
        ui.add_space(14.0);

        // 2. what it does to the sound: each key, how far it is from its recording
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 214.0), Sense::hover());
        let p = ui.painter();
        p.text(r.left_top(), Align2::LEFT_TOP, "What it does to GRAND PNO: how far each FM-1 key is from the recording it plays", font(15.0), grey());
        p.text(pos2(r.left(), r.top() + 20.0), Align2::LEFT_TOP, "A longer bar: that key's recording is stretched further, so it sounds a little less like a real piano. No bar: the note itself was recorded.", font(13.5), grey());
        let cols = [Color32::from_rgb(64, 132, 214), Color32::from_rgb(222, 146, 40), Color32::from_rgb(38, 158, 106), Color32::from_rgb(176, 92, 190)];
        let base = r.top() + 162.0;
        let cw = r.width() / 27.0;
        for i in 0..27 {
            let key = 53 + i;
            let ((a, za), (b, zb)) = (stretch(0, key), stretch(1, key));
            let n = a.abs() as f32 + (b.abs() - a.abs()) as f32 * k;
            let c = if k > 0.5 { cols[if zb == 0 { 1 } else { 3 }] } else { cols[za] };
            let q = Rect::from_min_max(pos2(r.left() + cw * i as f32 + 3.0, base - 2.0 - n * 12.0), pos2(r.left() + cw * (i + 1) as f32 - 3.0, base));
            p.rect_filled(q, 4.0, c);
            p.text(pos2(q.center().x, q.top() - 3.0), Align2::CENTER_BOTTOM, format!("{:.0}", n), font(12.5), ink());
            let name = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][(key % 12) as usize];
            let black = name.len() == 2;
            let kr = Rect::from_min_size(pos2(q.left(), base + 6.0), vec2(q.width(), 28.0));
            p.rect_filled(kr, 4.0, if black { Color32::from_rgb(30, 31, 36) } else { Color32::from_rgb(238, 236, 228) });
            p.rect_stroke(kr, 4.0, Stroke::new(1.0_f32, line()), StrokeKind::Inside);
            p.text(kr.center(), Align2::CENTER_CENTER, format!("{name}{}", key / 12 - 1), font(12.5), if black { Color32::WHITE } else { Color32::BLACK });
        }
        p.text(pos2(r.left(), r.bottom()), Align2::LEFT_BOTTOM, if k > 0.5 { "After: 2 recordings (G#3 and C5). The furthest key is 8 semitones away." } else { "Before: 4 recordings (C3, G#3, E4 and C5). The furthest key is 7 semitones away." }, font(14.0), ink());
        if stop { self.slots_stop() }
    }

    /// How the FM-1 works: the chip, a note's way to the ear, the memory, what runs when, and the API.
    fn works_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            self.slots_screen(ui, 250.0);
            ui.add_space(22.0);
            ui.vertical(|ui| {
                head(ui, "One chip does nearly everything",
                    "The FM-1's main chip is a JieLi AC79. It has two processor cores, 512 KB of working memory (RAM) and a Wi-Fi and Bluetooth radio, all inside it. So Wi-Fi needs no new part: only a program that drives the radio.");
                for (a, b) in [("Flash, 1 MB", "Keeps everything with the power off: the firmware, the sounds, your projects."),
                    ("RAM, 512 KB", "The workbench: notes playing, echoes, the picture. Empty at each start."),
                    ("Two cores", "Core 1 plays sound and runs the screen. Core 2 helps with the sound."),
                    ("Sound converter", "A separate chip: it turns numbers into the signal for the speaker and headphones.")] {
                    ui.horizontal(|ui| {
                        col(ui, 150.0, RichText::new(a).size(15.5).strong().color(amber()));
                        ui.add(egui::Label::new(RichText::new(b).size(15.0).color(ink())).wrap());
                    });
                }
            });
        });
        ui.add_space(20.0);

        head(ui, "A microcontroller, not a phone's chip", "Both have a processor. A microcontroller is a small computer all in one chip, running one program.");
        egui::Grid::new("mcu").num_columns(3).spacing(vec2(28.0, 10.0)).show(ui, |ui| {
            for (i, (what, fm1, phone)) in [
                ("", "The FM-1", "An Android phone"),
                ("Working memory", "512 KB, inside the chip", "Several GB: thousands of times more"),
                ("Storage", "1 MB", "Often 128 GB or more"),
                ("Operating system", "None: SLOOP runs alone", "Android, on top of Linux"),
                ("Programs", "One", "Many at once"),
                ("Starting", "Quick: one small program", "Slower: a whole system loads first"),
            ].into_iter().enumerate() {
                col(ui, 160.0, RichText::new(what).size(15.0).color(pick((138, 92, 0), (0xf2, 0xd0, 0x6c))));
                for t in [fm1, phone] {
                    let t = RichText::new(t).size(15.0).color(ink());
                    col(ui, 300.0, if i == 0 { t.strong() } else { t });
                }
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new("Why it matters: no other app can interrupt the sound, so it's good for music. But every byte counts, and that's why Wi-Fi is hard to fit. Its best-known relative is the ESP32, another small chip with Wi-Fi inside.").size(15.0).color(ink())).wrap());
        ui.add_space(18.0);

        head(ui, "From a key to your ear", "What happens when you press a key on a SAMPLE sound. The gold dot is the note on its way.");
        let steps = [("Key", "You press it"), ("Processor", "Sees it, picks\nthe slot"), ("Flash", "The recording is\nread from here"), ("Engine", "TUNE, CUT, DRV,\nATK, REL…"), ("Effects", "Chorus, delay,\nreverb in RAM"), ("Converter", "44,100 numbers\na second"), ("Speaker", "You hear it")];
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
        let p = ui.painter();
        let n = steps.len() as f32;
        let w = (r.width() - (n - 1.0) * 26.0) / n;
        let t = (ui.input(|i| i.time) / 5.0).fract() as f32 * n;
        for (i, (a, b)) in steps.iter().enumerate() {
            let q = Rect::from_min_size(pos2(r.left() + i as f32 * (w + 26.0), r.top() + 14.0), vec2(w, 84.0));
            let on = t as usize == i;
            p.rect_filled(q, 10.0, if on { hilite() } else { pick((246, 247, 250), (0x1f, 0x21, 0x27)) });
            p.rect_stroke(q, 10.0, Stroke::new(if on { 2.5 } else { 1.0_f32 }, if on { gold() } else { line() }), StrokeKind::Inside);
            p.text(pos2(q.center().x, q.top() + 10.0), Align2::CENTER_TOP, a, font(16.0), ink());
            p.text(pos2(q.center().x, q.top() + 36.0), Align2::CENTER_TOP, b, font(13.0), grey());
            if i + 1 < steps.len() { p.text(pos2(q.right() + 13.0, q.center().y), Align2::CENTER_CENTER, "›", font(26.0), grey()); }
        }
        p.circle_filled(pos2(r.left() + (t / n) * r.width(), r.top() + 6.0), 6.0, gold());
        ui.add_space(20.0);

        head(ui, "The flash, to scale", "The whole 1 MB, with SLOOP in it. Point at a part to see what it's for.");
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
        let p = ui.painter();
        let cols = [Color32::from_rgb(120, 126, 140), Color32::from_rgb(178, 44, 44), Color32::from_rgb(92, 98, 112), Color32::from_rgb(166, 104, 20), Color32::from_rgb(24, 128, 66), Color32::from_rgb(122, 74, 170), Color32::from_rgb(92, 98, 112), Color32::from_rgb(24, 128, 66), Color32::from_rgb(120, 126, 140)];
        let x = |a: u32| r.left() + r.width() * a as f32 / 0x100000 as f32;
        let at = resp.hover_pos().map(|q| ((q.x - r.left()) / r.width() * 0x100000 as f32) as u32);
        let mut shown = 1;
        for (i, z) in FLASH.iter().enumerate() {
            let q = Rect::from_min_max(pos2(x(z.0) + 1.0, r.top()), pos2(x(z.1) - 1.0, r.bottom()));
            let on = at.is_some_and(|a| a >= z.0 && a < z.1);
            if on { shown = i }
            p.rect_filled(q, 5.0, cols[i]);
            if on { p.rect_stroke(q, 5.0, Stroke::new(3.0_f32, gold()), StrokeKind::Inside); }
            if q.width() > 190.0 { p.text(q.center(), Align2::CENTER_CENTER, z.2, font(15.0), Color32::WHITE); }
        }
        ui.add_space(6.0);
        let z = &FLASH[shown];
        ui.horizontal(|ui| {
            ui.label(RichText::new(z.2).size(16.0).strong().color(ink()));
            ui.label(RichText::new(format!("{} KB · 0x{:05X} to 0x{:05X}", (z.1 - z.0) / 1024, z.0, z.1)).size(14.0).color(grey()));
        });
        ui.add(egui::Label::new(RichText::new(z.3).size(15.0).color(ink())).wrap());
        ui.add_space(20.0);

        head(ui, "Its operating system: there isn't one", "A computer has Windows or macOS under its programs. On the FM-1 the firmware is alone with the chip. It shares out the time itself, most urgent first:");
        for (a, b, c) in [("1", "The clock tick", "10,000 times a second: looks at the keys, buttons and knobs. It may interrupt everything."),
            ("2", "The sound", "Each time the converter needs more numbers. Late means a click or crackle, so it interrupts the main loop."),
            ("3", "The main loop", "Round and round in the time left: the screen, the menus, saving, messages from the computer. Wi-Fi would run here, so it must be quick."),
            ("+", "The second core", "Waits for a job from the sound, does its share, and waits again.")] {
            ui.horizontal(|ui| {
                ui.add_sized([26.0, 24.0], egui::Label::new(RichText::new(a).size(18.0).strong().color(amber())));
                col(ui, 150.0, RichText::new(b).size(15.5).strong().color(ink()));
                ui.add(egui::Label::new(RichText::new(c).size(15.0).color(ink())).wrap());
            });
        }
        ui.add_space(20.0);

        head(ui, "Wi-Fi: the problems we met, and what fixed them", "Found with Big Screen Classical Wi-Fi, December 2026. SLOOP's Wi-Fi must avoid every one of these.");
        for (t, why, fix) in [
            ("The Mac's AirDrop radio", "AirDrop and Handoff share the Mac's one Wi-Fi radio. They pull it to another channel for a moment, again and again, and notes sent just then are lost or stick.", "Big Screen warns you (AirDrop! under the green light) and offers Turn it off. It comes back when the Mac restarts."),
            ("Keys that stayed lit", "The FM-1 took about half of the app's \"are you there?\" messages as coming from the future, and switched its picture off. The last picture stayed, with a key lit.", "The app asks again after 0.04 seconds, and firmware 1.2 reads its clock right."),
            ("Keys that lit late", "The FM-1 kept the picture's changes in a queue and sent them up to half a second later.", "Firmware 1.2 sends each change at once."),
            ("A freeze every 3 seconds", "With the cable out, the FM-1 still tried to send its sound's name over USB, and waited for an answer that couldn't come.", "Firmware 1.2 checks that the cable is there first."),
            ("PLAY started the music", "Holding PLAY lets a computer in over Wi-Fi, but the press also played the piece.", "Firmware 1.2 plays on a quick press only."),
        ] {
            egui::Frame::new().fill(pick((246, 247, 250), (0x1f, 0x21, 0x27))).corner_radius(10.0).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t).size(16.5).strong().color(ink()));
                for (l, c, x) in [("Why", red_ink(), why), ("Fixed", green_ink(), fix)] {
                    ui.horizontal(|ui| {
                        col(ui, 54.0, RichText::new(l).size(14.5).strong().color(c));
                        ui.add(egui::Label::new(RichText::new(x).size(15.0).color(ink())).wrap());
                    });
                }
            });
            ui.add_space(6.0);
        }
        ui.add_space(14.0);

        head(ui, "Its API: how a computer talks to SLOOP", "Each command is a short MIDI message: F0 7D 46 4C, the command's number, what it needs, F7. These only ask: press one and see the FM-1's answer.");
        for (name, b, says) in [("INFO", vec![1u8], "Which firmware, and its sound engines"), ("SMP_INFO", vec![15], "Your four sample slots"), ("TRACK", vec![27], "The track picked, and each track's engine and level"),
            ("DESC", vec![5, 0, 0], "A knob's name and range (here LVL)"), ("GET", vec![2, 0, 0], "A knob's value (here LVL)")] {
            ui.horizontal(|ui| {
                if ui.add_enabled(self.link.is_some(), egui::Button::new(RichText::new(format!("Ask {name}")).size(15.0)).min_size(vec2(136.0, 30.0)).corner_radius(8.0)).clicked() {
                    let m = ask(&b);
                    *API.lock().unwrap() = Some((b[0], None));
                    self.slots.api_said = debug::hex(&m);
                    self.slots_send(&m);
                }
                col(ui, 200.0, RichText::new(debug::hex(&ask(&b))).monospace().size(13.0).color(grey()));
                ui.add(egui::Label::new(RichText::new(says).size(15.0).color(ink())).wrap());
            });
        }
        if !self.slots.api_said.is_empty() {
            let got = API.lock().unwrap().as_ref().and_then(|a| a.1.clone());
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Sent      {}", self.slots.api_said)).monospace().size(14.0).color(blue()));
            ui.add(egui::Label::new(RichText::new(format!("Answer    {}", got.as_ref().map_or("waiting…".into(), |m| debug::hex(m)))).monospace().size(14.0).color(green_ink())).wrap());
            if let Some(m) = got { ui.add(egui::Label::new(RichText::new(format!("Letters   {}", letters(&m))).monospace().size(14.0).color(ink())).wrap()); }
        }
    }
}

/// The API page's last question (its command) and the answer.
static API: Mutex<Option<(u8, Option<Vec<u8>>)>> = Mutex::new(None);

/// The API page's answer (from `heard`'s caller: every message).
pub fn answered(m: &[u8]) {
    if m.len() > 5 && m[..4] == [0xF0, 0x7D, b'F', b'L'] {
        if let 1 | 15 = m[4] { HELLO.lock().unwrap()[(m[4] == 15) as usize] = Some(m.to_vec()) }
        if let Some((c, a)) = API.lock().unwrap().as_mut() { if *c == m[4] && a.is_none() { *a = Some(m.to_vec()) } }
    }
}

fn letters(m: &[u8]) -> String { m.iter().map(|&b| if (32..127).contains(&b) { b as char } else { '·' }).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_firmware_gets_its_own_slot_page() {
        let f = |says, shrub, waited| fits(true, says, shrub, waited, "X");
        assert_eq!(fits(false, Some("FELUCCA SLOOP 2.8.5"), true, true, "X"), For::NoFm1);
        assert_eq!(f(Some("FELUCCA SLOOP 2.8.5"), false, false), For::Sloop);
        assert_eq!(f(Some("FELUCCA SLOOP 3.4.5"), true, true), For::Sloop);          // (what it says wins over its screen)
        assert_eq!(f(None, true, false), For::Shrub);
        assert_eq!(f(Some("FELUCCA v2.1.1"), false, true), For::Other("X".into()));   // (Felucca, Skiff: the same USB name as SLOOP)
        assert_eq!(f(Some("FELUCCA v2.1.1"), true, true), For::Other("X".into()));
        assert_eq!(f(None, false, false), For::Asking);
        assert_eq!(f(None, false, true), For::Other("X".into()));
    }


    #[test]
    fn who_plays_together() {
        // TRACK's answer: track 1 picked, four tracks (engine, preset, level, mute, armed), solo
        let v = |x: i32| [((x + 8192) & 127) as u8, ((x + 8192) >> 7) as u8];
        let mut b = vec![0, 4];
        for (e, l, m) in [(4, 100, 0), (4, 90, 1), (2, 80, 0), (0, 78, 1)] { b.extend([e, 7, v(l)[0], v(l)[1], m, 0]) }
        b.push(0);
        let mut h = Heard::default();
        take(&mut h, 27, &b).unwrap();
        assert_eq!(h.mix, [(100, false), (90, true), (80, false), (78, true)]);
        assert_eq!((h.engines_on.clone(), h.solo), (vec![4, 4, 2, 0], 0));
        // resting: only MUTE changes, the level goes back as it was
        assert_eq!(mute(3, 78, true), [0xF0, 0x7D, b'F', b'L', 28, 3, v(78)[0], v(78)[1], 1, 0xF7]);
    }
    #[test]
    fn the_builds_add_up() {
        assert_eq!(BUILT.iter().map(|b| b.bytes.0).sum::<u32>(), SOUNDS.0);
        assert_eq!(BUILT.iter().map(|b| b.bytes.1).sum::<u32>(), SOUNDS.1);
        assert!(ROOM - IMAGE.0 < WIFI && ROOM - IMAGE.1 < WIFI);  // two recordings fewer isn't enough yet
        assert!(FLASH.windows(2).all(|w| w[0].1 == w[1].0) && FLASH[0].0 == 0 && FLASH[8].1 == 0x100000);
    }

    #[test]
    fn the_furthest_keys_are_as_said() {
        let far = |a| (53..80).map(|k| stretch(a, k).0.abs()).max().unwrap();
        assert_eq!((far(0), far(1)), (7, 8));
    }

    #[test]
    fn a_slot_says_what_it_held_before() {
        let (e, p) = ((0u8, String::new(), 0u8), (7u8, "AIKGRAND".to_string(), 80u8));
        let (mut seen, mut before) = (vec![], Default::default());
        keep_before(&mut seen, &mut before, &[e.clone(), e.clone(), e.clone(), e.clone()]);
        assert_eq!(before, [None, None, None, None]);                 // nothing changed yet
        keep_before(&mut seen, &mut before, &[]);                     // (asked again)
        keep_before(&mut seen, &mut before, &[p.clone(), e.clone(), e.clone(), e.clone()]);
        assert_eq!(before, [Some(e.clone()), None, None, None]);
        assert_eq!((holds(&e), holds(&p)), ("empty".into(), "AIKGRAND, 7 recordings, 80 KB".into()));
    }
    #[test]
    fn sloops_answers_are_read() {
        // as the FM-1 sent them on 2026-12-26 (SLOOP 2.8.5)
        let mut h = Heard { track: Some(0), ..Default::default() };
        take(&mut h, 15, b"\x04P\x00\x00\x00\x08AIKGRAND\x00P\nTAJ MAHL\x00C\x01MY FLUTE\x00P").unwrap();
        assert_eq!(h.user, vec![(0, "".into(), 0), (8, "AIKGRAND".into(), 80), (10, "TAJ MAHL".into(), 67), (1, "MY FLUTE".into(), 80)]);
        take(&mut h, 5, b"\x00B\x08\x00@\x01@\x01@LOOP\x00\x00OFF\x00ON\x00").unwrap();
        assert_eq!(h.desc[&66], Desc { min: 0, max: 1, label: "LOOP".into(), names: vec!["OFF".into(), "ON".into()] });
        take(&mut h, 29, &[0, 4, 0, 0x7f, 0x40, 0x40, 0x40]).unwrap();
        assert_eq!((h.engine, h.vals.clone(), h.desc.is_empty()), (4, vec![127, 64], true));
        assert_eq!(set(0, 63, -5), vec![0xF0, 0x7D, 0x46, 0x4C, 31, 0, 63, 0x7B, 0x3F, 0xF7]);
    }
}
