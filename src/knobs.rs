//! Big Knobs and Key Lights, for players who can't see the FM-1's knobs and lights well (fingers cover the lit keys).
//!
//! Big Screen firmware made at aikellogg.com/#/make-big-screen understands, on top of the screen (screen.rs):
//! - Big Knobs, to the FM-1: `F0 7D 'F' 'S' 04 e n F7` turns encoder e (0 SELECT, 1 ALGORITHM, 2..5 KNOB 1..4,
//!   6 PRESETS) n clicks (7-bit signed: 1..63 clockwise, 127..65 = -1..-63), as if turned by hand;
//!   `F0 7D 'F' 'S' 06 lo hi F7` sets MASTER (0..1023) until its real knob moves;
//! - Remote panel, to the FM-1: `F0 7D 'F' 'S' 07 id down F7` presses (1) or lets go (0) button id (0..13) or key
//!   14 + k (F3 = 14), as a finger would (holds and combinations work); all let go when we stop asking;
//! - Key Lights, from the FM-1 while we ask for the screen: `F0 7D 'F' 'S' 05 k0 k1 k2 k3 b0 b1 [g0..g3 h0 h1] F7`, the
//!   lit keys (bit k = key k, F3 .. G5, 7 bits a byte) and buttons (bit i = button i, 0..13), then (from firmware that
//!   has them) the ones only glowing (dim, breathing, mid-level) the same way.
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use std::time::{Duration, Instant};

pub const NAMES: [&str; 8] = ["SELECT", "ALGORITHM", "KNOB 1", "KNOB 2", "KNOB 3", "KNOB 4", "PRESETS", "MASTER"];
/// The buttons by id (0..13), as the FM-1's panel prints them.
pub const BUTTONS: [&str; 14] = ["OCT-", "OCT+", "FX", "SEL", "ENV", "LFO", "EDIT", "GLO", "HOME", "SAVE", "ARP", "SEQ", "PLAY", "REC"];
/// What each knob does, shown on hover (translated; the printed names stay as they are). KNOB 1..4 change with the
/// page (and the firmware), so they're said in general.
pub const KNOB_TIPS: [&str; 8] = [
    "SELECT: turns the page or moves along the choices",
    "ALGORITHM: the FM algorithm (how the operators connect)",
    "KNOB 1: the first of four knobs; what it changes depends on the page shown",
    "KNOB 2: the second of four knobs; what it changes depends on the page shown",
    "KNOB 3: the third of four knobs; what it changes depends on the page shown",
    "KNOB 4: the fourth of four knobs; what it changes depends on the page shown",
    "PRESETS: pick a sound",
    "MASTER: master volume",
];
/// What each button does (by id, as BUTTONS), shown on hover.
pub const BUTTON_TIPS: [&str; 14] = [
    "OCT-: the keys an octave down",
    "OCT+: the keys an octave up",
    "FX: effects",
    "SEL: select or confirm, as the screen says",
    "ENV: the envelope (attack, decay, sustain, release)",
    "LFO: the LFO, for vibrato and tremolo",
    "EDIT: edit the sound",
    "GLO: global settings",
    "HOME: back to the main page",
    "SAVE: save your changes",
    "ARP: arpeggiator",
    "SEQ: step sequencer",
    "PLAY: start or stop",
    "REC: record",
];
/// The order the buttons are drawn in (left to right).
const BUTTON_ROW: [usize; 14] = [0, 1, 8, 6, 3, 4, 5, 2, 7, 10, 11, 9, 13, 12];
const MASTER: usize = 7;
/// PLAY's id, and its red glow while Volume Clamping is on.
const PLAY_ID: usize = 12;
const CLAMP_RED: Color32 = Color32::from_rgb(170, 25, 25);
/// Points of drag for one click of an encoder.
const DRAG_PER_CLICK: f32 = 12.0;

/// How many times faster an encoder turns in a quick drag (`speed`: points a second): a slow drag stays one click every
/// DRAG_PER_CLICK, to land on a value; a quick one gets up to GAIN_MAX times as many, to cross a long list in one go.
fn drag_gain(speed: f32) -> f32 {
    const SLOW: f32 = 250.0;
    const QUICK: f32 = 1800.0;
    const GAIN_MAX: f32 = 5.0;
    1.0 + ((speed.abs() - SLOW) / (QUICK - SLOW)).clamp(0.0, 1.0) * (GAIN_MAX - 1.0)
}

/// Turn encoder `e` by `clicks` (clamped to ±63).
pub fn turn(e: u8, clicks: i32) -> [u8; 8] {
    let n = clicks.clamp(-63, 63);
    [0xF0, 0x7D, b'F', b'S', 4, e & 7, (n & 127) as u8, 0xF7]
}

/// Press (`down`) or let go of button or key `id` (0..13 buttons, 14..40 keys).
pub fn press(id: u8, down: bool) -> [u8; 8] {
    crate::keys::octave_button(id, down); // (OCT-, OCT+: keyboards follow the FM-1's octave)
    [0xF0, 0x7D, b'F', b'S', 7, id.min(40), down as u8, 0xF7]
}

/// MASTER to `v` (0..1023).
pub fn master(v: u16) -> [u8; 8] {
    let v = v.min(1023);
    [0xF0, 0x7D, b'F', b'S', 6, (v & 127) as u8, (v >> 7) as u8, 0xF7]
}

/// The FM-1's lights: lit and glowing, keys (27 bits) and buttons (14 bits).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Lights {
    pub keys: u32,
    pub btns: u16,
    pub glow_keys: u32,
    pub glow_btns: u16,
}

