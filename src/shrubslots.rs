//! The slot editor on SHRUB (Steve Duda's firmware, closed source, 128 sounds: 1 to 100 his, 101 to 128 free). SHRUB has
//! no sample slots and no published way in, so this works its own panel, as a player would: remote button presses and
//! knob clicks, and SHRUB's screen read after each one. Three jobs: the sound plays chords or single notes (VOICING,
//! KNOB 1), the sequence lane does (SEQ held, ENV), and the sound saved in a free slot (SAVE, SAVE).
//! Nothing is pressed blind: a page or a word not recognized stops the job, and the second SAVE is pressed only while the
//! screen says REPLACES INIT and a number from 101 to 128. The words were cut from SHRUB V2.78 (2026-12-28).

use crate::debugui::{amber, compact, ink, panel};
use crate::i18n::tr;
use crate::knobs;
use crate::screen::{rgb, SIZE};
use eframe::egui::{self, vec2, Color32, RichText};
use std::time::{Duration, Instant};

const SEL_ENV: u8 = 4;
const GLO: u8 = 7;
const HOME: u8 = 8;
const SAVE: u8 = 9;
const SEQ: u8 = 11;
/// Knobs, as knobs::NAMES.
const SELECT: u8 = 0;
const KNOB_1: u8 = 2;

