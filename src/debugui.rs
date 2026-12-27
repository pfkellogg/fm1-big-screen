//! FM-1 Debugger's window (debug.rs does the stopping): controls, breakpoints, the stopped message decoded, the app's
//! state (what changed since the last stop in yellow), sending bytes of your own, and the log. Its own window, so the
//! FM-1's screen keeps all of its size. ⌘⇧D / Ctrl+Shift+D, or Debug in the bar.

use crate::debug::{self, Breakpoint, Dir, Event, Kind, Step, What};
use eframe::egui::{self, Color32, RichText};
use std::time::Instant;

// Two looks: white on the Big Screen's near-black with its gold (the usual) or black on white (the switch at the top;
// remembered)
static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub(crate) fn dark() -> bool { DARK.load(std::sync::atomic::Ordering::Relaxed) }
pub fn is_dark() -> bool { dark() }
pub fn set_dark(on: bool) { DARK.store(on, std::sync::atomic::Ordering::Relaxed) }
pub(crate) fn pick(light: (u8, u8, u8), dk: (u8, u8, u8)) -> Color32 { let (r, g, b) = if dark() { dk } else { light }; Color32::from_rgb(r, g, b) }
pub(crate) fn ink() -> Color32 { pick((22, 24, 28), (236, 238, 242)) }
fn paper() -> Color32 { pick((255, 255, 255), (0x16, 0x17, 0x1b)) }   // dark: the Big Screen's panels
pub(crate) fn amber() -> Color32 { pick((150, 82, 0), (0xf5, 0xd7, 0x6e)) }      // highlights (yellow can't be read on white)
pub(crate) fn grey() -> Color32 { pick((88, 98, 112), (150, 160, 175)) }
pub(crate) fn line() -> Color32 { pick((214, 218, 224), (0x36, 0x38, 0x3f)) }
pub(crate) fn hilite() -> Color32 { pick((255, 238, 168), (0x4a, 0x3c, 0x10)) }    // behind what changed / where it stopped
pub(crate) fn blue() -> Color32 { pick((25, 90, 180), (110, 170, 255)) }
pub(crate) fn red() -> Color32 { pick((196, 36, 36), (210, 50, 50)) }
pub(crate) fn green() -> Color32 { pick((18, 122, 58), (30, 140, 70)) }

/// What the "Add a breakpoint" list offers: the firmware's hello first.
fn choices() -> Vec<(String, What)> {
    let mut v = vec![("The firmware says hello (any mirror)".to_string(), What::SaysHello), ("Any message".to_string(), What::Any)];
    v.extend(Kind::ALL.iter().map(|k| (k.name().to_string(), What::Kind(*k))));
    v.push(("Bytes that start with…".to_string(), What::Bytes(vec![])));
    v
}

pub struct DebugUi {
    pub open: bool,
    pick: usize,
    pattern: String,
    port: String,
    dir: usize,
    skip: String,
    log_only: bool,
    selected: Option<Event>,
    hide_pictures: bool,
    filter: String,
    follow: bool,
    /// the app's state at the last stop, and which stop that was (for "changed since")
    before: Vec<(String, String)>,
    at_stop: Vec<(String, String)>,
    shown_stop: Option<u64>,
    now_state: Vec<(String, String)>,
    send: String,
    send_to: String,
    note: String,
    /// The protocol analyzer: the last look (when, the totals then, the screen then), the live line, and the screen
    /// pixels changed since the debugger came on (looked at every 2 s).
    an_prev: Option<(Instant, Totals, Vec<u16>)>,
    an_line: String,
    an_changed: u64,
}

/// The analyzer's totals: bytes and messages each way, the screen's pictures, and those that changed nothing.
#[derive(Clone, Copy, Default)]
struct Totals { out_bytes: u64, out_msgs: u64, in_bytes: u64, in_msgs: u64, pics: u64, pic_bytes: u64, same: u64, same_bytes: u64 }

fn totals() -> Totals {
    let mut t = Totals::default();
    for (k, d, f) in debug::traffic() {
        if d == Dir::Out { t.out_bytes += f.bytes; t.out_msgs += f.msgs } else { t.in_bytes += f.bytes; t.in_msgs += f.msgs }
        if d == Dir::In && k.picture() { t.pics += f.msgs; t.pic_bytes += f.bytes; t.same += f.same; t.same_bytes += f.same_bytes }
    }
    t
}

fn kb(b: u64) -> String {
    if b >= 10_240 { format!("{:.0} KB", b as f64 / 1024.0) } else if b >= 1024 { format!("{:.1} KB", b as f64 / 1024.0) } else { format!("{b} B") }
}