/// The lights, if this is Key Lights (with or without the glows).
/// Version 1's (`'F' 'S' 05`) or the v2 panel's (`'B' 'S' 05`, the same bytes).
pub fn lights(m: &[u8]) -> Option<Lights> {
    if !(m.len() == 12 || m.len() == 18) || m[0] != 0xF0 || m[1] != 0x7D || !(m[2] == b'F' || m[2] == b'B') || m[3] != b'S'
        || m[4] != 5 || m[m.len() - 1] != 0xF7 {
        return None;
    }
    let k = |at: usize| ((m[at] as u32 & 127) | (m[at + 1] as u32 & 127) << 7 | (m[at + 2] as u32 & 127) << 14
        | (m[at + 3] as u32 & 127) << 21) & ((1 << 27) - 1);
    let b = |at: usize| ((m[at] as u16 & 127) | (m[at + 1] as u16 & 127) << 7) & 0x3FFF;
    let mut l = Lights { keys: k(5), btns: b(9), ..Default::default() };
    if m.len() == 18 {
        l.glow_keys = k(11);
        l.glow_btns = b(15);
    }
    Some(l)
}

/// The v2 panel's knob name and value: `F0 7D 'B' 'S' 08 <knob> <len> <label...> <len> <value...> F7` (ASCII, as
/// the FM-1 shows them: "LEVEL", "62").
pub fn knob_label(m: &[u8]) -> Option<(usize, String, String)> {
    if m.len() < 9 || m[..5] != [0xF0, 0x7D, b'B', b'S', 8] || m[m.len() - 1] != 0xF7 {
        return None;
    }
    let k = m[5] as usize;
    let text = |at: usize| -> Option<(String, usize)> {
        let n = *m.get(at)? as usize;
        let b = m.get(at + 1..at + 1 + n)?;
        Some((b.iter().map(|&c| if (32..127).contains(&c) { c as char } else { ' ' }).collect::<String>().trim().to_string(), at + 1 + n))
    };
    let (label, at) = text(6)?;
    let (value, at) = text(at)?;
    if k >= NAMES.len() || at != m.len() - 1 {
        return None;
    }
    Some((k, label.to_uppercase(), value.to_uppercase()))
}

/// The v2 panel: a real knob turned by hand, `F0 7D 'B' 'S' 09 <knob> <clicks> F7` (7-bit signed).
pub fn real_turn(m: &[u8]) -> Option<(usize, i32)> {
    if m.len() != 8 || m[..5] != [0xF0, 0x7D, b'B', b'S', 9] || m[7] != 0xF7 || m[5] as usize >= MASTER {
        return None;
    }
    let n = m[6] as i32 & 127;
    Some((m[5] as usize, if n >= 64 { n - 128 } else { n }))
}

/// The v2 panel: where the real MASTER knob is, `F0 7D 'B' 'S' 0A <value (14)> F7` (0..1023).
/// How far the real MASTER knob has to move (0..1023) before it takes over from the app again: SLOOP's own margin
/// (felucca.c, 24), so the app lets go when the FM-1 does.
pub const POT_MOVE: i32 = 24;

pub fn real_master(m: &[u8]) -> Option<u16> {
    if m.len() != 8 || m[..5] != [0xF0, 0x7D, b'B', b'S', 0x0A] || m[7] != 0xF7 {
        return None;
    }
    Some(((m[5] as u16 & 127) | (m[6] as u16 & 127) << 7).min(1023))
}

/// A panel message (`'F' 'S'` 04 / 06 / 07) for a firmware that speaks the v2 panel: the same bytes with `'B' 'S'`.
pub fn to_v2(m: &[u8]) -> Vec<u8> {
    let mut v = m.to_vec();
    if v.len() == 8 && v[..4] == [0xF0, 0x7D, b'F', b'S'] && matches!(v[4], 4 | 6 | 7) {
        v[2] = b'B';
    }
    v
}

/// What the knobs show, and drags not yet a whole click.
pub struct Knobs {
    left: [f32; 8],
    angle: [f32; 8],
    pub master: f32,
    master_sent: Option<(u16, Instant)>,
    /// Where the real MASTER knob is (the v2 panel reports it about three times a second).
    pot: Option<u16>,
    /// The app set MASTER: the FM-1 keeps that until its real knob moves (by more than POT_MOVE), so the knob's place
    /// is not followed till then. `held_at`: the real knob's place when it was set (None: not reported yet).
    hold: bool,
    held_at: Option<u16>,
    /// The knob a Contour Shuttle turns (shuttle.rs): ringed in yellow, so it's easy to see which.
    pub shuttle: Option<usize>,
    /// What each knob does now and its value, from a firmware that sends them (the v2 panel's 08).
    pub labels: [Option<(String, String)>; 8],
}

impl Default for Knobs {
    fn default() -> Self {
        Knobs { left: [0.0; 8], angle: [0.0; 8], master: 512.0, master_sent: None, pot: None, hold: false, held_at: None, shuttle: None, labels: Default::default() }
    }
}

impl Knobs {
    /// A real knob turned on the FM-1 (the v2 panel): drawn turned, nothing sent back.
    pub fn follow(&mut self, i: usize, clicks: i32) {
        if i < MASTER {
            self.angle[i] += clicks as f32 * 18f32.to_radians();
        }
    }
    /// The real MASTER knob moved (the v2 panel): drawn there, nothing sent back.
    pub fn follow_master(&mut self, v: u16) {
        self.pot = Some(v);
        if self.hold {
            match self.held_at {
                None => { self.held_at = Some(v); return; }
                Some(p) if (v as i32 - p as i32).abs() <= POT_MOVE => return,   // (the knob's wobble: still the app's)
                _ => { self.hold = false; self.held_at = None; }               // turned by hand: it takes over
            }
        }
        self.master = v as f32;
        self.angle[MASTER] = (self.master / 1023.0 - 0.5) * 270f32.to_radians();
        self.master_sent = Some((v, Instant::now()));
    }

