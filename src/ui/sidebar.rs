//! Channel catalog and selection of the channels to query.

use std::sync::Arc;

use eframe::egui::{self, Align2, Button, Checkbox, FontId, Frame, RichText, ScrollArea, Ui};
use wintrace::{eventlog::PRIMARY_CHANNELS, platform::Dialog};

use super::{Scope, WinTrace, text, theme};

const CHANNEL_HEIGHT: f32 = 22.0;

/// Search and derived order of the catalog.
#[derive(Default)]
pub(super) struct Sidebar {
    search: String,
    pub(super) include_empty: bool,
    /// Catalog positions that match the search.
    visible: Vec<usize>,
}

impl Sidebar {
    pub(super) fn new(include_empty: bool) -> Self {
        Self {
            include_empty,
            ..Default::default()
        }
    }
}

enum Choice {
    Only(Arc<str>),
    Toggle(Arc<str>),
    All,
    CloseFile(Arc<str>),
}

impl WinTrace {
    pub(super) fn filter_catalog(&mut self) {
        let term = self.sidebar.search.to_lowercase();
        // Until the counts arrive, every channel could have events.
        let include_empty = self.sidebar.include_empty || !self.catalog.complete;
        self.sidebar.visible = self
            .catalog
            .channels
            .iter()
            .enumerate()
            .filter(|(_, channel)| {
                !is_primary(&channel.name)
                    && (include_empty || channel.records.is_some_and(|records| records > 0))
                    && channel.name.to_lowercase().contains(&term)
            })
            .map(|(index, _)| index)
            .collect();
    }