impl Default for DebugUi {
    fn default() -> Self {
        DebugUi {
            open: false, pick: 0, pattern: "F0 7D 46 53 ??".into(), port: String::new(), dir: 0, skip: String::new(), log_only: false,
            selected: None, hide_pictures: true, filter: String::new(), follow: true, before: vec![], at_stop: vec![], shown_stop: None, now_state: vec![],
            send: "F0 7D 46 4C 01 F7".into(), send_to: String::new(), note: String::new(),
            an_prev: None, an_line: String::new(), an_changed: 0,
        }
    }
}

fn age(t: Option<Instant>) -> String {
    t.map_or("never".into(), |t| format!("{:.1} s ago", t.elapsed().as_secs_f32()))
}

impl crate::App {
    /// Everything the app knows, one row each: the FM-1s and their links, then the app's own settings.
    fn debug_state(&self) -> Vec<(String, String)> {
        let mut v = vec![];
        let mut unit = |n: usize, port: &str, picked: bool, shared: &std::sync::Mutex<crate::Shared>, link: Option<&crate::Link>| {
            let s = shared.lock().unwrap();
            let p = format!("FM-1 {n}{}", if picked { " (picked)" } else { "" });
            let mut row = |k: &str, val: String| v.push((format!("{p} · {k}"), val));
            row("port", port.to_string());
            row("linked", link.map_or("no".into(), |l| format!("yes, {:.0} s{}", l.opened.elapsed().as_secs_f32(), if l.lost.load(std::sync::atomic::Ordering::Relaxed) { ", LOST" } else { "" })));
            row("mirror", link.map_or("—".into(), |l| if l.fb.is_active() { "fm1-base (Charles Vestal's)".into() } else { "Big Screen 1 or 2".into() }));
            row("firmware says", s.firmware.clone().unwrap_or("—".into()));
            row("identity", s.identity.clone().unwrap_or("—".into()));
            row("build", s.build.clone().unwrap_or("—".into()));
            row("sound", s.sound.clone().unwrap_or("—".into()));
            row("key lights", s.lights.map_or("none yet".into(), |l| format!("{l:?}")));
            row("last screen", age(s.last));
            row("screen since", age(s.screen_since));
        };
        unit(1, &self.port, true, &self.shared, self.link.as_ref());
        for (i, u) in self.others.iter().enumerate() {
            unit(i + 2, &u.port, false, &u.shared, u.link.as_ref());
        }
        let mut app = |k: &str, val: String| v.push((format!("App · {k}"), val));
        app("side by side", self.side_by_side.to_string());
        app("locked", self.locked.to_string());
        app("look", self.look.name().to_string());
        app("smooth", self.smooth_on.to_string());
        app("mirror shown", self.mirror_on.to_string());
        app("Big Knobs", self.knobs_on.to_string());
        app("Key Lights strip", self.lights_on.to_string());
        app("spyglass", self.glass_on.to_string());
        app("keyboard", if self.keys_choice.is_empty() { "any".into() } else { self.keys_choice.clone() });
        app("Mellotron sound", format!("{:?}", self.mellotron_sound));
        app("Shuttle knob", format!("{}", self.sh_knob));
        v
    }

    /// Every 2 s: the analyzer's line from what changed since the last look.
    fn analyze(&mut self) {
        let now = totals();
        let px = self.shared.lock().unwrap().screen.pixels.clone();
        let due = self.dbg.an_prev.as_ref().is_none_or(|(at, _, _)| at.elapsed().as_secs_f32() >= 2.0);
        if !due {
            return;
        }
        if let Some((at, was, old)) = self.dbg.an_prev.take() {
            let secs = at.elapsed().as_secs_f64().max(0.1);
            let changed = if old.len() == px.len() { old.iter().zip(&px).filter(|(a, b)| a != b).count() as u64 } else { px.len() as u64 };
            self.dbg.an_changed += changed;
            let (o, i) = (now.out_bytes - was.out_bytes, now.in_bytes - was.in_bytes);
            let (pics, same) = (now.pics - was.pics, now.same - was.same);
            let pct = if px.is_empty() { 0.0 } else { 100.0 * changed as f64 / px.len() as f64 };
            let per = if changed > 0 { format!("{:.1} B per changed pixel", (now.pic_bytes - was.pic_bytes) as f64 / changed as f64) } else if pics > 0 { "screen still: every picture byte unneeded".into() } else { "screen still".into() };
            self.dbg.an_line = format!("ANALYZER {:.0} s · to FM-1 {}/s · from FM-1 {}/s · {} pictures, {} changed nothing ({} same checksum) · screen changed {:.1}% · {}",
                secs, kb((o as f64 / secs) as u64), kb((i as f64 / secs) as u64), pics, same, kb(now.same_bytes - was.same_bytes), pct, per);
        } else {
            self.dbg.an_line = "ANALYZER: measuring (a look every 2 s)…".into();
        }
        self.dbg.an_prev = Some((Instant::now(), now, px));
    }

