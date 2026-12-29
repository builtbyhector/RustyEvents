//! Channel catalog and selection of the channels to query.

use std::sync::Arc;

use eframe::egui::{self, Align2, Button, Checkbox, FontId, Frame, RichText, ScrollArea, Ui};
use wintrace::eventlog::PRIMARY_CHANNELS;

use super::{Scope, WinTrace, text, theme};

const CHANNEL_HEIGHT: f32 = 22.0;

/// Search and derived order of the catalog.
#[derive(Default)]
pub(super) struct Sidebar {
    search: String,
    include_empty: bool,
    /// Catalog positions that match the search.
    visible: Vec<usize>,
}

enum Choice {
    Only(Arc<str>),
    Toggle(Arc<str>),
    All,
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
        egui::SidePanel::left("channels")
            .default_width(236.0)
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
                    .on_hover_text(text::ALL_CHANNELS_HINT)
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
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.sidebar.search)
                        .hint_text(theme::hint(text::CHANNEL_SEARCH))
                        .desired_width(f32::INFINITY),
                );
                let empty = ui.checkbox(&mut self.sidebar.include_empty, text::INCLUDE_EMPTY);
                ui.add_space(4.0);
                if search.changed() || empty.changed() {
                    self.filter_catalog();
                }
                if let Some(error) = self.catalog_error {
                    ui.colored_label(theme::ERROR, text::error(error));
                } else if self.catalog.channels.is_empty() {
                    ui.label(text::LOADING_CHANNELS);
                } else if self.sidebar.visible.is_empty() {
                    ui.label(text::EMPTY_CATALOG);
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
        match choice {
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
                .on_hover_text(text::TOGGLE_CHANNEL);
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
            let label = RichText::new(text::short_channel(name)).size(12.0);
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
