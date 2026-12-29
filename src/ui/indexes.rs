//! Management of the local indexes.

use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{self, Button, Color32, ScrollArea, Ui};
use wintrace::indexer::{IndexState, IndexStatus};

use super::{WinTrace, text, theme};

/// Time between two reads of the state and size of the index files.
const STATUS_INTERVAL: Duration = Duration::from_millis(500);

/// Window with the state, size and controls of every index.
#[derive(Default)]
pub(super) struct IndexPanel {
    pub(super) open: bool,
    confirm_removal: bool,
    statuses: Vec<IndexStatus>,
    read: Option<Instant>,
}

enum Action {
    Enable(String),
    Disable(String),
    Remove(String),
}

impl WinTrace {
    /// Channels of the current selection that an index could cover but does not.
    pub(super) fn unindexed(&self) -> Vec<Arc<str>> {
        let missing = |name: &str| {
            matches!(
                self.service.index_state(name),
                None | Some(IndexState::Disabled)
            )
        };
        let scope: HashSet<_> = self.scope_channels().into_iter().collect();
        self.catalog
            .channels
            .iter()
            .filter(|channel| {
                channel.indexable && scope.contains(&channel.name) && missing(&channel.name)
            })
            .map(|channel| channel.name.clone())
            .collect()
    }

    pub(super) fn enable_indexes(&mut self, channels: Vec<Arc<str>>) {
        for channel in channels {
            self.service.enable_index(&*channel);
        }
        self.awaiting_index = self.request.filter().text.is_some();
    }

    /// Notice under the header about what a text search covers.
    pub(super) fn index_notice(&mut self, ui: &mut Ui) {
        if self.request.filter().text.is_none() {
            return;
        }
        let coverage = self
            .service
            .index_coverage(self.request.channels().map(|channel| &**channel));
        if coverage.syncing == 0 && coverage.missing == 0 {
            return;
        }
        let total = self.request.channels().count();
        ui.horizontal_wrapped(|ui| {
            if coverage.syncing > 0 {
                ui.spinner();
                ui.label(text::indexes_syncing(coverage.syncing));
            }
            if coverage.missing > 0 {
                ui.colored_label(
                    theme::WARNING,
                    text::search_coverage(total - coverage.missing, total),
                );
                let channels = self.unindexed();
                if channels.is_empty() {
                    ui.colored_label(theme::MUTED, text::INDEX_RESTRICTED);
                } else if ui
                    .button(text::enable_indexes(channels.len()))
                    .on_hover_text(text::INDEX_SCOPE)
                    .clicked()
                {
                    self.enable_indexes(channels);
                }
            }
        });
        ui.add_space(4.0);
    }

