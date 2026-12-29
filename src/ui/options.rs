//! User preferences and the menu that changes them.

use std::{
    collections::HashSet,
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, Stroke, ThemePreference, Ui};
use rustyevents::{access, eventlog, indexer::IndexConfig, platform};

use super::{
    RustyEvents, Scope, shortcuts,
    sidebar::Section,
    text::{self, Language},
    theme,
};

/// Channels remembered between sessions, so that a damaged file cannot grow without limit.
const MAX_CHANNELS: usize = 2000;
/// Open folders remembered, with the same purpose. A complete tree has about a thousand.
const MAX_FOLDERS: usize = 20_000;
pub(super) const SIDEBAR_WIDTH: RangeInclusive<f32> = 220.0..=640.0;

/// Choices kept between sessions. Searches, filters and file paths are never stored.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Preferences {
    /// `None` follows the language of Windows.
    pub(super) language: Option<Language>,
    pub(super) theme: ThemePreference,
    /// Dates are shown in UTC instead of the time zone of Windows.
    pub(super) utc: bool,
    /// The figures of the query are visible over the table.
    pub(super) statistics: bool,
    pub(super) automatic_summary: bool,
    /// Analytic and debug logs are listed.
    pub(super) show_direct: bool,
    pub(super) hide_empty: bool,
    /// Keys of the open folders of the tree.
    pub(super) expanded: HashSet<String>,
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
            theme: ThemePreference::System,
            utc: false,
            statistics: false,
            automatic_summary: false,
            show_direct: false,
            hide_empty: false,
            expanded: Section::ALL.map(|section| section.key().into()).into(),
            scope: None,
            window: None,
            maximized: false,
            zoom: 1.0,
            sidebar: 310.0,
            details: 250.0,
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
                "theme" => {
                    preferences.theme = match value {
                        "dark" => ThemePreference::Dark,
                        "light" => ThemePreference::Light,
                        _ => ThemePreference::System,
                    }
                }
                "automatic_summary" => {
                    preferences.automatic_summary = value == "true";
                    // Earlier versions always showed the figures.
                    preferences.statistics |= preferences.automatic_summary;
                }
                "time" => preferences.utc = value == "utc",
                "statistics" => preferences.statistics = value == "true",
                "show_direct" => preferences.show_direct = value == "true",
                "hide_empty" => preferences.hide_empty = value == "true",
                // The first line empties the initial state, so that a closed tree stays closed.
                "folders" => preferences.expanded.clear(),
                "folder" if preferences.expanded.len() < MAX_FOLDERS => {
                    preferences.expanded.insert(value.into());
                }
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
                "tree_width" => {
                    let (least, most) = (*SIDEBAR_WIDTH.start(), *SIDEBAR_WIDTH.end());
                    preferences.sidebar =
                        size(value, least, most).unwrap_or(Self::default().sidebar);
                }
                "detail_height" => {
                    preferences.details =
                        size(value, 40.0, 2000.0).unwrap_or(Self::default().details);
                }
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
        let theme = match self.theme {
            ThemePreference::System => "auto",
            ThemePreference::Dark => "dark",
            ThemePreference::Light => "light",
        };
        let time = if self.utc { "utc" } else { "local" };
        let mut text = format!(
            "language={language}\ntheme={theme}\ntime={time}\nautomatic_summary={}\nstatistics={}\nshow_direct={}\nhide_empty={}\nmaximized={}\nzoom={}\ntree_width={}\ndetail_height={}\nfolders=\n",
            self.automatic_summary,
            self.statistics,
            self.show_direct,
            self.hide_empty,
            self.maximized,
            self.zoom,
            self.sidebar,
            self.details
        );
        if let Some([width, height]) = self.window {
            text.push_str(&format!("window={width}x{height}\n"));
        }
        let mut folders: Vec<_> = self
            .expanded
            .iter()
            .filter(|key| !key.contains(['\n', '\r']))
            .collect();
        folders.sort_unstable();
        for key in folders {
            text.push_str(&format!("folder={key}\n"));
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

    /// Windows identifier of the chosen language, or zero if Windows already uses it.
    pub(super) fn language_id(&self) -> u32 {
        const SPANISH: u32 = 0x0C0A;
        const ENGLISH: u32 = 0x0409;
        match self.language {
            Some(Language::Spanish) if !platform::prefers_spanish() => SPANISH,
            Some(Language::English) if platform::prefers_spanish() => ENGLISH,
            _ => 0,
        }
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

/// Menus hide the outline that shows where an empty box is.
pub(super) fn outlined<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let outline = Stroke::new(1.0_f32, theme::hint());
        ui.visuals_mut().widgets.inactive.bg_stroke = outline;
        add(ui)
    })
    .inner
}

