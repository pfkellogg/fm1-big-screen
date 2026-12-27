//! Every slider in the app, drawn as the main page's Volume / Pitch / Mod faders (controls.rs draws with `fader` too, so
//! they can't drift apart): a dark well with tick marks, a black slot, a rubber cap with a white line. Lying down in a row
//! of text, or (`strip`) upright as a mixer's channel: the value over it, the name under it. The value: drag it, or click
//! and type. The same builder calls as egui's Slider, so each place that makes one reads as before.

use eframe::egui::{self, emath, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::ops::RangeInclusive;

const AMBER: Color32 = Color32::from_rgb(236, 176, 52);
const VALUE: Color32 = Color32::from_rgb(226, 231, 236);
const NAME: Color32 = Color32::from_rgb(0xc9, 0xce, 0xd9);

/// The fader itself in `well` (its slot 12 shorter at either end), its cap at `t` 0..1 (bottom to top, or left to right).
/// `live`: it has a value to show (a white line; grey: not known yet).
pub fn fader(p: &egui::Painter, well: Rect, t: f32, upright: bool, lit: bool, live: bool) {
    // drawn along `l` (the slot) and across `w`; put(): from there to the screen
    let (l, w) = if upright { (well.height() - 24.0, well.width()) } else { (well.width() - 24.0, well.height()) };
    let c = well.center();
    let put = |along: f32, across: f32, dl: f32, dw: f32| {
        if upright {
            Rect::from_center_size(Pos2::new(c.x + across, c.y - along), Vec2::new(dw, dl))
        } else {
            Rect::from_center_size(Pos2::new(c.x + along, c.y + across), Vec2::new(dl, dw))
        }
    };
    p.rect_filled(well, 9.0, Color32::from_rgb(0x1b, 0x1c, 0x20));
    p.rect_filled(put(0.0, 0.0, l, (w * 0.2).min(9.0)), 4.5, Color32::BLACK);
    for i in 0..=10 {
        for side in [-0.295, 0.295] {
            p.rect_filled(put(l * (i as f32 / 10.0 - 0.5), w * side, 1.5, w * 0.15), 0.0, Color32::from_rgb(0x3a, 0x3c, 0x42));
        }
    }
    let ch = (l * 0.2).clamp(14.0, 34.0);
    let at = (t.clamp(0.0, 1.0) - 0.5) * (l - ch);
    let cap = put(at, 0.0, ch, w * 0.82);
    p.rect_filled(cap.translate(Vec2::new(0.0, if upright { 4.0 } else { 2.5 })), 7.0, Color32::from_black_alpha(140));   // its shadow
    p.rect_filled(cap, 7.0, Color32::from_rgb(0x1c, 0x1d, 0x21));
    let (half, r) = if upright {
        (Rect::from_min_max(cap.min, Pos2::new(cap.right(), cap.center().y)), egui::CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 })
    } else {
        (Rect::from_min_max(cap.min, Pos2::new(cap.center().x, cap.bottom())), egui::CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 })
    };
    p.rect_filled(half, r, if lit { Color32::from_rgb(0x58, 0x59, 0x60) } else { Color32::from_rgb(0x3c, 0x3d, 0x42) });
    p.rect_filled(put(at, 0.0, 3.0, w * 0.82), 0.0, if live { Color32::from_rgb(0xf2, 0xf2, 0xee) } else { Color32::from_gray(130) });
}

type Fmt<'a> = Box<dyn 'a + Fn(f64, RangeInclusive<usize>) -> String>;

pub struct ProSlider<'a> {
    get: Box<dyn 'a + FnMut(Option<f64>) -> f64>,
    range: RangeInclusive<f64>,
    text: String,
    suffix: String,
    fixed: Option<usize>,
    max_dec: Option<usize>,
    show_value: bool,
    vertical: bool,
    strip: bool,
    log: bool,
    fmt: Option<Fmt<'a>>,
}

