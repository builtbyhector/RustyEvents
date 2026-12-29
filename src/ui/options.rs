//! User preferences and the menu that changes them.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, Ui};
use wintrace::{access, eventlog, indexer::IndexConfig, platform};

use super::{
    Scope, WinTrace,
    text::{self, Language},
    theme,
};

/// Channels remembered between sessions, so that a damaged file cannot grow without limit.
const MAX_CHANNELS: usize = 2000;

/// Choices kept between sessions. Searches, filters and file paths are never stored.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Preferences {
    /// `None` follows the language of Windows.
    pub(super) language: Option<Language>,
    pub(super) automatic_summary: bool,
    pub(super) include_empty: bool,
    pub(super) scope: Option<Scope>,
    /// Size of the window that is not maximized, without the zoom of the interface.
    pub(crate) window: Option<[f32; 2]>,
    pub(crate) maximized: bool,
    pub(super) zoom: f32,
    pub(super) sidebar: f32,
    pub(super) details: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: None,
            automatic_summary: false,
            include_empty: false,
            scope: None,
            window: None,
            maximized: false,
            zoom: 1.0,
            sidebar: 236.0,
            details: 150.0,
        }
    }
}

impl Preferences {
    /// Location next to the indexes.
    pub(crate) fn path(config: &IndexConfig) -> PathBuf {
        config.directory.with_file_name("preferences.txt")
    }

    pub(crate) fn load(path: &Path) -> Self {
        // A missing file is the first run.
        fs::read_to_string(path).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    /// Reads `key=value` lines. Unknown or invalid ones keep the default.
    fn parse(text: &str) -> Self {
        let mut preferences = Self::default();
        let mut channels: Vec<Arc<str>> = Vec::new();
        let size = |value: &str, least: f32, most: f32| {
            let value: f32 = value.parse().ok()?;
            value.is_finite().then(|| value.clamp(least, most))
        };
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "language" => {
                    preferences.language = match value {
                        "es" => Some(Language::Spanish),
                        "en" => Some(Language::English),
                        _ => None,
                    }
                }
                "automatic_summary" => preferences.automatic_summary = value == "true",
                "include_empty" => preferences.include_empty = value == "true",
                "maximized" => preferences.maximized = value == "true",
                "window" => {
                    preferences.window = value.split_once('x').and_then(|(width, height)| {
                        Some([
                            size(width, 400.0, 10_000.0)?,
                            size(height, 300.0, 10_000.0)?,
                        ])
                    });
                }
                "zoom" => preferences.zoom = size(value, 0.5, 3.0).unwrap_or(1.0),
                "sidebar" => preferences.sidebar = size(value, 180.0, 420.0).unwrap_or(236.0),
                "details" => preferences.details = size(value, 40.0, 2000.0).unwrap_or(150.0),
                "all_channels" if value == "true" => preferences.scope = Some(Scope::All),
                "channel"
                    if channels.len() < MAX_CHANNELS
                        && !value.is_empty()
                        && !eventlog::is_file(value) =>
                {
                    channels.push(value.into());
                }
                _ => {}
            }
        }
        if preferences.scope.is_none() && !channels.is_empty() {
            preferences.scope = Some(Scope::Channels(channels));
        }
        preferences
    }

    fn serialize(&self) -> String {
        let language = match self.language {
            None => "auto",
            Some(Language::Spanish) => "es",
            Some(Language::English) => "en",
        };
        let mut text = format!(
            "language={language}\nautomatic_summary={}\ninclude_empty={}\nmaximized={}\nzoom={}\nsidebar={}\ndetails={}\n",
            self.automatic_summary,
            self.include_empty,
            self.maximized,
            self.zoom,
            self.sidebar,
            self.details
        );
        if let Some([width, height]) = self.window {
            text.push_str(&format!("window={width}x{height}\n"));
        }
        match &self.scope {
            Some(Scope::All) => text.push_str("all_channels=true\n"),
            Some(Scope::Channels(channels)) => {
                // A path would reveal what files the user has examined.
                for channel in channels.iter().filter(|name| !eventlog::is_file(name)) {
                    text.push_str(&format!("channel={channel}\n"));
                }
            }
            None => {}
        }
        text
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        // The complete file replaces the previous one, even if two viewers close at once.
        let partial = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&partial, self.serialize())?;
        fs::rename(&partial, path).inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })
    }

    pub(super) fn apply_language(&self) {
        text::set_language(self.language.unwrap_or_else(|| {
            if platform::prefers_spanish() {
                Language::Spanish
            } else {
                Language::English
            }
        }));
    }
}