    /// The analyzer's table: each kind of message each way, its bytes and share, and for the screen's pictures what
    /// changed nothing; then the totals, and a report to copy.
    fn analyzer_table(&mut self, ui: &mut egui::Ui) {
        let flows = debug::traffic();
        let t = totals();
        let all = (t.out_bytes + t.in_bytes).max(1);
        let mut report = String::from("FM-1 protocol analyzer\nkind\tway\tmessages\tbytes\tshare\tchanged nothing\twasted\n");
        egui::Grid::new("dbg_analyzer").striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
            for h in ["Kind", "Way", "Msgs", "Bytes", "Share", "No change"] {
                ui.label(RichText::new(h).color(grey()).size(12.0));
            }
            ui.end_row();
            for (k, d, f) in &flows {
                let way = if *d == Dir::In { "from" } else { "to" };
                let share = 100.0 * f.bytes as f64 / all as f64;
                let nochange = if *d == Dir::In && k.picture() { format!("{} ({})", f.same, kb(f.same_bytes)) } else { "".into() };
                ui.label(k.name());
                ui.label(way);
                ui.label(f.msgs.to_string());
                ui.label(kb(f.bytes));
                ui.label(format!("{share:.0}%"));
                ui.label(RichText::new(&nochange).color(if f.same > 0 { amber() } else { ink() }));
                ui.end_row();
                report += &format!("{}\t{}\t{}\t{}\t{:.1}%\t{}\t{}\n", k.name(), way, f.msgs, f.bytes, share, if *d == Dir::In && k.picture() { f.same.to_string() } else { String::new() }, if *d == Dir::In && k.picture() { f.same_bytes.to_string() } else { String::new() });
            }
        });
        ui.add_space(4.0);
        let waste = if t.pic_bytes > 0 { 100.0 * t.same_bytes as f64 / t.pic_bytes as f64 } else { 0.0 };
        let per = if self.dbg.an_changed > 0 { format!("{:.1} bytes of pictures per changed pixel", t.pic_bytes as f64 / self.dbg.an_changed as f64) } else { "no screen change seen yet".into() };
        let sum = format!("To the FM-1: {} in {} messages. From it: {} in {} messages.\nScreen pictures: {} in {}; {} of them ({:.0}% of their bytes) changed nothing.\n{}.",
            kb(t.out_bytes), t.out_msgs, kb(t.in_bytes), t.in_msgs, t.pics, kb(t.pic_bytes), t.same, waste, per);
        ui.label(RichText::new(&sum).color(ink()).size(13.0));
        report += &format!("\n{sum}\n{}\n", self.dbg.an_line);
        // what to do about it: the screen from what was measured; flash, pool and sounds through FM-1 Squeeze
        ui.add_space(6.0);
        ui.label(RichText::new("Suggestions").strong().color(amber()));
        let mut tips: Vec<String> = Vec::new();
        if t.same > 0 {
            tips.push(format!("Screen: {} of the {} picture bytes ({waste:.0}%) changed nothing. A firmware that sends a row only when its checksum changed would save that.", kb(t.same_bytes), kb(t.pic_bytes)));
        } else if t.pics > 0 {
            tips.push("Screen: every picture so far changed something. Nothing to save here.".into());
        }
        tips.push("Flash, RAM pool and sounds: this app sees only the MIDI messages, not inside the firmware. Run FM-1 Squeeze on the firmware's folder: it shows how full the code space (about 560 KB), the RAM (96 KB) and the pool (336 KB) are, and what's biggest in them, such as sound tables and samples.".into());
        tips.push("Public builds don't need the developer stuff: USB serial console, debug stats, crash history. The player never sees them. FM-1 Squeeze turns them off, compiles for size (the sound engine untouched) and stops at the first build that fits.".into());
        for tip in &tips {
            ui.add(egui::Label::new(RichText::new(format!("• {tip}")).color(ink()).size(13.0)).wrap());
            report += &format!("- {tip}\n");
        }
        report += "FM-1 Squeeze: https://aikellogg.com/#/squeeze · python3 fm1squeeze.py report .\n";
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy the Squeeze command").on_hover_text("python3 fm1squeeze.py report .  (run it in the firmware's folder)").clicked() {
                ui.ctx().copy_text("python3 fm1squeeze.py report .".into());
            }
            ui.hyperlink_to("Squeeze guide", "https://aikellogg.com/#/squeeze");
            ui.hyperlink_to("Video: FM-1 Squeeze, Two Ways", "https://youtu.be/FVoRWq0BM4E");
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Copy report").on_hover_text("The table and totals as text, to paste anywhere").clicked() {
                ui.ctx().copy_text(report);
            }
            if ui.button("Start again").on_hover_text("Clears the counts (and the log)").clicked() {
                debug::clear_log();
                self.dbg.an_prev = None;
                self.dbg.an_changed = 0;
            }
        });
    }

    #[cfg_attr(not(feature = "debugger"), allow(dead_code))]
    pub fn debug_window(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::D)) {
            self.dbg.open = !self.dbg.open;
            debug::set_on(self.dbg.open, ctx);
        }
        if !self.dbg.open {
            return;
        }
        let builder = egui::ViewportBuilder::default().with_title("FM-1 Debugger").with_inner_size([1180.0, 820.0]).with_icon(crate::app_icon());
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("debugger"), builder, |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.dbg.open = false;
                debug::set_on(false, ctx);
                return;
            }
            self.debug_ui(ctx);
        });
    }

    pub(crate) fn debug_ui(&mut self, ctx: &egui::Context) {
        let stop = debug::stopped();

        // a new stop: keep what the state was at the last one, to show what changed
        if let Some(s) = &stop {
            if self.dbg.shown_stop != Some(s.event.id) {
                self.dbg.shown_stop = Some(s.event.id);
                // what it was at the last stop (empty at the first)
                self.dbg.before = std::mem::take(&mut self.dbg.at_stop);
                self.dbg.selected = None;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        self.dbg.now_state = self.debug_state();
        if stop.is_some() && stop.as_ref().map(|s| s.event.id) == self.dbg.shown_stop && self.dbg.at_stop.is_empty() {
            self.dbg.at_stop = self.dbg.now_state.clone();
        }
        // keys: F5 continue, F10 next message, F11 next from the FM-1, Shift+F11 next to it, F6 pause
        let (f5, f10, f11, sf11, f6) = ctx.input(|i| {
            (i.key_pressed(egui::Key::F5), i.key_pressed(egui::Key::F10), i.key_pressed(egui::Key::F11) && !i.modifiers.shift,
             i.key_pressed(egui::Key::F11) && i.modifiers.shift, i.key_pressed(egui::Key::F6))
        });
        if stop.is_some() {
            if f5 { debug::release(Step::None, false) }
            if f10 { debug::release(Step::Any, false) }
            if f11 { debug::release(Step::In, false) }
            if sf11 { debug::release(Step::Out, false) }
        } else if f6 {
            debug::pause();
        }

        // (the slot editor has no toolbar; a debugger stop shows its buttons even there)
        if self.slots.page != crate::slots::Page::Edit || stop.is_some() { egui::TopBottomPanel::top("dbg_top").show_separator_line(false).frame(panel()).show(ctx, |ui| {
            compact(ui);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| self.debug_pages(ui));
            if self.slots.page != crate::slots::Page::Messages && stop.is_none() {
                ui.add_space(2.0);
                return;                       // (the other pages need the room; a stop shows its buttons on any page)
            }
            ui.horizontal_wrapped(|ui| {
                match &stop {
                    Some(s) => {
                        ui.label(RichText::new(format!(" STOPPED ")).color(Color32::WHITE).background_color(red()).strong().size(15.0));
                        ui.label(RichText::new(format!("#{}  {}", s.event.id, s.why)).color(ink()).strong().size(15.0));
                        ui.label(RichText::new(format!("{} thread · {} {} · stopped {:.1} s", s.thread, if s.event.dir == Dir::In { "from" } else { "to" }, s.event.port, s.since.elapsed().as_secs_f32())).color(grey()));
                    }
                    None => {
                        ui.label(RichText::new(" RUNNING ").color(Color32::WHITE).background_color(green()).strong().size(15.0));
                        ui.label(RichText::new(format!("{} breakpoint{}", debug::with_breakpoints(|b| b.iter().filter(|b| b.enabled).count()), "s set")).color(grey()));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut d = dark();
                    ui.selectable_value(&mut d, true, "Dark");
                    ui.selectable_value(&mut d, false, "Light");
                    if d != dark() {
                        set_dark(d);
                        self.store();
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                let on = stop.is_some();
                if ui.add_enabled(on, egui::Button::new("Continue  F5")).clicked() { debug::release(Step::None, false) }
                if ui.add_enabled(on, egui::Button::new("Next message  F10")).clicked() { debug::release(Step::Any, false) }
                if ui.add_enabled(on, egui::Button::new("Next from the FM-1  F11")).clicked() { debug::release(Step::In, false) }
                if ui.add_enabled(on, egui::Button::new("Next to the FM-1  Shift+F11")).clicked() { debug::release(Step::Out, false) }
                if let Some(s) = &stop {
                    if ui.button(format!("Next {}", s.event.kind.name())).clicked() { debug::release(Step::Kind(s.event.kind), false) }
                    if ui.button("Skip this message").on_hover_text("The app never sees it (from the FM-1) or never sends it (to the FM-1)").clicked() {
                        debug::release(Step::Any, true)
                    }
                }
                if ui.add_enabled(!on, egui::Button::new("Pause  F6")).on_hover_text("Stop at the next message, whatever it is").clicked() { debug::pause() }
            });
            if let Some(s) = &stop {
                if s.since.elapsed().as_secs_f32() > 2.5 {
                    // what stopping this thread does (the other one goes on)
                    let t = if s.thread == "hello thread" {
                        "The app's hellos are stopped: about 3 seconds after the last one the FM-1 stops sending its screen. Continue and it starts again."
                    } else {
                        "The app reads nothing from the FM-1 while it's stopped here, so the big screen is frozen. Its hellos still go out. Continue and it catches up."
                    };
                    ui.add(egui::Label::new(RichText::new(t).color(grey()).size(12.0)).wrap());
                }
            }
            // the protocol analyzer's live line: the last 2 s, the screen's checksum telling what changed
            self.analyze();
            ui.add(egui::Label::new(RichText::new(&self.dbg.an_line).monospace().color(amber()).size(13.0)).wrap())
                .on_hover_text("Protocol analyzer: bytes each way in the last 2 s, the screen pictures that changed nothing (their checksum the same before and after), and how much of the screen changed for the bytes it took");
            ui.add_space(4.0);
        }); }

        if self.slots.page != crate::slots::Page::Messages {
            self.slots_page(ctx);
            return;
        }

        egui::SidePanel::left("dbg_bps").show_separator_line(false).resizable(true).default_width(340.0).frame(panel()).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {   // (the analyzer can be long)
            compact(ui);
            ui.heading("Breakpoints");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Stop when the firmware says hello").clicked() { debug::with_breakpoints(|b| b.push(Breakpoint::new(What::SaysHello))) }
                if ui.button("Stop at the sound name").clicked() { debug::with_breakpoints(|b| b.push(Breakpoint::new(What::Kind(Kind::SoundName)))) }
                if ui.button("Stop at Key Lights").clicked() { debug::with_breakpoints(|b| b.push(Breakpoint::new(What::Kind(Kind::KeyLights)))) }
            });
            ui.separator();
            let mut remove = None;
            debug::with_breakpoints(|bps| {
                if bps.is_empty() {
                    ui.label(RichText::new("None yet: add one below, or click a message in the log.").color(grey()));
                }
                for (i, bp) in bps.iter_mut().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut bp.enabled, "");
                        dot(ui, if bp.log_only { blue() } else { red() });
                        ui.label(bp.label()).on_hover_text(if bp.log_only { "Log only: marks the log, never stops" } else { "Stops the app here" });
                        ui.label(RichText::new(format!("{} hits", bp.hits)).color(grey()));
                        if ui.small_button("Remove").clicked() { remove = Some(i) }
                    });
                }
                if let Some(i) = remove { bps.remove(i); }
            });
            ui.separator();
            ui.label(RichText::new("Add a breakpoint").strong());
            let ch = choices();
            egui::ComboBox::from_id_salt("dbg_pick").width(ui.available_width() - 8.0).selected_text(ch[self.dbg.pick.min(ch.len() - 1)].0.clone()).show_ui(ui, |ui| {
                for (i, (n, _)) in ch.iter().enumerate() {
                    ui.selectable_value(&mut self.dbg.pick, i, n);
                }
            });
            let bytes = matches!(ch[self.dbg.pick.min(ch.len() - 1)].1, What::Bytes(_));
            if bytes {
                ui.horizontal(|ui| { ui.label("Bytes"); ui.add(egui::TextEdit::singleline(&mut self.dbg.pattern).desired_width(ui.available_width() - 8.0).font(egui::TextStyle::Monospace)).on_hover_text("Hex, ?? for any byte"); });
            }
            ui.horizontal(|ui| {
                ui.label("Way");
                ui.selectable_value(&mut self.dbg.dir, 0, "both");
                ui.selectable_value(&mut self.dbg.dir, 1, "from FM-1");
                ui.selectable_value(&mut self.dbg.dir, 2, "to FM-1");
            });
            ui.horizontal(|ui| { ui.label("Only the port with"); ui.add(egui::TextEdit::singleline(&mut self.dbg.port).desired_width(ui.available_width() - 8.0)); });
            ui.horizontal(|ui| {
                ui.label("Stop after the first");
                ui.add(egui::TextEdit::singleline(&mut self.dbg.skip).desired_width(40.0));
                ui.label("hits");
            });
            ui.checkbox(&mut self.dbg.log_only, "Log only (mark the log, don't stop)");
            if ui.button("Add").clicked() {
                let what = if bytes {
                    debug::parse_pattern(&self.dbg.pattern).map(What::Bytes)
                } else {
                    Some(ch[self.dbg.pick.min(ch.len() - 1)].1.clone())
                };
                match what {
                    Some(w) => {
                        let mut bp = Breakpoint::new(w);
                        bp.dir = [None, Some(Dir::In), Some(Dir::Out)][self.dbg.dir];
                        bp.port = self.dbg.port.trim().to_string();
                        bp.skip_first = self.dbg.skip.trim().parse().unwrap_or(0);
                        bp.log_only = self.dbg.log_only;
                        debug::with_breakpoints(|b| b.push(bp));
                        self.dbg.note.clear();
                    }
                    None => self.dbg.note = "Those bytes aren't hex (e.g. F0 7D 46 53 ??)".into(),
                }
            }
            if !self.dbg.note.is_empty() {
                ui.add(egui::Label::new(RichText::new(&self.dbg.note).color(amber())).wrap());
            }
            ui.separator();
            egui::CollapsingHeader::new(RichText::new("Protocol analyzer").strong()).default_open(true).show(ui, |ui| {
                self.analyzer_table(ui);
            });
            ui.collapsing("How many of each", |ui| {
                egui::Grid::new("dbg_counts").striped(true).show(ui, |ui| {
                    for (k, n) in debug::counts() {
                        ui.label(k.name());
                        ui.label(n.to_string());
                        ui.end_row();
                    }
                });
            });
        });
        });

        // the log, at the bottom
        egui::TopBottomPanel::bottom("dbg_log").show_separator_line(false).resizable(true).default_height(270.0).frame(panel()).show(ctx, |ui| {
            compact(ui);
            ui.horizontal_wrapped(|ui| {
                ui.heading("Messages");
                ui.checkbox(&mut self.dbg.hide_pictures, "Hide the screen's pictures");
                ui.checkbox(&mut self.dbg.follow, "Follow the newest");
                ui.add(egui::TextEdit::singleline(&mut self.dbg.filter).hint_text("Filter: kind, port, bytes").desired_width(180.0));
                if ui.button("Clear").clicked() { debug::clear_log() }
                if ui.button("Save the log…").clicked() {
                    let dir = dirs_home().join("Documents");
                    let f = dir.join(format!("FM-1 Big Screen debug log {}.txt", chrono_like()));
                    self.dbg.note = match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&f, debug::log_text())) {
                        Ok(()) => format!("Saved: {}", f.display()),
                        Err(e) => format!("Couldn't save: {e}"),
                    };
                }
            });
            let (hide, filt) = (self.dbg.hide_pictures, self.dbg.filter.to_lowercase());
            let rows = debug::log_snapshot(
                |e| {
                    (!hide || !e.kind.picture() || e.mark.is_some())
                        && (filt.is_empty() || e.kind.name().to_lowercase().contains(&filt) || e.port.to_lowercase().contains(&filt) || debug::hex(&e.bytes).to_lowercase().contains(&filt))
                },
                600,
            );
            let stopped_id = stop.as_ref().map(|s| s.event.id);
            let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if self.dbg.follow { scroll = scroll.stick_to_bottom(true) }
            // a header, then one row a message: fixed columns, long text cut short (hover for all of it)
            const COLS: [(&str, f32); 5] = [("#", 62.0), ("Time  +since last", 150.0), ("Way · port", 170.0), ("Kind", 220.0), ("What it says", 0.0)];
            ui.horizontal(|ui| {
                for (h, w) in COLS {
                    let w = if w == 0.0 { ui.available_width() } else { w };
                    cell(ui, w, RichText::new(h).color(grey()).strong().size(12.0));
                }
            });
            ui.add(egui::Separator::default().spacing(2.0));
            scroll.show(ui, |ui| {
                let mut prev_t = None;
                for e in &rows {
                    let here = Some(e.id) == stopped_id;
                    let sel = self.dbg.selected.as_ref().map(|s| s.id) == Some(e.id);
                    let mono = |s: String| {
                        let t = RichText::new(s).monospace().size(12.0).color(ink());
                        if here { t.background_color(hilite()).strong() } else { t }
                    };
                    let kind = if e.answers_hello && !e.kind.says_hello() { format!("{} (hello answer)", e.kind.name()) } else { e.kind.name().to_string() };
                    let what = match &e.mark { Some(m) => m.clone(), None => debug::summary(e.dir, &e.bytes) };
                    let r = ui.horizontal(|ui| {
                        cell(ui, COLS[0].1, mono(format!("#{}", e.id)));
                        cell(ui, COLS[1].1, mono(format!("{:8.3}{}", e.t, prev_t.map_or(String::new(), |p: f64| format!("  +{:.0} ms", (e.t - p) * 1000.0)))));
                        cell(ui, COLS[2].1, mono(format!("{} {}", if e.dir == Dir::In { "from" } else { "to  " }, short(&e.port))));
                        cell(ui, COLS[3].1, mono(kind.clone()));
                        let w = ui.available_width();
                        let t = mono(what.clone());
                        cell(ui, w, if e.mark.is_some() { t.color(blue()) } else { t });
                    });
                    let resp = ui.interact(r.response.rect, ui.id().with(("row", e.id)), egui::Sense::click());
                    if sel {
                        ui.painter().rect_stroke(r.response.rect.expand(1.0), 2.0, egui::Stroke::new(1.5_f32, blue()), egui::StrokeKind::Outside);
                    }
                    if resp.clicked() { self.dbg.selected = Some(e.clone()) }
                    resp.on_hover_text(format!("{kind}\n{what}\n{}", debug::hex(&e.bytes)));
                    prev_t = Some(e.t);
                }
            });
        });

        egui::CentralPanel::default().frame(panel()).show(ctx, |ui| {
            compact(ui);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // the message: the stopped one, or one picked in the log
                let (ev, full) = match (&self.dbg.selected, &stop) {
                    (Some(e), _) => (Some(e.clone()), e.bytes.clone()),
                    (None, Some(s)) => (Some(s.event.clone()), s.full.clone()),
                    _ => (None, vec![]),
                };
                match ev {
                    Some(e) => {
                        let (kind, fields) = debug::decode(e.dir, &full);
                        ui.horizontal_wrapped(|ui| {
                            ui.heading(RichText::new(kind.name()).color(ink()).strong());
                            ui.label(RichText::new(format!("#{} · {} {} · {} bytes", e.id, if e.dir == Dir::In { "from" } else { "to" }, e.port, e.len)).color(grey()));
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Stop on this kind").clicked() {
                                debug::with_breakpoints(|b| b.push(Breakpoint::new(What::Kind(kind))));
                            }
                            if ui.small_button("Stop on these bytes").clicked() {
                                let p = full.iter().take(6).map(|b| Some(*b)).collect();
                                debug::with_breakpoints(|b| b.push(Breakpoint::new(What::Bytes(p))));
                            }
                            if ui.small_button("Copy as hex").clicked() { ui.ctx().copy_text(debug::hex(&full)) }
                            if ui.small_button("Send it again…").clicked() { self.dbg.send = debug::hex(&full); self.dbg.send_to = e.port.clone(); }
                        });
                        let vw = (ui.available_width() - 170.0).max(120.0);
                        egui::Grid::new("dbg_fields").num_columns(2).striped(true).min_col_width(150.0).max_col_width(vw).show(ui, |ui| {
                            for (k, v) in &fields {
                                ui.label(RichText::new(k).color(grey()));
                                ui.add(egui::Label::new(RichText::new(v).monospace().color(ink())).wrap());
                                ui.end_row();
                            }
                        });
                        ui.add_space(4.0);
                        egui::Frame::new().fill(pick((246, 247, 249), (22, 25, 30))).stroke(egui::Stroke::new(1.0_f32, line())).corner_radius(4.0).inner_margin(8.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::horizontal().id_salt("dump").show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(debug::dump(&full[..full.len().min(512)])).monospace().size(12.0).color(ink())).extend());
                            });
                        });
                        if e.len > full.len() || full.len() > 512 {
                            ui.label(RichText::new(format!("(the first {} of {} bytes)", full.len().min(512), e.len)).color(grey()));
                        }
                    }
                    None => {
                        ui.heading("Nothing stopped");
                        ui.add_space(2.0);
                        ui.label("Add a breakpoint on the left (\"When the firmware says hello\" is a good first one), or press Pause (F6) to stop at the next message. Click any message in the log to see it decoded.");
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.heading("The app's state");
                    if stop.is_some() && !self.dbg.before.is_empty() {
                        ui.label(RichText::new(" highlighted: changed since the last stop ").color(ink()).background_color(hilite()).size(12.0));
                    }
                });
                let vw = (ui.available_width() - 250.0).max(120.0);
                egui::Grid::new("dbg_state").num_columns(2).striped(true).min_col_width(230.0).max_col_width(vw).show(ui, |ui| {
                    for (k, v) in &self.dbg.now_state {
                        let ticking = k.ends_with("linked") || k.ends_with("last screen") || k.ends_with("screen since");
                        let changed = stop.is_some() && !ticking && self.dbg.before.iter().find(|(bk, _)| bk == k).is_some_and(|(_, bv)| bv != v);
                        ui.label(RichText::new(k).color(grey()));
                        let t = RichText::new(v).monospace().color(ink());
                        ui.add(egui::Label::new(if changed { t.background_color(hilite()).strong() } else { t }).wrap());
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.heading("Send bytes to an FM-1");
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.dbg.send).desired_width((ui.available_width() - 260.0).clamp(160.0, 420.0)).font(egui::TextStyle::Monospace));
                    let ports: Vec<String> = std::iter::once(self.port.clone()).chain(self.others.iter().map(|u| u.port.clone())).collect();
                    if self.dbg.send_to.is_empty() || !ports.contains(&self.dbg.send_to) { self.dbg.send_to = self.port.clone() }
                    egui::ComboBox::from_id_salt("dbg_to").selected_text(short(&self.dbg.send_to)).show_ui(ui, |ui| {
                        for p in &ports { ui.selectable_value(&mut self.dbg.send_to, p.clone(), p); }
                    });
                    if ui.button("Send").clicked() {
                        let bytes: Option<Vec<u8>> = debug::parse_pattern(&self.dbg.send).and_then(|p| p.into_iter().collect());
                        let link = if self.dbg.send_to == self.port { self.link.as_ref() } else { self.others.iter().find(|u| u.port == self.dbg.send_to).and_then(|u| u.link.as_ref()) };
                        self.dbg.note = match (bytes, link) {
                            (Some(b), Some(l)) => {
                                debug::check(&l.name, Dir::Out, &b, "debugger", false);
                                match l.out.lock().unwrap().send(&b) { Ok(()) => format!("Sent {} bytes", b.len()), Err(e) => format!("Not sent: {e}") }
                            }
                            (None, _) => "Those aren't hex bytes".into(),
                            (_, None) => "That FM-1 isn't linked".into(),
                        };
                    }
                });
                ui.add(egui::Label::new(RichText::new("e.g. F0 7D 46 4C 01 F7 asks which firmware · F0 7D 46 53 07 0A 01 F7 presses PLAY").color(grey()).size(12.0)).wrap());
            });
        });
    }
}