    /// MASTER set from here (the big knob, the Shuttle, a slider, Mute FM-1): the real knob's place isn't followed
    /// until the real knob is turned.
    pub fn hold_master(&mut self) {
        self.hold = true;
        self.held_at = self.pot;
    }
    /// MASTER set from here to `v` (0..1023): drawn there and held (send `master(v)` to the FM-1).
    pub fn set_master(&mut self, v: u16) {
        self.master = v.min(1023) as f32;
        self.angle[MASTER] = (self.master / 1023.0 - 0.5) * 270f32.to_radians();
        self.master_sent = Some((v.min(1023), Instant::now()));
        self.hold_master();
    }

    /// `clicks` of knob `i` from elsewhere (the Shuttle): the message for the FM-1, and the knob drawn turned.
    pub fn nudge(&mut self, i: usize, clicks: i32) -> [u8; 8] {
        if i == MASTER {
            self.master = (self.master + clicks as f32 * 16.0).clamp(0.0, 1023.0);
            self.angle[i] = (self.master / 1023.0 - 0.5) * 270f32.to_radians();
            let v = self.master.round() as u16;
            self.master_sent = Some((v, Instant::now()));
            self.hold_master();
            master(v)
        } else {
            self.angle[i] += clicks as f32 * 18f32.to_radians();
            turn(i as u8, clicks)
        }
    }
    /// MASTER, 0..100 %, as last sent.
    pub fn master_percent(&self) -> u32 {
        (self.master / 1023.0 * 100.0).round() as u32
    }
}

/// The eight knobs in a row; `send` gets each message for the FM-1.
pub fn knobs_ui(ui: &mut egui::Ui, k: &mut Knobs, send: &mut dyn FnMut(&[u8])) {
    let area = ui.available_rect_before_wrap();
    let n = NAMES.len() as f32;
    let cell = (area.width() / n).min(area.height());
    let r = (cell * 0.36).max(14.0);
    let x0 = area.center().x - cell * n / 2.0;
    for i in 0..NAMES.len() {
        let c = Pos2::new(x0 + cell * (i as f32 + 0.5), area.top() + r + 6.0);
        knob(ui, k, i, c, r, cell, send);
    }
    let extra = if k.labels.iter().any(|l| l.is_some()) { 22.0 } else { 0.0 };
    ui.advance_cursor_after_rect(Rect::from_min_size(area.min, vec2(area.width(), (r * 2.0 + 34.0 + extra).min(area.height()))));
}

/// Knobs placed where the real FM-1 has them (beside its screen): each (knob, centre), all of radius `r`.
pub fn knobs_at(ui: &mut egui::Ui, k: &mut Knobs, at: &[(usize, Pos2)], r: f32, send: &mut dyn FnMut(&[u8])) {
    for &(i, c) in at {
        knob(ui, k, i, c, r, r * 2.6, send);
    }
}

/// Knob `i` turned by a drag on `resp`, or the wheel over it.
fn turned_by(ui: &egui::Ui, k: &mut Knobs, i: usize, resp: &egui::Response, send: &mut dyn FnMut(&[u8])) {
    let mut d = resp.drag_delta().x - resp.drag_delta().y;
    if i != MASTER && d != 0.0 {                    // (MASTER, the loudness, never jumps)
        let v = ui.input(|inp| inp.pointer.velocity());
        d *= drag_gain(v.x - v.y);
    }
    if resp.hovered() {
        // as it comes: egui's smooth_scroll_delta spreads a wheel's step over a tenth of a second
        d += ui.input(|inp| inp.raw_scroll_delta.y) * 0.5;
    }
    if i == MASTER {
        if d != 0.0 {
            k.master = (k.master + d * 2.5).clamp(0.0, 1023.0);
            crate::announce::turned(i, if d > 0.0 { 1 } else { -1 });
        }
        let v = k.master.round() as u16;
        let due = k.master_sent.is_none_or(|(sent, at)| sent != v && at.elapsed() >= Duration::from_millis(30));
        if due && (d != 0.0 || k.master_sent.is_some_and(|(s, _)| s != v)) {
            send(&master(v));
            k.master_sent = Some((v, Instant::now()));
            k.hold_master();
        }
        k.angle[i] = (k.master / 1023.0 - 0.5) * 270f32.to_radians();
    } else if d != 0.0 {
        k.left[i] += d;
        let clicks = (k.left[i] / DRAG_PER_CLICK).trunc() as i32;
        if clicks != 0 {
            k.left[i] -= clicks as f32 * DRAG_PER_CLICK;
            send(&turn(i as u8, clicks));
            k.angle[i] += clicks as f32 * 18f32.to_radians();
            crate::announce::turned(i, clicks);
        }
    }
}

/// SHRUB draws KNOB 1 to 4 big along the foot of its pages: their centres (240 x 240), 60 apart from here.
const DRAWN: (usize, usize) = (30, 180);

/// Which of KNOB 1..4 SHRUB draws on this picture (GLOBAL and SEQ have none, SCALE three): a light cap in a dark ring.
/// The same measures on every page of SHRUB (2026-12-30), the dimmed MACRO knobs too.
pub fn drawn_knobs(px: &[u16]) -> [bool; 4] {
    std::array::from_fn(|n| {
        let (cx, cy) = ((DRAWN.0 + 60 * n) as i32, DRAWN.1 as i32);
        let (mut cap, mut ring) = (vec![], vec![]);
        for y in cy - 17..=cy + 8 {
            for x in cx - 17..=cx + 17 {
                let d2 = (x - cx).pow(2) + (y - cy).pow(2);
                let to = if d2 < 81 { &mut cap } else if (256..289).contains(&d2) { &mut ring } else { continue };
                let [r, g, b] = crate::screen::rgb(px[y as usize * crate::screen::SIZE + x as usize]);
                to.push(r.max(g).max(b));
            }
        }
        cap.sort_unstable();
        ring.sort_unstable();
        let (cap, ring) = (cap[cap.len() / 2], ring[ring.len() / 2]);
        cap >= 52 && (30..=48).contains(&ring) && cap >= ring + 12
    })
}

