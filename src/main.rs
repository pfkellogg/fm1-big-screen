#![cfg_attr(windows, windows_subsystem = "windows")] // no console window on Windows
//! FM-1 Big Screen: the M-VAVE FM-1's screen, big, on the Mac.
//!
//! With the FM-1 Big Screen firmware, the FM-1 sends its screen over its USB MIDI connection
//! while this app keeps asking for it (see screen.rs). It's drawn as large as the window allows,
//! pixel-sharp, in colour or in high-contrast looks for reading. The buttons hide after a few
//! seconds so the screen is as big as it can be: move the mouse to bring them back.
//! Keys plays the FM-1 from a keyboard through the app, and the spyglass beside the screen shows
//! what's played (keys.rs, glass.rs), as in FM-1 Big Screen + Spyglass on Android.

mod bigscreen2;
mod proslider;
mod birds;
mod chord;
mod chords;
mod chords_demo;
mod band;
mod filmstrip;
mod line;
mod mix;
mod analyze;
mod train;
mod melody;
mod controls;
mod debug;
mod debugui;
mod double;
mod juno;
mod shimmer;
mod taj;
mod leslie;
mod melancholy;
mod studio;
mod tube;
mod guitar;
mod tapeecho;
mod sieve;
mod sampler;
mod unleash;
mod dogwhistle;
mod bbd;
mod megafm;
mod orchestra;
mod brass;
mod fm1base;
mod glass;
mod glyphs;
mod i18n;
mod install;
mod keys;
mod lookout;
mod announce;
mod knobs;
mod listen;
mod mellotron;
mod pitch;
mod rich;
mod scope;
mod spectrum;
mod shuttle;
mod screen;
mod fit;
mod rack;
mod tiles;
mod shelf;
mod au;
mod slotfx;
mod slots;
mod shrubknobs;
mod shrubpages;
mod duskslots;
mod shrubslots;
mod smooth;
mod sweeten;
mod voicefx;
mod tour;
mod macros;
mod speak;
mod voice;
mod wifi;
mod staff;
mod usbname;
mod volclamp;
#[cfg(target_os = "macos")]
mod reopen;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Align2, Color32, ColorImage, FontId, Pos2, Rect, TextureHandle, TextureOptions};
use midir::{Ignore, MidiInput, MidiOutput};
use serde_json::{json, Value};
use i18n::{tr, trf};

use screen::{Screen, ASK_INFO, SIZE};

#[cfg(not(feature = "debugger"))]
const APP_NAME: &str = "FM-1 Big Screen";
#[cfg(feature = "debugger")]
const APP_NAME: &str = "FM-1 Debugger";
/// Firmwares whose authors built Big Screen in themselves (no Key Lights to send, nothing newer of ours to get): never
/// "the older Big Screen". SHRUB (Steve Duda, Xfer Records).
const OWN_BIG_SCREEN: [&str; 1] = ["FM-1_901"];
/// Settings stay in the folder named for the app's old name, FM-1 Mirror, so nothing is lost.
pub(crate) const SETTINGS_DIR: &str = "FM-1 Mirror";
/// How long the buttons stay after the mouse last moved.
const BAR_FOR: Duration = Duration::from_secs(4);
/// How often to say hello (the FM-1 stops sending three seconds after the last one).
const HELLO_EVERY: Duration = Duration::from_millis(900);

/// How Mute FM-1 silences the FM-1's own speaker and headphones (App::mute_way).
#[derive(Clone, Copy, PartialEq, Debug)]
enum MuteWay {
    /// The firmware's own mute (fm1-base's mirror, version 7).
    Own,
    /// MASTER to 0: our Big Screen builds take it (SLOOP's then keeps the USB sound full by itself).
    Master,
    /// SHRUB: a setting on the FM-1 (SPK OFF); the app shows the steps.
    Shrub,
    None,
}

/// `mirror`: fm1-base's own screen mirror (its USB sound follows MASTER, so MASTER is no mute); `panel`: it takes our knobs.
fn mute_way(mirror: bool, shrub: bool, panel: bool) -> MuteWay {
    match (mirror, shrub, panel) {
        (_, true, _) => MuteWay::Shrub,
        (true, ..) => MuteWay::None,
        (_, _, true) => MuteWay::Master,
        _ => MuteWay::None,
    }
}

const SHRUB_MUTE: &str = "SHRUB: press GLO three times, SELECT to PORTS, ALGORITHM to USB LEVEL, any knob to SPK OFF. Keep MASTER up: it sets the level over USB";

/// Wanted: the FM-1's own sound turned down while the Mellotron plays (the hello thread sends it, and sends it back up
/// when this goes false or the link is dropped).
pub(crate) static FM1_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Send "back up" once even if this app didn't turn it down (another app, the tablet's, may have): "No", or the
/// Mellotron off, means the FM-1's own sound is wanted.
static FM1_UP_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The FM-1's own sound down (0) or back up (127): CC 11, EXPRESSION, on all 16 channels. SLOOP (2.7.1+) takes it as a
/// gain over every track's LEVEL that isn't saved with the song, so nothing in a project changes and a restart is full
/// again; firmware that doesn't know it ignores it.
/// (One message at a time: Windows' MIDI takes a short message per send.)
fn send_fm1_volume(out: &mut wifi::Out, up: bool) -> bool {
    (0..16u8).all(|ch| out.send(&[0xb0 | ch, 11, if up { 127 } else { 0 }]).is_ok())
}
/// Nothing from the FM-1 this long after connecting: it isn't sending its screen.
const QUIET: Duration = Duration::from_secs(4);
/// The floating spyglass: room around the eyepiece in its window, and its smallest and largest size.
const FLOAT_PAD: f32 = 14.0;
const FLOAT_SIZES: (f32, f32) = (140.0, 900.0);

/// The spyglass in a window of its own. It keeps its own state and repaints on its own: macOS stops
/// redrawing FM-1 Big Screen's window behind others, and the spyglass has to keep going then.
struct Float {
    glass: glass::Glass,
    size: f32,
    /// Where its window is on the desktop.
    at: Option<Pos2>,
    /// Its window was closed.
    close: bool,
    /// Moved or resized since the settings were saved.
    dirty: bool,
}

/// Which pixels belong to a filled area: within 4 pixels of a spot whose 9x9 neighbourhood is more than 60% drawn
/// (anything brighter than the black background, dark dotted shading included). Text strokes on black never get that
/// full; a picture, a panel or a dotted background does, and so do its edges.
fn picture_mask(px: &[u16], side: usize) -> Vec<bool> {
    const R: usize = 4;
    let ink: Vec<u32> = px
        .iter()
        .map(|&c| {
            let [r, g, b] = screen::rgb(c);
            u32::from(0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 0.03 * 255.0)
        })
        .collect();
    // Counts in each pixel's (2R+1)^2 neighbourhood (clipped at the edges), by a summed-area table.
    let window = |v: &[u32]| -> Vec<(u32, u32)> {
        let w = side + 1;
        let mut sat = vec![0u32; w * w];
        for y in 0..side {
            for x in 0..side {
                sat[(y + 1) * w + x + 1] = v[y * side + x] + sat[y * w + x + 1] + sat[(y + 1) * w + x] - sat[y * w + x];
            }
        }
        let mut out = Vec::with_capacity(side * side);
        for y in 0..side {
            let (y0, y1) = (y.saturating_sub(R), (y + R + 1).min(side));
            for x in 0..side {
                let (x0, x1) = (x.saturating_sub(R), (x + R + 1).min(side));
                let n = sat[y1 * w + x1] + sat[y0 * w + x0] - sat[y0 * w + x1] - sat[y1 * w + x0];
                out.push((n, ((y1 - y0) * (x1 - x0)) as u32));
            }
        }
        out
    };
    let core: Vec<u32> = window(&ink).into_iter().map(|(n, area)| u32::from(n * 10 > area * 6)).collect();
    window(&core).into_iter().map(|(n, _)| n > 0).collect()
}

/// At or below this brightness (0..1) a pixel is background to Bright color: never lifted.
const NEAR_BLACK: f32 = 0.06;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Color,
    Bright,
    Yellow,
    White,
    Inverted,
}

impl Look {
    const ALL: [Look; 5] = [Look::Color, Look::Bright, Look::Yellow, Look::White, Look::Inverted];

    fn name(self) -> &'static str {
        match self {
            Look::Color => tr("Color"),
            Look::Bright => tr("Bright color"),
            Look::Yellow => tr("Yellow on black"),
            Look::White => tr("White on black"),
            Look::Inverted => tr("Black on white"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Look::Color => "color",
            Look::Bright => "bright",
            Look::Yellow => "yellow",
            Look::White => "white",
            Look::Inverted => "inverted",
        }
    }

    /// The whole screen in this look. Bright color lifts only thin things on a dark background (text, lines): what
    /// lies in or next to a filled area (a picture, a panel, a dotted background) keeps its own colours, so a
    /// firmware's pictures (Erik37's piano) aren't washed out.
    fn paint_all(self, px: &[u16], side: usize) -> Vec<Color32> {
        if self != Look::Bright {
            return px.iter().map(|&c| self.paint(c)).collect();
        }
        let near = picture_mask(px, side);
        px.iter()
            .zip(near)
            .map(|(&c, pic)| if pic { Look::Color.paint(c) } else { self.paint(c) })
            .collect()
    }

    fn paint(self, c: u16) -> Color32 {
        let [r, g, b] = screen::rgb(c);
        let luma = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
        // The FM-1 draws light text on black: lift anything that isn't background to full strength.
        let lit = |v: f32| ((v * 1.6).min(1.0) * 255.0) as u8;
        match self {
            Look::Color => Color32::from_rgb(r, g, b),
            // A near-black (a graph's dark fill, a faint grid: PERF-1's filter page is 0,8,8) is background, not
            // text: keep it as it is. Lifted, it turned the empty part of PERF-1's graphs light grey.
            Look::Bright if luma <= NEAR_BLACK => Color32::from_rgb(r, g, b),
            Look::Bright => {
                // Brighter, and any colour that isn't the black background up to at least 80%
                // brightness, keeping its hue: a dark purple on black becomes a light lilac.
                let k = |v: u8| (v as f32 * 1.6).min(255.0);
                let (r, g, b) = (k(r), k(g), k(b));
                let l = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
                let t = if l > 0.03 && l < 0.8 { (0.8 - l) / (1.0 - l) } else { 0.0 };
                let up = |v: f32| (v + (255.0 - v) * t) as u8;
                Color32::from_rgb(up(r), up(g), up(b))
            }
            Look::Yellow => {
                let l = lit(luma);
                Color32::from_rgb(l, l, 0)
            }
            Look::White => {
                let l = lit(luma);
                Color32::from_rgb(l, l, l)
            }
            Look::Inverted => {
                let l = 255 - lit(luma);
                Color32::from_rgb(l, l, l)
            }
        }
    }
}

#[derive(Default)]
struct Shared {
    screen: Screen,
    /// When the last screen message came, and whether there's a new one to show.
    last: Option<Instant>,
    changed: bool,
    /// What the FM-1 said it is when asked ("FM-1_015", "FM-1_8000014"…).
    identity: Option<String>,
    /// A SHRUB page header seen on its screen (shrubpages.rs): SHRUB doesn't answer "what are you?", so this is how
    /// it's known (its button lights, its macros).
    shrub_seen: bool,
    /// The firmware build it reports (updater capability), to offer a newer Big Screen.
    build: Option<String>,
    /// What a Felucca-family firmware says it is ("FELUCCA SLOOP 2.8.4"): its USB name may only say "Felucca".
    firmware: Option<String>,
    /// The sound playing, when the firmware says it ("T1 FM6 ICE BELL"): shown after "FM-1" on top.
    sound: Option<String>,
    /// Big Screen version 2 (konsumer's): the frame being put together, shown whole.
    v2: bigscreen2::Viewer,
    /// Key Lights: the FM-1's lit keys and buttons, when its firmware sends them (knobs.rs).
    lights: Option<knobs::Lights>,
    /// When the SHRUB page's button was last worked out (shrubpages.rs): at most twice a second besides each header row.
    shrub_looked: Option<Instant>,
    /// The v2 panel's knob names and values (knobs.rs knob_label), when the firmware sends them.
    knob_labels: [Option<(String, String)>; 8],
    /// The v2 panel: real knob clicks turned by hand not drawn yet (0..6), and the real MASTER's last place.
    real_turns: [i32; 7],
    real_master: Option<u16>,
    /// When its PLAY button was last seen lit: it blinks on each beat while it plays.
    play_lit: Option<Instant>,
    /// When this link's screen first came: a screen with no Key Lights a few seconds later is the older, screen-only
    /// Big Screen (stale: its new version has Big Knobs and Key Lights).
    screen_since: Option<Instant>,
    /// Our Big Screen builds that dim the FM-1's screen: its level (4..16) from F0 7D 'F' 'S' 0B level F7, when it answered.
    fs_bright: Option<u8>,
    /// How often, and when last, the app asked that build for its brightness (it stops after a few unanswered).
    fs_bright_asked: (u8, Option<Instant>),
    /// Volume Clamping (volclamp.rs), when the firmware answered: `Some(None)` OFF, `Some(Some(p))` clamped at p %.
    /// `None`: no answer (another firmware): no control.
    vol_clamp: Option<Option<u8>>,
    /// How often, and when last, the app asked for it (it stops after a few unanswered).
    vol_clamp_asked: (u8, Option<Instant>),
}

/// The FM-1's MIDI ports (USB or Bluetooth), open both ways.
struct Link {
    name: String,
    /// Its MIDI port in (or, Windows' FM-1 over Wi-Fi, the Wi-Fi: wifi.rs).
    _input: wifi::In,
    /// Shared by the hellos and Keys.
    out: Arc<Mutex<wifi::Out>>,
    opened: Instant,
    /// Stops the hello thread when the link is dropped.
    stop: Arc<std::sync::atomic::AtomicBool>,
    /// Set by the hello thread when the FM-1 has gone away.
    lost: Arc<std::sync::atomic::AtomicBool>,
    /// Its fm1-base mirror, if it speaks that one (this FM-1's own: several FM-1s can be linked at once).
    fb: Arc<fm1base::State>,
    /// The notes played on this FM-1's own keys (its spyglass in Side by side).
    played: Arc<Mutex<keys::Played>>,
    /// This is the FM-1 picked: its notes also go to the app's (the main spyglass, Key Lights, the Keystation's).
    picked: Arc<std::sync::atomic::AtomicBool>,
    /// The v2 panel caps its firmware gave in INFO (bigscreen2::CAP_*; 0 while it speaks version 1).
    caps: Arc<std::sync::atomic::AtomicU8>,
    /// The FM-1 over Wi-Fi (wifi.rs): the ports' generation it was opened on.
    wifi_gen: Option<u32>,
}

/// The FM-1's keys on the app's strip go out as plain notes (channel 1) instead of remote key presses: SHRUB takes
/// remote buttons and knobs but not remote keys, and plays notes on channel 1 like the FM-1's own keys.
static KEYS_AS_NOTES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The note a strip key plays: key 0 is F3 (53), moved by the FM-1's octave (OCT- / OCT+).
fn strip_key_note(k: u8, octave: i8) -> u8 {
    (53 + k as i32 + 12 * octave as i32).clamp(0, 127) as u8
}

impl Link {
    /// Presses (or lets go of) an FM-1 button or key: a remote press, or for a key on SHRUB a plain note.
    fn press(&self, id: u8, down: bool) {
        if id >= 14 {
            if down {
                birds::key(id - 14);
            }
            if KEYS_AS_NOTES.load(std::sync::atomic::Ordering::Relaxed) {
                let n = strip_key_note(id - 14, keys::FM1_OCTAVE.load(std::sync::atomic::Ordering::Relaxed));
                let m = if down { [0x90, n, 100] } else { [0x80, n, 0] };
                let _ = self.out.lock().unwrap().send(&m);
                return;
            }
        }
        self.send_remote(&knobs::press(id, down), |p| p.press(id, down));
    }

    /// Sends a Big Knobs / Key Lights command: through fm1-base's remote when this FM-1 speaks it, as it is otherwise.
    fn send_remote(&self, plain: &[u8], remote: impl FnOnce(&mut fm1base::Remote)) {
        if self.fb.is_active() {
            let mut panel = self.fb.panel.lock().unwrap();
            remote(&mut panel);
            if let Some(c) = panel.console() {              // keys: also through the console (fm1base.rs Remote)
                let _ = self.out.lock().unwrap().send(&c);
            }
            if let Some(f) = panel.next() {
                if debug::check(&self.name, debug::Dir::Out, &f, "app window", false) {
                    let _ = self.out.lock().unwrap().send(&f);
                }
            }
        } else {
            // a firmware with the v2 panel takes the same bytes as 'B' 'S'
            let v2 = self.caps.load(std::sync::atomic::Ordering::Relaxed) & bigscreen2::CAP_PRESSES != 0;
            let m = if v2 { knobs::to_v2(plain) } else { plain.to_vec() };
            if debug::check(&self.name, debug::Dir::Out, &m, "app window", false) {
                let _ = self.out.lock().unwrap().send(&m);
            }
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Keeps asking the FM-1 for its screen about once a second (the whole screen the first time:
/// someone else may be keeping the mirror on), and after a couple of seconds which firmware
/// it runs and which build, one question at a time (its updater drops a second one sent
/// straight after). On a thread of its own: macOS stops redrawing a window that's hidden behind
/// others, and the FM-1 stops sending three seconds after the last hello.
/// Also asks the other way, Charles Vestal's mirror in fm1-base firmware (fm1base.rs): three times, between the other
/// questions; once it answers (`base`, set by the input), it's kept on every two seconds (it stops after six).
fn hellos(
    port: String,
    output: Arc<Mutex<wifi::Out>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    lost: Arc<std::sync::atomic::AtomicBool>,
    base: Arc<std::sync::atomic::AtomicBool>,
    v2_answers: Arc<std::sync::atomic::AtomicU32>,
    fb: Arc<fm1base::State>,
    caps: Arc<std::sync::atomic::AtomicU8>,
) {
    use std::sync::atomic::Ordering;
    // every message this thread sends goes past the debugger first (a breakpoint stops this thread right here)
    let send = |m: &[u8]| -> Result<(), midir::SendError> {
        if debug::check(&port, debug::Dir::Out, m, "hello thread", true) { output.lock().unwrap().send(m) } else { Ok(()) }
    };
    const BASE_ASK_AT: [u64; 3] = [1000, 5000, 6000]; // ms after opening: clear of the questions at 2, 3 and 4 s
    let opened = Instant::now();
    let (mut base_asked, mut base_at, mut missed_at) = (0usize, Instant::now(), Instant::now());
    let (mut asked_identity, mut asked_build, mut asked_info) = (false, false, false);
    let mut hello_at: Option<Instant> = None;
    // Big Screen version 2 first (konsumer's: whole frames, less to send); version 1 if the firmware doesn't answer.
    let mut asker = bigscreen2::Asker::default();
    let mut down_sent = false; // the FM-1 turned down on this link
    while !stop.load(Ordering::Relaxed) {
        let down = FM1_DOWN.load(Ordering::Relaxed);
        if !down && FM1_UP_ONCE.swap(false, Ordering::Relaxed) {
            down_sent = true; // (so it's sent below)
        }
        if down != down_sent {
            if send_fm1_volume(&mut output.lock().unwrap(), !down) {
                down_sent = down;
            }
        }
        if hello_at.is_none_or(|t| t.elapsed() >= asker.every(HELLO_EVERY)) {
            hello_at = Some(Instant::now());
            let hello = asker.next(v2_answers.load(Ordering::Relaxed));
            if asker.ver != 2 {
                caps.store(0, Ordering::Relaxed); // (speaking version 1, or asking again: no v2 panel)
            }
            if send(&hello).is_err() {
                lost.store(true, Ordering::Relaxed);
                return;
            }
        }
        if !asked_identity && opened.elapsed() > Duration::from_secs(2) {
            asked_identity = true;
            let _ = send(&install::frame(17, &[]));
        }
        if !asked_build && opened.elapsed() > Duration::from_secs(3) {
            asked_build = true;
            let _ = send(&install::frame(49, &[]));
        }
        if !asked_info && opened.elapsed() > Duration::from_secs(4) {
            asked_info = true;
            let _ = send(&ASK_INFO);
        }
        if base.load(Ordering::Relaxed) {
            // Big Knobs' turns still waiting for the last answer (fm1base.rs Remote)
            let next = fb.panel.lock().unwrap().next();
            if let Some(f) = next {
                let _ = send(&f);
            }
            if fb.missed.load(Ordering::Relaxed) && missed_at.elapsed() >= Duration::from_millis(700) {
                // a frame went missing on the way: the whole screen again (what the viewer has is skipped)
                fb.missed.store(false, Ordering::Relaxed);
                missed_at = Instant::now();
                base_at = Instant::now();
                let _ = send(&fm1base::request(2));
            } else if base_at.elapsed() >= Duration::from_secs(2) {
                base_at = Instant::now();
                // no picture yet (it said hello, but its screen stood still: only changes were coming): the whole
                // screen, until one comes; then on / keep-alive
                let none_yet = fb.last_seq.load(Ordering::Relaxed) == 256;
                let _ = send(&fm1base::request(if none_yet { 2 } else { 1 }));
            }
        } else if base_asked < BASE_ASK_AT.len() && opened.elapsed() > Duration::from_millis(BASE_ASK_AT[base_asked]) {
            base_asked += 1;
            base_at = Instant::now();
            let _ = send(&fm1base::request(2)); // on, and the whole screen
        } else if base_asked >= BASE_ASK_AT.len() && base_at.elapsed() >= Duration::from_secs(8) {
            // and now and then after: an FM-1 that gave its screen to another viewer for a while (a Wi-Fi one that
            // just went: its firmware keeps it 6 s) answers later
            base_at = Instant::now();
            let _ = send(&fm1base::request(2));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if down_sent {
        send_fm1_volume(&mut output.lock().unwrap(), true); // let go: the FM-1's own sound back up
    }
}

/// The FM-1's MIDI port: "FM1 Community" with Open firmware, "USB Composite Device" with the
/// original on a Mac (which has no mirror, but is worth recognising to say so). On Windows, close
/// other apps using the FM-1 first: there a MIDI port can only be open in one app at a time.
fn is_fm1(name: &str) -> bool {
    // FM1_ONLY_PORT (tests with a pretend FM-1, examples/clampsim.rs): that port alone, a real FM-1 left untouched
    if let Ok(only) = std::env::var("FM1_ONLY_PORT") {
        return name == only;
    }
    let n = name.to_lowercase();
    // Windows may list it as just "USB-Midi" (a keyboard's "… (USB MIDI)" doesn't count).
    // Its updater, waiting mid-update, may have a name of its own.
    let updater = ["felucca", "sloop", "clipper", "ota", "sinco"].iter().any(|h| n.contains(h));
    // The Felucca family names itself: JIANT FM "JIANT" (its updater "JIANT Update" is not one to mirror), ChoralRoot.
    let felucca = (n.contains("jiant") && !n.contains("update")) || n.contains("choralroot") || n.contains("splfm");   // (SPLFM-MINI1, by SPLNTR)
    (n.contains("fm1") || n.contains("fm-1") || is_smk(&n) || felucca || n.contains("usb composite") || n.starts_with("usb-midi") || n.starts_with("usb midi") || updater)
        && !n.contains("bridge")
}

/// The FM-1's bigger sisters: SMK-37 Pro / Elite, MKE-P37 ("M-VAVE SMK-37" with SHRUB, "Arctic Scream SMK-37"; identity
/// "SMK-37 Pro_901", updater "ota-SMK-37 Pro_016"). Their screen shows here, but nothing is ever installed on them: this
/// app's firmware is the FM-1's.
pub fn is_smk(name: &str) -> bool {
    let n = name.to_lowercase();
    ["smk-37", "smk37", "mke-p37", "arctic scream"].iter().any(|h| n.contains(h))
}

/// The SMK-37 there now only plays notes: beside an FM-1 it's the FM-1's keyboard, as before ...
pub static SMK_IS_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// ... or by choice, on the page that says it sends no screen (until the app starts again).
static SMK_KEYS_CHOSEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// An SMK-37 has the screen only when it's alone.
fn smk_or_fm1(names: &mut Vec<String>, keys_chosen: bool) -> bool {
    let keys = keys_chosen || names.iter().any(|n| !is_smk(n));
    if keys {
        names.retain(|n| !is_smk(n));
    }
    keys
}

/// The FM-1 over Bluetooth MIDI ("FM1 Community_BLE"): connected once in Audio MIDI Setup on a Mac,
/// then it's a MIDI port like USB. The Big Screen firmware answers on the port that asked, so the
/// screen comes over it too (slower than USB). Firmware is only ever installed over USB.
fn is_bluetooth(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("_ble") || n.contains(" ble") || n.contains("bluetooth")
}

/// A sound's note says it's downloading ("Downloading {}…", in the language in use).
fn downloading(note: &str) -> bool {
    note.starts_with(tr("Downloading {}…").split("{}").next().unwrap_or("Downloading"))
}

fn settings_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join(SETTINGS_DIR).join("settings.json"))
}

/// Each FM-1's own look when several are plugged in: its colour (its border and the label over its screen), how thick
/// the border is (0 none, 1 thin, 2 medium, 3 thick) and a name the user gave it (empty: "FM-1 2 · SHRUB").
/// Kept by port, in settings "unit_looks".
#[derive(Clone, PartialEq)]
struct UnitLook {
    color: [u8; 3],
    border: u8,
    name: String,
}

/// The colours given at first, one per FM-1 in order: easy to tell apart, also for colour-blind eyes (blue, orange,
/// green, pink, sky, yellow, purple, red).
const UNIT_COLORS: [[u8; 3]; 8] = [[60, 130, 240], [245, 140, 30], [40, 190, 100], [235, 90, 170], [90, 210, 235], [240, 215, 50], [160, 100, 230], [225, 60, 60]];
const BORDER_PX: [f32; 4] = [0.0, 3.0, 6.0, 11.0];

impl UnitLook {
    fn first(k: usize) -> Self {
        UnitLook { color: UNIT_COLORS[k % UNIT_COLORS.len()], border: 2, name: String::new() }
    }
    fn color32(&self) -> Color32 {
        Color32::from_rgb(self.color[0], self.color[1], self.color[2])
    }
    /// Black or white writing, whichever reads better on the colour.
    fn ink(&self) -> Color32 {
        let [r, g, b] = self.color.map(|c| c as f32);
        if 0.299 * r + 0.587 * g + 0.114 * b > 150.0 { Color32::BLACK } else { Color32::WHITE }
    }
}

/// Another FM-1 plugged in at the same time, linked and listening, while the bar works with the one selected (which
/// lives in App's own fields; a tab swaps them).
struct Unit {
    port: String,
    shared: Arc<Mutex<Shared>>,
    link: Option<Link>,
    texture: Option<TextureHandle>,
    firmware_checked: bool,
    /// Its own spyglass in Side by side (the notes from its link's `played`).
    glass: glass::Glass,
}

struct App {
    shared: Arc<Mutex<Shared>>,
    link: Option<Link>,
    /// The selected FM-1's port, and the others plugged in (each with its own link and screen).
    port: String,
    others: Vec<Unit>,
    /// All the FM-1s' screens at once, side by side (else the selected one, big).
    side_by_side: bool,
    /// Each FM-1's colour, border and name (by port), for telling several apart at a glance.
    unit_looks: std::collections::HashMap<String, UnitLook>,
    /// Locked: Big Knobs and the Key Lights strip work every FM-1 at once (unlocked: the one picked).
    locked: bool,
    /// An install asked for while several FM-1s were plugged in: said why not, until then.
    multi_install_note: Option<Instant>,
    /// For seeing whether the FM-1 is still plugged in.
    scanner: Option<MidiOutput>,
    looked: Option<Instant>,
    look: Look,
    /// The FM-1's own screen brightness (4..16 of 16), for firmwares whose mirror can dim it (fm1-base op 6).
    screen_bright: u8,
    /// "Match the FM-1": this window's FM-1 screen dimmed as the FM-1's own is.
    match_fm1: bool,
    /// The FM-1 screen's tint here: white, or dimmed to match the FM-1 ("Match the FM-1").
    dim_tint: Color32,
    /// This FM-1 can dim its own screen (dim_sync): the Screen menu and the level row show.
    dimmable: bool,
    /// Dim FM-1, at the bottom: the brightness to go back to.
    bright_before: u8,
    /// Where the level row is while it shows: the mouse moving over it keeps it (the bar stays away).
    controls_saved_at: Instant,
    last_saved_played: Option<String>,
    full_screen: bool,
    texture: Option<TextureHandle>,
    /// Where the FM-1's screen was drawn last.
    screen_at: Option<Rect>,
    /// Where the bug button (the debugger) was drawn last: the Wi-Fi lamp goes just below it.
    bug_at: Option<Rect>,
    /// The slot editor's icon, just under the bug.
    slot_at: Option<Rect>,
    last_move: Instant,
    /// Installing the Big Screen firmware: how it's going.
    install: Option<Arc<Mutex<install::Progress>>>,
    /// "Install Big Screen…" was clicked: the last check before it starts.
    confirming: bool,
    /// What's been played (the keyboard, and the FM-1's own keys), for the spyglass.
    played: Arc<Mutex<keys::Played>>,
    sound_in: Arc<Mutex<scope::Ring>>,
    listener: Option<scope::Listener>,
    keys: Option<keys::Keys>,
    /// The other keyboards plugged in, playing too ("Play every keyboard").
    more_keys: Vec<keys::Keys>,
    all_keys: bool,
    /// "" any keyboard plugged in, "-" none, or a port's name; and everything to channel 1.
    keys_choice: String,
    /// Where the keyboard's notes go: the FM-1's link while there is one. The keyboard stays open without it, for the
    /// spyglass: the show goes on.
    keys_out: Arc<Mutex<Option<Arc<Mutex<wifi::Out>>>>>,
    /// The channel Keys sends on: 1 to 16, or 0 for as they come.
    keys_channel: u8,
    keys_changed: bool,
    /// Another keyboard (or None) was picked while a MiniLab 3 was plugged in: it isn't taken by itself then, until
    /// it's plugged in again.
    minilab_declined: bool,
    minilab_here: Option<bool>,
    /// The Lookout: synths and keyboards plugged in later (found, flashed, played), and the AIK Piano meanwhile.
    lookout: lookout::Lookout,
    /// The AIK Piano's sound output (opened on the main thread at the start; kept for good).
    _piano: Option<cpal::Stream>,
    /// The key held on the keyboard on the screen, the "How to plug in an FM-1" page asked for, when the app
    /// started (an FM-1 linking later flashes), and whether there was a link last frame.
    vk_note: Option<u8>,
    vk_parser: keys::Parser,
    plug_help: bool,
    started: Instant,
    had_link: bool,
    glass: glass::Glass,
    glass_on: bool,
    /// Where the spyglass is: its centre as a fraction of the screen area, and its diameter in points.
    glass_at: Option<(f32, f32)>,
    glass_size: Option<f32>,
    /// The FM-1's screen shows (off: only the spyglass, or nothing).
    mirror_on: bool,
    /// The FM-1's screen with the jaggies taken off (off: exactly as it sends it).
    smooth_on: bool,
    /// The built-in Mellotron while it's on (flute, strings or choir): the FM-1's keys play it, out of this computer.
    mellotron: Option<mellotron::Mellotron>,
    mellotron_sound: String,
    /// The FM-1 light while the Mellotron is on: lit = you hear the FM-1 too (both sounds), dark = only the Mellotron.
    /// Remembered between sessions, like the Mellotron's (its sound).
    fm1_with_mellotron: bool,
    /// The firmware the FM-1 ran last time ("FM-1_480103|ERIK37 ..."): a different one (a flash) turns the app's sound
    /// off, so you hear the new firmware itself first; remembered. Checked once per link, when it has said what it is.
    last_firmware: String,
    firmware_checked: bool,
    /// When a new firmware turned the sound off: the Sound menu says so for a while.
    new_firmware_at: Option<Instant>,
    /// Sweeten the Mellotron (warmth and air, saturation, stereo chorus, a small room): remembered.
    sweeten: bool,
    /// Big Knobs (the FM-1's eight knobs, big) and Key Lights (its lit keys and buttons, big): remembered.
    knobs_on: bool,
    lights_on: bool,
    /// The Lookout turned Lights on (an FM-1 and no MIDI keyboard: its keys light up as they're played); off again when a keyboard comes.
    lights_auto: bool,
    knobs: knobs::Knobs,
    /// SHRUB's big knobs turned from here, drawn at once (shrubknobs.rs).
    shrub_knobs: shrubknobs::ShrubKnobs,
    /// The debugger's Slots info and How the FM-1 works pages (slots.rs).
    slots: slots::Slots,
    /// The slot editor on SHRUB (shrubslots.rs).
    shrub_slots: shrubslots::ShrubSlots,
    dusk_slots: duskslots::DuskSlots,
    /// The MIDI debugger's window (debugui.rs).
    dbg: debugui::DebugUi,
    /// The bug button: the debugger in this window, in place of the Big Screen (debugui.rs), till "Back".
    dbg_here: bool,
    /// The card flip between the Big Screen and the debugger (see Flip).
    flip: Option<Flip>,
    /// The last picture of each side of the card: [the Big Screen, the debugger] (the side a flip turns to).
    page_img: [Option<egui::TextureHandle>; 2],
    /// A Contour ShuttleXpress/ShuttlePRO as a remote (shuttle.rs): the knob it turns (0..7, knobs::NAMES), the
    /// ring's position and when it turns next, its buttons' presses, what it shows big, and if it speaks.
    shuttle: shuttle::Shuttle,
    sh_knob: usize,
    sh_ring: i8,
    sh_next: Instant,
    sh_presses: shuttle::Presses,
    sh_toast: Option<(String, Instant)>,
    /// Double (double.rs): the FM-1's sound double-tracked, while kept.
    double: Option<double::Double>,
    /// Shimmer (shimmer.rs): the FM-1's sound in a shimmer reverb and ping-pong delay, while kept.
    shimmer: Option<shimmer::Shimmer>,
    /// Taj Mahal (taj.rs): the FM-1's sound under the marble dome, while kept; its sliders in the bar's room; the other
    /// effects' sliders shown last frame (one that comes up takes the bar).
    taj: Option<shimmer::Shimmer>,
    taj_view: bool,
    taj_others: u32,
    /// Shimmer on: the bottom bar's room shows its sliders (else the buttons).
    shimmer_view: bool,
    /// Leslie (leslie.rs): the FM-1's sound through a spinning speaker, while kept.
    leslie: Option<leslie::Leslie>,
    /// Melancholy (melancholy.rs): the FM-1's sound made wistful, while kept.
    melancholy: Option<melancholy::Melancholy>,
    melancholy_view: bool,
    /// Juno Chorus (juno.rs): the FM-1's sound through the Juno-60's chorus, while kept.
    juno: Option<juno::Juno>,
    /// Juno Chorus on: the bottom bar's room shows its I / II / I+II buttons and sliders.
    juno_view: bool,
    /// Studio (studio.rs): the FM-1 through a 1960s London studio, while kept.
    studio: Option<studio::Studio>,
    studio_view: bool,
    /// Tube (tube.rs): the FM-1 through a vari-mu tube compressor, while kept.
    tube: Option<tube::Tube>,
    tube_view: bool,
    /// Floyd (tapeecho.rs): the FM-1 through a 1960s tape echo, while kept.
    tape: Option<tapeecho::TapeEcho>,
    tape_view: bool,
    /// Sieve (sieve.rs): the FM-1 through a spectral gate, while kept.
    sieve: Option<sieve::Sieve>,
    sieve_view: bool,
    /// The Studio Effects drawer open (over the screen, above the bar).
    effects_open: bool,
    guitar: Option<guitar::Guitar>,
    guitars_open: bool,
    guitar_view: Option<usize>,
    guitar_tex: Vec<egui::TextureHandle>,
    /// Mute FM-1: MASTER sent to 0 (USB AUDIO = FULL keeps the USB sound full); the MASTER to put back.
    fm1_muted: Option<u16>,
    /// Mute FM-1 by the firmware's own mute (fm1-base's mirror, op 7).
    op7_muted: bool,
    /// Its USB sound was heard since (or as) it was muted.
    mute_heard: bool,
    /// Seconds played since muting with no USB sound coming in (USB AUDIO still on MASTER: the safety).
    mute_quiet: f32,
    /// Studio Brass's knob window open.
    brass_knobs: bool,
    /// Leslie on: the bottom bar's room shows its switch and sliders (else the buttons).
    leslie_view: bool,
    /// Sampler (sampler.rs): 16 pads, steps, its own window.
    sampler_open: bool,
    sampler_ui: sampler::SamplerUi,
    /// The FM-1 sound the person said No to ("no hi-res sample"): the FM-1's own sound plays, not asked again.
    unleash_declined: Option<String>,
    /// Dog Whistle, while it plays.
    whistle: Option<dogwhistle::Whistle>,
    /// Sweeten Voice (voicefx.rs): the microphone cleaned and polished, out of this computer's sound, while kept.
    voice: Option<voicefx::Voice>,
    /// The spyglass's other sources: every MIDI input (listen.rs), and notes heard in the FM-1's sound (pitch.rs).
    listen: listen::Listen,
    /// Learn this firmware (tour.rs): the tour running, if one is.
    tour: Option<tour::Tour>,
    /// Speak the screen (speak.rs): the FM-1's screen read out loud, for blind and low-vision players. Keys V, R.
    speaker: speak::Speaker,
    /// Speak was on when the app last closed: it starts on again.
    speak_saved: bool,
    /// Learn asked for before the FM-1 said which firmware it runs: started once it does (or after 10 s).
    tour_wanted: Option<Instant>,
    /// The tour's caption (its step, its words), shown in the bottom bar's room; Stop clicked there.
    tour_caption: Option<(String, String)>,
    tour_stop: bool,
    /// Chords (chords.rs): the chord helper's panel open, and its state (key, palette, progression, guide).
    chords_open: bool,
    chords: chords::Chords,
    /// Macros (macros.rs): the panel open, the macro running, the one waiting for "Yes" (it clears or saves).
    macros_open: bool,
    macro_run: Option<macros::Run>,
    /// the last macro done and when, said in the Macros window (never over the FM-1's screen)
    macro_done: Option<(String, Instant)>,
    macro_ask: Option<macros::Macro>,
    /// Double on: the bottom bar's room shows its sliders (else the buttons).
    double_view: bool,
    /// The narrator's line playing now (voice.rs), kept until the next one.
    voice_out: Option<cpal::Stream>,
    follow: pitch::Follow,
    heard_at: Instant,
    /// (the Double sliders are loaded with the settings: double.rs keeps them)
    #[allow(dead_code)]
    double_set: (),
    sh_turned: (usize, i32, Instant),
    sh_speak: bool,
    sh_was: bool,
    /// The buttons and keys held down on the Lights strip (bit id), pressing the real ones.
    panel_held: u64,
    /// The buttons' height when last shown: kept while they're hidden, so nothing moves.
    bar_h: f32,
    /// The settings (the four cards under the keys) shown; folded by default so the FM-1's square screen is big.
    settings_open: bool,
    /// Filming: press / turn lines from FM1_DEMO waiting for the pretend pointer, and the pointer.
    demo_q: std::collections::VecDeque<String>,
    demo_ptr: Option<announce::Pointer>,
    /// Filming: the pretend mouse that really clicks (demo `click X Y`, `drag X Y DY MS`): raw_input_hook feeds it in.
    film: std::collections::VecDeque<(Pos2, f32, u64)>,
    film_now: Option<(Pos2, f32, u64, u8, Instant)>,
    film_ptr: Option<announce::Pointer>,
    demo_busy: Option<(String, Instant)>,
    /// A pretend press held down: its button and when it went down (let go 120 ms later, as a finger does: SHRUB can
    /// miss a press and release sent together).
    demo_release: Option<(u8, Instant)>,
    /// Where the main window is (its top left, in points), kept so it opens there next time (the same screen).
    main_at: Option<Pos2>,
    /// "Mellotron sounds": the list online (None while it's being fetched), a message, a sound just downloaded.
    sounds_open: bool,
    /// The digits typed in the Wi-Fi code box (wifi.rs pairing).
    pair_text: String,
    /// The Wi-Fi box's line said out loud already.
    pair_said: bool,
    sounds_list: Arc<Mutex<Option<Result<Vec<mellotron::Pack>, String>>>>,
    sounds_note: Arc<Mutex<Option<String>>>,
    sounds_ready: Arc<Mutex<Option<String>>>,
    /// Sounds found in the Downloads folder and put in place by themselves (mellotron::import_downloads).
    sounds_found: Arc<Mutex<Option<Vec<String>>>>,
    /// The spyglass floats in a window of its own, outside this one.
    glass_float: bool,
    /// The figure button: the FM-1's screen alone, big (simple), or the whole app (full), as on the wooden Big Screen
    simple_view: bool,
    /// The Music Spectrum Display (spectrum.rs): off, in the keys' room, or the whole window.
    spectrum: spectrum::Show,
    spectrum_bars: spectrum::Spectrum,
    float: Arc<Mutex<Float>>,
    /// The size and place its window opens with.
    float_open: (f32, Option<Pos2>),
}

/// Why there's no picture yet.
enum Need {
    Plug,
    Connecting,
    /// M-VAVE's original firmware: first M-VAVE's Official Open (on M-VAVE's page), then this app.
    Original,
    /// M-VAVE's Open firmware without the mirror: this app can install Big Screen.
    Open,
    /// In its updater, waiting: an update stopped partway (this app can finish it).
    Updater,
    /// A community firmware whose regular release doesn't send its screen: its Big Screen version does.
    Community(screen::Community),
    /// An SMK-37 that sends no screen: never the FM-1's firmware.
    Smk,
    Other(String),
    Unknown(String),
    /// Over Bluetooth with a Big Screen build that only sends its screen over USB.
    Bluetooth,
}

/// A screen without Key Lights this long after it came: the older, screen-only Big Screen.
const STALE_AFTER: Duration = Duration::from_secs(5);
/// aikellogg.com's Make a Big Screen: any FM-1 firmware from The Firmware Hub, with Big Screen, Big Knobs and Key Lights.
const MAKE_BIG_SCREEN: &str = "https://aikellogg.com/#/make-big-screen";
const WORKBENCH: &str = "https://open.m-vave.com/fm1-workbench";

/// Japanese letters (and 日本語 in the Language menu): egui's own fonts have none, so they showed as boxes.
/// Adds the computer's Unicode font as a fallback, once.
fn add_cjk_font(ctx: &egui::Context) {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let paths = [
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "C:\\Windows\\Fonts\\YuGothM.ttc",
            "C:\\Windows\\Fonts\\msgothic.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        ];
        let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) else { return };
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("cjk".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("cjk".into());
        }
        ctx.set_fonts(fonts);
    });
}

fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        let ctx = &cc.egui_ctx;
        ctx.set_visuals(egui::Visuals::dark());
        // Big type everywhere: this is for reading.
        let mut style = (*ctx.style()).clone();
        for (ts, f) in style.text_styles.iter_mut() {
            f.size = match ts {
                egui::TextStyle::Heading => 34.0,
                egui::TextStyle::Small => 18.0,
                _ => 24.0,
            };
        }
        style.spacing.button_padding = vec2(18.0, 10.0);
        style.spacing.item_spacing = vec2(12.0, 12.0);
        style.spacing.interact_size.y = 44.0;
        // Flat buttons, every one, as SHRUB's editor draws them (shrub.audio: 2 px corners, no outline, slate fill,
        // grey-blue Barlow-weight letters; the user's ask 2026-12-24)
        // buttons in the same studio look as the sliders: soft corners, a thin edge, an amber edge while hovered,
        // amber while pressed; on (selected) = a dark amber face with amber letters
        let soft = egui::CornerRadius::same(5);
        for w in [&mut style.visuals.widgets.inactive, &mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active,
                  &mut style.visuals.widgets.open, &mut style.visuals.widgets.noninteractive] {
            w.corner_radius = soft;
        }
        let amber = Color32::from_rgb(236, 176, 52);
        for (w, f, e) in [(&mut style.visuals.widgets.inactive, [44, 51, 58], Color32::from_rgb(64, 73, 82)),
                          (&mut style.visuals.widgets.hovered, [54, 63, 71], amber.gamma_multiply(0.75)),
                          (&mut style.visuals.widgets.active, [88, 70, 30], amber),
                          (&mut style.visuals.widgets.open, [54, 63, 71], amber.gamma_multiply(0.75))] {
            w.weak_bg_fill = Color32::from_rgb(f[0], f[1], f[2]);
            w.bg_fill = w.weak_bg_fill;
            w.bg_stroke = egui::Stroke::new(1.0, e);
            w.expansion = 0.0;
        }
        style.visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(200, 208, 215);
        style.visuals.widgets.hovered.fg_stroke.color = Color32::from_rgb(240, 244, 247);
        style.visuals.widgets.active.fg_stroke.color = Color32::WHITE;
        style.visuals.selection.bg_fill = Color32::from_rgb(66, 50, 16);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(252, 214, 110));
        style.visuals.button_frame = true;
        ctx.set_style(style);
        let saved: Value = settings_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let float_size = saved["spyglass_float_size"].as_f64().map_or(320.0, |d| d as f32).clamp(FLOAT_SIZES.0, FLOAT_SIZES.1);
        let float_at = saved["spyglass_float_x"].as_f64().zip(saved["spyglass_float_y"].as_f64()).map(|(x, y)| Pos2::new(x as f32, y as f32));
        let mut app = App {
            shared: Arc::default(),
            link: None,
            port: saved["fm1_port"].as_str().unwrap_or("").to_string(),   // the one picked last time, if it's there
            others: Vec::new(),
            side_by_side: saved["side_by_side"].as_bool().unwrap_or(false),
            unit_looks: saved["unit_looks"].as_object().map(|m| m.iter().filter_map(|(port, v)| {
                let c = v["color"].as_array()?;
                let c = [c.first()?.as_u64()? as u8, c.get(1)?.as_u64()? as u8, c.get(2)?.as_u64()? as u8];
                Some((port.clone(), UnitLook { color: c, border: v["border"].as_u64().unwrap_or(2).min(3) as u8, name: v["name"].as_str().unwrap_or("").to_string() }))
            }).collect()).unwrap_or_default(),
            locked: saved["locked"].as_bool().unwrap_or(false),
            multi_install_note: None,
            scanner: MidiOutput::new(APP_NAME).ok(),
            looked: None,
            look: Look::ALL.into_iter().find(|l| saved["look"] == l.key()).unwrap_or(Look::Color),
            bright_before: 16,
            screen_bright: saved["screen_bright"].as_u64().map_or(16, |v| (v as u8).clamp(1, 16)),
            match_fm1: saved["match_fm1"].as_bool().unwrap_or(false),
            dim_tint: Color32::WHITE,
            dimmable: false,
            controls_saved_at: Instant::now(),
            last_saved_played: None,
            full_screen: false,
            texture: None,
            screen_at: None,
            bug_at: None,
            slot_at: None,
            shrub_slots: Default::default(),
            dusk_slots: Default::default(),
            last_move: Instant::now(),
            install: None,
            confirming: false,
            played: Arc::default(),
            sound_in: Arc::default(),
            listener: None,
            keys: None,
            keys_choice: saved["keys"].as_str().unwrap_or("").to_string(),
            more_keys: Vec::new(),
            all_keys: saved["all_keys"].as_bool().unwrap_or(true),
            keys_out: Arc::new(Mutex::new(None)),
            // (an older "all to channel 1" switch carries over)
            keys_channel: saved["keys_channel"].as_u64().map(|c| c.min(16) as u8).unwrap_or(if saved["keys_to_one"].as_bool().unwrap_or(true) { 1 } else { 0 }),
            keys_changed: false,
            // (None saved by an older version was a choice: kept)
            minilab_declined: saved["minilab_declined"].as_bool().unwrap_or(saved["keys"] == "-"),
            minilab_here: None,
            lookout: lookout::Lookout::new(),
            _piano: lookout::start_piano(),
            vk_note: None,
            vk_parser: keys::Parser::default(),
            plug_help: false,
            started: Instant::now(),
            had_link: false,
            glass: glass::Glass::default(),
            glass_on: saved["spyglass"].as_bool().unwrap_or(true),
            knobs_on: {
                *rich::PICK.lock().unwrap() = saved["rich_pick"].as_u64().filter(|&p| p < 128).map(|p| p as u8);
                saved["knobs"].as_bool().unwrap_or(false)
            },
            lights_on: saved["lights"].as_bool().unwrap_or(false),
            lights_auto: { lookout::TUNING.store(saved["flavor"].as_u64().unwrap_or(0).min(lookout::TUNINGS.len() as u64 - 1) as u8, std::sync::atomic::Ordering::Relaxed); controls::remember(&saved["keyboard_controls"]); if let Some(o) = saved["kb_channel"].as_object() { let mut m = keys::KB_CHANNEL.lock().unwrap(); for (k, v) in o { if let Some(c) = v.as_u64() { m.insert(k.clone(), if c == keys::APP_SOUND as u64 { keys::APP_SOUND } else { c.min(16) as u8 }); } } } *keys::LAST_PLAYED.lock().unwrap() = saved["last_played"].as_str().map(String::from); lookout::A4.store(saved["a4"].as_u64().unwrap_or(440).clamp(400, 480) as u16, std::sync::atomic::Ordering::Relaxed); false },
            knobs: knobs::Knobs::default(),
            shrub_knobs: Default::default(),
            dbg: debugui::DebugUi::default(),
            dbg_here: false,
            flip: None,
            page_img: [None, None],
            shuttle: { let c = ctx.clone(); shuttle::Shuttle::start(move || c.request_repaint()) },
            sh_knob: 2,
            sh_ring: 0,
            sh_next: Instant::now(),
            sh_presses: shuttle::Presses::default(),
            sh_toast: None,
            double: None,
            shimmer: None,
            taj: None,
            taj_view: false,
            taj_others: 0,
            shimmer_view: false,
            leslie: None,
            melancholy: None,
            melancholy_view: false,
            juno: None,
            juno_view: false,
            studio: None,
            studio_view: false,
            tube: None,
            tube_view: false,
            tape: None,
            tape_view: false,
            sieve: None,
            sieve_view: false,
            effects_open: false,
            guitar: None,
            guitars_open: false,
            guitar_view: None,
            guitar_tex: Vec::new(),
            fm1_muted: None,
            op7_muted: false,
            mute_heard: false,
            mute_quiet: 0.0,
            brass_knobs: false,
            leslie_view: false,
            sampler_open: false,
            sampler_ui: sampler::SamplerUi::default(),
            unleash_declined: None,
            whistle: None,
            voice: None,
            listen: listen::Listen::default(),
            tour: None,
            speaker: speak::Speaker::default(),
            speak_saved: saved["speak"].as_bool().unwrap_or(false),
            tour_wanted: None,
            tour_caption: None,
            tour_stop: false,
            chords_open: std::env::var_os("FM1_CHORDS").is_some(),   // FM1_CHORDS=1: open at start (tests, demos)
            chords: chords::Chords::default(),
            macros_open: false,
            macro_run: None,
            macro_done: None,
            macro_ask: None,
            double_view: false,
            voice_out: None,
            follow: pitch::Follow::default(),
            heard_at: Instant::now(),
            sh_turned: (2, 0, Instant::now()),
            sh_speak: saved["voice"].as_bool().unwrap_or(false),   // the Voice button: off until turned on
            double_set: {
                // the Double sliders, as left last time
                if let Some(v) = saved["voice_level"].as_u64() { voicefx::LEVEL.store(v.min(150) as u32, std::sync::atomic::Ordering::Relaxed); } // Sweeten Voice's level
                let v: Vec<u32> = saved["double_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 4 { v } else { double::DEFAULTS.to_vec() };
                for (s, x) in [&double::DELAY, &double::DRIFT, &double::LEVEL, &double::WIDTH].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                // and Shimmer's
                let v: Vec<u32> = saved["shimmer_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 4 { v } else { shimmer::DEFAULTS.to_vec() };
                for (s, x) in [&shimmer::SPACE, &shimmer::SHIMMER, &shimmer::ECHO, &shimmer::LEVEL].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["taj_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 3 { v } else { taj::DEFAULTS.to_vec() };
                for (s, x) in [&taj::HANG, &taj::MARBLE, &taj::LEVEL].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["leslie_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 3 { v } else { leslie::DEFAULTS.to_vec() };
                for (s, x) in [&leslie::DRIVE, &leslie::LEVEL, &leslie::WIDTH].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["juno"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 3 { v } else { juno::DEFAULTS.to_vec() };
                for (s, x) in [&juno::MODE, &juno::MIX, &juno::DRY].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["melancholy_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 5 { v } else { melancholy::DEFAULTS.to_vec() };
                for (s, x) in [&melancholy::NOSTALGIA, &melancholy::FRAGILE, &melancholy::DISTANCE, &melancholy::MEMORY, &melancholy::LEVEL].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["tape_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 8 { v } else { tapeecho::DEFAULTS.iter().copied().chain([1, 0, 1]).collect() };
                for (s, x) in [&tapeecho::SPEED, &tapeecho::SWELL, &tapeecho::WEAR, &tapeecho::ECHO, &tapeecho::LEVEL].iter().zip(&v) {
                    s.store(*x, std::sync::atomic::Ordering::Relaxed);
                }
                for (h, x) in tapeecho::HEADS.iter().zip(v.iter().skip(5)) {
                    h.store(*x != 0, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["sieve_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 12 { v } else { sieve::DEFAULTS.iter().copied().chain([0, 0, 0]).collect() };
                for (s, x) in sieve::sliders().iter().zip(&v) {
                    s.store(*x, std::sync::atomic::Ordering::Relaxed);
                }
                for (s, x) in sieve::switches().iter().zip(v.iter().skip(9)) {
                    s.store(*x != 0, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["studio_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 5 { v } else { studio::DEFAULTS.to_vec() };
                for (s, x) in [&studio::TAPE, &studio::COMPRESS, &studio::CHAMBER, &studio::ECHO, &studio::LEVEL].iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                let v: Vec<u32> = saved["tube_sliders"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                let v = if v.len() == 5 { v } else { tube::DEFAULTS.to_vec() };
                for (s, x) in tube::sliders().iter().zip(v) {
                    s.store(x, std::sync::atomic::Ordering::Relaxed);
                }
                if let Some(m) = saved["guitar_mix"].as_u64() {
                    guitar::MIX.store(m.min(100) as u32, std::sync::atomic::Ordering::Relaxed);
                }
                if let Some(all) = saved["guitar_sliders"].as_array() {
                    for (k, row) in all.iter().enumerate().take(guitar::KINDS) {
                        let v: Vec<u32> = row.as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
                        if v.len() == 5 {
                            for (a, x) in guitar::SLIDERS[k].iter().zip(v) {
                                a.store(x, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                }
                if let Some(a) = saved["brass_knobs"].as_array() {
                    for (k, v) in brass::KNOBS.iter().zip(a) {
                        if let Some(v) = v.as_u64() {
                            k.store(v.min(100) as u32, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
                leslie::FAST.store(saved["leslie_fast"].as_bool().unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            },
            sh_was: false,
            panel_held: 0,
            glass_at: saved["spyglass_x"].as_f64().zip(saved["spyglass_y"].as_f64()).map(|(x, y)| (x as f32, y as f32)),
            glass_size: saved["spyglass_size"].as_f64().map(|d| d as f32),
            mirror_on: saved["mirror"].as_bool().unwrap_or(true),
            smooth_on: true, // always on at start (S or the button turns it off for this session)
            mellotron: None,
            mellotron_sound: {
                let have = mellotron::installed();
                saved["mellotron"].as_str().unwrap_or("").split(',').filter(|s| have.iter().any(|i| i == s)).collect::<Vec<_>>().join(",")
            },
            fm1_with_mellotron: saved["fm1_with_mellotron"].as_bool().unwrap_or(true),
            last_firmware: saved["last_firmware"].as_str().unwrap_or("").to_string(),
            firmware_checked: false,
            new_firmware_at: None,
            sweeten: {
                let on = saved["sweeten"].as_bool().unwrap_or(false);
                sweeten::ON.store(on, std::sync::atomic::Ordering::Relaxed);
                on
            },
            main_at: None,
            bar_h: 0.0,
            settings_open: false,
            demo_q: Default::default(),
            demo_ptr: None,
            film: Default::default(),
            film_now: None,
            film_ptr: None,
            demo_busy: None,
            demo_release: None,
            sounds_open: false,
            pair_text: String::new(),
            pair_said: false,
            slots: Default::default(),
            sounds_list: Arc::default(),
            sounds_note: Arc::default(),
            sounds_ready: Arc::default(),
            sounds_found: {
                let found: Arc<Mutex<Option<Vec<String>>>> = Arc::default();
                let f = found.clone();
                std::thread::spawn(move || {
                    let added = mellotron::import_downloads();
                    *f.lock().unwrap() = Some(added);
                });
                found
            },
            glass_float: saved["spyglass_float"].as_bool().unwrap_or(false),
            simple_view: saved["simple_view"].as_bool().unwrap_or(false),
            spectrum: spectrum::Show::from_key(saved["spectrum"].as_u64().unwrap_or(0)),
            spectrum_bars: Default::default(),
            float: Arc::new(Mutex::new(Float { glass: glass::Glass::default(), size: float_size, at: float_at, close: false, dirty: false })),
            // FM1_GLASS_AT=x,y: the floating spyglass there (filming)
            float_open: (float_size, std::env::var("FM1_GLASS_AT").ok().and_then(|v| { let (x, y) = v.split_once(',')?; Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?)) }).or(float_at)),
        };
        app.start_mellotron();   // the sound it played last time
        app.apply_fm1_light();
        // FM1_DEBUG=1 opens the debugger at start; FM1_DEBUG=hello also stops when the firmware says hello
        debugui::set_dark(!saved["debugger_light"].as_bool().unwrap_or(false));
        #[cfg(feature = "debugger")]
        if let Ok(v) = std::env::var("FM1_DEBUG") {
            app.dbg.open = true;
            debug::set_on(true, ctx);
            if v.contains("hello") {
                debug::with_breakpoints(|b| b.push(debug::Breakpoint::new(debug::What::SaysHello)));
            }
        }
        app
    }

    /// The FM-1's own screen, dimmed, every frame: fm1-base firmwares whose mirror has op 6 (built with backlight = true),
    /// and our own Big Screen builds that answer F0 7D 'F' 'S' 0B (fm1bs_panel.c FM1BS_DIM): asked, then kept at
    /// screen_bright (again after a restart); and this window's tint for "Match the FM-1".
    fn dim_sync(&mut self, ctx: &egui::Context) {
        let fb = self.link.as_ref().map(|l| l.fb.clone()).filter(|fb| fb.can_dim());
        let ours = self.link.as_ref().is_some_and(|l| !l.fb.is_active()) && {
            let mut s = self.shared.lock().unwrap();
            if s.fs_bright.is_none() && s.screen_since.is_some() && s.fs_bright_asked.0 < 5
                && s.fs_bright_asked.1.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
                s.fs_bright_asked = (s.fs_bright_asked.0 + 1, Some(Instant::now()));
                if let Some(l) = &self.link {
                    let _ = l.out.lock().unwrap().send(&[0xF0, 0x7D, b'F', b'S', 0x0B, 0, 0xF7]);   // only asks
                }
                ctx.request_repaint_after(Duration::from_secs(2));
            }
            s.fs_bright.is_some()
        };
        if let Some(fb) = &fb {
            fb.brightness(self.screen_bright);
        } else if let (true, Some(l)) = (ours, &self.link) {
            let mut s = self.shared.lock().unwrap();
            if s.fs_bright != Some(self.screen_bright) {
                let _ = l.out.lock().unwrap().send(&[0xF0, 0x7D, b'F', b'S', 0x0B, self.screen_bright, 0xF7]);
                s.fs_bright = Some(self.screen_bright);   // (its answer says it again)
            }
        }
        self.dimmable = fb.is_some() || ours;
        self.dim_tint = if self.dimmable && self.match_fm1 { screen_tint(self.screen_bright) } else { Color32::WHITE };
    }

    /// Volume Clamping (volclamp.rs): asked of our Big Screen builds once the screen comes (a few times, 2 s apart,
    /// then no more: another firmware never answers and the app shows no control).
    fn clamp_sync(&mut self, ctx: &egui::Context) {
        let Some(l) = self.link.as_ref().filter(|l| !l.fb.is_active()) else { return };
        let mut s = self.shared.lock().unwrap();
        if s.vol_clamp.is_none() && s.screen_since.is_some() && s.vol_clamp_asked.0 < 5
            && s.vol_clamp_asked.1.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            s.vol_clamp_asked = (s.vol_clamp_asked.0 + 1, Some(Instant::now()));
            let _ = l.out.lock().unwrap().send(&volclamp::ASK);
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }

    /// The firmware's Volume Clamping, if it has it (`Some(None)`: OFF).
    fn vol_clamp(&self) -> Option<Option<u8>> {
        self.shared.lock().unwrap().vol_clamp
    }

    /// A red light, "Volume clamping on" (the FM-1's PLAY glows red too): `big` for the dark room of the hidden bar.
    fn clamp_light(ui: &mut egui::Ui, pct: u8, big: bool) -> egui::Response {
        let text = trf("Volume clamping on: {}%", &[&pct]);
        let font = if big { FontId::proportional(24.0) } else { egui::TextStyle::Button.resolve(ui.style()) };
        let galley = ui.painter().layout_no_wrap(text.clone(), font, Color32::WHITE);
        let d = galley.size().y.max(14.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(d + 10.0 + galley.size().x + 8.0, d + 8.0), egui::Sense::hover());
        let p = ui.painter();
        let c = rect.left_center() + vec2(4.0 + d / 2.0, 0.0);
        p.circle_filled(c, d / 2.0 + 3.0, Color32::from_rgba_unmultiplied(255, 40, 40, 70)); // the glow
        p.circle_filled(c, d / 2.0, Color32::from_rgb(235, 30, 30));
        p.galley(egui::pos2(c.x + d / 2.0 + 8.0, rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
        resp.on_hover_text(trf("The FM-1 is never louder than MASTER at {}% (its PLAY button glows red while it's on). Change it with Volume clamping in the app's buttons, or on the FM-1: hold ENV + LFO 1 s and turn MASTER", &[&pct]))
    }

    /// The FM-1 screen's brightness: a sideways fader with four stops, dim on the left, bright on the right.
    fn dim_slider(&mut self, ui: &mut egui::Ui, w: f32) -> egui::Response {
        let mut at = SCREEN_STOPS.iter().position(|&v| v >= self.screen_bright).unwrap_or(3) as u32;
        let resp = ui.scope(|ui| {
            ui.spacing_mut().slider_width = w;
            ui.add(crate::proslider::ProSlider::new(&mut at, 0..=3).max_decimals(0).show_value(false))
        }).inner;
        let level = SCREEN_STOPS[at as usize];
        if level != self.screen_bright {
            self.screen_bright = level;
            ui.ctx().request_repaint();          // the next frame sends it (dim_sync)
            self.store();
        }
        resp
    }

    fn store(&self) {
        let Some(path) = settings_path() else { return };
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let mut s = json!({ "look": self.look.key(), "screen_bright": self.screen_bright, "match_fm1": self.match_fm1, "keys": self.keys_choice, "all_keys": self.all_keys, "keys_channel": self.keys_channel, "kb_channel": keys::KB_CHANNEL.lock().unwrap().clone(), "minilab_declined": self.minilab_declined, "spyglass": self.glass_on, "mirror": self.mirror_on, "smooth": self.smooth_on, "spyglass_float": self.glass_float, "simple_view": self.simple_view, "mellotron": self.mellotron_sound, "fm1_with_mellotron": self.fm1_with_mellotron, "sweeten": self.sweeten, "knobs": self.knobs_on, "lights": self.lights_on && !self.lights_auto, "keyboard_controls": controls::remembered(), "last_played": *keys::LAST_PLAYED.lock().unwrap(), "flavor": lookout::TUNING.load(std::sync::atomic::Ordering::Relaxed), "a4": lookout::A4.load(std::sync::atomic::Ordering::Relaxed), "rich_pick": *rich::PICK.lock().unwrap(), "last_firmware": self.last_firmware, "side_by_side": self.side_by_side, "unit_looks": self.unit_looks.iter().map(|(k, l)| (k.clone(), json!({ "color": l.color, "border": l.border, "name": l.name }))).collect::<serde_json::Map<String, serde_json::Value>>(), "fm1_port": self.port, "locked": self.locked, "language": i18n::choice(), "voice": self.sh_speak, "speak": self.speaker.on, "voice_level": voicefx::LEVEL.load(std::sync::atomic::Ordering::Relaxed), "double_sliders": [double::DELAY.load(std::sync::atomic::Ordering::Relaxed), double::DRIFT.load(std::sync::atomic::Ordering::Relaxed), double::LEVEL.load(std::sync::atomic::Ordering::Relaxed), double::WIDTH.load(std::sync::atomic::Ordering::Relaxed)], "shimmer_sliders": [shimmer::SPACE.load(std::sync::atomic::Ordering::Relaxed), shimmer::SHIMMER.load(std::sync::atomic::Ordering::Relaxed), shimmer::ECHO.load(std::sync::atomic::Ordering::Relaxed), shimmer::LEVEL.load(std::sync::atomic::Ordering::Relaxed)], "leslie_sliders": [leslie::DRIVE.load(std::sync::atomic::Ordering::Relaxed), leslie::LEVEL.load(std::sync::atomic::Ordering::Relaxed), leslie::WIDTH.load(std::sync::atomic::Ordering::Relaxed)], "leslie_fast": leslie::FAST.load(std::sync::atomic::Ordering::Relaxed), "brass_knobs": (brass::KNOBS.iter().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<u32>>()), "tape_sliders": ([&tapeecho::SPEED, &tapeecho::SWELL, &tapeecho::WEAR, &tapeecho::ECHO, &tapeecho::LEVEL].iter().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)).chain(tapeecho::HEADS.iter().map(|h| h.load(std::sync::atomic::Ordering::Relaxed) as u32)).collect::<Vec<u32>>()), "sieve_sliders": (sieve::sliders().iter().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)).chain(sieve::switches().iter().map(|s| s.load(std::sync::atomic::Ordering::Relaxed) as u32)).collect::<Vec<u32>>()), "studio_sliders": ([&studio::TAPE, &studio::COMPRESS, &studio::CHAMBER, &studio::ECHO, &studio::LEVEL].map(|a| a.load(std::sync::atomic::Ordering::Relaxed))), "melancholy_sliders": ([&melancholy::NOSTALGIA, &melancholy::FRAGILE, &melancholy::DISTANCE, &melancholy::MEMORY, &melancholy::LEVEL].map(|a| a.load(std::sync::atomic::Ordering::Relaxed))) });        s["tube_sliders"] = json!(tube::sliders().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)));
        s["taj_sliders"] = json!([taj::HANG.load(std::sync::atomic::Ordering::Relaxed), taj::MARBLE.load(std::sync::atomic::Ordering::Relaxed), taj::LEVEL.load(std::sync::atomic::Ordering::Relaxed)]);

        s["juno"] = json!([&juno::MODE, &juno::MIX, &juno::DRY].map(|a| a.load(std::sync::atomic::Ordering::Relaxed)));
        s["guitar_mix"] = json!(guitar::MIX.load(std::sync::atomic::Ordering::Relaxed));
        s["guitar_sliders"] = json!(guitar::SLIDERS.iter().map(|row| row.iter().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<u32>>()).collect::<Vec<_>>());
        s["debugger_light"] = json!(!debugui::is_dark());
        s["spectrum"] = json!(self.spectrum.key());
        if let Some(at) = self.main_at {
            s["window_x"] = json!(at.x);
            s["window_y"] = json!(at.y);
        }
        {
            let f = self.float.lock().unwrap();
            s["spyglass_float_size"] = json!(f.size);
            if let Some(at) = f.at {
                s["spyglass_float_x"] = json!(at.x);
                s["spyglass_float_y"] = json!(at.y);
            }
        }
        if let Some((x, y)) = self.glass_at {
            s["spyglass_x"] = json!(x);
            s["spyglass_y"] = json!(y);
        }
        if let Some(d) = self.glass_size {
            s["spyglass_size"] = json!(d);
        }
        let _ = std::fs::write(path, s.to_string());
    }

    /// Finds and opens the FM-1 (now and then while it's not there), and keeps saying hello.
    fn keep_linked(&mut self, ctx: &egui::Context) {
        // Look every two seconds, with the one client: making CoreMIDI clients on every frame
        // swamped the MIDI server so that no hello got through to the FM-1.
        let now = Instant::now();
        // While installing, the installer has the FM-1 to itself; afterwards, start afresh.
        if let Some(p) = &self.install {
            let p = p.lock().unwrap();
            if !(p.done || p.error.is_some()) {
                self.link = None;
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
        }
        // the keyboard's own transport buttons (a Keystation's Stop, Play, Rec, arrows): on to the FM-1
        for a in controls::take_pressed() {
            self.control_asked(a);
        }
        if self.looked.is_none_or(|t| now - t >= Duration::from_secs(1)) {
            self.looked = Some(now);
            // The MIDI connection is made again if it failed or sees no ports at all (CoreMIDI can refuse the first
            // try right after another copy of the app quits; before, the app then said "FM-1: not found" and listed
            // no keyboards until it was restarted).
            if self.scanner.as_ref().is_none_or(|o| o.port_count() == 0) {
                self.scanner = MidiOutput::new(APP_NAME).ok();
            }
            let ports = fm1_ports(self.scanner.as_ref());
            wifi::USB_HERE.store(ports.iter().any(|p| p != wifi::PORT_NAME), std::sync::atomic::Ordering::Relaxed);
            let wifi_gen = wifi::GEN.load(std::sync::atomic::Ordering::Relaxed);
            let lost = |l: &Link| !ports.contains(&l.name) || l.lost.load(std::sync::atomic::Ordering::Relaxed)
                || l.wifi_gen.is_some_and(|g| g != wifi_gen); // (Wi-Fi ports made again: the same name, new ports)
            // (a Bluetooth link while the FM-1 is also on USB isn't in `ports`: it moves over to USB, much faster)
            if self.link.as_ref().is_some_and(lost) {
                self.link = None;
            }
            // (testing several FM-1s with one: FM1_FAKE_UNITS=n adds n placeholders, kept though they have no link)
            if self.others.iter().all(|u| !u.port.starts_with("FAKE FM-1")) {
                let n = std::env::var("FM1_FAKE_UNITS").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(7);
                for i in 0..n {
                    self.others.push(Unit { port: format!("FAKE FM-1 {}", i + 2), shared: Arc::default(), link: None, texture: None, firmware_checked: true, glass: Default::default() });
                }
            }
            self.others.retain(|u| u.port.starts_with("FAKE FM-1") || u.link.as_ref().is_some_and(|l| !lost(l)));
            if self.link.is_none() && !ports.contains(&self.port) && !self.others.is_empty() {
                self.select(0);                       // the selected FM-1 went: the next one takes its place
            }
            if self.link.is_none() {
                // macOS may still call it by an old firmware's name ("ChoralRoot FM-1" for LOOM-8): the FM-1's own
                // USB name again, for every app (usbname.rs)
                if self.others.is_empty() {
                    for (old, new) in usbname::fix_stale_names(is_fm1) {
                        eprintln!("renamed the USB MIDI device \"{old}\" to \"{new}\", the name the FM-1 reports");
                    }
                }
                let taken: Vec<String> = self.others.iter().map(|u| u.port.clone()).collect();
                let free = |p: &&String| !taken.contains(p);
                let want = ports.iter().find(|p| **p == self.port).or_else(|| ports.iter().find(free)).cloned();
                if let Some(port) = want {
                    {
                        let mut s = self.shared.lock().unwrap();
                        s.identity = None;
                        s.shrub_seen = false;
                        s.build = None;
                        s.firmware = None;
                        s.sound = None;
                    }
                    self.slots_forget();
                    self.firmware_checked = false;
                    self.link = open(&port, self.shared.clone(), self.played.clone(), ctx.clone(), true);
                    self.port = port;
                }
            }
            // every other FM-1 plugged in: its own link, listening
            for port in &ports {
                if *port == self.port || self.others.iter().any(|u| u.port == *port) {
                    continue;
                }
                let shared: Arc<Mutex<Shared>> = Arc::default();
                if let Some(link) = open(port, shared.clone(), self.played.clone(), ctx.clone(), false) {
                    eprintln!("another FM-1: {port}");
                    self.others.push(Unit { port: port.clone(), shared, link: Some(link), texture: None, firmware_checked: false, glass: Default::default() });
                }
            }
            *self.keys_out.lock().unwrap() = self.link.as_ref().map(|l| l.out.clone());
            self.keep_keys(ctx);
            self.check_new_firmware();
            let listen = self.glass_on || self.fm1_muted.is_some() || self.spectrum != spectrum::Show::Off;   // (muted: the safety hears whether USB still sounds)
            if listen && self.listener.as_ref().is_none_or(|l| l.dead()) {
                self.listener = scope::open(self.sound_in.clone());
            } else if !listen {
                self.listener = None;
            }
        }
        ctx.request_repaint_after(HELLO_EVERY);
    }

    /// Makes others[i] the selected FM-1 (the bar, Big Knobs, Key Lights and the keyboard work with it).
    fn select(&mut self, i: usize) {
        if i >= self.others.len() {
            return;
        }
        self.mute_fm1(false);                         // (Mute FM-1 is for the one selected: heard again when let go)
        if let (true, Some(l)) = (std::mem::take(&mut self.op7_muted), &self.link) {
            l.fb.mute(false);
        }
        if let Some(link) = &self.link {
            keys::silence(&link.out);                 // no note left hanging on the one let go
        }
        let u = &mut self.others[i];
        std::mem::swap(&mut self.shared, &mut u.shared);
        std::mem::swap(&mut self.link, &mut u.link);
        std::mem::swap(&mut self.texture, &mut u.texture);
        std::mem::swap(&mut self.firmware_checked, &mut u.firmware_checked);
        std::mem::swap(&mut self.port, &mut u.port);
        for (l, on) in [(&self.link, true), (&u.link, false)] {
            if let Some(l) = l {
                l.picked.store(on, std::sync::atomic::Ordering::Relaxed);
            }
        }
        if u.link.is_none() {
            self.others.remove(i);                    // (the one that was selected had gone)
        }
        *self.keys_out.lock().unwrap() = self.link.as_ref().map(|l| l.out.clone());
        self.panel_held = Default::default();
        self.shared.lock().unwrap().changed = true;
        self.store();
    }

    /// Where Big Knobs and the Key Lights strip send: the FM-1 picked, or every one while locked.
    fn targets(&self) -> Vec<&Link> {
        let mut v: Vec<&Link> = self.link.iter().collect();
        if self.locked {
            v.extend(self.others.iter().filter_map(|u| u.link.as_ref()));
        }
        v
    }

    /// A Big Knobs message to the FM-1 picked, or every one while locked (as the Big Knobs do).
    fn send_knob(&self, m: &[u8]) {
        for l in self.targets() {
            l.send_remote(m, |panel| match m.get(4) {
                Some(4) => panel.turn(m[5], if m[6] >= 64 { m[6] as i32 - 128 } else { m[6] as i32 }),
                Some(6) => panel.master(m[5] as u16 | (m[6] as u16) << 7),
                _ => {}
            });
        }
    }

    /// SHRUB's picture, when SHRUB (or a firmware that doesn't say what it is) is on the one FM-1 the knobs go to.
    fn shrub_picture(&self) -> Option<Vec<u16>> {
        if self.targets().len() != 1 { return None }
        let s = self.shared.lock().unwrap();
        (s.shrub_seen || s.firmware.is_none()).then(|| s.screen.pixels.to_vec())
    }

    /// The same, but a turn of KNOB 1 to 4 on a SHRUB page we know goes as the knob's own CC, and shows at once.
    fn turn_knob(&mut self, m: &[u8]) {
        let cc = (m.get(4) == Some(&4)).then(|| self.shrub_picture()).flatten().and_then(|px| self.shrub_knobs.instead(&px, m, Instant::now()));
        match cc {
            Some(cc) => {
                for l in self.targets() {
                    if debug::check(&l.name, debug::Dir::Out, &cc, "app window", false) {
                        let _ = l.out.lock().unwrap().send(&cc);
                    }
                }
            }
            None => self.send_knob(m),
        }
    }

    // ---- the Contour Shuttle (shuttle.rs): turn knobs with a dial; everything shown big and said out loud ----

    /// Shows `show` big for a moment, and says `speak` (if speech is on).
    /// The Voice button (and holding Shuttle button 2): the spoken words on or off. Kept as a setting.
    fn toggle_voice(&mut self) {
        self.sh_speak = !self.sh_speak;
        self.store();
        self.sh_toast = Some((if self.sh_speak { tr("Voice on") } else { tr("Voice off") }.into(), Instant::now()));
        if self.sh_speak {
            shuttle::say(tr("Voice on"));
        }
    }

    /// The Double sliders (how late, how out of tune, how loud, how wide), in the bottom bar's own room while Double
    /// is on: two rows, Reset, and the way back to the buttons. Nothing covers the FM-1's screen, nothing shrinks it.
    fn double_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Double off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_double();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.double_view = false;
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, scale: f32, name: &str, unit: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32 / scale;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix(unit).max_decimals(1)).on_hover_text(tip);
                    if r.changed() {
                        a.store((v * scale).round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &double::DELAY, 5.0..=50.0, 10.0, tr("Delay"), " ms", tr("How late the second take is"));
                slide(ui, &double::DRIFT, 0.0..=5.0, 10.0, tr("Drift"), " ms", tr("How much its timing wanders: how far out of tune it goes"));
                slide(ui, &double::LEVEL, 0.0..=150.0, 1.0, tr("Level"), "%", tr("How loud the second take is"));
                slide(ui, &double::WIDTH, 0.0..=100.0, 1.0, tr("Width"), "%", tr("Where it sits: 0 in the middle, 100 hard right"));
                if ui.button(tr("Reset")).on_hover_text(tr("The Double sliders back to where they start")).clicked() {
                    for (s, x) in [&double::DELAY, &double::DRIFT, &double::LEVEL, &double::WIDTH].iter().zip(double::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed = true;
                }
                        if changed {
                    self.store();
                }
            
            });
        });
    }

    /// An effect's sliders: in the bar's room when the bar is open; when it's folded, over the on-screen piano and the
    /// Settings strip. Either way the FM-1's screen keeps its size.
    fn bar_room(ctx: &egui::Context, bar_h: f32, folded: bool, sliders: impl FnOnce(&mut egui::Ui)) {
        let frame = egui::Frame::new().fill(LID_BG).inner_margin(egui::Margin { left: 28, right: 28, top: 12, bottom: 12 });
        if !folded {
            egui::TopBottomPanel::bottom("buttons").exact_height(bar_h).show_separator_line(false).frame(frame).show(ctx, |ui| { egui::ScrollArea::horizontal().show(ui, sliders); });
            return;
        }
        egui::TopBottomPanel::bottom("settings_fold").exact_height(60.0).show_separator_line(false)
            .frame(egui::Frame::new().fill(LID_BG)).show(ctx, |_| {});
        egui::Area::new(egui::Id::new("effect_sliders")).order(egui::Order::Middle).anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(ctx.screen_rect().width() - 56.0);
                ui.set_min_height(192.0 - 24.0);
                ui.spacing_mut().item_spacing.y = 3.0;      // (the tallest, Wright and Sieve, end under the FM-1's screen)
                egui::ScrollArea::horizontal().show(ui, sliders);
            });
        });
    }

    /// The Taj Mahal's sliders, in the bar's room as Shimmer's.
    fn taj_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Taj Mahal off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_taj();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.taj_view = false;
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, scale: f32, name: &str, unit: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32 / scale;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix(unit).max_decimals(1)).on_hover_text(tip);
                    if r.changed() {
                        a.store((v * scale).round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &taj::HANG, 3.0..=30.0, 10.0, tr("Hang"), " s", tr("How long a note hangs under the dome (the real one: about 20 seconds)"));
                slide(ui, &taj::MARBLE, 0.0..=100.0, 1.0, tr("Marble"), "%", tr("How bright the stone answers"));
                slide(ui, &taj::LEVEL, 0.0..=150.0, 1.0, tr("Level"), "%", tr("How loud the space is, beside the FM-1 itself"));
                if ui.button(tr("Reset")).on_hover_text(tr("The Taj Mahal's sliders back to where they start")).clicked() {
                    for (s, x) in [&taj::HANG, &taj::MARBLE, &taj::LEVEL].iter().zip(taj::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed = true;
                }
                if changed {
                    self.store();
                }
            });
        });
    }

    /// Taj Mahal (taj.rs) on or off: the button.
    fn toggle_taj(&mut self) {
        if self.taj.take().is_some() {
            self.sh_say(tr("Taj Mahal off").into(), "Taj Mahal off");
        } else {
            match taj::start() {
                Ok(s) => {
                    self.taj = Some(s);
                    self.taj_open();
                    self.sh_say(tr("Taj Mahal on: the FM-1 under the marble dome").into(), "Taj Mahal on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Its sliders take the bar's room: the other effects' step aside.
    fn taj_open(&mut self) {
        (self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view, self.tube_view) = (false, false, false, false, false, false, false, false);
        self.juno_view = false;
        self.guitar_view = None;
        self.taj_view = true;
        self.taj_others = self.other_views();
    }

    /// The other effects' sliders shown now, a bit each.
    fn other_views(&self) -> u32 {
        [self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view, self.juno_view, self.tube_view, self.guitar_view.is_some()]
            .iter().enumerate().fold(0, |m, (i, on)| m | (*on as u32) << i)
    }

    /// The Shimmer sliders (how long the space lasts, how much climbs an octave, the echo, how loud), in the bottom
    /// bar's own room while Shimmer is on, as Double's: nothing covers the FM-1's screen, nothing shrinks it.
    fn shimmer_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Shimmer off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_shimmer();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.shimmer_view = false;
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, scale: f32, name: &str, unit: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32 / scale;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix(unit).max_decimals(1)).on_hover_text(tip);
                    if r.changed() {
                        a.store((v * scale).round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &shimmer::SPACE, 1.0..=15.0, 10.0, tr("Space"), " s", tr("How long the sound rings on after you let go"));
                slide(ui, &shimmer::SHIMMER, 0.0..=100.0, 1.0, tr("Shimmer"), "%", tr("How much of the ringing climbs an octave, glowing"));
                slide(ui, &shimmer::ECHO, 0.0..=900.0, 1.0, tr("Echo"), " ms", tr("Time between echoes, bouncing left and right (0: no echoes)"));
                slide(ui, &shimmer::LEVEL, 0.0..=150.0, 1.0, tr("Level"), "%", tr("How loud the space is, beside the FM-1 itself"));
                if ui.button(tr("Reset")).on_hover_text(tr("The Shimmer sliders back to where they start")).clicked() {
                    for (s, x) in [&shimmer::SPACE, &shimmer::SHIMMER, &shimmer::ECHO, &shimmer::LEVEL].iter().zip(shimmer::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed = true;
                }
                if changed {
                    self.store();
                }
            });
        });
    }

    /// The Leslie switch (Slow / Fast, the organ's half-moon) and sliders (Drive, Level, Width), in the bottom bar's own
    /// room while Leslie is on, as Double's: nothing covers the FM-1's screen, nothing shrinks it.
    fn leslie_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Leslie off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_leslie();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.leslie_view = false;
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let fast = leslie::FAST.load(std::sync::atomic::Ordering::Relaxed);
                let label = if fast { tr("Fast") } else { tr("Slow") };
                let horn = leslie::HORN_NOW.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0;
                ui.vertical(|ui| {
                    ui.set_max_width(130.0);
                    let b = egui::Button::new(egui::RichText::new(label).size(18.0).strong()).fill(if fast { Color32::from_rgb(200, 90, 30) } else { Color32::from_rgb(40, 90, 150) });
                    if ui.add_sized([110.0, 34.0], b).on_hover_text(tr("Slow (chorale) or Fast (tremolo): the organ's switch. Flip it and hear the speaker speed up or slow down, the heavy drum a few seconds behind the horn. Key: O")).clicked() {
                        self.leslie_flip();
                    }
                    ui.label(egui::RichText::new(format!("{:.1} {}", horn, tr("turns/s"))).color(Color32::from_gray(200))).on_hover_text(tr("How fast the horn spins now"));
                    ui.label(egui::RichText::new(tr("Best: hear only this computer")).color(Color32::from_rgb(255, 200, 90)))
                        .on_hover_text(tr("A real Leslie is all spin. The FM-1's own output plays it plain at the same time and hides the spin: listen through this computer's speakers or headphones, with the FM-1's own output turned off."));
                });
                self.own_sound_slider(ui);
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix("%").max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &leslie::DRIVE, 0.0..=100.0, tr("Drive"), tr("How hard the Leslie's tube amp is pushed: warm grit"));
                slide(ui, &leslie::LEVEL, 0.0..=150.0, tr("Level"), tr("How loud the spinning speaker is, beside the FM-1 itself"));
                slide(ui, &leslie::WIDTH, 0.0..=100.0, tr("Width"), tr("How far it sweeps left and right"));
                if ui.button(tr("Reset")).on_hover_text(tr("The Leslie sliders back to where they start")).clicked() {
                    for (s, x) in [&leslie::DRIVE, &leslie::LEVEL, &leslie::WIDTH].iter().zip(leslie::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed = true;
                }
                if changed {
                    self.store();
                }
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            });
        });
    }

    fn sieve_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Sieve off")).min_size(egui::vec2(110.0, 32.0))).clicked() {
                    self.toggle_sieve();
                }
                if ui.add(egui::Button::new(tr("Buttons")).min_size(egui::vec2(110.0, 32.0))).on_hover_text(tr("The bar's buttons (Gate there brings these back)")).clicked() {
                    self.sieve_view = false;
                }
                if ui.add(egui::Button::new(tr("Reset")).min_size(egui::vec2(110.0, 32.0))).on_hover_text(tr("Sieve's sliders and switches back to where they start")).clicked() {
                    for (s, x) in sieve::sliders().iter().zip(sieve::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    for s in sieve::switches() {
                        s.store(false, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.store();
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let mut changed = false;
                let mut flip = false;
                let sw = sieve::switches();
                let names = [
                    ("Auto", "The threshold follows the loudest frequency: Threshold is then how far below it still passes"),
                    ("Freeze", "Keeps the frequencies open now, whatever comes in"),
                    ("Delta", "The opposite: only what the gate takes away"),
                ];
                let switch = |ui: &mut egui::Ui, i: usize, changed: &mut bool| {
                    let on = sw[i].load(std::sync::atomic::Ordering::Relaxed);
                    if ui.scope(|ui| { ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend); ui.add_sized([100.0, 36.0], egui::SelectableLabel::new(on, tr(names[i].0))) }).inner.on_hover_text(tr(names[i].1)).clicked() {
                        sw[i].store(!on, std::sync::atomic::Ordering::Relaxed);
                        *changed = true;
                    }
                };
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, top: f32, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, 0.0..=top).text(name).strip().max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &sieve::THRESHOLD, 100.0, tr("Threshold"), tr("How loud a frequency must be to pass: up, more goes (with Auto: down, only the loudest stay)"));
                slide(ui, &sieve::TILT, 100.0, tr("Tilt"), tr("50 is even; up, the highs pass more easily; down, the lows do"));
                slide(ui, &sieve::SHARP, 100.0, tr("Sharp"), tr("100: each frequency on its own; down, an open frequency takes its neighbours along"));
                slide(ui, &sieve::ATTACK, 100.0, tr("Attack"), tr("How fast a frequency fades in when it passes"));
                slide(ui, &sieve::RELEASE, 100.0, tr("Release"), tr("How long a frequency rings on after it stops passing: long, like a reverb"));
                slide(ui, &sieve::MIX, 100.0, tr("Mix"), tr("The gate against the sound as it was"));
                slide(ui, &sieve::LOW, 100.0, tr("Low"), tr("Frequencies below this are left alone (0: none)"));
                slide(ui, &sieve::HIGH, 100.0, tr("High"), tr("Frequencies above this are left alone (100: none)"));
                slide(ui, &sieve::LEVEL, 150.0, tr("Level"), tr("How loud Sieve is"));
                ui.vertical(|ui| {
                    ui.set_min_width(80.0);
                    for i in 0..3 { switch(ui, i, &mut flip); }
                });
                if changed || flip {
                    self.store();
                }
            });
        });
    }

    fn tape_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Wright off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_tape();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.tape_view = false;
                }
                if ui.add(egui::Button::new(tr("Reset")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("Wright's sliders and heads back to where they start")).clicked() {
                    for (s, x) in [&tapeecho::SPEED, &tapeecho::SWELL, &tapeecho::WEAR, &tapeecho::ECHO, &tapeecho::LEVEL].iter().zip(tapeecho::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    for (h, on) in tapeecho::HEADS.iter().zip([true, false, true]) {
                        h.store(on, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.store();
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let mut changed = false;
                ui.vertical(|ui| {
                    ui.set_min_width(150.0);
                    ui.label(egui::RichText::new(tr("Heads:")).color(Color32::from_rgb(255, 200, 90)));
                    ui.horizontal(|ui| {
                    for (h, (name, tip)) in tapeecho::HEADS.iter().zip([("S", "Short: the closest echo"), ("M", "Medium"), ("L", "Long: the furthest echo")]) {
                        let on = h.load(std::sync::atomic::Ordering::Relaxed);
                        if ui.add_sized([44.0, 30.0], egui::SelectableLabel::new(on, name)).on_hover_text(tr(tip)).clicked() {
                            h.store(!on, std::sync::atomic::Ordering::Relaxed);
                            changed = true;
                        }
                    }
                    });
                });
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix("%").max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &tapeecho::SPEED, 0.0..=100.0, tr("Speed"), tr("The tape's speed: 50 is the machine's own; down, the echoes further apart (and the pitch slides while it moves)"));
                slide(ui, &tapeecho::SWELL, 0.0..=100.0, tr("Swell"), tr("How much comes back round: more repeats, and at the top it sings by itself"));
                slide(ui, &tapeecho::WEAR, 0.0..=100.0, tr("Wear"), tr("The tape's age: wow, flutter, hiss and a duller top"));
                slide(ui, &tapeecho::ECHO, 0.0..=100.0, tr("Echo"), tr("How loud the echoes are"));
                slide(ui, &tapeecho::LEVEL, 0.0..=150.0, tr("Level"), tr("How loud Wright is"));
                if changed {
                    self.store();
                }
            });
        });
    }

    fn tube_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Tube off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_tube();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Meter there brings these back)")).clicked() {
                    self.tube_view = false;
                }
                if ui.add(egui::Button::new(tr("Reset")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The Tube sliders back to where they start")).clicked() {
                    for (s, x) in tube::sliders().iter().zip(tube::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.store();
                }
            });
            // the meter: how many dB the tube is pulling the sound down now, as the original's needle
            ui.vertical(|ui| {
                let gr = tube::REDUCTION.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(150.0, 86.0), egui::Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 6.0, Color32::from_rgb(236, 214, 160));
                let c = egui::pos2(rect.center().x, rect.bottom() - 8.0);
                let ang = |db: f32| std::f32::consts::PI * (0.85 - 0.7 * (db.min(20.0) / 20.0));
                for db in [0.0f32, 2.0, 4.0, 6.0, 10.0, 15.0, 20.0] {
                    let a = ang(db);
                    let (u, v) = (a.cos(), -a.sin());
                    p.line_segment([c + egui::vec2(u, v) * 58.0, c + egui::vec2(u, v) * 66.0], egui::Stroke::new(1.5, Color32::from_gray(40)));
                    p.text(c + egui::vec2(u, v) * 74.0, egui::Align2::CENTER_CENTER, format!("{}", db as i32), egui::FontId::proportional(10.0), Color32::from_gray(40));
                }
                let a = ang(gr);
                p.line_segment([c, c + egui::vec2(a.cos(), -a.sin()) * 64.0], egui::Stroke::new(2.0, Color32::from_rgb(160, 30, 20)));
                p.circle_filled(c, 4.0, Color32::from_gray(30));
                ui.label(egui::RichText::new(trf("Squeezing {} dB", &[&format!("{gr:.1}")])).color(Color32::from_rgb(255, 200, 90)));
                ui.ctx().request_repaint_after(Duration::from_millis(50));
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.set_max_width(130.0);
                ui.label(egui::RichText::new(tr("Best: hear only this computer")).color(Color32::from_rgb(255, 200, 90)))
                    .on_hover_text(tr("Tube changes the sound itself. The FM-1's own output plays it plain at the same time: listen through this computer's speakers or headphones, with the FM-1's own output turned off."));
                });
                self.own_sound_slider(ui);
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix("%").max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &tube::INPUT, 0.0..=100.0, tr("Input"), tr("How hard the sound drives the tube: up, it squeezes harder (soft at first, a limiter at the top), as on the original"));
                slide(ui, &tube::RECOVERY, 0.0..=100.0, tr("Recovery"), tr("How fast the tube lets go after a loud note: down, quick and lively; up, slow and smooth"));
                slide(ui, &tube::WARMTH, 0.0..=100.0, tr("Warmth"), tr("The tubes and transformers: up, rounder and warmer, more of the second harmonic"));
                slide(ui, &tube::MIX, 0.0..=100.0, tr("Mix"), tr("The squeezed sound against the plain one (below 100: parallel compression, punch with the peaks kept)"));
                slide(ui, &tube::LEVEL, 0.0..=150.0, tr("Level"), tr("How loud Tube is"));
                if changed {
                    self.store();
                }
            });
        });
    }

    fn studio_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Abbey off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_studio();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.studio_view = false;
                }
                if ui.add(egui::Button::new(tr("Reset")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The Abbey sliders back to where they start")).clicked() {
                    for (s, x) in [&studio::TAPE, &studio::COMPRESS, &studio::CHAMBER, &studio::ECHO, &studio::LEVEL].iter().zip(studio::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.store();
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.set_max_width(130.0);
                ui.label(egui::RichText::new(tr("Best: hear only this computer")).color(Color32::from_rgb(255, 200, 90)))
                    .on_hover_text(tr("Abbey changes the sound itself (tape, compressor). The FM-1's own output plays it plain at the same time: listen through this computer's speakers or headphones, with the FM-1's own output turned off."));
                });
                self.own_sound_slider(ui);
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix("%").max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &studio::TAPE, 0.0..=100.0, tr("Tape"), tr("A tube tape machine: warm saturation, a bump in the lows, the top gently rounded"));
                slide(ui, &studio::COMPRESS, 0.0..=100.0, tr("Compress"), tr("A slow tube compressor: loud notes pulled down, quiet ones lifted"));
                slide(ui, &studio::CHAMBER, 0.0..=100.0, tr("Chamber"), tr("The echo chamber: a bright stone room around the sound"));
                slide(ui, &studio::ECHO, 0.0..=100.0, tr("Echo"), tr("A tape echo feeding the chamber: short repeats that bloom into the room"));
                slide(ui, &studio::LEVEL, 0.0..=150.0, tr("Level"), tr("How loud Abbey is"));
                if changed {
                    self.store();
                }
            });
        });
    }

    /// The guitars' pictures (our own drawings, assets/guitars), made into textures once.
    fn guitar_textures(&mut self, ctx: &egui::Context) {
        if !self.guitar_tex.is_empty() {
            return;
        }
        const PX: [&[u8]; guitar::KINDS] = [
            include_bytes!("../assets/guitars/guitar_00.rgba"), include_bytes!("../assets/guitars/guitar_01.rgba"),
            include_bytes!("../assets/guitars/guitar_02.rgba"), include_bytes!("../assets/guitars/guitar_03.rgba"),
            include_bytes!("../assets/guitars/guitar_04.rgba"), include_bytes!("../assets/guitars/guitar_05.rgba"),
            include_bytes!("../assets/guitars/guitar_06.rgba"), include_bytes!("../assets/guitars/guitar_07.rgba"),
            include_bytes!("../assets/guitars/guitar_08.rgba"), include_bytes!("../assets/guitars/guitar_09.rgba"),
            include_bytes!("../assets/guitars/guitar_10.rgba"), include_bytes!("../assets/guitars/guitar_11.rgba"),
            include_bytes!("../assets/guitars/guitar_12.rgba"), include_bytes!("../assets/guitars/guitar_13.rgba"),
        ];
        self.guitar_tex = PX.iter().enumerate()
            .map(|(k, px)| ctx.load_texture(format!("guitar{k}"), egui::ColorImage::from_rgba_unmultiplied([64, 128], px), egui::TextureOptions::LINEAR))
            .collect();
    }

    /// Beside each "Best: hear only this computer": a slider for the FM-1's own sound (its MASTER), so it can be turned
    /// down right there. The FM-1's MASTER knob on the screen moves with it.
    fn own_sound_slider(&mut self, ui: &mut egui::Ui) {
        let mut pct = (self.knobs.master / 1023.0 * 100.0).clamp(0.0, 100.0);
        let r = ui.scope(|ui| {
            ui.add(crate::proslider::ProSlider::new(&mut pct, 0.0..=100.0).text(tr("FM-1's own sound")).strip().suffix("%").max_decimals(0))
        }).inner.on_hover_text(tr("Slide it to 0 to hear only this computer: the FM-1's MASTER goes down, so its own speaker and headphones go quiet. If this computer goes quiet too, set USB AUDIO to FULL on the FM-1 (SLOOP: hold HOME, SELECT to AUDIO, KNOB 2 to FULL)."));
        if r.changed() {
            let v = (pct / 100.0 * 1023.0).round() as u16;
            self.knobs.set_master(v);
            self.send_knob(&knobs::master(v));
        }
    }

    /// How this FM-1's own speaker and headphones can be silenced from here, its USB sound kept.
    fn mute_way(&self) -> MuteWay {
        let Some(link) = &self.link else { return MuteWay::None };
        if link.fb.can_mute() {
            return MuteWay::Own;
        }
        let s = self.shared.lock().unwrap();
        let shrub = s.shrub_seen || s.identity.as_deref().is_some_and(|id| OWN_BIG_SCREEN.iter().any(|o| id.starts_with(o)));
        mute_way(link.fb.is_active(), shrub, s.lights.is_some())
    }

    /// Muted from here now, whichever way.
    fn is_muted(&self) -> bool {
        self.fm1_muted.is_some() || self.op7_muted
    }

    /// Dim the FM-1's own screen, or bright again as it was. Gold while it's dim. (Settings has the steps between.)
    fn dim_button(&mut self, ui: &mut egui::Ui, at: Rect) {
        let dim = self.dimmable && self.screen_bright == SCREEN_STOPS[0];
        let text = egui::RichText::new(if dim { tr("FM-1 dimmed") } else { tr("Dim FM-1") }).size(18.0);
        let button = if dim { egui::Button::new(text.strong().color(Color32::from_rgb(20, 24, 30))).fill(Color32::from_rgb(255, 200, 60)) } else { egui::Button::new(text) };
        let r = ui.add_enabled_ui(self.dimmable, |ui| ui.put(at, button)).inner
            .on_hover_text(tr("Make the FM-1's own screen dark, for a dark stage or to rest it. Click again to make it bright"))
            .on_disabled_hover_text(tr("This firmware can't dim its screen from here"));
        if r.clicked() {
            self.screen_bright = if dim { self.bright_before.max(SCREEN_STOPS[1]) } else { self.bright_before = self.screen_bright; SCREEN_STOPS[0] };
            ui.ctx().request_repaint();          // the next frame sends it (dim_sync)
            self.store();
        }
    }

    /// Mute, as on a TV remote: the FM-1's own speaker and headphones silent, its USB sound kept. Red while muted.
    fn mute_button(&mut self, ui: &mut egui::Ui, at: Rect) {
        let (way, muted) = (self.mute_way(), self.is_muted());
        let text = egui::RichText::new(if muted { tr("FM-1 muted") } else { tr("Mute FM-1") }).size(18.0);
        let button = if muted { egui::Button::new(text.strong().color(Color32::WHITE)).fill(Color32::from_rgb(178, 34, 34)) } else { egui::Button::new(text) };
        let r = ui.add_enabled_ui(muted || way != MuteWay::None, |ui| ui.put(at, button)).inner
            .on_hover_text(if way == MuteWay::Shrub { tr(SHRUB_MUTE) } else { tr("Silence the FM-1's own speaker and headphones. This computer still gets its sound over USB. Click again to hear the FM-1") })
            .on_disabled_hover_text(tr("This firmware can't mute its own speaker from here. Plug something into the FM-1's headphone jack instead: that silences the speaker"));
        if r.clicked() {
            self.mute_clicked();
        }
    }

    /// The Mute FM-1 button: muted, or heard again; or how to do it on the FM-1 itself (SHRUB).
    fn mute_clicked(&mut self) {
        if self.fm1_muted.is_some() {
            return self.mute_fm1(false);
        }
        match self.mute_way() {
            MuteWay::Own => {
                self.op7_muted = !self.op7_muted;
                if self.op7_muted {
                    self.sh_say(tr("FM-1 muted: only this computer plays").into(), "F M 1 muted");
                } else {
                    self.sh_say(tr("FM-1's own sound back on").into(), "F M 1 sound back on");
                }
            }
            MuteWay::Master => self.mute_fm1(true),
            MuteWay::Shrub => self.sh_say(tr(SHRUB_MUTE).into(), "On SHRUB, press G L O three times. Turn SELECT to PORTS. Turn ALGORITHM to USB LEVEL. Turn any knob to speaker off."),
            MuteWay::None => {}
        }
    }

    /// Mute FM-1 on or off by its MASTER: to 0, or back to where it was.
    fn mute_fm1(&mut self, on: bool) {
        if on {
            let was = self.knobs.master.round().clamp(0.0, 1023.0) as u16;
            self.fm1_muted = Some(if was == 0 { 512 } else { was });
            self.mute_quiet = 0.0;
            self.mute_heard = f32::from_bits(scope::FM1_PEAK.load(std::sync::atomic::Ordering::Relaxed)) >= 1e-4;
            self.looked = None;   // (listening starts now)
            self.knobs.set_master(0);
            self.send_knob(&knobs::master(0));
            self.sh_say(tr("FM-1 muted: only this computer plays").into(), "F M 1 muted");
        } else if let Some(v) = self.fm1_muted.take() {
            self.send_knob(&knobs::master(v));
            self.knobs.set_master(v);
            self.sh_say(tr("FM-1's own sound back on").into(), "F M 1 sound back on");
        }
    }

    /// Each frame: mute kept in step with the FM-1. The FM-1 gone, or its real MASTER knob turned: not muted any more.
    /// And if keys are played but no sound comes in over USB (a firmware whose USB sound follows MASTER, with USB AUDIO
    /// not on FULL), MASTER goes back up and the app says how to set it. Without having heard the FM-1 over USB at all
    /// (no permission to listen, say) it can't tell: it stays muted and only says what to check.
    fn mute_safety(&mut self, dt: f32) {
        if self.link.is_none() {
            self.fm1_muted = None;   // (plugged in again, it starts with its own sound on)
            self.op7_muted = false;
            return;
        }
        if let Some(l) = &self.link {
            l.fb.mute(self.op7_muted);
        }
        if self.fm1_muted.is_none() {
            return;
        }
        if self.knobs.master > 0.0 {
            self.fm1_muted = None;   // (MASTER turned, on the FM-1 or on the screen: it has its sound back)
            return;
        }
        let played = keys::PLAYED_AT.lock().map(|v| v.iter().any(|(_, t)| t.elapsed() < Duration::from_millis(400))).unwrap_or(false);
        let peak = if self.guitar.is_some() { &guitar::IN_PEAK } else { &scope::FM1_PEAK };
        let peak = f32::from_bits(peak.load(std::sync::atomic::Ordering::Relaxed));
        if peak >= 1e-4 {
            self.mute_heard = true;
            self.mute_quiet = 0.0;
        } else if played {
            self.mute_quiet += dt;
        }
        if self.mute_quiet > 1.2 {
            if self.mute_heard || self.guitar.is_some() {
                self.mute_fm1(false);
                self.sh_say(tr("The FM-1 went silent over USB too: set USB AUDIO to FULL on the FM-1 (hold HOME, SELECT to AUDIO, KNOB 2 to FULL), then Mute FM-1 again").into(),
                    "Set USB audio to full on the F M 1 first");
            } else {
                self.mute_quiet = f32::MIN;   // (said once)
                self.sh_say(tr("FM-1 muted. If this computer goes quiet too, set USB AUDIO to FULL on the FM-1 (hold HOME, SELECT to AUDIO, KNOB 2 to FULL)").into(),
                    "F M 1 muted. If this computer goes quiet too, set USB audio to full on the F M 1");
            }
        }
    }

    /// One guitar picked or let go; the engine runs while any is picked.
    fn pick_guitar(&mut self, k: usize) {
        let on = !guitar::PICKED[k].load(std::sync::atomic::Ordering::Relaxed);
        guitar::PICKED[k].store(on, std::sync::atomic::Ordering::Relaxed);
        let any = (0..guitar::KINDS).any(|k| guitar::PICKED[k].load(std::sync::atomic::Ordering::Relaxed));
        if any && self.guitar.is_none() {
            match guitar::Guitar::start() {
                Ok(g) => self.guitar = Some(g),
                Err(why) => {
                    guitar::PICKED[k].store(false, std::sync::atomic::Ordering::Relaxed);
                    self.sh_say(tr(why).into(), why);
                    return;
                }
            }
        } else if !any {
            self.guitar = None;
            self.guitar_view = None;
        }
        let name = guitar::NAMES[k];
        if on { self.sh_say(trf("{} on", &[&name]), &format!("{name} on")) } else { self.sh_say(trf("{} off", &[&name]), &format!("{name} off")) }
    }

    /// The Guitars drawer: the baker's dozen, each with its picture; any number picked at once.
    fn guitars_drawer(&mut self, ctx: &egui::Context) {
        self.guitar_textures(ctx);
        let mut close = false;
        let mut clicked = None;
        let mut pedals = None;
        let mut mix_changed = false;
        let mut mute_click = false;
        egui::Area::new(egui::Id::new("guitars_drawer")).order(egui::Order::Foreground)
            .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(10.0, -(self.bar_h + 6.0)))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(Color32::from_gray(34)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("🎸 {}", tr("Guitars: a Baker's Dozen"))).size(20.0).strong().color(Color32::from_rgb(255, 210, 31)));
                        ui.add_space(20.0);
                        if ui.button(tr("Close")).clicked() {
                            close = true;
                        }
                    });
                    ui.label(egui::RichText::new(tr("Pick one or several: they play together. Best with a lead sound, one note at a time.")).color(Color32::from_gray(170)));
                    ui.horizontal(|ui| {
                        ui.label(tr("FM-1"));
                        ui.spacing_mut().slider_width = 220.0;
                        let mut m = guitar::MIX.load(std::sync::atomic::Ordering::Relaxed) as f32;
                        let r = ui.add(crate::proslider::ProSlider::new(&mut m, 0.0..=100.0).show_value(false))
                            .on_hover_text(tr("Mix: all the way right, the guitars only (the FM-1's plain sound muted here); left, the FM-1 plain; between, a blend. The FM-1's own speaker still plays: plug headphones into the FM-1 to quiet it, and listen on this computer."));
                        if r.changed() {
                            guitar::MIX.store(m.round() as u32, std::sync::atomic::Ordering::Relaxed);
                        }
                        if r.drag_stopped() || (r.changed() && !r.dragged()) {
                            mix_changed = true;
                        }
                        ui.label(tr("Guitar"));
                        ui.add_space(16.0);
                        if ui.selectable_label(self.is_muted(), if self.is_muted() { tr("FM-1 muted") } else { tr("Mute FM-1") })
                            .on_hover_text(tr("Mute FM-1: the FM-1's own speaker and headphones silent (its MASTER to 0), so you hear only the guitars here. Needs SLOOP's USB AUDIO set to FULL (on the FM-1: hold HOME, SELECT to AUDIO, KNOB 2 to FULL): then the sound the guitars play from stays full. Click again to put MASTER back."))
                            .clicked() {
                            mute_click = true;
                        }
                    });
                    ui.add_space(6.0);
                    egui::Grid::new("guitars_grid").spacing([6.0, 6.0]).show(ui, |ui| {
                        for k in 0..guitar::KINDS {
                            let on = guitar::is_on(k);
                            ui.vertical_centered(|ui| {
                                ui.set_width(84.0);
                                // a tile: the guitar's picture over its name, lit gold while it plays
                                let (rect, r) = ui.allocate_exact_size(egui::vec2(84.0, 100.0), egui::Sense::click());
                                let r = r.on_hover_text(tr(GUITAR_TIPS[k]));
                                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, guitar::NAMES[k]));
                                let fill = if on { Color32::from_rgb(70, 58, 20) } else if r.hovered() { Color32::from_gray(60) } else { Color32::from_gray(46) };
                                let stroke = if on { egui::Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 31)) } else { egui::Stroke::new(1.0_f32, Color32::from_gray(80)) };
                                ui.painter().rect(rect, 8.0, fill, stroke, egui::StrokeKind::Inside);
                                let img = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 38.0), egui::vec2(32.0, 64.0));
                                egui::Image::new(&self.guitar_tex[k]).paint_at(ui, img);
                                ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 14.0), egui::Align2::CENTER_CENTER, guitar::NAMES[k],
                                    egui::FontId::proportional(15.0), if on { Color32::from_rgb(255, 210, 31) } else { Color32::from_gray(225) });
                                if r.clicked() {
                                    clicked = Some(k);
                                }
                                if on && ui.add(egui::Button::new(egui::RichText::new(tr("Pedals")).size(12.0)).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(84.0, 0.0))).on_hover_text(tr("This guitar's sliders")).clicked() {
                                    pedals = Some(k);
                                }
                            });
                            if k == 6 {
                                ui.end_row();
                            }
                        }
                    });
                });
            });
        if let Some(k) = clicked {
            self.pick_guitar(k);
        }
        if mix_changed {
            self.store();
        }
        if mute_click {
            self.mute_clicked();
        }
        if let Some(k) = pedals {
            self.guitar_view = Some(k);
            self.guitars_open = false;
            // the guitar's sliders take the bar's place: the other effects' sliders step aside
            (self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view, self.tube_view) = (false, false, false, false, false, false, false, false);
        }
        if close {
            self.guitars_open = false;
        }
    }

    /// One guitar's sliders, in the bar's place.
    fn guitar_sliders(&mut self, ui: &mut egui::Ui, k: usize) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(format!("🎸 {}", guitar::NAMES[k])).size(20.0).strong().color(Color32::from_rgb(255, 210, 31)));
                if ui.add(egui::Button::new(tr("Guitars")).min_size(egui::vec2(110.0, 30.0))).on_hover_text(tr("Back to the Guitars drawer")).clicked() {
                    self.guitar_view = None;
                    self.guitars_open = true;
                }
                if ui.add(egui::Button::new(tr("Buttons")).min_size(egui::vec2(110.0, 30.0))).on_hover_text(tr("The bar's buttons")).clicked() {
                    self.guitar_view = None;
                }
                if ui.add(egui::Button::new(tr("Reset")).min_size(egui::vec2(110.0, 30.0))).on_hover_text(tr("This guitar's sliders back to where they start")).clicked() {
                    for (a, x) in guitar::SLIDERS[k].iter().zip(guitar::DEFAULTS[k]) {
                        a.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.store();
                }
            });
            ui.add_space(12.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.set_max_width(130.0);
                ui.label(egui::RichText::new(tr("Best: hear only this computer")).color(Color32::from_rgb(255, 200, 90)))
                    .on_hover_text(tr("The guitar changes the sound itself. The FM-1's own output plays it plain at the same time: listen through this computer's speakers or headphones, with the FM-1's own output turned off."));
                });
                self.own_sound_slider(ui);
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, i: usize, name: &str, tip: &str| {
                    let a = &guitar::SLIDERS[k][i];
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, 0.0..=if i == 4 { 150.0 } else { 100.0 }).text(name).strip().max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                let names = GUITAR_SLIDERS[k];
                slide(ui, 0, tr(names[0].0), tr(names[0].1));
                slide(ui, 1, tr(names[1].0), tr(names[1].1));
                slide(ui, 2, tr(names[2].0), tr(names[2].1));
                slide(ui, 3, tr(names[3].0), tr(names[3].1));
                slide(ui, 4, tr("Level"), tr("How loud this guitar is"));
                if changed {
                    self.store();
                }
            });
        });
    }

    /// Juno Chorus's buttons (I, II, I+II, as on the Juno-60's panel) and sliders (Mix, Dry), in the bottom bar's own
    /// room while it's on, as Double's: nothing covers the FM-1's screen, nothing shrinks it.
    fn juno_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Juno Chorus off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_juno();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.juno_view = false;
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let now = juno::MODE.load(std::sync::atomic::Ordering::Relaxed);
                ui.vertical(|ui| {
                    ui.set_max_width(230.0);
                    ui.horizontal(|ui| {
                    for (m, tip) in [(1, tr("I: a slow, gentle sweep (0.5 times a second), the Juno's classic pad sound")),
                                     (2, tr("II: deeper-feeling and faster (0.86 times a second): lush strings")),
                                     (3, tr("I+II: both buttons held, a fast shallow shimmer (almost 10 times a second): a Leslie-like wobble"))] {
                        let on = now == m;
                        let b = egui::Button::new(egui::RichText::new(juno::mode_name(m)).size(18.0).strong().color(if on { Color32::BLACK } else { Color32::WHITE }))
                            .fill(if on { Color32::from_rgb(240, 192, 64) } else { Color32::from_gray(60) });
                        if ui.add_sized([70.0, 34.0], b).on_hover_text(tip).clicked() && !on {
                            self.juno_mode(m);
                        }
                    }
                    });
                    ui.label(egui::RichText::new(tr("Best: hear only this computer")).color(Color32::from_rgb(255, 200, 90)))
                        .on_hover_text(tr("The chorus is the plain sound and the sweeping copy together. If the FM-1's own output is heard too, turn Dry down to 0 (the FM-1 brings the plain sound)."));
                });
                self.own_sound_slider(ui);
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix("%").max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &juno::MIX, 0.0..=150.0, tr("Mix"), tr("How loud the sweeping copy is: more is wider and more watery"));
                slide(ui, &juno::DRY, 0.0..=100.0, tr("Dry"), tr("How loud the plain sound is on this computer (0 when the FM-1's own output is heard too)"));
                if ui.button(tr("Reset")).on_hover_text(tr("Juno Chorus back to where it starts: I, Mix 100%, Dry 100%")).clicked() {
                    for (s, x) in [&juno::MODE, &juno::MIX, &juno::DRY].iter().zip(juno::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed = true;
                }
                if changed {
                    self.store();
                }
            });
        });
    }

    fn melancholy_sliders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if ui.add(egui::Button::new(tr("Melancholy off")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).clicked() {
                    self.toggle_melancholy();
                }
                if ui.add(egui::Button::new(tr("Buttons")).wrap_mode(egui::TextWrapMode::Extend).min_size(egui::vec2(150.0, 32.0))).on_hover_text(tr("The bar's buttons (Sliders there brings these back)")).clicked() {
                    self.melancholy_view = false;
                }
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.set_max_width(130.0);
                ui.label(egui::RichText::new(tr("Best: hear only this computer")).color(Color32::from_rgb(255, 200, 90)))
                    .on_hover_text(tr("Melancholy changes the sound itself. The FM-1's own output plays it plain at the same time: listen through this computer's speakers or headphones, with the FM-1's own output turned off."));
                });
                self.own_sound_slider(ui);
                let mut changed = false;
                let mut slide = |ui: &mut egui::Ui, a: &std::sync::atomic::AtomicU32, range: std::ops::RangeInclusive<f32>, name: &str, tip: &str| {
                    let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut v, range).text(name).strip().suffix("%").max_decimals(0)).on_hover_text(tip);
                    if r.changed() {
                        a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                };
                slide(ui, &melancholy::NOSTALGIA, 0.0..=100.0, tr("Nostalgia"), tr("An old tape machine: the pitch wavers slowly, the top is rolled off, warm"));
                slide(ui, &melancholy::FRAGILE, 0.0..=100.0, tr("Fragile"), tr("The sound can't hold steady: its pitch wanders and it fades a little now and then, like worn tape"));
                slide(ui, &melancholy::DISTANCE, 0.0..=100.0, tr("Distance"), tr("Far away: a dark room around it, the sound further back"));
                slide(ui, &melancholy::MEMORY, 0.0..=100.0, tr("Memory"), tr("An old record: hiss and the odd crackle"));
                slide(ui, &melancholy::LEVEL, 0.0..=150.0, tr("Level"), tr("How loud Melancholy is"));
                if ui.button(tr("Reset")).on_hover_text(tr("The Melancholy sliders back to where they start")).clicked() {
                    for (s, x) in [&melancholy::NOSTALGIA, &melancholy::FRAGILE, &melancholy::DISTANCE, &melancholy::MEMORY, &melancholy::LEVEL].iter().zip(melancholy::DEFAULTS) {
                        s.store(x, std::sync::atomic::Ordering::Relaxed);
                    }
                    changed = true;
                }
                if changed {
                    self.store();
                }
            });
        });
    }

    /// The spyglass follows every source: all MIDI inputs, and (while no MIDI notes come) the notes heard in the FM-1's
    /// sound, so a firmware's own sequencer shows too, whatever it sends.
    fn spyglass_sources(&mut self, ctx: &egui::Context) {
        if !self.glass_on {
            return;
        }
        let skip: Vec<String> = self.keys.iter().chain(self.more_keys.iter()).map(|k| k.name.clone()).collect();
        self.listen.refresh(&skip, &self.played, ctx);
        if self.heard_at.elapsed() < Duration::from_millis(45) {
            ctx.request_repaint_after(Duration::from_millis(45));
            return;
        }
        self.heard_at = Instant::now();
        let (samples, rate, live) = {
            let r = self.sound_in.lock().unwrap();
            let (s, rate) = r.recent(2048);
            (s, rate, r.listening() && !FM1_DOWN.load(std::sync::atomic::Ordering::Relaxed))
        };
        let now = if live { pitch::detect(&samples, rate).and_then(pitch::note) } else { None };
        let held = self.follow.step(now);
        self.played.lock().unwrap().heard(held);
        if live {
            ctx.request_repaint_after(Duration::from_millis(45));
        }
    }

    /// Learn this firmware: start the tour for the firmware on the FM-1 (the Learn button, or L), or stop it.
    /// Speak the screen: hands the screen and the sound's name to the speaker each frame.
    fn speak_frame(&mut self, ctx: &egui::Context) {
        speak::live_region(ctx); // what's said, for Windows' and Linux's screen readers ("off" too)
        if !self.speaker.on {
            return;
        }
        let (busy, sound) = {
            let s = self.shared.lock().unwrap();
            let sound = s.sound.clone();
            (self.speaker.tick(s.last, &s.screen.pixels, screen::SIZE), sound)
        };
        self.speaker.sound(sound.as_deref());
        if busy {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    fn toggle_tour(&mut self) {
        if self.tour.take().is_some() {
            self.voice_out = None;
            shuttle::say(tr("Tour stopped"));
            self.sh_toast = Some((tr("Tour stopped").into(), Instant::now()));
            return;
        }
        if self.link.is_none() {
            shuttle::say(&Self::spoken(tr("Connect the FM-1 first: USB cable or Wi-Fi")));
            self.sh_toast = Some((tr("Connect the FM-1 first: USB cable or Wi-Fi").into(), Instant::now()));
            return;
        }
        // a Felucca-family FM-1 names its port "Felucca" whatever it runs: wait for it to say which firmware
        if self.shared.lock().unwrap().firmware.is_none() && self.tour_wanted.is_none() {
            self.tour_wanted = Some(Instant::now());
            self.sh_toast = Some((tr("One moment: asking the FM-1 which firmware it runs").into(), Instant::now()));
            return;
        }
        self.tour_wanted = None;
        let (firmware, playing) = {
            let s = self.shared.lock().unwrap();
            // what the FM-1 says it is, or (fm1-base firmwares, which don't say) its USB name: "h1 FM-1"
            (s.firmware.clone().unwrap_or_else(|| self.port.clone()), s.lights.is_some_and(|l| l.btns & (1 << 12) != 0))
        };
        let t = tour::Tour::for_firmware(&firmware, playing);
        voice::fetch(&t.id, t.lines());
        self.tour = Some(t);
    }

    /// One frame of the tour: its words said, its buttons pressed, and its caption shown big at the top.
    fn tour_frame(&mut self, ctx: &egui::Context) {
        // FM1_LEARN=1: the tour starts by itself once the FM-1 has said which firmware it runs (for filming a demo)
        static LEARN_AT_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if self.tour.is_none() && LEARN_AT_START.load(std::sync::atomic::Ordering::Relaxed) && self.link.is_some() {
            LEARN_AT_START.store(false, std::sync::atomic::Ordering::Relaxed);
            if std::env::var("FM1_LEARN").is_ok_and(|v| v == "1") {
                self.toggle_tour();
            }
        }
        if let Some(at) = self.tour_wanted {
            if self.shared.lock().unwrap().firmware.is_some() || at.elapsed() > Duration::from_secs(10) {
                self.toggle_tour();
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        let Some(t) = self.tour.as_mut() else { return };
        let log = std::env::var("FM1_TOUR_LOG").is_ok();
        for cmd in t.tick(Instant::now()) {
            if log {
                eprintln!("{:?} tour {:?} link={}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 100000).unwrap_or(0), cmd, self.link.is_some());
            }
            match cmd {
                tour::Cmd::Say(text) if !text.is_empty() => {
                    // the narrator's voice when its line is here, else the computer's own
                    self.voice_out = None;
                    match voice::say(&t.id, &text) {
                        Some((stream, len)) => {
                            self.voice_out = Some(stream);
                            t.said_for(len);
                        }
                        None => shuttle::say(&Self::spoken(&text)),
                    }
                }
                tour::Cmd::Say(_) => {}
                tour::Cmd::Press(id, down) => {
                    if let Some(l) = &self.link {
                        l.press(id, down);
                    }
                }
                tour::Cmd::Turn(k, n) => {
                    if let Some(l) = &self.link {
                        let m = knobs::turn(k, n);
                        l.send_remote(&m, |p| p.turn(k, n));
                    }
                }
            }
        }
        let done = t.done();
        // the caption is drawn in the bottom bar's own room (the bar section below): never over the FM-1's screen
        self.tour_caption = t.showing().map(|(i, n, text)| (trf("Learn {}  ·  step {} of {}", &[&t.name, &i, &n]), text.to_string()));
        let stop = std::mem::take(&mut self.tour_stop);
        if done || stop {
            self.tour = None;
            self.tour_caption = None;
            self.voice_out = None;
            if stop {
                shuttle::say(tr("Tour stopped"));
            }
        }
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    /// Sweeten Voice (voicefx.rs) on or off: the button, or the W key.
    fn toggle_sweet_voice(&mut self) {
        if self.voice.take().is_some() {
            self.sh_say(tr("Sweeten Voice off").into(), "Sweeten Voice off");
        } else {
            match voicefx::Voice::start() {
                Ok(v) => {
                    let mic = v.mic.clone();
                    self.voice = Some(v);
                    self.sh_say(format!("{} ({mic})", tr("Sweeten Voice on: sing into your microphone. Use headphones so the speakers don't feed back")), "Sweeten Voice on. Use headphones.");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Double (double.rs) on or off: the button, or the D key.
    fn toggle_double(&mut self) {
        if self.double.take().is_some() {
            self.sh_say(tr("Double off").into(), "Double off");
        } else {
            match double::Double::start() {
                Ok(d) => {
                    self.double = Some(d);
                    self.double_view = true;
                    self.tube_view = false;
                    self.sh_say(tr("Double on: a second take of the FM-1").into(), "Double on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Shimmer (shimmer.rs) on or off: the button.
    fn toggle_shimmer(&mut self) {
        if self.shimmer.take().is_some() {
            self.sh_say(tr("Shimmer off").into(), "Shimmer off");
        } else {
            match shimmer::Shimmer::start() {
                Ok(s) => {
                    self.shimmer = Some(s);
                    self.shimmer_view = true;
                    self.tube_view = false;
                    self.double_view = false;
                    self.sh_say(tr("Shimmer on: the FM-1 in a big, glowing space").into(), "Shimmer on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Studio Brass's knobs, in a window like the instrument's own panel: eight knobs, then the master EQ and level.
    fn brass_window(&mut self, ctx: &egui::Context) {
        let on = self.mellotron_sound.split(',').any(|n| n == brass::ID);
        if !on || !self.brass_knobs {
            return;
        }
        let mut open = true;
        let mut changed = false;
        egui::Window::new(tr("Studio Brass"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(egui::pos2(60.0, 120.0))
            .frame(egui::Frame::window(&ctx.style()).fill(Color32::from_rgb(38, 62, 30)))
            .show(ctx, |ui| {
                let knob = |ui: &mut egui::Ui, i: usize, changed: &mut bool| {
                    ui.allocate_ui_with_layout(egui::vec2(84.0, 96.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click_and_drag());
                        let a = &brass::KNOBS[i];
                        let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                        if resp.dragged() {
                            v = (v + (resp.drag_delta().x - resp.drag_delta().y) * 0.5).clamp(0.0, 100.0);
                            a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                        }
                        if resp.drag_stopped() {
                            *changed = true;
                        }
                        if resp.double_clicked() {
                            a.store(brass::DEFAULTS[i], std::sync::atomic::Ordering::Relaxed);
                            *changed = true;
                        }
                        let p = ui.painter();
                        let c = rect.center();
                        p.circle_filled(c, 26.0, Color32::from_gray(30));
                        p.circle_stroke(c, 26.0, egui::Stroke::new(2.0_f32, Color32::from_gray(70)));
                        // the blue arc: how far it is turned, from 7 o'clock to 5 o'clock
                        let start = std::f32::consts::PI * 0.75;
                        let sweep = std::f32::consts::PI * 1.5 * v / 100.0;
                        let pts: Vec<egui::Pos2> = (0..=24).map(|s| {
                            let ang = start + sweep * s as f32 / 24.0;
                            c + egui::vec2(ang.cos(), ang.sin()) * 30.0
                        }).collect();
                        p.add(egui::Shape::line(pts, egui::Stroke::new(3.0_f32, Color32::from_rgb(40, 170, 230))));
                        let ang = start + sweep;
                        p.line_segment([c + egui::vec2(ang.cos(), ang.sin()) * 8.0, c + egui::vec2(ang.cos(), ang.sin()) * 22.0], egui::Stroke::new(3.0_f32, Color32::WHITE));
                        let resp = resp.on_hover_text(format!("{}: {}%. {}", tr(brass::NAMES[i]), v.round(), tr(brass::TIPS[i])));
                        let _ = resp;
                        ui.label(egui::RichText::new(tr(brass::NAMES[i])).color(Color32::WHITE).size(15.0));
                    });
                };
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| { for i in 0..4 { knob(ui, i, &mut changed); } });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| { for i in 4..8 { knob(ui, i, &mut changed); } });
                    });
                    ui.add_space(16.0);
                    for i in 8..12 {
                        ui.allocate_ui_with_layout(egui::vec2(64.0, 200.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                            let a = &brass::KNOBS[i];
                            let mut v = a.load(std::sync::atomic::Ordering::Relaxed) as f32;
                            let r = ui.add_sized([30.0, 150.0], crate::proslider::ProSlider::new(&mut v, 0.0..=100.0).vertical().show_value(false)).on_hover_text(tr(brass::TIPS[i]));
                            if r.changed() {
                                a.store(v.round() as u32, std::sync::atomic::Ordering::Relaxed);
                            }
                            changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                            ui.label(egui::RichText::new(tr(brass::NAMES[i])).color(Color32::WHITE).size(13.0));
                        });
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(640.0);
                    ui.label(egui::RichText::new(tr("Drag a knob up or right to turn it up; double-click: back to the start.")).color(Color32::from_gray(200)));
                    if ui.button(tr("Reset")).clicked() {
                        for (a, d) in brass::KNOBS.iter().zip(brass::DEFAULTS) {
                            a.store(d, std::sync::atomic::Ordering::Relaxed);
                        }
                        changed = true;
                    }
                });
            });
        if !open {
            self.brass_knobs = false;
        }
        if changed {
            self.store();
        }
    }

    /// The Studio Effects drawer's rows: each effect's switch, and its sliders button while it's on.
    fn effect_buttons(&mut self, ui: &mut egui::Ui) {
        let views = |a: &Self| [a.double_view, a.shimmer_view, a.leslie_view, a.tape_view, a.sieve_view, a.studio_view, a.melancholy_view, a.juno_view, a.tube_view, a.taj_view];
        let before = views(self);
            if ui.selectable_label(self.double.is_some(), tr("Double"))
                .on_hover_text(tr("Double track: a second copy of the FM-1's sound, a few milliseconds late and a hair out of tune, like a second take (Abbey Road's ADT). Any firmware: it plays on this computer's sound, with the FM-1 itself. Key: D"))
                .clicked() {
                self.toggle_double();
            }
            if self.double.is_some() && ui.button(tr("Sliders")).on_hover_text(tr("Double's sliders: Delay, Drift, Level, Width")).clicked() {
                self.double_view = true;
                self.tube_view = false;
                self.shimmer_view = false;
                self.leslie_view = false;
            }
        ui.end_row();
            if ui.selectable_label(self.shimmer.is_some(), tr("Shimmer"))
                .on_hover_text(tr("Shimmer: the FM-1's sound in a big, glowing space. A reverb whose tail climbs an octave, and echoes that bounce left and right: the cinematic Blade Runner sound, with any firmware, nothing to buy. It plays on this computer's sound, with the FM-1 itself."))
                .clicked() {
                self.toggle_shimmer();
            }
            if self.shimmer.is_some() && ui.button(tr("Sliders")).on_hover_text(tr("Shimmer's sliders: Space, Shimmer, Echo, Level")).clicked() {
                self.shimmer_view = true;
                self.tube_view = false;
                self.double_view = false;
            }
        ui.end_row();
            if ui.selectable_label(self.taj.is_some(), tr("Taj Mahal"))
                .on_hover_text(tr("Taj Mahal: the FM-1's sound under the marble dome, where a note hangs about 20 seconds and your lines come back as chords. The room of our own BIG SCREEN CLASSICAL, now with any firmware. It plays on this computer's sound, with the FM-1 itself."))
                .clicked() {
                self.toggle_taj();
            }
            if self.taj.is_some() && ui.button(tr("Sliders")).on_hover_text(tr("The Taj Mahal's sliders: Hang, Marble, Level")).clicked() {
                self.taj_open();
            }
        ui.end_row();
            if ui.selectable_label(self.leslie.is_some(), tr("Leslie"))
                .on_hover_text(tr("Leslie: the FM-1's sound through a spinning speaker, the famous 1960s organ sound. Highs in a spinning horn, lows in a spinning drum: the sound wavers, swells and sweeps left and right. Slow or Fast, and the drum catches up a few seconds late when you switch. Any firmware: it plays on this computer's sound, with the FM-1 itself."))
                .clicked() {
                self.toggle_leslie();
            }
            if self.leslie.is_some() && ui.button(tr("Slow/Fast")).on_hover_text(tr("Leslie's switch and sliders: Slow/Fast, Drive, Level, Width")).clicked() {
                self.leslie_view = true;
                self.tube_view = false;
                self.double_view = false;
                self.shimmer_view = false;
            }
        ui.end_row();
            if ui.selectable_label(self.tape.is_some(), tr("Wright"))
                .on_hover_text(tr("Wright: a 1960s British tape echo, inspired by the WEM Copicat (Charlie Watkins) and Knightsnare's Knightcat. Three playback heads, Swell for repeats that sing, Speed, and the tape's Wear. Any firmware: it plays on this computer's sound."))
                .clicked() {
                self.toggle_tape();
            }
            if self.tape.is_some() && ui.button(tr("Heads")).on_hover_text(tr("Wright's heads and sliders")).clicked() {
                self.tape_view = true;
                self.tube_view = false;
                self.studio_view = false;
            }
        ui.end_row();
            if ui.selectable_label(self.sieve.is_some(), tr("Sieve"))
                .on_hover_text(tr("Sieve: a spectral gate, inspired by BLEASS Spectral Gate. Each frequency passes only while it's louder than the threshold: hiss and the quiet in-between go, the loud part stays. Auto, Tilt, Sharp, Attack, Release, Freeze, and Delta (only what the gate takes away). Any firmware: it plays on this computer's sound."))
                .clicked() {
                self.toggle_sieve();
            }
            if self.sieve.is_some() && ui.button(tr("Gate")).on_hover_text(tr("Sieve's switches and sliders")).clicked() {
                self.sieve_view = true;
                self.tube_view = false;
                self.tape_view = false;
                self.studio_view = false;
            }
        ui.end_row();
            if ui.selectable_label(self.studio.is_some(), tr("Abbey"))
                .on_hover_text(tr("Abbey: the FM-1's sound through a 1960s London studio, inspired by the Waves Abbey Road Collection. A tube tape machine, a tube compressor, then the echo chamber fed by a tape echo. Any firmware: it plays on this computer's sound."))
                .clicked() {
                self.toggle_studio();
            }
            if self.studio.is_some() && ui.button(tr("Desk")).on_hover_text(tr("Abbey's sliders: Tape, Compress, Chamber, Echo, Level")).clicked() {
                self.studio_view = true;
                self.tube_view = false;
                self.double_view = false;
                self.shimmer_view = false;
                self.leslie_view = false;
                self.melancholy_view = false;
            }
        ui.end_row();
            if ui.selectable_label(self.tube.is_some(), tr("Tube"))
                .on_hover_text(tr("Tube: the FM-1's sound through a vari-mu tube compressor of our own, in the style of the RCA BA-6A (1951) broadcast limiter. Push Input and it squeezes harder: soft at first, a limiter when hit hard, with warm tubes and a slow, musical recovery. Any firmware: it plays on this computer's sound."))
                .clicked() {
                self.toggle_tube();
            }
            if self.tube.is_some() && ui.button(tr("Meter")).on_hover_text(tr("Tube's meter and sliders: Input, Recovery, Warmth, Mix, Level")).clicked() {
                (self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view) = (false, false, false, false, false, false, false);
                self.juno_view = false;
                self.guitar_view = None;
                self.tube_view = true;
            }
        ui.end_row();
            if ui.selectable_label(self.juno.is_some(), tr("Juno Chorus"))
                .on_hover_text(tr("Juno Chorus: the FM-1's sound through the stereo chorus of the Roland Juno-60 (1982), the most loved synth chorus there is. Its three buttons: I (slow), II (faster), I+II (a fast shimmer). The plain sound on one side, the sweeping copy added on the left and taken away on the right: wide and warm. Any firmware: it plays on this computer's sound. Key: J"))
                .clicked() {
                self.toggle_juno();
            }
            if self.juno.is_some() && ui.button("I / II").on_hover_text(tr("Juno Chorus's buttons and sliders: I, II, I+II, Mix, Dry")).clicked() {
                self.juno_view = true;
                self.tube_view = false;
                (self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view, self.tube_view) = (false, false, false, false, false, false, false, false);
                self.guitar_view = None;
            }
        ui.end_row();
            if ui.selectable_label(self.guitar.is_some() || self.guitars_open, if self.guitar.is_some() { format!("🎸 {} ●", tr("Guitars")) } else { format!("🎸 {}", tr("Guitars")) })
                .on_hover_text(tr("Guitars: the FM-1's sound as a lead guitar, in the style of 13 great players (a baker's dozen). Pick one or several: they play together. Any firmware: it plays on this computer's sound."))
                .clicked() {
                self.guitars_open = true;
                self.effects_open = false;
            }
        ui.end_row();
            if melancholy::ENABLED && ui.selectable_label(self.melancholy.is_some(), tr("Melancholy"))
                .on_hover_text(tr("Melancholy: the FM-1's sound made wistful, inspired by the FRAKnoise Melancholytron. Four feelings to turn: Nostalgia (an old tape machine), Fragile (it can't hold steady), Distance (far away) and Memory (an old record's hiss and crackle). Any firmware: it plays on this computer's sound."))
                .clicked() {
                self.toggle_melancholy();
            }
            if melancholy::ENABLED && self.melancholy.is_some() && ui.button(tr("Feelings")).on_hover_text(tr("Melancholy's sliders: Nostalgia, Fragile, Distance, Memory, Level")).clicked() {
                self.melancholy_view = true;
                self.tube_view = false;
                self.double_view = false;
                self.shimmer_view = false;
                self.leslie_view = false;
            }
        if views(self) != before {
            self.effects_open = false;   // (its sliders take the bar's place: the drawer steps aside)
        }
    }

    /// Sieve (sieve.rs) on or off: the button.
    fn toggle_sieve(&mut self) {
        if self.sieve.take().is_some() {
            self.sh_say(tr("Sieve off").into(), "Sieve off");
        } else {
            match sieve::Sieve::start() {
                Ok(m) => {
                    self.sieve = Some(m);
                    self.sieve_view = true;
                    self.tube_view = false;
                    self.tape_view = false;
                    self.studio_view = false;
                    self.double_view = false;
                    self.shimmer_view = false;
                    self.leslie_view = false;
                    self.melancholy_view = false;
                    self.sh_say(tr("Sieve on: the FM-1 through a spectral gate").into(), "Sieve on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Floyd (tapeecho.rs) on or off: the button.
    fn toggle_tape(&mut self) {
        if self.tape.take().is_some() {
            self.sh_say(tr("Wright off").into(), "Wright off");
        } else {
            match tapeecho::TapeEcho::start() {
                Ok(m) => {
                    self.tape = Some(m);
                    self.tape_view = true;
                    self.tube_view = false;
                    self.studio_view = false;
                    self.double_view = false;
                    self.shimmer_view = false;
                    self.leslie_view = false;
                    self.melancholy_view = false;
                    self.sh_say(tr("Wright on: the FM-1 through a 1960s tape echo").into(), "Wright on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Studio (studio.rs) on or off: the button.
    fn toggle_studio(&mut self) {
        if self.studio.take().is_some() {
            self.sh_say(tr("Abbey off").into(), "Abbey off");
        } else {
            match studio::Studio::start() {
                Ok(m) => {
                    self.studio = Some(m);
                    self.studio_view = true;
                    self.tube_view = false;
                    self.double_view = false;
                    self.shimmer_view = false;
                    self.leslie_view = false;
                    self.melancholy_view = false;
                    self.sh_say(tr("Abbey on: the FM-1 through a 1960s London studio").into(), "Abbey on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Tube (tube.rs) on or off: the button.
    fn toggle_tube(&mut self) {
        if self.tube.take().is_some() {
            self.tube_view = false;
            self.sh_say(tr("Tube off").into(), "Tube off");
        } else {
            match tube::Tube::start() {
                Ok(m) => {
                    self.tube = Some(m);
                    (self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view) = (false, false, false, false, false, false, false);
                    self.juno_view = false;
                    self.guitar_view = None;
                    self.tube_view = true;
                    self.sh_say(tr("Tube on: the FM-1 through a tube compressor").into(), "Tube on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Melancholy (melancholy.rs) on or off: the button.
    fn toggle_melancholy(&mut self) {
        if self.melancholy.take().is_some() {
            self.sh_say(tr("Melancholy off").into(), "Melancholy off");
        } else {
            match melancholy::Melancholy::start() {
                Ok(m) => {
                    self.melancholy = Some(m);
                    self.melancholy_view = true;
                    self.tube_view = false;
                    self.double_view = false;
                    self.shimmer_view = false;
                    self.leslie_view = false;
                    self.sh_say(tr("Melancholy on: the FM-1, wistful").into(), "Melancholy on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Juno Chorus (juno.rs) on or off: the button, or the J key.
    fn toggle_juno(&mut self) {
        if self.juno.take().is_some() {
            self.juno_view = false;
            self.sh_say(tr("Juno Chorus off").into(), "Juno Chorus off");
        } else {
            match juno::Juno::start() {
                Ok(j) => {
                    self.juno = Some(j);
                    self.juno_view = true;
                    self.tube_view = false;
                    (self.double_view, self.shimmer_view, self.leslie_view, self.tape_view, self.sieve_view, self.studio_view, self.melancholy_view, self.tube_view) = (false, false, false, false, false, false, false, false);
                    self.guitar_view = None;
                    self.sh_say(trf("Juno Chorus on: {}", &[&juno::mode_name(juno::MODE.load(std::sync::atomic::Ordering::Relaxed))]), "Juno Chorus on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// Juno Chorus's button: I (1), II (2) or I+II (3); said out loud, kept.
    fn juno_mode(&mut self, m: u32) {
        juno::MODE.store(m.clamp(1, 3), std::sync::atomic::Ordering::Relaxed);
        let name = juno::mode_name(m.clamp(1, 3));
        self.sh_say(trf("Juno Chorus {}", &[&name]), "Juno Chorus mode");
        self.store();
    }

    /// Leslie (leslie.rs) on or off: the button.
    fn toggle_leslie(&mut self) {
        if self.leslie.take().is_some() {
            self.sh_say(tr("Leslie off").into(), "Leslie off");
        } else {
            match leslie::Leslie::start() {
                Ok(l) => {
                    self.leslie = Some(l);
                    self.leslie_view = true;
                    self.tube_view = false;
                    self.double_view = false;
                    self.shimmer_view = false;
                    self.sh_say(tr("Leslie on: the FM-1 through a spinning speaker").into(), "Leslie on");
                }
                Err(why) => self.sh_say(tr(why).into(), why),
            }
        }
    }

    /// The Leslie's Slow / Fast switch (the button, or the L key while Leslie is on).
    fn leslie_flip(&mut self) {
        let fast = !leslie::FAST.load(std::sync::atomic::Ordering::Relaxed);
        leslie::FAST.store(fast, std::sync::atomic::Ordering::Relaxed);
        if fast { self.sh_say(tr("Leslie fast").into(), "Leslie fast") } else { self.sh_say(tr("Leslie slow").into(), "Leslie slow") }
        self.store();
    }

    /// What the FM-1 runs, for its macros: what it says it runs, else SHRUB by its identity (SHRUB doesn't say), else
    /// the USB name.
    fn macro_firmware(&self) -> String {
        let s = self.shared.lock().unwrap();
        s.firmware.clone()
            .or_else(|| (s.shrub_seen || s.identity.as_deref().is_some_and(|id| id.starts_with("FM-1_901"))).then(|| "SHRUB".to_string()))
            .unwrap_or_else(|| self.port.clone())
    }

    /// Chords (chords.rs): its window beside the app (never over the FM-1's screen), and the progression's clock.
    /// Its notes go to the FM-1 the way the on-screen keyboard's do (screen_note).
    fn chords_frame(&mut self, ctx: &egui::Context) {
        let mut msgs = self.chords.tick(Instant::now());
        if std::env::var_os("FM1_BANDLEADER").is_some() { static ONCE: std::sync::Once = std::sync::Once::new(); ONCE.call_once(|| self.chords.bandleader = true); }   // (open at start: tests)
        for m in std::mem::take(&mut self.chords.quiz_out) { self.quiz_note(&m); }
        if self.chords.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(10));
        }
        if !self.chords_open && !self.chords.bandleader {
            msgs.extend(self.chords.silence());
            for m in msgs { self.screen_note(&m); }
            return;
        }
        let felucca = self.shared.lock().unwrap().firmware.as_deref().is_some_and(|f| f.starts_with("FELUCCA"));
        self.chords.band.set_fm1(self.link.as_ref().map(|l| (l.out.clone(), felucca)));
        self.chords.fm1_port = self.link.as_ref().map(|l| l.name.clone());
        let down = self.played.lock().unwrap().keys_down();
        let docs = std::path::PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_else(|| ".".into())).join("Documents");
        if self.chords.bandleader { self.band_window(ctx, &mut msgs); }
        // a sound from Bandleader on its way to a slot: the slot editor opens for it
        if let Some(s) = self.chords.to_slot.take() { self.slots.waiting = Some(s); if !self.dbg_here || self.slots.page != slots::Page::Edit { self.open_side(ctx, true); } }
        if !self.chords_open { for m in msgs { self.screen_note(&m); } return; }
        let mut open = true;
        let main = ctx.input(|i| i.viewport().outer_rect);
        let (w, h) = (470.0, main.map(|r| r.height() - 32.0).unwrap_or(760.0).max(520.0));
        let at = main.map(|r| if r.max.x + 8.0 + w <= 1920.0 { egui::pos2(r.max.x + 8.0, r.min.y) } else { egui::pos2((r.min.x - 8.0 - w).max(0.0), r.min.y) });
        let mut builder = egui::ViewportBuilder::default().with_title(tr("Chords")).with_icon(app_icon()).with_inner_size([w, h]).with_always_on_top();
        if let Some(at) = at {
            builder = builder.with_position(at);
        }
        let chords = &mut self.chords;
        let plugged = self.link.is_some();
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("chords"), builder, |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                open = false;
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.style_mut().text_styles.iter_mut().for_each(|(_, f)| f.size = f.size.max(15.0));
                if !plugged {
                    ui.label(egui::RichText::new(tr("Connect the FM-1 (USB cable or Wi-Fi) to hear the chords on it.")).color(Color32::from_rgb(255, 196, 40)));
                }
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(y) = chords.demo.scroll() { area = area.vertical_scroll_offset(y); }   // (FM1_CHORDS_DEMO)
                area.show(ui, |ui| {
                    msgs.extend(chords.ui(ui, &down, &docs));
                });
            });
            if chords.is_playing() || chords.demo.active() || ctx.input(|i| i.pointer.any_down()) {
                ctx.request_repaint_after(Duration::from_millis(16));
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));   // the guide follows what's played
            }
        });
        if !open {
            self.chords_open = false;
            if !self.chords.bandleader { msgs.extend(self.chords.silence()); }
        }
        if let Some(on) = self.chords.demo.smooth.take() { self.smooth_on = on; }
        if std::env::var_os("FM1_CHORDS_DEMO").is_some() { ctx.request_repaint_after(Duration::from_millis(30)); }   // (a script's start)
        for m in std::mem::take(&mut self.chords.quiz_out) { self.quiz_note(&m); }
        for m in msgs { self.screen_note(&m); }
    }

    /// Bandleader (chords.rs): its own wide window, on the same screen as the app.
    fn band_window(&mut self, ctx: &egui::Context, msgs: &mut Vec<Vec<u8>>) {
        shelf::start();
        self.guitar_textures(ctx);
        if self.chords.guitars.is_empty() { self.chords.guitars = self.guitar_tex.clone(); }
        let main = ctx.input(|i| i.viewport().outer_rect);
        // FM1_BAND_SIZE=1600x900: that size (filming)
        let (w, h) = std::env::var("FM1_BAND_SIZE").ok().and_then(|v| { let (w, h) = v.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) }).unwrap_or((1240.0f32, 870.0f32));
        let mut builder = egui::ViewportBuilder::default().with_title("Bandleader").with_icon(app_icon()).with_inner_size([w, h]).with_min_inner_size([1130.0, 560.0]);
        if let Some(r) = main {
            let x = if r.max.x + 8.0 + w <= 1920.0 { r.max.x + 8.0 } else if r.min.x - 8.0 - w >= 0.0 { r.min.x - 8.0 - w } else { 1920.0 - w - 8.0 };
            builder = builder.with_position(egui::pos2(x, r.min.y.min(120.0)));
        }
        // FM1_ZOOM=1.5: everything bigger (filming)
        if let Some(z) = std::env::var("FM1_ZOOM").ok().and_then(|z| z.parse::<f32>().ok()) { if ctx.zoom_factor() != z { ctx.set_zoom_factor(z); } }
        let chords = &mut self.chords;
        let alone = !self.chords_open;
        let mut open = true;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("bandleader"), builder, |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) { open = false; }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_gray(24)).inner_margin(20.0)).show(ctx, |ui| {
                ui.style_mut().text_styles.iter_mut().for_each(|(_, f)| f.size = f.size.max(17.0));
                chords.alone = alone;
                chords.band_ui(ui, msgs);
            });
            ctx.request_repaint_after(Duration::from_millis(if chords.is_playing() || ctx.input(|i| i.pointer.any_down()) { 16 } else { 120 }));
        });
        if !open {
            self.chords.bandleader = false;
            if !self.chords_open { msgs.extend(self.chords.silence()); }
        }
    }

    /// Macros (macros.rs): the panel (its jobs for the firmware on the FM-1), and the one running, sent on time.
    fn macros_frame(&mut self, ctx: &egui::Context) {
        // each step sent is marked in the debugger's log with its macro and what it does (debug::label)
        let send = |link: &Option<Link>, name: &str, c: macros::Cmd| {
            let Some(l) = link else { return };
            match c {
                macros::Cmd::Press(id, down) => {
                    debug::label(Some(format!("macro {}: {} {}", name, if down { "press" } else { "let go" }, knobs::BUTTONS.get(id as usize).copied().unwrap_or("key"))));
                    l.send_remote(&knobs::press(id, down), |p| p.press(id, down));
                    if down { announce::pressed(id) }   // (gold, and said, when the voice is on)
                }
                macros::Cmd::Turn(k, n) => {
                    debug::label(Some(format!("macro {}: turn {} {:+}", name, knobs::NAMES.get(k as usize).copied().unwrap_or("knob"), n)));
                    l.send_remote(&knobs::turn(k, n), |p| p.turn(k, n));
                    announce::turned(k as usize, n);
                }
                macros::Cmd::Raw(m) => {
                    debug::label(Some(format!("macro {}: set", name)));
                    if debug::check(&l.name, debug::Dir::Out, &m, "macro", false) {
                        let _ = l.out.lock().unwrap().send(&m);
                    }
                }
            }
            debug::label(None);
        };
        if let Some(r) = self.macro_run.as_mut() {
            for c in r.tick(Instant::now()) {
                send(&self.link, &r.name, c);
            }
            if r.done() {
                let name = r.name.clone();
                self.macro_run = None;
                self.macro_done = Some((name.clone(), Instant::now()));
                shuttle::say(&trf("Done: {}", &[&Self::spoken(&name)]));
            } else {
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
        if !self.macros_open {
            return;
        }
        let firmware = self.macro_firmware();
        let family = macros::for_firmware(&firmware);
        let mut open = true;
        let mut start: Option<macros::Macro> = None;
        let mut stop = false;
        // its own window beside the app (never over the FM-1's screen): right of it on the same screen, else left
        let main = ctx.input(|i| i.viewport().outer_rect);
        // as tall as the Big Screen window (its outer height, less the Macros title bar)
        let (w, h) = (300.0, main.map(|r| r.height() - 32.0).unwrap_or(560.0).max(300.0));
        let at = main.map(|r| if r.max.x + 8.0 + w <= 1920.0 { egui::pos2(r.max.x + 8.0, r.min.y) } else { egui::pos2((r.min.x - 8.0 - w).max(0.0), r.min.y) });
        let mut builder = egui::ViewportBuilder::default().with_title(tr("Macros")).with_icon(app_icon())
            .with_inner_size([w, h]).with_always_on_top();
        if let Some(at) = at {
            builder = builder.with_position(at);
        }
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("macros"), builder, |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                open = false;
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.style_mut().text_styles.iter_mut().for_each(|(_, f)| f.size = f.size.max(16.0));
                if self.link.is_none() {
                    ui.label(tr("Connect the FM-1 first: USB cable or Wi-Fi."));
                    return;
                }
                let Some(f) = &family else {
                    ui.label(trf("No macros yet for {}.", &[&firmware]));
                    ui.label(tr("They're written for each firmware: SLOOP and SHRUB have them now."));
                    return;
                };
                ui.label(egui::RichText::new(trf("{}: one click each", &[&f.name])).strong());
                // one status line, always the same height, so the list never jumps: Doing… (Stop) or Done
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(r) = &self.macro_run {
                        ui.label(trf("Doing: {}", &[&r.name]));
                        if ui.small_button(tr("Stop")).clicked() {
                            stop = true;
                        }
                    } else if let Some((n, at)) = self.macro_done.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(4)) {
                        let _ = at;
                        ui.label(egui::RichText::new(trf("Done: {}", &[&n])).strong().color(egui::Color32::from_rgb(120, 220, 120)));
                        ctx.request_repaint_after(Duration::from_millis(250));
                    }
                });
                if let Some(m) = self.macro_ask.clone() {
                    ui.label(egui::RichText::new(format!("{}?", m.name)).strong());
                    ui.label(&m.about);
                    ui.horizontal(|ui| {
                        if ui.button(tr("Yes, do it")).clicked() {
                            start = Some(m.clone());
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            self.macro_ask = None;
                        }
                    });
                    return;
                }
                // the list scrolls (its bar always shown, so it's plain there's more), with room under the last one, so
                // nothing sits cut off at the window's bottom
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();   // a bar you can see, not a faint hairline
                ui.spacing_mut().scroll.bar_width = 10.0;
                ui.spacing_mut().item_spacing.y = 5.0;
                let out = egui::ScrollArea::vertical().auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                    let mut heading = "";
                    let running = self.macro_run.as_ref().map(|r| r.name.clone());
                    for m in &f.macros {
                        if m.group != heading {
                            heading = &m.group;
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(heading).strong().size(14.0).color(egui::Color32::from_rgb(0xd9, 0xb4, 0x6a)));
                        }
                        let label = if m.confirm { format!("{}  ⚠", m.name) } else { m.name.clone() };
                        let mut text = egui::RichText::new(label).size(15.0);
                        if running.as_deref() == Some(m.name.as_str()) {
                            text = text.color(egui::Color32::from_rgb(0xf5, 0xd7, 0x6e)).strong();   // the one running: gold
                        }
                        let b = egui::Button::new(text).wrap_mode(egui::TextWrapMode::Wrap).min_size(egui::vec2(ui.available_width() - 4.0, 26.0));
                        if ui.add(b).on_hover_text(&m.about).clicked() {
                            if m.confirm { self.macro_ask = Some(m.clone()) } else { start = Some(m.clone()) }
                        }
                    }
                    ui.add_space(24.0);
                });
                // more below: a fade over the bottom edge and a "more" mark, so a half-shown button reads as "scroll"
                let more = out.content_size.y - out.state.offset.y - out.inner_rect.height();
                if more > 4.0 {
                    let r = out.inner_rect;
                    let p = ui.painter_at(r);
                    let steps = 12;
                    for i in 0..steps {
                        let y0 = r.bottom() - 48.0 + i as f32 * 4.0;
                        let a = (i as f32 / steps as f32 * 230.0) as u8;
                        p.rect_filled(egui::Rect::from_min_max(egui::pos2(r.left(), y0), egui::pos2(r.right() - 12.0, y0 + 4.0)), 0.0, egui::Color32::from_rgba_unmultiplied(27, 27, 27, a));
                    }
                    p.text(egui::pos2(r.center().x - 6.0, r.bottom() - 14.0), egui::Align2::CENTER_CENTER, tr("more below"),
                        egui::FontId::proportional(13.0), egui::Color32::from_rgb(0xd9, 0xb4, 0x6a));
                }
            });
        });
        if stop {
            if let Some(mut r) = self.macro_run.take() {
                for c in r.stop() {
                    send(&self.link, &r.name, c);
                }
                shuttle::say("Stopped");
            }
        }
        if let Some(m) = start.filter(|_| self.macro_run.is_none()) {
            self.macro_ask = None;
            self.macro_run = Some(macros::Run::new(&m, Instant::now()));
            ctx.request_repaint();
        }
        if !open {
            self.macros_open = false;
            self.macro_ask = None;
        }
    }

    fn sh_say(&mut self, show: String, speak: &str) {
        self.sh_toast = Some((show.clone(), Instant::now()));
        if self.sh_speak {
            // in the app's language when it isn't English: the shown words, said in that language's voice
            if i18n::current() == "en" { shuttle::say(speak) } else { shuttle::say(&Self::spoken(&show)) }
        }
    }

    /// How a name sounds: "KNOB 1" -> "Knob 1", "FM-1" -> "F M 1".
    fn spoken(text: &str) -> String {
        let t = text.replace("FM-1", "F M 1").replace(" · ", ", ").replace("Bass", "Base").replace("BASS", "BASE");   // (said "base", the instrument)
        let mut out = String::new();
        for w in t.split(' ') {
            let lower = w.chars().all(|c| !c.is_lowercase()) && w.chars().filter(|c| c.is_alphabetic()).count() > 2 && w != "SLOOP";
            if lower {
                let l = w.to_lowercase();
                let mut c = l.chars();
                out += &c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            } else {
                out += w;
            }
            out.push(' ');
        }
        out.trim().to_string()
    }

    /// Turns the Shuttle's knob `clicks` (the dial or the ring), on the FM-1 picked or all while locked.
    fn sh_turn(&mut self, clicks: i32) {
        if clicks == 0 {
            return;
        }
        let i = self.sh_knob;
        let m = self.knobs.nudge(i, clicks);
        self.turn_knob(&m);
        let (k, n, at) = self.sh_turned;
        let n = if k == i && at.elapsed() < Duration::from_millis(1500) { n + clicks } else { clicks };
        self.sh_turned = (i, n, Instant::now());
        let shown = if i == 7 { format!("MASTER {}%", self.knobs.master_percent()) } else { format!("{}  {n:+}", knobs::NAMES[i]) };
        let all = if self.locked && !self.others.is_empty() { "  ·  ALL" } else { "" };
        self.sh_toast = Some((format!("{shown}{all}"), Instant::now())); // (not said: it would chatter while turning)
    }

    /// Where I am: "FM-1 2 of 5, SLOOP 2.8.5. Knob 1. Locked."
    fn sh_status(&self) -> (String, String) {
        let units = self.units_in_order();
        let at = units.iter().position(|u| u.1).map(|p| p + 1).unwrap_or(1);
        let name = Self::unit_name(at, &self.shared, &self.port);
        let of = if units.len() > 1 { format!(" of {}", units.len()) } else { String::new() };
        let knob = knobs::NAMES[self.sh_knob];
        let lock = if units.len() > 1 { if self.locked { ". Locked" } else { ". Unlocked" } } else { "" };
        let shown = format!("{name}{of}  ·  {knob}");
        (shown, Self::spoken(&format!("{name}{of}. {knob}{lock}.")))
    }

    fn sh_button(&mut self, b: u8, down: bool) {
        if b == 3 {
            // SEL, pressed for as long as the button is held (as a finger on the FM-1's own)
            let m = knobs::press(3, down);
            for l in self.targets() {
                l.send_remote(&m, |p| p.press(3, down));
            }
            if down {
                self.sh_toast = Some(("SEL".into(), Instant::now()));
            }
            return;
        }
        if down {
            self.sh_presses.down(b);
        } else if self.sh_presses.up(b) {
            self.sh_tap(b);
        }
    }

    fn sh_tap(&mut self, b: u8) {
        match b {
            1 | 2 => {
                self.sh_knob = (self.sh_knob + if b == 1 { 7 } else { 1 }) % 8;
                self.knobs.shuttle = Some(self.sh_knob);
                let name = knobs::NAMES[self.sh_knob];
                let extra = if self.sh_knob == 7 { format!(" {}%", self.knobs.master_percent()) } else { String::new() };
                self.sh_say(format!("{name}{extra}"), &Self::spoken(&format!("{name}{extra}")));
            }
            4 => {
                let units = self.units_in_order();
                if units.len() < 2 {
                    self.sh_say(tr("Only one FM-1").into(), "Only one F M 1");
                    return;
                }
                let at = units.iter().position(|u| u.1).unwrap_or(0);
                if let Some(i) = units[(at + 1) % units.len()].2 {
                    self.select(i);
                }
                let (shown, said) = self.sh_status();
                self.sh_say(shown, &said);
            }
            5 => {
                if self.others.is_empty() {
                    self.sh_say(tr("Only one FM-1").into(), "Only one F M 1: the lock is for several");
                    return;
                }
                self.locked = !self.locked;
                self.store();
                let (shown, said) = if self.locked { (tr("LOCKED: knobs move every FM-1"), "Locked. Knobs move every F M 1.") } else { (tr("Unlocked: only the picked FM-1"), "Unlocked. Only this F M 1.") };
                self.sh_say(shown.into(), said);
            }
            _ => {}
        }
    }

    fn sh_hold(&mut self, b: u8) {
        match b {
            1 => {
                let (shown, said) = self.sh_status();
                self.sh_say(shown, &said);
            }
            2 => self.toggle_voice(),
            4 => {
                if self.others.is_empty() {
                    self.sh_say(tr("Only one FM-1").into(), "Only one F M 1");
                    return;
                }
                self.side_by_side = !self.side_by_side;
                self.store();
                let t = if self.side_by_side { "Side by side" } else { "One at a time" };
                self.sh_say(tr(t).into(), t);
            }
            _ => {}
        }
    }

    /// Each frame: the Shuttle's events, the ring's repeats, the holds, and what it shows.
    fn shuttle_frame(&mut self, ctx: &egui::Context) {
        let conn = self.shuttle.connected();
        if conn != self.sh_was {
            self.sh_was = conn;
            self.knobs.shuttle = conn.then_some(self.sh_knob);
            if conn {
                let name = knobs::NAMES[self.sh_knob];
                self.sh_say(format!("Shuttle: {name}"), &format!("Shuttle connected. {}.", Self::spoken(name)));
            }
        }
        for e in self.shuttle.events() {
            match e {
                shuttle::Ev::Dial(d) => self.sh_turn(d),
                shuttle::Ev::Ring(r) => {
                    self.sh_ring = r;
                    self.sh_next = Instant::now();
                }
                shuttle::Ev::Button(b, down) => self.sh_button(b, down),
            }
        }
        for b in self.sh_presses.holds() {
            self.sh_hold(b);
        }
        if self.sh_ring != 0 && Instant::now() >= self.sh_next {
            let (every, clicks) = shuttle::ring_speed(self.sh_ring);
            self.sh_turn(clicks);
            self.sh_next = Instant::now() + every;
        }
        if self.sh_ring != 0 || self.sh_presses.any_down() {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
        if let Some((text, at)) = self.sh_toast.clone() {
            // (a long text: smaller, on several lines inside the window, and longer to read; it ran off both sides)
            let n = text.chars().count();
            let win = ctx.screen_rect().width();
            let size = if n <= 24 { 52.0_f32 } else if n <= 60 { 38.0 } else { 28.0 }.min(win / 16.0).max(18.0);
            if at.elapsed() < Duration::from_millis(1800 + 55 * n.saturating_sub(24) as u64) {
                egui::Area::new(egui::Id::new("shuttle_toast")).order(egui::Order::Foreground).interactable(false)
                    .anchor(Align2::CENTER_TOP, vec2(0.0, 40.0))
                    .show(ctx, |ui| {
                        egui::Frame::new().fill(Color32::from_black_alpha(225)).corner_radius(16.0).inner_margin(egui::Margin::symmetric(26, 14))
                            .stroke(egui::Stroke::new(3.0_f32, Color32::from_rgb(255, 214, 10)))
                            .show(ui, |ui| {
                                let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(size), Color32::from_rgb(255, 214, 10), (win - 140.0).max(200.0));
                                job.halign = egui::Align::Center;
                                let g = ui.fonts(|f| f.layout_job(job));
                                let (r, _) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
                                ui.painter().galley(egui::pos2(r.center().x, r.top()), g, Color32::from_rgb(255, 214, 10));
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(100));
            } else {
                self.sh_toast = None;
            }
        }
    }

    /// Every FM-1's screen painted again (a new look, Smooth on or off).
    fn repaint_all(&self) {
        self.shared.lock().unwrap().changed = true;
        for u in &self.others {
            u.shared.lock().unwrap().changed = true;
        }
    }

    /// All the FM-1s in port order (stable tabs): (port, selected, its other index).
    fn units_in_order(&self) -> Vec<(String, bool, Option<usize>)> {
        let mut v: Vec<(String, bool, Option<usize>)> = self.others.iter().enumerate().map(|(i, u)| (u.port.clone(), false, Some(i))).collect();
        if self.link.is_some() || !self.port.is_empty() {
            v.push((self.port.clone(), true, None));
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// FM-1 number k's (from 0, in units_in_order) look: the user's, else its first colour.
    fn look_of(&self, port: &str, k: usize) -> UnitLook {
        if let Some(l) = self.unit_looks.get(port) {
            return l.clone();
        }
        // a first colour none of the others plugged in has (theirs, chosen or first, come before it in order)
        let units = self.units_in_order();
        let mut taken: Vec<[u8; 3]> = units.iter().filter(|u| u.0 != port).filter_map(|u| self.unit_looks.get(&u.0).map(|l| l.color)).collect();
        let mut pick = UnitLook::first(0).color;
        for (j, u) in units.iter().enumerate() {
            if self.unit_looks.contains_key(&u.0) { continue; }
            pick = (0..UNIT_COLORS.len()).map(|d| UNIT_COLORS[(j + d) % UNIT_COLORS.len()]).find(|c| !taken.contains(c)).unwrap_or(UNIT_COLORS[j % UNIT_COLORS.len()]);
            taken.push(pick);
            if u.0 == port { break; }
        }
        if !units.iter().any(|u| u.0 == port) { pick = UNIT_COLORS[k % UNIT_COLORS.len()]; }
        UnitLook { color: pick, ..UnitLook::first(k) }
    }

    /// The right-click menu of an FM-1's screen or label: its colour, border and name. Returns the look changed.
    fn look_menu(ui: &mut egui::Ui, look: &UnitLook, default_name: &str) -> Option<UnitLook> {
        let mut l = look.clone();
        ui.label(egui::RichText::new(tr("This FM-1's colour")).strong());
        ui.horizontal(|ui| {
            for c in UNIT_COLORS {
                let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 5.0, Color32::from_rgb(c[0], c[1], c[2]));
                if l.color == c {
                    ui.painter().rect_stroke(rect.expand(2.0), 6.0, egui::Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Outside);
                }
                if resp.clicked() { l.color = c; }
            }
            ui.color_edit_button_srgb(&mut l.color).on_hover_text(tr("Any colour"));
        });
        ui.label(egui::RichText::new(tr("Border")).strong());
        ui.horizontal(|ui| {
            for (b, t) in [(0u8, tr("None")), (1, tr("Thin")), (2, tr("Medium")), (3, tr("Thick"))] {
                ui.selectable_value(&mut l.border, b, t);
            }
        });
        ui.label(egui::RichText::new(tr("Name")).strong());
        ui.add(egui::TextEdit::singleline(&mut l.name).hint_text(default_name).desired_width(240.0));
        (l != *look).then_some(l)
    }

    /// A tab's name: "FM-1 2 · SHRUB" (its number, then what it runs when it said so).
    fn unit_name(n: usize, shared: &Mutex<Shared>, port: &str) -> String {
        let s = shared.lock().unwrap();
        let known = screen::community(s.firmware.as_deref(), s.identity.as_deref(), port).map(|c| c.name.to_string());
        let what = known.or_else(|| s.firmware.clone().map(|f| f.split_whitespace().take(2).collect::<Vec<_>>().join(" ")));
        match what {
            Some(w) if !w.is_empty() => format!("FM-1 {n} · {w}"),
            _ => format!("FM-1 {n}"),
        }
    }

    /// The keyboard, FM-1 or not (the spyglass shows it either way; it plays the FM-1 while there is one); let go if
    /// it's unplugged or another is chosen.
    fn keep_keys(&mut self, ctx: &egui::Context) {
        let sources = keys::sources();
        keys::notice_plugged(&sources);
        let minilab = sources.iter().any(|n| controls::is_minilab(n));
        if minilab && self.minilab_here == Some(false) && self.minilab_declined {
            self.minilab_declined = false; // just plugged in: that's the one to play
            self.store();
        }
        self.minilab_here = Some(minilab);
        let want = controls::wanted(&self.keys_choice, self.minilab_declined, &sources);
        if self.keys_changed {
            self.more_keys.clear(); // (opened again below, with the new channel)
        }
        if let Some(k) = &self.keys {
            if self.keys_changed || !sources.contains(&k.name) || (minilab && want.as_ref() != Some(&k.name)) {
                self.keys = None;
                controls::closed();
                if let Some(link) = &self.link {
                    keys::silence(&link.out);
                }
            }
        }
        self.keys_changed = false;
        if self.keys.is_none() {
            if let Some(name) = want {
                self.keys = keys::Keys::open(&name, self.keys_out.clone(), self.played.clone(), self.keys_channel, ctx.clone(), true);
            }
        }
        // the other keyboards play too (none while Keys is None or one was picked by name... unless "every keyboard")
        let want_more: Vec<String> = if self.all_keys && self.keys.is_some() {
            keys::others(&sources, self.keys.as_ref().map(|k| k.name.as_str()))
        } else {
            Vec::new()
        };
        // a DAW over the IAC bus plays too, once it has its own sound or track (Live/FL/GarageBand -> the app's Sitar)
        let mut want_more = want_more;
        for n in sources.iter().filter(|n| n.contains("IAC") && keys::KB_CHANNEL.lock().unwrap().contains_key(*n)) {
            if !want_more.contains(n) {
                want_more.push(n.clone());
            }
        }
        let before = self.more_keys.len();
        self.more_keys.retain(|k| want_more.contains(&k.name));
        if self.more_keys.len() != before {
            if let Some(link) = &self.link {
                keys::silence(&link.out); // (one went: nothing hangs)
            }
        }
        for name in want_more {
            if !self.more_keys.iter().any(|k| k.name == name) {
                if let Some(k) = keys::Keys::open(&name, self.keys_out.clone(), self.played.clone(), self.keys_channel, ctx.clone(), false) {
                    self.more_keys.push(k);
                }
            }
        }
    }

    /// Something moved or pressed on the keyboard's panel beside the screen.
    fn control_asked(&self, a: controls::Ask) {
        const PLAY: u8 = 12;
        const REC: u8 = 13;
        // PLAY starts and stops, and blinks on each beat while it plays (2.5 s: down to 24 BPM)
        let playing = self.shared.lock().unwrap().play_lit.is_some_and(|t| t.elapsed() < Duration::from_millis(2500));
        match a {
            controls::Ask::Send(mut m) => {
                m[0] |= self.keys_channel.saturating_sub(1);
                if let Some(o) = self.keys_out.lock().unwrap().clone() {
                    let _ = o.lock().unwrap().send(&m);
                }
            }
            controls::Ask::Play if !playing => {
                self.shared.lock().unwrap().play_lit = Some(Instant::now());
                self.tap(PLAY);
            }
            controls::Ask::Stop if playing => {
                self.shared.lock().unwrap().play_lit = None;
                self.tap(PLAY);
            }
            controls::Ask::Record => self.tap(REC),
            controls::Ask::Tap(id) => self.tap(id),
            controls::Ask::Turn(k, n) => {
                for l in self.targets() {
                    l.send_remote(&knobs::turn(k, n), |p| p.turn(k, n));
                }
            }
            _ => {}
        }
    }

    fn take_screen(&mut self, ctx: &egui::Context) {
        let mut tex = self.texture.take();
        Self::render(ctx, &self.shared, &mut tex, self.look, self.smooth_on);
        self.texture = tex;
        // the other FM-1s' screens too, while they're shown (side by side)
        if self.side_by_side {
            for u in &mut self.others {
                Self::render(ctx, &u.shared, &mut u.texture, self.look, self.smooth_on);
            }
        }
    }

    /// One FM-1's screen into its texture, when it changed.
    fn render(ctx: &egui::Context, shared: &Mutex<Shared>, texture: &mut Option<TextureHandle>, look: Look, smooth_on: bool) {
        let pixels = {
            let mut s = shared.lock().unwrap();
            if s.v2.overdue() {
                // version 2 with no SYNC for a while (the screen changes faster than it can be sent): show what came
                let s = &mut *s;
                s.v2.show(&mut s.screen.pixels);
                s.last = Some(Instant::now());
                s.changed = true;
            }
            if !s.changed {
                return;
            }
            s.changed = false;
            s.screen.pixels.clone()
        };
        let painted = look.paint_all(&pixels, SIZE);
        // Nearest: the FM-1's 5x7 letters stay crisp blocks however big they get. Smooth: a bigger copy, blended.
        if smooth_on {
            // only the rows that changed are worked out and sent to the screen (smooth.rs Smoother)
            thread_local!(static KEPT: std::cell::RefCell<std::collections::HashMap<egui::TextureId, smooth::Smoother>> = Default::default());
            let side = SIZE * smooth::SCALE;
            KEPT.with_borrow_mut(|kept| match texture {
                Some(t) if t.size() == [side, side] && kept.contains_key(&t.id()) => {
                    if let Some((y, rows)) = kept.get_mut(&t.id()).and_then(|k| k.next(&painted)) {
                        t.set_partial([0, y], ColorImage { size: [side, rows.len() / side], pixels: rows }, TextureOptions::LINEAR);
                    }
                }
                _ => {
                    let mut k = smooth::Smoother::new(SIZE);
                    let Some((_, pixels)) = k.next(&painted) else { return };
                    let img = ColorImage { size: [side, side], pixels };
                    match texture {
                        Some(t) => t.set(img, TextureOptions::LINEAR),
                        None => *texture = Some(ctx.load_texture("fm1", img, TextureOptions::LINEAR)),
                    }
                    if kept.len() > 8 { kept.clear(); }   // (FM-1s that came and went)
                    if let Some(t) = texture { kept.insert(t.id(), k); }
                }
            });
            return;
        }
        let (img, options) = (ColorImage { size: [SIZE, SIZE], pixels: painted }, TextureOptions::NEAREST);
        match texture {
            Some(t) => t.set(img, options),
            None => *texture = Some(ctx.load_texture("fm1", img, options)),
        }
    }

    /// The Mellotron button: steps through the sounds this computer has (built in or downloaded), then off
    /// (remembered). With none yet (the lite version) it opens "Mellotron sounds"; a right-click always does.
    #[allow(dead_code)] // (the old Mellotron button stepped through the sounds: the Sound menu picks one)
    fn next_mellotron(&mut self, ctx: &egui::Context) {
        let have = mellotron::installed();
        if have.is_empty() {
            self.open_sounds(ctx);
            return;
        }
        let i = have.iter().position(|s| *s == self.mellotron_sound);
        let next = match i {
            None => have[0].clone(),
            Some(i) if i + 1 < have.len() => have[i + 1].clone(),
            _ => String::new(),
        };
        self.set_mellotron(next);
    }

    /// The sounds picked to play together (mellotron_sound holds them joined with commas).
    /// Unleashed is a sound and the FM-1 played one the library has no hi-res version of: the FM-1's own sound plays,
    /// and a message asks to make one (Unleash, in the Sampler) or to stay with the FM-1's sound.
    fn unleash_frame(&mut self, ctx: &egui::Context) {
        if !self.picked().iter().any(|p| p == unleash::ID) {
            return;
        }
        self.apply_fm1_light();
        let Some(name) = unleash::missing() else { return };
        if self.unleash_declined.as_deref() == Some(name.as_str()) {
            return;
        }
        let mins = self.sampler_ui.unleash_minutes();
        let mut answer = None;
        egui::Window::new(tr("No hi-res sample"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(egui::Frame::window(&ctx.style()).fill(Color32::from_rgb(18, 32, 46)).stroke(egui::Stroke::new(3.0_f32, Color32::from_rgb(60, 220, 100))).inner_margin(20.0))
            .show(ctx, |ui| {
                ui.set_max_width(560.0);
                ui.label(egui::RichText::new(trf("No hi-res sample in the library for {}.", &[&name])).size(26.0).strong().color(Color32::WHITE));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(trf("Do you want me to make one and add it? This may take about {} minutes.", &[&mins])).size(22.0));
                ui.label(egui::RichText::new(tr("If not, you hear the sound out of the FM-1.")).size(20.0).color(Color32::from_gray(190)));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(egui::RichText::new(tr("Yes, make it")).size(22.0).strong().color(Color32::BLACK)).fill(Color32::from_rgb(60, 220, 100)).min_size(egui::vec2(220.0, 52.0))).clicked() {
                        answer = Some(true);
                    }
                    if ui.add(egui::Button::new(egui::RichText::new(tr("No, use the FM-1's sound")).size(22.0)).min_size(egui::vec2(280.0, 52.0))).clicked() {
                        answer = Some(false);
                    }
                });
            });
        match answer {
            Some(true) => {
                self.sampler_open = true;
                self.sampler_ui.request_unleash();
                self.unleash_declined = Some(name);   // (asked; while it's made, the FM-1's own sound)
            }
            Some(false) => self.unleash_declined = Some(name),
            None => {}
        }
    }

    fn picked(&self) -> Vec<String> {
        self.mellotron_sound.split(',').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect()
    }

    /// Adds a sound to what plays, or takes it away.
    fn toggle_sound(&mut self, id: &str, on: bool) {
        let mut p = self.picked();
        p.retain(|s| s != id);
        if on {
            p.push(id.to_string());
        }
        self.set_mellotron(p.join(","));
    }

    fn set_mellotron(&mut self, sound: String) {
        self.mellotron = None;                 // (dropping it stops the sound)
        self.mellotron_sound = sound;
        self.start_mellotron();
        self.store();
        self.apply_fm1_light();
    }

    /// The FM-1's own sound as its light says: down only while the Mellotron is on and the FM-1 light is dark.
    /// (Back up is sent even if another app turned it down.)
    fn apply_fm1_light(&self) {
        // (a keyboard with its own FM-1 track picked keeps the FM-1 up: it plays that track)
        // (Unleashed alone with no hi-res version of this FM-1 sound: the FM-1's own sound, the fallback)
        let fallback = self.mellotron_sound == unleash::ID && unleash::missing().is_some();
        let down = !self.mellotron_sound.is_empty() && !self.fm1_with_mellotron && !fallback && !{
            // (only keyboards plugged in now: a saved one that's away, a MiniLab say, doesn't keep the FM-1 up)
            let here = keys::sources();
            keys::KB_CHANNEL.lock().unwrap().iter().any(|(port, &c)| c != keys::APP_SOUND && here.contains(port))
        };
        if !FM1_DOWN.swap(down, std::sync::atomic::Ordering::Relaxed) && !down {
            FM1_UP_ONCE.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A light's width (for fit()).
    fn led_w(ui: &egui::Ui, name: &str) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(name.to_string(), font, Color32::WHITE);
        let d = galley.size().y.max(14.0);
        d + 6.0 + galley.size().x + 8.0
    }

    /// A light with its name: green and bright when lit, dark when not. Clickable.
    fn led(ui: &mut egui::Ui, lit: bool, name: &str) -> egui::Response {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let text_color = if lit { Color32::WHITE } else { Color32::from_gray(120) };
        let galley = ui.painter().layout_no_wrap(name.to_string(), font, text_color);
        let d = galley.size().y.max(14.0);
        let size = vec2(d + 6.0 + galley.size().x + 8.0, d + 8.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, 4.0, Color32::from_gray(45));
        }
        let c = rect.left_center() + vec2(4.0 + d / 2.0, 0.0);
        if lit {
            p.circle_filled(c, d / 2.0 + 3.0, Color32::from_rgba_unmultiplied(40, 255, 90, 60)); // the glow
            p.circle_filled(c, d / 2.0, Color32::from_rgb(40, 230, 80));
        } else {
            p.circle_filled(c, d / 2.0, Color32::from_gray(55));
            p.circle_stroke(c, d / 2.0, egui::Stroke::new(1.0_f32, Color32::from_gray(90)));
        }
        p.galley(egui::pos2(c.x + d / 2.0 + 6.0, rect.center().y - galley.size().y / 2.0), galley, text_color);
        resp
    }

    /// After a flash: a different firmware than last time turns the app's sound off (it would play over the new
    /// firmware's own sound, and may not suit it). Decided 5 s after its screen first came, once it has said what it is.
    fn check_new_firmware(&mut self) {
        if self.firmware_checked || self.link.is_none() {
            return;
        }
        let (since, identity, firmware) = {
            let s = self.shared.lock().unwrap();
            (s.screen_since, s.identity.clone(), s.firmware.clone())
        };
        if !since.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) || (identity.is_none() && firmware.is_none()) {
            return;
        }
        self.firmware_checked = true;
        let now = format!("{}|{}", identity.unwrap_or_default(), firmware.unwrap_or_default());
        if now == self.last_firmware {
            return;
        }
        if !self.last_firmware.is_empty() && !self.mellotron_sound.is_empty() {
            eprintln!("new firmware ({} -> {now}): the app's sound off", self.last_firmware);
            self.set_mellotron(String::new());
            self.new_firmware_at = Some(Instant::now());
        }
        self.last_firmware = now;
        self.store();
    }

    fn start_mellotron(&mut self) {
        if !self.mellotron_sound.is_empty() && self.mellotron.is_none() {
            self.mellotron = mellotron::Mellotron::start(&self.mellotron_sound);
        }
    }

    /// Opens "Mellotron sounds" and fetches the list online (the only time the app goes online, with a download).
    fn open_sounds(&mut self, ctx: &egui::Context) {
        self.sounds_open = true;
        *self.sounds_list.lock().unwrap() = None;
        let (list, note, ctx) = (self.sounds_list.clone(), self.sounds_note.clone(), ctx.clone());
        std::thread::spawn(move || {
            let added = mellotron::import_downloads();
            if !added.is_empty() {
                *note.lock().unwrap() = Some(trf("Found in your Downloads and added: {}. They're in the Sound menu.", &[&added.join(", ")]));
            }
            *list.lock().unwrap() = Some(mellotron::list());
            ctx.request_repaint();
        });
    }

    /// The FM-1 over Wi-Fi asks for the code its screen shows (wifi.rs pairing): a box to type it in, on top.
    fn pair_window(&mut self, ctx: &egui::Context) {
        if !wifi::PAIR_ASK.load(std::sync::atomic::Ordering::Relaxed) {
            self.pair_text.clear();
            self.pair_said = false;
            return;
        }
        if !self.pair_said {
            // (said once: no reading needed)
            self.pair_said = true;
            speak::say("To connect over Wi-Fi, hold PLAY on the FM-1 for two seconds.");
        }
        let wrong = wifi::PAIR_WRONG.load(std::sync::atomic::Ordering::Relaxed);
        egui::Window::new("FM-1 Wi-Fi code").collapsible(false).resizable(false).constrain(true)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.style_mut().override_text_style = Some(egui::TextStyle::Heading);
                ui.label(egui::RichText::new("Hold PLAY on the FM-1 for 2 seconds").size(44.0).strong().color(Color32::from_rgb(255, 210, 90)));
                ui.label("That lets this computer in, until the FM-1 is switched off. A quick press still plays the music as always.");
                ui.add_space(8.0);
                ui.label("Or type the code the FM-1 shows under WI-FI: HOLD PLAY (it changes after a minute):");
                if wrong {
                    ui.label(egui::RichText::new("That code didn't match. Look at the FM-1's screen and try again.").color(Color32::from_rgb(255, 140, 120)));
                }
                let r = ui.add(egui::TextEdit::singleline(&mut self.pair_text).desired_width(160.0)
                    .font(egui::FontId::proportional(40.0)).char_limit(4));
                r.request_focus();
                self.pair_text.retain(|c| c.is_ascii_digit());
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)); // (the box keeps the focus: Return is for it)
                let go = ui.add_enabled(self.pair_text.len() == 4, egui::Button::new("Connect")).clicked();
                if (go || enter) && self.pair_text.len() == 4 {
                    if let Ok(c) = self.pair_text.parse::<u16>() {
                        wifi::PAIR_WRONG.store(false, std::sync::atomic::Ordering::Relaxed);
                        *wifi::PAIR_CODE.lock().unwrap() = Some(c);
                    }
                    self.pair_text.clear();
                }
            });
        ctx.request_repaint_after(Duration::from_millis(300));
    }

    fn sounds_window(&mut self, ctx: &egui::Context) {
        let found = self.sounds_found.lock().unwrap().take();
        if let Some(added) = found {
            if !added.is_empty() {
                self.open_sounds(ctx);
                *self.sounds_note.lock().unwrap() = Some(trf("Found in your Downloads and added: {}. They're in the Sound menu.", &[&added.join(", ")]));
            } else {
                *self.sounds_found.lock().unwrap() = None;
            }
        }
        let ready = self.sounds_ready.lock().unwrap().take();
        if let Some(id) = ready {
            self.toggle_sound(&id, true);      // a sound just downloaded: it plays straight away (with any others on)
        }
        if !self.sounds_open {
            return;
        }
        let mut open = true;
        let list = self.sounds_list.lock().unwrap().clone();
        let note = self.sounds_note.lock().unwrap().clone();
        let mut remove: Option<String> = None;
        // always inside the app's window, its ✕ in sight: a long list scrolls inside it
        let room = ctx.screen_rect().shrink(20.0);
        egui::Window::new(tr("Get sounds")).id(egui::Id::new("Get sounds")).open(&mut open).collapsible(false).resizable(false).constrain(true)
            .max_width(room.width().min(860.0)).max_height(room.height() - 40.0).vscroll(true)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 20.0)).show(ctx, |ui| {
                ui.style_mut().override_text_style = Some(egui::TextStyle::Heading);
                ui.label(tr("Download the sounds you want, then pick them in the Sound menu: click one or several to light them and play them together. The lights in the bar show what you hear."));
                ui.separator();
                match &list {
                    None => {
                        ui.label(tr("Getting the list of sounds…"));
                    }
                    Some(Err(e)) => {
                        ui.label(trf("The list of sounds can't be reached now ({}). Check the internet connection and try again.", &[&i18n::tr_any(e)]));
                        let have = mellotron::installed();
                        if !have.is_empty() {
                            ui.label(trf("On this computer: {}.", &[&have.join(", ")]));
                        }
                    }
                    Some(Ok(packs)) => {
                        let missing: Vec<mellotron::Pack> = packs.iter().filter(|p| !mellotron::bundled(&p.id) && !mellotron::downloaded(&p.id)).cloned().collect();
                        let busy = note.as_deref().is_some_and(|n| downloading(n));
                        if (!missing.is_empty() || !rich::downloaded()) && !busy {
                            let mb = missing.iter().map(|p| p.bytes).sum::<u64>() as f64 / 1048576.0 + if rich::downloaded() { 0.0 } else { rich::SIZE_MB as f64 };
                            if ui.button(trf("Get all ({} MB)", &[&format!("{mb:.0}")])).on_hover_text(tr("Every sound you don't have yet, one after another")).clicked() {
                                let (note, ready, ctx) = (self.sounds_note.clone(), self.sounds_ready.clone(), ctx.clone());
                                std::thread::spawn(move || {
                                    let mut got = Vec::new();
                                    for p in &missing {
                                        *note.lock().unwrap() = Some(trf("Downloading {}…", &[&p.name]));
                                        ctx.request_repaint();
                                        if mellotron::download(p).is_ok() {
                                            got.push(p.name.clone());
                                        }
                                    }
                                    if !rich::downloaded() {
                                        *note.lock().unwrap() = Some(trf("Downloading {}…", &[&"Rich (GeneralUser GS)"]));
                                        ctx.request_repaint();
                                        if rich::download().is_ok() {
                                            got.push("Rich".into());
                                        }
                                    }
                                    *note.lock().unwrap() = Some(if got.is_empty() { tr("Nothing could be downloaded now. Try again later.").into() } else { trf("Ready: {}. They're in the Sound menu.", &[&got.join(", ")]) });
                                    if let Some(p) = missing.first() {
                                        *ready.lock().unwrap() = Some(p.id.clone());
                                    }
                                    ctx.request_repaint();
                                });
                            }
                        }
                        egui::Grid::new("sounds").spacing(vec2(24.0, 12.0)).show(ui, |ui| {
                            for p in packs {
                                ui.label(&p.name);
                                if mellotron::bundled(&p.id) {
                                    ui.label(tr("built in"));
                                } else if mellotron::downloaded(&p.id) {
                                    if ui.button(tr("Remove")).clicked() {
                                        remove = Some(p.id.clone());
                                    }
                                } else if note.as_deref().is_some_and(|n| downloading(n)) {
                                    ui.label(format!("{:.1} MB", p.bytes as f64 / 1048576.0));
                                } else if ui.button(trf("Download ({} MB)", &[&format!("{:.1}", p.bytes as f64 / 1048576.0)])).clicked() {
                                    let (p, note, ready, ctx) = (p.clone(), self.sounds_note.clone(), self.sounds_ready.clone(), ctx.clone());
                                    *note.lock().unwrap() = Some(trf("Downloading {}…", &[&p.name]));
                                    std::thread::spawn(move || {
                                        match mellotron::download(&p) {
                                            Ok(()) => {
                                                *note.lock().unwrap() = Some(trf("{} is ready: the Mellotron button steps through it.", &[&p.name]));
                                                *ready.lock().unwrap() = Some(p.id.clone());
                                            }
                                            Err(e) => *note.lock().unwrap() = Some(trf("{} couldn't be downloaded ({}). Try again later.", &[&p.name, &i18n::tr_any(&e)])),
                                        }
                                        ctx.request_repaint();
                                    });
                                }
                                ui.end_row();
                            }
                        });
                    }
                }
                // Rich: GeneralUser GS, the closest instrument to the FM-1's sound (rich.rs)
                ui.separator();
                ui.label(egui::RichText::new("Rich").strong());
                ui.label(tr("A rich version of the FM-1's sound, out of this computer: the closest of 128 instruments to the sound the FM-1 plays (its flute, organ, strings, bells…), from GeneralUser GS by S. Christian Collins (free)."));
                ui.horizontal(|ui| {
                    if rich::downloaded() {
                        if ui.button(tr("Remove Rich")).clicked() {
                            remove = Some(rich::ID.to_string());
                        }
                    } else if note.as_deref().is_some_and(|n| downloading(n)) {
                        ui.label(format!("{} MB", rich::SIZE_MB));
                    } else if ui.button(trf("Download Rich ({} MB)", &[&rich::SIZE_MB])).clicked() {
                        let (note, ready, ctx) = (self.sounds_note.clone(), self.sounds_ready.clone(), ctx.clone());
                        *note.lock().unwrap() = Some(trf("Downloading {}…", &[&"Rich (GeneralUser GS)"]));
                        std::thread::spawn(move || {
                            match rich::download() {
                                Ok(()) => {
                                    *note.lock().unwrap() = Some(tr("Rich is ready: the Mellotron button steps through it.").into());
                                    *ready.lock().unwrap() = Some(rich::ID.to_string());
                                }
                                Err(e) => *note.lock().unwrap() = Some(trf("{} couldn't be downloaded ({}). Try again later.", &[&"Rich", &i18n::tr_any(&e)])),
                            }
                            ctx.request_repaint();
                        });
                    }
                });
                if rich::downloaded() {
                    let pick = *rich::PICK.lock().unwrap();
                    let auto = trf("Auto: {}", &[&rich::GM[rich::program_for(&rich::FM1_SOUND.lock().unwrap()) as usize]]);
                    let shown = pick.map_or(auto.clone(), |p| rich::GM[p as usize].to_string());
                    let mut new_pick = pick;
                    egui::ComboBox::from_label(tr("Instrument")).selected_text(shown).height(400.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut new_pick, None, trf("{} (follows the FM-1's sound)", &[&auto]));
                        for (i, n) in rich::GM.iter().enumerate() {
                            ui.selectable_value(&mut new_pick, Some(i as u8), *n);
                        }
                    });
                    if new_pick != pick {
                        *rich::PICK.lock().unwrap() = new_pick;
                        self.store();
                    }
                }
                if unleash::ENABLED {
                    // Unleashed (unleash.rs): everyone's hi-res versions of the FM-1's own sounds, one click
                    ui.separator();
                    ui.label(egui::RichText::new(tr("Unleashed library")).strong().color(Color32::from_rgb(60, 220, 100)));
                    ui.label(tr("Hi-res versions of the FM-1's own sounds, made by Unleash and shared: each FM-1 sound matched to the closest hi-res instrument and tuned to the FM-1's tone. Then pick Unleashed in the Sound menu."));
                    ui.horizontal(|ui| {
                        let busy = unleash::pack_status().lock().unwrap().starts_with(tr("Downloading the Unleashed library…"));
                        let label = if unleash::pack_installed() { tr("Update the Unleashed library") } else { tr("Download the Unleashed library") };
                        if ui.add_enabled(!busy, egui::Button::new(egui::RichText::new(format!("⬇ {label}")).strong())).clicked() {
                            unleash::get_pack(ctx.clone());
                        }
                        let st = unleash::pack_status().lock().unwrap().clone();
                        if !st.is_empty() {
                            ui.label(st);
                        }
                    });
                }
                // BIG SCREEN BIRDS OF THE WORLD (birds.rs): the real recordings, photos and names
                ui.separator();
                ui.label(egui::RichText::new(tr("Birds of the World")).strong());
                ui.label(tr("For the BIG SCREEN BIRDS OF THE WORLD firmware: each bird's real recording (SEL on the FM-1 plays it here, so you hear the difference), and its photo and names in the spyglass. From Wikimedia Commons; who made each one is in CREDITS.md."));
                ui.horizontal(|ui| {
                    if birds::pack_installed() {
                        if ui.button(tr("Remove the bird pack")).clicked() {
                            birds::remove_pack();
                        }
                    } else if ui.button(tr("Download the bird pack (about 7 MB)")).clicked() {
                        birds::get_pack(ctx.clone());
                    }
                    let st = birds::status().lock().unwrap().clone();
                    if !st.is_empty() {
                        ui.label(st);
                    }
                });
                if let Some(n) = &note {
                    ui.add_space(8.0);
                    ui.label(n);
                }
            });
        if let Some(id) = remove {
            if self.picked().contains(&id) {
                self.toggle_sound(&id, false);
            }
            if id == rich::ID { rich::remove() } else { mellotron::remove(&id) }
        }
        if !open {
            self.sounds_open = false;
            *self.sounds_note.lock().unwrap() = None;
        }
        if self.sounds_note.lock().unwrap().as_deref().is_some_and(|n| downloading(n)) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// For recording videos only: with FM1_DEMO=FILE set at start, commands written into FILE run (one a line), then
    /// the file goes: double, shimmer, leslie, floyd, sieve, studio, juno (switches; juno 1|2|3 picks I, II, I+II), smooth (each switches), guitar K (picks guitar K),
    /// effects / guitars / close (the drawers), mix N (the guitars' mix), press NAME, turn NAME N, macro NAME (or its
    /// lesson number: macro 7), debug / back (the bug button's debugger, and back). Without FM1_DEMO: nothing.
    fn demo_commands(&mut self, ctx: &egui::Context) {
        static FILE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        let Some(f) = FILE.get_or_init(|| std::env::var_os("FM1_DEMO").map(PathBuf::from)) else { return };
        ctx.request_repaint_after(Duration::from_millis(if self.film_ptr.is_some() { 16 } else { 50 }));
        if let Some(p) = &self.film_ptr {
            p.draw(&ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("film pointer"))));
        }
        let Ok(text) = std::fs::read_to_string(f) else { return };
        let _ = std::fs::remove_file(f);
        for line in text.lines() {
            // press NAME (a button, as knobs::BUTTONS; never SAVE) / turn NAME N (a knob, as knobs::NAMES with no space:
            // KNOB1; N clicks, minus to the left): through the app, so it goes gold and is said (Speak on)
            let words: Vec<&str> = line.split_whitespace().collect();
            if matches!(words.first(), Some(&"click") | Some(&"drag")) {
                let n: Vec<f32> = words[1..].iter().filter_map(|w| w.parse().ok()).collect();
                if n.len() >= 2 { self.film.push_back((egui::pos2(n[0], n[1]), n.get(2).copied().unwrap_or(0.0), n.get(3).copied().unwrap_or(0.0) as u64)) }
                continue;
            }
            if words.first() == Some(&"nopointer") { self.film_ptr = None; continue }
            if matches!(words.first(), Some(&"press") | Some(&"turn") | Some(&"macro")) {
                self.demo_q.push_back(line.to_string());   // (the pointer goes there first: demo_pointer)
                continue;
            }
            let mut w = line.split_whitespace();
            match (w.next(), w.next().and_then(|n| n.parse::<usize>().ok())) {
                (Some("double"), _) => self.toggle_double(),
                (Some("shimmer"), _) => self.toggle_shimmer(),
                (Some("taj"), _) => self.toggle_taj(),
                (Some("pedals"), Some(k)) if k < guitar::KINDS => self.guitar_view = if self.guitar_view.is_some() { None } else { Some(k) },
                (Some("sampler"), _) => self.sampler_open = !self.sampler_open,
                (Some("chords"), _) => self.chords_open = !self.chords_open,
                (Some("melancholy"), _) => self.toggle_melancholy(),
                (Some("settings"), _) => self.settings_open = !self.settings_open,
                (Some("leslie"), _) => self.toggle_leslie(),
                (Some("floyd"), _) => self.toggle_tape(),
                (Some("sieve"), _) => self.toggle_sieve(),
                (Some("studio"), _) => self.toggle_studio(),
                (Some("tube"), _) => self.toggle_tube(),
                (Some("juno"), Some(m)) => { if self.juno.is_none() { self.toggle_juno() } self.juno_mode(m as u32) }
                (Some("juno"), None) => self.toggle_juno(),
                (Some("smooth"), _) => self.toggle_smooth(),
                (Some("guitar"), Some(k)) if k < guitar::KINDS => self.pick_guitar(k),
                (Some("mix"), Some(n)) => guitar::MIX.store(n.min(100) as u32, std::sync::atomic::Ordering::Relaxed),
                (Some("effects"), _) => { self.effects_open = true; self.guitars_open = false; }
                (Some("guitars"), _) => { self.guitars_open = true; self.effects_open = false; }
                (Some("close"), _) => { self.guitars_open = false; self.effects_open = false; }
                (Some("debug"), _) => self.open_side(ctx, false),
                (Some("slotedit"), _) => self.open_side(ctx, true),
                (Some("messages"), _) => self.slots.page = slots::Page::Messages,
                (Some("before"), _) => self.slots.press_ab = Some(false),
                (Some("after"), _) => self.slots.press_ab = Some(true),
                (Some("slotplay"), Some(i)) if i < 12 => self.slots.press = Some(i),
                (Some("scroll"), Some(y)) => self.slots.scroll_to = Some(y as f32),
                (Some("slotknob"), Some(id)) => self.slots.turn = line.split_whitespace().nth(2).and_then(|v| v.parse().ok()).map(|v| (id as u8, v)),
                (Some("fx"), Some(i)) if i < 4 => self.slots.bench.open(i as u8),
                (Some("fxplay"), _) => self.slots.bench.play(),
                // (the page's own Save and Undo, for the tests on a real FM-1; what it says goes to the log)
                (Some("fxsave"), _) => { let fx = self.slots.bench.fx; self.slots.bench.save(fx, slotfx::Shelf::new()) }
                (Some("fxundo"), _) => self.slots.bench.undo(slotfx::Shelf::new()),
                (Some("fxtune"), Some(i)) => { self.slots.bench.tune = i == 1; if self.slots.bench.player.is_some() { self.slots.bench.play() } }
                (Some("fxrec"), Some(i)) => if i == 1 { self.slots.bench.rec_start() } else { self.slots.bench.rec_stop() },
                (Some("fxbring"), _) => self.slots.bench.bring(match line.split_whitespace().nth(1) { Some("pads") => fit::Source::Pads, Some("birds") => fit::Source::Birds, Some(w) if w.starts_with('/') => fit::Source::File(w.into()), Some(w) => w.parse().map_or_else(|_| fit::Source::Sound(w.into()), fit::Source::Bird), None => fit::Source::Pads }),
                (Some("fxrack"), Some(i)) if i >= 1 && i <= rack::LAST as usize => { self.slots.bench.pick(i as u8); self.slots.bench.plain = false }
                (Some("fxsong"), Some(i)) if i < 16 => { self.slots.bench.song = i; if self.slots.bench.player.is_some() { self.slots.bench.play() } }
                (Some("fxplain"), Some(i)) => self.slots.bench.plain = i == 1,
                // (knob * 1000 + value + 500: the numbers here can't be negative)
                (Some("fxknob"), Some(i)) if i < 900_000 => { let (k, v) = (i / 1000, i as i32 % 1000 - 500); if k < self.slots.bench.fx.v.len() { self.slots.bench.fx.v[k] = v; self.slots.bench.plain = false } }
                (Some("fxsays"), _) => { let b = &self.slots.bench; eprintln!("SLOT {:?} busy {} bad {} says {:?} rack {} ready {} other {} original {}", b.slot, b.job.is_some() || b.bringing(), b.bad, b.says, b.fx.rack, b.ready, b.other.is_some(), b.is_original()) }
                (Some("fxstop"), _) => self.slots.bench.player = None,
                (Some("fxready"), Some(i)) if i < slotfx::READY.len() => { self.slots.bench.try_one(i); self.slots.bench.plain = false }
                (Some("slots"), _) => self.slots.page = slots::Page::Slots,
                (Some("works"), _) => self.slots.page = slots::Page::Works,
                (Some("back"), _) => self.start_flip(ctx, false),
                _ => eprintln!("demo: what's {line:?}?"),
            }
        }
        ctx.request_repaint();
    }

    /// Filming: one press / turn, now that the pointer is on it.
    fn demo_do(&mut self, line: &str) {
        let words: Vec<&str> = line.split_whitespace().collect();
            if let ["press", name] = words[..] {
                if let Some(id) = knobs::BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(name)).filter(|&id| knobs::BUTTONS[id] != "SAVE") {
                    let id = id as u8;
                    for l in self.link.iter() {
                        l.send_remote(&knobs::press(id, true), |p| p.press(id, true));
                    }
                    self.demo_release = Some((id, Instant::now()));   // (let go in demo_pointer)
                    announce::pressed(id);
                }
                return;
            }
            if let ["turn", name, n] = words[..] {
                if let (Some(k), Ok(n)) = (knobs::NAMES.iter().position(|k| k.replace(' ', "").eq_ignore_ascii_case(name)), n.parse::<i32>()) {
                    let m = self.knobs.nudge(k, n);
                    for l in self.link.iter() {
                        l.send_remote(&m, |panel| match m.get(4) {
                            Some(4) => panel.turn(m[5], if m[6] >= 64 { m[6] as i32 - 128 } else { m[6] as i32 }),
                            Some(6) => panel.master(m[5] as u16 | (m[6] as u16) << 7),
                            _ => {}
                        });
                    }
                    announce::turned(k, n);
                }
                return;
            }
    }

    /// Filming: the pretend pointer glides to the next control in the queue, then it's clicked or turned (gold, said).
    fn demo_pointer(&mut self, ctx: &egui::Context) {
        if let Some((id, at)) = self.demo_release {
            if at.elapsed() >= Duration::from_millis(120) {
                for l in self.link.iter() {
                    l.send_remote(&knobs::press(id, false), |p| p.press(id, false));
                }
                self.demo_release = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        if self.demo_q.is_empty() && self.demo_busy.is_none() && self.demo_ptr.as_ref().is_none_or(|p| p.clicked.is_none_or(|c| c.elapsed() > Duration::from_secs(3))) {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(16));
        let screen = ctx.screen_rect();
        let ptr = self.demo_ptr.get_or_insert_with(|| announce::Pointer::new(screen.center_bottom() - vec2(0.0, 80.0)));
        let there = ptr.step();
        if let Some((line, at)) = self.demo_busy.clone() {
            if there && ptr.clicked.is_none() {
                ptr.clicked = Some(Instant::now());
                self.demo_do(&line);
            } else if self.demo_ptr.as_ref().is_some_and(|p| p.clicked.is_some_and(|c| c.elapsed() > Duration::from_millis(1100))) || at.elapsed() > Duration::from_secs(5) {
                self.demo_busy = None;
            }
        } else if let Some(line) = self.demo_q.pop_front() {
            // `macro NAME`: the Macros panel opens and that macro runs (its presses glow and are said)
            if let Some(name) = line.strip_prefix("macro ") {
                let firmware = self.macro_firmware();
                if let Some(m) = macros::for_firmware(&firmware).and_then(|f| f.macros.into_iter().find(|m| m.name.eq_ignore_ascii_case(name.trim()) || m.name.starts_with(&format!("{}.", name.trim())))) {
                    self.macros_open = true;
                    self.macro_ask = None;
                    if self.macro_run.is_none() {
                        self.macro_run = Some(macros::Run::new(&m, Instant::now()));
                    }
                } else {
                    eprintln!("demo: no macro {name:?} for {firmware:?}");
                }
                return;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let id = match words[..] {
                ["press", n] => knobs::BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(n)).map(|i| i as u16),
                ["turn", n, _] => knobs::NAMES.iter().position(|k| k.replace(' ', "").eq_ignore_ascii_case(n)).map(|i| 100 + i as u16),
                _ => None,
            };
            if let Some(to) = id.and_then(announce::spot_of) {
                ptr.clicked = None;
                ptr.go(to + vec2(2.0, 4.0));
                self.demo_busy = Some((line, Instant::now()));
            }
        }
        if let Some(p) = &self.demo_ptr {
            p.draw(&ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("demo_pointer"))));
        }
    }

    fn toggle_smooth(&mut self) {
        self.smooth_on = !self.smooth_on;
        self.mirror_on = true; // it's the mirror that's smooth: show it
        self.repaint_all(); // repaint it the other way
        self.store();
    }

    /// Why there's no picture, if there isn't one.
    /// The FM-1's firmware has the older Big Screen: its screen came a while ago, but no Key Lights (Charles Vestal's
    /// mirror sends its lights its own way: never stale).
    fn stale(&self) -> bool {
        if self.link.as_ref().is_none_or(|l| l.fb.is_active()) {
            return false;
        }
        let s = self.shared.lock().unwrap();
        // only a firmware that said what it is: our older builds always do; one whose author added the screen himself
        // and that doesn't answer (SHRUB) isn't "the older Big Screen" (nothing newer of it to get)
        let known = s.identity.is_some() || s.firmware.is_some();
        let own = s.identity.as_deref().is_some_and(|id| OWN_BIG_SCREEN.iter().any(|o| id.starts_with(o)));
        known && !own && s.lights.is_none() && s.screen_since.is_some_and(|t| t.elapsed() > STALE_AFTER)
    }

    fn need(&self) -> Option<Need> {
        let (last, identity, firmware) = {
            let s = self.shared.lock().unwrap();
            (s.last, s.identity.clone(), s.firmware.clone())
        };
        // No FM-1: nobody waits (the Lookout): the AIK Piano plays; the page on plugging one in only when asked for.
        let Some(link) = &self.link else { return if self.plug_help { Some(Need::Plug) } else { None } };
        // The FM-1 only sends what changes, so a still screen is quiet: once it has come, keep it.
        if last.is_some_and(|t| t >= link.opened) {
            return None;
        }
        if link.opened.elapsed() < QUIET {
            return Some(Need::Connecting);
        }
        if is_smk(&link.name) || identity.as_deref().is_some_and(is_smk) {
            return Some(Need::Smk);
        }
        let known = screen::community(firmware.as_deref(), identity.as_deref(), &link.name);
        Some(match identity {
            Some(id) if is_bluetooth(&link.name) && !install::is_updater(&id) => Need::Bluetooth, // installs need USB
            _ if known.is_some() => Need::Community(known.unwrap()),
            Some(id) if id.starts_with("FM-1_0") => Need::Original,
            Some(id) if install::is_open_firmware(&id) => Need::Open,
            Some(id) if install::is_updater(&id) => Need::Updater,
            Some(id) => Need::Other(id),
            None if link.name.to_lowercase().contains("usb composite") => Need::Original,
            None => Need::Unknown(link.name.clone()),
        })
    }

    /// Instead of the screen: what to do, step by step, in big type.
    fn need_panel(&mut self, ui: &mut egui::Ui, need: Need) {
        let body = |ui: &mut egui::Ui, t: &str| {
            ui.label(egui::RichText::new(t).size(24.0));
        };
        let heading = |ui: &mut egui::Ui, t: &str| {
            ui.label(egui::RichText::new(t).size(34.0).strong().color(Color32::WHITE));
        };
        // Any firmware without Big Screen: the big way to one (aikellogg.com's Make a Big Screen: any Firmware Hub
        // firmware, made Big Screen with Big Knobs and Key Lights)
        let make_big = |ui: &mut egui::Ui| {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr("You need to install a Big Screen firmware of your choice.")).size(30.0).strong().color(Color32::from_rgb(255, 210, 31)));
            let b = egui::Button::new(egui::RichText::new(tr("Choose one at aikellogg.com  ›")).size(30.0).strong().color(Color32::BLACK))
                .fill(Color32::from_rgb(255, 210, 31)).min_size(vec2(460.0, 64.0));
            if ui.add(b).on_hover_text(tr("aikellogg.com › Make a Big Screen: pick any FM-1 firmware from The Firmware Hub and download it with Big Screen, Big Knobs and Key Lights")).clicked() {
                open_url(MAKE_BIG_SCREEN);
            }
            ui.add_space(10.0);
        };
        let step1 = |ui: &mut egui::Ui| {
            body(ui, tr("Step 1 · On M-VAVE's FM1 Workbench page (in Chrome or Edge), put M-VAVE's free Official Open firmware on it: Device update › Recovery & force update › tick \"Force flash\" › Connect device › tick \"I have backed up…\" › Force flash. It replaces the FM-1's sounds with M-VAVE's: if you made your own, save them first on the page's Projects & sounds tab."));
            if ui.button(tr("Open M-VAVE's page")).clicked() {
                open_url(WORKBENCH);
            }
            body(ui, tr("Step 2 · Come back to this window: it will offer to install Big Screen."));
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(820.0);
            ui.add_space(30.0);
            if let Some(progress) = self.install.clone() {
                let p = progress.lock().unwrap().clone();
                if let Some(e) = p.error {
                    heading(ui, tr("The install stopped"));
                    body(ui, &{ let e = i18n::tr_any(&e); let mut c = e.chars(); c.next().map_or(String::new(), |f| format!("{}{}.", f.to_uppercase(), c.as_str())) });
                    body(ui, tr("Leave the FM-1 plugged in and on, close other apps that use it, and click Try again: it carries on where it stopped. If the FM-1 is plugged in through a hub, plug it straight into the computer. M-VAVE's page (or M-Upgrade) can also always install firmware on it."));
                    ui.horizontal(|ui| {
                        if ui.button(tr("Try again")).clicked() {
                            self.start_install();
                        }
                        if ui.button(tr("Close")).clicked() {
                            self.install = None;
                        }
                    });
                    return;
                }
                if !p.done {
                    heading(ui, tr("Installing Big Screen…"));
                    body(ui, &i18n::tr_any(&p.step));
                    ui.add(egui::ProgressBar::new(p.percent as f32 / 100.0).show_percentage().desired_height(36.0));
                    body(ui, tr("Keep the FM-1 plugged in and on. It restarts by itself at the end (about 2 minutes in all)."));
                    return;
                }
                heading(ui, tr("Big Screen is installed"));
                body(ui, tr("The FM-1 is coming back; its screen will appear here."));
                return;
            }
            match need {
                Need::Plug => {
                    if ui.button(egui::RichText::new(tr("‹ Back to the AIK Piano")).size(22.0)).clicked() {
                        self.plug_help = false;
                    }
                    ui.horizontal_wrapped(|ui| {
                        heading(ui, tr("No FM-1 yet"));
                        ui.add_space(24.0);
                        let b = egui::Button::new(egui::RichText::new(tr("Get a Big Screen firmware at aikellogg.com  ›")).size(26.0).strong().color(Color32::BLACK))
                            .fill(Color32::from_rgb(255, 210, 31)).min_size(vec2(520.0, 60.0));
                        if ui.add(b).clicked() {
                            open_url(MAKE_BIG_SCREEN);
                        }
                    });
                    body(ui, tr("Plug it into this computer with its USB cable and turn it on."));
                    body(ui, tr("Or over Wi-Fi, if its firmware has it: hold PLAY on the FM-1 for 2 seconds, and its screen shows its network's name and password. Join that network on this computer, and the FM-1 appears here by itself."));
                    #[cfg(target_os = "macos")]
                    {
                        body(ui, tr("Or over Bluetooth: turn on the FM-1's Bluetooth (hold HOME and press GLO: K1 BLUETOOTH ON, K3 BLE ROLE DEVICE). Then in Audio MIDI Setup, Window › Show MIDI Studio, click the Bluetooth button and Connect next to FM1 Community_BLE. It appears here by itself."));
                        if ui.button(tr("Open Audio MIDI Setup")).clicked() {
                            let _ = std::process::Command::new("open").args(["-a", "Audio MIDI Setup"]).spawn();
                        }
                    }
                }
                Need::Connecting => heading(ui, tr("Connecting to the FM-1…")),
                Need::Original => {
                    heading(ui, tr("This FM-1 has M-VAVE's original firmware"));
                    make_big(ui);
                    body(ui, tr("To show its screen here it needs the FM-1 Big Screen firmware: M-VAVE's free Official Open firmware plus one small addition that sends the screen to this app. Two steps, and you can go back to the original whenever you like."));
                    step1(ui);
                }
                Need::Open => {
                    heading(ui, tr("This FM-1 runs M-VAVE's Open firmware"));
                    make_big(ui);
                    body(ui, tr("Install the Big Screen version of it: the same firmware, plus sending its screen to this app. It takes about 2 minutes."));
                    if self.confirming {
                        body(ui, tr("Ready? Keep the FM-1 plugged in and on until it's done, and close other apps that use it (on Windows only one app can use it at a time). If you made your own sounds or projects, saving them first on M-VAVE's page is always a good idea."));
                        ui.horizontal(|ui| {
                            if ui.button(tr("Install now")).clicked() {
                                self.confirming = false;
                                self.start_install();
                            }
                            if ui.button(tr("Cancel")).clicked() {
                                self.confirming = false;
                            }
                        });
                    } else if ui.button(tr("Install Big Screen…")).clicked() {
                        self.confirming = true;
                    }
                }
                Need::Updater => {
                    heading(ui, tr("The FM-1 is waiting in its updater"));
                    body(ui, tr("An update stopped partway, so the FM-1 is waiting for the rest of its firmware. Nothing is broken. Keep it plugged in and on, close other apps that use it, and finish installing Big Screen here (about 2 minutes). M-VAVE's page can also finish it."));
                    if ui.button(tr("Finish installing Big Screen")).clicked() {
                        self.start_install();
                    }
                }
                Need::Community(c) => {
                    heading(ui, &trf("This FM-1 runs {}", &[&c.name]));
                    make_big(ui);
                    body(ui, &trf("It's fine to keep using it. But the regular {} doesn't send its screen, so it can't show here: FM-1 Big Screen needs the Big Screen version of the firmware on the FM-1.", &[&c.name]));
                    if c.released {
                        body(ui, &trf("Install {}: the same {}, plus sending its screen to this app. Its page has the download and how to install it. Then plug the FM-1 in again and open this app.", &[&c.build, &c.name]));
                        if ui.button(trf("Open the {} + Big Screen page", &[&c.name])).clicked() {
                            open_url(c.url);
                        }
                    } else if c.name == "LOOM-8" {
                        body(ui, tr("LOOM-8 shows its own screen big on its Mirror page (Chrome or Edge, over USB)."));
                        if ui.button(tr("Open LOOM-8's Mirror page")).clicked() {
                            open_url(c.url);
                        }
                    } else {
                        body(ui, &trf("A Big Screen version of {} is made and offered to its author, but there's no download yet. Its page says where it stands.", &[&c.name]));
                        if ui.button(trf("About {} + Big Screen", &[&c.name])).clicked() {
                            open_url(c.url);
                        }
                    }
                    body(ui, tr("The spyglass (notes, chords, the staff) works with any firmware, Big Screen or not: turn it on with Spyglass, and play through Keys."));
                }
                Need::Smk => {
                    heading(ui, tr("This SMK-37 isn't sending its screen"));
                    body(ui, tr("Its firmware doesn't send it here. SHRUB's newest version does."));
                    body(ui, tr("Nothing in this app installs on an SMK-37."));
                    if ui.button(egui::RichText::new(tr("Use it as a keyboard")).size(22.0)).clicked() {
                        SMK_KEYS_CHOSEN.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    return;                              // (the advice below is the FM-1's)
                }
                Need::Other(id) => {
                    heading(ui, tr("This FM-1 runs another firmware"));
                    make_big(ui);
                    body(ui, &trf("It says it is \"{}\". It's fine to keep using it, and nothing needs changing. This firmware doesn't send its screen, so it can't show here.", &[&id]));
                    body(ui, tr("Only if you want to see the screen here: Big Screen replaces this firmware, and it installs over M-VAVE's Official Open firmware, so that comes first."));
                    step1(ui);
                }
                Need::Bluetooth => {
                    heading(ui, tr("No screen over Bluetooth yet"));
                    body(ui, tr("This FM-1 sends its screen over USB only. The newer Big Screen firmware in this app sends it over Bluetooth too: plug the FM-1 in with its USB cable once, and this app offers to update it (about 2 minutes). Installing over Bluetooth isn't possible."));
                }
                Need::Unknown(name) => {
                    heading(ui, tr("No screen from the FM-1 yet"));
                    make_big(ui);
                    body(ui, &trf("Connected to \"{}\", but it isn't sending its screen and didn't say which firmware it runs. If you're using a community firmware, it's fine to keep it, and nothing needs changing: it just can't show here.", &[&name]));
                    body(ui, tr("Only if you want to see the screen here, or if this FM-1 has M-VAVE's original firmware:"));
                    step1(ui);
                }
            }
            ui.add_space(24.0);
            ui.label(
                egui::RichText::new(
                    tr("Going back is easy: on M-VAVE's page, Device update › Start update puts back M-VAVE's own Official Open firmware, and Recovery & force update › Restore original V15 the firmware it came with."),
                )
                .size(20.0)
                .color(Color32::GRAY),
            );
        });
    }

    fn start_install(&mut self) {
        if !self.others.is_empty() {
            // with several FM-1s plugged in the installer could reach the wrong one: one at a time
            self.multi_install_note = Some(Instant::now());
            return;
        }
        let progress: Arc<Mutex<install::Progress>> = Arc::default();
        self.install = Some(progress.clone());
        self.link = None; // the installer has the FM-1 to itself
        self.shared.lock().unwrap().last = None;
        std::thread::spawn(move || install::install(progress));
    }

    /// A switch in the bar: dark when off; lit teal with a small green light when on (as in the wooden Big Screen).
    fn toggle(ui: &mut egui::Ui, on: bool, text: impl Into<egui::WidgetText>) -> egui::Response {
        let text: egui::WidgetText = text.into();
        let font = egui::TextStyle::Button.resolve(ui.style());
        let ink = if on { Color32::WHITE } else { ui.visuals().widgets.inactive.text_color() };
        let galley = ui.painter().layout_no_wrap(text.text().to_string(), font, ink);
        let pad = ui.spacing().button_padding;
        let dot = 9.0;    // (the light sits in the padding; its room kept when off too: a switch never changes size)
        let size = vec2(galley.size().x + pad.x * 2.0 + dot + 2.0, ui.spacing().interact_size.y.max(galley.size().y + pad.y * 2.0));
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        let p = ui.painter();
        // as on the wooden Big Screen: teal lit from above when on, dark when off
        let (top, bot, edge) = if on { ([0x2a, 0x8f, 0xb0], [0x1b, 0x65, 0x80], [0x5c, 0xc3, 0xe0]) }
            else if resp.hovered() { ([0x3a, 0x3d, 0x45], [0x2c, 0x2e, 0x34], [0x5a, 0x5d, 0x68]) } else { ([0x30, 0x33, 0x3a], [0x23, 0x25, 0x2a], [0x41, 0x44, 0x4c]) };
        p.rect_filled(rect, 10.0, Color32::from_rgb(bot[0], bot[1], bot[2]));
        p.rect_filled(Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.center().y)).shrink2(vec2(1.0, 0.0)).translate(vec2(0.0, 1.0)),
            egui::CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 }, Color32::from_rgb(top[0], top[1], top[2]));
        p.rect_stroke(rect, 10.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(edge[0], edge[1], edge[2])), egui::StrokeKind::Inside);
        if on {
            let c = egui::pos2(rect.left() + 9.0, rect.center().y);
            p.circle_filled(c, 6.0, Color32::from_rgba_unmultiplied(74, 222, 128, 60));
            p.circle_filled(c, 3.6, Color32::from_rgb(0x4a, 0xde, 0x80));
        }
        p.galley(egui::pos2(rect.left() + pad.x + dot + 1.0, rect.center().y - galley.size().y / 2.0), galley, ink);
        resp
    }

    /// A button's width for the longest of its labels, so it doesn't change size when its label does.
    fn width_for(ui: &egui::Ui, labels: &[&str]) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let pad = ui.spacing().button_padding.x * 2.0 + 2.0;
        labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE).size().x).fold(0.0, f32::max) + pad
    }

    /// A new row when the next control (w wide) won't fit: horizontal_wrapped wraps text and plain buttons, but a menu
    /// or a fixed-width button runs off the window's edge instead.
    fn fit(ui: &mut egui::Ui, w: f32) {
        let right = (ui.clip_rect().right() - 14.0).min(ui.max_rect().right());   /* (the window's edge less the bar's margin, or a card's) */
        let left = right - ui.cursor().min.x;
        if left < w && ui.cursor().min.x > ui.max_rect().left() + 1.0 {
            ui.end_row();
        }
    }

    /// A menu's width with its arrow, for fit().
    fn combo_w(ui: &egui::Ui, w: f32) -> f32 {
        w + ui.spacing().icon_width + ui.spacing().icon_spacing + ui.spacing().button_padding.x * 2.0 + 4.0
    }

    /// A click: the button pressed now and let go TAP later, on a timer of its own (not waiting for a frame).
    fn tap(&self, id: u8) {
        self.send_press(id, true);
        for l in self.targets() {
            let (out, fb) = (l.out.clone(), l.fb.clone());
            std::thread::spawn(move || {
                std::thread::sleep(knobs::TAP);
                if fb.is_active() {
                    let mut panel = fb.panel.lock().unwrap();
                    panel.press(id, false);
                    if let Some(c) = panel.console() {
                        let _ = out.lock().unwrap().send(&c);
                    }
                    if let Some(f) = panel.next() {
                        let _ = out.lock().unwrap().send(&f);
                    }
                } else {
                    let _ = out.lock().unwrap().send(&knobs::press(id, false));
                }
            });
        }
    }

    /// Presses (or lets go of) an FM-1 button or key, the way the Lights strip does.
    fn send_press(&self, id: u8, down: bool) {
        for l in self.targets() {
            l.press(id, down);
        }
    }

    fn buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // the bar's text smaller than the app's: fewer rows, more room for the big screen
        for (t, size) in [(egui::TextStyle::Button, 15.0), (egui::TextStyle::Body, 15.0)] {
            if let Some(f) = ui.style_mut().text_styles.get_mut(&t) {
                f.size = f.size.min(size);
            }
        }
        ui.spacing_mut().button_padding.x = ui.spacing().button_padding.x.min(8.0);
        let h = ui.spacing().interact_size.y;
        // Several FM-1s plugged in: a tab for each (the bar works with the one picked), and Side by side
        if !self.others.is_empty() {
            ui.horizontal_wrapped(|ui| {
            let units = self.units_in_order();
            let mut pick: Option<usize> = None;
            let mut changed_look: Option<(String, UnitLook)> = None;
            for (n, (port, selected, other)) in units.iter().enumerate() {
                let shared = match other { Some(i) => self.others[*i].shared.clone(), None => self.shared.clone() };
                let auto_name = Self::unit_name(n + 1, &shared, port);
                let look = self.look_of(port, n);
                // the tab in the FM-1's own colour (as its label and border in Side by side); the one picked: a yellow ring and ▶
                let name = format!("{}{}", if *selected { "▶ " } else { "" }, if look.name.trim().is_empty() { auto_name.clone() } else { format!("{} · {}", n + 1, look.name.trim()) });
                let tab = egui::Button::new(egui::RichText::new(&name).strong().color(look.ink())).fill(look.color32())
                    .stroke(if *selected { egui::Stroke::new(3.0_f32, Color32::from_rgb(255, 210, 31)) } else { egui::Stroke::NONE });
                Self::fit(ui, Self::width_for(ui, &[name.as_str()]) + 8.0);
                let resp = ui.add_sized([Self::width_for(ui, &[name.as_str()]) + 8.0, h], tab)
                    .on_hover_text(if *selected { tr("This FM-1: the buttons, Big Knobs, Key Lights and the keyboard work with it. Right-click: its colour, border and name") } else { tr("Click to work with this FM-1. Right-click: its colour, border and name") });
                if resp.clicked() {
                    pick = *other;
                }
                resp.context_menu(|ui| {
                    if let Some(l) = Self::look_menu(ui, &look, &auto_name) { changed_look = Some((port.clone(), l)); }
                });
            }
            if let Some((port, l)) = changed_look {
                self.unit_looks.insert(port, l);
                self.store();
            }
            if let Some(i) = pick {
                self.select(i);
            }
            if ui.add_sized([Self::width_for(ui, &[tr("Side by side")]), h], egui::SelectableLabel::new(self.side_by_side, tr("Side by side")))
                .on_hover_text(tr("Every FM-1's screen at once (click one to work with it). Off: the one picked, big"))
                .clicked() {
                self.side_by_side = !self.side_by_side;
                self.repaint_all();
                self.store();
            }
            let lock = if self.locked { tr("LOCKED: knobs move all") } else { tr("Unlocked: one FM-1") };
            let lw = Self::width_for(ui, &[tr("LOCKED: knobs move all"), tr("Unlocked: one FM-1")]);
            let b = egui::Button::new(egui::RichText::new(lock).strong().color(if self.locked { Color32::BLACK } else { Color32::WHITE }))
                .fill(if self.locked { Color32::from_rgb(255, 150, 40) } else { Color32::from_gray(55) });
            Self::fit(ui, lw);
            if ui.add_sized([lw, h], b)
                .on_hover_text(if self.locked { tr("Locked: Big Knobs and the Key Lights strip work every FM-1 at once. Click to unlock") } else { tr("Unlocked: Big Knobs and the Key Lights strip work only the FM-1 picked. Click to lock them all together") })
                .clicked() {
                self.locked = !self.locked;
                self.store();
            }
            });
            ui.add_space(4.0);
        }
        // the bar, as on the wooden Big Screen: four cards (Screen, Sound, FM-1, Language and help), each with its name in
        // gold capitals, the same height, four across (two when the window is narrow)
        {
            let v = &mut ui.visuals_mut().widgets;
            for (w, fill, edge) in [(&mut v.inactive, 0x2a, 0x41), (&mut v.hovered, 0x36, 0x5a), (&mut v.active, 0x40, 0x6a)] {
                w.weak_bg_fill = Color32::from_rgb(fill, fill + 2, fill + 7);
                w.bg_fill = w.weak_bg_fill;
                w.bg_stroke = egui::Stroke::new(1.5_f32, Color32::from_rgb(edge, edge + 3, edge + 11));
                w.corner_radius = egui::CornerRadius::same(10);
                w.fg_stroke.color = Color32::from_rgb(0xdf, 0xe2, 0xe8);
            }
        }
        let gap = 12.0;
        let room = ui.available_width();
        let cols = if room >= 4.0 * 290.0 + 3.0 * gap { 4 } else { 2 };   // (four across in a wide window, as on the wooden Big Screen)
        let cw = ((room - (cols as f32 - 1.0) * gap) / cols as f32).floor() - 1.0;
        let hid = ui.id().with("bar_card_tallest");
        let hmin: f32 = if cols == 4 { ui.data(|d| d.get_temp::<f32>(hid)).unwrap_or(0.0).min(320.0) } else { 0.0 };   // (same height only side by side)
        let mut tallest = 0.0f32;
        // a row's height: the tallest card's, measured last frame (a new row starts at the foot of the rows' room, so
        // the room is just one row tall)
        let row_id = ui.id().with("bar_card_row");
        let row_h: f32 = ui.data(|d| d.get_temp::<f32>(row_id)).unwrap_or(200.0).clamp(60.0, 400.0);
        let mut outer = 0.0f32;
        ui.allocate_ui_with_layout(vec2(room, row_h), egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true), |ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            tallest = tallest.max(bar_card(ui, tr("Screen"), cw, hmin, &mut outer, |ui| {
                let w = Self::width_for(ui, &[tr("Hide mirror"), tr("Show mirror")]);
                Self::fit(ui, w);
                if ui.add_sized([w, h], egui::Button::new(if self.mirror_on { tr("Hide mirror") } else { tr("Show mirror") })).clicked() {
                    self.mirror_on = !self.mirror_on;
                    self.store();
                }
                let w = Self::width_for(ui, &[tr("Smooth: on"), tr("Smooth: off")]);
                Self::fit(ui, w);
                if ui.add_sized([w, h], egui::SelectableLabel::new(self.smooth_on, if self.smooth_on { tr("Smooth: on") } else { tr("Smooth: off") })).clicked() {
                    self.toggle_smooth();
                }
                if Self::toggle(ui, self.glass_on, tr("Spyglass")).clicked() {
                    self.glass_on = !self.glass_on;
                    self.store();
                }
                // (its room kept while the spyglass is off)
                if ui.add_visible(self.glass_on, egui::SelectableLabel::new(self.glass_float, tr("Float"))).clicked() {
                    self.glass_float = !self.glass_float;
                    let f = self.float.lock().unwrap();
                    self.float_open = (f.size, f.at);
                    drop(f);
                    self.store();
                }
                let before = self.look;
                Self::fit(ui, Self::combo_w(ui, 120.0));
                egui::ComboBox::from_id_salt("look").selected_text(self.look.name()).width(120.0).show_ui(ui, |ui| {
                    for l in Look::ALL {
                        ui.selectable_value(&mut self.look, l, l.name());
                    }
                }).response.on_hover_text(tr("Screen colors"));
                if self.look != before {
                    self.repaint_all(); // repaint in the new look
                    self.store();
                }
                // the FM-1's own screen, dimmed (dim_sync): its name over a small slider; "Match the FM-1" on a right-click
                if self.dimmable {
                    Self::fit(ui, 140.0);
                    let r = ui.vertical(|ui| {        // two rows: its name, then the slider
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let pct = self.screen_bright as u32 * 100 / 16;
                        ui.label(egui::RichText::new(trf("FM-1 screen {}%", &[&pct])).size(13.0).color(Color32::from_gray(150)));
                        self.dim_slider(ui, 130.0)
                    }).inner;
                    let r = r.on_hover_text(trf("FM-1 screen: {}%. Dimmer for a dark stage or to rest it. Right-click: Match the FM-1", &[&(self.screen_bright as u32 * 100 / 16)]));
                    let before = self.match_fm1;
                    r.context_menu(|ui| {
                        ui.checkbox(&mut self.match_fm1, tr("Match the FM-1")).on_hover_text(tr("This window's FM-1 screen dimmed the same, so the two look alike"));
                    });
                    if self.match_fm1 != before {
                        ui.ctx().request_repaint();
                        self.store();
                    }
                }
                let w = Self::width_for(ui, &[tr("Leave full screen"), tr("Full screen")]);
                Self::fit(ui, w);
                if ui.add_sized([w, h], egui::Button::new(if self.full_screen { tr("Leave full screen") } else { tr("Full screen") })).clicked() {
                    self.full_screen = !self.full_screen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_screen));
                }
                #[cfg(feature = "debugger")]
                if ui.add_sized([Self::width_for(ui, &[tr("Debug")]), h], egui::SelectableLabel::new(self.dbg.open, tr("Debug")))
                    .on_hover_text(tr("The MIDI debugger: every message to and from the FM-1, decoded, with breakpoints (⌘⇧D)"))
                    .clicked()
                {
                    self.dbg.open = !self.dbg.open;
                    debug::set_on(self.dbg.open, ctx);
                }
            }));
            tallest = tallest.max(bar_card(ui, tr("Sound"), cw, hmin, &mut outer, |ui| {
                // One Sound menu: what you hear. FM-1 only, or tick one or several sounds (grouped by family) to play together
                let installed = mellotron::installed();
                let picked = self.picked();
                let names: Vec<String> = picked.iter().map(|id| mellotron::pretty(id)).collect();
                let shown = if picked.is_empty() && self.new_firmware_at.is_some_and(|t| t.elapsed() < Duration::from_secs(15)) {
                    tr("New firmware: Sound FM-1 only").to_string()   // (a flash turned the app's sound off: on again here)
                } else if picked.is_empty() {
                    tr("Sound: FM-1 only").to_string()
                } else if picked.len() <= 2 {
                    trf("Sound: {}", &[&names.join(" + ")])
                } else {
                    trf("Sound: {} sounds", &[&picked.len()])
                };
                let mut toggles: Vec<(String, bool)> = Vec::new();
                let mut pick_orchestra = false;   // a Studio Orchestra section clicked while the orchestra is off
                let mut only_fm1 = false;
                let (mut hear_fm1, mut sweeten_now, mut more) = (self.fm1_with_mellotron, self.sweeten, false);
                let mut new_pick = *rich::PICK.lock().unwrap();
                let pick_before = new_pick;
                // the lights: one small green light for each sound you hear (the FM-1's own too)
                let mut lights: Vec<(String, String)> = Vec::new();
                if picked.is_empty() || self.fm1_with_mellotron {
                    lights.push(("fm1".into(), "FM-1".into()));
                }
                for (id, n) in picked.iter().zip(&names) {
                    lights.push((id.clone(), n.clone()));
                }
                let sw = Self::width_for(ui, &[shown.as_str()]);
                let lights_w: f32 = lights.iter().map(|(_, n)| Self::led_w(ui, n) + ui.spacing().item_spacing.x).sum();
                Self::fit(ui, Self::combo_w(ui, sw) + ui.spacing().item_spacing.x + lights_w);   // the menu and all its lights on one row
                egui::ComboBox::from_id_salt("sound").selected_text(shown).width(sw).height(620.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
                    ui.set_min_width(260.0);
                    if ui.selectable_label(picked.is_empty(), tr("FM-1 only (no sounds from this computer)")).clicked() {
                        only_fm1 = true;
                    }
                    // each sound with the same light as in the bar: green = on. Click to turn it on or off
                    let mut check = |ui: &mut egui::Ui, id: &str| {
                        let on = picked.iter().any(|p| p == id);
                        if Self::led(ui, on, &mellotron::pretty(id)).clicked() {
                            toggles.push((id.to_string(), !on));
                        }
                    };
                    let mut shown_ids: Vec<&str> = Vec::new();
                    for (group, ids) in mellotron::GROUPS {
                        let have: Vec<&str> = ids.iter().copied().filter(|id| installed.iter().any(|i| i == id)).collect();
                        if have.is_empty() {
                            continue;
                        }
                        ui.separator();
                        ui.label(egui::RichText::new(tr(group)).strong().color(Color32::from_rgb(255, 210, 31)));
                        for id in have {
                            check(ui, id);
                            shown_ids.push(id);
                        }
                    }
                    let others: Vec<&String> = installed.iter().filter(|i| i.as_str() != rich::ID && !shown_ids.contains(&i.as_str())).collect();
                    if !others.is_empty() {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("More")).strong().color(Color32::from_rgb(255, 210, 31)));
                        for id in others {
                            check(ui, id);
                        }
                    }
                    if installed.iter().any(|i| i == rich::ID) {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("Rich (follows the FM-1's sound)")).strong().color(Color32::from_rgb(255, 210, 31)));
                        check(ui, rich::ID);
                        if picked.iter().any(|p| p == rich::ID) {
                            let auto_p = rich::program_for(&rich::FM1_SOUND.lock().unwrap());
                            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                                ui.selectable_value(&mut new_pick, None, trf("Auto · {} (follows the FM-1)", &[&rich::GM[auto_p as usize]]));
                                for (i, n) in rich::GM.iter().enumerate() {
                                    ui.selectable_value(&mut new_pick, Some(i as u8), *n);
                                }
                            });
                        }
                    }
                    if installed.iter().any(|i| i == brass::ID) {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("Studio Brass (inspired by Arturia's Abbey Road Brass)")).strong().color(Color32::from_rgb(240, 200, 60)))
                            .on_hover_text(tr("A brass section from Rich's hi-res trumpets, trombones and horns, with eight big knobs: Brightness, Timbre, Time, Movement, Chorus, Phaser, Delay, Reverb, and a master EQ. Needs Rich (Get sounds)."));
                        check(ui, brass::ID);
                        if picked.iter().any(|p| p == brass::ID) && ui.button(tr("Brass knobs")).clicked() {
                            self.brass_knobs = true;
                        }
                    }
                    if installed.iter().any(|i| i == orchestra::ID) {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("Studio Orchestra (inspired by Spitfire Audio's Abbey Road One)")).strong().color(Color32::from_rgb(230, 190, 120)))
                            .on_hover_text(tr("A film orchestra in a big scoring hall: each section layers several hi-res Rich instruments, spread like real players, the low notes doubled by the basses. Needs Rich (Get sounds)."));
                        check(ui, orchestra::ID);
                        // the sections always show: clicking one plays it (the orchestra comes on with it)
                        let on = picked.iter().any(|p| p == orchestra::ID);
                        let now = orchestra::SECTION.load(std::sync::atomic::Ordering::Relaxed);
                        for (i, sec) in orchestra::SECTIONS.iter().enumerate() {
                            if ui.selectable_label(on && now == i as u8, format!("    {}", tr(sec.name))).clicked() {
                                orchestra::SECTION.store(i as u8, std::sync::atomic::Ordering::Relaxed);
                                pick_orchestra |= !on;
                            }
                        }
                    }
                    if megafm::ENABLED && installed.iter().any(|i| i == megafm::ID) {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("MegaFM (inspired by the Twisted Electrons MEGAfm)")).strong().color(Color32::from_rgb(90, 200, 255)))
                            .on_hover_text(tr("The Sega Genesis sound: four FM operators, the console chip's 8 ways to wire them, 12 voices and its gritty 9-bit output. Built in, nothing to download."));
                        check(ui, megafm::ID);
                        if picked.iter().any(|p| p == megafm::ID) {
                            let mut k = megafm::PATCH.load(std::sync::atomic::Ordering::Relaxed);
                            for (i, pr) in megafm::PATCHES.iter().enumerate() {
                                ui.selectable_value(&mut k, i as u8, pr.name);
                            }
                            megafm::PATCH.store(k, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    if installed.iter().any(|i| i == bbd::ID) {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("BBD Resonator (inspired by the Morphor ECHON 6)")).strong().color(Color32::from_rgb(255, 210, 31)))
                            .on_hover_text(tr("Six voices, each an exciter ringing a bucket-brigade delay line: plucked strings, airy flutes, bowed and struck sounds. Built in, nothing to download."));
                        check(ui, bbd::ID);
                        if picked.iter().any(|p| p == bbd::ID) {
                            let mut k = bbd::PRESET.load(std::sync::atomic::Ordering::Relaxed);
                            for (i, pr) in bbd::PRESETS.iter().enumerate() {
                                ui.selectable_value(&mut k, i as u8, pr.name);
                            }
                            bbd::PRESET.store(k, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    if installed.iter().any(|i| i == unleash::ID) {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("Unleashed (hi-res versions of the FM-1's own sounds)")).strong().color(Color32::from_rgb(60, 220, 100)));
                        check(ui, unleash::ID);
                        if picked.iter().any(|p| p == unleash::ID) {
                            let now = rich::FM1_SOUND.lock().unwrap().clone();
                            let mine: Vec<unleash::Entry> = unleash::entries().into_iter().filter(|e| e.fm1_sound.trim().eq_ignore_ascii_case(now.trim())).collect();
                            let mut pick = unleash::PICK.lock().unwrap().clone();
                            let before = pick.clone();
                            if mine.is_empty() {
                                ui.label(trf("None yet for {}: play a note to make one, or Get sounds… for the shared library", &[&now]));
                            } else {
                                ui.selectable_value(&mut pick, None, tr("Newest for this sound"));
                                for e in &mine {
                                    ui.selectable_value(&mut pick, Some(e.dir.clone()), e.label.clone());
                                }
                            }
                            if pick != before {
                                *unleash::PICK.lock().unwrap() = pick;
                            }
                        }
                    }
                    if installed.is_empty() {
                        ui.label(tr("No sounds yet: Get sounds… below"));
                    }
                    ui.separator();
                    ui.add_enabled(!picked.is_empty(), egui::Checkbox::new(&mut hear_fm1, tr("Hear the FM-1 too")))
                        .on_hover_text(tr("On: the FM-1's own sound as well. Off: only the sounds ticked above"));
                    ui.add_enabled(!picked.is_empty(), egui::Checkbox::new(&mut sweeten_now, tr("Sweeten")))
                        .on_hover_text(tr("As a good stereo makes it: a little warmth and air, soft saturation, stereo width and a small room"));
                    ui.separator();
                    if ui.button(tr("Get sounds…")).clicked() {
                        more = true;
                        ui.close_menu();
                    }
                }).response.on_hover_text(tr("What you hear: the FM-1 alone, or one or several sounds from this computer as you play"));
                if only_fm1 {
                    self.set_mellotron(String::new());
                }
                if pick_orchestra {
                    toggles.push((orchestra::ID.to_string(), true));
                }
                for (id, on) in toggles {
                    self.toggle_sound(&id, on);
                }
                // the lights, right after the menu (click one to turn that sound off)
                for (id, n) in lights {
                    let r = Self::led(ui, true, &n);
                    if id == "fm1" {
                        r.on_hover_text(if picked.is_empty() { tr("You hear the FM-1's own sound") } else { tr("You hear the FM-1's own sound too (click: only the sounds from this computer)") })
                            .clicked().then(|| if !picked.is_empty() { hear_fm1 = false; });
                    } else if r.on_hover_text(trf("You hear {} (click to turn it off)", &[&n])).clicked() {
                        self.toggle_sound(&id, false);
                    }
                }
                // each sound from this computer: how much memory it holds (a level) and how it's made
                for u in mellotron::usage() {
                    let mb = u.bytes as f32 / 1_048_576.0;
                    Self::fit(ui, 230.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(egui::RichText::new(format!("{} {mb:.1} MB \u{00B7} {}", u.name, tr(u.short))).size(13.0).color(Color32::from_gray(170)));
                        // the level: full at 100 MB (GeneralUser GS is about 30, a sound of 35 notes 5 to 25)
                        let level = (mb / 100.0).clamp(0.02, 1.0);
                        ui.add(egui::ProgressBar::new(level).desired_width(220.0).desired_height(8.0).fill(Color32::from_rgb(201, 160, 72)));
                    }).response.on_hover_text(format!("{}: {}. {}", trf("{} MB of memory", &[&format!("{mb:.1}")]), tr(u.how), trf("{} notes sounding now", &[&u.sounding])));
                }
                if hear_fm1 != self.fm1_with_mellotron {
                    self.fm1_with_mellotron = hear_fm1;
                    self.apply_fm1_light();
                    self.store();
                }
                if sweeten_now != self.sweeten {
                    self.sweeten = sweeten_now;
                    sweeten::ON.store(self.sweeten, std::sync::atomic::Ordering::Relaxed);
                    self.store();
                }
                if new_pick != pick_before {
                    *rich::PICK.lock().unwrap() = new_pick;
                    self.store();
                }
                if more {
                    self.open_sounds(ctx);
                }
                let any_fx = self.double.is_some() || self.taj.is_some() || self.shimmer.is_some() || self.leslie.is_some() || self.tape.is_some() || self.sieve.is_some() || self.studio.is_some() || self.tube.is_some() || self.melancholy.is_some() || self.juno.is_some() || self.guitar.is_some();
                if Self::toggle(ui, self.effects_open || any_fx, if any_fx { format!("{} ●", tr("Studio Effects")) } else { tr("Studio Effects").to_string() })
                    .on_hover_text(tr("Studio Effects: Double, Shimmer, Leslie, Wright, Sieve, Abbey, Tube and Juno Chorus, in a drawer over the screen (a dot while one is on). Any firmware: they play the FM-1's sound on this computer."))
                    .clicked() {
                    self.effects_open = !self.effects_open;
                }
                if self.whistle.as_ref().is_some_and(|w| w.since.elapsed() >= dogwhistle::AUTO_OFF) {
                    self.whistle = None;   // (off by itself after 30 s: the dogs' ears and the tweeters)
                }
                let whistling = self.whistle.is_some();
                let wl = if whistling { format!("🐕 {} {}", tr("Dog Whistle: on"), dogwhistle::AUTO_OFF.as_secs().saturating_sub(self.whistle.as_ref().map_or(0, |w| w.since.elapsed().as_secs()))) } else { format!("🐕 {}", tr("Dog Whistle")) };
                if dogwhistle::ENABLED && Self::toggle(ui, whistling, wl)
                    .on_hover_text(tr("Dog Whistle: a high whistle (21 to 22.5 kHz) dogs hear and most grown-ups don't, out of this computer's sound. Click to start, again to stop; it stops by itself after 30 s. Not every speaker plays that high, and not every dog barks."))
                    .clicked() {
                    self.whistle = if whistling { None } else {
                        match dogwhistle::Whistle::start() {
                            Ok(w) => Some(w),
                            Err(e) => { eprintln!("dog whistle: {e}"); None }
                        }
                    };
                }
                if whistling {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
                if Self::toggle(ui, self.voice.is_some(), tr("Sweeten Voice"))
                    .on_hover_text(tr("Sweeten Voice: your microphone cleaned and polished, out of this computer's sound. Removes hiss and rumble, evens loud and soft, tames sharp S sounds and harsh ringing, adds warmth and air. Use headphones. Key: W"))
                    .clicked() {
                    self.toggle_sweet_voice();
                }
                if self.voice.is_some() {
                    let mut lv = voicefx::LEVEL.load(std::sync::atomic::Ordering::Relaxed) as f32;
                    let meter = (voicefx::METER.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0).min(1.0);
                    ui.add(egui::ProgressBar::new(meter).desired_width(40.0)).on_hover_text(tr("How loud your voice is coming out"));
                    ui.spacing_mut().slider_width = 70.0;
                    let r = ui.add(crate::proslider::ProSlider::new(&mut lv, 0.0..=150.0).suffix("%").max_decimals(0)).on_hover_text(tr("How loud your voice is"));
                    if r.changed() {
                        voicefx::LEVEL.store(lv.round() as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        self.store();
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(60));
                }
                // the tuning and the concert pitch of the app's own sounds (AIK Piano, Mellotron): each its name over a small slider
                {
                    use std::sync::atomic::Ordering::Relaxed;
                    Self::fit(ui, 130.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.spacing_mut().slider_width = 120.0;
                        let cur = lookout::TUNING.load(Relaxed) as usize;
                        let mut t = cur;
                        ui.label(egui::RichText::new(trf("Tuning: {}", &[&tr(lookout::SHORT[t])])).size(13.0).color(Color32::from_gray(150)));
                        ui.add(crate::proslider::ProSlider::new(&mut t, 0..=lookout::TUNINGS.len() - 1).show_value(false))
                            .on_hover_text(tr(lookout::TUNINGS[t]));
                        if t != cur {
                            lookout::TUNING.store(t as u8, Relaxed);
                            self.store();
                        }
                    }).response.on_hover_text(tr("The app's own sounds (AIK Piano, Mellotron). The FM-1 itself plays in regular tuning"));
                    Self::fit(ui, 100.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.spacing_mut().slider_width = 90.0;
                        let a4 = lookout::A4.load(Relaxed);
                        let mut ci = lookout::CONCERT.iter().position(|&c| c == a4).unwrap_or(3);
                        ui.label(egui::RichText::new(format!("A = {} Hz", lookout::CONCERT[ci])).size(13.0).color(Color32::from_gray(150)));
                        ui.add(crate::proslider::ProSlider::new(&mut ci, 0..=lookout::CONCERT.len() - 1).show_value(false));
                        if lookout::CONCERT[ci] != a4 {
                            lookout::A4.store(lookout::CONCERT[ci], Relaxed);
                            self.store();
                        }
                    }).response.on_hover_text(tr("Concert pitch: the A above middle C"));
                }
            }));
            if cols < 4 { ui.end_row(); }
            tallest = tallest.max(bar_card(ui, tr("FM-1"), cw, hmin, &mut outer, |ui| {
                if Self::toggle(ui, self.knobs_on, tr("Knobs"))
                    .on_hover_text(tr("Big Knobs: the FM-1's eight knobs, big. Drag or scroll one to turn the real one (Big Screen firmware from aikellogg.com)"))
                    .clicked() {
                    self.knobs_on = !self.knobs_on;
                    self.store();
                }
                if Self::toggle(ui, self.lights_on, tr("Lights"))
                    .on_hover_text(tr("Key Lights: the FM-1's keys and buttons, big, lit when they're lit on the FM-1 (where your fingers hide them)"))
                    .clicked() {
                    self.lights_on = !self.lights_on;
                    self.lights_auto = false; // (yours now: the Lookout leaves it alone)
                    self.store();
                }
                if self.stale() && !self.knobs_on && !self.lights_on {
                    let b = egui::Button::new(egui::RichText::new(tr("Get Knobs and Lights ›")).strong().color(Color32::BLACK)).fill(Color32::from_rgb(255, 210, 31));
                    if ui.add(b).on_hover_text(tr("This firmware has the older Big Screen (the screen only). Its new version, with Big Knobs and Key Lights, is at aikellogg.com")).clicked() {
                        open_url(MAKE_BIG_SCREEN);
                    }
                }
                if Self::toggle(ui, self.chords_open, tr("Chords"))
                    .on_hover_text(tr("Chords: the chords of any key, played on the FM-1 with one click; borrow from nearby keys, build a progression, save it as MIDI, and see how your notes fit. Key: H"))
                    .clicked() {
                    self.chords_open = !self.chords_open;
                }
                if Self::toggle(ui, self.macros_open, tr("Macros"))
                    .on_hover_text(tr("Macros: one click does a job that takes many presses on the FM-1, for the firmware on it. Key: K"))
                    .clicked() {
                    self.macros_open = !self.macros_open;
                }
                // Volume Clamping (volclamp.rs), when the firmware has it: OFF or 10..95 %, and a red light while it's on
                if let Some(cur) = self.vol_clamp() {
                    if let Some(p) = cur {
                        let w = Self::width_for(ui, &[&trf("Volume clamping on: {}%", &[&p])]) + 30.0;
                        Self::fit(ui, w);
                        Self::clamp_light(ui, p, false);
                    }
                    let mut pick = cur;
                    let vw = (ui.max_rect().width() - 40.0).clamp(110.0, 190.0);
                Self::fit(ui, Self::combo_w(ui, vw));
                    egui::ComboBox::from_id_salt("vol_clamp").selected_text(trf("Volume clamping: {}", &[&volclamp::name(cur)])).width(vw).show_ui(ui, |ui| {
                        ui.selectable_value(&mut pick, None, "OFF");
                        if cur.is_some_and(|p| !volclamp::choices().any(|c| c == p)) {
                            ui.selectable_value(&mut pick, cur, volclamp::name(cur));   // (set on the FM-1: 33 %)
                        }
                        for c in volclamp::choices() {
                            ui.selectable_value(&mut pick, Some(c), volclamp::name(Some(c)));
                        }
                    }).response.on_hover_text(tr("Volume clamping, for kids: the FM-1 is never louder than MASTER at this level. MASTER still works all the way, only quieter. Kept on the FM-1 after power-off; its PLAY button glows red while it's on"));
                    if pick != cur {
                        if let Some(l) = &self.link {
                            let _ = l.out.lock().unwrap().send(&volclamp::set(pick));
                        }
                        self.shared.lock().unwrap().vol_clamp = Some(pick);   // (its answer says it again)
                        ui.ctx().request_repaint();
                    }
                }
                birds::set_active(self.port.contains("BIRDS"));
                if self.port.contains("BIRDS") && !birds::pack_installed() {   // the real recordings + photos aren't here yet
                    if ui.button(tr("Get bird pack")).on_hover_text(tr("BIG SCREEN BIRDS OF THE WORLD: each bird's real recording (SEL on the FM-1 plays it here), its photo and names for the spyglass. About 7 MB, from Wikimedia Commons, credited in CREDITS.md")).clicked() {
                        birds::get_pack(ctx.clone());
                    }
                }
                if self.port.contains("BIRDS") {          // BIG SCREEN BIRDS OF THE WORLD: your own bird song onto the FM-1
                    if ui.button(tr("Upload bird song…")).on_hover_text(tr("Choose a recording of a bird: it's traced into whistles and sent to the FM-1, which keeps it as YOUR BIRD (OCT+ after #27). SEL on the FM-1 plays your real recording here")).clicked() {
                        if let Some(l) = &self.link {
                            birds::upload(l.out.clone());
                        }
                    }
                    let st = birds::status().lock().unwrap().clone();
                    if !st.is_empty() {
                        ui.label(st);
                    }
                }
                // A Big Screen FM-1 on another build than the one in this app: offer it.
                let other_build = self.shared.lock().unwrap().build.clone().filter(|b| *b != install::build_id());
                let showing = self.shared.lock().unwrap().last.is_some();
                let wired = self.link.as_ref().is_some_and(|l| !is_bluetooth(&l.name));
                // Only over M-VAVE's Open firmware: another firmware with the mirror (ChoralRoot + Big Screen) stays.
                let open = self.shared.lock().unwrap().identity.as_deref().is_some_and(install::is_open_firmware);
                if showing && wired && open && other_build.is_some() && self.install.is_none() {
                    if self.confirming {
                        if ui.button(tr("Install now (keep the FM-1 plugged in)")).clicked() {
                            self.confirming = false;
                            self.start_install();
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            self.confirming = false;
                        }
                    } else if ui.button(tr("Update the FM-1's Big Screen firmware…")).clicked() {
                        self.confirming = true;
                    }
                }
                let (firmware, identity) = {
                    let s = self.shared.lock().unwrap();
                    (s.firmware.clone(), s.identity.clone())
                };
                let status = match &self.link {
                    Some(_) if firmware.is_some() => format!("FM-1: {}", screen::firmware_name(firmware.as_deref().unwrap_or(""), identity.as_deref())),
                    Some(l) => format!("FM-1: {}", l.name),
                    None => tr("FM-1: not found").into(),
                };
                // the Wi-Fi light: lit while the FM-1 comes over Wi-Fi; dark while this computer is on an FM-1's network
                // but the FM-1 comes over its cable; not shown without an FM-1 network
                let on_wifi = self.link.as_ref().is_some_and(|l| l.wifi_gen.is_some());
                if on_wifi || wifi::UP.load(std::sync::atomic::Ordering::Relaxed) {
                    Self::fit(ui, Self::led_w(ui, "Wi-Fi"));
                    Self::led(ui, on_wifi, "Wi-Fi").on_hover_text(if on_wifi {
                        tr("The FM-1 is connected over Wi-Fi")
                    } else {
                        tr("On the FM-1's Wi-Fi network; the FM-1 is connected by its cable (unplug it: Wi-Fi takes over)")
                    });
                }
                // (a fixed width: "FM-1: not found" and a firmware's name take the same room)
                Self::fit(ui, 170.0);
                ui.add_sized([170.0, h], egui::Label::new(egui::RichText::new(status).color(Color32::GRAY)).truncate());
                // The sound playing, standing out: big, bold, in gold on a dark chip.
                // the sound playing, in a box of its own size (a long name is cut short, not the row reflowed); its room
                // kept while there's none
                let sound = self.shared.lock().unwrap().sound.clone();
                {
                    let sound = sound.unwrap_or_default();
                    let empty = sound.is_empty();
                    let chip = (ui.max_rect().width() - 26.0).min(212.0);
                Self::fit(ui, chip + 24.0);
                    egui::Frame::new()
                        .fill(if empty { Color32::TRANSPARENT } else { Color32::from_rgb(0x2a, 0x22, 0x0a) })
                        .stroke(if empty { egui::Stroke::NONE } else { egui::Stroke::new(1.5_f32, Color32::from_rgb(0xf2, 0xc0, 0x4c)) })
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 3))
                        .show(ui, |ui| {
                            ui.set_width(chip);
                            ui.add_visible(!empty, egui::Label::new(egui::RichText::new(format!("\u{266a} {sound}")).size(17.0).strong().color(Color32::from_rgb(0xf2, 0xc0, 0x4c))).truncate());
                        });
                }
            }));
            tallest = tallest.max(bar_card(ui, tr("Language and help"), cw, hmin, &mut outer, |ui| {
                // the app's language: first, big and gold, where it's easy to find
                let mut lang_changed = false;
                let lang_name = if i18n::choice() == "auto" { format!("{} ({})", i18n::LANGS[i18n::system_lang()].1, tr("Automatic")) } else { i18n::LANGS.iter().find(|(k, _)| *k == i18n::choice()).map_or(tr("Language").to_string(), |(_, n)| n.to_string()) };
                            egui::ComboBox::from_id_salt("language").selected_text(egui::RichText::new(format!("🌐 {lang_name}")).size(18.0).strong().color(Color32::from_rgb(255, 210, 31))).width(130.0).show_ui(ui, |ui| {
                    // the app's words (kept in this menu: no new button in the bar)
                    ui.label(egui::RichText::new(tr("Language")).strong().color(Color32::from_rgb(255, 210, 31)));
                    let choice = i18n::choice();
                    let mut pick: Option<&str> = None;
                    let auto = format!("{} ({})", tr("Automatic"), i18n::LANGS[i18n::system_lang()].1);
                    if ui.selectable_label(choice == "auto", auto).on_hover_text(tr("The computer's own language")).clicked() {
                        pick = Some("auto");
                    }
                    for (i, (key, name)) in i18n::LANGS.iter().enumerate() {
                        if i18n::have(i) {
                            if ui.selectable_label(choice == *key, *name).clicked() {
                                pick = Some(key);
                            }
                        } else if ui.selectable_label(false, format!("⬇ {name}")).on_hover_text(tr("Download this language (about 50 KB, once), then use it")).clicked() {
                            i18n::fetch(key);
                            self.sh_toast = Some((trf("Downloading {}…", &[name]), Instant::now()));
                        }
                    }
                    ui.separator();
                    if ui.selectable_label(false, tr("Other language…")).on_hover_text(tr("Ask for your language: a page opens where you can tell us which one")).clicked() {
                        open_url("https://github.com/pfkellogg/fm1-big-screen/issues/new?title=Language%20request&body=Please%20add%20this%20language%3A%20");
                    }
                    if let Some(k) = pick.filter(|k| *k != choice) {
                        i18n::set(k);
                        lang_changed = true;
                    }
                }).response.on_hover_text(tr("The app's language"));
                let fetched = i18n::FETCHED.lock().unwrap().take();
                match fetched {
                    Some((_, Ok(()))) => lang_changed = true,
                    Some((key, Err(e))) => {
                        let name = i18n::LANGS.iter().find(|(k, _)| *k == key).map_or(key, |l| l.1);
                        self.sh_toast = Some((trf("{} couldn't be downloaded ({}). Try again later.", &[&name, &e]), Instant::now()));
                    }
                    None => {}
                }
                if lang_changed {
                    ctx.request_repaint();
                    self.store();
                }
                let shown = match &self.keys {
                    Some(k) if !self.more_keys.is_empty() => trf("Keys: {} + {}", &[&k.name.split(" (").next().unwrap_or(&k.name), &self.more_keys.len()]),
                    Some(k) => trf("Keys: {}", &[&k.name]),
                    None if self.keys_choice == "-" => tr("Keys: none").into(),
                    None => tr("Keys…").into(),
                };
                let (channel, mut picked) = (self.keys_channel, false);
                let mut kb_moved = false;
                egui::ComboBox::from_id_salt("keys").selected_text(shown).width((ui.max_rect().width() - 40.0).clamp(110.0, 160.0)).height(700.0).show_ui(ui, |ui| {
                    let sources = keys::sources();
                    let open = self.keys.as_ref().map(|k| k.name.clone());
                    let mut pick = |ui: &mut egui::Ui, value: &str, text: &str| {
                        let on = match &open { Some(o) if !self.minilab_declined && controls::is_minilab(o) => o == value, _ => self.keys_choice == value };
                        if ui.selectable_label(on, text).clicked() {
                            self.keys_choice = value.to_string();
                            self.minilab_declined = !controls::is_minilab(value) && sources.iter().any(|n| controls::is_minilab(n));
                            picked = true;
                        }
                    };
                    pick(ui, "", tr("Any keyboard plugged in"));
                    for name in &sources {
                        pick(ui, name, name);
                    }
                    pick(ui, "-", tr("None"));
                    // each keyboard its own sound: the FM-1 track its notes play (SLOOP: channel 1, 2, 3 = track 1, 2, 3; 10 drums)
                    let here = keys::plugged_in();
                    let playing: Vec<String> = self.keys.iter().chain(self.more_keys.iter()).map(|k| k.name.clone()).filter(|n| here.contains(n)).collect();
                    if !playing.is_empty() {
                        ui.separator();
                        ui.label(egui::RichText::new(tr("Each keyboard's sound (the FM-1 track it plays)")).strong());
                        for port in &playing {
                            let mut map = keys::KB_CHANNEL.lock().unwrap();
                            let cur = map.get(port).copied();
                            let label = |c: Option<u8>| match c {
                                None => tr("As set above").to_string(),
                                Some(1) => tr("Track 1 (channel 1)").to_string(),
                                Some(2) => tr("Track 2 (channel 2)").to_string(),
                                Some(3) => tr("Track 3 (channel 3)").to_string(),
                                Some(10) => tr("Drums (channel 10)").to_string(),
                                Some(0) => tr("As they come").to_string(),
                                Some(c) => trf("Channel {}", &[&c]),
                            };
                            let mut pick = cur;
                            ui.horizontal(|ui| {
                                ui.label(port.split(" (").next().unwrap_or(port));
                                egui::ComboBox::from_id_salt(("kb_ch", port.as_str())).selected_text(label(cur)).width(170.0).show_ui(ui, |ui| {
                                    for c in [None, Some(1u8), Some(2), Some(3), Some(10), Some(0)] {
                                        ui.selectable_value(&mut pick, c, label(c));
                                    }
                                });
                            });
                            if pick != cur {
                                match pick { Some(c) => { map.insert(port.clone(), c); } None => { map.remove(port); } }
                                kb_moved = true;
                            }
                        }
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.all_keys, tr("Play every keyboard plugged in")).changed() {
                        picked = true;
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(tr("Send on"));
                        let ch_name = |c: u8| if c == 0 { tr("As they come").to_string() } else { trf("Channel {}", &[&c]) };
                        egui::ComboBox::from_id_salt("keys_ch").selected_text(ch_name(self.keys_channel)).width(150.0).height(400.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.keys_channel, 1, tr("Channel 1 (the FM-1's own: the usual one)"));
                            for c in 2..=16u8 {
                                ui.selectable_value(&mut self.keys_channel, c, trf("Channel {}", &[&c]));
                            }
                            ui.selectable_value(&mut self.keys_channel, 0, tr("As they come (each note on its own channel)"));
                        });
                    });
                });
                if kb_moved {
                    if let Some(o) = self.keys_out.lock().unwrap().clone() {
                        keys::silence(&o);   // (nothing left hanging on the old channel)
                    }
                    self.apply_fm1_light();
                    self.store();
                }
                if picked || self.keys_channel != channel {
                    self.keys_changed = true;
                    self.looked = None; // connect it now
                    self.store();
                }
                // only while a ShuttleXpress is plugged in: it's the Shuttle's voice
                if self.sh_was && ui.add_sized([Self::width_for(ui, &[tr("Voice")]), h], egui::SelectableLabel::new(self.sh_speak, tr("Voice")))
                    .on_hover_text(tr("Says what the Shuttle does out loud (off at first)"))
                    .clicked()
                {
                    self.toggle_voice();
                }
                if Self::toggle(ui, self.speaker.on, tr("Speak"))
                    .on_hover_text(tr("Speak the screen: the words on the FM-1's screen read out loud as they change (through VoiceOver when it's on). For blind and low-vision players. Key: V. R reads the whole screen again"))
                    .clicked() {
                    self.speaker.toggle();
                    self.store();
                }
                if Self::toggle(ui, self.tour.is_some(), if self.tour.is_some() { tr("Stop tour") } else { tr("Learn") })
                    .on_hover_text(tr("Learn this firmware: a spoken tour of the firmware on your FM-1, about three minutes. It opens each page for you (nothing is recorded, saved or cleared). Key: L"))
                    .clicked() {
                    self.toggle_tour();
                }
            }));
        });
        ui.data_mut(|d| { d.insert_temp(hid, tallest); d.insert_temp(row_id, outer); });
    }
}

/// One card of the bar, as on the wooden Big Screen: dark, a thin edge, round corners, its name in gold capitals at the
/// top, then its controls. `min_h`: the tallest card's last frame, so all four stand the same height. Gives its own
/// height without that padding.
fn bar_card(ui: &mut egui::Ui, title: &str, w: f32, min_h: f32, outer: &mut f32, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let mut natural = 0.0;
    let shown = egui::Frame::new().fill(Color32::from_rgb(0x17, 0x18, 0x1c)).stroke(egui::Stroke::new(1.5_f32, Color32::from_rgb(0x2c, 0x2e, 0x34)))
        .corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin { left: 12, right: 12, top: 10, bottom: 12 })
        .show(ui, |ui| {
            ui.set_width(w - 24.0);
            let r = ui.vertical(|ui| {
                ui.label(egui::RichText::new(title.to_uppercase()).size(12.5).strong().extra_letter_spacing(1.6).color(Color32::from_rgb(0xd9, 0xb4, 0x6a)));
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    add(ui);
                });
            });
            natural = r.response.rect.height();
            ui.set_min_height(min_h.max(natural));
        });
    *outer = outer.max(shown.response.rect.height());
    natural
}

/// The figure button, top right of the big screen, as on the wooden Big Screen: a slim figure (simple: the FM-1's
/// screen alone) or a broad one (full: the whole app), growing or slimming smoothly. True when clicked.
fn figure_button(ui: &mut egui::Ui, area: Rect, simple: bool) -> bool {
    let r = Rect::from_min_size(egui::pos2(area.right() - 56.0, area.top() + 10.0), vec2(46.0, 46.0));
    let resp = ui.interact(r, ui.id().with("figure_button"), egui::Sense::click())
        .on_hover_text(if simple { tr("Simple view: the FM-1's screen alone. Click for the full view (the whole app)") } else { tr("Full view: the whole app. Click for the simple view (the FM-1's screen alone)") });
    let t = ui.ctx().animate_bool_with_time(ui.id().with("figure_fat"), !simple, 0.35);
    let p = ui.painter();
    p.rect_filled(r, 12.0, if resp.hovered() { Color32::from_rgb(0x36, 0x38, 0x3f) } else { Color32::from_rgb(0x23, 0x25, 0x2a) });
    p.rect_stroke(r, 12.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(0xd9, 0xb4, 0x6a)), egui::StrokeKind::Inside);
    let ink = Color32::from_rgb(0xf5, 0xd7, 0x6e);
    let c = r.center();
    p.circle_filled(c - vec2(0.0, 11.0), 5.0 + 1.5 * t, ink);                       // the head
    let bw = 6.0 + 14.0 * t;                                                         // the body: slim to broad
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 7.0), vec2(bw, 18.0)), egui::CornerRadius::same((bw / 2.0).min(9.0) as u8), ink);
    resp.clicked()
}

/// The bug button, under the figure button: the debugger in place of the Big Screen. True when clicked.
/// The card flip between the Big Screen and the debugger, like a flash card with two sides: the window turns
/// round its middle, the side you leave goes edge-on, and the other side turns out from the edge. Both sides are
/// pictures of the window (egui's screenshot): the one left is taken as the flip starts; the one turned to is the
/// last picture of it, or the first time, taken while the card is edge-on.
enum Flip {
    /// The picture of the side we leave is asked for; then the page changes to `to` (true: the debugger).
    Leaving { to: bool },
    /// Turning: `front` goes edge-on in the first half; `back` turns out in the second (None: not taken yet).
    Turning { t0: Instant, to: bool, front: egui::TextureHandle, back: Option<egui::TextureHandle>, asked: bool },
}

const FLIP_S: f32 = 0.5;

impl App {
    /// The bug button or Back (or Esc): turn the card over to the debugger (true) or the Big Screen.
    fn start_flip(&mut self, ctx: &egui::Context, to: bool) {
        if self.flip.is_some() || self.dbg_here == to { return; }
        self.flip = Some(Flip::Leaving { to });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        ctx.request_repaint();
    }

    /// The bug (the debugger) or the icon under it (the slot editor): both live on the card's other side.
    fn open_side(&mut self, ctx: &egui::Context, edit: bool) {
        if self.flip.is_some() { return; }
        if edit != (self.slots.page == slots::Page::Edit) {
            self.slots.page = if edit { slots::Page::Edit } else { slots::Page::Messages };
            self.page_img[1] = None;      // (the picture kept is the other page's)
        }
        self.start_flip(ctx, true);
    }

    fn switch_page(&mut self, ctx: &egui::Context, to: bool) {
        self.dbg_here = to;
        debug::set_on(if to { true } else { self.dbg.open }, ctx);
    }

    /// The window's pictures, as they come.
    fn flip_pictures(&mut self, ctx: &egui::Context) {
        let shots: Vec<_> = ctx.input(|i| i.raw.events.iter().filter_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        }).collect());
        for img in shots {
            match self.flip.take() {
                Some(Flip::Leaving { to }) => {
                    let front = ctx.load_texture("flip_front", (*img).clone(), egui::TextureOptions::LINEAR);
                    self.page_img[!to as usize] = Some(front.clone());
                    let back = self.page_img[to as usize].clone();
                    self.switch_page(ctx, to);
                    self.flip = Some(Flip::Turning { t0: Instant::now(), to, front, back, asked: false });
                }
                Some(Flip::Turning { to, front, back: None, asked: true, .. }) => {
                    let back = ctx.load_texture("flip_back", (*img).clone(), egui::TextureOptions::LINEAR);
                    self.page_img[to as usize] = Some(back.clone());
                    // on from edge-on
                    let t0 = Instant::now() - Duration::from_secs_f32(FLIP_S / 2.0);
                    self.flip = Some(Flip::Turning { t0, to, front, back: Some(back), asked: true });
                }
                other => self.flip = other,
            }
        }
        if self.flip.is_some() { ctx.request_repaint(); }
    }

    /// The turning card, over everything (call last in each page).
    fn draw_flip(&mut self, ctx: &egui::Context) {
        let Some(Flip::Turning { t0, to, front, back, asked }) = &mut self.flip else {
            if matches!(self.flip, Some(Flip::Leaving { .. })) { ctx.request_repaint(); }
            return;
        };
        let t = t0.elapsed().as_secs_f32() / FLIP_S;
        if t >= 1.0 {
            self.flip = None;
            return;
        }
        ctx.request_repaint();
        if t >= 0.5 && back.is_none() {
            // the side turned to has no picture yet (the first time): the page itself, this once, for its picture
            if !*asked {
                *asked = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            return;
        }
        let w = ctx.screen_rect();
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("card_flip")));
        p.rect_filled(w, 0.0, Color32::BLACK);
        let e = t.min(1.0) * t.min(1.0) * (3.0 - 2.0 * t.min(1.0));       // eased
        let ang = std::f32::consts::PI * e;                                 // 0 .. π: the card's turn
        let (tex, a) = if ang < std::f32::consts::FRAC_PI_2 { (front.id(), ang) } else {
            match back { Some(b) => (b.id(), std::f32::consts::PI - ang), None => return }
        };
        // to the debugger the card turns one way, back the other
        let sign = if *to == (ang < std::f32::consts::FRAC_PI_2) { 1.0 } else { -1.0 };
        let half = w.width() / 2.0 * a.cos();
        let grow = w.height() * 0.12 * a.sin();                            // the near edge looks taller, the far one shorter
        let shade = (255.0 * (1.0 - 0.55 * a.sin())) as u8;
        let tint = Color32::from_rgb(shade, shade, shade);
        let mut m = egui::Mesh::with_texture(tex);
        let n = 24;
        for k in 0..=n {
            let u = k as f32 / n as f32;                                    // across the picture
            let x = w.center().x + (u * 2.0 - 1.0) * half;
            let d = (u * 2.0 - 1.0) * sign * grow / 2.0;                    // + : nearer
            m.colored_vertex(egui::pos2(x, w.top() - d), tint);
            m.colored_vertex(egui::pos2(x, w.bottom() + d), tint);
            if let Some(v) = m.vertices.len().checked_sub(2) { m.vertices[v].uv = egui::pos2(u, 0.0); m.vertices[v + 1].uv = egui::pos2(u, 1.0); }
            if k > 0 {
                let i = (2 * k) as u32;
                m.add_triangle(i - 2, i - 1, i);
                m.add_triangle(i - 1, i + 1, i);
            }
        }
        p.add(m);
    }
}

/// The debugger's way back: a button just like the bug button and in its exact place, so the same click goes back.
fn back_button(ctx: &egui::Context, r: Rect) -> bool {
    let id = egui::Id::new("dbg_back_button");
    let resp = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let (rr, resp) = ui.allocate_exact_size(r.size(), egui::Sense::click());
        let p = ui.painter();
        p.rect_filled(rr, 12.0, if resp.hovered() { Color32::from_rgb(0x36, 0x38, 0x3f) } else { Color32::from_rgb(0x23, 0x25, 0x2a) });
        p.rect_stroke(rr, 12.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(0xd9, 0xb4, 0x6a)), egui::StrokeKind::Inside);
        p.text(rr.center() - vec2(0.0, 5.0), Align2::CENTER_CENTER, "◀", FontId::proportional(20.0), Color32::from_rgb(0xf5, 0xd7, 0x6e));
        p.text(rr.center() + vec2(0.0, 13.0), Align2::CENTER_CENTER, tr("Back"), FontId::proportional(10.0), Color32::from_rgb(0xf5, 0xd7, 0x6e));
        resp.on_hover_text(tr("Back to the Big Screen (Esc too)"))
    }).inner;
    resp.clicked()
}


fn bug_button(ui: &mut egui::Ui, area: Rect) -> bool {
    let r = Rect::from_min_size(egui::pos2(area.right() - 56.0, area.top() + 64.0), vec2(46.0, 46.0));
    let resp = ui.interact(r, ui.id().with("bug_button"), egui::Sense::click())
        .on_hover_text(tr("The debugger: every message to and from the FM-1, decoded, macros traced step by step. Back with Esc"));
    let p = ui.painter();
    p.rect_filled(r, 12.0, if resp.hovered() { Color32::from_rgb(0x36, 0x38, 0x3f) } else { Color32::from_rgb(0x23, 0x25, 0x2a) });
    p.rect_stroke(r, 12.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(0xd9, 0xb4, 0x6a)), egui::StrokeKind::Inside);
    let ink = Color32::from_rgb(0xf5, 0xd7, 0x6e);
    let leg = egui::Stroke::new(2.0_f32, ink);
    let c = r.center() + vec2(0.0, 3.0);
    for dy in [-5.0, 1.0, 7.0] {                                                     // six legs
        p.line_segment([c + vec2(-6.0, dy), c + vec2(-13.0, dy - 3.0)], leg);
        p.line_segment([c + vec2(6.0, dy), c + vec2(13.0, dy - 3.0)], leg);
    }
    p.line_segment([c + vec2(-3.0, -12.0), c + vec2(-7.0, -18.0)], leg);            // antennae
    p.line_segment([c + vec2(3.0, -12.0), c + vec2(7.0, -18.0)], leg);
    p.circle_filled(c + vec2(0.0, -10.0), 4.5, ink);                                 // the head
    p.add(egui::Shape::ellipse_filled(c + vec2(0.0, 1.5), vec2(7.0, 10.0), ink));    // the body
    p.line_segment([c + vec2(0.0, -7.0), c + vec2(0.0, 11.0)], egui::Stroke::new(1.5_f32, Color32::from_rgb(0x23, 0x25, 0x2a)));
    resp.clicked()
}

/// Under the bug: the slot editor. A recording's wave standing in a slot.
fn slot_button(ui: &mut egui::Ui, r: Rect) -> bool {
    let resp = ui.interact(r, ui.id().with("slot_button"), egui::Sense::click())
        .on_hover_text(tr("The slot editor: change a sound in the FM-1, hear it live, save it where it lives. Back with Esc"));
    let p = ui.painter();
    p.rect_filled(r, 12.0, if resp.hovered() { Color32::from_rgb(0x36, 0x38, 0x3f) } else { Color32::from_rgb(0x23, 0x25, 0x2a) });
    p.rect_stroke(r, 12.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(0xd9, 0xb4, 0x6a)), egui::StrokeKind::Inside);
    let ink = Color32::from_rgb(0xf5, 0xd7, 0x6e);
    let c = r.center() - vec2(0.0, 6.0);
    for (i, h) in [5.0, 11.0, 18.0, 13.0, 20.0, 9.0, 5.0].into_iter().enumerate() {                    // the wave
        p.rect_filled(Rect::from_center_size(c + vec2((i as f32 - 3.0) * 4.6, 0.0), vec2(2.6, h)), 1.3, ink);
    }
    p.text(r.center() + vec2(0.0, 13.0), Align2::CENTER_CENTER, tr("Slots"), FontId::proportional(11.0), ink);
    resp.clicked()
}

/// The wooden Big Screen's dark background, behind the knobs, the keys and the bar.
const LID_BG: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0f);

/// Every FM-1 plugged in, by port name: over USB (one that names itself, Open firmware, before the original's "USB
/// Composite"); over Bluetooth only an FM-1 that isn't also on USB (it would be the same one, slower).
fn fm1_ports(scanner: Option<&MidiOutput>) -> Vec<String> {
    let Some(o) = scanner else { return Vec::new() };
    let mut names: Vec<String> = o.ports().iter().filter_map(|p| o.port_name(p).ok())
        .filter(|n| is_fm1(n) && !usbname::unplugged(n)).collect();   // (macOS can go on listing one whose cable is out)
    if wifi::direct_up() {
        names.push(wifi::PORT_NAME.to_string()); // (Windows: the FM-1 over Wi-Fi with no port, wifi.rs)
    }
    let keys = smk_or_fm1(&mut names, SMK_KEYS_CHOSEN.load(std::sync::atomic::Ordering::Relaxed));
    SMK_IS_KEYS.store(keys, std::sync::atomic::Ordering::Relaxed);
    let mut usb: Vec<String> = names.iter().filter(|n| !is_bluetooth(n)).cloned().collect();
    usb.sort_by_key(|n| (n.to_lowercase().contains("usb composite"), n.clone()));
    if usb.is_empty() {
        let mut bt: Vec<String> = names.into_iter().filter(|n| is_bluetooth(n)).collect();
        bt.sort();
        return bt;
    }
    usb
}

/// Side by side: an FM-1's screen in its cell `r` (under its name), and its own spyglass when `glass`: the screen moves
/// to the top (or the left) of the cell so all the spare room is in one place for the spyglass, never over the screen;
/// centred as before when there's no spyglass or no room for one.
fn side_layout(r: Rect, glass: bool) -> (Rect, Option<(Pos2, f32)>) {
    let room = Rect::from_min_max(r.min + vec2(0.0, 34.0), r.max);
    let centred = fit(room);
    if !glass {
        return (centred, None);
    }
    let s = centred.width();
    let moved = if room.height() - s >= room.width() - s {
        Rect::from_min_size(Pos2::new(centred.left(), room.top()), vec2(s, s))
    } else {
        Rect::from_min_size(Pos2::new(room.left(), centred.top()), vec2(s, s))
    };
    match glass_room(r, moved) {
        Some(g) => (moved, Some(g)),
        None => (centred, None),
    }
}

/// Side by side: where an FM-1's own spyglass goes in its cell `r`, beside or under its `screen` (never over it):
/// the bigger of the two empty rooms, its centre and size; None when neither has room for a readable one.
fn glass_room(r: Rect, screen: Rect) -> Option<(Pos2, f32)> {
    const MIN: f32 = 120.0;
    let below = (r.bottom() - screen.bottom() - 8.0).min(screen.width() * 0.75).min(360.0);
    let beside = (r.right() - screen.right() - 8.0).min(screen.height() * 0.75).min(360.0);
    if below >= beside && below >= MIN {
        Some((Pos2::new(screen.center().x, screen.bottom() + 8.0 + below / 2.0), below))
    } else if beside >= MIN {
        Some((Pos2::new(screen.right() + 8.0 + beside / 2.0, screen.center().y), beside))
    } else {
        None
    }
}

/// Opens the FM-1 on port `name`, both ways; its screen messages go into `shared`.
fn open(name: &str, shared: Arc<Mutex<Shared>>, played: Arc<Mutex<keys::Played>>, ctx: egui::Context, picked: bool) -> Option<Link> {
    // Windows' FM-1 over Wi-Fi has no MIDI ports: the Wi-Fi straight (wifi.rs), below
    let midi = if name == wifi::PORT_NAME && wifi::direct_up() {
        None
    } else {
        let mut input = MidiInput::new(APP_NAME).ok()?;
        input.ignore(Ignore::None); // SysEx is the whole point
        let output = MidiOutput::new(APP_NAME).ok()?;
        let in_port = input.ports().into_iter().find(|p| input.port_name(p).is_ok_and(|n| n == name))?;
        let out_port = output.ports().into_iter().find(|p| output.port_name(p).is_ok_and(|n| n == name))?;
        Some((input, in_port, output.connect(&out_port, "FM-1 Big Screen out").ok()?))
    };
    let name = name.to_string();
    let fb: Arc<fm1base::State> = Arc::default();       // a new link: which mirror it speaks, found again
    let fb_in = fb.clone();
    let mut parser = keys::Parser::default();
    let mut own_parser = keys::Parser::default();
    let own: Arc<Mutex<keys::Played>> = Arc::default();     // this FM-1's notes alone
    let own_in = own.clone();
    let picked = Arc::new(std::sync::atomic::AtomicBool::new(picked));
    let picked_in = picked.clone();
    {
        let mut s = shared.lock().unwrap();
        s.lights = None; // and its lights: the last firmware's are not this one's
        s.knob_labels = Default::default();
        s.screen_since = None;
        s.fs_bright = None;
        s.fs_bright_asked = (0, None);
        s.vol_clamp = None;
        s.vol_clamp_asked = (0, None);
    }
    let base: Arc<std::sync::atomic::AtomicBool> = Arc::default();
    let base_in = base.clone();
    let v2_answers: Arc<std::sync::atomic::AtomicU32> = Arc::default();
    let v2_in = v2_answers.clone();
    let caps: Arc<std::sync::atomic::AtomicU8> = Arc::default();
    let (caps_in, caps_h) = (caps.clone(), caps.clone());
    let port_in = name.clone();
    let handle = move |_: u64, raw: &[u8], _: &mut ()| {
        // The debugger first: a breakpoint stops this thread here, before the app has acted on the message.
        let kept: Vec<u8>;
        let buffer: &[u8] = if debug::is_on() {
            let mut keep = Vec::with_capacity(raw.len());
            let (mut i, mut skipped) = (0, false);
            while i < raw.len() {
                // one message: a SysEx to its F7, else a status byte and its data
                let end = if raw[i] == 0xF0 {
                    raw[i..].iter().position(|&b| b == 0xF7).map_or(raw.len(), |p| i + p + 1)
                } else {
                    let mut e = i + 1;
                    while e < raw.len() && raw[e] < 0x80 { e += 1; }
                    e
                };
                let m = &raw[i..end];
                if debug::check(&port_in, debug::Dir::In, m, "MIDI in", true) { keep.extend_from_slice(m) } else { skipped = true }
                i = end;
            }
            if skipped { kept = keep; &kept } else { raw }
        } else {
            raw
        };
        // Notes from the FM-1's own keys (KEY OUT on), for the spyglass, and for the Mellotron when it's on.
        mellotron::feed(buffer);
        sampler::feed(buffer); // and the Sampler's pads, while it's open
        // its own (its spyglass in Side by side); the app's too while it's the FM-1 picked
        let before = own_in.lock().unwrap().note_ons;
        own_parser.feed(buffer, &mut own_in.lock().unwrap());
        keys::hand(keys::FM1_KEYS, buffer);
        if own_in.lock().unwrap().note_ons != before {
            ctx.request_repaint();
        }
        if picked_in.load(std::sync::atomic::Ordering::Relaxed) {
            parser.feed(buffer, &mut played.lock().unwrap());
        }
        let mut s = shared.lock().unwrap();
        // macOS can deliver several SysEx messages in one buffer: take them one by one.
        for m in screen::messages(buffer) {
        slots::heard(m);
        slotfx::heard(m);
        slots::answered(m);
        duskslots::heard(m);
        // the protocol analyzer (debugger on): a picture's checksum before and after, to count those that change nothing
        let pic_sum = (debug::is_on() && debug::classify(debug::Dir::In, m).picture()).then(|| debug::sum(&s.screen.pixels));
        match install::parse(m) {
            Some((17, id)) if id.len() == 27 => {
                s.identity = Some(String::from_utf8_lossy(&id).trim_end_matches('\0').to_string());
                ctx.request_repaint();
            }
            Some((49, cap)) if cap.len() == 47 && &cap[..4] == b"FMC1" => {
                s.build = Some(cap[14..46].iter().map(|b| format!("{b:02x}")).collect());
                ctx.request_repaint();
            }
            _ => {}
        }
        if let Some(info) = screen::firmware_info(m) {
            s.firmware = Some(info);
            ctx.request_repaint();
        }
        if m.len() == 7 && m[..5] == [0xF0, 0x7D, b'F', b'S', 0x0B] && m[6] == 0xF7 && (4..=16).contains(&m[5]) {
            s.fs_bright = Some(m[5]);     // our build dims the FM-1's screen (fm1bs_panel.c FM1BS_DIM)
            ctx.request_repaint();
        }
        if let Some(v) = volclamp::answer(m) {
            s.vol_clamp = Some(v);        // Volume Clamping: the answer, or a change (also from the FM-1's buttons)
            ctx.request_repaint();
        }
        if let Some(l) = knobs::lights(m) {
            keys::octave_lights(l.btns);   // OCT pressed on the FM-1 itself: keyboards follow
            if l.btns & (1 << 12) != 0 {
                s.play_lit = Some(Instant::now());
            }
            if s.lights != Some(l) {
                s.lights = Some(l);
                ctx.request_repaint();
            }
        }
        if let Some((k, name, v)) = knobs::knob_label(m) {   // the v2 panel: what a knob does now
            if s.knob_labels[k].as_ref() != Some(&(name.clone(), v.clone())) {
                s.knob_labels[k] = Some((name, v));
                ctx.request_repaint();
            }
        }
        if let Some((k, n)) = knobs::real_turn(m) {           // the v2 panel: a real knob turned by hand
            s.real_turns[k] += n;
            ctx.request_repaint();
        }
        if let Some(v) = knobs::real_master(m) {               // the v2 panel: the real MASTER
            s.real_master = Some(v);
            ctx.request_repaint();
        }
        if let Some(b) = birds::shown_msg(m) {     // BIG SCREEN BIRDS OF THE WORLD: the bird on show, for the spyglass
            birds::set_shown(b);
            ctx.request_repaint();
        }
        if let Some(n) = birds::real(m) {          // BIG SCREEN BIRDS OF THE WORLD: SEL's REAL
            birds::play_real(n);
        }
        if let Some(st) = birds::reply(m) {
            *birds::status().lock().unwrap() = match st {
                0 => tr("Saved on the FM-1: YOUR BIRD (OCT+ after #27)").into(),
                1 => tr("It didn't arrive whole: upload it again").into(),
                _ => tr("The FM-1 couldn't save it").into(),
            };
            ctx.request_repaint();
        }
        if let Some(name) = screen::sound(m) {
            if s.sound.as_deref() != Some(name.as_str()) {
                *rich::FM1_SOUND.lock().unwrap() = name.clone();   // Rich "Auto" follows it
                s.sound = (!name.is_empty()).then_some(name);
                ctx.request_repaint();
            }
        }
        // Big Screen version 2: its answer, rectangles into the next frame, and the frame shown whole.
        match s.v2.apply(m) {
            bigscreen2::Got::Info => {
                v2_in.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                caps_in.store(s.v2.caps, std::sync::atomic::Ordering::Relaxed);
            }
            bigscreen2::Got::Painted => ctx.request_repaint_after(bigscreen2::SHOW_AFTER),
            bigscreen2::Got::Frame => {
                let s = &mut *s;
                s.v2.show(&mut s.screen.pixels);
                s.screen_since.get_or_insert_with(Instant::now);
                s.last = Some(Instant::now());
                s.changed = true;
                ctx.request_repaint();
            }
            bigscreen2::Got::Nothing => {}
        }
        if s.screen.apply(m) {
            // SHRUB sends no Key Lights: light the button of the page on its screen (shrubpages.rs), read
            // from the header each time a header row comes in
            let y = m[5] as usize | (m[6] as usize) << 7;
            let due = y <= 19 || s.shrub_looked.is_none_or(|t| t.elapsed() >= Duration::from_millis(500));
            if due && std::env::var("FM1_SHRUB_LOG").is_ok() {
                eprintln!("shrub: identity {:?} button {:?}", s.identity, shrubpages::button(&s.screen.pixels));
            }
            if due && !s.shrub_seen && s.firmware.is_none() && (shrubpages::button(&s.screen.pixels).is_some() || shrubslots::known(&s.screen.pixels)
                // (its four big knobs: its home page's header, SYNTH and the like, isn't always one it knows; until SHRUB
                // is known the keys on the screen went out as remote presses, which SHRUB doesn't take)
                || knobs::drawn_knobs(&s.screen.pixels) == [true; 4]) {
                s.shrub_seen = true;
            }
            if due && (s.shrub_seen || s.identity.as_deref().is_some_and(|id| OWN_BIG_SCREEN.iter().any(|o| id.starts_with(o)))) {
                s.shrub_looked = Some(Instant::now());
                let btns = shrubpages::button(&s.screen.pixels).map_or(0u16, |id| 1 << id);
                let l = knobs::Lights { btns, ..s.lights.unwrap_or_default() };
                if s.lights != Some(l) {
                    s.lights = Some(l);
                }
            }
            s.screen_since.get_or_insert_with(Instant::now);
            s.last = Some(Instant::now());
            s.changed = true;
            ctx.request_repaint();
        }
        // Charles Vestal's mirror (fm1-base firmware): its answer, and its rectangles and fills.
        match fm1base::apply(&mut s.screen, m, &fb_in) {
            fm1base::Got::Hello => {
                base_in.store(true, std::sync::atomic::Ordering::Relaxed);
                fb_in.active.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            fm1base::Got::Lights(l) => {
                if l.btns & (1 << 12) != 0 {
                    s.play_lit = Some(Instant::now());
                }
                if s.lights != Some(l) {
                    s.lights = Some(l);
                    ctx.request_repaint();
                }
            }
            fm1base::Got::Answered => fb_in.panel.lock().unwrap().answered(),
            fm1base::Got::Painted => {
                s.last = Some(Instant::now());
                s.changed = true;
                ctx.request_repaint();
            }
            fm1base::Got::Nothing => {}
        }
        if let Some(h) = pic_sum {
            debug::picture_done(m, debug::sum(&s.screen.pixels) != h);
        }
        }
    };
    let (input, output) = match midi {
        Some((input, in_port, output)) => (wifi::In::Midi(input.connect(&in_port, "FM-1 Big Screen in", handle, ()).ok()?), wifi::Out::Midi(output)),
        None => {
            let mut handle = handle;
            let (output, input) = wifi::direct(move |m| handle(0, m, &mut ()))?;
            (input, output)
        }
    };
    let output = Arc::new(Mutex::new(output));
    let stop: Arc<std::sync::atomic::AtomicBool> = Arc::default();
    let lost: Arc<std::sync::atomic::AtomicBool> = Arc::default();
    let (st, lo, out) = (stop.clone(), lost.clone(), output.clone());
    let fb_h = fb.clone();
    let port_h = name.clone();
    std::thread::spawn(move || hellos(port_h, out, st, lo, base, v2_answers, fb_h, caps_h));
    let wifi_gen = (name == wifi::PORT_NAME).then(|| wifi::GEN.load(std::sync::atomic::Ordering::Relaxed));
    Some(Link { name, _input: input, out: output, opened: Instant::now(), stop, lost, fb, played: own, picked, caps, wifi_gen })
}

impl App {
    /// Every FM-1's screen at once, in a row (or a grid when there are many), the one picked framed in yellow. Click one
    /// to work with it. With the spyglass on (not floating), each FM-1 has its own, in the empty room beside or under
    /// its screen (never over it): its own notes and sound; the one picked's also shows the Keystation and its waveform
    /// (while the spyglass floats, the picked FM-1's is the floating one).
    fn side_by_side_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, area: Rect) {
        let units = self.units_in_order();
        let n = units.len().max(1);
        // as many columns as make each screen biggest
        let (mut cols, mut best) = (1, 0.0f32);
        for c in 1..=n {
            let rows = n.div_ceil(c);
            let side = (area.width() / c as f32).min((area.height() - 34.0 * rows as f32) / rows as f32);
            if side > best {
                (cols, best) = (c, side);
            }
        }
        let rows = n.div_ceil(cols);
        let cell = vec2(area.width() / cols as f32, area.height() / rows as f32);
        let mut pick: Option<usize> = None;
        let mut changed_look: Option<(String, UnitLook)> = None;
        for (k, (port, selected, other)) in units.iter().enumerate() {
            let at = area.min + vec2((k % cols) as f32 * cell.x, (k / cols) as f32 * cell.y);
            let r = Rect::from_min_size(at, cell).shrink(6.0);
            let (shared, tex) = match other {
                Some(i) => (self.others[*i].shared.clone(), self.others[*i].texture.clone()),
                None => (self.shared.clone(), self.texture.clone()),
            };
            let auto_name = Self::unit_name(k + 1, &shared, port);
            let look = self.look_of(port, k);
            let name = if look.name.trim().is_empty() { auto_name.clone() } else { format!("{} · {}", k + 1, look.name.trim()) };
            let own_glass = self.glass_on && !(*selected && self.glass_float);
            let (screen, _) = side_layout(r, own_glass);
            let label = Rect::from_min_size(Pos2::new(screen.left(), screen.top() - 34.0), vec2(screen.width(), 30.0));   // right above it
            let p = ui.painter();
            // the label: a tag in the FM-1's colour, as wide as its name, over the screen's middle
            let font = FontId::proportional(22.0);
            let w = (p.layout_no_wrap(name.clone(), font.clone(), Color32::WHITE).size().x + 28.0).min(label.width());
            let tag = Rect::from_center_size(label.center(), vec2(w, label.height()));
            p.rect_filled(tag, 8.0, look.color32());
            if *selected {
                p.rect_stroke(tag.expand(2.0), 9.0, egui::Stroke::new(3.0_f32, Color32::from_rgb(255, 210, 31)), egui::StrokeKind::Outside);
            }
            p.text(tag.center(), Align2::CENTER_CENTER, &name, font, look.ink());
            match &tex {
                Some(t) if self.mirror_on => {
                    p.image(t.id(), screen, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), self.dim_tint);
                }
                _ => {
                    p.text(screen.center(), Align2::CENTER_CENTER, "…", FontId::proportional(40.0), Color32::WHITE);
                }
            }
            // its border in its colour; the one picked also has the yellow ring outside it
            let bw = BORDER_PX[look.border.min(3) as usize];
            if bw > 0.0 {
                p.rect_stroke(screen.expand(1.0), 4.0, egui::Stroke::new(bw, look.color32()), egui::StrokeKind::Outside);
            }
            if *selected {
                p.rect_stroke(screen.expand(1.0 + bw + 3.0), 6.0, egui::Stroke::new(4.0_f32, Color32::from_rgb(255, 210, 31)), egui::StrokeKind::Outside);
            }
            let resp = ui.interact(screen.union(label), ui.id().with(("unit", k)), egui::Sense::click());
            resp.context_menu(|ui| {
                if let Some(l) = Self::look_menu(ui, &look, &auto_name) { changed_look = Some((port.clone(), l)); }
            });
            if !*selected {
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.on_hover_text(tr("Click to work with this FM-1. Right-click: its colour, border and name")).clicked() {
                    pick = *other;
                }
            }
        }
        if let Some((port, l)) = changed_look {
            self.unit_looks.insert(port, l);
            self.store();
        }
        if let Some(i) = pick {
            self.select(i);
        }
        // (floating: the picked FM-1's is the floating one, so only the others get one here)
        if self.glass_on {
            for (k, (_, selected, other)) in units.iter().enumerate() {
                if *selected && self.glass_float {
                    continue;
                }
                let at = area.min + vec2((k % cols) as f32 * cell.x, (k / cols) as f32 * cell.y);
                let r = Rect::from_min_size(at, cell).shrink(6.0);
                let Some((c, d)) = side_layout(r, true).1 else { continue };
                if *selected {
                    let (hearing, wave, wave2) = hear(&self.sound_in, &self.glass);
                    if self.glass.tick(&self.played.lock().unwrap()) || self.glass.busy() || wave.is_some() {
                        ctx.request_repaint_after(Duration::from_millis(50));
                    }
                    let sound = self.glass_sound(&self.shared);
                    if !birds::draw_glass(ctx, ui.painter(), c, d) {
                        self.glass.draw(ui.painter(), c, d, sound.as_deref(), hearing, wave.as_deref(), wave2.as_deref());
                    }
                } else if let Some(i) = other {
                    let u = &mut self.others[*i];
                    let Some(link) = &u.link else { continue };
                    if u.glass.tick(&link.played.lock().unwrap()) || u.glass.busy() {
                        ctx.request_repaint_after(Duration::from_millis(50));
                    }
                    let sound = u.shared.lock().unwrap().sound.clone().map(|s| format!("FM-1 \u{00B7} {s}"));
                    u.glass.draw(ui.painter(), c, d, sound.as_deref(), false, None, None);
                }
            }
        }
    }

    /// The spyglass's top line: the Mellotron's or a tuning's when on, else the FM-1's sound; "+ Double" when on.
    fn glass_sound(&self, shared: &Mutex<Shared>) -> Option<String> {
        lookout::header(mellotron::label().or_else(lookout::label).or_else(|| shared.lock().unwrap().sound.clone().map(|s| format!("FM-1 \u{00B7} {s}"))).map(|s| if double::is_on() { format!("{s} + Double") } else { s }).map(|s| if shimmer::is_on() { format!("{s} + Shimmer") } else { s }).map(|s| if taj::is_on() { format!("{s} + Taj Mahal") } else { s }).map(|s| if leslie::is_on() { format!("{s} + Leslie") } else { s }).map(|s| if melancholy::is_on() { format!("{s} + Melancholy") } else { s }).map(|s| if juno::is_on() { format!("{s} + {}", juno::label()) } else { s }).map(|s| if studio::is_on() { format!("{s} + Abbey") } else { s }).map(|s| if tapeecho::is_on() { format!("{s} + Wright") } else { s }).map(|s| if sieve::is_on() { format!("{s} + Sieve") } else { s }).map(|s| match guitar::label() { Some(g) => format!("{s} + {g}"), None => s }))
    }

    /// The real FM-1's controls beside its screen: left MASTER SELECT / PRESETS ALGORITHM, then OCT- OCT+; right KNOB 1 2 /
    /// KNOB 3 4, then the twelve buttons in two rows (lit as the FM-1's). Returns the room left under them on each side.
    fn fm1_side_controls(&mut self, ui: &mut egui::Ui, left: Rect, right: Rect) -> (Rect, Rect) {
        // breathing room (the user's ask): away from the screen and the window's edges
        let (left, right) = (left.shrink2(vec2(18.0, 0.0)), right.shrink2(vec2(18.0, 0.0)));
        let links: Vec<&Link> = { let mut v: Vec<&Link> = self.link.iter().collect(); if self.locked { v.extend(self.others.iter().filter_map(|u| u.link.as_ref())); } v };
        let mut turned: Vec<Vec<u8>> = vec![];
        let send = &mut |m: &[u8]| turned.push(m.to_vec());
        // left: two knobs a row, a label under each
        let lw = left.width().min(320.0);
        let cell = (lw / 2.0).min(130.0);
        let r = (cell * 0.26).clamp(16.0, 34.0);
        let row_h = r * 2.0 + 40.0;
        let lx = left.center().x;
        let ly = left.top() + 30.0 + r;
        knobs::knobs_at(ui, &mut self.knobs, &[(7, Pos2::new(lx - cell / 2.0, ly)), (0, Pos2::new(lx + cell / 2.0, ly)),
            (6, Pos2::new(lx - cell / 2.0, ly + row_h)), (1, Pos2::new(lx + cell / 2.0, ly + row_h))], r, send);
        let oct = Rect::from_center_size(Pos2::new(lx, left.top() + 30.0 + row_h * 2.0 + 18.0), vec2(cell * 1.7, 46.0));
        // right: KNOB 1 2 / KNOB 3 4, two by two as on the left (the user's ask), the buttons under them
        let rx = right.center().x;
        knobs::knobs_at(ui, &mut self.knobs, &[(2, Pos2::new(rx - cell / 2.0, ly)), (3, Pos2::new(rx + cell / 2.0, ly)),
            (4, Pos2::new(rx - cell / 2.0, ly + row_h)), (5, Pos2::new(rx + cell / 2.0, ly + row_h))], r, send);
        // (inside the side, a margin clear of the screen's frame on the left: the user's ask)
        let rw = (right.width() - 30.0).min(440.0);
        let grid = Rect::from_min_size(Pos2::new(right.right() - 8.0 - rw, left.top() + 30.0 + row_h * 2.0), vec2(rw, 100.0));
        if self.lights_on {
            let played = self.played.lock().unwrap().keys_down();
            let got = self.shared.lock().unwrap().lights;
            let (l, seen) = (got.unwrap_or_default(), got.is_some());
            let clamped = self.shared.lock().unwrap().vol_clamp.flatten().is_some();
            knobs::lights_part(ui, l, knobs::played_keys(&played), seen, clamped, &mut self.panel_held, &mut |id, down| {
                for lk in &links {
                    lk.send_remote(&knobs::press(id, down), |p| p.press(id, down));
                }
            }, knobs::Part::Buttons(oct, grid));
        }
        for m in &turned {
            self.turn_knob(m);
        }
        let foot = |r: Rect| r.with_max_y(r.max.y - 14.0);   // (clear of the keys' bed)
        (foot(left.with_min_y(oct.bottom() + 36.0)), foot(right.with_min_y(grid.bottom() + 36.0)))
    }

    /// The spyglass over the screen area: the first time in the room beside the FM-1's (square,
    /// centred) screen if there's enough, else top right over it. Drag to move; drag the grip or scroll to resize.
    fn spyglass(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, area: Rect) {
        let (hearing, wave, wave2) = hear(&self.sound_in, &self.glass);
        if self.glass.tick(&self.played.lock().unwrap()) || self.glass.busy() || wave.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let side = (area.width() - area.height()).max(0.0) / 2.0;
        let room = side >= 200.0;
        let d = self.glass_size.unwrap_or(if room { (side - 24.0).min(380.0) } else { area.width().min(area.height()) * 0.38 });
        let d = d.clamp(140.0, area.width().min(area.height()));
        let (fx, fy) = self.glass_at.unwrap_or(if room { ((area.width() - side / 2.0) / area.width(), 0.5) } else { (1.0 - (d / 2.0 + 16.0) / area.width(), (d / 2.0 + 16.0) / area.height()) });
        // Kept whole inside the area, also after a resize (of it or the window) that would push it past an edge.
        let inside = |c: Pos2| c.clamp(area.min + vec2(d, d) / 2.0, area.max - vec2(d, d) / 2.0);
        let c = inside(Pos2::new(area.left() + fx * area.width(), area.top() + fy * area.height()));
        let r = ui.interact(Rect::from_center_size(c, vec2(d, d)), ui.id().with("spyglass"), egui::Sense::drag());
        let mut moved = false;
        if r.dragged() {
            let c = inside(c + r.drag_delta());
            self.glass_at = Some(((c.x - area.left()) / area.width(), (c.y - area.top()) / area.height()));
            moved = true;
        }
        if r.hovered() {
            let grow = ctx.input(|i| i.smooth_scroll_delta.y);
            if grow != 0.0 {
                self.glass_size = Some((d + grow * 0.6).clamp(140.0, area.width().min(area.height())));
                moved = true;
            }
        }
        // The grip on the rim: the centre stays, so the rim follows the pointer at twice the size.
        let grip_at = glass::grip_at(c, d);
        let grip = ui.interact(Rect::from_center_size(grip_at, vec2(30.0, 30.0)), ui.id().with("spyglass grip"), egui::Sense::drag());
        if grip.dragged() {
            let m = grip.drag_delta();
            self.glass_size = Some((d + (m.x + m.y) * std::f32::consts::SQRT_2).clamp(140.0, area.width().min(area.height())));
        }
        if grip.hovered() || grip.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        if r.drag_stopped() || grip.drag_stopped() || (moved && !r.dragged()) {
            self.store();
        }
        let sound = self.glass_sound(&self.shared);
        if !birds::draw_glass(ctx, ui.painter(), c, d) {   // Birds: the bird on show instead of the note
            self.glass.draw(ui.painter(), c, d, sound.as_deref(), hearing, wave.as_deref(), wave2.as_deref());
        }
        if ui.rect_contains_pointer(Rect::from_center_size(c, vec2(d, d))) || grip.dragged() {
            glass::draw_grip(ui.painter(), grip_at, grip.hovered() || grip.dragged());
        }
    }

    /// The spyglass's own window, outside this one: no frame, see-through around the eyepiece, on top of other windows.
    /// Deferred: it runs by itself, also while this window is hidden behind others.
    fn float_window(&mut self, ctx: &egui::Context) {
        let (size, at) = self.float_open;
        let side = size + 2.0 * FLOAT_PAD;
        // Fixed while it's open: moving and resizing go straight to the window.
        let mut builder = egui::ViewportBuilder::default()
            .with_title(tr("Spyglass"))
            .with_icon(app_icon())
            .with_inner_size([side, side])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top();
        if let Some(at) = at {
            builder = builder.with_position(at);
        }
        let (float, played, shared, sound_in) = (self.float.clone(), self.played.clone(), self.shared.clone(), self.sound_in.clone());
        ctx.show_viewport_deferred(egui::ViewportId::from_hash_of("spyglass"), builder, move |ctx, _| float_ui(ctx, &float, &played, &shared, &sound_in));
    }
}

/// Whether the FM-1's sound is coming in, and its wave for the note on `glass`.
/// What the spyglass shows on the right: whether a sound is coming in, its waveform, and a second one at once. The
/// Mellotron's own sound while it plays; with the FM-1 light lit too (both sounds), the FM-1's (from its USB sound)
/// with the Mellotron's over it.
fn hear(sound_in: &Mutex<scope::Ring>, glass: &glass::Glass) -> (bool, Option<Vec<f32>>, Option<Vec<f32>>) {
    let mel = mellotron::wave(glass.hz());
    let ring = sound_in.lock().unwrap();
    let fm1_heard = !FM1_DOWN.load(std::sync::atomic::Ordering::Relaxed) && ring.listening();
    let fm1 = if fm1_heard { glass.hz().and_then(|hz| ring.wave(hz)) } else { None };
    // Double on: the copy's wave in gold beside the FM-1's (the second take)
    let dbl = if double::is_on() { glass.hz().and_then(|hz| double::HEARD.lock().unwrap().wave(hz)) } else { None };
    match (mel, fm1_heard) {
        (Some(m), true) => (true, fm1, Some(m)),   // both: the FM-1's, and the Mellotron's over it
        (Some(m), false) => (true, Some(m), None), // the Mellotron's own sound
        (None, _) => (ring.listening(), glass.hz().and_then(|hz| ring.wave(hz)), dbl),
    }
}

/// One frame of the floating spyglass: drag it to move the window, the grip or a scroll to resize it.
fn float_ui(ctx: &egui::Context, float: &Mutex<Float>, played: &Mutex<keys::Played>, shared: &Mutex<Shared>, sound_in: &Mutex<scope::Ring>) {
    ctx.request_repaint_after(Duration::from_millis(50));
    let mut guard = float.lock().unwrap();
    let f = &mut *guard;
    f.glass.tick(&played.lock().unwrap());
    let (close, at, scroll) = ctx.input(|i| (i.viewport().close_requested(), i.viewport().outer_rect.map(|r| r.min), i.smooth_scroll_delta.y));
    if close {
        f.close = true;
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
    if at.is_some() && at != f.at {
        f.at = at;
        f.dirty = true;
    }
    let sound = lookout::header(mellotron::label().or_else(lookout::label).or_else(|| shared.lock().unwrap().sound.clone().map(|s| format!("FM-1 \u{00B7} {s}"))).map(|s| if double::is_on() { format!("{s} + Double") } else { s }).map(|s| if shimmer::is_on() { format!("{s} + Shimmer") } else { s }).map(|s| if taj::is_on() { format!("{s} + Taj Mahal") } else { s }).map(|s| if leslie::is_on() { format!("{s} + Leslie") } else { s }).map(|s| if melancholy::is_on() { format!("{s} + Melancholy") } else { s }).map(|s| if juno::is_on() { format!("{s} + {}", juno::label()) } else { s }).map(|s| if studio::is_on() { format!("{s} + Abbey") } else { s }).map(|s| if tapeecho::is_on() { format!("{s} + Wright") } else { s }).map(|s| if sieve::is_on() { format!("{s} + Sieve") } else { s }).map(|s| match guitar::label() { Some(g) => format!("{s} + {g}"), None => s }));
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
        let area = ui.max_rect();
        let (c, d) = (area.center(), f.size);
        let body = ui.interact(area, ui.id().with("float"), egui::Sense::click_and_drag());
        if body.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let grip_at = glass::grip_at(c, d);
        let grip = ui.interact(Rect::from_center_size(grip_at, vec2(30.0, 30.0)), ui.id().with("float grip"), egui::Sense::drag());
        let mut size = d;
        if grip.dragged() {
            let m = grip.drag_delta(); // the window's top left stays, so the grip moves about 0.85 of the size's change
            size += (m.x + m.y) * 0.59;
        }
        if body.hovered() {
            size += scroll * 0.6;
        }
        let size = size.clamp(FLOAT_SIZES.0, FLOAT_SIZES.1);
        if size != d {
            f.size = size;
            f.dirty = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::splat(size + 2.0 * FLOAT_PAD)));
        }
        if grip.hovered() || grip.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        let (hearing, wave, wave2) = hear(sound_in, &f.glass);
        if !birds::draw_glass(ctx, ui.painter(), c, d) {
            f.glass.draw(ui.painter(), c, d, sound.as_deref(), hearing, wave.as_deref(), wave2.as_deref());
        }
        if ui.rect_contains_pointer(area) || grip.dragged() {
            glass::draw_grip(ui.painter(), grip_at, grip.hovered() || grip.dragged());
        }
    });
}

/// The biggest square that fits in `area`, in its middle.
fn fit(area: Rect) -> Rect {
    let side = area.width().min(area.height());
    Rect::from_center_size(area.center(), vec2(side, side))
}

impl eframe::App for App {
    /// Filming only: the pretend mouse's moves and clicks go in as a real mouse's do.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if raw.viewport_id != egui::ViewportId::ROOT { return }      // (the spyglass's window asks too)
        #[cfg(debug_assertions)]
        Self::test_clicks(ctx, raw);
        if self.film_now.is_none() {
            let Some((to, dy, ms)) = self.film.pop_front() else { return };
            let ptr = self.film_ptr.get_or_insert_with(|| announce::Pointer::new(to + vec2(-260.0, 220.0)));
            ptr.go(to);
            ptr.clicked = None;
            self.film_now = Some((to, dy, ms, 0, Instant::now()));
        }
        let (Some(ptr), Some((to, dy, ms, step, at))) = (self.film_ptr.as_mut(), self.film_now) else { return };
        let button = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let next = |n: u8| Some((to, dy, ms, n, Instant::now()));
        match step {
            0 => {
                let there = ptr.step();
                raw.events.push(egui::Event::PointerMoved(ptr.at));
                if there { self.film_now = next(1) }
            }
            1 if at.elapsed() > Duration::from_millis(250) => {          // (rests on it, then down)
                raw.events.push(button(to, true));
                ptr.clicked = Some(Instant::now());
                self.film_now = next(2);
            }
            2 => {
                let t = if ms == 0 { 1.0 } else { (at.elapsed().as_secs_f32() * 1000.0 / ms as f32).min(1.0) };
                if ms > 0 {
                    ptr.at = to + vec2(0.0, dy * t);
                    raw.events.push(egui::Event::PointerMoved(ptr.at));
                }
                if t >= 1.0 && at.elapsed() > Duration::from_millis(90) {
                    raw.events.push(button(ptr.at, false));
                    self.film_now = next(3);
                }
            }
            3 if at.elapsed() > Duration::from_millis(150) => self.film_now = None,
            _ => {}
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    /// See-through, for the floating spyglass: this window's panels cover all of it.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.store();
        self.chords.band.finish();      // (its notes let go on other gear too)
        self.chords.keep_band(true);
        self.slots_stop();
        // closing: every key and the sustain pedal let go on the FM-1 first, so nothing is left sounding (the user's ask
        // 2026-12-26, after a note stuck when the app closed under a held key). Spaced out, as a burst over Wi-Fi can be
        // dropped; then a moment for the Wi-Fi bridge to send them before the app is gone
        if let Some(link) = &self.link {
            {
                let mut o = link.out.lock().unwrap();
                for ch in 0..16u8 {
                    let _ = o.send(&[0xB0 | ch, 64, 0]);
                    let _ = o.send(&[0xB0 | ch, 123, 0]);
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
            if link.wifi_gen.is_some() {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        if let Some(v) = self.fm1_muted.take() {
            self.send_knob(&knobs::master(v)); // closing while Mute FM-1 is on: the FM-1's MASTER back where it was
        }
        if FM1_DOWN.swap(false, std::sync::atomic::Ordering::Relaxed) {
            if let Some(link) = &self.link {
                send_fm1_volume(&mut link.out.lock().unwrap(), true); // closing: the FM-1's own sound back up
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.flip_pictures(ctx);
        {
            let s = self.shared.lock().unwrap();
            let shrub = s.shrub_seen || s.identity.as_deref().is_some_and(|id| OWN_BIG_SCREEN.iter().any(|o| id.starts_with(o)));
            KEYS_AS_NOTES.store(shrub, std::sync::atomic::Ordering::Relaxed);
        }
        self.demo_commands(ctx);
        self.slots_tick(ctx);
        self.demo_pointer(ctx);
        // (FM1_ANNOUNCE=1: said without Speak's reading of the screen, for filming a demo)
        announce::ON.store(self.speaker.on || std::env::var("FM1_ANNOUNCE").is_ok_and(|v| v == "1"), std::sync::atomic::Ordering::Relaxed);
        if announce::tick() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if i18n::current() == "ja" {
            add_cjk_font(ctx);   // (Japanese only: the big font is loaded when it's needed, not at every start)
        }
        if i18n::FETCHING.load(std::sync::atomic::Ordering::Relaxed) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
            self.main_at = Some(r.min);
        }
        self.sounds_window(ctx);
        self.pair_window(ctx);
        // The Lookout: new synths and keyboards; the FM-1 coming after the start flashes too
        self.lookout.look();
        if self.link.is_some() && !self.had_link && self.started.elapsed() > Duration::from_secs(4) {
            self.lookout.show(tr("New hardware synth found"), "FM-1", tr("Its screen shows here, and your keyboard plays it"));
            self.plug_help = false;
        }
        self.had_link = self.link.is_some();
        lookout::FM1_HERE.store(self.link.is_some(), std::sync::atomic::Ordering::Relaxed);
        *lookout::FM1_NAME.lock().unwrap() = if self.link.is_some() { self.port.clone() } else { String::new() };
        // a keyboard's knob or slider moved, or another keyboard played: saved (at most every 3 s), so it's as left at the next start
        let last = keys::LAST_PLAYED.lock().unwrap().clone();
        if last != self.last_saved_played {
            controls::MOVED.store(true, std::sync::atomic::Ordering::Relaxed);
            self.last_saved_played = last;
        }
        if self.controls_saved_at.elapsed() > Duration::from_secs(3) && controls::MOVED.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.controls_saved_at = Instant::now();
            self.store();
        }
        // the app's own sounds play (tuned): a sound picked, or the AIK Piano with no FM-1; the Spyglass's Hz follows them
        lookout::TUNED_HEARD.store(!self.mellotron_sound.is_empty() || self.link.is_none(), std::sync::atomic::Ordering::Relaxed);
        // the keyboard played last (of those open): the panel beside the screen and the spyglass show it
        let open: Vec<&str> = self.keys.iter().chain(self.more_keys.iter()).map(|k| k.name.as_str()).collect();
        let playing: Option<String> = keys::LAST_PLAYED.lock().unwrap().clone().filter(|n| open.contains(&n.as_str()))
            .or_else(|| self.keys.as_ref().map(|k| k.name.clone()))
            .or_else(|| open.first().map(|n| n.to_string()));   // (the chosen one gone, e.g. the IAC Driver off: another open keyboard's panel, not none)
        // two keyboards played in the last few seconds: both panels, the first opened on the left (it stays put)
        const BOTH_FOR: Duration = Duration::from_secs(8);
        let recent: Vec<String> = keys::PLAYED_AT.lock().unwrap().iter()
            .filter(|(n, t)| t.elapsed() < BOTH_FOR && open.contains(&n.as_str())).map(|(n, _)| n.clone()).collect();
        // two keyboards plugged in: both panels, always (the first opened on the left, it stays put)
        let here = keys::plugged_in();
        let mut both: Vec<&str> = open.iter().copied().filter(|n| here.iter().any(|h| h == n)).collect();
        both.dedup();
        both.sort_by_key(|n| !keys::plugged(n));   // (real keyboards before the IAC bus: two of them take both sides)
        let _ = &recent;
        let pair: Option<(String, String)> = (both.len() >= 2).then(|| (both[0].to_string(), both[1].to_string()));
        match &pair {
            Some((l, r)) => {
                if controls::showing().as_deref() != Some(l.as_str()) {
                    controls::show(l);
                }
                controls::show_second(Some(r));
                ctx.request_repaint_after(Duration::from_millis(1000)); // (one unplugged: back to one panel)
            }
            None => {
                controls::show_second(None);
                if let Some(p) = &playing {
                    if controls::showing().as_deref() != Some(p.as_str()) {
                        controls::show(p); // (as that keyboard's panel was left)
                    }
                }
            }
        }
        // the spyglass's first line: the keyboard playing
        let short = |k: &str| keys::shown(k, &here);
        *lookout::KEYBOARD.lock().unwrap() = match (&pair, &playing) {
            (Some((l, r)), _) => format!("{} + {}", short(l), short(r)),   // both being played
            (None, Some(k)) => short(k),
            (None, None) if self.link.is_some() => tr("FM-1's own keys").to_string(),
            (None, None) => tr("Keyboard on the screen").to_string(),
        };
        // an FM-1 and no MIDI keyboard: Lights (the FM-1's keys, lit as they're played) comes on by itself
        let want_lights = self.link.is_some() && self.keys.is_none();
        if want_lights && !self.lights_on {
            self.lights_on = true;
            self.lights_auto = true;
        } else if !want_lights && self.lights_auto {
            self.lights_on = false;
            self.lights_auto = false;
        }
        #[cfg(feature = "debugger")]
        self.debug_window(ctx);
        self.keep_linked(ctx);
        self.take_screen(ctx);
        let (closed, dirty) = {
            let mut f = self.float.lock().unwrap();
            let got = (std::mem::take(&mut f.close), std::mem::take(&mut f.dirty));
            if got.0 || got.1 {
                self.float_open = (f.size, f.at);
            }
            got
        };
        if closed {
            self.glass_float = false;
        }
        if closed || dirty {
            self.store();
        }
        if self.glass_on && self.glass_float && self.install.is_none() {
            self.float_window(ctx);
        }
        let (moved, full_key, escape, mirror_key, smooth_key, double_key, learn_key) = ctx.input(|i| {
            (
                i.pointer.delta().length() > 0.0 || i.pointer.any_pressed(),
                i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::M),
                i.key_pressed(egui::Key::S),
                i.key_pressed(egui::Key::D),
                i.key_pressed(egui::Key::L),
            )
        });
        if ctx.input(|i| i.key_pressed(egui::Key::W)) {
            self.toggle_sweet_voice();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::K)) {
            self.macros_open = !self.macros_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::H)) {   // H (harmony): the Chords panel
            self.chords_open = !self.chords_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::J)) {   // J (Juno): Juno Chorus on, then I, II, I+II in turn
            if self.juno.is_some() { self.juno_mode(juno::MODE.load(std::sync::atomic::Ordering::Relaxed) % 3 + 1) } else { self.toggle_juno() }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::O)) {   // O (organ): Leslie on, then its Slow / Fast switch
            if self.leslie.is_some() { self.leslie_flip() } else { self.toggle_leslie() }
        }
        let (speak_key, again_key) = ctx.input(|i| (i.key_pressed(egui::Key::V), i.key_pressed(egui::Key::R)));
        // Speak the screen on from the start: it was on when the app closed, or FM1_SPEAK=1
        let speak_at_start = std::mem::take(&mut self.speak_saved) || {
            static SPEAK_AT_START: std::sync::Once = std::sync::Once::new();
            let mut on = false;
            SPEAK_AT_START.call_once(|| on = std::env::var("FM1_SPEAK").is_ok_and(|v| v == "1"));
            on
        };
        if speak_key || (speak_at_start && !self.speaker.on) {
            self.speaker.toggle();
            if speak_key {
                self.store();
            }
        }
        if again_key && self.speaker.on {
            self.speaker.again();
        }
        self.speak_frame(ctx);
        if learn_key {
            self.toggle_tour();
        }
        // FM1_DOUBLE=1: Double on from the start (for filming a demo, as FM1_MELLOTRON_OUTPUT picks the output)
        static DOUBLE_AT_START: std::sync::Once = std::sync::Once::new();
        let mut at_start = false;
        DOUBLE_AT_START.call_once(|| at_start = std::env::var("FM1_DOUBLE").is_ok_and(|v| v == "1"));
        if double_key || (at_start && self.double.is_none()) {
            self.toggle_double();
        }
        if moved {
            self.last_move = Instant::now();
        }
        // a menu of the bar's is open: the bar stays (it used to hide, and its menu with it, before a choice was made)
        if self.last_move.elapsed() < BAR_FOR && ctx.memory(|m| m.any_popup_open()) {
            self.last_move = Instant::now();
        }
        let escape = if escape && self.spectrum == spectrum::Show::Big && !self.dbg_here {
            self.spectrum_click(ctx);   // (Esc: the big spectrum small again)
            false
        } else { escape };
        if full_key || (escape && self.full_screen) {
            self.full_screen = !self.full_screen && !escape;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_screen));
        }
        if mirror_key {
            self.mirror_on = !self.mirror_on;
            self.store();
        }
        if smooth_key {
            self.toggle_smooth();
        }
        #[cfg(debug_assertions)]   // (tests: a gold message shown all the time)
        if let Ok(t) = std::env::var("FM1_TOAST") { self.sh_toast = Some((t, Instant::now())) }
        self.shuttle_frame(ctx);
        self.spyglass_sources(ctx);
        self.tour_frame(ctx);
        self.macros_frame(ctx);
        self.chords_frame(ctx);
        if unleash::ENABLED {
            self.unleash_frame(ctx);
        }
        self.brass_window(ctx);
        if self.sampler_open {
            let out = self.link.as_ref().map(|l| l.out.clone());
            let felucca = self.shared.lock().unwrap().firmware.as_deref().is_some_and(|f| f.starts_with("FELUCCA"));
            // SLOOP-family: channel 16 plays the selected track (GLO > MIDI > OTHER); others: channel 1
            self.sampler_open = self.sampler_ui.window(ctx, out, if felucca { 15 } else { 0 });
        }
        let need = self.need();
        if self.install.as_ref().is_some_and(|p| p.lock().unwrap().done) && need.is_none() {
            self.install = None; // the screen is back
        }
        // No FM-1 with the spyglass in this window: no panel over it, the spyglass goes on with the keyboard.
        self.dim_sync(ctx);
        self.clamp_sync(ctx);
        // the bug button: the debugger takes this window, with a way back on top (Esc too)
        if self.dbg_here {
            ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(), 0.0, debugui::gutter());   // (the gutter, under every card)
            egui::TopBottomPanel::top("dbg_back").show_separator_line(false).frame(egui::Frame::new().fill(debugui::gutter()).inner_margin(egui::Margin { left: 26, right: 26, top: 16, bottom: 6 }))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        // Back is where the bug button was, so going back needs no mouse move (the user's rule 2026-12-26)
                        let at = if self.slots.page == slots::Page::Edit { self.slot_at } else { self.bug_at };   // (each page's own icon)
                        let r = at.unwrap_or_else(|| Rect::from_min_size(egui::pos2(ctx.screen_rect().right() - 56.0, ctx.screen_rect().top() + 64.0), vec2(46.0, 46.0)));
                        let back = back_button(ctx, r);
                        // (SHRUB's page: one low line, so nothing under it is cut)
                        let low = self.slots.page == slots::Page::Edit && matches!(self.slots_for(), slots::For::Shrub | slots::For::Dusk);
                        if low {
                            ui.add(egui::Label::new(egui::RichText::new(if self.is_dusk() { tr("Slot editor: HALF-DUSK") } else { tr("Slot editor: SHRUB") }).size(17.0).strong().color(debugui::ink())).truncate());
                        } else { ui.vertical(|ui| {
                            ui.label(egui::RichText::new(if self.slots.page != slots::Page::Edit { tr("Debugger").to_string() } else if self.slots_for() == slots::For::Sloop { format!("{}: SLOOP", tr("Slot editor")) } else { tr("Slot editor").to_string() }).size(22.0).strong().color(if debugui::dark() { Color32::from_rgb(236, 238, 242) } else { Color32::from_rgb(22, 24, 28) }));
                            ui.label(egui::RichText::new(match self.slots.page {
                                slots::Page::Messages => tr("Every message to and from the FM-1. Macros are traced: each step shows as \"macro …\" in the log."),
                                slots::Page::Slots => "The sounds stored in the FM-1, and the knobs that shape them. Works with SLOOP.",
                                slots::Page::Edit => tr("Hear it live. Save it where it lives. Works with SLOOP, SHRUB and HALF-DUSK."),
                                slots::Page::Works => "The FM-1's chip, its memory, what runs when, and how a computer talks to it.",
                            }).size(14.0).color(Color32::from_gray(130)));
                        }); }
                        if back || escape {
                            self.start_flip(ctx, false);
                        }
                    });
                });
            if self.dbg_here {
                // a free strip at the right, so nothing of the debugger lies under the Back button
                egui::SidePanel::right("dbg_back_strip").exact_width(66.0).resizable(false).show_separator_line(false)
                    .frame(egui::Frame::new().fill(debugui::gutter())).show(ctx, |_| {});
                self.debug_ui(ctx);
                self.draw_flip(ctx);
                return;
            }
        }
        let no_fm1 = self.link.is_none() && self.install.is_none();
        let spyglass_alone = no_fm1 && self.glass_on && !self.glass_float;
        let showing_help = (need.is_some() || self.install.is_some()) && !spyglass_alone;
        let simple = self.simple_view && !showing_help;   // the figure button: the FM-1's screen alone
        // the bar folded and the piano shown: an effect's sliders open over the piano, so the FM-1's screen stays as big
        let folded = !self.settings_open && self.lights_on && !simple && !showing_help;
        if let Some((head, text)) = self.tour_caption.clone().filter(|_| self.tour.is_some() && self.bar_h > 0.0 && !showing_help) {
            // a tour: its caption in the bar's own room, the same height, so nothing is covered and nothing shrinks
            egui::TopBottomPanel::bottom("buttons").exact_height(self.bar_h).show_separator_line(false)
                .frame(egui::Frame::new().fill(Color32::from_gray(28)).inner_margin(egui::Margin::same(10)))
                .show(ctx, |ui| {
                    ui.horizontal_top(|ui| {
                        if ui.add_sized([86.0, 44.0], egui::Button::new(egui::RichText::new(tr("Stop")).size(22.0))).clicked() {
                            self.tour_stop = true;
                        }
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(head).size(15.0).color(Color32::from_rgb(240, 192, 64)));
                            ui.add(egui::Label::new(egui::RichText::new(text).size(19.0).color(Color32::WHITE)).wrap());
                        });
                    });
                });
        } else if self.taj.is_some() && self.taj_view && self.bar_h > 0.0 && !showing_help && {
            // (another effect's sliders that just came up take the bar)
            let now = self.other_views();
            if now & !self.taj_others != 0 { self.taj_view = false }
            self.taj_others = now;
            self.taj_view
        } {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.taj_sliders(ui));
        } else if self.double.is_some() && self.double_view && self.bar_h > 0.0 && !showing_help {
            // (the sliders stay until Buttons is clicked, as the bar does: they used to go 4 s after the mouse stopped)
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.double_sliders(ui));
        } else if self.shimmer.is_some() && self.shimmer_view && self.bar_h > 0.0 && !showing_help {
            // (the sliders stay until Buttons is clicked, as the bar does: they used to go 4 s after the mouse stopped)
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.shimmer_sliders(ui));
        } else if self.leslie.is_some() && self.leslie_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.leslie_sliders(ui));
        } else if self.sieve.is_some() && self.sieve_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.sieve_sliders(ui));
        } else if self.tape.is_some() && self.tape_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.tape_sliders(ui));
        } else if self.tube.is_some() && self.tube_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.tube_sliders(ui));
        } else if self.studio.is_some() && self.studio_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.studio_sliders(ui));
        } else if let (Some(k), true, false) = (self.guitar_view, self.bar_h > 0.0, showing_help) {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.guitar_sliders(ui, k));
        } else if self.juno.is_some() && self.juno_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.juno_sliders(ui));
        } else if self.melancholy.is_some() && self.melancholy_view && self.bar_h > 0.0 && !showing_help {
            Self::bar_room(ctx, self.bar_h, folded, |ui| self.melancholy_sliders(ui));
        } else if !simple {
            // the bar: always on (it used to hide after a few seconds; then the screen's level slider and a Buttons button
            // sat in its dark room)
            // folded by default (the user's ask 2026-12-23: the FM-1's screen is the main attraction): one Settings button
            if self.settings_open {
                let shown = egui::TopBottomPanel::bottom("buttons")
                    .frame(egui::Frame::new().fill(LID_BG).inner_margin(egui::Margin { left: 24, right: 24, top: 12, bottom: 12 }))   /* (the sides' margins doubled)*/
                    .show(ctx, |ui| self.buttons(ui, ctx));
                self.bar_h = shown.response.rect.height();
            } else if self.bar_h <= 0.0 {
                self.bar_h = 260.0;   // (the effects' sliders take the bar's room when asked; a height before it was ever shown)
            }
            egui::TopBottomPanel::bottom("settings_fold").exact_height(60.0).show_separator_line(false)
                .frame(egui::Frame::new().fill(LID_BG).inner_margin(egui::Margin { left: 24, right: 24, top: 8, bottom: 14 }))
                .show(ctx, |ui| {
                    // Settings in the middle, the Sampler and Mute FM-1 beside it (always in plain view)
                    // four across: Sampler, Settings, Mute FM-1, Dim FM-1
                    let w = ((ui.max_rect().width() - 48.0) / 4.0).min(200.0);
                    let step = w + 16.0;
                    let at = Rect::from_center_size(egui::pos2(ui.max_rect().center().x - step / 2.0, ui.max_rect().top() + 17.0), egui::vec2(w, 34.0));
                    let label = if self.settings_open { tr("Hide settings") } else { tr("Settings") };
                    if ui.put(at, egui::Button::new(egui::RichText::new(label).size(18.0))).clicked() {
                        self.settings_open = !self.settings_open;
                    }
                    // the Sampler on the other side, lit while it's open
                    let b = egui::Button::new(egui::RichText::new(tr("Sampler")).size(18.0)).selected(self.sampler_open);
                    if ui.put(at.translate(egui::vec2(-step, 0.0)), b)
                        .on_hover_text(tr("Sampler: 16 pads of sounds beside the FM-1, in a window of its own. One-shot, Loop, Slice and Keys; 16 steps, 4 patterns; a mixer, echo and room. Record the FM-1, or Auto-sample it note by note and play it up and down your keyboard. It plays on this computer's sound."))
                        .clicked() {
                        self.sampler_open = !self.sampler_open;
                        if !self.sampler_open { self.sampler_ui.close(); }
                    }
                    if self.link.is_some() {
                        self.mute_button(ui, at.translate(egui::vec2(step, 0.0)));
                        self.dim_button(ui, at.translate(egui::vec2(2.0 * step, 0.0)));
                    }
                });
        }
        if self.effects_open && !showing_help && self.bar_h > 0.0 {
            let mut close = false;
            egui::Area::new(egui::Id::new("effects_drawer")).order(egui::Order::Foreground)
                .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(10.0, -(self.bar_h + 6.0)))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).fill(Color32::from_gray(34)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(tr("Studio Effects")).size(20.0).strong().color(Color32::from_rgb(255, 210, 31)));
                            ui.add_space(20.0);
                            if ui.button(tr("Close")).clicked() {
                                close = true;
                            }
                        });
                        ui.label(egui::RichText::new(tr("They play the FM-1's sound on this computer, with any firmware.")).color(Color32::from_gray(170)));
                        ui.add_space(6.0);
                        egui::Grid::new("effects_grid").spacing([10.0, 8.0]).show(ui, |ui| self.effect_buttons(ui));
                    });
                });
            if close {
                self.effects_open = false;
            }
        }
        self.mute_safety(ctx.input(|i| i.stable_dt).min(0.1));
        #[cfg(debug_assertions)]   // (tests: FM1_SPECTRUM=1 small, 2 big; FM1_FAKE_SOUND=1 a chord to look at, made here and never played)
        {
            static ONCE: std::sync::Once = std::sync::Once::new();
            if let Ok(v) = std::env::var("FM1_SPECTRUM") { ONCE.call_once(|| { self.spectrum = spectrum::Show::from_key(v.parse().unwrap_or(1)); self.simple_view = std::env::var("FM1_SIMPLE").is_ok(); }) }
            if std::env::var("FM1_FAKE_SOUND").is_ok() {
                let x: Vec<f32> = (0..8192).map(|i| { let t = i as f32 / 48000.0; [65.4f32, 130.8, 164.8, 196.0, 261.6].iter().flat_map(|f| (1..14).map(move |h| (f * h as f32, h as f32))).map(|(f, h)| 0.1 / h.powf(1.3) * (std::f32::consts::TAU * f * t).sin()).sum() }).collect();
                self.sound_in.lock().unwrap().take(&x, 48000.0, true);
            }
        }
        #[cfg(debug_assertions)]
        if std::env::var("FM1_OPEN_SLOTS").is_ok() { self.dbg_here = true; self.slots.page = slots::Page::Edit }
        #[cfg(debug_assertions)]   // (tests: FM1_MUTE_AT=12,20 presses Mute FM-1 those seconds after the start)
        if let Ok(at) = std::env::var("FM1_MUTE_AT") {
            static DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let t = START.get_or_init(Instant::now).elapsed().as_secs_f32();
            let n = DONE.load(std::sync::atomic::Ordering::Relaxed);
            if at.split(',').nth(n).and_then(|v| v.parse::<f32>().ok()).is_some_and(|v| t >= v) {
                DONE.store(n + 1, std::sync::atomic::Ordering::Relaxed);
                self.mute_clicked();
                eprintln!("mute pressed: way {:?}, muted {}, MASTER {}", self.mute_way(), self.is_muted(), self.knobs.master);
            }
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if self.fm1_muted.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.guitars_open && !showing_help && self.bar_h > 0.0 {
            self.guitars_drawer(ctx);
        }
        let stale = self.stale();
        if !stale && self.shared.lock().unwrap().lights.is_none() && self.link.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1)); // (to notice a stale Big Screen in time)
        }
        if stale && (self.knobs_on || self.lights_on) && !showing_help {
            // the older Big Screen: no knobs or lights to show, the way to them instead (the screen keeps its size)
            egui::TopBottomPanel::bottom("stale").show_separator_line(false)
                .frame(egui::Frame::new().fill(Color32::from_gray(18)).inner_margin(egui::Margin::same(12)))
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(tr("This firmware has the older Big Screen: the screen only. For Big Knobs and Key Lights, install its new version."))
                            .size(22.0).strong().color(Color32::from_rgb(255, 210, 31)));
                        let b = egui::Button::new(egui::RichText::new(tr("Get it at aikellogg.com  ›")).size(24.0).strong().color(Color32::BLACK))
                            .fill(Color32::from_rgb(255, 210, 31)).min_size(vec2(320.0, 48.0));
                        if ui.add(b).clicked() {
                            open_url(MAKE_BIG_SCREEN);
                        }
                    });
                });
        }
        // as on the real FM-1 (the user's ask 2026-12-23): its knobs and buttons beside its screen, the keys alone under
        // it, so the screen is bigger; whenever the screen is shown big with room at its sides
        let fm1_sides = !showing_help && !stale && !simple && self.mirror_on && self.texture.is_some() && !(self.glass_on && !self.glass_float)
            && !(self.side_by_side && !self.others.is_empty());
        if self.knobs_on && !showing_help && !stale && !simple {
            let links: Vec<&Link> = { let mut v: Vec<&Link> = self.link.iter().collect(); if self.locked { v.extend(self.others.iter().filter_map(|u| u.link.as_ref())); } v };
            {
                let mut s = self.shared.lock().unwrap();
                self.knobs.labels = s.knob_labels.clone();
                for k in 0..7 {
                    let n = std::mem::take(&mut s.real_turns[k]);
                    if n != 0 {
                        self.knobs.follow(k, n);   // the big knob turns with the real one
                    }
                }
                if let Some(v) = s.real_master.take() {
                    self.knobs.follow_master(v);
                }
            }
            let tall = if self.knobs.labels.iter().any(|l| l.is_some()) { 152.0 } else { 130.0 };
            let knobs = &mut self.knobs;
            if !fm1_sides { egui::TopBottomPanel::bottom("knobs").exact_height(tall).show_separator_line(false)
                .frame(egui::Frame::new().fill(LID_BG).inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 6 }))
                .show(ctx, |ui| knobs::knobs_ui(ui, knobs, &mut |m| {
                    // to the FM-1 picked, or every one while locked
                    for l in &links {
                        // Charles Vestal's fm1-base mirror: its own remote, one command at a time (fm1base.rs)
                        l.send_remote(m, |panel| match m.get(4) {
                            Some(4) => panel.turn(m[5], if m[6] >= 64 { m[6] as i32 - 128 } else { m[6] as i32 }),
                            Some(6) => panel.master(m[5] as u16 | (m[6] as u16) << 7),
                            _ => {}
                        });
                    }
                })); }
        }
        if !showing_help { self.spectrum_frame(ctx) }
        if self.lights_on && !showing_help && !stale && !simple && self.spectrum == spectrum::Show::Strip {
            // the spectrum in the keys' room: the same height, so the FM-1's screen keeps its size
            let hit = egui::TopBottomPanel::bottom("lights").exact_height(if fm1_sides { 132.0 } else { 150.0 }).show_separator_line(false)
                .frame(egui::Frame::new().fill(LID_BG).inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 6 }))
                .show(ctx, |ui| self.spectrum_ui(ui, &[ui.max_rect()])).inner;
            if hit { self.spectrum_click(ctx) }
        } else if self.lights_on && !showing_help && !stale && !simple {
            let played = self.played.lock().unwrap().keys_down();
            let links: Vec<&Link> = { let mut v: Vec<&Link> = self.link.iter().collect(); if self.locked { v.extend(self.others.iter().filter_map(|u| u.link.as_ref())); } v };
            let held = &mut self.panel_held;
            let got = self.shared.lock().unwrap().lights;
            let (l, seen) = (got.unwrap_or_default(), got.is_some());
            let clamped = self.shared.lock().unwrap().vol_clamp.flatten().is_some();   // (PLAY's glow drawn red, as on the FM-1)
            let part = if fm1_sides { knobs::Part::Keys } else { knobs::Part::All };
            egui::TopBottomPanel::bottom("lights").exact_height(if fm1_sides { 132.0 } else { 150.0 }).show_separator_line(false)
                .frame(egui::Frame::new().fill(LID_BG).inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 6 }))
                .show(ctx, |ui| knobs::lights_part(ui, l, knobs::played_keys(&played), seen, clamped, held, &mut |id, down| {
                    for lk in &links {
                        lk.press(id, down);
                    }
                }, part));
        }
        if self.multi_install_note.is_some_and(|t| t.elapsed() < Duration::from_secs(12)) {
            egui::TopBottomPanel::top("multi_install").show_separator_line(false)
                .frame(egui::Frame::new().fill(Color32::from_gray(18)).inner_margin(egui::Margin::same(12)))
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new(tr("To install firmware, leave just that one FM-1 plugged in: with several, it could go to the wrong one."))
                        .size(22.0).strong().color(Color32::from_rgb(255, 210, 31)));
                });
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let side_by_side = (self.side_by_side || simple) && !self.others.is_empty() && !showing_help;   // (simple view, several FM-1s: their screens in a grid, as on the wooden Big Screen)
        // the Wi-Fi lamp: a round green light, always shown while the FM-1 comes over Wi-Fi, the bar hidden or not
        // the connection lamp, just below the bug button at the top right (the user's asks 2026-12-26): always says how
        // the FM-1 is linked: green Wi-Fi, or gold USB (Bluetooth: blue BT), and "Wi-Fi ready" under USB when this
        // computer is on the FM-1's network too (the cable wins: unplug it and Wi-Fi takes over)
        if let Some(l) = self.link.as_ref() {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("wifi_lamp")));
            let win = ctx.screen_rect();
            let c = match self.slot_at {
                Some(b) => egui::pos2(b.center().x, b.bottom() + 24.0),
                None => egui::pos2(win.right() - 33.0, win.top() + 134.0),
            };
            let low = l.name.to_lowercase();
            let (rgb, word) = if l.wifi_gen.is_some() { ((40u8, 230u8, 80u8), "Wi-Fi") }
                else if low.contains("ble") || low.contains("bluetooth") { ((70, 150, 255), "BT") }
                else { ((0xf5, 0xd7, 0x6e), "USB") };
            let (r, g, b) = rgb;
            p.circle_filled(c, 8.0, Color32::from_rgba_unmultiplied(r, g, b, 40)); // the glow
            p.circle_filled(c, 6.5, Color32::from_rgba_unmultiplied(r, g, b, 80));
            p.circle_filled(c, 5.0, Color32::from_rgb(r, g, b));
            p.circle_filled(c - vec2(1.6, 1.6), 1.4, Color32::from_rgb(255, 255, 240)); // the shine
            p.text(c + vec2(0.0, 17.0), Align2::CENTER_CENTER, word, FontId::proportional(12.0), Color32::from_rgb(r, g, b));
            if word != "Wi-Fi" && wifi::NET.load(std::sync::atomic::Ordering::Relaxed) {
                p.text(c + vec2(0.0, 32.0), Align2::CENTER_CENTER, tr("Wi-Fi ready"), FontId::proportional(10.0), Color32::from_rgb(120, 255, 140));
            }
            // the Mac's AirDrop radio on while the FM-1 comes over Wi-Fi: notes get lost or stick (2026-12-26). Said under
            // the lamp, and at the bottom right (off the FM-1's screen) with a button that turns it off
            if word == "Wi-Fi" && wifi::AWDL.load(std::sync::atomic::Ordering::Relaxed) {
                let amber = Color32::from_rgb(255, 176, 32);
                p.text(c + vec2(0.0, 37.0), Align2::CENTER_CENTER, tr("AirDrop!"), FontId::proportional(11.0), amber);   // (room under "Wi-Fi")
                egui::Area::new(egui::Id::new("awdl_warning")).order(egui::Order::Foreground)
                    .pivot(Align2::RIGHT_CENTER).fixed_pos(egui::pos2(win.right() - 32.0, win.bottom() - 33.5))   // (room all round: off the keyboard, the edges and Settings)
                    .show(ctx, |ui| {
                        egui::Frame::new().fill(Color32::from_rgb(0x2a, 0x1c, 0x04)).stroke(egui::Stroke::new(2.0, amber))
                            .corner_radius(10).inner_margin(egui::Margin::symmetric(16, 6)).show(ui, |ui| {
                                ui.spacing_mut().item_spacing = vec2(18.0, 0.0);
                                ui.spacing_mut().button_padding = vec2(12.0, 3.0);   // (the app's tall buttons would fill the strip)
                                ui.spacing_mut().interact_size.y = 22.0;
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(tr("AirDrop is on: Wi-Fi notes can drop")).size(13.0).color(amber).strong());
                                    let b = ui.add(egui::Button::new(egui::RichText::new(tr("Turn it off")).size(13.0).color(Color32::BLACK).strong())
                                        .fill(amber).min_size(vec2(104.0, 22.0)));
                                    if b.on_hover_text(tr("Your Mac's AirDrop and Handoff radio keeps pulling its Wi-Fi off the FM-1's channel, so notes get lost or stick. Turn it off opens Terminal: type your Mac password there. It comes back when the Mac restarts or AirDrop is used.")).clicked() {
                                        wifi::awdl_off();
                                    }
                                });
                            });
                    });
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
        self.draw_flip(ctx);   // (the card turning back from the debugger)
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ctx, |ui| {
            let area = ui.max_rect();
            let p = ui.painter();
            if side_by_side {
                self.side_by_side_ui(ui, ctx, area);
            } else if showing_help {
                let need = need.unwrap_or(Need::Connecting);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area.shrink2(vec2(40.0, 10.0))), |ui| self.need_panel(ui, need));
            } else if self.link.is_none() && self.install.is_none() && !spyglass_alone {
                self.lookout_screen(ui, area);
            } else if spyglass_alone {
                p.text(area.center_bottom() - vec2(0.0, 24.0), Align2::CENTER_CENTER, tr("No FM-1 yet: its screen shows here when it's plugged in"),
                    FontId::proportional(18.0), Color32::GRAY);
                self.spyglass(ui, ctx, area);
            } else if let Some(tex) = &self.texture {
                let in_here = self.glass_on && !self.glass_float;
                // square always (stretched to 2/3 of the width it looked fat); a frame round it, as the real FM-1's bezel, except
                // in the simple (full size) view
                let scr = |a: Rect| if simple { fit(a.with_max_y(a.max.y - 28.0).with_min_y(a.min.y + 6.0)) } else { fit(a.shrink(16.0)) };   // (full size: room at the foot, the window's round corners cut it)
                if self.mirror_on {
                    if !simple {   // as on the wooden Big Screen: the sides dark gray, the FM-1's screen in a thin gray frame
                        p.rect_filled(area, 0.0, Color32::from_rgb(0x15, 0x16, 0x1a));
                        p.rect_filled(scr(area).expand(13.0), 16.0, Color32::from_rgb(0x08, 0x08, 0x0a));
                        p.rect_stroke(scr(area).expand(13.0), 16.0, egui::Stroke::new(2.0_f32, Color32::from_rgb(0x4a, 0x4c, 0x54)), egui::StrokeKind::Inside);
                        p.rect_filled(scr(area), 0.0, Color32::BLACK);
                    }
                    // rounded corners (the user's ask 2026-12-23): bigger at full size
                    egui::Image::from_texture((tex.id(), scr(area).size())).corner_radius(if simple { 18 } else { 8 }).tint(self.dim_tint)
                        .paint_at(ui, scr(area));
                    self.screen_at = Some(scr(area));
                    // B3 ORGAN's switches, clickable on the big screen (PERC, 3RD, FAST, SOFT, LES, OD, KEYS, vibrato)
                    let b3 = self.shared.lock().unwrap().sound.as_deref().is_some_and(|n| n.starts_with("B3 ORGAN"));
                    if b3 {
                        let r = scr(area);
                        let resp = ui.interact(r, ui.id().with("screen_switches"), egui::Sense::click());
                        let at = |pos: Pos2| knobs::b3_hotspot((pos.x - r.left()) / r.width() * 240.0, (pos.y - r.top()) / r.height() * 240.0);
                        if resp.hover_pos().is_some_and(|q| at(q).is_some()) {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            if let Some(id) = resp.interact_pointer_pos().and_then(at) {
                                self.tap(id);
                            }
                        }
                    }
                    // SHRUB's own big knobs (CUTOFF, RES...) turn as KNOB 1 to 4 (the user's ask 2026-12-30). SHRUB doesn't
                    // say what it is, so: any firmware that doesn't, with those knobs on its picture
                    let shrub_px = { let s = self.shared.lock().unwrap(); (s.shrub_seen || s.firmware.is_none()).then(|| s.screen.pixels.to_vec()) };
                    if let Some(px) = shrub_px {
                        let mut out: Vec<Vec<u8>> = vec![];
                        knobs::drawn_knobs_at(ui, &mut self.knobs, &px, scr(area), &mut |m| out.push(m.to_vec()));
                        for m in &out {
                            self.turn_knob(m);
                        }
                        if let Some(m) = self.shrub_knobs.missing(&px, Instant::now()) {
                            self.send_knob(&m);
                        }
                        self.shrub_knobs.draw(ui, &px, scr(area), Instant::now());
                    }
                } else if !in_here {
                    p.text(area.center() - vec2(0.0, 50.0), Align2::CENTER_CENTER, tr("The mirror is hidden"), FontId::proportional(24.0), Color32::GRAY);
                }
                if in_here {
                    self.spyglass(ui, ctx, area);
                } else if self.mirror_on && !simple {
                    // the keyboard's own controls and its little screen, in the room at the FM-1's sides
                    let r = scr(area);
                    let left = Rect::from_min_max(area.min, egui::pos2(r.left(), area.bottom()));
                    let right = Rect::from_min_max(egui::pos2(r.right(), area.top()), area.max);
                    *controls::APP_SOUND_NAME.lock().unwrap() = if self.mellotron_sound.is_empty() { String::new() } else { mellotron::label_of(&self.mellotron_sound) };
                    if self.mellotron_sound.is_empty() {
                        // no sound from this computer any more: a keyboard set to play it goes back to the FM-1 (it played nothing)
                        keys::KB_CHANNEL.lock().unwrap().retain(|_, c| *c != keys::APP_SOUND);
                    }
                    let (left, right) = (left.with_min_x(left.min.x + 12.0), right.with_max_x(right.max.x - 12.0));   // (the sides' margins doubled)
                    // the FM-1's own knobs and buttons at the top of the sides, as on the real one; the keyboard's under them
                    let (left, right) = if fm1_sides { self.fm1_side_controls(ui, left, right) } else { (left, right) };
                    for a in controls::ui(ui, left, right) {
                        if let controls::Ask::Track(port, c) = a {
                            match c { Some(c) => { keys::KB_CHANNEL.lock().unwrap().insert(port, c); } None => { keys::KB_CHANNEL.lock().unwrap().remove(&port); } }
                            if let Some(o) = self.keys_out.lock().unwrap().clone() {
                                keys::silence(&o);   // (nothing left hanging on the old track)
                            }
                            self.apply_fm1_light();
                            self.store();
                        } else {
                            self.control_asked(a);
                        }
                    }
                }
                // Always a way back that doesn't need the bar, which hides itself.
                if !self.mirror_on {
                    let at = if in_here { area.center_bottom() - vec2(0.0, 44.0) } else { area.center() + vec2(0.0, 10.0) };
                    if ui.put(Rect::from_center_size(at, vec2(220.0, 56.0)), egui::Button::new(tr("Show mirror"))).clicked() {
                        self.mirror_on = true;
                        self.store();
                    }
                }
            } else {
                p.text(area.center(), Align2::CENTER_CENTER, "…", FontId::proportional(40.0), Color32::WHITE);
            }
            // where the bug button is (or would be, on a help page): the Wi-Fi lamp goes just below it
            self.bug_at = Some(Rect::from_min_size(egui::pos2(area.right() - 56.0, area.top() + 64.0), vec2(46.0, 46.0)));   // (as bug_button)
            self.slot_at = Some(Rect::from_min_size(egui::pos2(area.right() - 56.0, area.top() + 118.0), vec2(46.0, 46.0)));
            if !showing_help {   // (always there, so the simple view never leaves you without the bar)
                if simple && self.spectrum == spectrum::Show::Strip && self.spectrum_room(area) {
                    if let Some(rooms) = Self::spectrum_sides(area) {
                        if self.spectrum_ui(ui, &rooms) { self.spectrum_click(ctx) }
                    }
                }
                if spectrum::button(ui, area, self.spectrum_shown(area)) {
                    self.spectrum = if self.spectrum_shown(area) { spectrum::Show::Off } else if self.spectrum_room(area) { spectrum::Show::Strip } else { spectrum::Show::Big };
                    self.store();
                }
                if figure_button(ui, area, self.simple_view) {
                    self.simple_view = !self.simple_view;
                    self.store();
                }
                for (hit, edit) in [(bug_button(ui, area), false), (slot_button(ui, self.slot_at.unwrap()), true)] {
                    if hit { self.open_side(ctx, edit) }
                }
            }
        });
        if self.spectrum == spectrum::Show::Big && !showing_help {
            // the whole window; its icon stays where it was, so the same click takes it away
            let w = ctx.screen_rect();
            let (hit, off) = egui::Area::new(egui::Id::new("spectrum_big")).order(egui::Order::Tooltip).fixed_pos(w.min).show(ctx, |ui| {
                ui.painter().rect_filled(w, 0.0, LID_BG);
                let area = self.bug_at.map_or(w, |b| w.with_min_y(b.top() - 64.0));
                let hit = self.spectrum_ui(ui, &[Rect::from_min_max(egui::pos2(area.left() + 76.0, area.top() + 10.0), area.max - vec2(14.0, 14.0))]);
                (hit, spectrum::button(ui, area, true))
            }).inner;
            if off {
                self.spectrum = spectrum::Show::Off;
                self.store();
            } else if hit {
                self.spectrum_click(ctx);
            }
        }
        // The Lookout's flash: something new was plugged in (4 s, over everything)
        if let Some(f) = self.lookout.current() {
            let r = ctx.screen_rect();
            egui::Area::new(egui::Id::new("lookout flash")).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
                let p = ui.painter();
                p.rect_filled(r, 0.0, Color32::from_black_alpha(235));
                let c = r.center();
                p.text(c - vec2(0.0, 70.0), Align2::CENTER_CENTER, &f.title, FontId::proportional(56.0), Color32::from_rgb(255, 210, 31));
                p.text(c + vec2(0.0, 10.0), Align2::CENTER_CENTER, &f.name, FontId::proportional(44.0), Color32::WHITE);
                p.text(c + vec2(0.0, 75.0), Align2::CENTER_CENTER, &f.note, FontId::proportional(26.0), Color32::from_gray(180));
                ui.allocate_rect(r, egui::Sense::click());
            });
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

}

impl App {
    /// (tests: FM1_CLICKS="6:38,38;9:700,800" clicks there those seconds after the start, without the real mouse)
    #[cfg(debug_assertions)]
    fn test_clicks(ctx: &egui::Context, raw: &mut egui::RawInput) {
        static DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let Ok(list) = std::env::var("FM1_CLICKS") else { return };
        let t = START.get_or_init(Instant::now).elapsed().as_secs_f32();
        let n = DONE.load(std::sync::atomic::Ordering::Relaxed);   // (three frames for each: there, down, up)
        if let Some((at, x, y)) = list.split(';').nth(n / 3).and_then(|c| { let (at, xy) = c.split_once(':')?; let (x, y) = xy.split_once(',')?; Some((at.parse::<f32>().ok()?, x.parse().ok()?, y.parse().ok()?)) }) {
            if t >= at {
                let pos = egui::pos2(x, y);
                raw.events.push(match n % 3 {
                    0 => egui::Event::PointerMoved(pos),
                    k => egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: k == 1, modifiers: Default::default() },
                });
                DONE.store(n + 1, std::sync::atomic::Ordering::Relaxed);
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// The simple view's free sides, for the spectrum: under its icon at the left, beside the other icons at the right.
    fn spectrum_sides(area: Rect) -> Option<[Rect; 2]> {
        let screen = fit(area.with_max_y(area.max.y - 28.0).with_min_y(area.min.y + 6.0));   // (as the simple view draws it)
        let l = Rect::from_min_max(egui::pos2(area.left() + 10.0, area.top() + 78.0), egui::pos2(screen.left() - 12.0, area.bottom() - 28.0));
        let r = Rect::from_min_max(egui::pos2(screen.right() + 12.0, area.top() + 78.0), egui::pos2(area.right() - 66.0, area.bottom() - 28.0));
        (l.width() >= 130.0 && r.width() >= 110.0 && l.height() >= 150.0).then_some([l, r])
    }

    /// Whether the small spectrum has somewhere to go without making the FM-1's screen smaller.
    fn spectrum_room(&self, area: Rect) -> bool {
        if self.simple_view { self.others.is_empty() && !(self.glass_on && !self.glass_float) && Self::spectrum_sides(area).is_some() } else { self.lights_on && !self.stale() }
    }

    fn spectrum_shown(&self, area: Rect) -> bool {
        self.spectrum == spectrum::Show::Big || (self.spectrum == spectrum::Show::Strip && self.spectrum_room(area))
    }

    /// The spectrum clicked: small to big, big to small (or away, with no room for the small one).
    fn spectrum_click(&mut self, ctx: &egui::Context) {
        let area = ctx.screen_rect();
        self.spectrum = match self.spectrum {
            spectrum::Show::Strip => spectrum::Show::Big,
            _ if self.spectrum_room(area) => spectrum::Show::Strip,
            _ => spectrum::Show::Off,
        };
        self.store();
    }

    /// Whether this app hears the FM-1 (or plays a sound of its own) now.
    fn spectrum_heard(&self) -> bool {
        let fm1 = !FM1_DOWN.load(std::sync::atomic::Ordering::Relaxed) && self.sound_in.lock().unwrap().listening();
        fm1 || mellotron::recent(1).is_some()
    }

    /// Each frame while it's shown: the newest sound into the bars (the FM-1's, and the Mellotron's while it plays).
    fn spectrum_frame(&mut self, ctx: &egui::Context) {
        if self.spectrum == spectrum::Show::Off {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let mut db = { let r = self.sound_in.lock().unwrap(); if r.listening() { let (x, rate) = r.recent(8192); spectrum::levels(&x, rate) } else { spectrum::levels(&[], 0.0) } };
        if let Some((x, rate)) = mellotron::recent(8192) {
            for (a, b) in db.iter_mut().zip(spectrum::levels(&x, rate)) { *a = a.max(b) }
        }
        self.spectrum_bars.step(&db, dt);
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    /// Draws it in `rooms`; true when clicked.
    fn spectrum_ui(&self, ui: &mut egui::Ui, rooms: &[Rect]) -> bool {
        let mut hit = false;
        for (i, r) in rooms.iter().enumerate() {
            let resp = ui.interact(*r, ui.id().with(("spectrum", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            hit |= resp.clicked();
        }
        self.spectrum_bars.draw(ui.painter(), rooms, self.spectrum_heard(), self.link.is_some());
        hit
    }

    /// No FM-1 (the Lookout): what's playing, the way to plug one in, and, with no MIDI keyboard, one on the screen.
    fn lookout_screen(&mut self, ui: &mut egui::Ui, area: Rect) {
        let keyboard = self.keys.is_none();
        let top = if keyboard { area.top() + area.height() * 0.22 } else { area.center().y - 40.0 };
        let p = ui.painter().clone();
        let synths = lookout::synth_names();
        let (head, sub) = if synths.is_empty() {
            (tr("Playing the built-in AIK Piano").to_string(), tr("Plug in an FM-1 or any USB synth, or join the FM-1's Wi-Fi: it's found at once").to_string())
        } else {
            (trf("Playing {}", &[&synths.iter().map(|n| n.split(" (").next().unwrap_or(n)).collect::<Vec<_>>().join(" + ")]), tr("Plug in an FM-1 with its USB cable, or join its Wi-Fi: it's found at once").to_string())
        };
        p.text(egui::pos2(area.center().x, top), Align2::CENTER_CENTER, head, FontId::proportional(40.0), Color32::from_rgb(255, 210, 31));
        p.text(egui::pos2(area.center().x, top + 50.0), Align2::CENTER_CENTER, sub, FontId::proportional(24.0), Color32::from_gray(180));
        // as wide as its words on one line (in every language), with room between it and the AIK Piano's button
        let how = tr("How to connect an FM-1: USB or Wi-Fi  ›");
        let how_w = ui.fonts(|f| f.layout_no_wrap(how.to_string(), FontId::proportional(20.0), Color32::WHITE).size().x) + 48.0;
        let b = Rect::from_center_size(egui::pos2(area.center().x, top + 110.0), vec2(how_w.max(320.0), 48.0));
        if ui.put(b, egui::Button::new(egui::RichText::new(how).size(20.0)).wrap_mode(egui::TextWrapMode::Extend)).clicked() {
            self.plug_help = true;
        }
        // the AIK Piano's flavor: Regular, Stretched, or Rick's flavor (quarter-comma meantone) (click to change)
        let t = lookout::TUNING.load(std::sync::atomic::Ordering::Relaxed) as usize;
        let tb = Rect::from_center_size(egui::pos2(area.center().x, top + 182.0), vec2(520.0, 44.0));
        if ui.put(tb, egui::Button::new(egui::RichText::new(trf("AIK Piano: {}  ›", &[&tr(lookout::TUNINGS[t])])).size(20.0)))
            .on_hover_text(tr("Regular: today's tuning (equal temperament). Stretched: like a piano tuner leaves a real piano. Rick's flavor: quarter-comma meantone, pure major thirds, sweet in C and nearby keys. Adaptive: follows what you play, every chord pure, in every key"))
            .clicked()
        {
            lookout::TUNING.store(((t + 1) % lookout::TUNINGS.len()) as u8, std::sync::atomic::Ordering::Relaxed);
            self.store();
        }
        if keyboard {
            let kb = Rect::from_min_max(egui::pos2(area.left() + 20.0, area.bottom() - (area.height() * 0.32).max(140.0)), egui::pos2(area.right() - 20.0, area.bottom() - 16.0));
            self.screen_keyboard(ui, kb);
        } else if let Some(k) = &self.keys {
            p.text(egui::pos2(area.center().x, top + 234.0), Align2::CENTER_CENTER, trf("Keyboard: {}", &[&k.name.split(" (").next().unwrap_or(&k.name)]),
                FontId::proportional(20.0), Color32::from_gray(150));
        }
    }

    /// Two octaves (C3 to C5) to click or touch, black keys too: they play what a keyboard would.
    fn screen_keyboard(&mut self, ui: &mut egui::Ui, r: Rect) {
        const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
        const BLACK_AFTER: [bool; 7] = [true, true, false, true, true, true, false];
        let base = 48u8;
        let n_white = 15usize;
        let w = r.width() / n_white as f32;
        let white_note = |i: usize| base + 12 * (i / 7) as u8 + WHITE[i % 7];
        let resp = ui.allocate_rect(r, egui::Sense::click_and_drag());
        let note_at = |pt: Pos2| -> Option<u8> {
            if !r.contains(pt) {
                return None;
            }
            let x = pt.x - r.left();
            let i = ((x / w) as usize).min(n_white - 1);
            if pt.y < r.top() + r.height() * 0.6 {
                let inside = x - i as f32 * w;
                if inside > w * 0.7 && i < n_white - 1 && BLACK_AFTER[i % 7] {
                    return Some(white_note(i) + 1);
                }
                if inside < w * 0.3 && i > 0 && BLACK_AFTER[(i - 1) % 7] {
                    return Some(white_note(i - 1) + 1);
                }
            }
            Some(white_note(i))
        };
        let want = if resp.is_pointer_button_down_on() { resp.interact_pointer_pos().and_then(note_at) } else { None };
        if want != self.vk_note {
            if let Some(n) = self.vk_note {
                self.screen_note(&[0x80, n, 0]);
            }
            if let Some(n) = want {
                self.screen_note(&[0x90, n, 96]);
            }
            self.vk_note = want;
        }
        let p = ui.painter();
        let gold = Color32::from_rgb(255, 210, 31);
        for i in 0..n_white {
            let n = white_note(i);
            let k = Rect::from_min_max(egui::pos2(r.left() + i as f32 * w + 2.0, r.top()), egui::pos2(r.left() + (i + 1) as f32 * w - 2.0, r.bottom()));
            p.rect_filled(k, 6.0, if self.vk_note == Some(n) { gold } else { Color32::from_gray(242) });
            if n % 12 == 0 {
                p.text(egui::pos2(k.center().x, k.bottom() - 18.0), Align2::CENTER_CENTER, format!("C{}", n / 12 - 1), FontId::proportional(18.0), Color32::from_gray(96));
            }
        }
        for i in 0..n_white - 1 {
            if !BLACK_AFTER[i % 7] {
                continue;
            }
            let n = white_note(i) + 1;
            let cx = r.left() + (i + 1) as f32 * w;
            let k = Rect::from_min_max(egui::pos2(cx - w * 0.3, r.top()), egui::pos2(cx + w * 0.3, r.top() + r.height() * 0.6));
            p.rect_filled(k, 5.0, if self.vk_note == Some(n) { gold } else { Color32::from_gray(26) });
        }
    }

    /// A note from the keyboard on the screen: to the FM-1 (if linked), the synths found, or the AIK Piano; the
    /// spyglass sees it; the Mellotron plays it while it's on.
    fn screen_note(&mut self, m: &[u8]) {
        let fm1 = self.link.as_ref().map(|l| l.out.clone());
        if let Some(o) = &fm1 {
            let felucca = self.shared.lock().unwrap().firmware.as_deref().is_some_and(|f| f.starts_with("FELUCCA"));
            let _ = o.lock().unwrap().send(&screen_key_msg(m, felucca));
        }
        lookout::others(m, fm1.is_some());
        crate::mellotron::feed_keys("Screen", m);
        crate::sampler::feed(m);
        keys::hand(keys::SCREEN_KEYS, m);
        self.vk_parser.feed(m, &mut self.played.lock().unwrap());
    }

    /// A chord training question: heard on the FM-1 (or this computer's sound) like screen_note, but kept out of
    /// the spyglass, whose chord name would give the answer away.
    fn quiz_note(&mut self, m: &[u8]) {
        let fm1 = self.link.as_ref().map(|l| l.out.clone());
        if let Some(o) = &fm1 {
            let felucca = self.shared.lock().unwrap().firmware.as_deref().is_some_and(|f| f.starts_with("FELUCCA"));
            let _ = o.lock().unwrap().send(&screen_key_msg(m, felucca));
        }
        lookout::others(m, fm1.is_some());
        crate::mellotron::feed_keys("Screen", m);
    }
}

/// The on-screen keyboard's note for the FM-1. A Felucca-family firmware (SLOOP, Felucca, Skiff…) gives channel 1 to
/// track 1 and plays any channel no track owns on the SELECTED track (GLO > MIDI > OTHER), as the FM-1's own keys and
/// an outside keyboard do: there the screen keys go out on channel 16, so they follow the track picked on the FM-1.
/// Every other firmware listens on channel 1.
fn screen_key_msg(m: &[u8], felucca: bool) -> Vec<u8> {
    let mut v = m.to_vec();
    if felucca && !v.is_empty() && v[0] >= 0x80 && v[0] < 0xF0 {
        v[0] = (v[0] & 0xF0) | 15;
    }
    v
}

#[cfg(test)]
mod strip_key_tests {
    #[test]
    fn strip_keys_follow_the_octave() {
        assert_eq!(super::strip_key_note(0, 0), 53);    // F3
        assert_eq!(super::strip_key_note(26, 0), 79);   // G5, the top key
        assert_eq!(super::strip_key_note(0, -1), 41);
        assert_eq!(super::strip_key_note(0, 3), 89);
    }
}

#[cfg(test)]
mod screen_key_tests {
    #[test]
    fn felucca_keys_follow_the_selected_track() {
        assert_eq!(super::screen_key_msg(&[0x90, 60, 96], true), vec![0x9F, 60, 96]);
        assert_eq!(super::screen_key_msg(&[0x80, 60, 0], true), vec![0x8F, 60, 0]);
        assert_eq!(super::screen_key_msg(&[0x90, 60, 96], false), vec![0x90, 60, 96]);
    }
}

/// The app's own icon (FM-1 screen + spyglass). Without it eframe swaps the Dock icon for egui's "e" at launch.
fn app_icon() -> std::sync::Arc<egui::IconData> {
    // (once: the spyglass's, Chords' and Macros' windows ask for it at every frame, and unpacking it took ~10 ms each time)
    static ICON: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| std::sync::Arc::new(
        eframe::icon_data::from_png_bytes(include_bytes!("../icon/icon-1024.png")).unwrap_or_default(),
    )).clone()
}

fn main() -> eframe::Result {
    if shelf::helper() { return Ok(()); }   // (this run only listens to one instrument: shelf.rs)
    usbname::watch_unplugged(is_fm1); // (macOS can go on listing an FM-1 whose cable is out)
    wifi::start(); // the FM-1 over its own Wi-Fi network, as one more MIDI port (wifi.rs)
    // where the main window was last time (so it opens on the same screen)
    let saved: Value = settings_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if let Some(d) = dirs::config_dir() {
        i18n::set_dir(d.join(SETTINGS_DIR).join("lang"));
    }
    i18n::set(saved["language"].as_str().unwrap_or("auto"));   // the app's words: the language picked, or the computer's
    let at = saved["window_x"].as_f64().zip(saved["window_y"].as_f64()).map(|(x, y)| [x as f32, y as f32]);
    // FM1_WINDOW=x,y: open there (filming); else where it was last time
    let at = std::env::var("FM1_WINDOW").ok().and_then(|v| { let (x, y) = v.split_once(',')?; Some([x.trim().parse().ok()?, y.trim().parse().ok()?]) }).or(at);
    let mut viewport = egui::ViewportBuilder::default();
    if let Some(at) = at {
        viewport = viewport.with_position(at);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_title(std::env::var("FM1_TITLE").unwrap_or_else(|_| APP_NAME.into()))
            .with_icon(app_icon())
            .with_inner_size(std::env::var("FM1_SIZE").ok().and_then(|v| { let (w, h) = v.split_once('x')?; Some([w.parse().ok()?, h.parse().ok()?]) }).unwrap_or([1440.0, 900.0]))   // (wide, as the wooden Big Screen; FM1_SIZE=WxH to change)
            .with_min_inner_size([300.0, 340.0])
            .with_transparent(true), // (lets the floating spyglass's window be see-through)
        ..Default::default()
    };
    eframe::run_native(APP_NAME, options, Box::new(|cc| {
        #[cfg(target_os = "macos")]
        {
            reopen::install(); // a Dock click brings back the minimized window
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = cc.window_handle() {
                if let RawWindowHandle::AppKit(a) = h.as_raw() {
                    reopen::solid_main_window(a.ns_view.as_ptr()); // a clear, solid title bar
                }
            }
        }
        Ok(Box::new(App::new(cc)))
    }))
}

#[cfg(test)]
mod bright_tests {
    use super::*;

    #[test]
    fn bright_lifts_thin_text_and_leaves_filled_areas() {
        let side = 40;
        let dim_purple: u16 = (6 << 11) | (2 << 5) | 10; // a dark purple
        let mut px = vec![0u16; side * side];
        for y in 5..15 {
            px[y * side + 5] = dim_purple; // a one-pixel stroke on black
        }
        for y in 20..38 {
            for x in 20..38 {
                px[y * side + x] = dim_purple; // a filled block
            }
        }
        let out = Look::Bright.paint_all(&px, side);
        let colour = Look::Color.paint(dim_purple);
        assert_ne!(out[10 * side + 5], colour, "the stroke is lifted");
        assert_eq!(out[29 * side + 29], colour, "the block's inside keeps its colour");
        assert_eq!(out[20 * side + 20], colour, "and so does its corner");
        assert_eq!(out[0], Look::Color.paint(0), "black stays black");
    }
}


/// The FM-1 screen's four brightness stops, in 16ths of its light: 12, 25, 50, 100% (each half the next).
const SCREEN_STOPS: [u8; 4] = [2, 4, 8, 16];

/// "Match the FM-1": the backlight lit `level` of 16 is that much of the light, so the picture's sRGB values scale by
/// its 1/2.2 power (16 white, 8 about 73%, 4 about 53%).
fn screen_tint(level: u8) -> Color32 {
    let g = ((level.clamp(1, 16) as f32 / 16.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    Color32::from_gray(g)
}

#[cfg(test)]
mod tint_tests {
    #[test]
    fn full_is_white_and_dimmer_is_darker() {
        assert_eq!(super::screen_tint(16), super::Color32::WHITE);
        assert!(super::screen_tint(8).r() < 200 && super::screen_tint(4).r() < super::screen_tint(8).r());
    }
}

#[cfg(test)]
mod bright_near_black_tests {
    use super::*;

    #[test]
    fn bright_keeps_near_black_dark_and_still_lifts_dark_text() {
        // PERF-1's filter graph fill (0,8,8) and its grid (11,16,21) stay dark
        for c in [0x0041u16, 0x0882] {
            let p = Look::Bright.paint(c);
            assert!(p.r() < 40 && p.g() < 40 && p.b() < 40, "{c:#06x} -> {p:?}");
        }
        // a dark purple on black (40,0,60) is still lifted to be read
        let p = Look::Bright.paint(0x2807);
        assert!(p.r() > 150 && p.b() > 150, "{p:?}");
        // a whole PERF-1 graph: none of it turns light grey
        let px = vec![0x0041u16; 240 * 240];
        assert!(Look::Bright.paint_all(&px, 240).iter().all(|p| p.r() < 40 && p.g() < 40));
    }
}

/// Each guitar's button tip.
const GUITAR_TIPS: [&str; guitar::KINDS] = [
    "Jimmy, in the style of Jimi Hendrix: a Fuzz Face, the Octavia an octave up, the Uni-Vibe's swirl and a wah that opens with each note, into a loud stack",
    "Carlos, in the style of Carlos Santana: long singing sustain, a warm cascading tube amp, a half-open wah that makes it sing, a long echo",
    "Jeff, in the style of Jeff Beck: a biting crunch, notes that scoop up to pitch and shimmer with the whammy bar, a touch of echo",
    "George, in the style of George Harrison: a chiming 12-string, clean and squeezed, the octave strings ringing",
    "Keith, in the style of Keith Richards: a raw, dry crunch with a twangy bite, for riffs",
    "Page, in the style of Jimmy Page: a big guitar into a cranked stack, a tape echo behind it, a big room",
    "Edge, in the style of U2's The Edge: ringing, lightly driven notes multiplied by a dotted-eighth echo, a wide room",
    "Buddy, in the style of Buddy Holly: a bright, twangy guitar into a small amp just breaking up, a short slapback",
    "Chuck, in the style of Chuck Berry: a warm hollow-body into a small amp pushed into a growl, a slapback, a room",
    "Eric, in the style of Eric Clapton: the woman tone, a cranked amp with the tone knob rolled back, smooth and singing",
    "Stevie, in the style of Stevie Ray Vaughan: an overdrive pedal into a loud amp, a fat midrange, spring reverb, a spinning speaker",
    "Segovia, in the style of Andrés Segovia: a classical nylon-string guitar, warm, each note plucked and dying away, in a concert hall",
    "B.B., in the style of B.B. King (the baker's dozen): stinging, singing notes and a wide finger vibrato that grows on every held note",
    "Pete, in the style of Pete Townshend: big ringing power chords from a loud stack, and held notes that bloom into feedback",
];

/// Each guitar's four sliders: (name, tip).
const GUITAR_SLIDERS: [[(&str, &str); 4]; guitar::KINDS] = [
    [("Fuzz", "The fuzz: how hard the notes are driven"), ("Octavia", "An octave up, folded out of each note"), ("Vibe", "A slow, throbbing swirl"), ("Wah", "A wah that opens with every note")],
    [("Drive", "The tube amp: how hard it's driven"), ("Sustain", "How long the notes sing"), ("Sing", "A half-open wah: the singing, vocal tone"), ("Echo", "A long echo behind the notes")],
    [("Crunch", "The amp's bite"), ("Bar", "The whammy bar: notes scoop up to pitch and shimmer"), ("Bite", "The top end's edge"), ("Echo", "A touch of echo")],
    [("Jangle", "The 12-string: octave strings ringing with each note"), ("Chime", "The bright, chiming top"), ("Squeeze", "The compressor: every note even and ringing"), ("Echo", "A short echo")],
    [("Dirt", "The amp's raw crunch"), ("Twang", "The twangy top"), ("Bite", "The midrange that cuts through"), ("Room", "A room around the sound")],
    [("Drive", "The cranked stack"), ("Echoplex", "The tape echo behind the notes"), ("Room", "A room around the sound"), ("Tone", "The guitar's tone knob: dark to bright")],
    [("Drive", "Just a little hair on the notes"), ("Echo", "The dotted-eighth echo: each note becomes a rhythm"), ("Repeats", "How many times the echo comes back"), ("Room", "A room around the sound")],
    [("Twang", "The twangy top"), ("Grit", "A small amp just breaking up"), ("Slap", "The short slapback echo"), ("Room", "A room around the sound")],
    [("Drive", "A small amp pushed into a growl"), ("Warm", "The hollow body's warmth"), ("Slap", "The short slapback echo"), ("Room", "A room around the sound")],
    [("Drive", "The cranked amp"), ("Woman", "The tone knob rolled back: the woman tone"), ("Sustain", "How long the notes sing"), ("Room", "A room around the sound")],
    [("Screamer", "The overdrive pedal into a loud amp"), ("Fat", "The fat midrange"), ("Vibratone", "A spinning speaker's swirl"), ("Spring", "Spring reverb")],
    [("Warmth", "Dark and warm, or bright"), ("Body", "The wooden body's resonance"), ("Pluck", "How fast each plucked note dies away"), ("Hall", "The concert hall")],
    [("Sting", "The stinging bite of each note"), ("Vibrato", "The finger vibrato that grows on held notes"), ("Lucille", "The midrange voice"), ("Room", "A room around the sound")],
    [("Crunch", "The loud stack's crunch"), ("Power", "Big, squeezed chords that ring on"), ("Feedback", "Held notes bloom into feedback"), ("Room", "A room around the sound")],
];

#[cfg(test)]
mod mute_tests {
    use super::*;

    #[test]
    fn mute_goes_the_way_the_firmware_allows() {
        assert_eq!(mute_way(false, false, true), MuteWay::Master, "our Big Screen builds");
        assert_eq!(mute_way(false, true, true), MuteWay::Shrub);
        assert_eq!(mute_way(true, false, true), MuteWay::None, "an fm1-base mirror without op 7: MASTER would silence USB too");
        assert_eq!(mute_way(false, false, false), MuteWay::None);
    }
}