/// This window's own size of type (the app's is big, for reading the FM-1; this window is for detail). Only these
/// panels: the FM-1's window keeps its big type.
pub(crate) fn compact(ui: &mut egui::Ui) {
    use egui::{FontFamily, FontId, TextStyle};
    ui.style_mut().text_styles = [
        (TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    ui.style_mut().spacing.button_padding = egui::vec2(8.0, 4.0);
    ui.style_mut().spacing.interact_size.y = 22.0;
    ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);
    let mut v = if dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(ink());
    v.panel_fill = paper();
    v.window_fill = paper();
    v.extreme_bg_color = pick((250, 251, 252), (24, 27, 33));   // inside text boxes
    v.faint_bg_color = pick((244, 246, 249), (24, 27, 33));
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, line());
    // text boxes and buttons: a visible outline
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, pick((178, 186, 196), (80, 88, 100)));
    v.widgets.inactive.weak_bg_fill = pick((240, 242, 245), (34, 38, 46));
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, blue());
    v.selection.bg_fill = pick((205, 224, 250), (30, 60, 110));
    v.selection.stroke = egui::Stroke::new(1.0_f32, blue());
    ui.style_mut().visuals = v;
}

/// Each panel: a card on the gutter, with room inside and around it, rounded, with a soft shadow.
pub(crate) fn panel() -> egui::Frame {
    egui::Frame::new().fill(paper()).inner_margin(egui::Margin::symmetric(18, 14)).outer_margin(egui::Margin::same(7))
        .corner_radius(10.0).stroke(egui::Stroke::new(1.0_f32, line()))
        .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(if dark() { 90 } else { 28 }) })
}

/// The gutter round the debugger's cards (and its header): a shade off the cards.
pub(crate) fn gutter() -> Color32 { pick((236, 238, 242), (0x0c, 0x0d, 0x10)) }

/// A column of the log: this wide, its text cut short to fit.
fn cell(ui: &mut egui::Ui, w: f32, t: RichText) {
    ui.allocate_ui_with_layout(egui::vec2(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(w);
        ui.add(egui::Label::new(t).truncate());
    });
}

fn dot(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 5.0, c);
}

fn short(port: &str) -> String {
    if port.chars().count() > 22 { port.chars().take(21).collect::<String>() + "…" } else { port.to_string() }
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(Into::into).unwrap_or_else(|| ".".into())
}

/// A file-name-safe time: seconds since 1970 (no extra crate).
fn chrono_like() -> String {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or("now".into(), |d| d.as_secs().to_string())
}