    pub(super) fn channels_panel(&mut self, ctx: &egui::Context) {
        let mut choice = None;
        let panel = egui::SidePanel::left("channels")
            .default_width(self.preferences.sidebar)
            .width_range(180.0..=420.0)
            .frame(
                Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let all = matches!(self.scope, Scope::All);
                let count = self.scope_all().count();
                let button = Button::selectable(all, text::all_channels(count));
                if ui
                    .add_enabled(self.catalog.complete, button)
                    .on_hover_text(text::all_channels_hint())
                    .clicked()
                {
                    choice = Some(Choice::All);
                }
                for name in PRIMARY_CHANNELS {
                    let records = self
                        .catalog
                        .channels
                        .iter()
                        .find(|channel| channel.name.eq_ignore_ascii_case(name))
                        .and_then(|channel| channel.records);
                    // The catalog may still be loading, so the name does not depend on it.
                    self.channel(ui, &name.into(), records, &mut choice);
                }
                self.files(ui, &mut choice);
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.sidebar.search)
                        .hint_text(theme::hint(text::channel_search()))
                        .desired_width(f32::INFINITY),
                );
                search.widget_info(|| {
                    let kind = egui::WidgetType::TextEdit;
                    egui::WidgetInfo::labeled(kind, true, text::channel_search())
                });
                let empty = ui.checkbox(&mut self.sidebar.include_empty, text::include_empty());
                ui.add_space(4.0);
                if search.changed() || empty.changed() {
                    self.filter_catalog();
                }
                if let Some(error) = self.catalog_error {
                    ui.colored_label(theme::ERROR, text::error(error));
                } else if self.catalog.channels.is_empty() {
                    ui.label(text::loading_channels());
                } else if self.sidebar.visible.is_empty() {
                    ui.label(text::empty_catalog());
                }
                ScrollArea::vertical()
                    .id_salt("catalog")
                    .auto_shrink([false, false])
                    .show_rows(
                        ui,
                        CHANNEL_HEIGHT,
                        self.sidebar.visible.len(),
                        |ui, range| {
                            for index in &self.sidebar.visible[range] {
                                let channel = &self.catalog.channels[*index];
                                self.channel(ui, &channel.name, channel.records, &mut choice);
                            }
                        },
                    );
            });
        self.preferences.sidebar = panel.response.rect.width();
        match choice {
            Some(Choice::CloseFile(path)) => {
                self.files.retain(|file| file.path != path);
                if let Scope::Channels(channels) = &self.scope
                    && channels.contains(&path)
                {
                    let mut rest = channels.clone();
                    rest.retain(|channel| *channel != path);
                    if rest.is_empty() {
                        rest.push(PRIMARY_CHANNELS[0].into());
                    }
                    self.set_scope(Scope::Channels(rest));
                }
            }
            Some(Choice::All) => self.set_scope(Scope::All),
            Some(Choice::Only(channel)) => self.set_scope(Scope::Channels(vec![channel])),
            Some(Choice::Toggle(channel)) => {
                let mut channels = match &self.scope {
                    Scope::All => Vec::new(),
                    Scope::Channels(channels) => channels.clone(),
                };
                match channels.iter().position(|name| *name == channel) {
                    Some(index) => drop(channels.remove(index)),
                    None => channels.push(channel),
                }
                // There is always something to show.
                if !channels.is_empty() {
                    self.set_scope(Scope::Channels(channels));
                }
            }
            None => {}
        }
    }

    /// Files opened by the user, each with a button to remove it from the list.
    fn files(&mut self, ui: &mut Ui, choice: &mut Option<Choice>) {
        const MAX_HEIGHT: f32 = 110.0;
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        let waiting = self.files_job.is_some();
        if ui
            .add_enabled(!waiting, Button::new(text::open_files()))
            .clicked()
        {
            let dialog = Dialog::new(text::open_files_title(), text::evtx_description());
            self.files_job = Some(self.service.choose_files(dialog));
        }
        if self.files.is_empty() {
            return;
        }
        ScrollArea::vertical()
            .id_salt("files")
            .max_height(MAX_HEIGHT)
            .show(ui, |ui| {
                for file in &self.files {
                    let size = egui::vec2(ui.available_width(), CHANNEL_HEIGHT);
                    let layout = egui::Layout::right_to_left(egui::Align::Center);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        let close = ui
                            .add(Button::new("✖").small().frame(false))
                            .on_hover_text(text::close_file());
                        close.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                format!("{} {}", text::close(), text::short_name(&file.path)),
                            )
                        });
                        if close.clicked() {
                            *choice = Some(Choice::CloseFile(file.path.clone()));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            match file.records {
                                Ok(records) => {
                                    self.channel(ui, &file.path, Some(records), choice);
                                }
                                Err(error) => {
                                    let name = RichText::new(text::short_name(&file.path))
                                        .size(12.0)
                                        .color(theme::ERROR);
                                    ui.add(egui::Label::new(name).truncate())
                                        .on_hover_text(text::error(error));
                                }
                            }
                        });
                    });
                }
            });
    }

    fn channel(
        &self,
        ui: &mut Ui,
        name: &Arc<str>,
        records: Option<u64>,
        choice: &mut Option<Choice>,
    ) {
        let mut chosen = match &self.scope {
            Scope::All => false,
            Scope::Channels(channels) => channels.contains(name),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let toggle = ui
                .add_sized([20.0, CHANNEL_HEIGHT], Checkbox::without_text(&mut chosen))
                .on_hover_text(text::toggle_channel());
            toggle.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, chosen, &**name)
            });
            if toggle.clicked() {
                *choice = Some(Choice::Toggle(name.clone()));
            }
            let count = records.filter(|records| *records > 0).map(text::number);
            let count_width = count
                .as_ref()
                .map_or(0.0, |count| 8.0 + 6.5 * count.len() as f32);
            let label = RichText::new(text::short_name(name)).size(12.0);
            // The layout keeps the name at the left, which centered buttons do not.
            let width = (ui.available_width() - count_width).max(40.0);
            let response = ui
                .allocate_ui_with_layout(
                    egui::vec2(width, CHANNEL_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center).with_cross_justify(true),
                    |ui| ui.add(Button::selectable(chosen, label).truncate()),
                )
                .inner
                .on_hover_text(&**name);
            if response.clicked() {
                *choice = Some(Choice::Only(name.clone()));
            }
            if let Some(count) = count {
                let right = ui.max_rect().right_center();
                ui.painter().text(
                    right,
                    Align2::RIGHT_CENTER,
                    count,
                    FontId::proportional(11.0),
                    theme::HINT,
                );
            }
        });
    }
}

fn is_primary(name: &str) -> bool {
    PRIMARY_CHANNELS
        .iter()
        .any(|primary| name.eq_ignore_ascii_case(primary))
}
