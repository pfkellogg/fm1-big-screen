//! Say what's clicked and turned (the user's ask 2026-12-23, for demos): with Speak on, every button clicked and knob
//! turned on the Big Screen goes gold for a moment and is said: "Glow clicked", "Algorithm, right, 1 click". A knob's
//! clicks in a row are added up and said once it stops. Said in Heart's voice (Kokoro af_heart) from recorded clips
//! when they're there (FM1_VOICE_CLIPS, else the settings folder's "voice"), else in the computer's voice.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// On while Speak is (main.rs sets it each frame).
pub static ON: AtomicBool = AtomicBool::new(false);
/// How long a clicked button or turned knob stays gold.
const GOLD_FOR: Duration = Duration::from_millis(900);
/// A knob still this long has stopped: its clicks are said.
const STILL: Duration = Duration::from_millis(450);

const BUTTON_WORDS: [&str; 14] = ["Octave down", "Octave up", "F X", "S E L", "Envelope", "L F O", "Edit", "Glow", "Home", "Save", "Arp", "Sequencer", "Play", "Record"];
const KNOB_WORDS: [&str; 8] = ["Select", "Algorithm", "Knob 1", "Knob 2", "Knob 3", "Knob 4", "Presets", "Master"];
const MASTER: usize = 7;

/// ids gold until when: buttons 0..14, knobs 100 + knob.
static GOLD: Mutex<Vec<(u16, Instant)>> = Mutex::new(Vec::new());
/// Each knob's clicks not said yet, and when it last moved.
static PENDING: Mutex<[(i32, Option<Instant>); 8]> = Mutex::new([(0, None); 8]);

fn gild(id: u16) {
    let mut g = GOLD.lock().unwrap();
    g.retain(|&(i, _)| i != id);
    g.push((id, Instant::now() + GOLD_FOR));
}
/// Gold now? (and anything still gold: the caller repaints)
pub fn gold(id: u16) -> bool {
    let now = Instant::now();
    let mut g = GOLD.lock().unwrap();
    g.retain(|&(_, t)| t > now);
    g.iter().any(|&(i, _)| i == id)
}
pub fn any_gold() -> bool {
    !GOLD.lock().unwrap().is_empty()
}

/// A button clicked on the Big Screen.
pub fn pressed(id: u8) {
    if !ON.load(Ordering::Relaxed) || id as usize >= BUTTON_WORDS.len() {
        return;
    }
    gild(id as u16);
    say(&[format!("b_{id}")], &format!("{} clicked", BUTTON_WORDS[id as usize]));
}

/// A knob turned on the Big Screen (MASTER: + up, - down).
pub fn turned(knob: usize, clicks: i32) {
    if !ON.load(Ordering::Relaxed) || knob >= KNOB_WORDS.len() || clicks == 0 {
        return;
    }
    gild(100 + knob as u16);
    let mut p = PENDING.lock().unwrap();
    let (n, at) = &mut p[knob];
    if knob == MASTER && n.signum() != clicks.signum() {
        *n = 0;
    }
    *n += clicks;
    *at = Some(Instant::now());
}

/// Each frame: the knobs that have stopped are said. True while something is waiting (repaint soon).
pub fn tick() -> bool {
    let mut p = PENDING.lock().unwrap();
    let mut waiting = false;
    for (k, (n, at)) in p.iter_mut().enumerate() {
        let Some(t) = *at else { continue };
        if t.elapsed() < STILL {
            waiting = true;
            continue;
        }
        let c = *n;
        *n = 0;
        *at = None;
        if c == 0 {
            continue;
        }
        if k == MASTER {
            let up = c > 0;
            say(&[if up { "master_up" } else { "master_down" }.to_string()], if up { "Master up" } else { "Master down" });
        } else {
            let (dir, m) = (if c > 0 { "right" } else { "left" }, c.unsigned_abs().min(20));
            say(&[format!("k_{k}"), dir.to_string(), format!("c_{m}")],
                &format!("{}, {dir}, {m} {}", KNOB_WORDS[k], if m == 1 { "click" } else { "clicks" }));
        }
    }
    waiting || any_gold()
}

