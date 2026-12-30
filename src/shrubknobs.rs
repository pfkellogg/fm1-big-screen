//! SHRUB's four big knobs at once. SHRUB sends its picture round and round, close to 5 seconds a lap, so a knob turned
//! from this app stood still on the Big Screen until the lap came by. Here the app knows which page is on the picture
//! (the labels under the knobs, the page's name, the preset number: shrubknobs.json, made from SHRUB V2.84's own pages in
//! an emulator), reads where the knob points, sends the new value as the knob's own MIDI CC, which SHRUB takes on any
//! page, and draws the knob there right away, its place in % under it, until SHRUB's picture says the same.
//! A knob with no CC of its own (WARP, MIX...), or a page not known, turns by remote clicks as before. Two of those are
//! drawn at once too: SLOT on the SAVE page, and MONO/POLY on VOICING. On SAVE the line at the top (SAVE TO, REPLACES) is
//! covered until SHRUB's own picture has the new slot: the old slot's REPLACES INIT beside a new number would say a slot
//! is free when it isn't.

use crate::knobs;
use crate::screen::{rgb, SIZE};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

struct Knob { label: Vec<u8>, cc: u8, named: bool }
struct Page { id: String, head: Vec<u8>, knobs: Vec<Knob> }
struct Known { pages: Vec<Page>, nums: Vec<Vec<u8>>, save: Vec<Vec<u8>>, foot: Vec<Vec<u8>>, voice: Vec<Vec<u8>> }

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
            save: list(&j["save"]).iter().map(hex).collect(),
            foot: list(&j["foot"]).iter().map(hex).collect(),
            voice: list(&j["voice"]).iter().map(hex).collect(),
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

/// Which of `of` the pixels `b` are, from 0.
fn which(b: &[u8], of: &[Vec<u8>]) -> Option<usize> {
    let mut d: Vec<(u32, usize)> = of.iter().enumerate().map(|(i, n)| (apart(b, n), i)).collect();
    d.sort_unstable();
    (d.len() > 1 && d[0].0 <= 3 && d[1].0 > d[0].0).then(|| d[0].1)
}

/// The preset number HOME shows, 1 to 128.
fn slot(px: &[u16]) -> Option<usize> { which(&bits(px, 6, 26, 32, 13, 110), &known().nums).map(|i| i + 1) }

/// SAVE's slot, from 0: in SAVE TO at the top (REPLACES is on the same rows), and under the knob.
fn save_top(px: &[u16]) -> Option<usize> { which(&bits(px, 58, 27, 24, 11, 110), &known().save) }
fn save_foot(px: &[u16]) -> Option<usize> { which(&bits(px, 18, 224, 24, 13, 110), &known().foot) }
/// VOICING's KNOB 1: 0 POLY, 1 MONO.
fn voice(px: &[u16]) -> Option<usize> { which(&bits(px, 10, 224, 40, 13, 110), &known().voice) }

fn headed(px: &[u16], id: &str) -> bool {
    let h = bits(px, 6, 3, 88, 16, 110);
    known().pages.iter().any(|g| g.id == id && apart(&h, &g.head) <= 8)
}

/// The page on the picture, and the CC of each of its knobs (0: none).
fn page(px: &[u16]) -> Option<(&'static str, [u8; 4])> {
    if px.len() < SIZE * SIZE { return None }
    for id in ["SAVE", "VOICING"] {   // (by the name alone: the label of the knob turned last is whiter)
        if headed(px, id) { return Some((id, [0; 4])) }
    }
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
    /// How often SLOT's or POLY's missing clicks were sent again. (SHRUB loses some while it's busy sending its picture: on a real
    /// FM-1 15 of 20 came through, then 20 of 20.)
    again: u8,
    /// The macros' page has no names to know it by: believed once the picture has been round (a lap is under 5 s).
    macros_since: Option<Instant>,
}

