//! The Music Spectrum Display: the FM-1's real sound (its USB sound, scope.rs) as bars, low notes on the left and high
//! ones on the right, each as tall as it's loud. It takes the room of the keys at the foot, so the FM-1's screen stays
//! as big as it was; a click on it makes it fill the window, another click makes it small again.

use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect};

use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Show {
    #[default]
    Off,
    /// In the keys' room (in the simple view: in the room at the sides of the FM-1's screen).
    Strip,
    /// The whole window.
    Big,
}

impl Show {
    pub fn key(self) -> u64 { self as u64 }
    pub fn from_key(k: u64) -> Show { match k { 1 => Show::Strip, 2 => Show::Big, _ => Show::Off } }
}

const BARS: usize = 48;
const LOW: f32 = 30.0;
const HIGH: f32 = 16000.0;
/// How far down the bars show, below the loudest of the last seconds.
const RANGE: f32 = 54.0;
/// Quieter than this (dB) is silence: the line's hiss draws nothing.
const HUSH: f32 = -78.0;

/// Where bar `i` starts (Hz): even steps to the ear, as on a piano.
fn edge(i: usize) -> f32 {
    LOW * (HIGH / LOW).powf(i as f32 / BARS as f32)
}

/// Each bar's loudest frequency in dB (a full sine is 0), from the last 8192 samples: long for the lows, so near notes
/// stand apart; the newest 2048 for the highs, so a drum jumps at once.
pub fn levels(x: &[f32], rate: f32) -> [f32; BARS] {
    let power = |n: usize| -> Vec<f32> {
        let part = &x[x.len() - n..];
        let mut re: Vec<f32> = part.iter().enumerate()
            .map(|(i, s)| s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
        let mut im = vec![0.0; n];
        crate::unleash::fft(&mut re, &mut im, false);
        (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt() * 4.0 / n as f32).collect()
    };
    let mut out = [-120.0; BARS];
    if x.len() < 8192 || rate <= 0.0 {
        return out;
    }
    let (long, short) = (power(8192), power(2048));
    for (i, o) in out.iter_mut().enumerate() {
        let (a, b) = (edge(i), edge(i + 1));
        let (s, n) = if a < 1200.0 { (&long, 8192.0) } else { (&short, 2048.0) };
        let (a, b) = (a / rate * n, b / rate * n);
        let (k0, k1) = (a.ceil() as usize, (b.ceil() as usize).min(s.len()));
        // (a bar narrower than the FFT's steps takes the nearest one, a little less for being off it)
        let top = if k0 < k1 { s[k0..k1].iter().fold(0.0f32, |m, v| m.max(*v)) } else { s.get(((a + b) / 2.0).round() as usize).copied().unwrap_or(0.0) };
        *o = 20.0 * top.max(1e-6).log10();
    }
    out
}

pub struct Spectrum {
    /// Each bar's height now, and its mark's (the highest of the last moments), 0..1.
    bars: [f32; BARS],
    marks: [f32; BARS],
    /// The loudest of the last seconds, in dB: the top of the display, so a quiet sound fills it too.
    top: f32,
}

impl Default for Spectrum {
    fn default() -> Self { Spectrum { bars: [0.0; BARS], marks: [0.0; BARS], top: -30.0 } }
}

impl Spectrum {
    /// One frame: up at once, down smoothly.
    pub fn step(&mut self, db: &[f32; BARS], dt: f32) {
        let loud = db.iter().fold(-120.0f32, |m, v| m.max(*v));
        self.top = if loud > self.top { loud } else { (self.top - 3.0 * dt).max(loud).max(-50.0) };
        for i in 0..BARS {
            let h = if db[i] < HUSH { 0.0 } else { ((db[i] - self.top + RANGE) / RANGE).clamp(0.0, 1.0) };
            self.bars[i] = if h > self.bars[i] { h } else { (self.bars[i] - 1.6 * dt).max(h) };
            self.marks[i] = (self.marks[i] - 0.35 * dt).max(self.bars[i]);
        }
    }

    pub fn moving(&self) -> bool {
        self.marks.iter().any(|m| *m > 0.0)
    }

    /// The bars across `rooms`, left to right (two rooms: the lows in the first, the highs in the second).
    pub fn draw(&self, p: &egui::Painter, rooms: &[Rect], heard: bool, plugged: bool) {
        let each = BARS / rooms.len().max(1);
        for (n, r) in rooms.iter().enumerate() {
            p.rect_filled(*r, 14.0, Color32::from_rgb(0x08, 0x08, 0x0a));
            p.rect_stroke(*r, 14.0, egui::Stroke::new(2.0_f32, Color32::from_rgb(0x4a, 0x4c, 0x54)), egui::StrokeKind::Inside);
            let size = (r.height() * 0.13).clamp(18.0, 34.0).min(r.width() * 0.09).max(12.0);
            let inside = Rect::from_min_max(r.min + vec2(16.0, 10.0), r.max - vec2(16.0, size + 12.0));
            let w = inside.width() / each as f32;
            for k in 0..each {
                let i = n * each + k;
                let x = inside.left() + k as f32 * w;
                let ink = colour(i as f32 / (BARS - 1) as f32);
                let at = |h: f32, tall: f32| Rect::from_min_max(egui::pos2(x + w * 0.12, inside.bottom() - h), egui::pos2(x + w * 0.88, inside.bottom() - h + tall));
                let h = self.bars[i] * inside.height();
                p.rect_filled(at(h.max(3.0), h.max(3.0)), 2.0, if h < 3.0 { ink.gamma_multiply(0.35) } else { ink });
                let m = self.marks[i] * inside.height();
                if m > 4.0 {
                    p.rect_filled(at(m, 3.0), 1.0, Color32::WHITE);
                }
            }
            let y = r.bottom() - size / 2.0 - 7.0;
            let names: &[(f32, &str)] = match (rooms.len(), n) {
                (1, _) => &[(0.15, "Low notes"), (0.5, "Middle"), (0.85, "High notes")],
                (_, 0) => &[(0.5, "Low notes")],
                _ => &[(0.5, "High notes")],
            };
            for (at, name) in names {
                p.text(egui::pos2(r.left() + r.width() * at, y), Align2::CENTER_CENTER, tr(name), FontId::proportional(size), colour((n as f32 + at) / rooms.len() as f32));
            }
        }
        if !heard {
            if let Some(r) = rooms.first() {
                let words = if plugged { tr("No sound comes from the FM-1 over USB") } else { tr("Plug in the FM-1 with its USB cable to see its sound") };
                let whole = rooms.iter().fold(*r, |a, b| a.union(*b));
                let r = if rooms.len() > 1 { *r } else { whole };
                let job = egui::text::LayoutJob::simple(words.to_string(), FontId::proportional((r.height() * 0.2).clamp(16.0, 30.0)), Color32::WHITE, r.width() - 40.0);
                let g = p.layout_job(job);
                p.galley(r.center() - g.size() / 2.0 - vec2(0.0, 8.0), g, Color32::WHITE);
            }
        }
    }
}

/// Red for the lows, through yellow and green, to blue and violet for the highs.
fn colour(t: f32) -> Color32 {
    egui::ecolor::Hsva::new(t.clamp(0.0, 1.0) * 0.76, 0.9, 1.0, 1.0).into()
}

/// The Spectrum icon, at the top left of the big screen: coloured bars. True when clicked.
pub fn button(ui: &mut egui::Ui, area: Rect, on: bool) -> bool {
    let r = Rect::from_min_size(egui::pos2(area.left() + 10.0, area.top() + 10.0), vec2(56.0, 56.0));
    let resp = ui.interact(r, ui.id().with("spectrum_button"), egui::Sense::click())
        .on_hover_text(if on { tr("Hide the music spectrum") } else { tr("Music spectrum: the FM-1's sound as moving bars, low notes on the left, high notes on the right. Click the bars to make them big") });
    let p = ui.painter();
    p.rect_filled(r, 12.0, if resp.hovered() { Color32::from_rgb(0x36, 0x38, 0x3f) } else { Color32::from_rgb(0x23, 0x25, 0x2a) });
    p.rect_stroke(r, 12.0, egui::Stroke::new(if on { 3.0_f32 } else { 1.5 }, Color32::from_rgb(0xf5, 0xd7, 0x6e)), egui::StrokeKind::Inside);
    let foot = r.bottom() - 19.0;
    for (i, h) in [14.0, 25.0, 19.0, 28.0, 16.0, 9.0].into_iter().enumerate() {
        let x = r.center().x + (i as f32 - 2.5) * 6.8;
        p.rect_filled(Rect::from_min_max(egui::pos2(x - 2.5, foot - h), egui::pos2(x + 2.5, foot)), 1.0, colour(i as f32 / 5.0));
    }
    let word = tr("Spectrum");
    let mut size = 11.0;
    while size > 7.0 && ui.fonts(|f| f.layout_no_wrap(word.to_string(), FontId::proportional(size), Color32::WHITE).size().x) > 50.0 { size -= 0.5; }
    ui.painter().text(egui::pos2(r.center().x, r.bottom() - 10.0), Align2::CENTER_CENTER, word, FontId::proportional(size), Color32::from_rgb(0xf5, 0xd7, 0x6e));
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amp: f32, rate: f32) -> Vec<f32> {
        (0..8192).map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / rate).sin()).collect()
    }

    #[test]
    fn a_note_stands_in_its_own_bar() {
        for rate in [44100.0, 48000.0] {
            for hz in [41.2, 65.4, 110.0, 261.6, 440.0, 1318.5, 4186.0, 9000.0] {
                let db = levels(&sine(hz, 0.5, rate), rate);
                let best = (0..BARS).max_by(|a, b| db[*a].total_cmp(&db[*b])).unwrap();
                let want = (0..BARS).find(|i| hz >= edge(*i) && hz < edge(*i + 1)).unwrap();
                assert!(best.abs_diff(want) <= 1, "{hz} Hz at {rate}: bar {best}, not {want}");
                assert!((db[best] + 6.0).abs() < 2.5, "{hz} Hz: {} dB", db[best]);
            }
        }
    }

    #[test]
    fn silence_draws_nothing_and_a_quiet_sound_still_shows() {
        let mut s = Spectrum::default();
        s.step(&levels(&vec![0.0; 8192], 48000.0), 0.03);
        assert!(!s.moving());
        s.step(&levels(&sine(440.0, 0.00005, 48000.0), 48000.0), 0.03);   // (-86 dB: hiss)
        assert!(!s.moving());
        for _ in 0..400 { s.step(&levels(&sine(440.0, 0.01, 48000.0), 48000.0), 0.03) }
        assert!(s.bars.iter().fold(0.0f32, |m, v| m.max(*v)) > 0.9, "a quiet sound fills the display after a while");
    }

    #[test]
    fn the_bars_fall_when_the_sound_stops() {
        let mut s = Spectrum::default();
        s.step(&levels(&sine(440.0, 0.5, 48000.0), 48000.0), 0.03);
        assert!(s.moving());
        for _ in 0..200 { s.step(&[-120.0; BARS], 0.03) }
        assert!(!s.moving());
    }
}
