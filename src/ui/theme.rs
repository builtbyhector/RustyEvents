//! Colors and painting helpers shared by the views.

use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, Response,
    RichText, Sense, Stroke, SystemTheme, Theme, ThemePreference, Ui, ViewportCommand, Visuals,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

static LIGHT: AtomicBool = AtomicBool::new(false);

macro_rules! palette {
    ($($name:ident: $dark:expr, $light:expr;)*) => {
        $(pub(super) fn $name() -> Color32 {
            let value: u32 = if LIGHT.load(Ordering::Relaxed) { $light } else { $dark };
            let [_, red, green, blue] = value.to_be_bytes();
            Color32::from_rgb(red, green, blue)
        })*
    };
}

// Name: dark, light. Every text color reaches a contrast of 4.5 over `base` and `panel`.
palette! {
    base: 0x10171F, 0xFFFFFF;
    panel: 0x16202B, 0xF1F5F7;
    field: 0x080F17, 0xFFFFFF;
    stripe: 0x131C26, 0xF8FAFB;
    hover: 0x1E2C39, 0xE4EBEF;
    border: 0x334657, 0xC9D4DB;
    ink: 0xE9F1F7, 0x14212B;
    muted: 0xA9BCCB, 0x465863;
    hint: 0x8398A9, 0x5C6E7A;
    accent: 0x76E4C6, 0x0A6F5A;
    selected: 0x204242, 0xCDEBE3;
    warning: 0xFFCE84, 0x8A5200;
    error: 0xFFA1A7, 0xB3261E;
}

pub(super) const ROW_HEIGHT: f32 = 24.0;

/// Installs both themes and the interface font of Windows.
pub(super) fn install(ctx: &egui::Context) {
    for theme in [Theme::Dark, Theme::Light] {
        LIGHT.store(theme == Theme::Light, Ordering::Relaxed);
        ctx.set_visuals_of(theme, visuals(theme));
    }
    follow(ctx);
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = vec2(7.0, 4.0);
        style.spacing.menu_margin = egui::Margin::same(6);
    });
    // Without this file the fonts of egui remain.
    let folder = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let path = std::path::Path::new(&folder).join("Fonts\\segoeui.ttf");
    if let Ok(bytes) = fs::read(path) {
        let mut fonts = FontDefinitions::default();
        let name = "Segoe UI";
        let font = FontData::from_owned(bytes).into();
        fonts.font_data.insert(name.into(), font);
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, name.into());
        }
        ctx.set_fonts(fonts);
    }
}

/// Applies the choice of the user, also to the frame that Windows draws.
pub(super) fn choose(ctx: &egui::Context, preference: ThemePreference) {
    ctx.set_theme(preference);
    let system = match preference {
        ThemePreference::System => SystemTheme::SystemDefault,
        ThemePreference::Dark => SystemTheme::Dark,
        ThemePreference::Light => SystemTheme::Light,
    };
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(system));
}

/// Uses the palette of the theme in force, which can follow the one of Windows.
pub(super) fn follow(ctx: &egui::Context) {
    LIGHT.store(ctx.theme() == Theme::Light, Ordering::Relaxed);
}

fn visuals(theme: Theme) -> Visuals {
    let mut visuals = theme.default_visuals();
    visuals.override_text_color = Some(ink());
    visuals.panel_fill = base();
    visuals.window_fill = panel();
    visuals.window_stroke = Stroke::new(1.0_f32, border());
    visuals.extreme_bg_color = field();
    visuals.faint_bg_color = stripe();
    visuals.hyperlink_color = accent();
    visuals.selection.bg_fill = selected();
    visuals.selection.stroke = Stroke::new(1.0_f32, accent());
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border());
    for (state, fill) in [
        (&mut widgets.inactive, panel()),
        (&mut widgets.open, hover()),
        (&mut widgets.hovered, hover()),
        (&mut widgets.active, selected()),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, border());
        state.fg_stroke.color = ink();
        state.corner_radius = CornerRadius::same(4);
        state.expansion = 0.0;
    }
    visuals
}

/// Placeholder text, dimmer than a typed value.
pub(super) fn hint_text(text: &str) -> RichText {
    RichText::new(text).color(hint())
}

pub(super) fn level_color(level: Option<u8>) -> Color32 {
    match level {
        Some(1 | 2) => error(),
        Some(3) => warning(),
        Some(4) => accent(),
        _ => muted(),
    }
}

/// Text, color and width of a table cell.
pub(super) type Cell<'a> = (&'a str, Color32, f32);

/// Allocates and paints a row, with the state colors shared by every table.
pub(super) fn row(ui: &mut Ui, index: usize, active: bool, cells: &[Cell<'_>]) -> Response {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if active || response.has_focus() {
        selected()
    } else if response.hovered() {
        hover()
    } else if index.is_multiple_of(2) {
        stripe()
    } else {
        base()
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    paint_cells(ui, rect, cells);
    response.widget_info(|| {
        // An icon has no text and a hidden column has no width.
        let visible = cells
            .iter()
            .filter(|(text, _, width)| !text.is_empty() && *width > 0.0);
        let label: Vec<_> = visible.map(|(text, ..)| *text).collect();
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            active,
            label.join(" · "),
        )
    });
    response
}

pub(super) fn header(ui: &mut Ui, cells: &[Cell<'_>]) -> (Rect, Response) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(rect, 0.0, panel());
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
