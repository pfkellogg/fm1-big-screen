//! Keys: a keyboard (or any MIDI device) playing the FM-1 through this app, and what's been
//! played, for the spyglass. Like FM-1 Big Screen + Spyglass on Android (Keys.java, Played.java).
//!
//! Everything from the keyboard goes on to the FM-1 as it came, clock included, except SysEx
//! (that's how the FM-1 is updated). By default every channel message moves to channel 1, where
//! the FM-1 listens: a keyboard knocked onto another channel would be silent otherwise. The FM-1's
//! own keys reach the spyglass too, when KEY OUT is on (its SEQ page 6/8 MIDI TRACK).

use std::sync::{Arc, Mutex};

use midir::{Ignore, MidiInput, MidiInputConnection};

use crate::{is_fm1, APP_NAME};

/// What's been played: the last note and how hard, and the keys held now (for chord names).
pub struct Played {
    down: [bool; 128],
    pub last_note: Option<u8>,
    last_velocity: u8,
    first_velocity: Option<u8>,
    velocity_varies: bool,
    pub note_ons: u64,
    /// When the last MIDI note came (heard notes wait while MIDI is playing: it's exact).
    midi_at: Option<std::time::Instant>,
    /// The note heard in the FM-1's sound (pitch.rs), held as a key while it sounds.
    heard: Option<u8>,
}

impl Default for Played {
    fn default() -> Played {
        Played { down: [false; 128], last_note: None, last_velocity: 0, first_velocity: None, velocity_varies: false, note_ons: 0, midi_at: None, heard: None }
    }
}

impl Played {
    fn event(&mut self, kind: u8, note: u8, value: u8) {
        let note = note & 127;
        match kind {
            0x90 if value > 0 => {
                self.midi_at = Some(std::time::Instant::now());
                self.down[note as usize] = true;
                self.last_note = Some(note);
                self.last_velocity = value;
                match self.first_velocity {
                    None => self.first_velocity = Some(value),
                    Some(v) if v != value => self.velocity_varies = true,
                    _ => {}
                }
                self.note_ons += 1;
            }
            0x80 | 0x90 => self.down[note as usize] = false,
            0xB0 if note == 123 || note == 120 => self.down = [false; 128],
            _ => {}
        }
    }

    /// A note heard in the FM-1's sound (None: none now). Shown like a key held, unless MIDI notes came in the last
    /// two seconds (then those are what's playing, exactly).
    pub fn heard(&mut self, note: Option<u8>) {
        if self.midi_at.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            if let Some(h) = self.heard.take() {
                self.down[h as usize] = false;
            }
            return;
        }
        if note == self.heard {
            return;
        }
        if let Some(h) = self.heard.take() {
            self.down[h as usize] = false;
        }
        if let Some(n) = note {
            self.down[n as usize] = true;
            self.last_note = Some(n);
            self.note_ons += 1;
            self.heard = Some(n);
        }
    }

    /// How hard the last key was hit; none until two different ones came (some keyboards always send the same).
    pub fn velocity(&self) -> Option<u8> {
        self.velocity_varies.then_some(self.last_velocity)
    }

    pub fn keys_down(&self) -> Vec<u8> {
        (0..128u8).filter(|&n| self.down[n as usize]).collect()
    }
}

/// One stream's running status; SysEx (the FM-1's screen) passes through untouched.
#[derive(Default)]
pub struct Parser {
    status: u8,
    d1: u8,
    have: bool,
}

impl Parser {
    pub fn feed(&mut self, bytes: &[u8], played: &mut Played) {
        for &b in bytes {
            if b >= 0xF8 {
                continue; // clock and the like
            }
            if b >= 0x80 {
                self.status = if b < 0xF0 { b } else { 0 };
                self.have = false;
                continue;
            }
            let kind = self.status & 0xF0;
            if self.status == 0 || kind == 0xC0 || kind == 0xD0 {
                continue; // one data byte, nothing to track
            }
            if !self.have {
                self.d1 = b;
                self.have = true;
            } else {
                self.have = false; // running status: the next pair reuses it
                played.event(kind, self.d1, b);
            }
        }
    }
}

/// Keeps what can be passed on: SysEx dropped; with `channel` 1 to 16, channel messages moved to that channel
/// (1 by default, where the FM-1 listens; another for a firmware that listens there, e.g. ChoralRoot's MIDI Keys).
#[derive(Default)]
struct Filter {
    sysex: bool,
}