    pub(super) fn index_panel(&mut self, ctx: &egui::Context) {
        if !self.indexes.open {
            self.indexes = IndexPanel::default();
            return;
        }
        let mut open = true;
        let mut action = None;
        let mut enable_scope = None;
        let mut remove_all = false;
        if self
            .indexes
            .read
            .is_none_or(|read| read.elapsed() >= STATUS_INTERVAL)
        {
            self.indexes.statuses = self.service.index_statuses();
            self.indexes.read = Some(Instant::now());
        }
        let statuses = std::mem::take(&mut self.indexes.statuses);
        let syncing = |status: &IndexStatus| matches!(status.state, IndexState::Syncing(_));
        if statuses.iter().any(syncing) {
            ctx.request_repaint_after(STATUS_INTERVAL);
        }
        egui::Window::new(text::INDEXES)
            .open(&mut open)
            .default_size([680.0, 380.0])
            .collapsible(false)
            .show(ctx, |ui| {
                ui.colored_label(theme::MUTED, text::INDEX_SCOPE);
                ui.colored_label(theme::MUTED, text::INDEX_SECURITY);
                ui.add_space(6.0);
                let bytes = statuses.iter().map(|status| status.bytes).sum();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(text::index_total(statuses.len(), bytes));
                    let channels = self.unindexed();
                    let button = Button::new(text::enable_indexes(channels.len()));
                    if ui
                        .add_enabled(self.catalog.complete && !channels.is_empty(), button)
                        .clicked()
                    {
                        enable_scope = Some(channels);
                    }
                    if statuses.is_empty() {
                        self.indexes.confirm_removal = false;
                    } else if !self.indexes.confirm_removal {
                        self.indexes.confirm_removal = ui.button(text::REMOVE_ALL).clicked();
                    } else {
                        let confirm = egui::RichText::new(text::CONFIRM_REMOVE_ALL);
                        remove_all = ui.button(confirm.color(theme::ERROR)).clicked();
                        if remove_all || ui.button(text::CANCEL).clicked() {
                            self.indexes.confirm_removal = false;
                        }
                    }
                });
                ui.add_space(4.0);
                let actions = 160.0;
                let width = ui.available_width() - actions;
                let widths = [(width - 330.0).max(120.0), 150.0, 100.0, 80.0];
                let columns = |values: [(&str, Color32); 4], ui: &mut Ui| {
                    let cells: Vec<_> = values
                        .into_iter()
                        .zip(widths)
                        .map(|((value, color), width)| (value, color, width))
                        .collect();
                    let size = egui::vec2(widths.iter().sum(), theme::ROW_HEIGHT);
                    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                    theme::paint_cells(ui, rect, &cells);
                    response
                };
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.horizontal(|ui| {
                    let titles = [text::CHANNEL, text::STATE, text::EVENTS, text::SIZE];
                    columns(titles.map(|title| (title, theme::MUTED)), ui)
                });
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(420.0)
                    .show_rows(ui, theme::ROW_HEIGHT, statuses.len(), |ui, range| {
                        for status in &statuses[range] {
                            ui.horizontal(|ui| {
                                let (state, color, count) = match status.state {
                                    IndexState::Syncing(count) => {
                                        (text::SYNCING.into(), theme::MUTED, Some(count))
                                    }
                                    IndexState::Ready(count) => {
                                        (text::UP_TO_DATE.into(), theme::ACCENT, Some(count))
                                    }
                                    IndexState::Disabled => {
                                        (text::PAUSED.into(), theme::WARNING, None)
                                    }
                                    IndexState::Failed(error) => {
                                        (text::error(error), theme::ERROR, None)
                                    }
                                };
                                let count = count.map_or(text::MISSING.into(), text::number);
                                let cells = [
                                    (text::short_channel(&status.channel), theme::INK),
                                    (&state, color),
                                    (&count, theme::INK),
                                    (&text::bytes(status.bytes), theme::INK),
                                ];
                                columns(cells, ui).on_hover_text(match status.state {
                                    IndexState::Failed(_) => &state,
                                    _ => &status.channel,
                                });
                                let name = || status.channel.clone();
                                if status.state == IndexState::Disabled {
                                    if ui.small_button(text::RESUME).clicked() {
                                        action = Some(Action::Enable(name()));
                                    }
                                } else if ui.small_button(text::PAUSE).clicked() {
                                    action = Some(Action::Disable(name()));
                                }
                                if ui.small_button(text::REMOVE).clicked() {
                                    action = Some(Action::Remove(name()));
                                }
                            });
                        }
                    });
            });
        self.indexes.open = open;
        if let Some(channels) = enable_scope {
            self.enable_indexes(channels);
        }
        let removals = match action {
            Some(Action::Enable(channel)) => {
                self.enable_indexes(vec![channel.into()]);
                Vec::new()
            }
            Some(Action::Disable(channel)) => {
                self.service.disable_index(&channel);
                Vec::new()
            }
            Some(Action::Remove(channel)) => vec![channel],
            None if remove_all => statuses.into_iter().map(|status| status.channel).collect(),
            None => {
                self.indexes.statuses = statuses;
                return;
            }
        };
        self.indexes.read = None;
        ctx.request_repaint();
        // Ending the running searches first releases the files.
        let searching = !removals.is_empty() && self.request.filter().text.is_some();
        if searching {
            self.stop_reading();
        }
        for channel in removals {
            self.service.remove_index(&channel);
        }
        if searching {
            self.run();
        }
    }
}
