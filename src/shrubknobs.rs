//! SHRUB's four big knobs at once. SHRUB sends its picture round and round, close to 5 seconds a lap, so a knob turned
//! from this app stood still on the Big Screen until the lap came by. Here the app knows which page is on the picture
//! (the labels under the knobs, the page's name, the preset number: shrubknobs.json, made from SHRUB V2.84's own pages in
//! an emulator), reads where the knob points, sends the new value as the knob's own MIDI CC, which SHRUB takes on any
//! page, and draws the knob there right away, its place in % under it, until SHRUB's picture says the same.
//! A knob with no CC of its own (WARP, MIX...), or a page not known, turns by remote clicks as before.

use crate::knobs;
use crate::screen::{rgb, SIZE};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

struct Knob { label: Vec<u8>, cc: u8, named: bool }
struct Page { id: String, head: Vec<u8>, knobs: Vec<Knob> }
struct Known { pages: Vec<Page>, nums: Vec<Vec<u8>> }

fn known() -> &'static Known {
    static K: OnceLock<Known> = OnceLock::new();
    K.get_or_init(|| {
        let hex = |v: &serde_json::Value| -> Vec<u8> { v.as_str().unwrap_or("").chars().map(|c| c.to_digit(16).unwrap_or(0) as u8).collect() };
        let j: serde_json::Value = serde_json::from_str(include_str!("shrubknobs.json")).expect("shrubknobs.json");
        let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
        Known {
            pages: list(&j["pages"]).iter().map(|p| Page {
                id: p[0].as_str().unwrap_or("").into(),
                head: hex(&p[1]),
                knobs: list(&p[2]).iter().map(|k| Knob { label: hex(&k[0]), cc: k[1].as_u64().unwrap_or(0) as u8, named: k[2] == 1 }).collect(),
            }).collect(),
            nums: list(&j["nums"]).iter().map(hex).collect(),
        }
    })
}

fn lum(px: &[u16], x: usize, y: usize) -> u8 {
    let [r, g, b] = rgb(px[y * SIZE + x]);
    r.max(g).max(b)
}

/// The lit pixels of a box, 4 to a digit.
fn bits(px: &[u16], x0: usize, y0: usize, w: usize, h: usize, over: u8) -> Vec<u8> {
    let (mut out, mut v, mut n) = (Vec::with_capacity(w * h / 4), 0u8, 0);
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            v = v << 1 | (lum(px, x, y) > over) as u8;
            n += 1;
            if n == 4 {
                out.push(v);
                (v, n) = (0, 0);
            }
        }
    }
    out
}
fn apart(a: &[u8], b: &[u8]) -> u32 {
    if a.len() != b.len() { return u32::MAX }
    a.iter().zip(b).map(|(a, b)| (a ^ b).count_ones()).sum()
}
fn label(px: &[u16], n: usize) -> Vec<u8> { bits(px, n * 60, 207, 60, 15, 100) }

/// The preset number HOME shows, 1 to 128.
fn slot(px: &[u16]) -> Option<usize> {
    let b = bits(px, 6, 26, 32, 13, 110);
    let mut d: Vec<(u32, usize)> = known().nums.iter().enumerate().map(|(i, n)| (apart(&b, n), i + 1)).collect();
    d.sort_unstable();
    (d.len() > 1 && d[0].0 <= 3 && d[1].0 > d[0].0).then(|| d[0].1)
}

/// The page on the picture, and the CC of each of its knobs (0: none).
fn page(px: &[u16]) -> Option<(&'static str, [u8; 4])> {
    if px.len() < SIZE * SIZE { return None }
    let labels: [Vec<u8>; 4] = std::array::from_fn(|n| label(px, n));
    let (head, home) = (bits(px, 6, 3, 88, 16, 110), slot(px).is_some());
    let mut best: Option<(u32, &Page)> = None;
    for g in &known().pages {
        let headed = if g.id == "HOME" { home } else { apart(&head, &g.head) <= 8 };
        if !headed { continue }
        let d = g.knobs.iter().zip(&labels).map(|(k, l)| apart(l, &k.label)).max().unwrap_or(u32::MAX);
        if d <= 10 && best.is_none_or(|(b, _)| d < b) { best = Some((d, g)) }
    }
    if let Some((_, g)) = best {
        return Some((&g.id, std::array::from_fn(|n| g.knobs[n].cc)));
    }
    // HOME's other knobs are the four macros, under names of the sound's own
    let other = labels.iter().enumerate().any(|(n, l)| known().pages.iter().any(|g| g.knobs[n].named && apart(l, &g.knobs[n].label) <= 10));
    (home && !other && (0..4).all(|n| value(px, n).is_some())).then_some(("MACROS", [16, 17, 18, 19]))
}