impl Filter {
    fn pass(&mut self, bytes: &[u8], channel: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        for &b in bytes {
            if b == 0xF0 {
                self.sysex = true;
            } else if b == 0xF7 {
                self.sysex = false;
            } else if b >= 0xF8 {
                out.push(b); // clock and the like, even inside SysEx
            } else if !self.sysex || b >= 0x80 {
                self.sysex = false; // a status byte ends a SysEx that never closed
                out.push(if channel > 0 && (0x80..0xF0).contains(&b) { (b & 0xF0) | (channel - 1) } else { b });
            }
        }
        out
    }
}

/// The FM-1's octave (its OCT- and OCT+), so a keyboard plays where the FM-1's own keys play: the app counts its own
/// OCT clicks (knobs::press: every press from the app goes through it), and follows the FM-1's lights for a press on
/// the FM-1 itself (lit OCT+: up, lit OCT-: down, neither: none; SLOOP lights them so). -3 ..= 3.
pub static FM1_OCTAVE: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(0);
static OCT_HELD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static OCT_CLICKED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// OCT- (id 0) or OCT+ (id 1) pressed or let go from the app: an octave down or up, both held: back to none.
pub fn octave_button(id: u8, down: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if id > 1 {
        return;
    }
    if !down {
        OCT_HELD.fetch_and(!(1 << id), Relaxed);
        return;
    }
    let was = OCT_HELD.fetch_or(1 << id, Relaxed);
    if was >> id & 1 == 1 {
        return; // already down (one press sent to several FM-1s counts once)
    }
    let held = was | 1 << id;
    *OCT_CLICKED.lock().unwrap() = Some(std::time::Instant::now());
    let o = FM1_OCTAVE.load(Relaxed);
    FM1_OCTAVE.store(if held == 3 { 0 } else if id == 0 { (o - 1).max(-3) } else { (o + 1).min(3) }, Relaxed);
}

/// The FM-1's OCT lights (Key Lights buttons: bit 0 OCT-, bit 1 OCT+): a press on the FM-1 itself. Not just after a
/// click from the app (the lights come a moment later).
pub fn octave_lights(btns: u16) {
    use std::sync::atomic::Ordering::Relaxed;
    if OCT_CLICKED.lock().unwrap().is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(600)) {
        return;
    }
    let (dn, up, o) = (btns & 1 != 0, btns & 2 != 0, FM1_OCTAVE.load(Relaxed));
    let n = if !dn && !up { 0 } else if up && o <= 0 { 1 } else if dn && o >= 0 { -1 } else { o };
    FM1_OCTAVE.store(n, Relaxed);
}

/// Moves a keyboard's notes by the FM-1's octave; a note lets go where it was played, even if OCT moved meanwhile.
struct Shift {
    status: u8,
    note: Option<u8>,
    held: [i8; 128],
}

impl Default for Shift {
    fn default() -> Shift {
        Shift { status: 0, note: None, held: [0; 128] }
    }
}

impl Shift {
    fn apply(&mut self, m: &[u8], octave: i8) -> Vec<u8> {
        let mut out = Vec::with_capacity(m.len());
        for &b in m {
            if b >= 0xF8 {
                out.push(b);
                continue;
            }
            if b >= 0x80 {
                self.status = if b < 0xF0 { b } else { 0 };
                self.note = None;
                out.push(b);
                continue;
            }
            let kind = self.status & 0xF0;
            if !matches!(kind, 0x80 | 0x90) {
                out.push(b);
                continue;
            }
            match self.note.take() {
                None => self.note = Some(b),
                Some(n) => {
                    let o = if kind == 0x90 && b > 0 {
                        self.held[n as usize] = octave;
                        octave
                    } else {
                        self.held[n as usize]
                    };
                    out.push((n as i32 + 12 * o as i32).clamp(0, 127) as u8);
                    out.push(b);
                }
            }
        }
        out
    }
}

/// The MIDI inputs with a name each of their own. Two keyboards of one model have the same port names: the second one's
/// get "#2" ("Keystation 49 MK3 #2 (USB MIDI)"), so each is opened, shown and remembered by itself. A port keeps its
/// name while the app runs, also when the other one is unplugged.
pub fn ports(input: &MidiInput) -> Vec<(String, midir::MidiInputPort)> {
    static GIVEN: Mutex<Vec<(String, String, usize)>> = Mutex::new(Vec::new());
    let mut list: Vec<(String, String, midir::MidiInputPort)> = Vec::new();
    for p in input.ports() {
        let (Ok(n), id) = (input.port_name(&p), p.id()) else { continue };
        if !list.iter().any(|(i, ..)| *i == id) {
            list.push((id, n, p));
        }
    }
    let twin = |n: &str| list.iter().filter(|(_, m, _)| m == n).count() > 1;
    let list: Vec<_> = list.iter().filter(|(id, n, _)| !twin(n) || !crate::usbname::ghost(id)).cloned().collect();
    let seen: Vec<(String, String)> = list.iter().map(|(id, n, _)| (id.clone(), n.clone())).collect();
    let names = number(&mut GIVEN.lock().unwrap(), &seen);
    names.into_iter().zip(list).map(|(n, (_, _, p))| (n, p)).collect()
}