impl ShrubKnobs {
    /// A remote turn of KNOB 1 to 4 as the CC that does the same on the page shown, or None: send the turn itself.
    pub fn instead(&mut self, px: &[u16], m: &[u8], now: Instant) -> Option<[u8; 3]> {
        if m.len() != 8 || m[..5] != [0xF0, 0x7D, b'F', b'S', 4] || !(2..=5).contains(&m[5]) { return None }
        let (n, clicks) = (m[5] as usize - 2, if m[6] >= 64 { m[6] as i32 - 128 } else { m[6] as i32 });
        let (id, cc) = self.look(px, now)?;
        // SLOT and MONO/POLY: the clicks go as they are, and what they do is drawn at once
        let soft = match id { "SAVE" => Some((save_foot(px), 127)), "VOICING" => Some((voice(px), 1)), _ => None };
        if let (0, Some((at, most))) = (n, soft) {
            let from = self.turned[0].map(|(v, _)| v as i32).or(at.map(|a| a as i32));
            self.turned[0] = from.map(|f| ((f + clicks).clamp(0, most) as u8, now));
            self.again = 0;
            return None;
        }
        if cc[n] == 0 { return None }
        if id == "MACROS" && self.macros_since.is_none_or(|t| now - t < Duration::from_secs(6)) { return None }
        let from = match self.turned[n] { Some((v, _)) => v, None => value(px, n)? };
        let v = (from as i32 + clicks).clamp(0, 127) as u8;
        self.turned[n] = Some((v, now));
        Some([0xB0, cc[n], v])
    }

    fn look(&mut self, px: &[u16], now: Instant) -> Option<(&'static str, [u8; 4])> {
        let p = page(px);
        let id = p.map_or("", |p| p.0);
        if id == "MACROS" { self.macros_since.get_or_insert(now); } else { self.macros_since = None }
        if !id.is_empty() && id != self.page {
            self.page = id;
            self.turned = [None; 4];
        }
        p
    }

