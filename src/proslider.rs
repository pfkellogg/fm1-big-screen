//! Every slider in the app, drawn like a studio plugin's: a rounded dark track that fills in amber up to the value,
//! a round light knob with a soft shadow (an amber ring while hovered, a halo while held), then the value as plain
//! text (drag it, or click it and type) and the name, muted. The same builder calls as egui's Slider, so each place
//! that makes one reads as before.

use eframe::egui::{self, emath, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::ops::RangeInclusive;

const AMBER: Color32 = Color32::from_rgb(236, 176, 52);
const TRACK: Color32 = Color32::from_rgb(46, 53, 60);
const TRACK_EDGE: Color32 = Color32::from_rgb(24, 28, 32);
const KNOB: Color32 = Color32::from_rgb(232, 236, 240);
const VALUE: Color32 = Color32::from_rgb(226, 231, 236);
const NAME: Color32 = Color32::from_rgb(150, 160, 170);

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

impl egui::Widget for ProSlider<'_> {
    fn ui(mut self, ui: &mut egui::Ui) -> egui::Response {
        let long = ui.spacing().slider_width.max(110.0);
        let h = ui.spacing().interact_size.y.max(22.0);
        let knob_r = 7.5;
        let size = if self.vertical { Vec2::new(h, long) } else { Vec2::new(long, h) };
        let inner = ui.horizontal(|ui| {
            let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            // the track runs between the knob's centre at either end
            let (a, b) = if self.vertical {
                (Pos2::new(rect.center().x, rect.bottom() - knob_r - 1.0), Pos2::new(rect.center().x, rect.top() + knob_r + 1.0))
            } else {
                (Pos2::new(rect.left() + knob_r + 1.0, rect.center().y), Pos2::new(rect.right() - knob_r - 1.0, rect.center().y))
            };
            let along = |p: Pos2| -> f64 {
                let ab = b - a;
                (((p - a).dot(ab)) / ab.length_sq().max(1.0)) as f64
            };
            if let Some(p) = resp.interact_pointer_pos() {
                if resp.dragged() || resp.clicked() || resp.drag_started() {
                    let v = self.from_t(along(p));
                    let cur = (self.get)(None);
                    if (v - cur).abs() > f64::EPSILON {
                        (self.get)(Some(v));
                        resp.mark_changed();
                    }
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
            let t = self.to_t(v) as f32;
            let at = a + (b - a) * t;
            let p = ui.painter();
            let w = 6.0;
            let r = egui::CornerRadius::same(3);
            let track = Rect::from_two_pos(a, b).expand2(if self.vertical { Vec2::new(w / 2.0, w / 2.0) } else { Vec2::new(w / 2.0, w / 2.0) });
            p.rect(track, r, TRACK, Stroke::new(1.0, TRACK_EDGE), egui::StrokeKind::Outside);
            let fill = Rect::from_two_pos(a, at).expand(w / 2.0);
            if t > 0.0 {
                p.rect_filled(fill, r, AMBER);
            }
            let hot = resp.hovered() || resp.dragged() || resp.has_focus();
            if resp.dragged() {
                p.circle_filled(at, knob_r + 5.0, AMBER.gamma_multiply(0.22));
            }
            p.circle_filled(at + Vec2::new(0.0, 1.5), knob_r + 0.5, Color32::from_black_alpha(110));   // shadow
            p.circle(at, knob_r, KNOB, Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { AMBER } else { Color32::from_rgb(120, 128, 136) }));
            p.circle_filled(at, 2.0, if hot { AMBER } else { Color32::from_rgb(150, 158, 166) });
            if hot {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let label = self.text.clone();
            resp.widget_info(|| egui::WidgetInfo::slider(true, v, &label));
            if self.show_value {
                ui.add_space(4.0);
                let mut x = v;
                let (lo, hi) = self.lo_hi();
                let mut dv = egui::DragValue::new(&mut x).range(lo..=hi).suffix(self.suffix.clone())
                    .speed(((hi - lo) / 200.0).max(1e-6));
                if let Some(d) = self.fixed {
                    dv = dv.fixed_decimals(d);
                } else if let Some(d) = self.max_dec {
                    dv = dv.max_decimals(d);
                }
                if let Some(f) = self.fmt.take() {
                    dv = dv.custom_formatter(f);
                }
                let r2 = ui.scope(|ui| {
                    let vis = ui.visuals_mut();
                    for s in [&mut vis.widgets.inactive, &mut vis.widgets.hovered, &mut vis.widgets.active] {
                        s.weak_bg_fill = Color32::TRANSPARENT;
                        s.bg_fill = Color32::TRANSPARENT;
                    }
                    vis.widgets.inactive.fg_stroke.color = VALUE;
                    vis.widgets.hovered.fg_stroke.color = AMBER;
                    vis.widgets.active.fg_stroke.color = AMBER;
                    ui.add_sized([58.0, h], dv)
                }).inner;
                if r2.changed() {
                    (self.get)(Some(x));
                    resp.mark_changed();
                }
            }
            if !self.text.is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(&self.text).color(NAME));
            }
            resp
        });
        inner.inner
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