/// Each port's own name, from (id, name); `given`: the numbers given so far (id, name, 1..).
fn number(given: &mut Vec<(String, String, usize)>, ports: &[(String, String)]) -> Vec<String> {
    ports.iter().map(|(id, name)| {
        // (a number belongs to the ports here now: one that left gets its own back unless another took it)
        let taken: Vec<usize> = given.iter().filter(|(i, n, _)| n == name && i != id && ports.iter().any(|(j, m)| j == i && m == n)).map(|g| g.2).collect();
        let had = given.iter().find(|(i, n, _)| i == id && n == name).map(|g| g.2).filter(|k| !taken.contains(k));
        let k = had.unwrap_or_else(|| (1..).find(|k| !taken.contains(k)).unwrap());
        given.retain(|(i, _, _)| i != id);
        given.push((id.clone(), name.clone(), k));
        match (k, name.split_once(" (")) {
            (1, _) => name.clone(),
            (k, Some((device, port))) => format!("{device} #{k} ({port}"),
            (k, None) => format!("{name} #{k}"),
        }
    }).collect()
}

/// Ports that can play the FM-1: everything but the FM-1 itself.
pub fn sources() -> Vec<String> {
    let Ok(input) = MidiInput::new(APP_NAME) else { return vec![] };
    let mut names: Vec<String> = Vec::new();
    for (n, _) in ports(&input).into_iter().filter(|(n, _)| !is_fm1(n) || (crate::is_smk(n) && crate::SMK_IS_KEYS.load(std::sync::atomic::Ordering::Relaxed))) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    names
}

/// Picked by itself when nothing was chosen: a keyboard, not a virtual port or another app's, nor a
/// keyboard's "Transport" / "DAW" port.
pub fn plugged(name: &str) -> bool {
    let n = name.to_lowercase();
    !["iac", "bridge", "spyglass", "network", "session", "virtual", "wi-fi", "loopmidi", "through", "transport", "daw", "ctrl"]
        .iter()
        .any(|h| n.contains(h))
}

/// Of those, which to pick first: one that looks like a keyboard before, say, an audio interface's MIDI port.
pub fn keyboard_first(names: &[String]) -> Option<String> {
    let looks = |n: &String| {
        let n = n.to_lowercase();
        ["key", "piano", "minilab", "launch", "oxygen", "keystep", "microkorg", "akai", "arturia", "novation", "m-audio", "roland", "yamaha", "casio", "korg"]
            .iter()
            .any(|h| n.contains(h))
    };
    let usable: Vec<&String> = names.iter().filter(|n| plugged(n)).collect();
    usable.iter().find(|n| looks(n)).or(usable.first()).map(|n| n.to_string())
}

/// The other keyboards plugged in besides `main` (one port each: a keyboard's first, by keyboard_first's liking), to
/// play the FM-1 too. Only ports that look like keyboards (not an audio interface's MIDI port, not a DAW port).
pub fn others(names: &[String], main: Option<&str>) -> Vec<String> {
    // (a keyboard with several ports counts once; a second one of the same model, "#2", is another keyboard)
    let device = |n: &str| {
        let twin = n.split(' ').find(|w| w.len() > 1 && w.starts_with('#') && w[1..].bytes().all(|b| b.is_ascii_digit())).unwrap_or("");
        // ("Keystation 49 MK3 (USB MIDI)": all before the port, so a Keystation 61 beside it plays too; "Minilab3 DIN THRU": its first word)
        n.split_once(" (").map_or_else(|| n.split(' ').next().unwrap_or(n).to_lowercase() + twin, |(d, _)| d.to_lowercase())
    };
    let mut seen: Vec<String> = main.map(|m| vec![device(m)]).unwrap_or_default();
    let mut out = Vec::new();
    let mut rest: Vec<String> = names.iter().filter(|n| plugged(n)).cloned().collect();
    while let Some(first) = keyboard_first(&rest) {
        rest.retain(|n| *n != first);
        let d = device(&first);
        let n = first.to_lowercase();
        let looks = ["key", "piano", "minilab", "launch", "oxygen", "keystep", "microkorg", "akai", "arturia", "novation", "m-audio", "roland", "yamaha", "casio", "korg"]
            .iter().any(|h| n.contains(h));
        if looks && !seen.contains(&d) {
            seen.push(d);
            out.push(first);
        }
    }
    out
}

