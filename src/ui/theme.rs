//! Colors and painting helpers shared by the views.

use eframe::egui::{
    self, Color32, FontId, Rect, Response, RichText, Sense, Ui, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

pub(super) const BASE: Color32 = Color32::from_rgb(16, 23, 31);
pub(super) const PANEL: Color32 = Color32::from_rgb(22, 32, 43);
pub(super) const FIELD: Color32 = Color32::from_rgb(8, 15, 23);
pub(super) const STRIPE: Color32 = Color32::from_rgb(19, 28, 38);
pub(super) const BORDER: Color32 = Color32::from_rgb(51, 70, 87);
pub(super) const INK: Color32 = Color32::from_rgb(233, 241, 247);
pub(super) const MUTED: Color32 = Color32::from_rgb(169, 188, 203);
pub(super) const HINT: Color32 = Color32::from_rgb(120, 138, 153);
pub(super) const ACCENT: Color32 = Color32::from_rgb(118, 228, 198);
pub(super) const SELECTED: Color32 = Color32::from_rgb(32, 66, 66);
pub(super) const WARNING: Color32 = Color32::from_rgb(255, 206, 132);
pub(super) const ERROR: Color32 = Color32::from_rgb(255, 161, 167);
pub(super) const ROW_HEIGHT: f32 = 24.0;

pub(super) fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(INK);
    visuals.panel_fill = BASE;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = FIELD;
    visuals.widgets.inactive.bg_fill = PANEL;
    visuals.widgets.inactive.weak_bg_fill = PANEL;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
    visuals.widgets.open.weak_bg_fill = PANEL;
    visuals.widgets.hovered.bg_fill = BORDER;
    visuals.widgets.hovered.weak_bg_fill = BORDER;
    visuals.selection.bg_fill = SELECTED;
    visuals.selection.stroke.color = ACCENT;
    ctx.set_visuals(visuals);
}

/// Placeholder text, dimmer than a typed value.
pub(super) fn hint(text: &str) -> RichText {
    RichText::new(text).color(HINT)
}

pub(super) fn level_color(level: Option<u8>) -> Color32 {
    match level {
        Some(1 | 2) => ERROR,
        Some(3) => WARNING,
        Some(4) => ACCENT,
        _ => MUTED,
    }
}

/// Text, color and width of a table cell.
pub(super) type Cell<'a> = (&'a str, Color32, f32);

/// Allocates and paints a row, with the state colors shared by every table.
pub(super) fn row(ui: &mut Ui, index: usize, active: bool, cells: &[Cell<'_>]) -> Response {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if active || response.has_focus() {
        SELECTED
    } else if response.hovered() {
        PANEL
    } else if index.is_multiple_of(2) {
        STRIPE
    } else {
        BASE
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    paint_cells(ui, rect, cells);
    response.widget_info(|| {
        let label: Vec<_> = cells.iter().map(|(text, ..)| *text).collect();
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            active,
            label.join(" Â· "),
        )
    });
    response
}

pub(super) fn header(ui: &mut Ui, cells: &[Cell<'_>]) -> (Rect, Response) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(rect, 0.0, PANEL);
    paint_cells(ui, rect, cells);
    (rect, response)
}

pub(super) fn paint_cells(ui: &Ui, rect: Rect, cells: &[Cell<'_>]) {
    let mut x = rect.left();
    for (value, color, width) in cells {
        let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(*width, rect.height()));
        let clip = cell.intersect(rect).shrink2(vec2(5.0, 0.0));
        if clip.is_positive() {
            let mut job = LayoutJob::simple_singleline(
                (*value).to_owned(),
                FontId::proportional(12.0),
                *color,
            );
            job.wrap = TextWrapping::truncate_at_width(clip.width());
            let galley = ui.painter().layout_job(job);
            let top = clip.center().y - galley.size().y / 2.0;
            ui.painter().galley(pos2(clip.left(), top), galley, *color);
        }
        x += width;
    }
}