impl WinTrace {
    pub(super) fn options_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(text::options(), |ui| {
            ui.set_min_width(220.0);
            // Menus hide the outline that shows where an empty box is.
            let outline = ui.ctx().style().visuals.widgets.inactive.bg_stroke;
            ui.visuals_mut().widgets.inactive.bg_stroke = outline;
            ui.colored_label(theme::MUTED, text::language());
            let before = self.preferences.language;
            for (language, label) in [
                (None, text::language_automatic()),
                (Some(Language::Spanish), "Español"),
                (Some(Language::English), "English"),
            ] {
                ui.radio_value(&mut self.preferences.language, language, label);
            }
            if before != self.preferences.language {
                self.preferences.apply_language();
                self.save_preferences();
                if self.invalid_input.is_some() {
                    self.run();
                }
            }
            ui.separator();
            if ui
                .checkbox(
                    &mut self.preferences.automatic_summary,
                    text::automatic_summary(),
                )
                .on_hover_text(text::automatic_summary_hint())
                .changed()
            {
                self.save_preferences();
                if self.preferences.automatic_summary && self.analysis.is_none() {
                    self.analyse();
                }
            }
            ui.separator();
            if access::is_elevated() {
                ui.colored_label(theme::WARNING, text::preferences_not_saved());
            }
            ui.colored_label(
                theme::MUTED,
                concat!("WinTrace ", env!("CARGO_PKG_VERSION")),
            );
        });
    }

    /// Collects the state worth remembering of the window.
    pub(super) fn track_window(&mut self, ctx: &egui::Context) {
        let preferences = &mut self.preferences;
        preferences.zoom = ctx.zoom_factor();
        ctx.input(|input| {
            let viewport = input.viewport();
            preferences.maximized = viewport.maximized.unwrap_or(false);
            let hidden = preferences.maximized || viewport.minimized.unwrap_or(false);
            if let Some(rect) = viewport.inner_rect.filter(|_| !hidden) {
                preferences.window = Some([
                    rect.width() * preferences.zoom,
                    rect.height() * preferences.zoom,
                ]);
            }
        });
    }

    pub(super) fn save_preferences(&mut self) {
        // An elevated process does not write to a profile that other programs control.
        if access::is_elevated() {
            return;
        }
        self.preferences.include_empty = self.sidebar.include_empty;
        self.preferences.scope = Some(self.scope.clone());
        if let Err(error) = self.preferences.save(&self.preferences_path) {
            tracing::warn!(code = error.raw_os_error(), "preferences were not saved");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_survive_a_round_trip_and_reject_damage() {
        let preferences = Preferences {
            language: Some(Language::English),
            automatic_summary: true,
            window: Some([1000.5, 700.0]),
            scope: Some(Scope::Channels(vec![
                "System".into(),
                "A=B/Operational".into(),
            ])),
            ..Default::default()
        };
        assert_eq!(Preferences::parse(&preferences.serialize()), preferences);
        let private = Preferences {
            scope: Some(Scope::Channels(vec!["C:\\case\\a.evtx".into()])),
            ..Default::default()
        };
        assert!(!private.serialize().contains("case"));
        let damaged = "zoom=NaN\nwindow=9x\nsidebar=1e9\nlanguage=xx\n\0\nchannel=\nchannel=C:\\x";
        assert_eq!(
            Preferences::parse(damaged),
            Preferences {
                sidebar: 420.0,
                ..Default::default()
            }
        );
    }
}