/// Where knob `n` of the picture points, 0 to 127.
fn value(px: &[u16], n: usize) -> Option<u8> {
    let (cx, cy) = (30 + 60 * n as i32, 180i32);
    let mut cap = vec![];
    let mut ring = vec![];
    for y in cy - 17..=cy + 17 {
        for x in cx - 17..=cx + 17 {
            let d2 = (x - cx).pow(2) + (y - cy).pow(2);
            if d2 < 81 { cap.push(lum(px, x as usize, y as usize)) }
            else if (256..289).contains(&d2) && y <= cy + 8 { ring.push(lum(px, x as usize, y as usize)) }
        }
    }
    cap.sort_unstable();
    ring.sort_unstable();
    let (c, r) = (cap[cap.len() / 2] as i32, ring[ring.len() / 2] as i32);
    if c < 50 || !(20..=48).contains(&r) || c < r + 12 { return None }
    let over = (c + 38).max(170.min(c + 70));
    let (mut sx, mut sy, mut lit) = (0, 0, 0);
    for y in cy - 13..=cy + 13 {
        for x in cx - 13..=cx + 13 {
            if (x - cx).pow(2) + (y - cy).pow(2) < 196 && lum(px, x as usize, y as usize) as i32 > over {
                (sx, sy, lit) = (sx + x - cx, sy + y - cy, lit + 1);
            }
        }
    }
    (lit >= 5).then(|| (((sx as f32).atan2(-sy as f32).to_degrees() + 135.0) / 270.0 * 127.0).round().clamp(0.0, 127.0) as u8)
}

#[derive(Default)]
pub struct ShrubKnobs {
    /// The knobs turned from here and not yet so on SHRUB's picture: the value sent, and when.
    turned: [Option<(u8, Instant)>; 4],
    page: &'static str,
    /// The macros' page has no names to know it by: believed once the picture has been round (a lap is under 5 s).
    macros_since: Option<Instant>,
}

impl ShrubKnobs {
    /// A remote turn of KNOB 1 to 4 as the CC that does the same on the page shown, or None: send the turn itself.
    pub fn instead(&mut self, px: &[u16], m: &[u8]) -> Option<[u8; 3]> {
        if m.len() != 8 || m[..5] != [0xF0, 0x7D, b'F', b'S', 4] || !(2..=5).contains(&m[5]) { return None }
        let (n, clicks) = (m[5] as usize - 2, if m[6] >= 64 { m[6] as i32 - 128 } else { m[6] as i32 });
        let (id, cc) = self.look(px)?;
        if cc[n] == 0 { return None }
        if id == "MACROS" && self.macros_since.is_none_or(|t| t.elapsed() < Duration::from_secs(6)) { return None }
        let from = match self.turned[n] { Some((v, _)) => v, None => value(px, n)? };
        let v = (from as i32 + clicks).clamp(0, 127) as u8;
        self.turned[n] = Some((v, Instant::now()));
        Some([0xB0, cc[n], v])
    }

    fn look(&mut self, px: &[u16]) -> Option<(&'static str, [u8; 4])> {
        let p = page(px);
        let id = p.map_or("", |p| p.0);
        if id == "MACROS" { self.macros_since.get_or_insert_with(Instant::now); } else { self.macros_since = None }
        if !id.is_empty() && id != self.page {
            self.page = id;
            self.turned = [None; 4];
        }
        p
    }