impl RustyEvents {
    pub(super) fn options_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        ui.colored_label(theme::muted(), text::theme());
        let before = self.preferences.theme;
        for (theme, label) in [
            (ThemePreference::System, text::language_automatic()),
            (ThemePreference::Light, text::theme_light()),
            (ThemePreference::Dark, text::theme_dark()),
        ] {
            outlined(ui, |ui| {
                ui.radio_value(&mut self.preferences.theme, theme, label)
            });
        }
        if before != self.preferences.theme {
            theme::choose(ui.ctx(), self.preferences.theme);
            self.save_preferences();
        }
        ui.separator();
        ui.colored_label(theme::muted(), text::language());
        let before = self.preferences.language;
        for (language, label) in [
            (None, text::language_automatic()),
            (Some(Language::Spanish), "Español"),
            (Some(Language::English), "English"),
        ] {
            outlined(ui, |ui| {
                ui.radio_value(&mut self.preferences.language, language, label)
            });
        }
        if before != self.preferences.language {
            self.preferences.apply_language();
            self.sidebar.forget_titles();
            self.build_tree();
            self.save_preferences();
            if self.invalid_input.is_some() {
                self.run();
            }
        }
        ui.separator();
        ui.colored_label(theme::muted(), text::time_zone());
        let before = self.preferences.utc;
        for (utc, label) in [(false, text::local_time()), (true, "UTC")] {
            outlined(ui, |ui| {
                ui.radio_value(&mut self.preferences.utc, utc, label)
            });
        }
        if before != self.preferences.utc {
            self.update_clock();
            self.save_preferences();
        }
        ui.separator();
        ui.menu_button(text::shortcuts(), |ui| {
            egui::Grid::new("shortcuts").num_columns(2).show(ui, |ui| {
                for (label, keys) in shortcuts::list(ui.ctx()) {
                    ui.label(label);
                    ui.colored_label(theme::muted(), keys);
                    ui.end_row();
                }
            });
        });
        ui.separator();
        if access::is_elevated() {
            ui.colored_label(theme::warning(), text::preferences_not_saved());
        }
        ui.colored_label(
            theme::muted(),
            concat!("RustyEvents ", env!("CARGO_PKG_VERSION")),
        );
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
        self.preferences.show_direct = self.sidebar.show_direct;
        self.preferences.hide_empty = self.sidebar.hide_empty;
        self.preferences.expanded = self.sidebar.expanded.clone();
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
            theme: ThemePreference::Light,
            utc: true,
            automatic_summary: true,
            hide_empty: true,
            expanded: ["\\applications".into(), "Microsoft\\Windows=1".into()].into(),
            window: Some([1000.5, 700.0]),
            scope: Some(Scope::Channels(vec![
                "System".into(),
                "A=B/Operational".into(),
            ])),
            ..Default::default()
        };
        let stored = Preferences::parse(&preferences.serialize());
        assert_eq!(stored, preferences);
        assert!(!stored.statistics);
        let closed = Preferences {
            expanded: HashSet::new(),
            ..Default::default()
        };
        assert_eq!(Preferences::parse(&closed.serialize()), closed);
        assert!(Preferences::parse("automatic_summary=true").statistics);
        let private = Preferences {
            scope: Some(Scope::Channels(vec!["C:\\case\\a.evtx".into()])),
            ..Default::default()
        };
        assert!(!private.serialize().contains("case"));
        let damaged =
            "zoom=NaN\nwindow=9x\ntree_width=1e9\nlanguage=xx\n\0\nchannel=\nchannel=C:\\x";
        assert_eq!(
            Preferences::parse(damaged),
            Preferences {
                sidebar: 640.0,
                ..Default::default()
            }
        );
    }
}