/// The knobs drawn on the FM-1's picture (at `r` in the window) turn as KNOB 1 to 4: drag them, or the wheel over them.
/// Each takes its whole quarter of the foot, its name and value too: easy to hit.
pub fn drawn_knobs_at(ui: &mut egui::Ui, k: &mut Knobs, px: &[u16], r: Rect, send: &mut dyn FnMut(&[u8])) {
    let drawn = drawn_knobs(px);
    let u = r.width() / 240.0;
    for (n, drawn) in drawn.into_iter().enumerate() {
        let id = ui.id().with(("drawn knob", n));
        if !drawn && !ui.ctx().is_being_dragged(id) {   // (a drag goes on while the picture is redrawn)
            continue;
        }
        let hit = Rect::from_min_size(r.min + vec2(60.0 * n as f32, 154.0) * u, vec2(60.0, 84.0) * u);
        let resp = ui.interact(hit, id, Sense::drag());
        turned_by(ui, k, 2 + n, &resp, send);
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
}

/// One knob, centre `c`, radius `r`, its drag room `cell` wide.
fn knob(ui: &mut egui::Ui, k: &mut Knobs, i: usize, c: Pos2, r: f32, cell: f32, send: &mut dyn FnMut(&[u8])) {
    {
        let hit = Rect::from_center_size(c, vec2(cell, cell));
        let resp = ui.interact(hit, ui.id().with(("knob", i)), Sense::drag());
        turned_by(ui, k, i, &resp, send);
        let resp = resp.on_hover_text(format!("{}\n\n{}", crate::i18n::tr(KNOB_TIPS[i]), if i == MASTER {
            crate::i18n::tr("Drag up or right (or scroll) to turn MASTER up. The FM-1's own MASTER knob takes over when you move it.")
        } else {
            crate::i18n::tr("Drag up or right (or scroll) to turn it clockwise, down or left the other way: one click every few points, as the real knob.")
        }));
        let p = ui.painter();
        let lit = resp.hovered() || resp.dragged();
        // as SHRUB draws its knobs: a black rim, a dark track round 270 degrees with an orange arc up to where the knob
        // points, a dark face lit from the top, and a white pointer line (same size as before)
        let sweep = 135f32.to_radians();
        // where it points, folded into SHRUB's 270-degree sweep (the FM-1's encoders turn without end)
        let span = 2.0 * sweep;
        let at = (k.angle[i] + sweep).rem_euclid(span) - sweep;
        let at = if i == MASTER { k.angle[i].clamp(-sweep, sweep) } else { at };
        p.circle_filled(c, r, Color32::from_rgb(0x0b, 0x0c, 0x0e));
        let arc = |from: f32, to: f32, rad: f32| -> Vec<Pos2> {
            let n = (((to - from).abs() / 0.06).ceil() as usize).max(2);
            (0..=n).map(|j| {
                let a = from + (to - from) * j as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                c + vec2(a.cos(), a.sin()) * rad
            }).collect()
        };
        // as SHRUB's B POS knob (the user's picture): a thick black ring with a small dot at each end of the sweep,
        // the orange arc in the ring only up to where it points, and a flat slate face
        let (ring, tw) = (r * 0.80, (r * 0.13).max(2.0));
        // the dark track in the black ring (lighter than the ring), and the orange arc on it up to where it points
        p.add(egui::Shape::line(arc(-sweep, sweep, ring), Stroke::new(tw, Color32::from_rgb(0x22, 0x25, 0x2a))));
        for e in [-sweep, sweep] {
            let a = e - std::f32::consts::FRAC_PI_2;
            p.circle_filled(c + vec2(a.cos(), a.sin()) * (r * 0.97), (r * 0.06).max(1.5), Color32::from_rgb(0x5a, 0x62, 0x6c));
        }
        let orange = if lit { Color32::from_rgb(0xff, 0xe8, 0x9a) } else { Color32::from_rgb(0xf5, 0xd7, 0x6e) };   // (the gold of the corner icons beside them, the user's ask 2026-12-26; was SHRUB's orange)
        if at > -sweep + 0.01 {
            p.add(egui::Shape::line(arc(-sweep, at, ring), Stroke::new(tw, orange)));
        }
        // FLAT top, one plain slate colour, with a distinct light line round its edge (as SHRUB's)
        let face = r * 0.64;
        p.circle_filled(c, face, if lit { Color32::from_rgb(80, 89, 100) } else { Color32::from_rgb(68, 76, 87) });
        p.circle_stroke(c, face - 0.75, Stroke::new(1.5_f32.max(r * 0.035), Color32::from_rgb(0x82, 0x93, 0xa4)));
        crate::announce::spot(100 + i as u16, c);
        if crate::announce::gold(100 + i as u16) {   // just turned (Speak on): gold, as the voice says it
            p.circle_stroke(c, r + 5.0, Stroke::new(4.0_f32, Color32::from_rgb(0xf5, 0xb8, 0x3d)));
        }
        if k.shuttle == Some(i) {
            p.circle_stroke(c, r + 5.0, Stroke::new(3.0_f32, Color32::from_rgb(0xf5, 0xd7, 0x6e)));
        }
        let a = at - std::f32::consts::FRAC_PI_2;
        let (u, w) = (vec2(a.cos(), a.sin()), (r * 0.12).max(2.0));
        let (from, to) = (c + u * face * 0.20, c + u * face * 0.80);
        p.line_segment([from, to], Stroke::new(w, Color32::WHITE));
        p.circle_filled(from, w / 2.0, Color32::WHITE);
        p.circle_filled(to, w / 2.0, Color32::WHITE);
        let fs = (r * 0.32).clamp(11.0, 18.0);
        p.text(Pos2::new(c.x, c.y + r + 6.0), Align2::CENTER_TOP, NAMES[i], FontId::proportional(fs), Color32::from_rgb(0xc9, 0xce, 0xd9));
        if let Some((name, v)) = &k.labels[i] {     // what it does now (from the firmware): big and yellow, under it
            p.text(Pos2::new(c.x, c.y + r + 8.0 + fs), Align2::CENTER_TOP, format!("{name} {v}"), FontId::proportional(fs),
                Color32::from_rgb(0xf5, 0xb8, 0x3d));
        }
    }
}

/// The 27 keys (bit k = key k, F3 .. G5) the notes being played fall on: notes outside the FM-1's keys folded in by
/// octaves, so every note shows where its name is.
pub fn played_keys(notes: &[u8]) -> u32 {
    let mut m = 0;
    for &n in notes {
        let mut n = n as i32;
        while n < 53 {
            n += 12;
        }
        while n > 79 {
            n -= 12;
        }
        m |= 1 << (n - 53);
    }
    m
}

/// The FM-1's buttons and its 27 keys (F3 .. G5), big: lit (amber) as they are on the FM-1, and blue while a note on
/// them is being played (the FM-1's own keys, or a keyboard through Keys). `seen`: Key Lights have come.
/// `held`: the buttons and keys the pointer holds down now (bit id); `press` gets each change (id, down), so a click
/// or a hold on the strip presses the real one.
/// B3 ORGAN's switches on its own screen (240 x 240; rows 18 apart from y 142, as its band_ctrl draws them): the
/// FM-1 button that switches each (B3's rules), so a click on "PERC ON" on the big screen does what ENV does.
pub fn b3_hotspot(x: f32, y: f32) -> Option<u8> {
    if !(142.0..196.0).contains(&y) || !(0.0..240.0).contains(&x) {
        return None;
    }
    match ((y - 142.0) / 18.0) as u32 {
        0 => (61.0..113.0).contains(&x).then_some(2), // UP ON / OFF: vibrato (FX)
        1 => Some(if x < 69.0 { 4 } else if x < 96.0 { 10 } else if x < 137.0 { 11 } else if x < 176.0 { 12 } else { return None }), // PERC: ENV, 3RD: ARP, FAST: SEQ, SOFT: PLAY
        2 => Some(if x < 72.0 { 5 } else if x < 120.0 { 3 } else if x < 212.0 { 13 } else { return None }), // LES: LFO, OD: SEL, KEYS: REC
        _ => None,
    }
}

/// A quick click: held down for TAP (the button, or the app, was too quick for a frame to see it down)
pub const TAP: std::time::Duration = std::time::Duration::from_millis(250);
static TAPS: std::sync::Mutex<Vec<(u8, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

/// Which of the strip to draw: all of it (the buttons in a row over the keys), the keys alone (the buttons beside the
/// screen), or the buttons alone, as on the real FM-1: OCT- OCT+ in `oct`, the other twelve in two rows in `grid`.
#[derive(Clone, Copy)]
pub enum Part {
    All,
    Keys,
    Buttons(Rect, Rect),
}
/// The real FM-1's buttons right of its screen: two rows of six.
const GRID: [[usize; 6]; 2] = [[2, 3, 4, 5, 6, 7], [8, 9, 10, 11, 12, 13]];

#[allow(clippy::too_many_arguments)]
pub fn lights_part(ui: &mut egui::Ui, l: Lights, played: u32, seen: bool, clamped: bool, held: &mut u64, press: &mut dyn FnMut(u8, bool), part: Part) {
    // the ids this part owns (0..14 buttons, 14..41 keys): the other part's presses are left alone
    let mine: u64 = match part { Part::All => (1 << 41) - 1, Part::Keys => ((1u64 << 41) - 1) & !((1 << 14) - 1), Part::Buttons(..) => (1 << 14) - 1 };
    let mut now_held = 0u64;
    let now = std::time::Instant::now();
    let mut taps = TAPS.lock().unwrap();
    taps.retain(|&(_, until)| until > now);
    for &(id, _) in taps.iter() {
        now_held |= 1 << id;
    }
    // down while the pointer holds it, or for TAP after a click whose press and release fell in one frame
    let mut hit = |r: egui::Response, id: u8, now_held: &mut u64| {
        if r.is_pointer_button_down_on() {
            *now_held |= 1 << id;
        } else if r.clicked() && *held >> id & 1 == 0 && *now_held >> id & 1 == 0 {
            *now_held |= 1 << id;
            taps.push((id, now + TAP));
        }
    };
    let (keys, btns) = (l.keys, l.btns);
    let mut area = ui.available_rect_before_wrap();
    if matches!(part, Part::Keys) {
        // the keys in their own rounded bed, as on the real FM-1 (the user's ask 2026-12-23)
        ui.painter().rect_filled(area, 14.0, Color32::from_rgb(0x2a, 0x2b, 0x30));
        ui.painter().rect_stroke(area, 14.0, Stroke::new(1.5_f32, Color32::from_rgb(0x44, 0x46, 0x4d)), egui::StrokeKind::Inside);
        area = area.shrink2(vec2(14.0, 10.0));
    }
    let p = ui.painter();
    let glow = Color32::from_rgb(255, 214, 120);
    let soft_white = Color32::from_rgb(245, 222, 170); // a white key glowing (dim)
    let soft_black = Color32::from_rgb(120, 85, 30); // a black key glowing
    let soft_btn = Color32::from_rgb(105, 85, 45);
    // the buttons: in one row over the keys, or where the real FM-1 has them
    let bh = match part { Part::All => (area.height() * 0.22).clamp(18.0, 40.0), Part::Keys => -6.0, Part::Buttons(_, g) => (g.height() / 2.0).min(56.0) };
    let bw = area.width() / BUTTON_ROW.len() as f32;
    let spots: Vec<(usize, Rect)> = match part {
        Part::All => BUTTON_ROW.iter().enumerate().map(|(j, &id)| (id, Rect::from_min_size(Pos2::new(area.left() + bw * j as f32, area.top()), vec2(bw, bh)))).collect(),
        Part::Keys => Vec::new(),
        Part::Buttons(oct, g) => {
            // in rounded boxes, as on the real FM-1 (the user's ask): the twelve, and OCT- OCT+ on their own
            for b in [g, oct] {
                p.rect_filled(b.expand(8.0), 12.0, Color32::from_rgb(0x1c, 0x1d, 0x21));
                p.rect_stroke(b.expand(8.0), 12.0, Stroke::new(1.5_f32, Color32::from_rgb(0x44, 0x46, 0x4d)), egui::StrokeKind::Inside);
            }
            let mut v = vec![(0, Rect::from_min_max(oct.min, Pos2::new(oct.center().x, oct.max.y))), (1, Rect::from_min_max(Pos2::new(oct.center().x, oct.min.y), oct.max))];
            let (cw, ch) = (g.width() / 6.0, g.height() / 2.0);
            for (row, ids) in GRID.iter().enumerate() {
                for (c, &id) in ids.iter().enumerate() {
                    v.push((id, Rect::from_min_size(Pos2::new(g.left() + cw * c as f32, g.top() + ch * row as f32), vec2(cw, ch))));
                }
            }
            v
        }
    };
    for (id, r) in spots {
        let r = if matches!(part, Part::Buttons(..)) { r.shrink2(vec2(5.0, 6.0)) } else { r.shrink(3.0) };   // (breathing room between them)   // (beside the screen: more room between)
        let bh = r.height() + 6.0;
        hit(ui.interact(r, ui.id().with(("btn", id)), Sense::click_and_drag()).on_hover_text(crate::i18n::tr(BUTTON_TIPS[id])),
            id as u8, &mut now_held);
        crate::announce::spot(id as u16, r.center());
        let on = btns >> id & 1 == 1 || now_held >> id & 1 == 1 || crate::announce::gold(id as u16);
        let dim = l.glow_btns >> id & 1 == 1;
        // Volume Clamping on: the FM-1's PLAY glows with its red LED (volclamp.rs); here too
        let red = clamped && id == PLAY_ID && !on;
        // flat, as SHRUB's editor draws its buttons (shrub.audio): 2 px corners, no outline, a slate fill with grey-blue
        // letters; on = near black with yellow letters
        let shrub_yellow = Color32::from_rgb(252, 222, 103);
        let fill = if red { CLAMP_RED } else if on { Color32::from_rgb(15, 20, 23) } else if dim { Color32::from_rgb(30, 34, 36) } else { Color32::from_rgb(42, 51, 58) };
        p.rect_filled(r, 2.0, fill);
        p.text(r.center(), Align2::CENTER_CENTER, BUTTONS[id], FontId::proportional((bh * 0.42).clamp(10.0, 17.0).min((r.width() * 0.3).max(12.5))),
            if red { Color32::WHITE } else if on { shrub_yellow } else if dim { Color32::from_rgb(190, 165, 80) } else { Color32::from_rgb(143, 155, 166) });
    }
    if matches!(part, Part::Buttons(..)) {
        finish(ui, held, now_held, mine, press, taps.is_empty());
        return;
    }
    // the keys: 16 white (F G A B C D E F G A B C D E F G), 11 black
    let top = area.top() + bh + 6.0;
    let kh = (area.bottom() - top).max(30.0);
    let ww = area.width() / 16.0;
    let mut white = Vec::new();
    let mut black = Vec::new();
    let (mut w, note) = (0usize, 5u32); // F3: 5 semitones above C
    for k in 0..27u32 {
        let pc = (note + k) % 12;
        if matches!(pc, 1 | 3 | 6 | 8 | 10) {
            black.push((k, w));
        } else {
            white.push((k, w));
            w += 1;
        }
    }
    // black keys first, so a press on one isn't also the white key under it
    let black_rect = |i: usize| Rect::from_min_size(Pos2::new(area.left() + ww * i as f32 - ww * 0.32, top), vec2(ww * 0.64, kh * 0.6));
    let pointer = ui.input(|inp| inp.pointer.interact_pos());
    let on_black = pointer.is_some_and(|pt| black.iter().any(|&(_, i)| black_rect(i).contains(pt)));
    for &(k, i) in &black {
        hit(ui.interact(black_rect(i), ui.id().with(("key", k)), Sense::click_and_drag()), 14 + k as u8, &mut now_held);
    }
    for &(k, i) in &white {
        let r = Rect::from_min_size(Pos2::new(area.left() + ww * i as f32, top), vec2(ww, kh)).shrink2(vec2(1.5, 0.0));
        if !on_black {
            hit(ui.interact(r, ui.id().with(("key", k)), Sense::click_and_drag()), 14 + k as u8, &mut now_held);
        }
        let p = ui.painter();
        let on = keys >> k & 1 == 1 || now_held >> (14 + k) & 1 == 1;
        let play = played >> k & 1 == 1;
        let dim = l.glow_keys >> k & 1 == 1;
        p.rect_filled(r, 4.0, if on { glow } else if play { Color32::from_rgb(110, 175, 255) } else if dim { soft_white } else { Color32::from_gray(200) });
        if on && play {
            p.rect_stroke(r.shrink(2.0), 4.0, Stroke::new(4.0_f32, Color32::from_rgb(40, 110, 230)), egui::StrokeKind::Inside);
        }
    }
    let p = ui.painter();
    for &(k, i) in &black {
        let r = black_rect(i);
        let on = keys >> k & 1 == 1 || now_held >> (14 + k) & 1 == 1;
        let play = played >> k & 1 == 1;
        let dim = l.glow_keys >> k & 1 == 1;
        p.rect_filled(r, 3.0, if on { Color32::from_rgb(255, 170, 40) } else if play { Color32::from_rgb(60, 130, 240) } else if dim { soft_black } else { Color32::from_gray(25) });
        if on && play {
            p.rect_stroke(r.shrink(1.5), 3.0, Stroke::new(3.0_f32, Color32::from_rgb(40, 110, 230)), egui::StrokeKind::Inside);
        }
    }
    let _ = seen; // (an FM-1 without lights: the app says so in the strip's place, main.rs stale)
    let no_taps = taps.is_empty();
    drop(taps);
    finish(ui, held, now_held, mine, press, no_taps);
    ui.advance_cursor_after_rect(Rect::from_min_max(area.min, Pos2::new(area.right(), top + kh)));
}

/// The presses and lets-go since last frame, of the ids this part owns (`mine`).
fn finish(ui: &egui::Ui, held: &mut u64, now_held: u64, mine: u64, press: &mut dyn FnMut(u8, bool), no_taps: bool) {
    let now_held = now_held & mine;
    for id in 0..41u8 {
        if mine >> id & 1 == 0 {
            continue;
        }
        let (was, is) = (*held >> id & 1 == 1, now_held >> id & 1 == 1);
        if was != is {
            press(id, is);
            if is && id < 14 {
                crate::announce::pressed(id);
            }
        }
    }
    *held = (*held & !mine) | now_held;
    if !no_taps {
        ui.ctx().request_repaint_after(TAP); // (to let a tap go)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns() {
        assert_eq!(turn(2, 1), [0xF0, 0x7D, b'F', b'S', 4, 2, 1, 0xF7]);
        assert_eq!(turn(6, -1), [0xF0, 0x7D, b'F', b'S', 4, 6, 127, 0xF7]);
        assert_eq!(turn(0, -200)[6], 65);
        assert_eq!(master(1023), [0xF0, 0x7D, b'F', b'S', 6, 127, 7, 0xF7]);
    }

    /// Clicks sent, and the milliseconds from the first movement to the first and the last of them.
    fn clicks_of(events: &[(f64, Vec<egui::Event>)]) -> (i32, f64, f64) {
        let (ctx, mut k, mut got) = (egui::Context::default(), Knobs::default(), Vec::new());
        for (t, ev) in events {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 800.0))), time: Some(*t), events: ev.clone(), ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    knobs_at(ui, &mut k, &[(2, Pos2::new(400.0, 400.0))], 40.0, &mut |m| {
                        let n = m[6] as i32;
                        got.push((*t, if n > 63 { n - 128 } else { n }));
                    });
                });
            });
        }
        let ms = |x: Option<&(f64, i32)>| x.map_or(-1.0, |g| (g.0 - 1.0) * 1000.0);
        (got.iter().map(|g| g.1).sum(), ms(got.first()), ms(got.last()))
    }

    fn drag(points: f32, secs: f64) -> i32 {
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let p0 = Pos2::new(400.0, 400.0);
        let mut ev = vec![(0.0, vec![egui::Event::PointerMoved(p0)]), (0.5, vec![]), (0.98, vec![press(p0, true)])];
        let n = (secs * 60.0).round() as i32;
        for j in 1..=n {
            ev.push((1.0 + (j - 1) as f64 / 60.0, vec![egui::Event::PointerMoved(p0 + vec2(points * j as f32 / n as f32, 0.0))]));
        }
        clicks_of(&ev).0
    }

    #[test]
    fn quick_drags_turn_further() {
        let (slow, quick, back) = (drag(240.0, 2.0), drag(240.0, 0.15), drag(-240.0, 0.15));
        println!("240 points: slow (2 s) {slow} clicks, quick (0.15 s) {quick}, quick back {back}");
        assert!((18..=20).contains(&slow), "a slow drag is as before: {slow}");
        assert!(quick >= 45, "{quick}");
        assert_eq!(quick, -back);
    }

    #[test]
    fn a_wheel_turns_at_once() {
        let p0 = Pos2::new(400.0, 400.0);
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 48.0), modifiers: Default::default() };
        let mut ev = vec![(0.0, vec![egui::Event::PointerMoved(p0)]), (0.5, vec![]), (0.983, vec![]), (1.0, vec![wheel])];
        ev.extend((1..30).map(|j| (1.0 + j as f64 / 60.0, vec![])));
        let (n, first, last) = clicks_of(&ev);
        println!("wheel: {n} clicks, first after {first:.0} ms, last after {last:.0} ms");
        assert_eq!((n, first as i32, last as i32), (2, 0, 0));
    }

    /// A page of SHRUB's: its panel, with these of the four knobs drawn.
    fn page(which: [bool; 4]) -> Vec<u16> {
        let g = |v: u16| (v >> 3) << 11 | (v >> 2) << 5 | v >> 3;
        let mut px = vec![g(49); 240 * 240];
        for (n, _) in which.iter().enumerate().filter(|(_, w)| **w) {
            for y in 0..240i32 {
                for x in 0..240i32 {
                    let d = (((x - 30 - 60 * n as i32).pow(2) + (y - 180).pow(2)) as f32).sqrt();
                    if d < 23.0 {
                        px[(y * 240 + x) as usize] = g(if d < 13.0 { 90 } else if d < 19.0 { 41 } else { 16 });
                    }
                }
            }
        }
        px
    }

    #[test]
    fn finds_the_knobs_shrub_draws() {
        for w in [[true; 4], [false; 4], [true, true, true, false]] {
            assert_eq!(drawn_knobs(&page(w)), w);
        }
        assert_eq!(drawn_knobs(&vec![0; 240 * 240]), [false; 4]);
        assert_eq!(drawn_knobs(&vec![0xFFFF; 240 * 240]), [false; 4]);
    }

    /// Real pages, when a folder of them is given (FM1_PAGES: NAME.565, 240 x 240 little-endian).
    #[test]
    fn real_pages() {
        let Ok(dir) = std::env::var("FM1_PAGES") else { return };
        for f in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "565")) {
            let px: Vec<u16> = std::fs::read(f.path()).unwrap().chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            println!("{} {:?}", f.file_name().to_string_lossy(), drawn_knobs(&px).map(u8::from));
        }
    }

    /// A drag up on the drawn CUTOFF turns KNOB 1, on the drawn B POS KNOB 4; where no knob is drawn, nothing.
    #[test]
    fn a_drawn_knob_turns_its_knob() {
        let turned = |px: &[u16], x: f32| {
            let (ctx, mut k, mut out) = (egui::Context::default(), Knobs::default(), vec![]);
            let r = Rect::from_min_size(Pos2::new(100.0, 50.0), vec2(480.0, 480.0));
            let at = |dy: f32| r.min + vec2(x * 2.0, 360.0 - dy);
            let press = |pressed, dy| egui::Event::PointerButton { pos: at(dy), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut frames = vec![vec![], vec![egui::Event::PointerMoved(at(0.0))], vec![press(true, 0.0)]];
            frames.extend((1..=20).map(|n| vec![egui::Event::PointerMoved(at(n as f32 * 4.0))]));
            frames.push(vec![press(false, 80.0)]);
            for (n, events) in frames.into_iter().enumerate() {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), time: Some(n as f64 * 0.05), events, ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| drawn_knobs_at(ui, &mut k, px, r, &mut |m| out.push((m[5], m[6]))));
                });
            }
            out
        };
        let all = page([true; 4]);
        for (x, id) in [(30.0, 2), (90.0, 3), (150.0, 4), (210.0, 5)] {
            let out = turned(&all, x);
            assert!(!out.is_empty() && out.iter().all(|&(i, n)| i == id && n < 64), "{x}: {out:?}");
        }
        assert!(turned(&page([true, true, true, false]), 210.0).is_empty());
        assert!(turned(&page([false; 4]), 30.0).is_empty());
    }

    #[test]
    fn reads_lights() {
        let m = [0xF0, 0x7D, b'F', b'S', 5, 1, 0, 0, 0x20, 0x01, 0x40, 0xF7];
        assert_eq!(lights(&m), Some(Lights { keys: 1 | 1 << 26, btns: 1 | 1 << 13, ..Default::default() }));
        assert_eq!(lights(&m[..11]), None);
        let g = [0xF0, 0x7D, b'F', b'S', 5, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0xF7];
        let mut gb = g;
        gb[2] = b'B';
        assert_eq!(lights(&gb), lights(&g)); // the v2 panel's lights: the same bytes
        assert_eq!(lights(&g), Some(Lights { glow_keys: 2, glow_btns: 1 << 7, ..Default::default() }));
    }

    #[test]
    fn folds_played_notes() {
        assert_eq!(played_keys(&[53, 79]), 1 | 1 << 26);
        assert_eq!(played_keys(&[41, 91, 36]), 1 | 1 << 26 | 1 << 7); // F2 -> F3, G6 -> G5, C2 -> C4
    }

    #[test]
    fn v2_panel() {
        assert_eq!(to_v2(&turn(2, 1)), vec![0xF0, 0x7D, b'B', b'S', 4, 2, 1, 0xF7]);
        assert_eq!(to_v2(&press(14, true)), vec![0xF0, 0x7D, b'B', b'S', 7, 14, 1, 0xF7]);
        assert_eq!(to_v2(&master(1023)), vec![0xF0, 0x7D, b'B', b'S', 6, 127, 7, 0xF7]);
        let mut m = vec![0xF0, 0x7D, b'B', b'S', 8, 3, 5];
        m.extend_from_slice(b"LEVEL");
        m.push(2);
        m.extend_from_slice(b"62");
        m.push(0xF7);
        assert_eq!(knob_label(&m), Some((3, "LEVEL".into(), "62".into())));
        m[6] = 4;
        assert_eq!(knob_label(&m), None); // (a wrong length)
        assert_eq!(real_turn(&[0xF0, 0x7D, b'B', b'S', 9, 5, 125, 0xF7]), Some((5, -3)));
        assert_eq!(real_master(&[0xF0, 0x7D, b'B', b'S', 0x0A, 127, 7, 0xF7]), Some(1023));
        // set from the app, the real knob wobbling stays the app's; turned by hand, the knob takes over
        let mut k = Knobs::default();
        k.follow_master(787);
        k.set_master(0);
        k.follow_master(788);
        k.follow_master(787);
        assert_eq!(k.master, 0.0);
        k.follow_master(700);
        assert_eq!(k.master, 700.0);
    }
}