/// A word on SHRUB's screen: x, y, width, height, and its lit pixels (any colour over 90), row by row, 4 to a hex digit.
struct T(usize, usize, usize, usize, &'static str);
const VOICING: T = T(8, 4, 56, 14, "0000000000000071cf8e7c7738f871dfcefe7739fc7bfdefef77bbde3bb8efc777bb8e3bb8efc077fb803bb8efc077fbbe3b38efc077fbbe1f38efc077fb8e1f38efc7777b8e1f1deeee777bdc0e1fcefe7739fc0e0f8e7c7738f800000000000000");
const SAVE_H: T = T(8, 4, 36, 14, "0000000003f0f38efe3f8f38efe7f9f3dee0739f1dce0781f9dce03e1b9dcfc1f3b9d8fc07b98f8e073bfcf8e07bbfcf8e03ff1cf0fe1f71c70fe000000000");
const SEQ_H: T = T(8, 4, 28, 16, "00000001f3f8f83fbf9fc73b81dc73b838e783838e3e3f38e1f3f38e07b838e73b838e7bb83dc3fbf9fc1f3f8f8000007000000700000000");
const SHORT_H: T = T(8, 4, 114, 16, "0000000000000000000000000000078fe1c00f18c1c3f3fc38637f8f03f3f9f807e631fcfeff3f98dfe7e0cec063019d8c6331860c6630c19c31b018c0636318cc7183198c30630c0c06301818c6331860c0630c1801c3e18c0387f18cfe183018c303803cf8630079fc633f060c0630c07803b018c0076318ccc183018c30070c6c063018d8c6333060c6630c18c33b018c0676318cc618319cc30670fcfe7f01f98c7f31860fe3f0c1f81e3f8f803c63070c6180e070303c000001c0000000000000000000000000006000000000000000000000000000000000000000000000000000");
const V_POLY: T = T(14, 224, 34, 13, "0000000007c7986301fbf61dc067cd836019e360f80678d81c01fe360700798d81c018636070061cd81c0183f7e7006079f9c0000000000");
const V_MONO: T = T(14, 224, 34, 13, "000000000c63cce783b9fb3bf0fee6efcc3fb1bbe30fec6ff8c3db1bfe30c6c6ff8c31b1b7e30c6e6dfcc319fb3bf0c63cce78000000000");
const INIT: T = T(110, 27, 124, 13, "000000000000000000000000000000000000000007cfdf30383cfde03677fc00000000007efdfb0387efdf03677fc000000000066c19b03ce6c338377660000000000066c19b03cc6c310377660000000000066c19b02cc0c1c037f66000000000007ef1fb06cc0f0e037f66000000000007cf1e306cc0f07037f66000000000006cc183066c6c33836f66000000000006cc18307e46c31836f660000000000066fd83ffe7efdf0367660000000000066fd83fc63cfde03676600000000000000000000000000000000");
const SAVED: T = T(14, 27, 40, 13, "000000000000000000000f0e31bf7c0f8e31bf7e19cf19b066188f1b30660e0b1b3066071b1b3c66039b1f3c6619d98e306618df8e30660fbf8e3f7e0f318e3f7c");
const L_MONO: T = T(100, 97, 32, 10, "00000000066799bc0ee7f9be07ecdde607ecfde605ecffe60c6cf7e6046cd7e60467d3be046793bc");
const L_POLY: T = T(176, 97, 32, 10, "00000000079e43300fdfc1b004f341e004f3c1e007f3c0c00fb3c0c0043340c0041f7cc0041e7cc0");
/// SEQ SHORTCUTS' first row, MUTE LANE; and POLY in the SEQ page's status row.
const FX_ROW: T = T(120, 49, 80, 13, "0c666fefc181c33bf0000eee6fefc181c33bf0000fee630c0181e3bb00000fee630c0181e3bb00000fee630c0183e3fb00000f6e630f018363fbc0000c6e630f018373fbc0000c6e630c0183737b00000c66630c0187f37b00000c67e30fc1fff33bf0000c63c30fc1fe3b3bf0000000000000000000000000000000000000000000");
const S_POLY: T = T(20, 27, 30, 13, "000000001f1e61807efd83419f360d0678d83c19e360707f8d81c1e636070618d81c1873607060fdf9c181e7e700000000");
/// The number after "SAVE TO", 101 to 128, the slots SHRUB leaves free (1 to 100 are its own sounds).
const NUMBERS: [&str; 28] = [
    "00000f3de1efbc0fb981f3303e6607ccc0f9981f3303ee606f8c0cf1800000",
    "00000f3cf1efbf0fbe61f3cc3e6187cc60f99c1f3303eec06fbf0cf7e00000",
    "00000f3df9efbf0fb8e1f3383e6707cc70f9861f3cc3ef986f9f0cf3c00000",
    "00000f3c61ef8c0fbb81f3603e6d87cfb0f9ff1f3fe3ee186f830cf0600000",
    "00000f3df9efbf0fbe01f3c03e7f07cff0f9a61f30c3efd86f9f0cf3c00000",
    "00000f3cf1ef9f0fbf61f3e03e7f07cff0f9f61f3ec3efd86f9f0cf3c00000",
    "00000f3df9efbf0fbe61f31c3e6307cc60f99c1f3303ee606f8c0cf3000000",
    "00000f3cf1ef9f0fbf61f3ec3e6f87cdf0f9f61f3cc3efd86f9f0cf3c00000",
    "00000f3cf1ef9f0fbe61f3cc3e7987cdf0f9be1f30c3efd86f9f0cf3c00000",
    "00000ff3c1fef80cfb819f3033e6067cc0cf9819f3033ee066f80ccf000000",
    "00000fff01ffe00ccc0199803330066600ccc0199803330066600ccc000000",
    "00000ff781fff80cf3019e60330c066300cce0199803360067f80cff000000",
    "00000fffc1fff80cc70199c03338066380cc3019e6033cc066f80cde000000",
    "00000ff301fe600cdc019b00336c067d80cff819ff0330c066180cc3000000",
    "00000fffc1fff80cf0019e0033f8067f80cd301986033ec066f80cde000000",
    "00000ff781fef80cfb019f0033f8067f80cfb019f6033ec066f80cde000000",
    "00000fffc1fff80cf30198e03318066300cce0199803330066600cd8000000",
    "00000ff781fef80cfb019f60337c066f80cfb019e6033ec066f80cde000000",
    "00000ff781fef80cf3019e6033cc066f80cdf01986033ec066f80cde000000",
    "00000f7879ff9f0f3771e6e630dcc63398ce73198e6361dc7f9f0ff1e00000",
    "00000f79e1ffbc0f3181e63030c60630c0ce1819830360607f8c0ff1800000",
    "00000f78f1ffbf0f3661e6cc30c1863060ce1c19830360c07fbf0ff7e00000",
    "00000f79f9ffbf0f30e1e63830c7063070ce06198cc361987f9f0ff3c00000",
    "00000f7861ff8c0f3381e66030cd8633b0ce7f198fe360187f830ff0600000",
    "00000f79f9ffbf0f3601e6c030df0633f0ce261980c361d87f9f0ff3c00000",
    "00000f78f1ff9f0f3761e6e030df0633f0ce76198ec361d87f9f0ff3c00000",
    "00000f79f9ffbf0f3661e61c30c3063060ce1c19830360607f8c0ff3000000",
    "00000f78f1ff9f0f3761e6ec30cf8631f0ce76198cc361d87f9f0ff3c00000",
];

fn lit(px: &[u16], x: usize, y: usize) -> bool {
    let [r, g, b] = rgb(px[y * SIZE + x]);
    r.max(g).max(b) > 90
}

/// How many pixels differ from the word's.
fn off(px: &[u16], &T(x0, y0, w, h, hex): &T) -> usize {
    let hex = hex.as_bytes();
    (0..w * h).filter(|&i| {
        let digit = (hex[i / 4] as char).to_digit(16).unwrap_or(0);
        (digit >> (3 - i % 4) & 1 == 1) != lit(px, x0 + i % w, y0 + i / w)
    }).count()
}

/// The word is there (one pixel in 40 may differ: other words differ by far more).
fn is(px: &[u16], t: &T) -> bool { off(px, t) <= t.2 * t.3 / 40 }

/// One of SHRUB's pages this file reads: it is SHRUB (shrubpages.rs doesn't know SAVE or SEQ SHORTCUTS).
pub fn known(px: &[u16]) -> bool { is(px, &SAVE_H) || is(px, &SHORT_H) || is(px, &VOICING) }

/// The save page's slot, 101 to 128 (None: another one, or not read for sure).
fn slot(px: &[u16]) -> Option<u8> {
    let mut d: Vec<(usize, u8)> = NUMBERS.iter().enumerate().map(|(i, n)| (off(px, &T(58, 27, 19, 13, n)), 101 + i as u8)).collect();
    d.sort();
    (d[0].0 <= 2 && d[1].0 > d[0].0 + 2).then_some(d[0].1)
}

/// The free slot the save page would write now.
fn free(px: &[u16]) -> Option<u8> { if is(px, &SAVE_H) && off(px, &INIT) <= 4 { slot(px) } else { None } }

/// The voicing page's KNOB 1: Some(true) POLY, Some(false) MONO.
fn voicing(px: &[u16]) -> Option<bool> {
    if !is(px, &VOICING) { return None }
    match (is(px, &V_POLY), is(px, &V_MONO)) { (true, false) => Some(true), (false, true) => Some(false), _ => None }
}

/// The page dots in the header: the first one's x, and from one to the next.
const DOT_0: usize = 72;
const DOT_STEP: usize = 12;

/// The voicing page's dots: which of its pages is open, 0 the first (the yellow dot).
fn voicing_page(px: &[u16]) -> Option<usize> {
    (0..7).find(|k| { let [r, g, b] = rgb(px[11 * SIZE + DOT_0 + k * DOT_STEP]); r > 140 && g > 120 && b < 140 })
}

/// SEQ SHORTCUTS' ENV row: the green cell, and the other one's word.
fn lane(px: &[u16]) -> Option<bool> {
    if !is(px, &FX_ROW) { return None }        // (not the header: it can be an old one, see Job::fresh)
    let green = |x: usize| { let [r, g, b] = rgb(px[97 * SIZE + x]); g > 80 && g > r.saturating_add(30) && g > b.saturating_add(30) };
    match (green(82), green(158)) {
        (true, false) if is(px, &L_POLY) => Some(false),
        (false, true) if is(px, &L_MONO) => Some(true),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Sound { poly: bool }, Lane { poly: bool }, Save }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Press(u8, bool), Turn(u8, i32), /// The whole screen again.
    Refresh }

#[derive(Clone, Copy, PartialEq, Debug)]
enum At { Start, Home, Glo(u8), Turned(u8), Lane, Held, Env, SavePage, Search, Settle(u8), Saving(u8), Check(u8), End }

/// The FM-1 sends SHRUB's whole screen in about 4.6 s: a page may take that long to be readable.
const SLOW: u64 = 10500;
/// Lines of a new page get lost on the way now and then, and stay old: after this long, the whole screen is asked for
/// (and not again for ALL).
const ASK: u64 = 3000;
const ALL: u64 = 6000;
/// Before the second SAVE: this long since the last click, so the screen read is the screen there is.
const SURE: u64 = 5000;
const TAP: u64 = 250;

pub struct Job {
    pub kind: Kind,
    at: At,
    since: u64,
    queue: Vec<(u64, Act)>,
    held: bool,
    before: Vec<bool>,
    /// The save page's row as it was last, and since when: read only once it holds still.
    row: (u64, Vec<bool>),
    dir: i32,
    moves: u32,
    tries: u32,
    /// When the whole screen was last asked for.
    fresh: u64,
    /// What it's doing, or how it ended (`done`: Some(true) it worked).
    pub says: String,
    pub done: Option<bool>,
}

impl Job {
    pub fn new(kind: Kind) -> Job {
        Job { kind, at: At::Start, since: 0, queue: Vec::new(), held: false, before: Vec::new(), row: (0, Vec::new()), dir: 1, moves: 0, tries: 0, fresh: 0, says: tr("Working on it. Please don't touch the FM-1.").into(), done: None }
    }

    fn go(&mut self, now: u64, at: At) { self.at = at; self.since = now; }
    fn tap(&mut self, now: u64, id: u8) { self.queue.push((now, Act::Press(id, true))); self.let_go(now + TAP, id); }
    /// (twice: a release the FM-1 misses would leave the button held)
    fn let_go(&mut self, at: u64, id: u8) { for k in 0..2 { self.queue.push((at + k * TAP, Act::Press(id, false))) } }

    /// The end: SEQ let go if it's held, and the save page left without saving.
    fn end(&mut self, now: u64, ok: bool, says: String) {
        self.queue.retain(|q| matches!(q.1, Act::Press(_, false)));   // (what is down still comes up)
        if self.held { self.held = false; self.let_go(now + TAP, SEQ) }
        if matches!(self.at, At::Check(_)) || !ok && matches!(self.at, At::SavePage | At::Search | At::Settle(_)) { self.tap(now + 3 * TAP, HOME) }
        self.at = At::End;
        self.says = says;
        self.done = Some(ok);
    }

    /// The page didn't come (the FM-1 misses a press now and then): once more from HOME, twice at most, then the end.
    /// Never SAVE a second time from here: the page might only be late, and a second SAVE saves.
    fn again(&mut self, now: u64, says: String) {
        if self.tries >= 2 { return self.end(now, false, says) }
        self.tries += 1;
        if self.held { self.held = false; self.let_go(now, SEQ) }
        self.go(now + 3 * TAP, At::Start)
    }

    /// The screen is a whole new one, asked for since the last press (asks for it).
    fn sure(&mut self, now: u64) -> bool {
        if self.fresh <= self.since { self.fresh = now; self.queue.push((now, Act::Refresh)); return false }
        now - self.fresh >= SURE
    }

    pub fn stop(&mut self, now: u64) { if self.done.is_none() { match self.at { At::Saving(n) | At::Check(n) => self.unsure(now, n), _ => self.end(now, false, tr("Stopped. Nothing was saved.").into()) } } }
    pub fn over(&self) -> bool { self.done.is_some() && self.queue.is_empty() }

    /// The save page's slot and what it replaces, as pixels.
    fn save_row(px: &[u16]) -> Vec<bool> { (27..40).flat_map(|y| (58..234).map(move |x| (x, y))).map(|(x, y)| lit(px, x, y)).collect() }

    /// Looks at the screen; what to press now.
    pub fn step(&mut self, now: u64, px: &[u16]) -> Vec<Act> {
        if self.done.is_none() && self.queue.is_empty() { self.think(now, px) }
        let mut out = Vec::new();
        self.queue.sort_by_key(|q| q.0);
        while self.queue.first().is_some_and(|q| q.0 <= now) { out.push(self.queue.remove(0).1) }
        out
    }

    fn think(&mut self, now: u64, px: &[u16]) {
        let t = now.saturating_sub(self.since);
        let lost = || tr("I can't read this SHRUB page, so I stopped. Nothing was saved. Press HOME on the FM-1 and try again.").to_string();
        if t > ASK && now - self.fresh > ALL && !matches!(self.at, At::Start | At::Settle(_) | At::End) {
            self.fresh = now;
            self.queue.push((now, Act::Refresh));
        }
        match self.at {
            At::Start => { self.tap(now, HOME); self.go(now, At::Home) }
            // HOME: every page this looks for is off the screen (else an old picture of it could be taken for it)
            At::Home => {
                if t < 1200 { return }
                if is(px, &VOICING) || is(px, &SEQ_H) || is(px, &SHORT_H) || is(px, &SAVE_H) {
                    if t > SLOW { self.again(now, lost()) }
                    return;
                }
                match self.kind {
                    Kind::Sound { .. } => { self.tap(now, GLO); self.go(now, At::Glo(1)) }
                    Kind::Lane { .. } => { self.tap(now, SEQ); self.go(now, At::Lane) }
                    Kind::Save => { self.tap(now, SAVE); self.go(now, At::SavePage) }
                }
            }
            // GLO opens VOICING, MAIN OUT or GLOBAL (the one used last, on V2.78): on to the next until it says VOICING
            At::Glo(n) => {
                let Kind::Sound { poly } = self.kind else { return };
                match voicing(px) {
                    Some(p) if p == poly => self.sound_ok(now, poly, true),
                    Some(_) => { self.queue.push((now, Act::Turn(KNOB_1, if poly { -1 } else { 1 }))); self.go(now, At::Turned(1)) }
                    // VOICING has seven pages and opens the one used last: SELECT back to the first, MONO's
                    None if is(px, &VOICING) => match voicing_page(px) {
                        _ if !self.sure(now) => {}
                        Some(k) if k > 0 => { self.queue.push((now, Act::Turn(SELECT, -(k as i32)))); self.go(now, At::Glo(n)) }
                        _ if t > SLOW => self.again(now, lost()),
                        _ => {}
                    },
                    // (on to the next page only when a whole new picture says this one isn't VOICING: an old VOICING left
                    // on the screen later would have a knob turned on another page)
                    None if t < 1500 => {}
                    None if !self.sure(now) => {}
                    None if n < 5 => { self.tap(now, GLO); self.go(now, At::Glo(n + 1)) }
                    None => self.again(now, lost()),
                }
            }
            At::Turned(n) => {
                let Kind::Sound { poly } = self.kind else { return };
                if voicing(px) == Some(poly) { return self.sound_ok(now, poly, false) }
                if t < SLOW { return }
                if voicing(px).is_some() && n < 3 {
                    self.queue.push((now, Act::Turn(KNOB_1, if poly { -1 } else { 1 })));
                    return self.go(now, At::Turned(n + 1));
                }
                self.again(now, lost())
            }
            At::Lane => {
                if is(px, &SEQ_H) && t > 800 {
                    self.queue.push((now, Act::Press(SEQ, true)));
                    self.held = true;
                    self.go(now, At::Held)
                } else if t > SLOW {
                    self.again(now, tr("I need a synth lane. Press SEQ on the FM-1, turn SELECT to a synth lane, and try again.").into())
                }
            }
            At::Held | At::Env => {
                let Kind::Lane { poly } = self.kind else { return };
                match lane(px) {
                    Some(p) if p == poly => {
                        let says = if poly { tr("Done. This sequence lane plays chords now. Use Save to keep it.") } else { tr("Done. This sequence lane plays single notes now. Use Save to keep it.") };
                        self.end(now, true, says.into())
                    }
                    Some(_) if self.at == At::Held => { self.tap(now, SEL_ENV); self.go(now, At::Env) }
                    // (V2.73 closes the shortcuts after ENV: the SEQ page's own status row says POLY or not)
                    _ if self.at == At::Env && t > 1500 && !is(px, &FX_ROW) && is(px, &S_POLY) == poly && (poly || t > SLOW - 500) => {
                        let says = if poly { tr("Done. This sequence lane plays chords now. Use Save to keep it.") } else { tr("Done. This sequence lane plays single notes now. Use Save to keep it.") };
                        self.end(now, true, says.into())
                    }
                    _ if t > SLOW => self.again(now, lost()),
                    _ => {}
                }
            }
            At::SavePage => {
                if is(px, &SAVE_H) && t > SURE { self.go(now, At::Search) }
                else if t > SURE + SLOW { self.again(now, lost()) }
            }
            At::Search => {
                let row = Self::save_row(px);
                if row != self.row.1 { self.row = (now, row); return }
                if now - self.row.0 < 700 { return }                                             // (half a row, maybe)
                if self.moves > 0 && t < SLOW && self.row.1 == self.before { return }            // (the click isn't on the screen yet)
                if !is(px, &SAVE_H) { return if t > SLOW { self.end(now, false, lost()) } }
                if let Some(n) = free(px) {
                    self.says = tr("Slot {} is free. Saving there…").replace("{}", &n.to_string());
                    self.fresh = now;
                    self.queue.push((now, Act::Refresh));             // (SAVE is pressed on a whole new picture)
                    return self.go(now, At::Settle(n));
                }
                let n = slot(px);
                // (a number not read, or INIT nearly: lines lost, maybe. Judged on a whole new picture)
                if (n.is_none() || off(px, &INIT) < 250) && !self.sure(now) { return }
                if n == Some(128) { self.dir = -1 }
                if self.moves > 90 || (n == Some(101) && self.dir < 0) {
                    return self.end(now, false, tr("No free slot found (101 to 128). Nothing was saved.").into());
                }
                self.says = tr("Looking for a free slot…").into();
                self.before = Self::save_row(px);
                self.moves += 1;
                // (1 to 100 are SHRUB's own sounds: past them in bigger steps)
                self.queue.push((now, Act::Turn(KNOB_1, if n.is_none() && self.dir > 0 { 8 } else { self.dir })));
                self.go(now, At::Search)
            }
            At::Settle(n) => {
                if free(px) != Some(n) { return self.go(now, At::Search) }
                if t < SURE { return }
                self.tap(now, SAVE);
                self.go(now, At::Saving(n))
            }
            At::Saving(n) => {
                if is(px, &SAVED) && !is(px, &SAVE_H) {
                    self.end(now, true, tr("Saved in slot {}. No other sound was replaced.").replace("{}", &n.to_string()))
                } else if t > 3000 && !is(px, &SAVE_H) {
                    // SAVED shows for a moment, often gone before the FM-1 has sent it: the save page opened again (one
                    // SAVE only opens it) names a saved sound's own slot
                    self.tap(now, SAVE);
                    self.go(now, At::Check(n))
                } else if t > SLOW + 2000 && free(px) == Some(n) && self.moves < 90 {
                    self.fresh = now;
                    self.queue.push((now, Act::Refresh));
                    self.moves += 30;            // (still on the save page, the slot still free: SAVE was missed)
                    self.go(now, At::Settle(n))
                } else if t > SLOW + 2000 { self.unsure(now, n) }
            }
            At::Check(n) => {
                if t > SURE && is(px, &SAVE_H) && slot(px) == Some(n) && free(px).is_none() {
                    self.end(now, true, tr("Saved in slot {}. No other sound was replaced.").replace("{}", &n.to_string()))
                } else if t > SURE + SLOW && !is(px, &SAVE_H) && self.tries < 3 {
                    self.tries = 3;              // (that SAVE was missed; at worst it saves this sound on itself)
                    self.tap(now, SAVE);
                    self.go(now, At::Check(n))
                } else if t > SURE + SLOW {
                    self.unsure(now, n)
                }
            }
            At::End => {}
        }
    }

    fn unsure(&mut self, now: u64, n: u8) {
        self.end(now, false, tr("I pressed SAVE for slot {}, but never saw SHRUB say SAVED. Please look at that slot.").replace("{}", &n.to_string()))
    }

    fn sound_ok(&mut self, now: u64, poly: bool, already: bool) {
        let says = match (poly, already) {
            (true, false) => tr("Done. This sound plays chords now. Use Save to keep it."),
            (false, false) => tr("Done. This sound plays single notes now. Use Save to keep it."),
            (true, true) => tr("This sound already plays chords."),
            (false, true) => tr("This sound already plays single notes."),
        };
        self.end(now, true, says.into())
    }
}

/// What the page keeps: the job running or just done, and its clock.
#[derive(Default)]
pub struct ShrubSlots { job: Option<Job>, t0: Option<Instant> }

impl crate::App {
    /// The FM-1 picked runs SHRUB.
    pub(crate) fn is_shrub(&self) -> bool {
        #[cfg(debug_assertions)]   // (tests: the page seen with another firmware plugged in)
        if std::env::var("FM1_AS_SHRUB").is_ok() { return true }
        let s = self.shared.lock().unwrap();
        s.firmware.is_none() && (s.shrub_seen || s.identity.as_deref().is_some_and(|id| crate::OWN_BIG_SCREEN.iter().any(|o| id.starts_with(o))))    // (SHRUB never says what it is: one that does isn't SHRUB)
    }

    fn shrub_start(&mut self, kind: Kind) {
        self.shrub_slots = ShrubSlots { job: Some(Job::new(kind)), t0: Some(Instant::now()) };
    }

    /// Every frame, on any page: the job goes on to its end (a held SEQ is always let go).
    pub(crate) fn shrub_tick(&mut self, ctx: &egui::Context) {
        #[cfg(debug_assertions)]   // (tests: a button's name written to the file FM1_SHRUB_RUN names presses it)
        if let Ok(f) = std::env::var("FM1_SHRUB_RUN") {
            ctx.request_repaint_after(Duration::from_millis(100));
            if let Ok(w) = std::fs::read_to_string(&f) {
                let _ = std::fs::remove_file(&f);
                match w.trim() {
                    "chords" => self.shrub_start(Kind::Sound { poly: true }),
                    "single" => self.shrub_start(Kind::Sound { poly: false }),
                    "lane-chords" => self.shrub_start(Kind::Lane { poly: true }),
                    "lane-single" => self.shrub_start(Kind::Lane { poly: false }),
                    "save" => self.shrub_start(Kind::Save),
                    "stop" => if let (Some(j), Some(t)) = (&mut self.shrub_slots.job, self.shrub_slots.t0) { j.stop(t.elapsed().as_millis() as u64) },
                    w => for l in w.lines() {      // (or raw: "press ID 0|1", "turn KNOB N", "note N VELOCITY")
                        let v: Vec<i32> = l.split(' ').skip(1).filter_map(|x| x.parse().ok()).collect();
                        if let (Some(link), [a, b]) = (&self.link, v.as_slice()) {
                            match l.split(' ').next() {
                                Some("press") => link.press(*a as u8, *b != 0),
                                Some("turn") => link.send_remote(&knobs::turn(*a as u8, *b), |p| p.turn(*a as u8, *b)),
                                Some("note") => { let _ = link.out.lock().unwrap().send(&[if *b > 0 { 0x90 } else { 0x80 }, *a as u8, *b as u8]); }
                                _ => {}
                            }
                        }
                    },
                }
                eprintln!("run {}: shrub {}", w.trim(), self.is_shrub());
            }
        }
        let Some(t0) = self.shrub_slots.t0 else { return };
        let now = t0.elapsed().as_millis() as u64;
        let Some(job) = self.shrub_slots.job.as_mut().filter(|j| !j.over()) else { return };
        ctx.request_repaint_after(Duration::from_millis(40));
        // (only the FM-1 picked, even when several are plugged in: each has its own page open)
        let Some(link) = self.link.as_ref() else {
            job.done = Some(false);
            job.queue.clear();
            job.says = tr("The FM-1 went away.").into();
            return;
        };
        let was = job.done;
        let acts = job.step(now, &self.shared.lock().unwrap().screen.pixels);
        for a in acts {
            #[cfg(debug_assertions)]
            eprintln!("{now} {a:?}");
            match a {
                Act::Press(id, down) => link.press(id, down),
                Act::Turn(e, n) => link.send_remote(&knobs::turn(e, n), |p| p.turn(e, n)),
                Act::Refresh => { let _ = link.out.lock().unwrap().send(&crate::screen::HELLO_ALL); }
            }
        }
        if was.is_none() && job.done.is_some() {
            #[cfg(debug_assertions)]
            eprintln!("job {:?} {:?} after {} ms: {}", job.kind, job.done, now, job.says);
            let s = job.says.clone();
            if self.dbg_here && self.slots.page == crate::slots::Page::Edit {
                if self.sh_speak { crate::shuttle::say(&Self::spoken(&s)) }   // (the page shows it already: no gold message over it)
            } else { self.sh_say(s.clone(), &s) }
        }
    }

    /// The slot editor's page while the FM-1 runs SHRUB.
    pub(crate) fn shrub_page(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(panel()).show(ctx, |ui| {
            compact(ui);
            let side = (ui.available_height() - 24.0).min(ui.available_width() * 0.5).max(200.0);
            ui.horizontal_top(|ui| {
                self.slots_screen(ui, side);
                ui.add_space(18.0);
                egui::ScrollArea::vertical().id_salt("shrub_slots").auto_shrink([false, false]).show(ui, |ui| { ui.vertical(|ui| {
                    let busy = self.shrub_slots.job.as_ref().is_some_and(|j| !j.over());
                    let can = !busy && self.link.is_some() && self.mirror_on;
                    let w = (ui.available_width() - 12.0).min(520.0);
                    let mut start = None;
                    let mut row = |ui: &mut egui::Ui, title: &str, help: &str, buttons: &[(&'static str, Kind)]| {
                        ui.label(RichText::new(title).size(21.0).strong().color(ink()));
                        ui.add(egui::Label::new(RichText::new(help).size(17.0).color(ink())).wrap());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let each = (w - 8.0 * (buttons.len() as f32 - 1.0)) / buttons.len() as f32;
                            for (name, kind) in buttons {
                                if ui.add_enabled(can, egui::Button::new(RichText::new(*name).size(20.0).strong()).min_size(vec2(each, 48.0))).clicked() { start = Some(*kind) }
                            }
                        });
                        ui.add_space(16.0);
                    };
                    row(ui, tr("1. This sound"), tr("Many SHRUB sounds play one note at a time. That is only a setting."), &[(tr("Chords"), Kind::Sound { poly: true }), (tr("Single notes"), Kind::Sound { poly: false })]);
                    row(ui, tr("2. This sequence lane"), tr("A lane has the same setting. For chords in a sequence, set both."), &[(tr("Lane: chords"), Kind::Lane { poly: true }), (tr("Lane: single notes"), Kind::Lane { poly: false })]);
                    row(ui, tr("3. Keep it"), tr("Saves the sound and its lanes in a free slot, 101 to 128. It never replaces another sound."), &[(tr("Save in a free slot"), Kind::Save)]);
                    if let Some(k) = start { self.shrub_start(k) }
                    if let Some(j) = &self.shrub_slots.job {
                        let c = match j.done { Some(true) => Color32::from_rgb(70, 200, 110), Some(false) => Color32::from_rgb(255, 138, 128), None => amber() };
                        ui.add(egui::Label::new(RichText::new(&j.says).size(22.0).strong().color(c)).wrap());
                    } else if !self.mirror_on {
                        ui.add(egui::Label::new(RichText::new(tr("Turn the big screen on first: this reads the FM-1's screen.")).size(18.0).color(amber())).wrap());
                    }
                    if busy {
                        ui.add_space(8.0);
                        if ui.add(egui::Button::new(RichText::new(tr("Stop")).size(20.0).strong()).min_size(vec2(w, 48.0))).clicked() {
                            let now = self.shrub_slots.t0.map_or(0, |t| t.elapsed().as_millis() as u64);
                            if let Some(j) = &mut self.shrub_slots.job { j.stop(now) }
                        }
                    }
                }); });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(px: &mut [u16], &T(x0, y0, w, h, hex): &T) {
        for i in 0..w * h {
            let d = (hex.as_bytes()[i / 4] as char).to_digit(16).unwrap();
            px[(y0 + i / w) * SIZE + x0 + i % w] = if d >> (3 - i % 4) & 1 == 1 { 0xffff } else { 0 };
        }
    }

    /// A SHRUB made of the recorded words; each picture reaches the app `lag` ms late.
    struct Fake { lose: usize, rows: usize, all: bool, closes: bool, view: Vec<u16>, last: Vec<u16>, sub: usize, miss: usize, presses: usize, page: &'static str, glo: usize, order: [&'static str; 3], poly: bool, lane: bool, slot: u8, taken: Vec<u8>, saved: Vec<u8>, seq_down: bool, toast: bool, quick: bool, lag: u64, shots: Vec<(u64, Vec<u16>)> }

    impl Fake {
        fn new() -> Fake { Fake { lose: 0, rows: 0, all: true, closes: false, view: vec![0; SIZE * SIZE], last: vec![0; SIZE * SIZE], sub: 0, miss: 0, presses: 0, page: "home", glo: 0, order: ["main", "voicing", "global"], poly: false, lane: false, slot: 101, taken: vec![], saved: vec![], seq_down: false, toast: false, quick: false, lag: 1500, shots: vec![] } }
        fn act(&mut self, a: Act) {
            // (every `miss`th press never arrives, as on the real FM-1)
            if matches!(a, Act::Press(_, true)) { self.presses += 1; if self.miss > 0 && self.presses % self.miss == 0 { return } }
            match a {
                Act::Press(HOME, true) => { self.page = "home"; self.toast = false }
                Act::Press(GLO, true) => { if self.order.contains(&self.page) { self.glo = (self.glo + 1) % 3 } self.page = self.order[self.glo] }
                Act::Press(SAVE, true) if self.page == "save" => { self.saved.push(self.slot); if !self.taken.contains(&self.slot) { self.taken.push(self.slot) } else { panic!("saved over {}", self.slot) } self.page = "home"; self.toast = !self.quick }
                Act::Press(SAVE, true) => self.page = "save",
                Act::Press(SEQ, true) if self.page == "seq" => { self.seq_down = true; self.page = "short" }
                Act::Press(SEQ, true) => self.page = "seq",
                Act::Press(SEQ, false) if self.seq_down => { self.seq_down = false; self.page = "seq" }
                Act::Press(SEL_ENV, true) => { assert_eq!(self.page, "short"); self.lane = !self.lane; if self.closes { self.seq_down = false; self.page = "seq" } }
                Act::Turn(KNOB_1, n) if self.page == "voicing" && self.sub == 0 => self.poly = n < 0,
                Act::Turn(SELECT, n) if self.page == "voicing" => self.sub = (self.sub as i32 + n).clamp(0, 6) as usize,
                Act::Turn(KNOB_1, n) if self.page == "save" => self.slot = (self.slot as i32 + n).clamp(1, 128) as u8,
                Act::Refresh => self.all = true,
                Act::Turn(..) => panic!("a knob turned on {}", self.page),
                Act::Press(..) => {}
            }
        }
        fn draw(&self) -> Vec<u16> {
            let mut p = vec![0u16; SIZE * SIZE];
            match self.page {
                "voicing" => {
                    put(&mut p, &VOICING);
                    p[11 * SIZE + DOT_0 + self.sub * DOT_STEP] = 0xfee0;
                    if self.sub == 0 { put(&mut p, if self.poly { &V_POLY } else { &V_MONO }) }
                }
                "seq" => { put(&mut p, &SEQ_H); if self.lane { put(&mut p, &S_POLY) } else { p[30 * SIZE + 24] = 0xffff } }
                "short" => {
                    put(&mut p, &SHORT_H);
                    put(&mut p, &FX_ROW);
                    put(&mut p, if self.lane { &L_MONO } else { &L_POLY });
                    p[97 * SIZE + if self.lane { 158 } else { 82 }] = 0x2ba4;
                }
                "save" => {
                    put(&mut p, &SAVE_H);
                    if self.slot > 100 { put(&mut p, &T(58, 27, 19, 13, NUMBERS[self.slot as usize - 101])) }
                    if self.slot > 100 && !self.taken.contains(&self.slot) { put(&mut p, &INIT) } else { for x in 0..self.slot as usize { p[30 * SIZE + 100 + x] = 0xffff } }
                }
                "home" if self.toast => put(&mut p, &SAVED),
                _ => {}
            }
            p
        }
        /// What the app sees: only changed lines are sent, and every `lose`th one never arrives, until all are asked for.
        fn send(&mut self) -> Vec<u16> {
            let p = self.draw();
            for y in 0..SIZE {
                let l = y * SIZE..(y + 1) * SIZE;
                if !self.all && p[l.clone()] == self.last[l.clone()] { continue }
                self.rows += 1;
                if self.all || self.lose == 0 || self.rows % self.lose != 0 { self.view[l.clone()].copy_from_slice(&p[l]) }
            }
            self.all = false;
            self.last = p;
            self.view.clone()
        }
        fn run(&mut self, kind: Kind) -> Job {
            self.shots.clear();   // (each run has its own clock)
            let mut j = Job::new(kind);
            for now in (0..900_000).step_by(50) {
                let v = self.send();
                self.shots.push((now + self.lag, v));
                while self.shots.len() > 1 && self.shots[1].0 <= now { self.shots.remove(0); }
                let seen = self.shots[0].1.clone();
                for a in j.step(now, &seen) { self.act(a) }
                if j.over() { break }
            }
            assert!(j.over(), "still at {:?}", j.at);
            assert!(!self.seq_down, "SEQ left held");
            j
        }
    }

    #[test]
    fn a_sound_plays_chords_wherever_voicing_sits() {
        for order in [["main", "voicing", "global"], ["voicing", "main", "global"], ["global", "main", "voicing"]] {
            for lag in [100, 1500, 4600] {
                let mut f = Fake { order, lag, ..Fake::new() };
                assert_eq!(f.run(Kind::Sound { poly: true }).done, Some(true));
                assert!(f.poly && f.saved.is_empty());
                assert_eq!(f.run(Kind::Sound { poly: false }).done, Some(true));
                assert!(!f.poly);
            }
        }
    }

    #[test]
    fn a_lane_plays_chords_and_seq_is_let_go() {
        for lag in [100, 4600] {
            let mut f = Fake { lag, ..Fake::new() };
            assert_eq!(f.run(Kind::Lane { poly: true }).done, Some(true));
            assert!(f.lane);
            assert_eq!(f.run(Kind::Lane { poly: true }).done, Some(true));   // (already: ENV not pressed again)
            assert!(f.lane);
        }
    }

    #[test]
    fn saves_only_in_a_free_slot() {
        for lag in [100, 1500, 4600] {
            for (slot, taken, want) in [(101, vec![], Some(101)), (101, vec![101, 102], Some(103)), (65, vec![], Some(105)), (127, vec![125, 126, 127, 128], Some(124)), (1, (101..=128).collect(), None)] {
                for quick in [false, true] {
                let mut f = Fake { slot, taken: taken.clone(), quick, lag, ..Fake::new() };
                let j = f.run(Kind::Save);
                assert_eq!(f.saved, want.into_iter().collect::<Vec<u8>>(), "from {slot}, taken {taken:?}, lag {lag}: {}", j.says);
                assert_eq!(j.done, Some(want.is_some()), "{}", j.says);
                assert_eq!(f.page, "home");
                }
            }
        }
    }

    #[test]
    fn voicing_left_on_another_page_and_presses_missed() {
        for sub in 0..7 {
            for lag in [100, 4600] {
                let mut f = Fake { sub, lag, ..Fake::new() };
                assert_eq!(f.run(Kind::Sound { poly: true }).done, Some(true), "page {sub}");
                assert!(f.poly && f.sub == 0);
            }
        }
        // some jobs may give up, but none may save over a sound, or say it's done when it isn't
        for miss in 2..9 {
            for lag in [100, 1500, 4600] {
                let mut f = Fake { miss, lag, sub: 3, taken: vec![101, 102], quick: miss % 2 == 0, ..Fake::new() };
                if f.run(Kind::Sound { poly: true }).done == Some(true) { assert!(f.poly) }
                if f.run(Kind::Lane { poly: true }).done == Some(true) { assert!(f.lane) }
                f.slot = 101;
                let j = f.run(Kind::Save);
                assert!(f.saved.iter().all(|n| *n == 103), "miss {miss}, lag {lag}: saved {:?}", f.saved);
                assert!(f.saved.len() <= 1 && (j.done != Some(true) || f.saved.len() == 1), "miss {miss}, lag {lag}: {}", j.says);
            }
        }
    }

    #[test]
    fn lines_lost_on_the_way() {
        for lose in [3, 5, 7, 11] {
            for closes in [false, true] {
                for lag in [100, 1500, 4600] {
                    let mut f = Fake { lose, closes, lag, sub: 2, taken: vec![101], quick: true, ..Fake::new() };
                    let what = format!("lose {lose}, closes {closes}, lag {lag}");
                    for poly in [true, false, true] {
                        assert_eq!(f.run(Kind::Sound { poly }).done, Some(true), "{what}");
                        assert_eq!(f.poly, poly);
                        assert_eq!(f.run(Kind::Lane { poly }).done, Some(true), "{what}");
                        assert_eq!(f.lane, poly, "{what}");
                    }
                    f.slot = 101;
                    let j = f.run(Kind::Save);
                    assert_eq!((j.done, f.saved.clone()), (Some(true), vec![102]), "{what}: {}", j.says);
                }
            }
        }
    }

    #[test]
    fn a_page_it_does_not_know_stops_it() {
        for kind in [Kind::Sound { poly: true }, Kind::Lane { poly: true }, Kind::Save] {
            let mut j = Job::new(kind);
            let black = vec![0u16; SIZE * SIZE];
            let mut turned = false;
            for now in (0..400_000).step_by(50) { for a in j.step(now, &black) { turned |= matches!(a, Act::Turn(..)) } }
            assert_eq!(j.done, Some(false));
            assert!(!turned);
        }
    }

    #[test]
    fn every_number_reads_as_itself() {
        for n in 101..=128u8 {
            let mut p = vec![0u16; SIZE * SIZE];
            put(&mut p, &T(58, 27, 19, 13, NUMBERS[n as usize - 101]));
            assert_eq!(slot(&p), Some(n));
        }
    }

    /// The jobs against the real SHRUB in its maker's browser version: a page there posts its screen (240 x 240 RGB565)
    /// to 127.0.0.1:8932/<job> and does what comes back. cargo test shrub_in_a_browser -- --ignored --nocapture
    #[test]
    #[ignore]
    fn shrub_in_a_browser() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:8932").unwrap();
        let mut job: Option<(String, Job, Instant)> = None;
        for c in l.incoming() {
            let mut c = c.unwrap();
            let (mut b, mut buf) = (Vec::new(), [0u8; 65536]);
            let (head, len) = loop {
                let n = c.read(&mut buf).unwrap_or(0);
                if n == 0 { break (0, 0) }
                b.extend_from_slice(&buf[..n]);
                if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") {
                    let h = String::from_utf8_lossy(&b[..i]).to_lowercase();
                    break (i + 4, h.lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).unwrap_or(0usize));
                }
            };
            while head > 0 && b.len() < head + len { let n = c.read(&mut buf).unwrap_or(0); if n == 0 { break } b.extend_from_slice(&buf[..n]); }
            let path = String::from_utf8_lossy(&b).split(' ').nth(1).unwrap_or("").to_string();
            let mut body = String::new();
            if len == SIZE * SIZE * 2 {
                let px: Vec<u16> = b[head..].chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
                if job.as_ref().is_none_or(|j| j.0 != path) {
                    let kind = match path.split('/').nth(1).unwrap_or("") { "chords" => Kind::Sound { poly: true }, "single" => Kind::Sound { poly: false }, "lane-chords" => Kind::Lane { poly: true }, "lane-single" => Kind::Lane { poly: false }, _ => Kind::Save };
                    job = Some((path.clone(), Job::new(kind), Instant::now()));
                }
                let (_, j, t0) = job.as_mut().unwrap();
                for a in j.step(t0.elapsed().as_millis() as u64, &px) {
                    println!("{path} {:?} {a:?}", j.at);
                    body += &match a { Act::Press(id, d) => format!("P {id} {}\n", d as u8), Act::Turn(e, n) => format!("T {e} {n}\n"), Act::Refresh => String::new() };
                }
                if j.over() { println!("{path} {:?} {}", j.done, j.says); body += &format!("END {:?} {}\n", j.done, j.says) }
            }
            let _ = write!(c, "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: https://shrub.audio\r\nAccess-Control-Allow-Headers: *\r\nAccess-Control-Allow-Private-Network: true\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    }
}