    /// Draws the knobs turned from here over the picture (at `r`), each until SHRUB's picture says the same.
    pub fn draw(&mut self, ui: &egui::Ui, px: &[u16], r: Rect) {
        if self.turned.iter().all(Option::is_none) && self.macros_since.is_none() && !self.home_like(px) { return }
        self.look(px);
        for n in 0..4 {
            let Some((v, at)) = self.turned[n] else { continue };
            let age = at.elapsed();
            if age > Duration::from_secs(12) || age > Duration::from_millis(1200) && value(px, n).is_some_and(|s| s.abs_diff(v) <= 4) {
                self.turned[n] = None;
                continue;
            }
            knob(ui.painter(), px, r, n, v);
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    fn home_like(&self, px: &[u16]) -> bool { px.len() >= SIZE * SIZE && slot(px).is_some() }
}

/// The colour of knob `n`'s ring: its most colourful pixel, inside the blue ring SHRUB puts round a knob that something
/// else moves too (an LFO, an envelope). A knob at its lowest has no ring to see: then as the other knobs'.
fn ring_colour(px: &[u16], n: usize) -> Color32 {
    let of = |n: usize| {
        let (cx, cy) = (30 + 60 * n as i32, 180i32);
        let (mut most, mut col) = (60, None);
        for y in cy - 22..=cy + 18 {
            for x in cx - 22..=cx + 22 {
                if (400..=484).contains(&((x - cx).pow(2) + (y - cy).pow(2))) {
                    let [a, b, d] = rgb(px[y as usize * SIZE + x as usize]);
                    let s = a.max(b).max(d) - a.min(b).min(d);
                    if s > most && !(d > 200 && a < 90) { (most, col) = (s, Some(Color32::from_rgb(a, b, d))) }
                }
            }
        }
        col
    };
    of(n).or_else(|| (0..4).find_map(of)).unwrap_or(Color32::from_rgb(0xd0, 0x58, 0x80))
}

/// Knob `n` at `v`, as SHRUB draws it, over the picture at `r`.
fn knob(p: &egui::Painter, px: &[u16], r: Rect, n: usize, v: u8) {
    let u = r.width() / SIZE as f32;
    let (cx, cy) = (30 + 60 * n as i32, 180i32);
    let c = r.min + vec2(cx as f32, cy as f32) * u;
    let col = ring_colour(px, n);
    let sweep = 135f32.to_radians();
    let at = -sweep + v as f32 / 127.0 * 2.0 * sweep;
    let on = |a: f32, rad: f32| -> Pos2 { c + vec2(a.sin(), -a.cos()) * rad * u };
    let arc = |from: f32, to: f32, rad: f32| -> Vec<Pos2> { (0..=48).map(|j| on(from + (to - from) * j as f32 / 48.0, rad)).collect() };
    p.add(Shape::line(arc(-sweep - 0.08, sweep + 0.08, 20.5), Stroke::new(6.0 * u, Color32::from_rgb(0x15, 0x17, 0x1b))));
    if v > 0 { p.add(Shape::line(arc(-sweep, at, 21.5), Stroke::new(2.5 * u, col))); }
    p.circle_filled(c, 14.0 * u, Color32::from_rgb(0x4a, 0x51, 0x5c));
    p.line_segment([on(at, 5.0), on(at, 12.5)], Stroke::new(3.0 * u, Color32::WHITE));
    let foot = Rect::from_center_size(r.min + vec2(cx as f32, 230.5) * u, vec2(58.0, 14.0) * u);
    p.rect_filled(foot, 0.0, Color32::from_rgb(0x24, 0x27, 0x2d));
    p.text(pos2(foot.center().x, foot.center().y), Align2::CENTER_CENTER, format!("{}%", (v as f32 / 1.27).round()), FontId::proportional(13.0 * u), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SHRUB's own pages, when a folder of them is given (FM1_SHRUB_PAGES: NAME.rgba, 240 x 240): each known by name, each
    /// preset number read, and a turn sent as the right CC from where the knob points.
    #[test]
    fn knows_shrubs_pages() {
        let Ok(dir) = std::env::var("FM1_SHRUB_PAGES") else { return };
        let (mut seen, mut wrong) = (0, vec![]);
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let name = f.file_name().to_string_lossy().replace(".rgba", "");
            let px: Vec<u16> = std::fs::read(f.path()).unwrap().chunks(4)
                .map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect();
            let want = name.split('_').next().unwrap();
            let got = page(&px).map_or("", |p| p.0);
            seen += 1;
            let ok = match want.strip_prefix("num") {
                Some(n) => slot(&px) == n.parse().ok() && (got == "HOME" || got == "MACROS"),
                None => got == want,
            };
            if !ok { wrong.push(format!("{name}: {got} {:?}", slot(&px))) }
        }
        println!("{seen} pages");
        assert!(seen > 0 && wrong.is_empty(), "{wrong:?}");
    }

    /// HOME's rings are pink, a knob at its lowest (B POS) too.
    #[test]
    fn rings_keep_their_colour() {
        let Ok(dir) = std::env::var("FM1_SHRUB_PAGES") else { return };
        let px: Vec<u16> = std::fs::read(format!("{dir}/HOME.rgba")).unwrap().chunks(4)
            .map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect();
        for n in 0..4 {
            let c = ring_colour(&px, n);
            println!("{n} {c:?}");
            assert!(c.r() > c.g() && c.r() > c.b(), "{n}: {c:?}");
        }
    }

    #[test]
    fn an_unknown_picture_turns_by_clicks() {
        let mut k = ShrubKnobs::default();
        assert_eq!(k.instead(&vec![0; SIZE * SIZE], &knobs::turn(2, 3)), None);
        assert_eq!(k.instead(&[], &knobs::turn(2, 3)), None);
        assert_eq!(k.instead(&vec![0; SIZE * SIZE], &knobs::press(3, true)), None);
    }

    /// Two turns running go on from the value sent, not from the picture, and stop at both ends.
    #[test]
    fn turns_go_on_from_the_value_sent() {
        let Ok(dir) = std::env::var("FM1_SHRUB_PAGES") else { return };
        let px: Vec<u16> = std::fs::read(format!("{dir}/HOME.rgba")).unwrap().chunks(4)
            .map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect();
        let (mut k, at) = (ShrubKnobs::default(), value(&px, 0).unwrap());
        assert_eq!(k.instead(&px, &knobs::turn(2, 5)), Some([0xB0, 74, at + 5]));
        assert_eq!(k.instead(&px, &knobs::turn(2, 5)), Some([0xB0, 74, at + 10]));
        assert_eq!(k.instead(&px, &knobs::turn(2, 63)), Some([0xB0, 74, 127]));
        assert_eq!(k.instead(&px, &knobs::turn(2, -63)), Some([0xB0, 74, 64]));
        assert_eq!(k.instead(&px, &knobs::turn(3, 1)).map(|m| m[1]), Some(71));
    }
}