fn clips_dir() -> Option<PathBuf> {
    std::env::var_os("FM1_VOICE_CLIPS").map(PathBuf::from)
        .or_else(|| Some(dirs::config_dir()?.join(crate::SETTINGS_DIR).join("voice")))
        .filter(|d| d.join("b_0.wav").is_file())
}

/// Says it: the clips one after another (Heart's voice), else `text` in the computer's voice. One at a time, in order.
fn say(clips: &[String], text: &str) {
    static Q: OnceLock<Sender<(Vec<PathBuf>, String)>> = OnceLock::new();
    let tx = Q.get_or_init(|| {
        let (tx, rx) = channel::<(Vec<PathBuf>, String)>();
        std::thread::spawn(move || {
            for (files, text) in rx {
                if files.is_empty() || !files.iter().all(|f| f.is_file()) {
                    crate::speak::say(&text);
                    continue;
                }
                for f in files {
                    #[cfg(target_os = "macos")]
                    let _ = std::process::Command::new("afplay").arg(&f).status();
                    #[cfg(not(target_os = "macos"))]
                    { let _ = &f; crate::speak::say(&text); break; }
                }
            }
        });
        tx
    });
    let files = clips_dir().map(|d| clips.iter().map(|c| d.join(format!("{c}.wav"))).collect()).unwrap_or_default();
    let _ = tx.send((files, text.to_string()));
}

// ---------------------------------------------------------------- the demo's pointer (filming)
/// Where each control was drawn last frame (ids as GOLD's), for the demo's pointer to go to.
static SPOTS: Mutex<Vec<(u16, eframe::egui::Pos2)>> = Mutex::new(Vec::new());
pub fn spot(id: u16, at: eframe::egui::Pos2) {
    let mut s = SPOTS.lock().unwrap();
    match s.iter_mut().find(|(i, _)| *i == id) {
        Some(e) => e.1 = at,
        None => s.push((id, at)),
    }
}
pub fn spot_of(id: u16) -> Option<eframe::egui::Pos2> {
    SPOTS.lock().unwrap().iter().find(|(i, _)| *i == id).map(|e| e.1)
}

/// A pretend mouse pointer drawn over the window (the user: "pretend I am clicking them"): it glides to a control,
/// then the control is clicked or turned.
pub struct Pointer {
    pub at: eframe::egui::Pos2,
    from: eframe::egui::Pos2,
    to: eframe::egui::Pos2,
    since: Instant,
    pub clicked: Option<Instant>,
}
pub const GLIDE: Duration = Duration::from_millis(650);
impl Pointer {
    pub fn new(at: eframe::egui::Pos2) -> Self {
        Pointer { at, from: at, to: at, since: Instant::now() - GLIDE, clicked: None }
    }
    pub fn go(&mut self, to: eframe::egui::Pos2) {
        self.from = self.at;
        self.to = to;
        self.since = Instant::now();
    }
    /// Moves it on; true once it's there.
    pub fn step(&mut self) -> bool {
        let t = (self.since.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.0);
        let e = t * t * (3.0 - 2.0 * t);   // (eases in and out, as a hand does)
        self.at = self.from + (self.to - self.from) * e;
        t >= 1.0
    }
    pub fn draw(&self, p: &eframe::egui::Painter) {
        use eframe::egui::{vec2, Color32, Shape, Stroke};
        if let Some(c) = self.clicked.filter(|c| c.elapsed() < Duration::from_millis(500)) {
            let k = c.elapsed().as_secs_f32() / 0.5;
            p.circle_stroke(self.at, 10.0 + 22.0 * k, Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(245, 184, 61, (255.0 * (1.0 - k)) as u8)));
        }
        let a = self.at;
        let pts = vec![a, a + vec2(0.0, 26.0), a + vec2(6.5, 20.0), a + vec2(11.0, 30.0), a + vec2(15.0, 28.0), a + vec2(10.5, 18.5), a + vec2(19.0, 18.5)];
        p.add(Shape::convex_polygon(pts.clone(), Color32::WHITE, Stroke::NONE));
        p.add(Shape::closed_line(pts, Stroke::new(1.6_f32, Color32::BLACK)));
    }
}