/// Each keyboard's own channel (its port: 1..16, 0 as they come), chosen in Keys: on SLOOP channel 1, 2, 3 play tracks
/// 1, 2, 3 and 10 the drums, so each keyboard can play its own sound. A keyboard not here uses the Keys menu's "Send on".
/// The keyboards plugged in now, looked up at most once a second (for the bar, drawn every frame).
pub fn plugged_in() -> Vec<String> {
    static CACHE: Mutex<Option<(std::time::Instant, Vec<String>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap();
    if c.as_ref().is_none_or(|(t, _)| t.elapsed().as_millis() >= 1000) {
        *c = Some((std::time::Instant::now(), sources()));
    }
    c.as_ref().unwrap().1.clone()
}

/// In KB_CHANNEL: the keyboard plays the app's own sound (the Mellotron sound picked in Sound), not the FM-1.
pub const APP_SOUND: u8 = 100;
pub static KB_CHANNEL: Mutex<std::collections::BTreeMap<String, u8>> = Mutex::new(std::collections::BTreeMap::new());

/// The keyboard a note was last played on (its port): the panel and the spyglass follow it.
pub static LAST_PLAYED: Mutex<Option<String>> = Mutex::new(None);
/// When a note was last played on each keyboard (its port): both panels show while two were played lately.
pub static PLAYED_AT: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(Vec::new());

/// What each keyboard is doing now, for the spyglass's first line: its notes held and when it was last touched.
struct Hand {
    port: String,
    parser: Parser,
    played: Played,
    at: std::time::Instant,
}
static HANDS: Mutex<Vec<Hand>> = Mutex::new(Vec::new());
/// Not ports: the FM-1's own keys and the keyboard on the screen (translated when shown).
pub const FM1_KEYS: &str = "FM-1's own keys";
pub const SCREEN_KEYS: &str = "Keyboard on the screen";
/// A keyboard let go counts as playing this long (staccato, a change of chord), then only the others do.
const LINGER: std::time::Duration = std::time::Duration::from_millis(1200);

/// A key played, with its time: for the band's recording (chords.rs), while TAP is on (Some).
#[derive(Clone, Copy, Debug)]
pub struct Tap { pub at: std::time::Instant, pub fm1: bool, pub on: bool, pub channel: u8, pub note: u8, pub vel: u8 }
pub static TAP: Mutex<Option<Vec<Tap>>> = Mutex::new(None);

/// Notes played on `port`: the spyglass's first line follows them. True: a key went down or up.
pub fn hand(port: &str, bytes: &[u8]) -> bool {
    let mut hands = HANDS.lock().unwrap();
    let i = hands.iter().position(|h| h.port == port).unwrap_or_else(|| {
        hands.push(Hand { port: port.to_string(), parser: Parser::default(), played: Played::default(), at: std::time::Instant::now() - LINGER });
        hands.len() - 1
    });
    let h = &mut hands[i];
    let before = (h.played.note_ons, h.played.down);
    h.parser.feed(bytes, &mut h.played);
    let moved = before != (h.played.note_ons, h.played.down);
    if moved {
        h.at = std::time::Instant::now();
        if let Some(tap) = TAP.lock().unwrap().as_mut() {
            for n in 0..128u8 {
                let (was, now) = (before.1[n as usize], h.played.down[n as usize]);
                if was != now && tap.len() < 4096 { tap.push(Tap { at: h.at, fm1: port == FM1_KEYS, on: now, channel: h.parser.status & 15, note: n, vel: h.played.last_velocity.max(1) }); }
            }
        }
    }
    moved
}

/// A keyboard unplugged or closed: it isn't playing any more.
pub fn hand_gone(port: &str) {
    HANDS.lock().unwrap().retain(|h| h.port != port);
}

/// The ones being played now, first plugged first. The FM-1's own notes count only while no keyboard plays (it can send
/// back the notes it gets).
fn hands_on() -> Vec<String> {
    let hands = HANDS.lock().unwrap();
    let mut on: Vec<String> = hands.iter().filter(|h| h.played.down.contains(&true) || h.at.elapsed() < LINGER).map(|h| h.port.clone()).collect();
    if on.iter().any(|p| p != FM1_KEYS) {
        on.retain(|p| p != FM1_KEYS);
    }
    on.sort_by_key(|p| (p.contains(" #"), p.clone())); // ("… MK3 (" before "… MK3 #2 (")
    on
}

/// The keyboard or keyboards being played right now ("Keystation 49 MK3 #2", "Keystation 49 MK3 #1 + #2"); nobody
/// playing: the last ones that did. None until a key is played.
pub fn playing_line() -> Option<String> {
    static LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let here = plugged_in();
    let fm1 = crate::lookout::FM1_HERE.load(std::sync::atomic::Ordering::Relaxed);
    let there = |p: &String| if p == FM1_KEYS { fm1 } else { p == SCREEN_KEYS || here.contains(p) }; // (unplugged with a key down)
    let on: Vec<String> = hands_on().into_iter().filter(|p| there(p)).collect();
    let mut last = LAST.lock().unwrap();
    if !on.is_empty() {
        *last = on;
    }
    last.retain(there);
    (!last.is_empty()).then(|| join(&last, &here))
}

/// A keyboard's name as shown: without its port; "#1" too while there is a "#2" of the same model.
pub fn shown(port: &str, here: &[String]) -> String {
    for own in [FM1_KEYS, SCREEN_KEYS] {
        if port == own {
            return crate::i18n::tr(own).to_string();
        }
    }
    let name = |p: &str| p.split(" (").next().unwrap_or(p).replace(" MIDI", "");
    let n = name(port);
    if here.iter().any(|h| name(h).strip_prefix(n.as_str()).is_some_and(|r| r.starts_with(" #"))) { format!("{n} #1") } else { n }
}

/// Their names together; of one model, the name once: "Keystation 49 MK3 #1 + #2".
fn join(ports: &[String], here: &[String]) -> String {
    let mut out = String::new();
    let mut model = String::new();
    for n in ports.iter().map(|p| shown(p, here)) {
        let (m, k) = n.rsplit_once(" #").unwrap_or((&n, ""));
        if out.is_empty() {
            out = n.clone();
        } else if !k.is_empty() && m == model {
            out += &format!(" + #{k}");
        } else {
            out += &format!(" + {n}");
        }
        model = m.to_string();
    }
    out
}

/// A note-on (velocity above 0) in these bytes (running status followed).
fn has_note_on(m: &[u8]) -> bool {
    let (mut status, mut i) = (0u8, 0usize);
    while i < m.len() {
        let b = m[i];
        if b >= 0xf8 { i += 1; continue; }
        if b >= 0x80 { status = b; i += 1; continue; }
        if status & 0xf0 == 0x90 && i + 1 < m.len() && m[i + 1] > 0 { return true; }
        i += if matches!(status & 0xf0, 0xc0 | 0xd0) { 1 } else { 2 };
    }
    false
}

/// A keyboard's input, passed on to the FM-1 (`out`) and into `played`.
pub struct Keys {
    pub name: String,
    _input: MidiInputConnection<()>,
    /// A Keystation's transport buttons, on a port of their own (shown, not passed on).
    _transport: Option<MidiInputConnection<()>>,
}

impl Keys {
    /// `out`: where the notes go, the FM-1's link while there is one (None: the spyglass still shows them).
    /// `main`: the keyboard the panel shows first; the panel then follows the one last played (LAST_PLAYED).
    pub fn open(name: &str, out: Arc<Mutex<Option<Arc<Mutex<crate::wifi::Out>>>>>, played: Arc<Mutex<Played>>, channel: u8, ctx: eframe::egui::Context, main: bool) -> Option<Keys> {
        hand_gone(name); // (opened afresh: nothing held)
        let mut input = MidiInput::new(APP_NAME).ok()?;
        input.ignore(Ignore::None); // clock goes through too
        let port = ports(&input).into_iter().find(|(n, _)| n == name)?.1;
        if main {
            crate::controls::opened(name);
        }
        let show = ctx.clone();
        let (mut filter, mut parser, mut shift) = (Filter::default(), Parser::default(), Shift::default());
        // its name for the spyglass ("Keystation 49 MK3 (USB MIDI)" -> "Keystation 49 MK3")
        let keyboard = name.split(" (").next().unwrap_or(name).to_string();
        let port_name = name.to_string();
        let port_t = name.to_string();
        let connection = input
            .connect(
                &port,
                "FM-1 Big Screen keys",
                move |_, bytes, _| {
                    if hand(&port_name, bytes) {
                        ctx.request_repaint_after(LINGER + std::time::Duration::from_millis(50)); // (the spyglass's first line, once it's let go)
                    }
                    if has_note_on(bytes) {
                        {
                            let mut at = PLAYED_AT.lock().unwrap();
                            at.retain(|(n, _)| *n != port_name);
                            at.push((port_name.clone(), std::time::Instant::now()));
                        }
                        let mut last = LAST_PLAYED.lock().unwrap();
                        if last.as_deref() != Some(port_name.as_str()) {
                            *last = Some(port_name.clone());
                            ctx.request_repaint(); // (the panel and the spyglass change to this keyboard)
                        }
                    }
                    // its knobs and sliders show on the panel while the panel shows this keyboard
                    if crate::controls::feed_port(&port_name, bytes, false) {
                        ctx.request_repaint();
                    }
                    let own = KB_CHANNEL.lock().unwrap().get(&port_name).copied();
                    let app_only = own == Some(APP_SOUND);
                    let own = own.filter(|&c| c != APP_SOUND);
                    let ch = own.unwrap_or(channel);
                    let pass = filter.pass(bytes, ch);
                    // (where the FM-1's own keys play: its OCT- / OCT+; not for a keyboard playing an app sound)
                    let pass = if app_only { pass } else { shift.apply(&pass, FM1_OCTAVE.load(std::sync::atomic::Ordering::Relaxed)) };
                    if pass.is_empty() {
                        return;
                    }
                    // With the Mellotron on, the keyboard's notes play it instead of the FM-1 (the FM-1's own sound, a
                    // piano say, played under the Mellotron); everything else (knobs, pedal) still goes to the FM-1.
                    // the notes go to the FM-1 too unless it's turned down ("only the Mellotron": its FM-1 light is dark)
                    // (a keyboard with its own FM-1 track picked on the bar always plays that track, Mellotron or not)
                    let to_fm1 = if app_only || own.is_none() && crate::mellotron::is_on() && crate::FM1_DOWN.load(std::sync::atomic::Ordering::Relaxed) { without_notes(&pass) } else { pass.clone() };
                    let fm1 = out.lock().unwrap().clone();
                    if !to_fm1.is_empty() {
                        if let Some(o) = &fm1 {
                            let _ = o.lock().unwrap().send(&to_fm1);
                        }
                    }
                    // The Lookout: the synths found play it too; with none of them and no FM-1, the AIK Piano
                    crate::lookout::others(&pass, fm1.is_some());
                    parser.feed(&pass, &mut played.lock().unwrap());
                    if own.is_none() {
                        crate::mellotron::feed_keys(&keyboard, &pass); // and the Mellotron, when it's on
                        crate::sampler::feed(&pass); // and the Sampler, while it's open
                    }
                    ctx.request_repaint(); // the spyglass
                },
                (),
            )
            .ok()?;
        let transport = crate::controls::transport_of(name, &sources()).and_then(|t| {
            let input = MidiInput::new(APP_NAME).ok()?;
            let port = ports(&input).into_iter().find(|(n, _)| *n == t)?.1;
            input.connect(&port, "FM-1 Big Screen transport", move |_, bytes, _| {
                if crate::controls::feed_port(&port_t, bytes, true) {
                    show.request_repaint();
                }
            }, ()).ok()
        });
        Some(Keys { name: name.to_string(), _input: connection, _transport: transport })
    }
}

/// `m` without its Note On and Note Off messages (running status followed: notes sent as one status byte and several
/// pairs go too); everything else passes as it is.
fn without_notes(m: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(m.len());
    let mut status = 0u8;
    for &b in m {
        if b >= 0xf8 {
            out.push(b); // clock and the like
        } else if b >= 0x80 {
            status = b;
            if !matches!(b & 0xf0, 0x80 | 0x90) {
                out.push(b);
            }
        } else if !matches!(status & 0xf0, 0x80 | 0x90) {
            out.push(b);
        }
    }
    out
}

/// All notes off on every channel, so nothing hangs when the keyboard goes mid-note.
pub fn silence(out: &Mutex<crate::wifi::Out>) {
    let mut out = out.lock().unwrap();
    for ch in 0..16u8 {
        let _ = out.send(&[0xB0 | ch, 123, 0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_notes_on_channel_one_and_drops_sysex() {
        let mut f = Filter::default();
        // A Keystation on channel 13; a SysEx in the middle; clock inside it still goes.
        assert_eq!(f.pass(&[0x9C, 60, 100], 1), vec![0x90, 60, 100]);
        assert_eq!(f.pass(&[0x9C, 60, 100], 3), vec![0x92, 60, 100]); // ChoralRoot's MIDI Keys on 3
        assert_eq!(f.pass(&[0x9C, 60, 100], 0), vec![0x9C, 60, 100]);
        assert_eq!(f.pass(&[0xF0, 0x7D, 0xF8, 1, 2, 0xF7, 0x8C, 60, 0], 1), vec![0xF8, 0x80, 60, 0]);
    }

    #[test]
    fn notes_follow_the_fm1s_octave_and_let_go_where_they_were_played() {
        let mut s = super::Shift::default();
        assert_eq!(s.apply(&[0x90, 60, 100], 1), vec![0x90, 72, 100]);
        assert_eq!(s.apply(&[0x90, 64, 90, 67, 90], -1), vec![0x90, 52, 90, 55, 90]); // running status
        assert_eq!(s.apply(&[0x80, 60, 0], 0), vec![0x80, 72, 0]); // OCT moved while it was held
        assert_eq!(s.apply(&[0x90, 64, 0], 2), vec![0x90, 52, 0]); // note on, velocity 0: a let-go
        assert_eq!(s.apply(&[0xB0, 64, 127, 0xF8], 3), vec![0xB0, 64, 127, 0xF8]); // the pedal and the clock as they are
        assert_eq!(s.apply(&[0x90, 120, 80], 3), vec![0x90, 127, 80]);
    }

    #[test]
    fn octave_counts_clicks_and_follows_the_lights() {
        use std::sync::atomic::Ordering::Relaxed;
        super::FM1_OCTAVE.store(0, Relaxed);
        *super::OCT_CLICKED.lock().unwrap() = None;
        super::octave_lights(2);
        assert_eq!(super::FM1_OCTAVE.load(Relaxed), 1); // OCT+ lit on the FM-1
        super::octave_lights(0);
        assert_eq!(super::FM1_OCTAVE.load(Relaxed), 0);
        for _ in 0..4 {
            super::octave_button(1, true);
            super::octave_button(1, false);
        }
        assert_eq!(super::FM1_OCTAVE.load(Relaxed), 3); // as far as SLOOP goes
        super::octave_lights(2);
        assert_eq!(super::FM1_OCTAVE.load(Relaxed), 3); // the light agrees
        super::octave_button(0, true);
        super::octave_button(1, true);
        assert_eq!(super::FM1_OCTAVE.load(Relaxed), 0); // both: back to none
        super::octave_button(0, false);
        super::octave_button(1, false);
    }

    #[test]
    fn picks_the_keyboard_first() {
        let ports = ["IAC Driver Bus 1", "AIR 192 6", "Keystation 49 MK3 (USB MIDI)", "Keystation 49 MK3 (Transport)"].map(String::from);
        assert_eq!(keyboard_first(&ports).as_deref(), Some("Keystation 49 MK3 (USB MIDI)"));
        assert_eq!(keyboard_first(&["AIR 192 6".to_string()]).as_deref(), Some("AIR 192 6"));
    }

    #[test]
    fn tracks_notes_and_chords() {
        let (mut p, mut played) = (Parser::default(), Played::default());
        p.feed(&[0x90, 60, 90, 64, 90, 67, 90], &mut played); // running status
        assert_eq!(played.keys_down(), vec![60, 64, 67]);
        assert_eq!(played.last_note, Some(67));
        assert_eq!(played.velocity(), None); // all the same so far
        p.feed(&[0x80, 64, 0, 0x90, 72, 40], &mut played);
        assert_eq!(played.keys_down(), vec![60, 67, 72]);
        assert_eq!(played.velocity(), Some(40));
        // The FM-1's screen (SysEx) in between changes nothing.
        p.feed(&[0xF0, 0x7D, b'F', b'S', 1, 0, 0, 0xF7], &mut played);
        assert_eq!(played.note_ons, 4);
    }

    #[test]
    fn with_the_mellotron_on_only_notes_stay_off_the_fm1() {
        // notes (one with running status), a sustain pedal, clock, a program change
        let m = [0x90, 60, 90, 64, 90, 0xb0, 64, 127, 0xf8, 0x80, 60, 0, 0xc0, 5];
        assert_eq!(without_notes(&m), vec![0xb0, 64, 127, 0xf8, 0xc0, 5]);
    }
}

#[cfg(test)]
mod others_tests {
    use super::others;
    #[test]
    fn the_first_line_says_who_plays() {
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (a, b, m) = ("Keystation 49 MK3 (USB MIDI)", "Keystation 49 MK3 #2 (USB MIDI)", "Minilab3 MIDI");
        let here = s(&[a, b, m]);
        assert_eq!(super::join(&s(&[a]), &here), "Keystation 49 MK3 #1");
        assert_eq!(super::join(&s(&[b]), &here), "Keystation 49 MK3 #2");
        assert_eq!(super::join(&s(&[b, a]), &here), "Keystation 49 MK3 #2 + #1");
        assert_eq!(super::join(&s(&[a, m]), &here), "Keystation 49 MK3 #1 + Minilab3");
        assert_eq!(super::join(&s(&[a]), &s(&[a, m])), "Keystation 49 MK3"); // no twin: no number
        // who has keys down: one, both, then the other one alone once the first was let go a while ago
        assert!(super::hand(b, &[0x90, 60, 90]));
        assert_eq!(super::hands_on(), [b]);
        super::hand(a, &[0x90, 40, 90]);
        assert_eq!(super::hands_on().len(), 2);
        assert!(super::hand(b, &[0x80, 60, 0]));
        assert!(!super::hand(b, &[0xb0, 1, 5])); // (a slider is not playing)
        std::thread::sleep(super::LINGER);
        assert_eq!(super::hands_on(), [a]);
        super::hand(super::FM1_KEYS, &[0x90, 40, 90]); // the FM-1 sending the note back
        assert_eq!(super::hands_on(), [a]);
        super::hand_gone(a);
        assert_eq!(super::hands_on(), [super::FM1_KEYS]);
        super::hand_gone(super::FM1_KEYS);
    }

    #[test]
    fn two_of_one_model() {
        let p = |l: &[(&str, &str)]| l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let (a, at) = (("a", "Keystation 49 MK3 (USB MIDI)"), ("at", "Keystation 49 MK3 (Transport)"));
        let (b, bt) = (("b", a.1), ("bt", at.1));
        let mut g = Vec::new();
        assert_eq!(super::number(&mut g, &p(&[a, at])), [a.1, at.1]); // one alone: its name as it is
        let two = super::number(&mut g, &p(&[b, bt, a, at]));          // a second one, listed first: the first keeps its name
        assert_eq!(two, ["Keystation 49 MK3 #2 (USB MIDI)", "Keystation 49 MK3 #2 (Transport)", a.1, at.1]);
        assert_eq!(others(&two, Some(a.1)), [two[0].clone()]);         // both play
        assert_eq!(others(&two, Some(&two[0])), [a.1.to_string()]);
        assert_eq!(crate::controls::transport_of(a.1, &two).as_deref(), Some(at.1)); // each its own buttons
        assert_eq!(crate::controls::transport_of(&two[0], &two).as_deref(), Some(two[1].as_str()));
        assert_eq!(super::number(&mut g, &p(&[b, bt])), two[..2]);     // the first unplugged: the second is still #2
        assert_eq!(super::number(&mut g, &p(&[a, at, b, bt])), [a.1, at.1, two[0].as_str(), two[1].as_str()]);
        assert_eq!(super::number(&mut g, &p(&[("m", "Minilab3 MIDI"), ("n", "Minilab3 MIDI")])), ["Minilab3 MIDI", "Minilab3 MIDI #2"]);
    }

    #[test]
    fn both_keyboards() {
        let n: Vec<String> = ["IAC Driver Bus 1", "AIR 192 6", "Minilab3 MIDI", "Minilab3 DIN THRU", "Minilab3 MCU/HUI", "Minilab3 ALV",
            "Keystation 49 MK3 (USB MIDI)", "Keystation 49 MK3 (Transport)"].iter().map(|s| s.to_string()).collect();
        assert_eq!(others(&n, Some("Minilab3 MIDI")), vec!["Keystation 49 MK3 (USB MIDI)".to_string()]);
        assert_eq!(others(&n, Some("Keystation 49 MK3 (USB MIDI)")), vec!["Minilab3 MIDI".to_string()]);
        assert!(super::has_note_on(&[0x90, 60, 100]));
        assert!(!super::has_note_on(&[0x90, 60, 0]));
        assert!(super::has_note_on(&[0xb0, 1, 5, 0x91, 62, 9]));
        assert!(!super::has_note_on(&[0xb0, 1, 5, 7, 9]));
    }
}

/// A keyboard just plugged in shows at once: its panel comes up (as if just played), without waiting for a key.
/// (The keyboards there when the app opened don't count.)
pub fn notice_plugged(sources: &[String]) {
    static SEEN: Mutex<Option<Vec<String>>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap();
    if let Some(before) = seen.as_ref() {
        for n in sources.iter().filter(|n| !before.contains(n)) {
            let mut at = PLAYED_AT.lock().unwrap();
            at.retain(|(m, _)| m != n);
            at.push((n.clone(), std::time::Instant::now()));
            *LAST_PLAYED.lock().unwrap() = Some(n.clone());
        }
    }
    *seen = Some(sources.to_vec());
}