    /// Draws the knobs turned from here over the picture (at `r`), each until SHRUB's picture says the same.
    pub fn draw(&mut self, ui: &egui::Ui, px: &[u16], r: Rect, now: Instant) {
        if self.turned.iter().all(Option::is_none) && self.macros_since.is_none() && !self.home_like(px) { return }
        self.look(px, now);
        let soft = matches!(self.page, "SAVE" | "VOICING");
        for n in 0..4 {
            let Some((v, at)) = self.turned[n] else { continue };
            let age = now - at;
            let done = if soft {
                // (a lap and a bit: whatever SHRUB's picture says by then is so, a click may have been lost on the way)
                let same = match self.page { "SAVE" => save_top(px) == Some(v as usize) && save_foot(px) == Some(v as usize), _ => voice(px) == Some(v as usize) };
                same || age > Duration::from_millis(6500)
            } else {
                age > Duration::from_secs(12) || age > Duration::from_millis(1200) && value(px, n).is_none_or(|s| s.abs_diff(v) <= 4)
            };
            if done {
                self.turned[n] = None;
                continue;
            }
            let (at, says) = match self.page {
                "SAVE" => (v, format!("{:03}", v as u32 + 1)),
                "VOICING" => (v * 127, if v == 0 { "POLY" } else { "MONO" }.into()),
                _ => (v, format!("{}%", (v as f32 / 1.27).round())),
            };
            knob(ui.painter(), px, r, n, at, &says);
            if self.page == "SAVE" && save_top(px) != Some(v as usize) {
                let (u, p) = (r.width() / SIZE as f32, ui.painter());
                p.rect_filled(Rect::from_min_max(r.min + vec2(3.0, 24.0) * u, r.min + vec2(237.0, 41.0) * u), 0.0, Color32::from_rgb(0x1a, 0x1e, 0x20));
                p.text(r.min + vec2(8.0, 32.5) * u, Align2::LEFT_CENTER, format!("SAVE TO {says}"), FontId::proportional(13.0 * u), Color32::WHITE);
                p.text(r.min + vec2(232.0, 32.5) * u, Align2::RIGHT_CENTER, "CHECKING...", FontId::proportional(13.0 * u), Color32::from_rgb(0xff, 0xd8, 0x4a));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    /// SLOT or POLY not where it was turned to, a whole lap of SHRUB's picture later: the turn that is missing, to send now.
    pub fn missing(&mut self, px: &[u16], now: Instant) -> Option<[u8; 8]> {
        let (v, at) = self.turned[0]?;
        if self.again >= 2 || now - at < Duration::from_secs(6) || !matches!(self.page, "SAVE" | "VOICING") || !headed(px, self.page) { return None }
        let is = if self.page == "SAVE" { save_foot(px).filter(|f| save_top(px) == Some(*f)) } else { voice(px) }? as i32;
        let clicks = v as i32 - is;
        if clicks == 0 { return None }
        self.again += 1;
        self.turned[0] = Some((v, now));
        Some(knobs::turn(2, clicks))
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
fn knob(p: &egui::Painter, px: &[u16], r: Rect, n: usize, v: u8, says: &str) {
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
    p.text(pos2(foot.center().x, foot.center().y), Align2::CENTER_CENTER, says, FontId::proportional(13.0 * u), Color32::WHITE);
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
                None if want == "SAVE" => got == want && name[5..].parse::<usize>().ok().map(|n| n - 1) == save_top(&px) && save_top(&px) == save_foot(&px),
                None if want == "VOICING" => got == want && voice(&px) == Some(name.ends_with('m') as usize),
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
        assert_eq!(k.instead(&vec![0; SIZE * SIZE], &knobs::turn(2, 3), Instant::now()), None);
        assert_eq!(k.instead(&[], &knobs::turn(2, 3), Instant::now()), None);
        assert_eq!(k.instead(&vec![0; SIZE * SIZE], &knobs::press(3, true), Instant::now()), None);
    }

    /// Two turns running go on from the value sent, not from the picture, and stop at both ends.
    #[test]
    fn turns_go_on_from_the_value_sent() {
        let Ok(dir) = std::env::var("FM1_SHRUB_PAGES") else { return };
        let px: Vec<u16> = std::fs::read(format!("{dir}/HOME.rgba")).unwrap().chunks(4)
            .map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect();
        let (mut k, at) = (ShrubKnobs::default(), value(&px, 0).unwrap());
        assert_eq!(k.instead(&px, &knobs::turn(2, 5), Instant::now()), Some([0xB0, 74, at + 5]));
        assert_eq!(k.instead(&px, &knobs::turn(2, 5), Instant::now()), Some([0xB0, 74, at + 10]));
        assert_eq!(k.instead(&px, &knobs::turn(2, 63), Instant::now()), Some([0xB0, 74, 127]));
        assert_eq!(k.instead(&px, &knobs::turn(2, -63), Instant::now()), Some([0xB0, 74, 64]));
        assert_eq!(k.instead(&px, &knobs::turn(3, 1), Instant::now()).map(|m| m[1]), Some(71));
    }

    fn load(name: &str) -> Option<Vec<u16>> {
        let dir = std::env::var("FM1_SHRUB_PAGES").ok()?;
        Some(std::fs::read(format!("{dir}/{name}.rgba")).ok()?.chunks(4).map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect())
    }
    /// The words drawn over the picture.
    fn drawn(k: &mut ShrubKnobs, px: &[u16], now: Instant) -> Vec<String> {
        let ctx = egui::Context::default();
        let out = ctx.run(Default::default(), |ctx| { egui::CentralPanel::default().show(ctx, |ui| k.draw(ui, px, Rect::from_min_size(pos2(0.0, 0.0), vec2(480.0, 480.0)), now)); });
        out.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect()
    }

    /// SLOT goes to the new number at once, the clicks still go to the FM-1, and REPLACES stays covered until SHRUB has the
    /// new slot at the top as well; a click lost on the way: SHRUB's picture wins after a lap.
    #[test]
    fn a_slot_is_checked_before_it_says_free() {
        let (Some(a), Some(b)) = (load("SAVE_1"), load("SAVE_107")) else { return };
        let (mut k, t) = (ShrubKnobs::default(), Instant::now());
        assert_eq!(k.instead(&a, &knobs::turn(2, 63), t), None);
        assert_eq!(k.instead(&a, &knobs::turn(2, 43), t), None);
        assert_eq!(drawn(&mut k, &a, t), ["107", "SAVE TO 107", "CHECKING..."]);
        let mut half = a.clone();
        half[SIZE * 120..].copy_from_slice(&b[SIZE * 120..]);     // (the new number under the knob, the old line at the top)
        assert_eq!(drawn(&mut k, &half, t + Duration::from_secs(2)), ["107", "SAVE TO 107", "CHECKING..."]);
        assert!(drawn(&mut k, &b, t + Duration::from_secs(4)).is_empty());
        let mut k = ShrubKnobs::default();
        k.instead(&a, &knobs::turn(2, 5), t);
        assert!(drawn(&mut k, &b, t + Duration::from_secs(7)).is_empty());
    }

    /// Clicks lost on the way go again, only what is missing, and only once SHRUB's picture has been round.
    #[test]
    fn lost_clicks_go_again() {
        let (Some(a), Some(b)) = (load("SAVE_91"), load("SAVE_106")) else { return };
        let (mut k, t, s) = (ShrubKnobs::default(), Instant::now(), Duration::from_secs);
        k.instead(&a, &knobs::turn(2, 20), t);
        assert_eq!(k.missing(&b, t + s(3)), None);
        assert_eq!(k.missing(&b, t + s(6)), Some(knobs::turn(2, 5)));
        assert_eq!(k.missing(&b, t + s(7)), None);
        assert_eq!(drawn(&mut k, &b, t + s(7)), ["111", "SAVE TO 111", "CHECKING..."]);
        assert_eq!(k.missing(&b, t + s(12)), Some(knobs::turn(2, 5)));
        assert_eq!(k.missing(&b, t + s(18)), None);                 // (twice, then SHRUB's picture is right)
        assert!(drawn(&mut k, &b, t + s(19)).is_empty());
    }

    #[test]
    fn poly_shows_at_once() {
        let (Some(mono), Some(poly)) = (load("VOICING_2m"), load("VOICING_1p")) else { return };
        let (mut k, t) = (ShrubKnobs::default(), Instant::now());
        assert_eq!(k.instead(&mono, &knobs::turn(2, -1), t), None);
        assert_eq!(drawn(&mut k, &mono, t), ["POLY"]);
        assert!(drawn(&mut k, &poly, t + Duration::from_secs(3)).is_empty());
    }

    /// The film for the before-and-after video (FM1_FILM: a folder with log.txt, "ms hex" of every message in and "ms > hex" of
    /// every knob turn out): what this draws over the picture, 600 x 600 RGBA, 30 a second, as ms.rgba.
    #[test]
    fn film() {
        let Ok(dir) = std::env::var("FM1_FILM") else { return };
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        let log = std::fs::read_to_string(format!("{dir}/log.txt")).unwrap();
        let mut log = log.lines().map(|l| { let w: Vec<&str> = l.split(' ').collect(); (w[0].parse::<u64>().unwrap(), w[1] == ">", hex(w[w.len() - 1])) }).peekable();
        let (mut s, mut k, t0) = (crate::screen::Screen::default(), ShrubKnobs::default(), Instant::now());
        let ctx = egui::Context::default();
        let mut atlas = egui::ColorImage::new([1, 1], Color32::WHITE);
        let end: u64 = std::env::var("FM1_FILM_END").unwrap().parse().unwrap();
        for f in 0.. {
            let ms = f * 1000 / 30;
            if ms > end { break }
            while let Some((t, out, m)) = log.next_if(|l| l.0 <= ms) {
                if out { k.instead(&s.pixels, &m, t0 + Duration::from_millis(t)); } else { s.apply(&m); }
            }
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 600.0))), ..Default::default() };
            let out = ctx.run(input, |ctx| { egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| k.draw(ui, &s.pixels, Rect::from_min_size(Pos2::ZERO, vec2(600.0, 600.0)), t0 + Duration::from_millis(ms))); });
            for (_, d) in &out.textures_delta.set {
                let img = match &d.image { egui::ImageData::Color(c) => (**c).clone(), egui::ImageData::Font(f) => egui::ColorImage { size: f.size, pixels: f.srgba_pixels(None).collect() } };
                let [x0, y0] = d.pos.unwrap_or_else(|| { atlas = img.clone(); [0, 0] });
                for y in 0..img.size[1] { for x in 0..img.size[0] { atlas[(x0 + x, y0 + y)] = img[(x, y)]; } }
            }
            if out.shapes.is_empty() { continue }
            let mut px = vec![[0f32; 4]; 360_000];
            for c in ctx.tessellate(out.shapes, 1.0) {
                let egui::epaint::Primitive::Mesh(m) = c.primitive else { continue };
                for t in m.indices.chunks(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| m.vertices[t[i] as usize]);
                    let e = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
                    let area = e(a.pos, b.pos, c.pos);
                    if area.abs() < 1e-6 { continue }
                    let lim = |v: f32| v.clamp(0.0, 600.0) as usize;
                    let (x0, x1) = (lim(a.pos.x.min(b.pos.x).min(c.pos.x).floor()), lim(a.pos.x.max(b.pos.x).max(c.pos.x).ceil()));
                    let (y0, y1) = (lim(a.pos.y.min(b.pos.y).min(c.pos.y).floor()), lim(a.pos.y.max(b.pos.y).max(c.pos.y).ceil()));
                    for y in y0..y1 { for x in x0..x1 {
                        let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let w = [e(b.pos, c.pos, p) / area, e(c.pos, a.pos, p) / area, e(a.pos, b.pos, p) / area];
                        // (on an edge two triangles share: only one of them)
                        let own = |i: usize, p: Pos2, q: Pos2| { let (p, q) = if area > 0.0 { (p, q) } else { (q, p) }; w[i] > 0.0 || w[i] == 0.0 && (q.y < p.y || q.y == p.y && q.x > p.x) };
                        if !(own(0, b.pos, c.pos) && own(1, c.pos, a.pos) && own(2, a.pos, b.pos)) { continue }
                        let mix = |f: &dyn Fn(&egui::epaint::Vertex) -> f32| w[0] * f(&a) + w[1] * f(&b) + w[2] * f(&c);
                        let (u, v) = (mix(&|v| v.uv.x) * atlas.size[0] as f32 - 0.5, mix(&|v| v.uv.y) * atlas.size[1] as f32 - 0.5);
                        let at = |x: f32, y: f32| atlas[((x.max(0.0) as usize).min(atlas.size[0] - 1), (y.max(0.0) as usize).min(atlas.size[1] - 1))].to_array();
                        let (fu, fv) = (u - u.floor(), v - v.floor());
                        let q = [at(u.floor(), v.floor()), at(u.floor() + 1.0, v.floor()), at(u.floor(), v.floor() + 1.0), at(u.floor() + 1.0, v.floor() + 1.0)];
                        let tex = |i: usize| ((q[0][i] as f32 * (1.0 - fu) + q[1][i] as f32 * fu) * (1.0 - fv) + (q[2][i] as f32 * (1.0 - fu) + q[3][i] as f32 * fu) * fv) / 255.0;
                        let col = [0, 1, 2, 3].map(|i| mix(&|v| v.color.to_array()[i] as f32) / 255.0 * tex(i));
                        let d = &mut px[y * 600 + x];
                        for i in 0..4 { d[i] = col[i] + d[i] * (1.0 - col[3]); }
                    } }
                }
            }
            if px.iter().any(|p| p[3] > 0.0) {
                std::fs::write(format!("{dir}/{f:05}.rgba"), px.iter().flatten().map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8).collect::<Vec<_>>()).unwrap();
            }
        }
    }
}