impl<'a> ProSlider<'a> {
    pub fn new<N: emath::Numeric>(value: &'a mut N, range: RangeInclusive<N>) -> Self {
        let (lo, hi) = (range.start().to_f64(), range.end().to_f64());
        ProSlider {
            get: Box::new(move |set| {
                if let Some(v) = set {
                    *value = N::from_f64(v);
                }
                value.to_f64()
            }),
            range: lo..=hi,
            text: String::new(),
            suffix: String::new(),
            fixed: None,
            max_dec: None,
            show_value: true,
            vertical: false,
            strip: false,
            log: false,
            fmt: None,
        }
    }
    pub fn text(mut self, t: impl Into<egui::WidgetText>) -> Self {
        self.text = t.into().text().to_string();
        self
    }
    pub fn suffix(mut self, s: impl ToString) -> Self {
        self.suffix = s.to_string();
        self
    }
    pub fn fixed_decimals(mut self, n: usize) -> Self {
        self.fixed = Some(n);
        self
    }
    pub fn max_decimals(mut self, n: usize) -> Self {
        self.max_dec = Some(n);
        self
    }
    pub fn show_value(mut self, on: bool) -> Self {
        self.show_value = on;
        self
    }
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }
    /// Upright, as a mixer's channel: the value over the fader, the name under it.
    pub fn strip(mut self) -> Self {
        self.vertical = true;
        self.strip = true;
        self
    }
    pub fn logarithmic(mut self, on: bool) -> Self {
        self.log = on;
        self
    }
    pub fn custom_formatter(mut self, f: impl 'a + Fn(f64, RangeInclusive<usize>) -> String) -> Self {
        self.fmt = Some(Box::new(f));
        self
    }

    fn lo_hi(&self) -> (f64, f64) {
        (*self.range.start(), *self.range.end())
    }
    /// 0..1 along the track for value `v`.
    fn to_t(&self, v: f64) -> f64 {
        let (lo, hi) = self.lo_hi();
        if hi == lo {
            return 0.0;
        }
        if self.log && lo > 0.0 && hi > 0.0 {
            ((v.max(lo) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
        } else {
            ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
        }
    }
    fn from_t(&self, t: f64) -> f64 {
        let (lo, hi) = self.lo_hi();
        let t = t.clamp(0.0, 1.0);
        let v = if self.log && lo > 0.0 && hi > 0.0 { lo * (hi / lo).powf(t) } else { lo + (hi - lo) * t };
        match self.fixed.or(self.max_dec) {
            Some(d) => {
                let p = 10f64.powi(d as i32);
                (v * p).round() / p
            }
            None => v,
        }
    }
}

impl ProSlider<'_> {
    /// The fader, `size` big: dragged, clicked, or moved with the arrow keys.
    fn track(&mut self, ui: &mut egui::Ui, size: Vec2) -> egui::Response {
        let (well, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let l = if self.vertical { size.y } else { size.x } - 24.0;
        let ch = (l * 0.2).clamp(14.0, 34.0);
        if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked() || resp.drag_started()) {
            // (the cap's middle goes under the pointer)
            let along = if self.vertical { well.center().y - q.y } else { q.x - well.center().x };
            let v = self.from_t((along / (l - ch) + 0.5) as f64);
            if (v - (self.get)(None)).abs() > f64::EPSILON {
                (self.get)(Some(v));
                resp.mark_changed();
            }
        }
        if resp.has_focus() {
            let step = if self.vertical { [egui::Key::ArrowUp, egui::Key::ArrowDown] } else { [egui::Key::ArrowRight, egui::Key::ArrowLeft] };
            let d = ui.input(|i| i.key_pressed(step[0]) as i32 - i.key_pressed(step[1]) as i32);
            if d != 0 {
                let cur = (self.get)(None);
                let nv = self.from_t(self.to_t(cur) + d as f64 * 0.01);
                (self.get)(Some(nv));
                resp.mark_changed();
            }
        }
        let v = (self.get)(None);
        let hot = resp.hovered() || resp.dragged() || resp.has_focus();
        fader(ui.painter(), well, self.to_t(v) as f32, self.vertical, hot, true);
        if hot {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let label = self.text.clone();
        resp.widget_info(|| egui::WidgetInfo::slider(true, v, &label));
        resp
    }

    /// The value as text; true if it was dragged or typed.
    fn value(&mut self, ui: &mut egui::Ui, size: [f32; 2]) -> bool {
        let mut x = (self.get)(None);
        let (lo, hi) = self.lo_hi();
        let mut dv = egui::DragValue::new(&mut x).range(lo..=hi).suffix(self.suffix.clone()).speed(((hi - lo) / 200.0).max(1e-6));
        if let Some(d) = self.fixed {
            dv = dv.fixed_decimals(d);
        } else if let Some(d) = self.max_dec {
            dv = dv.max_decimals(d);
        }
        if let Some(f) = self.fmt.take() {
            dv = dv.custom_formatter(f);
        }
        let changed = ui.scope(|ui| {
            let vis = ui.visuals_mut();
            for s in [&mut vis.widgets.inactive, &mut vis.widgets.hovered, &mut vis.widgets.active] {
                s.weak_bg_fill = Color32::TRANSPARENT;
                s.bg_fill = Color32::TRANSPARENT;
                s.bg_stroke = Stroke::NONE;
            }
            vis.widgets.inactive.fg_stroke.color = VALUE;
            vis.widgets.hovered.fg_stroke.color = AMBER;
            vis.widgets.active.fg_stroke.color = AMBER;
            ui.add_sized(size, dv)
        }).inner.changed();
        if changed {
            (self.get)(Some(x));
        }
        changed
    }
}

/// A strip's height: the value, the well, the name.
pub const STRIP_H: f32 = 22.0 + 104.0 + 22.0 + 6.0;

impl egui::Widget for ProSlider<'_> {
    fn ui(mut self, ui: &mut egui::Ui) -> egui::Response {
        if self.strip {
            let name = ui.painter().layout_no_wrap(self.text.clone(), egui::FontId::proportional(16.0), NAME);
            let w = (name.size().x + 8.0).max(if self.fmt.is_some() { 120.0 } else { 72.0 });
            return ui.allocate_ui_with_layout(Vec2::new(w, STRIP_H), egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.set_min_width(w);
                ui.spacing_mut().item_spacing.y = 3.0;
                let typed = self.show_value && self.value(ui, [w.min(120.0), 22.0]);
                let mut resp = self.track(ui, Vec2::new(44.0, 104.0));
                if typed {
                    resp.mark_changed();
                }
                ui.label(egui::RichText::new(&self.text).size(16.0).color(NAME));
                resp
            }).inner;
        }
        let long = ui.spacing().slider_width.max(110.0);
        if self.vertical {
            return self.track(ui, Vec2::new(40.0, long.max(ui.available_height().min(150.0))));
        }
        let h = 30.0;
        // (as high as its fader from the start: the value and the name stand level with it)
        ui.allocate_ui_with_layout(Vec2::new(long, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().interact_size.y = h;
            ui.spacing_mut().button_padding.y = 0.0;
            let mut resp = self.track(ui, Vec2::new(long, h));
            if self.show_value {
                ui.add_space(4.0);
                if self.value(ui, [58.0, h]) {
                    resp.mark_changed();
                }
            }
            if !self.text.is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(&self.text).color(NAME));
            }
            resp
        }).inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_both_ways() {
        let mut v = 25.0f32;
        let s = ProSlider::new(&mut v, 0.0..=100.0).max_decimals(0);
        assert!((s.to_t(25.0) - 0.25).abs() < 1e-9);
        assert_eq!(s.from_t(0.333), 33.0);
        let mut f = 100.0f64;
        let l = ProSlider::new(&mut f, 10.0..=1000.0).logarithmic(true);
        assert!((l.to_t(100.0) - 0.5).abs() < 1e-9);
    }
}
